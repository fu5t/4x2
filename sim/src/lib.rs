//! The whole game, with no graphics and no network. The same seed and the same orders give the same
//! world on every PC, bit for bit. See docs/ARCHITECTURE.md for the rules that keep it so.
mod ai;
mod army;
mod econ;
pub mod map;
pub mod math;
pub mod phys;
pub mod realm;
pub mod state;

use map::{Map, NONE};
use math::*;
use state::*;
use std::sync::Arc;

const NATION_NAMES: [(&str, [f32; 3]); 12] = [
    ("Valdren", [0.78, 0.18, 0.18]),
    ("Ostmark", [0.18, 0.38, 0.80]),
    ("Karelsund", [0.93, 0.76, 0.20]),
    ("Myrland", [0.20, 0.62, 0.30]),
    ("Thessaly", [0.58, 0.27, 0.70]),
    ("Brannock", [0.93, 0.48, 0.14]),
    ("Sarovia", [0.16, 0.66, 0.68]),
    ("Dunmere", [0.88, 0.86, 0.80]),
    ("Hallmark", [0.85, 0.40, 0.60]),
    ("Veskar", [0.32, 0.26, 0.24]),
    ("Lorneth", [0.56, 0.74, 0.26]),
    ("Istria", [0.42, 0.56, 0.86]),
];
const HOUSES: [&str; 12] = [
    "Varn", "Hohenau", "Lindqvist", "Morrow", "Kallas", "Brandt", "Sarov", "Dunn", "Hale", "Vesk", "Lorne", "Istvan",
];
const TOWN_A: [&str; 20] = [
    "Ald", "Bran", "Carn", "Dor", "Eld", "Fal", "Grim", "Har", "Isen", "Kel", "Lor", "Mar", "Nor", "Os", "Rav", "Stan",
    "Tor", "Ul", "Wes", "Vin",
];
const TOWN_B: [&str; 16] = [
    "burg", "ford", "heim", "stad", "wick", "mark", "holm", "berg", "ton", "gard", "mouth", "field", "haven", "bach",
    "moor", "dale",
];

impl Sim {
    pub fn new(seed: u32, nations: u8) -> Sim {
        let nations = nations.clamp(2, 12);
        let map = Arc::new(Map::generate(seed, nations as usize));
        let mut rng = Rng::new(seed ^ 0x5EED);
        let mut used: Vec<String> = vec![];
        let provs: Vec<Province> = (0..map.towns.len())
            .map(|p| {
                let name = loop {
                    let n = format!("{}{}", TOWN_A[rng.below(20)], TOWN_B[rng.below(16)]);
                    if !used.contains(&n) {
                        used.push(n.clone());
                        break n;
                    }
                };
                let cap = map.capitals.contains(&(p as u8));
                let owner = map.nation_of[p];
                Province {
                    name,
                    owner,
                    controller: owner,
                    pos: map.towns[p],
                    pop: if cap { 1500.0 } else { rng.range(450.0, 800.0) },
                    stock: if cap { [120.0, 60.0, 40.0, 130.0, 160.0] } else { [35.0, 15.0, 0.0, 0.0, 0.0] },
                    incoming: Default::default(),
                    sites: vec![],
                    smithy: cap as u8,
                    barracks: cap as u8,
                    tower: cap as u8,
                    market: 0,
                    build: None,
                    capture: 0.0,
                    capturer: NONE,
                    hungry: false,
                    muster: vec![],
                    tower_cd: 0,
                }
            })
            .collect();
        let nat = (0..nations as usize)
            .map(|i| {
                let (ra, ha) = (22 + rng.below(35) as u16, 3 + rng.below(20) as u16);
                let ruler = realm::person(&mut rng, ra, "");
                let heir = realm::person(&mut rng, ha, &ruler.name);
                Nation {
                    name: NATION_NAMES[i].0.into(),
                    color: NATION_NAMES[i].1,
                    alive: true,
                    human: None,
                    capital: map.capitals[i],
                    ruler,
                    heir,
                    house: HOUSES[i].into(),
                    stability: 65.0,
                    tax: 1,
                    tech: [0; 3],
                    focus: rng.below(3) as u8,
                    research: 0.0,
                    rel: vec![Rel::default(); nations as usize],
                    offers: vec![],
                    raised: 0,
                    ai_next: i as u32 * 3,
                }
            })
            .collect();
        let mut s = Sim {
            seed,
            n_nations: nations,
            tick: 0,
            rng,
            bodies: vec![],
            free: vec![],
            arrows: vec![],
            drops: vec![],
            wagons: vec![],
            sites: vec![],
            provs,
            regs: vec![],
            nations: nat,
            map: Some(map.clone()),
            events: vec![],
            grid: Default::default(),
        };
        for (i, sp) in map.sites.iter().enumerate() {
            s.provs[sp.prov as usize].sites.push(i as u32);
            s.sites.push(Site {
                prov: sp.prov,
                kind: sp.kind,
                pos: sp.pos,
                level: 1,
                pile: 0.0,
                workers: vec![],
                wagons_out: 0,
            });
        }
        for n in 0..nations {
            let cap = s.nations[n as usize].capital as usize;
            let c = s.provs[cap].pos;
            for (k, kind) in [Kind::Spear, Kind::Sword, Kind::Archer, Kind::Cavalry].into_iter().enumerate() {
                let r = s.raise(n, kind, c);
                let (pos, dir) = s.free_camp(cap, r).unwrap_or((s.line_pos(c, v2(0.0, 1.0), k, 4), v2(0.0, 1.0)));
                let size = kind.regiment().0 as usize;
                let g = &mut s.regs[r as usize];
                (g.pos, g.dir, g.want_dir) = (pos, dir, dir);
                for m in 0..size {
                    let b = s.spawn(kind, n, r as u32, pos + Sim::slot(kind, m, size, dir));
                    s.regs[r as usize].members.push(b);
                }
            }
        }
        for p in 0..s.provs.len() {
            for _ in 0..6 {
                s.daily_town_staff(p);
            }
        }
        s
    }

