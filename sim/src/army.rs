//! Regiments: formations, marching, morale, supply and occupation.
use crate::map::{NONE, TOWN_R};
use crate::math::*;
use crate::state::*;

const HUNT: f32 = 90.0;

impl Sim {
    pub fn reg_name(&self, r: u16) -> String {
        let r = &self.regs[r as usize];
        let k = match r.kind {
            Kind::Spear => "Spears",
            Kind::Sword => "Swords",
            Kind::Archer => "Archers",
            _ => "Horse",
        };
        format!("{}{} {}", r.num, ordinal(r.num), k)
    }

    /// Where man `i` of `n` stands, relative to the regiment's centre and facing `dir`.
    pub fn slot(kind: Kind, i: usize, n: usize, dir: V2) -> V2 {
        let gap = if kind == Kind::Cavalry { 2.6 } else { 1.35 };
        let ranks = if n > 30 { 4 } else { 3 };
        let files = n.div_ceil(ranks).max(1);
        let (f, r) = (i % files, i / files);
        let x = (f as f32 - (files as f32 - 1.0) * 0.5) * gap;
        let y = ((ranks as f32 - 1.0) * 0.5 - r as f32) * gap * 1.15;
        dir.right() * x + dir * y
    }

    pub fn order_move(&mut self, reg: u16, to: V2, dir: V2) {
        let map = self.map();
        let r = &self.regs[reg as usize];
        let path = map.path(r.pos, to);
        let r = &mut self.regs[reg as usize];
        if path.is_empty() {
            return;
        }
        r.want_dir = dir;
        r.path = path;
        r.at = 0;
        r.order = Order::Move;
    }

