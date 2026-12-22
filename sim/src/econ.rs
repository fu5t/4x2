//! The physical economy. Goods only exist in a pile, in someone's hands, on a wagon, in a town or on the ground.
use crate::map::SiteKind;
use crate::math::*;
use crate::state::*;

const WORKERS_PER_LEVEL: usize = 6;
const LOAD: f32 = 24.0;

impl Sim {
    fn site_good(kind: SiteKind) -> usize {
        match kind {
            SiteKind::Farm => FOOD,
            SiteKind::Lumber => WOOD,
            SiteKind::Mine => IRON,
        }
    }

    /// Spot in the field, wood or mine face where a worker does the next stretch of work.
    fn work_spot(&self, site: usize, worker: u32) -> V2 {
        let s = &self.sites[site];
        let map = self.map.as_ref().expect("map");
        for k in 0..6 {
            let mut rng = Rng::new(hash(worker, self.tick, k));
            let d = rng.disc();
            let p = s.pos
                + match s.kind {
                    SiteKind::Farm => d * 24.0,
                    SiteKind::Lumber => d.norm_or(v2(1.0, 0.0)) * rng.range(15.0, 32.0),
                    SiteKind::Mine => d.norm_or(v2(1.0, 0.0)) * rng.range(8.0, 13.0),
                };
            if map.walkable(p) {
                return p;
            }
        }
        s.pos
    }

    /// Workers: walk out, work, carry the load back on foot, drop it on the pile.
    pub fn update_workers(&mut self) {
        for s in 0..self.sites.len() {
            for w in 0..self.sites[s].workers.len() {
                let id = self.sites[s].workers[w];
                let b = &self.bodies[id as usize];
                let near = b.pos.dist(b.goal) < 1.6;
                match b.state {
                    0 if near => {
                        let b = &mut self.bodies[id as usize];
                        b.state = 1;
                        b.timer = 70;
                    }
                    1 => {
                        let (good, yard) = (Self::site_good(self.sites[s].kind), self.sites[s].pos);
                        let off = Rng::new(id).disc() * 2.5;
                        let b = &mut self.bodies[id as usize];
                        b.timer = b.timer.saturating_sub(1);
                        if b.timer == 0 {
                            b.state = 2;
                            b.carry = good as u8 + 1;
                            b.goal = yard + off;
                        }
                    }
                    2 if near => {
                        let kind = self.sites[s].kind;
                        let n = &self.nations[self.provs[self.sites[s].prov as usize].controller as usize];
                        let tech = 1.0 + n.tech[1] as f32 * 0.1;
                        let load = match kind {
                            SiteKind::Farm => 3.6,
                            SiteKind::Lumber => 1.6,
                            SiteKind::Mine => 1.4,
                        } * tech;
                        self.sites[s].pile = (self.sites[s].pile + load).min(200.0);
                        let spot = self.work_spot(s, id);
                        let b = &mut self.bodies[id as usize];
                        b.carry = 0;
                        b.state = 0;
                        b.goal = spot;
                    }
                    _ => {}
                }
            }
            // The yard's wagon leaves with a full load.
            let st = &self.sites[s];
            if st.wagons_out <= st.level && st.pile >= LOAD * 0.6 && (self.tick as usize + s) % 10 == 0 {
                let (prov, pos, good, amt) = (st.prov, st.pos, Self::site_good(st.kind), st.pile.min(LOAD));
                let nation = self.provs[prov as usize].controller;
                if self.send_wagon(nation, pos, Dest::Town(prov), good, amt, s as u32) {
                    self.sites[s].pile -= amt;
                    self.sites[s].wagons_out += 1;
                }
            }
        }
    }

    pub fn send_wagon(&mut self, nation: u8, from: V2, dest: Dest, good: usize, amt: f32, home: u32) -> bool {
        let map = self.map();
        let to = match dest {
            Dest::Town(t) => self.provs[t as usize].pos,
            Dest::Regiment(r) => self.regs[r as usize].pos,
        };
        let path = map.path(from, to);
        if path.is_empty() {
            return false;
        }
        let slot = self.wagons.iter().position(|w| !w.alive).unwrap_or(self.wagons.len());
        let at = from + self.rng.disc() * 2.0;
        let body = self.spawn(Kind::Wagon, nation, slot as u32, at);
        self.bodies[body as usize].carry = good as u8 + 1;
        let w = Wagon { alive: true, body, dest, home, returning: false, good: good as u8, amt, path, at: 0, born: self.tick, moved: self.tick };
        if slot == self.wagons.len() {
            self.wagons.push(w)
        } else {
            self.wagons[slot] = w
        }
        if let Dest::Town(t) = dest {
            self.provs[t as usize].incoming[good] += amt;
        }
        true
    }