    fn daily_town_staff(&mut self, p: usize) {
        // Fill the yards before the first day so that the world starts alive.
        for k in 0..self.provs[p].sites.len() {
            let s = self.provs[p].sites[k] as usize;
            let at = self.sites[s].pos + self.rng.disc() * 14.0;
            let w = self.spawn(Kind::Worker, self.provs[p].owner, s as u32, at);
            self.sites[s].workers.push(w);
        }
    }

    fn raise(&mut self, n: u8, kind: Kind, pos: V2) -> u16 {
        self.nations[n as usize].raised += 1;
        let r = Regiment {
            alive: true,
            nation: n,
            kind,
            num: self.nations[n as usize].raised,
            max: kind.regiment().0,
            members: vec![],
            pos,
            dir: v2(0.0, 1.0),
            want_dir: v2(0.0, 1.0),
            order: Order::Hold,
            path: vec![],
            at: 0,
            morale: 80.0,
            supply: 60.0,
            supply_coming: false,
            routing: false,
            pace: 99.0,
            engaged: false,
            foe: u16::MAX,
            kills: 0,
        };
        let free = (0..self.regs.len()).find(|i| {
            !self.regs[*i].alive && !self.wagons.iter().any(|w| w.alive && w.dest == Dest::Regiment(*i as u16))
        });
        if let Some(i) = free {
            // Orders to attack the unit that used this slot must not carry over.
            for o in &mut self.regs {
                if o.order == Order::Attack(i as u16) {
                    o.order = Order::Hold;
                }
                if o.foe == i as u16 {
                    o.foe = u16::MAX;
                }
            }
            self.regs[i] = r;
            i as u16
        } else {
            self.regs.push(r);
            self.regs.len() as u16 - 1
        }
    }

    /// Test helper: put a full regiment on the field, attacking towards `at` from one side.
    pub fn muster_at(&mut self, n: u8, kind: Kind, at: V2, side: f32, k: usize) -> u32 {
        let r = self.raise(n, kind, at);
        let size = kind.regiment().0 as usize;
        let pos = at + v2(((k % 8) as f32 - 3.5) * 24.0, side * (40.0 + (k / 8) as f32 * 12.0));
        let dir = v2(0.0, -side);
        for m in 0..size {
            let b = self.spawn(kind, n, r as u32, pos + Sim::slot(kind, m, size, dir));
            self.regs[r as usize].members.push(b);
        }
        let g = &mut self.regs[r as usize];
        g.pos = pos;
        g.dir = dir;
        size as u32
    }