    pub fn update_regiments(&mut self) {
        let map = self.map();
        // Broad phase between regiments, so that peaceful soldiers never search for enemies.
        if self.tick % 5 == 0 {
            let heads: Vec<(bool, u8, V2)> =
                self.regs.iter().map(|r| (r.alive && !r.members.is_empty(), r.nation, r.pos)).collect();
            let wagons: Vec<(u8, V2)> = self
                .wagons
                .iter()
                .filter(|w| w.alive)
                .map(|w| {
                    let b = &self.bodies[w.body as usize];
                    (b.nation, b.pos)
                })
                .collect();
            for i in 0..self.regs.len() {
                if !heads[i].0 {
                    continue;
                }
                let (_, n, p) = heads[i];
                let mut best = (HUNT * HUNT, u16::MAX);
                for (j, h) in heads.iter().enumerate() {
                    let d = (h.2 - p).len2();
                    if h.0 && d < best.0 && self.at_war(n, h.1) {
                        best = (d, j as u16);
                    }
                }
                let prey = wagons.iter().any(|(wn, wp)| (*wp - p).len2() < 45.0 * 45.0 && self.at_war(n, *wn));
                let r = &mut self.regs[i];
                r.foe = best.1;
                r.engaged = best.1 != u16::MAX || prey;
            }
        }

        for i in 0..self.regs.len() {
            if !self.regs[i].alive || self.regs[i].members.is_empty() {
                continue;
            }
            // Attackers follow their target; archers stop at bow range.
            if let Order::Attack(t) = self.regs[i].order {
                let foe = &self.regs[t as usize];
                if !foe.alive || foe.members.is_empty() || !self.at_war(self.regs[i].nation, foe.nation) {
                    let r = &mut self.regs[i];
                    r.order = Order::Hold;
                    r.path.clear();
                } else {
                    let fp = foe.pos;
                    let r = &self.regs[i];
                    let d = fp.dist(r.pos);
                    let face = (fp - r.pos).norm_or(r.dir);
                    if r.kind == Kind::Archer && d < 62.0 {
                        let r = &mut self.regs[i];
                        r.path.clear();
                        r.want_dir = face;
                        r.dir = face;
                    } else if d < 60.0 {
                        let r = &mut self.regs[i];
                        r.path = vec![fp];
                        r.at = 0;
                        r.want_dir = face;
                    } else if (self.tick + i as u32 * 7) % 40 == 0 || r.path.is_empty() {
                        let path = map.path(r.pos, fp);
                        let r = &mut self.regs[i];
                        r.path = path;
                        r.at = 0;
                    }
                }
            }

            let r = &self.regs[i];
            let mut mid = V2::default();
            for m in &r.members {
                mid += self.bodies[*m as usize].pos;
            }
            let mid = mid * (1.0 / r.members.len() as f32);
            let r = &mut self.regs[i];
            if (r.at as usize) < r.path.len() {
                let limit = if r.order == Order::Move && !r.routing { r.pace } else { 99.0 };
                let mut speed = r.kind.stats().speed.min(limit) * 0.85;
                if r.routing {
                    speed *= 1.3;
                } else {
                    // The colours wait for stragglers, so units keep their shape.
                    let lag = mid.dist(r.pos);
                    speed *= (1.0 - (lag - 3.0) * 0.12).clamp(0.0, 1.0);
                }
                if map.road[crate::map::cell_of(r.pos)] {
                    speed *= 1.2;
                }
                let to = r.path[r.at as usize] - r.pos;
                let step = speed * DT;
                let d = to.len();
                if d <= step.max(1.0) {
                    r.at += 1;
                } else {
                    let dir = to * (1.0 / d);
                    r.pos += dir * step;
                    r.dir = r.dir.lerp(dir, 0.07).norm_or(dir);
                }
                if r.at as usize >= r.path.len() {
                    r.path.clear();
                    r.at = 0;
                    if r.order == Order::Move {
                        r.order = Order::Hold;
                    }
                    if r.want_dir.len2() > 0.1 {
                        r.dir = r.want_dir.norm_or(r.dir);
                    }
                }
            } else if r.engaged && mid.dist(r.pos) > 6.0 {
                // A pushed-back unit re-forms where its men are.
                r.pos = r.pos.lerp(mid, 0.05);
            }

            let calm = !r.engaged;
            r.morale += if calm { 0.12 } else { 0.01 };
            if r.supply <= 0.0 {
                r.morale -= 0.2;
            }
            r.morale = r.morale.clamp(0.0, 100.0);
            let (pos, routing, morale, nation) = (r.pos, r.routing, r.morale, r.nation);
            if !routing && morale < 14.0 {
                let to = self.nearest_town(pos, nation);
                let r = &mut self.regs[i];
                r.routing = true;
                r.order = Order::Move;
                r.pos = mid;
                r.path = to.map(|t| map.path(mid, t)).unwrap_or_default();
                r.at = 0;
                r.want_dir = V2::default();
                let name = self.reg_name(i as u16);
                self.news(nation, Some(pos), false, format!("{name} broke and is fleeing"));
                for j in 0..self.regs.len() {
                    let o = &mut self.regs[j];
                    if o.alive && o.nation == nation && j != i && o.pos.dist(pos) < 50.0 {
                        o.morale -= 6.0;
                    }
                }
            } else if routing && morale > 55.0 {
                let r = &mut self.regs[i];
                r.routing = false;
                r.order = Order::Hold;
                r.path.clear();
            }

            let r = &self.regs[i];
            let (n, pos, dir, kind) = (r.members.len(), r.pos, r.dir, r.kind);
            for k in 0..n {
                let m = self.regs[i].members[k] as usize;
                let mut goal = pos + Self::slot(kind, k, n, dir);
                // Nobody is posted inside a building: he stands at its wall instead.
                let room = kind.stats().radius + 0.3;
                let post = goal;
                self.each_solid(&map, post, |at, r| {
                    if goal.dist(at) < r + room {
                        goal = at + (goal - at).norm_or(dir) * (r + room);
                    }
                });
                self.bodies[m].goal = goal;
            }
        }
    }

    /// The first camp of town `p` that no other regiment stands on or marches to.
    pub fn free_camp(&self, p: usize, reg: u16) -> Option<(V2, V2)> {
        let map = self.map();
        let free = |at: V2| {
            self.regs.iter().enumerate().all(|(i, r)| {
                !r.alive || i == reg as usize || r.path.last().copied().unwrap_or(r.pos).dist(at) > 14.0
            })
        };
        map.camps[p].iter().copied().find(|c| free(c.0))
    }