    pub fn update_wagons(&mut self) {
        let map = self.map();
        for i in 0..self.wagons.len() {
            if !self.wagons[i].alive {
                continue;
            }
            let w = &self.wagons[i];
            let bi = w.body as usize;
            let pos = self.bodies[bi].pos;
            // A supply wagon keeps following a regiment that marches on.
            if let Dest::Regiment(r) = w.dest {
                let reg = &self.regs[r as usize];
                if !reg.alive || reg.nation != self.bodies[bi].nation {
                    if let Some(t) = (0..self.provs.len())
                        .filter(|t| self.provs[*t].controller == self.bodies[bi].nation)
                        .min_by_key(|t| self.provs[*t].pos.dist(pos) as u32)
                    {
                        let path = map.path(pos, self.provs[t].pos);
                        let (g, a) = (w.good as usize, w.amt);
                        self.provs[t].incoming[g] += a;
                        let w = &mut self.wagons[i];
                        w.dest = Dest::Town(t as u8);
                        w.path = path;
                        w.at = 0;
                    } else {
                        self.bodies[bi].hp = 0.0;
                    }
                    continue;
                }
                if reg.pos.dist(pos) < 16.0 {
                    let days = w.amt / (reg.members.len().max(1) as f32 * 0.01);
                    let reg = &mut self.regs[r as usize];
                    reg.supply = (reg.supply + days).min(75.0);
                    reg.supply_coming = false;
                    self.remove_wagon(i);
                    continue;
                }
                if (self.tick as usize + i) % 50 == 0 {
                    let path = map.path(pos, reg.pos);
                    let w = &mut self.wagons[i];
                    w.path = path;
                    w.at = 0;
                }
            }
            let w = &self.wagons[i];
            if (w.at as usize) < w.path.len() {
                let p = w.path[w.at as usize];
                let last = w.at as usize + 1 == w.path.len();
                let dir = (p - pos).norm_or(self.bodies[bi].face);
                // Keep right, so that traffic in both directions can pass.
                let lane = if last { p } else { p + dir.right() * 1.7 };
                self.bodies[bi].goal = pos + (lane - pos).clamp_len(9.0);
                // Goods are handed over at the edge of the square, which may be full of soldiers.
                let near = match (last, w.returning) {
                    (false, _) => 6.5,
                    (true, true) => 7.0,
                    (true, false) => 14.0,
                };
                // Pushed past a waypoint: go on to the next one instead of turning back.
                let passed = !last && {
                    let q = w.path[w.at as usize + 1];
                    pos.dist(q) < p.dist(q)
                };
                let there = !w.returning && w.path.last().is_some_and(|e| pos.dist(*e) < 14.0);
                if there {
                    self.wagons[i].at = self.wagons[i].path.len() as u16;
                } else if pos.dist(p) < near || passed {
                    self.wagons[i].at += 1;
                    self.wagons[i].moved = self.tick;
                } else if self.tick - w.moved > 200 {
                    let end = w.path[w.path.len() - 1];
                    let path = map.path(pos, end);
                    let w = &mut self.wagons[i];
                    w.path = path;
                    w.at = 0;
                    w.moved = self.tick;
                }
                continue;
            }
            // Arrived.
            if self.wagons[i].returning {
                let home = self.wagons[i].home as usize;
                self.sites[home].wagons_out -= 1;
                self.remove_wagon(i);
            } else if let Dest::Town(t) = self.wagons[i].dest {
                let (g, a, home) = (self.wagons[i].good as usize, self.wagons[i].amt, self.wagons[i].home);
                let t = t as usize;
                self.provs[t].stock[g] += a;
                self.provs[t].incoming[g] = (self.provs[t].incoming[g] - a).max(0.0);
                if home == NIL {
                    self.remove_wagon(i);
                } else {
                    let path = map.path(pos, self.sites[home as usize].pos);
                    let w = &mut self.wagons[i];
                    w.amt = 0.0;
                    w.returning = true;
                    w.path = path;
                    w.at = 0;
                    self.bodies[bi].carry = 0;
                }
            }
        }

        // Soldiers standing near spilled cargo pick it up.
        if self.tick % 10 == 0 {
            for d in 0..self.drops.len() {
                let (pos, good, amt) = (self.drops[d].pos, self.drops[d].good as usize, self.drops[d].amt);
                let Some(r) = self.regs.iter().position(|r| {
                    r.alive && !r.routing && !r.members.is_empty() && r.pos.dist(pos) < 14.0
                }) else {
                    continue;
                };
                let nation = self.regs[r].nation;
                if good == FOOD {
                    let days = amt / (self.regs[r].members.len() as f32 * 0.01);
                    self.regs[r].supply = (self.regs[r].supply + days).min(75.0);
                } else {
                    let home = self
                        .nearest_town(pos, nation)
                        .and_then(|t| self.provs.iter().position(|p| p.pos == t));
                    if let Some(t) = home {
                        self.send_wagon(nation, pos, Dest::Town(t as u8), good, amt, NIL);
                    }
                }
                self.drops[d].amt = 0.0;
                self.news(nation, Some(pos), false, format!("Captured {:.0} {}", amt, GOOD_NAMES[good]));
            }
            self.drops.retain(|d| d.amt > 0.0);
        }
    }