    /// Place unit `k` of `n` in a battle line centred on `to`, four abreast.
    pub fn line_pos(&self, to: V2, dir: V2, k: usize, n: usize) -> V2 {
        let row = k / 4;
        let wide = (n - row * 4).min(4);
        let x = ((k % 4) as f32 - (wide as f32 - 1.0) * 0.5) * 25.0;
        let p = to + dir.right() * x - dir * (row as f32 * 14.0);
        if self.map().walkable(p) {
            p
        } else {
            to
        }
    }

    /// Everything a snapshot needs to come back to life: the map is rebuilt from the seed.
    pub fn save(&self) -> Vec<u8> {
        postcard::to_stdvec(self).expect("state is always serialisable")
    }
    pub fn load(bytes: &[u8]) -> Option<Sim> {
        let mut s: Sim = postcard::from_bytes(bytes).ok()?;
        if !(2..=12).contains(&s.n_nations) {
            return None;
        }
        s.map = Some(Arc::new(Map::generate(s.seed, s.n_nations as usize)));
        Some(s)
    }

    /// Checksum used to detect a PC that has drifted from the others.
    pub fn checksum(&self) -> u64 {
        let mut h = 0xcbf2_9ce4_8422_2325u64 ^ self.tick as u64;
        let mut add = |v: u32| {
            h = (h ^ v as u64).wrapping_mul(0x0000_0100_0000_01B3);
            h ^= h >> 29;
        };
        for b in self.bodies.iter().filter(|b| b.alive) {
            add(b.pos.x.to_bits());
            add(b.pos.y.to_bits());
            add(b.vel.x.to_bits());
            add(b.hp.to_bits());
        }
        for p in &self.provs {
            add(p.owner as u32 | (p.controller as u32) << 8);
            add(p.pop.to_bits());
            for s in p.stock {
                add(s.to_bits());
            }
        }
        for r in &self.regs {
            add(r.morale.to_bits());
            add(r.supply.to_bits());
        }
        for n in &self.nations {
            add(n.research.to_bits());
            add(n.stability.to_bits());
        }
        add(self.arrows.len() as u32);
        add(self.rng.clone().next());
        h
    }

    /// Advance one tick (a tenth of a second at normal speed).
    pub fn step(&mut self, orders: &[(u8, Cmd)]) {
        self.events.clear();
        for (n, c) in orders {
            self.apply(*n, c.clone());
        }
        self.run_ai();
        self.update_regiments();
        self.update_workers();
        self.update_wagons();
        self.physics();
        self.update_towns();
        // Daily work is spread over the day, a slice per tick.
        let slice = (self.tick % DAY) as usize;
        for p in (slice..self.provs.len()).step_by(DAY as usize) {
            self.daily_town(p);
        }
        for r in (slice..self.regs.len()).step_by(DAY as usize) {
            self.daily_regiment(r);
        }
        for n in (slice..self.nations.len()).step_by(DAY as usize) {
            self.daily_nation(n as u8);
        }
        if slice == 0 {
            self.drops.iter_mut().for_each(|d| d.days = d.days.saturating_sub(1));
            self.drops.retain(|d| d.days > 0);
        }
        self.tick += 1;
    }

    fn own_reg(&self, n: u8, r: u16) -> bool {
        self.regs.get(r as usize).is_some_and(|g| g.alive && g.nation == n && !g.members.is_empty())
    }
    fn own_prov(&self, n: u8, p: u8) -> bool {
        self.provs.get(p as usize).is_some_and(|q| q.controller == n)
    }
    /// Spend gold that is physically in the capital.
    fn pay(&mut self, n: u8, gold: f32) -> bool {
        if self.treasury(n) < gold {
            return false;
        }
        let cap = self.nations[n as usize].capital as usize;
        self.provs[cap].stock[GOLD] -= gold;
        true
    }

