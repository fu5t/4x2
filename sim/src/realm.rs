//! Nations: diplomacy, rulers, technology and stability.
use crate::map::NONE;
use crate::math::*;
use crate::state::*;

const FIRST: [&str; 24] = [
    "Aldric", "Maren", "Otto", "Sigrun", "Henrik", "Isolde", "Casimir", "Brana", "Lothar", "Yrsa", "Tomas", "Elspeth",
    "Radek", "Ingrid", "Walter", "Milena", "Anselm", "Dagny", "Viktor", "Runa", "Emeric", "Solveig", "Gerold", "Katla",
];
const TRAITS: [Trait; 8] = [
    Trait::Brave,
    Trait::Craven,
    Trait::Just,
    Trait::Cruel,
    Trait::Greedy,
    Trait::Generous,
    Trait::Ambitious,
    Trait::Content,
];

/// A new person who does not share the name `not`.
pub fn person(rng: &mut Rng, age: u16, not: &str) -> Person {
    let i = rng.below(FIRST.len());
    let i = if FIRST[i] == not { (i + 1) % FIRST.len() } else { i };
    Person {
        name: FIRST[i].into(),
        age,
        martial: rng.below(11) as u8,
        steward: rng.below(11) as u8,
        diplomacy: rng.below(11) as u8,
        quirk: TRAITS[rng.below(TRAITS.len())],
    }
}
pub fn research_cost(level: u8) -> f32 {
    120.0 * (1.0 + level as f32 * 0.8)
}

impl Sim {
    /// Move the seat of government when the capital is lost. The gold stays behind for the captor.
    pub fn fix_capital(&mut self, n: u8) {
        let cap = self.nations[n as usize].capital as usize;
        if self.provs[cap].controller == n {
            return;
        }
        let best = (0..self.provs.len())
            .filter(|p| self.provs[*p].controller == n)
            .max_by_key(|p| (self.provs[*p].owner == n, self.provs[*p].pop as u32));
        if let Some(b) = best {
            self.nations[n as usize].capital = b as u8;
            let (name, pos) = (self.provs[b].name.clone(), self.provs[b].pos);
            self.news(n, Some(pos), true, format!("The court fled to {name}"));
        }
    }

    pub fn declare_war(&mut self, a: u8, b: u8) -> bool {
        let r = self.nations[a as usize].rel[b as usize];
        if a == b || r.war || r.ally || self.tick < r.truce_until || !self.nations[b as usize].alive {
            return false;
        }
        let mut sides = vec![b];
        for c in 0..self.nations.len() as u8 {
            let cn = &self.nations[c as usize];
            if c != a && c != b && cn.alive && cn.rel[b as usize].ally && !cn.rel[a as usize].ally {
                sides.push(c);
            }
        }
        for d in sides {
            for (x, y) in [(a, d), (d, a)] {
                let t = self.tick;
                let r = &mut self.nations[x as usize].rel[y as usize];
                r.war = true;
                r.war_since = t;
                r.killed = 0;
                r.opinion = -100;
            }
            let (an, dn) = (self.nations[a as usize].name.clone(), self.nations[d as usize].name.clone());
            let pos = self.provs[self.nations[d as usize].capital as usize].pos;
            if d == b {
                self.news(NONE, Some(pos), true, format!("{an} declared war on {dn}"));
            } else {
                self.news(NONE, Some(pos), false, format!("{dn} joined the war against {an}"));
            }
        }
        self.nations[a as usize].stability = (self.nations[a as usize].stability - 4.0).max(0.0);
        true
    }

    /// War score from `a`'s side against `b`, roughly -100..100.
    pub fn war_score(&self, a: u8, b: u8) -> f32 {
        let mut s = 0.0;
        let (mut na, mut nb) = (1.0f32, 1.0f32);
        for p in &self.provs {
            na += (p.owner == a) as u8 as f32;
            nb += (p.owner == b) as u8 as f32;
        }
        for p in &self.provs {
            if p.owner == b && p.controller == a {
                s += 90.0 / nb;
            } else if p.owner == a && p.controller == b {
                s -= 90.0 / na;
            }
        }
        let k = |x: u8, y: u8| self.nations[x as usize].rel[y as usize].killed as f32;
        (s + ((k(a, b) - k(b, a)) * 0.08).clamp(-25.0, 25.0)).clamp(-100.0, 100.0)
    }

    fn end_war(&mut self, a: u8, b: u8, winner: Option<u8>) {
        let names = (self.nations[a as usize].name.clone(), self.nations[b as usize].name.clone());
        for p in 0..self.provs.len() {
            let (o, c) = (self.provs[p].owner, self.provs[p].controller);
            if (o == a && c == b) || (o == b && c == a) {
                let keep = winner == Some(c);
                if keep {
                    self.provs[p].owner = c;
                } else {
                    self.provs[p].controller = o;
                    for s in self.provs[p].sites.clone() {
                        for w in self.sites[s as usize].workers.clone() {
                            self.bodies[w as usize].nation = o;
                        }
                    }
                }
            }
        }
        for (x, y) in [(a, b), (b, a)] {
            let until = self.tick + DAY * 365;
            let r = &mut self.nations[x as usize].rel[y as usize];
            r.war = false;
            r.truce_until = until;
            r.opinion = -40;
            self.fix_capital(x);
        }
        let text = match winner {
            None => format!("{} and {} made peace", names.0, names.1),
            Some(w) => format!(
                "{} won its war against {}",
                self.nations[w as usize].name,
                if w == a { &names.1 } else { &names.0 }
            ),
        };
        self.news(NONE, None, true, text);
        self.check_alive();
    }