    fn remove_wagon(&mut self, i: usize) {
        self.wagons[i].alive = false;
        let b = self.wagons[i].body;
        self.bodies[b as usize].alive = false;
        self.free.push(b);
    }

    /// The wagon was destroyed: the cargo spills where it stood.
    pub fn wagon_lost(&mut self, i: usize, pos: V2) {
        let w = self.wagons[i].clone();
        self.wagons[i].alive = false;
        if w.home != NIL {
            self.sites[w.home as usize].wagons_out -= 1;
        }
        match w.dest {
            Dest::Regiment(r) => self.regs[r as usize].supply_coming = false,
            Dest::Town(t) if !w.returning => {
                let inc = &mut self.provs[t as usize].incoming[w.good as usize];
                *inc = (*inc - w.amt).max(0.0);
            }
            _ => {}
        }
        if w.amt > 0.0 {
            self.drops.push(Drop { pos, good: w.good, amt: w.amt, days: 60 });
        }
    }

    pub fn send_supply(&mut self, reg: usize, need: f32) {
        let (pos, nation) = (self.regs[reg].pos, self.regs[reg].nation);
        let amt = need * 40.0;
        let from = (0..self.provs.len())
            .filter(|p| self.provs[*p].controller == nation && self.provs[*p].stock[FOOD] > amt + 8.0)
            .min_by_key(|p| self.provs[*p].pos.dist(pos) as u32);
        if let Some(p) = from {
            let at = self.provs[p].pos;
            if self.send_wagon(nation, at, Dest::Regiment(reg as u16), FOOD, amt, NIL) {
                self.provs[p].stock[FOOD] -= amt;
                self.regs[reg].supply_coming = true;
            }
        }
    }

    /// How much of each good a town wants to keep in store.
    pub fn wanted(&self, p: usize) -> Stock {
        let pr = &self.provs[p];
        let cap = self.nations[pr.controller as usize].capital as usize == p;
        let build = pr.build.as_ref().map_or(0.0, |b| b.wood_left);
        [
            pr.pop / 1000.0 * 25.0 + if cap { 160.0 } else { pr.barracks as f32 * 30.0 },
            build + if pr.smithy > 0 { 15.0 } else { 0.0 },
            if pr.smithy > 0 { 20.0 * pr.smithy as f32 } else { 0.0 },
            if pr.barracks > 0 { 70.0 } else { 0.0 },
            0.0,
        ]
    }

