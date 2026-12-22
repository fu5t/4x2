//! Computer players. They use the same orders as people.
use crate::map::TOWN_R;
use crate::math::*;
use crate::state::*;

impl Sim {
    pub fn run_ai(&mut self) {
        for n in 0..self.nations.len() {
            let nat = &self.nations[n];
            if !nat.alive || nat.human.is_some() || self.tick < nat.ai_next {
                continue;
            }
            self.nations[n].ai_next = self.tick + 20 + self.rng.next() % 10;
            let n = n as u8;
            self.ai_offers(n);
            match self.rng.below(4) {
                0 => self.ai_build(n),
                1 => self.ai_recruit(n),
                2 => self.ai_diplomacy(n),
                _ => {}
            }
            self.ai_army(n);
        }
    }

    fn strength(&self, n: u8) -> f32 {
        let own = self.soldiers(n) as f32;
        let allies: usize =
            (0..self.nations.len() as u8).filter(|a| self.nations[n as usize].rel[*a as usize].ally).map(|a| self.soldiers(a)).sum();
        own + allies as f32 * 0.5
    }

    pub fn ai_accepts(&self, me: u8, from: u8, deal: Deal) -> bool {
        let r = &self.nations[me as usize].rel[from as usize];
        let days = self.tick.saturating_sub(r.war_since) / DAY;
        let s = if r.war { self.war_score(me, from) } else { 0.0 };
        match deal {
            Deal::Alliance => {
                let friends = self.nations[me as usize].rel.iter().filter(|r| r.ally).count();
                !r.war && r.opinion >= 0 && friends < 2
            }
            Deal::WhitePeace => s < -5.0 || (days > 200 && s < 12.0),
            Deal::Demand => s < -30.0,
            Deal::Concede => s > 0.0,
        }
    }

    fn ai_offers(&mut self, n: u8) {
        for o in std::mem::take(&mut self.nations[n as usize].offers) {
            let yes = self.ai_accepts(n, o.from, o.deal);
            if yes {
                self.accept_deal(o.from, n, o.deal);
            } else {
                let name = self.nations[n as usize].name.clone();
                self.news(o.from, None, false, format!("{name} refused our offer"));
            }
        }
    }

    fn ai_build(&mut self, n: u8) {
        let mine: Vec<usize> = (0..self.provs.len()).filter(|p| self.provs[*p].controller == n).collect();
        let active = mine.iter().filter(|p| self.provs[**p].build.is_some()).count();
        if mine.is_empty() || active >= 1 + mine.len() / 5 {
            return;
        }
        let p = mine[self.rng.below(mine.len())];
        let food: f32 = mine.iter().map(|p| self.provs[*p].stock[FOOD]).sum::<f32>() / mine.len() as f32;
        let count = |f: fn(&Province) -> u8| mine.iter().map(|p| f(&self.provs[*p]) as usize).sum::<usize>();
        let (smiths, barracks) = (count(|p| p.smithy), count(|p| p.barracks));
        let what = if food < 20.0 {
            Building::Farm
        } else if smiths * 3 < mine.len() {
            Building::Smithy
        } else if barracks * 3 < mine.len() {
            Building::Barracks
        } else {
            BUILDINGS[self.rng.below(BUILDINGS.len())]
        };
        self.apply(n, Cmd::Build { prov: p as u8, what });
    }

    fn ai_recruit(&mut self, n: u8) {
        let lands = self.provs.iter().filter(|p| p.controller == n).count();
        let regs = self.regs.iter().filter(|r| r.alive && r.nation == n).count();
        let war = self.nations[n as usize].rel.iter().any(|r| r.war);
        if regs >= 4 + lands * if war { 4 } else { 3 } / 2 {
            return;
        }
        let kind = [Kind::Spear, Kind::Spear, Kind::Sword, Kind::Archer, Kind::Archer, Kind::Cavalry][self.rng.below(6)];
        let at = (0..self.provs.len()).find(|p| {
            let t = &self.provs[*p];
            t.controller == n && t.barracks > 0 && t.muster.is_empty() && t.stock[ARMS] >= kind.regiment().0 as f32
        });
        if let Some(p) = at {
            self.apply(n, Cmd::Recruit { prov: p as u8, kind });
        }
    }