    /// Why an order cannot be carried out, in words for the player. The interface asks this too.
    pub fn refusal(&self, n: u8, c: &Cmd) -> Option<String> {
        let say = |s: &str| Some(s.to_string());
        let nations = self.nations.len();
        match c {
            Cmd::Recruit { prov, kind } => {
                if !kind.is_soldier() || !self.own_prov(n, *prov) {
                    return say("Not our town");
                }
                let p = &self.provs[*prov as usize];
                let (men, gold) = kind.regiment();
                if p.barracks == 0 {
                    say("Needs barracks")
                } else if p.stock[ARMS] < men as f32 {
                    Some(format!("Needs {men} arms in {}, has {:.0}", p.name, p.stock[ARMS]))
                } else if p.pop < men as f32 + 100.0 {
                    say("Too few people")
                } else if p.muster.len() >= 4 {
                    say("Barracks are full")
                } else if self.regs.iter().filter(|r| r.alive).count() >= 4000 {
                    say("Too many regiments")
                } else if self.treasury(n) < gold {
                    Some(format!("Needs {gold:.0} gold"))
                } else {
                    None
                }
            }
            Cmd::Build { prov, what } => {
                if !self.own_prov(n, *prov) {
                    return say("Not our town");
                }
                let p = &self.provs[*prov as usize];
                let lvl = self.level(*prov as usize, *what);
                if p.build.is_some() {
                    say("Already building here")
                } else if lvl == NONE {
                    say("No such land here")
                } else if lvl >= MAX_LEVEL {
                    say("Fully upgraded")
                } else if self.treasury(n) < what.cost(lvl).0 {
                    Some(format!("Needs {:.0} gold", what.cost(lvl).0))
                } else {
                    None
                }
            }
            Cmd::War { on } => {
                if *on as usize >= nations || *on == n || !self.nations[*on as usize].alive {
                    return say("No such nation");
                }
                let r = &self.nations[n as usize].rel[*on as usize];
                if r.war {
                    say("Already at war")
                } else if r.ally {
                    say("We are allies")
                } else if self.tick < r.truce_until {
                    Some(format!("Truce for {} more days", (r.truce_until - self.tick) / DAY))
                } else {
                    None
                }
            }
            Cmd::Propose { to, deal } => {
                if *to as usize >= nations || *to == n || !self.nations[*to as usize].alive {
                    return say("No such nation");
                }
                let r = &self.nations[n as usize].rel[*to as usize];
                match (deal, r.war, r.ally) {
                    (Deal::Alliance, false, false) | (Deal::WhitePeace | Deal::Demand | Deal::Concede, true, _) => None,
                    _ => say("Not possible now"),
                }
            }
            _ => None,
        }
    }

    /// Building level, or NONE when the province has no land for it.
    pub fn level(&self, p: usize, b: Building) -> u8 {
        let pr = &self.provs[p];
        match b {
            Building::Smithy => pr.smithy,
            Building::Barracks => pr.barracks,
            Building::Tower => pr.tower,
            Building::Market => pr.market,
            _ => pr
                .sites
                .iter()
                .map(|s| &self.sites[*s as usize])
                .find(|s| Some(s.kind) == b.site())
                .map_or(NONE, |s| s.level),
        }
    }