    pub fn daily_town(&mut self, p: usize) {
        let n = self.provs[p].controller as usize;
        let nat = &self.nations[n];
        let (tax, tech) = (nat.tax, nat.tech);
        let steward = nat.ruler.steward as f32;
        let calm = 0.5 + nat.stability * 0.005;
        let greed = if nat.ruler.quirk == Trait::Greedy { 1.1 } else { 1.0 };
        let is_cap = nat.capital as usize == p;
        let occupied = self.provs[p].owner != self.provs[p].controller;
        let pr = &mut self.provs[p];

        let need = pr.pop / 1000.0 * 1.3;
        let eaten = need.min(pr.stock[FOOD]);
        pr.stock[FOOD] -= eaten;
        pr.hungry = eaten < need * 0.95;
        let levels = pr.smithy + pr.barracks + pr.market + pr.tower;
        let room = 900.0 + levels as f32 * 120.0 + if is_cap { 900.0 } else { 0.0 };
        if pr.hungry {
            pr.pop *= 0.995;
        } else {
            let rate = [0.0022, 0.0015, 0.0007][tax as usize];
            pr.pop += pr.pop * rate * (1.0 - pr.pop / room);
        }
        pr.pop = pr.pop.max(80.0);

        let rate = [0.6, 1.0, 1.5][tax as usize];
        let mut gold = pr.pop / 1000.0 * rate * calm * greed;
        gold *= 1.0 + pr.market as f32 * 0.35 + tech[2] as f32 * 0.1 + steward * 0.02;
        if occupied {
            gold *= 0.4;
        }
        pr.stock[GOLD] += gold;

        // Smiths turn one iron and one wood into arms.
        let made = (pr.smithy as f32 * 1.5).min(pr.stock[IRON]).min(pr.stock[WOOD]);
        pr.stock[IRON] -= made;
        pr.stock[WOOD] -= made;
        pr.stock[ARMS] += made * (1.0 + tech[0] as f32 * 0.1);
        for g in [FOOD, WOOD, IRON, ARMS] {
            pr.stock[g] = pr.stock[g].min(500.0);
        }

        if let Some(b) = &mut pr.build {
            let use_ = b.wood_left.min(pr.stock[WOOD]).min(6.0);
            pr.stock[WOOD] -= use_;
            b.wood_left -= use_;
            // Work only goes on while there is timber on the site.
            if use_ > 0.0 || b.wood_left <= 0.0 {
                b.days_left -= 1.0;
            }
            if b.wood_left <= 0.0 && b.days_left <= 0.0 {
                let what = b.what;
                pr.build = None;
                match what {
                    Building::Smithy => pr.smithy += 1,
                    Building::Barracks => pr.barracks += 1,
                    Building::Tower => pr.tower += 1,
                    Building::Market => pr.market += 1,
                    _ => {
                        let s = pr.sites.iter().copied().find(|s| Some(self.sites[*s as usize].kind) == what.site());
                        if let Some(s) = s {
                            self.sites[s as usize].level += 1
                        }
                    }
                }
                let (name, pos) = (self.provs[p].name.clone(), self.provs[p].pos);
                self.news(n as u8, Some(pos), false, format!("{what:?} finished in {name}"));
            }
        }

        // Sites hire until they are fully staffed.
        for k in 0..self.provs[p].sites.len() {
            let s = self.provs[p].sites[k] as usize;
            if self.sites[s].workers.len() < self.sites[s].level as usize * WORKERS_PER_LEVEL {
                let at = self.sites[s].pos + self.rng.disc() * 3.0;
                let w = self.spawn(Kind::Worker, n as u8, s as u32, at);
                self.sites[s].workers.push(w);
                let spot = self.work_spot(s, w);
                self.bodies[w as usize].goal = spot;
            }
        }

        // Taxes travel to the capital by wagon.
        let gold = self.provs[p].stock[GOLD];
        let cap = self.nations[n].capital;
        if !is_cap && gold >= 8.0 {
            let at = self.provs[p].pos;
            if self.send_wagon(n as u8, at, Dest::Town(cap), GOLD, gold, NIL) {
                self.provs[p].stock[GOLD] = 0.0;
            }
        }

        // Shortages are filled from the nearest town of ours with a surplus.
        let want = self.wanted(p);
        for g in [FOOD, WOOD, IRON, ARMS] {
            let have = self.provs[p].stock[g] + self.provs[p].incoming[g];
            if have >= want[g] * 0.7 || want[g] < 1.0 {
                continue;
            }
            let here = self.provs[p].pos;
            let from = (0..self.provs.len())
                .filter(|q| *q != p && self.provs[*q].controller as usize == n)
                .filter(|q| self.provs[*q].stock[g] - self.wanted(*q)[g] >= 8.0)
                .min_by_key(|q| self.provs[*q].pos.dist(here) as u32);
            if let Some(q) = from {
                let spare = self.provs[q].stock[g] - self.wanted(q)[g];
                self.ship(q, p, g, spare.min(want[g] - have));
            }
        }
    }

    pub fn ship(&mut self, from: usize, to: usize, good: usize, amt: f32) {
        let amt = amt.min(self.provs[from].stock[good]).min(LOAD * 2.0);
        if from == to || !(amt >= 1.0) {
            return;
        }
        let (n, at) = (self.provs[from].controller, self.provs[from].pos);
        if self.send_wagon(n, at, Dest::Town(to as u8), good, amt, NIL) {
            self.provs[from].stock[good] -= amt;
        }
    }
}