    pub fn nearest_town(&self, p: V2, nation: u8) -> Option<V2> {
        self.provs
            .iter()
            .filter(|t| t.controller == nation)
            .map(|t| (t.pos.dist(p), t.pos))
            .fold(None, |a: Option<(f32, V2)>, b| if a.map_or(true, |a| b.0 < a.0) { Some(b) } else { a })
            .map(|x| x.1)
    }

    /// Soldiers walk out of the gate one at a time; towers shoot; towns change hands when held.
    pub fn update_towns(&mut self) {
        let map = self.map();
        for p in 0..self.provs.len() {
            if self.tick % 3 == 0 && !self.provs[p].muster.is_empty() {
                let (reg, left) = self.provs[p].muster[0];
                let (pos, pop) = (self.provs[p].pos, self.provs[p].pop);
                let alive = self.regs[reg as usize].alive;
                if alive && pop > 30.0 {
                    let (kind, nation) = (self.regs[reg as usize].kind, self.regs[reg as usize].nation);
                    let at = pos + self.rng.disc() * 3.0;
                    let b = self.spawn(kind, nation, reg as u32, at);
                    self.regs[reg as usize].members.push(b);
                    self.provs[p].pop -= 1.0;
                }
                if left <= 1 || !alive || pop <= 30.0 {
                    self.provs[p].muster.remove(0);
                    if self.regs[reg as usize].members.is_empty() {
                        self.regs[reg as usize].alive = false;
                    }
                } else {
                    self.provs[p].muster[0].1 = left - 1;
                }
            }

            let pr = &mut self.provs[p];
            pr.tower_cd = pr.tower_cd.saturating_sub(1);
            if pr.tower > 0 && pr.tower_cd == 0 {
                let (pos, own, lvl) = (pr.pos, pr.controller, pr.tower);
                pr.tower_cd = 14 / lvl.min(4);
                let mut seen = vec![];
                let range = 62.0;
                for r in &self.regs {
                    if r.alive && self.at_war(own, r.nation) && r.pos.dist(pos) < range + 20.0 {
                        for m in &r.members {
                            if self.bodies[*m as usize].pos.dist(pos) < range {
                                seen.push(*m);
                            }
                        }
                    }
                }
                if !seen.is_empty() {
                    let on = seen[self.rng.below(seen.len())];
                    let top = map.yards[p][0];
                    self.launch(&map, top, map.h(top) + 9.0, on, 20.0, own);
                }
            }
        }

        if self.tick % 10 != 0 {
            return;
        }
        // Occupation: attackers must stand in the town itself, while defenders may also hold the camps round it.
        for p in 0..self.provs.len() {
            let (pos, ctrl, owner) = (self.provs[p].pos, self.provs[p].controller, self.provs[p].owner);
            let mut count = [0u32; 64];
            let mut any = false;
            for r in &self.regs {
                if r.alive && !r.routing && r.pos.dist(pos) < 90.0 {
                    let friend = r.nation == ctrl || self.nations[ctrl as usize].rel[r.nation as usize].ally;
                    let reach = if friend { TOWN_R } else { 45.0 };
                    let c = r.members.iter().filter(|m| self.bodies[**m as usize].pos.dist(pos) < reach).count();
                    count[r.nation as usize] += c as u32;
                    any |= c > 0 && self.at_war(r.nation, ctrl);
                }
            }
            let mut def = 0;
            let mut top = (0u32, NONE);
            if any {
                for n in 0..self.nations.len() {
                    if n as u8 == ctrl || self.nations[ctrl as usize].rel[n].ally {
                        def += count[n];
                    } else if self.at_war(n as u8, ctrl) && count[n] > top.0 {
                        top = (count[n], n as u8);
                    }
                }
            }
            let walls = self.provs[p].tower as f32;
            let pr = &mut self.provs[p];
            if top.0 >= 8 && top.0 > def * 2 {
                if pr.capturer != top.1 {
                    pr.capturer = top.1;
                    pr.capture = 0.0;
                }
                pr.capture += (3.0 + (top.0 as f32 * 0.05).min(5.0)) / (1.0 + walls * 0.7);
                if pr.capture >= 100.0 {
                    pr.capture = 0.0;
                    pr.capturer = NONE;
                    // Freeing an ally's town gives it back to the ally.
                    let by = if owner != top.1 && self.nations[top.1 as usize].rel[owner as usize].ally {
                        owner
                    } else {
                        top.1
                    };
                    self.take_town(p, by);
                }
            } else if pr.capture > 0.0 {
                pr.capture = (pr.capture - 4.0).max(0.0);
            }
        }
    }