    /// Carry out an order. Orders arrive over the network, so nothing in them is trusted.
    pub fn apply(&mut self, n: u8, cmd: Cmd) {
        if let Cmd::Control { nation, player } = cmd {
            if let Some(nat) = self.nations.get_mut(nation as usize) {
                nat.human = player;
            }
            return;
        }
        if n as usize >= self.nations.len() || !self.nations[n as usize].alive || self.refusal(n, &cmd).is_some() {
            return;
        }
        match cmd {
            Cmd::Control { .. } => {}
            Cmd::Move { mut regs, to, dir } => {
                if !to.finite() || !dir.finite() {
                    return;
                }
                regs.truncate(256);
                regs.retain(|r| self.own_reg(n, *r) && !self.regs[*r as usize].routing);
                let to = v2(to.x.clamp(0.0, map::SIZE), to.y.clamp(0.0, map::SIZE));
                let dir = dir.norm_or(v2(0.0, 1.0));
                // Archers stand behind the infantry, horse on the last rank's flanks.
                regs.sort_by_key(|r| (self.regs[*r as usize].kind as u8, *r));
                regs.dedup();
                // One army, one speed: horse and archers do not run ahead of the spears.
                let pace = regs.iter().map(|r| self.regs[*r as usize].kind.stats().speed).fold(99.0, f32::min);
                for (k, r) in regs.iter().enumerate() {
                    self.regs[*r as usize].pace = pace;
                    let p = self.line_pos(to, dir, k, regs.len());
                    self.order_move(*r, p, dir);
                }
            }
            Cmd::Attack { mut regs, target } => {
                regs.truncate(256);
                let Some(t) = self.regs.get(target as usize) else { return };
                if !t.alive || !self.at_war(n, t.nation) {
                    return;
                }
                for r in regs {
                    if self.own_reg(n, r) && !self.regs[r as usize].routing {
                        let g = &mut self.regs[r as usize];
                        g.order = Order::Attack(target);
                        g.path.clear();
                        g.at = 0;
                    }
                }
            }
            Cmd::Halt { mut regs } => {
                regs.truncate(256);
                for r in regs {
                    if self.own_reg(n, r) && !self.regs[r as usize].routing {
                        let g = &mut self.regs[r as usize];
                        g.order = Order::Hold;
                        g.path.clear();
                    }
                }
            }
            Cmd::Disband { reg } => {
                if self.own_reg(n, reg) {
                    let (pos, men) = (self.regs[reg as usize].pos, self.regs[reg as usize].members.len());
                    self.disband(reg as usize);
                    if let Some(t) = self.nearest_town(pos, n) {
                        if let Some(p) = self.provs.iter_mut().find(|p| p.pos == t) {
                            p.pop += men as f32;
                        }
                    }
                }
            }
            Cmd::Recruit { prov, kind } => {
                let (men, gold) = kind.regiment();
                if self.pay(n, gold) {
                    let p = prov as usize;
                    self.provs[p].stock[ARMS] -= men as f32;
                    let dir = v2(0.0, 1.0);
                    let at = self.line_pos(self.provs[p].pos, dir, self.provs[p].muster.len(), 4);
                    let r = self.raise(n, kind, at);
                    if let Some((pos, dir)) = self.free_camp(p, r) {
                        let g = &mut self.regs[r as usize];
                        (g.pos, g.dir, g.want_dir) = (pos, dir, dir);
                    }
                    self.provs[p].muster.push((r, men));
                }
            }
            Cmd::Build { prov, what } => {
                let (gold, wood, days) = what.cost(self.level(prov as usize, what));
                if self.pay(n, gold) {
                    self.provs[prov as usize].build = Some(Project { what, wood_left: wood, days_left: days });
                }
            }
            Cmd::Ship { from, to, good, amt } => {
                if self.own_prov(n, from) && self.own_prov(n, to) && (good as usize) < GOODS && amt.is_finite() {
                    self.ship(from as usize, to as usize, good as usize, amt);
                }
            }
            Cmd::Tax { level } => self.nations[n as usize].tax = level.min(2),
            Cmd::Focus { tech } => self.nations[n as usize].focus = tech.min(2),
            Cmd::War { on } => {
                self.declare_war(n, on);
            }
            Cmd::BreakAlliance { with } => {
                if (with as usize) < self.nations.len() && self.nations[n as usize].rel[with as usize].ally {
                    let until = self.tick + DAY * 60;
                    for (x, y) in [(n, with), (with, n)] {
                        let r = &mut self.nations[x as usize].rel[y as usize];
                        r.ally = false;
                        r.opinion -= 60;
                        r.truce_until = until;
                    }
                    let (a, b) = (&self.nations[n as usize].name, &self.nations[with as usize].name);
                    let text = format!("{a} broke its alliance with {b}");
                    self.news(NONE, None, false, text);
                }
            }
            Cmd::Propose { to, deal } => {
                let expires = self.tick + DAY * 40;
                let human = self.nations[to as usize].human.is_some();
                let text = format!("{} sent us an offer", self.nations[n as usize].name);
                let o = &mut self.nations[to as usize].offers;
                let fresh = !o.iter().any(|o| o.from == n && o.deal == deal);
                o.retain(|o| o.from != n);
                o.push(Offer { from: n, deal, expires });
                if human && fresh {
                    self.news(to, None, true, text);
                }
            }
            Cmd::Answer { from, accept } => {
                let o = &mut self.nations[n as usize].offers;
                if let Some(k) = o.iter().position(|o| o.from == from) {
                    let deal = o.remove(k).deal;
                    if accept {
                        self.accept_deal(from, n, deal);
                    } else {
                        let text = format!("{} refused our offer", self.nations[n as usize].name);
                        self.news(from, None, false, text);
                    }
                }
            }
        }
    }
}
pub use state::Sim;