    pub fn accept_deal(&mut self, from: u8, to: u8, deal: Deal) {
        let war = self.at_war(from, to);
        match deal {
            Deal::Alliance if !war => {
                for (x, y) in [(from, to), (to, from)] {
                    let r = &mut self.nations[x as usize].rel[y as usize];
                    r.ally = true;
                    r.opinion = r.opinion.max(60);
                }
                let (a, b) = (self.nations[from as usize].name.clone(), self.nations[to as usize].name.clone());
                self.news(NONE, None, false, format!("{a} and {b} are now allies"));
            }
            Deal::WhitePeace if war => self.end_war(from, to, None),
            Deal::Demand if war => self.end_war(from, to, Some(from)),
            Deal::Concede if war => self.end_war(from, to, Some(to)),
            _ => {}
        }
    }

    pub fn check_alive(&mut self) {
        for n in 0..self.nations.len() as u8 {
            if !self.nations[n as usize].alive || self.provs.iter().any(|p| p.owner == n || p.controller == n) {
                continue;
            }
            self.nations[n as usize].alive = false;
            let name = self.nations[n as usize].name.clone();
            self.news(NONE, None, true, format!("{name} is no more"));
            for m in 0..self.nations.len() {
                for (x, y) in [(m, n as usize), (n as usize, m)] {
                    let r = &mut self.nations[x].rel[y];
                    r.war = false;
                    r.ally = false;
                }
            }
            for r in 0..self.regs.len() {
                if self.regs[r].alive && self.regs[r].nation == n {
                    self.disband(r);
                }
            }
            for w in 0..self.wagons.len() {
                if self.wagons[w].alive && self.bodies[self.wagons[w].body as usize].nation == n {
                    let b = self.wagons[w].body as usize;
                    self.bodies[b].hp = 0.0;
                }
            }
        }
    }

    pub fn disband(&mut self, r: usize) {
        for m in std::mem::take(&mut self.regs[r].members) {
            self.bodies[m as usize].alive = false;
            self.free.push(m);
        }
        self.regs[r].alive = false;
        for p in &mut self.provs {
            p.muster.retain(|m| m.0 as usize != r);
        }
    }

    pub fn daily_nation(&mut self, n: u8) {
        let i = n as usize;
        if !self.nations[i].alive {
            return;
        }
        let day = self.tick / DAY;
        let pop: f32 = self.provs.iter().filter(|p| p.controller == n).map(|p| p.pop).sum();
        let hungry = self.provs.iter().any(|p| p.controller == n && p.hungry);
        let regs = self.regs.iter().filter(|r| r.alive && r.nation == n).count() as f32;

        // Soldiers are paid from the treasury. Unpaid soldiers lose heart.
        let owed = regs * 0.12;
        let have = self.treasury(n);
        let broke = have < owed;
        self.pay(n, owed.min(have));
        if broke {
            for r in self.regs.iter_mut().filter(|r| r.alive && r.nation == n) {
                r.morale = (r.morale - 3.0).max(0.0);
            }
        }

        let wars = self.nations[i].rel.iter().filter(|r| r.war).count() as f32;
        let nat = &mut self.nations[i];
        let mut goal = 65.0 - wars * 12.0 - (nat.tax as f32 - 1.0) * 12.0 + nat.ruler.diplomacy as f32;
        goal += match nat.ruler.quirk {
            Trait::Just | Trait::Generous => 8.0,
            Trait::Cruel => -8.0,
            _ => 0.0,
        };
        if hungry {
            goal -= 15.0;
        }
        nat.stability += (goal - nat.stability).clamp(-0.25, 0.15);

        nat.research += pop / 1000.0 * 0.18 * (1.0 + nat.ruler.steward as f32 * 0.02);
        let f = nat.focus as usize;
        if nat.tech[f] < 10 && nat.research >= research_cost(nat.tech[f]) {
            nat.research -= research_cost(nat.tech[f]);
            nat.tech[f] += 1;
            let what = ["Arms", "Farming", "Trade"][f];
            let lvl = nat.tech[f];
            self.news(n, None, false, format!("{what} technology reached level {lvl}"));
        }

        for m in 0..self.nations.len() {
            if m == i {
                continue;
            }
            let dip = self.nations[i].ruler.diplomacy as i16;
            let r = &mut self.nations[m].rel[i];
            if !r.war && day % 10 == 0 {
                let goal = if r.ally { 80 } else { dip * 3 - 10 };
                r.opinion += (goal - r.opinion).signum();
            }
        }
        let t = self.tick;
        self.nations[i].offers.retain(|o| o.expires > t);

        if day % 365 == (n as u32 * 37) % 365 && day > 0 {
            self.birthday(n);
        }
    }

    fn birthday(&mut self, n: u8) {
        let i = n as usize;
        self.nations[i].ruler.age += 1;
        self.nations[i].heir.age += 1;
        let age = self.nations[i].ruler.age as f32;
        let risk = ((age - 35.0).max(0.0) / 60.0) * ((age - 35.0).max(0.0) / 60.0) * 0.6 + 0.004;
        if self.rng.f() < risk {
            let age = self.rng.below(12) as u16;
            let child = person(&mut self.rng, age, &self.nations[i].heir.name);
            let nat = &mut self.nations[i];
            let old = std::mem::replace(&mut nat.ruler, std::mem::replace(&mut nat.heir, child));
            let hit = if nat.ruler.age < 16 { 25.0 } else { 10.0 };
            nat.stability = (nat.stability - hit).max(0.0);
            let text = format!(
                "{} of {} died aged {}. {} {} now rules",
                old.name, nat.name, old.age, nat.ruler.name, nat.house
            );
            self.news(NONE, None, nat_is_human(&self.nations[i]), text);
        }
    }
}
fn nat_is_human(n: &Nation) -> bool {
    n.human.is_some()
}