    pub fn take_town(&mut self, p: usize, by: u8) {
        let old = self.provs[p].controller;
        let pr = &mut self.provs[p];
        pr.controller = by;
        pr.build = None;
        for (r, _) in std::mem::take(&mut pr.muster) {
            if self.regs[r as usize].members.is_empty() {
                self.regs[r as usize].alive = false;
            }
        }
        let (name, pos) = (self.provs[p].name.clone(), self.provs[p].pos);
        let sites = self.provs[p].sites.clone();
        for s in sites {
            for w in self.sites[s as usize].workers.clone() {
                self.bodies[w as usize].nation = by;
            }
        }
        let who = self.nations[by as usize].name.clone();
        self.news(old, Some(pos), true, format!("{who} took {name}"));
        self.news(by, Some(pos), true, format!("We took {name}"));
        self.nations[old as usize].stability = (self.nations[old as usize].stability - 5.0).max(0.0);
        self.fix_capital(old);
        self.fix_capital(by);
    }

    pub fn daily_regiment(&mut self, i: usize) {
        let r = &self.regs[i];
        if !r.alive || r.members.is_empty() {
            return;
        }
        let (n, pos, nation, max, kind) = (r.members.len(), r.pos, r.nation, r.max, r.kind);
        // One man eats 0.01 food a day. A unit in its own town eats from the granary.
        let need = n as f32 * 0.01;
        let town = (0..self.provs.len())
            .find(|p| self.provs[*p].controller == nation && self.provs[*p].pos.dist(pos) < TOWN_R);
        let r = &mut self.regs[i];
        r.supply = (r.supply - 1.0).max(0.0);
        if let Some(t) = town {
            let want = ((60.0 - r.supply) * need).min(self.provs[t].stock[FOOD] - self.provs[t].pop * 0.01).max(0.0);
            self.provs[t].stock[FOOD] -= want;
            self.regs[i].supply += want / need;
            // Losses are replaced at towns with barracks while recruits and arms last.
            let calm = !self.regs[i].engaged && !self.regs[i].routing;
            let pr = &mut self.provs[t];
            if calm && pr.barracks > 0 && pr.pop > 60.0 && pr.stock[ARMS] >= 1.0 && (n as u16) < max {
                if !pr.muster.iter().any(|m| m.0 == i as u16) {
                    let add = (max - n as u16).min(4).min(pr.stock[ARMS] as u16);
                    pr.stock[ARMS] -= add as f32;
                    pr.muster.push((i as u16, add));
                }
            }
            for k in 0..n {
                let m = self.regs[i].members[k] as usize;
                self.bodies[m].hp = (self.bodies[m].hp + 6.0).min(kind.stats().hp);
            }
        } else if self.regs[i].supply <= 0.0 {
            // Hunger thins the ranks slowly: a few men a day fall out for good.
            for k in 0..n {
                let m = self.regs[i].members[k];
                if hash(m, self.tick, 21) % 40 == 0 {
                    self.bodies[m as usize].hp = 0.0;
                }
            }
        }
        // Troops in enemy land take food from a town they stand by.
        if self.regs[i].supply < 20.0 {
            let prey = (0..self.provs.len())
                .find(|p| self.at_war(nation, self.provs[*p].controller) && self.provs[*p].pos.dist(pos) < 90.0);
            if let Some(p) = prey {
                let take = (need * 3.0).min(self.provs[p].stock[FOOD]);
                self.provs[p].stock[FOOD] -= take;
                self.regs[i].supply += take / need;
            }
        }
        if town.is_none() && self.regs[i].supply < 32.0 && !self.regs[i].supply_coming {
            self.send_supply(i, need);
        }
    }
}

pub fn ordinal(n: u16) -> &'static str {
    match (n % 10, n % 100) {
        (_, 11..=13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    }
}