    fn ai_diplomacy(&mut self, n: u8) {
        let day = self.tick / DAY;
        let i = n as usize;
        let foes: Vec<u8> = (0..self.nations.len() as u8).filter(|m| self.nations[i].rel[*m as usize].war).collect();
        for f in &foes {
            let s = self.war_score(n, *f);
            let days = self.tick.saturating_sub(self.nations[i].rel[*f as usize].war_since) / DAY;
            let deal = if s > 45.0 || (s > 15.0 && days > 250) {
                Deal::Demand
            } else if s < -45.0 {
                Deal::Concede
            } else if days > 400 {
                Deal::WhitePeace
            } else {
                continue;
            };
            self.apply(n, Cmd::Propose { to: *f, deal });
        }
        if !foes.is_empty() || day < 40 {
            return;
        }
        let m = self.rng.below(self.nations.len()) as u8;
        if m == n || !self.nations[m as usize].alive {
            return;
        }
        let r = self.nations[i].rel[m as usize];
        let map = self.map();
        let borders = (0..self.provs.len()).any(|p| {
            self.provs[p].owner == n && map.neighbors[p].iter().any(|q| self.provs[*q as usize].owner == m)
        });
        let quirk = self.nations[i].ruler.quirk;
        let edge = match quirk {
            Trait::Brave | Trait::Ambitious | Trait::Cruel => 1.0,
            Trait::Craven | Trait::Content => 1.7,
            _ => 1.3,
        };
        if borders && !r.ally && r.opinion < 25 {
            if self.strength(n) > self.strength(m) * edge && self.rng.f() < 0.25 {
                self.apply(n, Cmd::War { on: m });
            }
        } else if !borders && self.nations[i].rel.iter().filter(|r| r.ally).count() < 2 && self.rng.f() < 0.15 {
            self.apply(n, Cmd::Propose { to: m, deal: Deal::Alliance });
        }
    }

    fn ai_army(&mut self, n: u8) {
        let regs: Vec<u16> = (0..self.regs.len())
            .filter(|r| {
                let r = &self.regs[*r];
                r.alive && r.nation == n && !r.routing && !r.members.is_empty()
            })
            .map(|r| r as u16)
            .collect();
        if regs.is_empty() {
            return;
        }
        // Fight what is close, whatever the plan is.
        let mut free = vec![];
        for r in &regs {
            let g = &self.regs[*r as usize];
            if g.foe != u16::MAX && self.regs[g.foe as usize].alive {
                let foe = g.foe;
                if g.order != Order::Attack(foe) {
                    self.apply(n, Cmd::Attack { regs: vec![*r], target: foe });
                }
            } else {
                free.push(*r);
            }
        }
        if free.is_empty() {
            return;
        }
        let mut mid = V2::default();
        for r in &free {
            mid += self.regs[*r as usize].pos;
        }
        let mid = mid * (1.0 / free.len() as f32);
        let foes: Vec<u8> = (0..self.nations.len() as u8).filter(|m| self.at_war(n, *m)).collect();
        let near = |f: &dyn Fn(usize) -> bool| {
            (0..self.provs.len()).filter(|p| f(*p)).min_by_key(|p| self.provs[*p].pos.dist(mid) as u32)
        };
        let cap = self.nations[n as usize].capital as usize;
        let goal = if foes.is_empty() {
            // Peace: rest and refill where there are barracks.
            near(&|p| self.provs[p].controller == n && self.provs[p].barracks > 0).unwrap_or(cap)
        } else {
            let ours: usize = regs.iter().map(|r| self.regs[*r as usize].members.len()).sum();
            let theirs: usize = foes.iter().map(|f| self.soldiers(*f)).sum();
            let invaded = near(&|p| {
                self.provs[p].controller == n
                    && self.regs.iter().any(|r| {
                        r.alive && self.at_war(n, r.nation) && r.pos.dist(self.provs[p].pos) < 130.0
                    })
            });
            if ours * 2 < theirs {
                near(&|p| self.provs[p].controller == n && self.provs[p].barracks > 0).unwrap_or(cap)
            } else if let Some(p) = invaded {
                p
            } else {
                near(&|p| self.at_war(n, self.provs[p].controller)).unwrap_or(cap)
            }
        };
        // March together: gather first when strung out.
        let spread = free.iter().map(|r| self.regs[*r as usize].pos.dist(mid)).fold(0.0, f32::max);
        let mut goal = goal;
        if spread > 160.0 && !foes.is_empty() && mid.dist(self.provs[goal].pos) > 200.0 {
            goal = near(&|p| self.provs[p].controller == n).unwrap_or(goal);
        }
        let to = self.provs[goal].pos;
        if self.provs[goal].controller == n {
            // In its own land the army camps round the town, out of the way of houses and wagons.
            for r in free {
                let g = &self.regs[r as usize];
                let end = g.path.last().copied().unwrap_or(g.pos).dist(to);
                if end > 50.0 && end < TOWN_R {
                    continue;
                }
                if let Some((at, dir)) = self.free_camp(goal, r) {
                    self.apply(n, Cmd::Move { regs: vec![r], to: at, dir });
                } else if end >= TOWN_R {
                    self.apply(n, Cmd::Move { regs: vec![r], to, dir: v2(0.0, 1.0) });
                }
            }
            return;
        }
        let busy = |r: &u16| {
            let g = &self.regs[*r as usize];
            let end = g.path.last().copied().unwrap_or(g.pos);
            end.dist(to) < 75.0
        };
        let send: Vec<u16> = free.iter().copied().filter(|r| !busy(r)).collect();
        if !send.is_empty() {
            let dir = (to - mid).norm_or(v2(0.0, 1.0));
            self.apply(n, Cmd::Move { regs: send, to, dir });
        }
    }
}
