//! Physics and fighting for every body. Reads the old state in parallel and writes new state per body,
//! so the result does not depend on the number of threads.
use crate::map::Map;
use crate::math::*;
use crate::state::*;
use rayon::prelude::*;

const GC: f32 = 4.0;
const GN: usize = 512;

/// Spatial hash rebuilt every tick with a counting sort. Entries keep what neighbours need in cache order.
#[derive(Default)]
pub struct Grid {
    start: Vec<u32>,
    items: Vec<Near>,
}
#[derive(Clone, Copy, Default)]
pub struct Near {
    pub pos: V2,
    pub vel: V2,
    pub id: u32,
    pub kind: u8,
    pub nation: u8,
}
fn gcell(p: V2) -> usize {
    let c = |v: f32| ((v / GC).max(0.0) as usize).min(GN - 1);
    c(p.y) * GN + c(p.x)
}
impl Grid {
    pub fn build(&mut self, bodies: &[Body]) {
        self.start.clear();
        self.start.resize(GN * GN + 1, 0);
        let mut n = 0;
        for b in bodies.iter().filter(|b| b.alive) {
            self.start[gcell(b.pos) + 1] += 1;
            n += 1;
        }
        for i in 0..GN * GN {
            self.start[i + 1] += self.start[i];
        }
        self.items.resize(n, Near::default());
        // Fill from the back so that `start` ends up correct without a second array.
        let mut end = std::mem::take(&mut self.start);
        for (i, b) in bodies.iter().enumerate().rev().filter(|(_, b)| b.alive) {
            let c = gcell(b.pos) + 1;
            end[c] -= 1;
            self.items[end[c] as usize] =
                Near { pos: b.pos, vel: b.vel, id: i as u32, kind: b.kind as u8, nation: b.nation };
        }
        // end[c + 1] is now the first item of cell c.
        end.remove(0);
        end.push(n as u32);
        self.start = end;
    }
    pub fn each(&self, p: V2, r: f32, mut f: impl FnMut(&Near)) {
        if self.start.is_empty() {
            return;
        }
        let (a, b) = (gcell(p - v2(r, r)), gcell(p + v2(r, r)));
        for y in a / GN..=b / GN {
            let s = self.start[y * GN + a % GN] as usize;
            let e = self.start[y * GN + b % GN + 1] as usize;
            for it in &self.items[s..e] {
                f(it);
            }
        }
    }
}

const KINDS: [Kind; 6] = [Kind::Spear, Kind::Sword, Kind::Archer, Kind::Cavalry, Kind::Worker, Kind::Wagon];

#[derive(Clone, Copy)]
enum Act {
    None,
    Hit { on: u32, dmg: f32, push: V2 },
    Shoot { on: u32 },
}
struct Out {
    pos: V2,
    vel: V2,
    face: V2,
    hurt: f32,
    target: u32,
    act: Act,
}

impl Sim {
    pub fn physics(&mut self) {
        let map = self.map();
        self.grid.build(&self.bodies);
        let this = &*self;
        let outs: Vec<Option<Out>> = this
            .bodies
            .par_iter()
            .with_min_len(256)
            .enumerate()
            .map(|(i, b)| b.alive.then(|| this.move_body(&map, i as u32, b)))
            .collect();

        let mut hits: Vec<(u32, u32, f32, V2)> = vec![];
        let mut shots: Vec<(u32, u32)> = vec![];
        for (i, o) in outs.into_iter().enumerate() {
            let Some(o) = o else { continue };
            let b = &mut self.bodies[i];
            b.prev = b.pos;
            b.pface = b.face;
            b.odo += b.pos.dist(o.pos);
            if b.odo > 4096.0 {
                b.odo -= 4096.0;
            }
            b.pos = o.pos;
            b.vel = o.vel;
            b.face = o.face;
            b.target = o.target;
            b.hp -= o.hurt;
            b.cd = b.cd.saturating_sub(1);
            if b.kind.is_soldier() {
                b.state = b.state.saturating_sub(1);
            }
            match o.act {
                Act::None => {}
                Act::Hit { on, dmg, push } => {
                    b.cd = b.kind.stats().cooldown;
                    b.state = 5;
                    hits.push((i as u32, on, dmg, push));
                }
                Act::Shoot { on } => {
                    b.cd = b.kind.stats().cooldown;
                    b.state = 5;
                    shots.push((i as u32, on));
                }
            }
        }
        for (by, on, dmg, push) in hits {
            let t = &mut self.bodies[on as usize];
            if !t.alive || t.hp <= 0.0 {
                continue;
            }
            t.hp -= dmg * (1.0 - t.kind.stats().armor);
            t.vel += push * (1.0 / t.kind.stats().mass);
            let (dead, pos) = (t.hp <= 0.0, t.pos);
            if hash(by, self.tick, 3) % 4 == 0 {
                self.events.push(Event::Clash { pos });
            }
            if dead {
                self.credit_kill(by, on);
            }
        }
        for (by, on) in shots {
            self.shoot(&map, by, on);
        }
        self.fly_arrows(&map);
        for i in 0..self.bodies.len() {
            if self.bodies[i].alive && self.bodies[i].hp <= 0.0 {
                self.kill(i as u32);
            }
        }
    }

    /// Every building near `p` as a circle that nobody can enter.
    pub fn each_solid(&self, map: &Map, p: V2, mut f: impl FnMut(V2, f32)) {
        for h in map.houses_near(p) {
            f(h.pos, h.r);
        }
        let t = map.prov[crate::map::cell_of(p)] as usize;
        let Some(pr) = self.provs.get(t).filter(|pr| pr.pos.dist(p) < 70.0) else { return };
        for (k, lvl) in [pr.tower, pr.barracks, pr.smithy].into_iter().enumerate() {
            if lvl > 0 {
                f(map.yards[t][k], crate::map::YARD_R[k] * (0.85 + lvl as f32 * 0.15));
            }
        }
    }

    fn credit_kill(&mut self, by: u32, on: u32) {
        let (a, b) = (&self.bodies[by as usize], &self.bodies[on as usize]);
        if !b.kind.is_soldier() || !a.kind.is_soldier() {
            return;
        }
        let (na, nb, g) = (a.nation as usize, b.nation as usize, a.group as usize);
        self.regs[g].kills += 1;
        self.regs[g].morale = (self.regs[g].morale + 0.4).min(100.0);
        self.nations[na].rel[nb].killed += 1;
    }

    fn move_body(&self, map: &Map, id: u32, b: &Body) -> Out {
        let st = b.kind.stats();
        let mut target = b.target;
        let mut act = Act::None;
        let mut goal = b.goal;
        let mut look = None;
        let mut hurry = 1.0;
        let soldier = b.kind.is_soldier();

        if soldier {
            let r = &self.regs[b.group as usize];
            look = Some(r.dir);
            if r.routing {
                target = NIL;
                hurry = 1.25;
            } else if r.engaged {
                let ok = |t: u32| {
                    t != NIL && {
                        let e = &self.bodies[t as usize];
                        e.alive && self.at_war(b.nation, e.nation) && e.kind != Kind::Worker
                    }
                };
                // Look again now and then, staggered so the cost is spread over ticks.
                if !ok(target) || (id + self.tick) % 8 == 0 {
                    target = NIL;
                    if !ok(target) && (id + self.tick) % 2 == 0 {
                        let see = if matches!(r.order, Order::Attack(_)) { 14.0 } else { 9.0 };
                        let mut best = see * see;
                        self.grid.each(b.pos, see, |n| {
                            if n.kind != Kind::Worker as u8 && self.at_war(b.nation, n.nation) {
                                let d = (n.pos - b.pos).len2();
                                if d < best {
                                    best = d;
                                    target = n.id;
                                }
                            }
                        });
                    } else if ok(b.target) {
                        target = b.target;
                    }
                }
                if ok(target) {
                    let e = &self.bodies[target as usize];
                    let d = e.pos - b.pos;
                    let dist = d.len();
                    let n = d.norm_or(b.face);
                    let gap = dist - st.radius - e.kind.stats().radius;
                    if dist > 24.0 {
                        target = NIL;
                    } else {
                        // Close in, but do not chase far from the ranks unless ordered to attack.
                        let leash = if matches!(r.order, Order::Attack(_)) { 40.0 } else { 14.0 };
                        if b.pos.dist(b.goal) < leash {
                            goal = e.pos - n * (st.radius + e.kind.stats().radius + st.reach * 0.7);
                        }
                        look = Some(n);
                        if gap < st.reach && b.cd == 0 && b.face.dot(n) > 0.4 {
                            act = self.strike(b, e, target, n);
                        }
                    }
                } else if b.kind == Kind::Archer && b.cd == 0 && r.foe != u16::MAX && b.vel.len2() < 0.5 {
                    let foe = &self.regs[r.foe as usize];
                    if !foe.members.is_empty() {
                        let t = foe.members[hash(id, self.tick, 9) as usize % foe.members.len()];
                        let d = self.bodies[t as usize].pos - b.pos;
                        if d.len2() < 78.0 * 78.0 {
                            look = Some(d.norm_or(b.face));
                            act = Act::Shoot { on: t };
                        }
                    }
                }
            } else {
                target = NIL;
            }
        }

        // Steering is a force: acceleration is limited by strength, load and slope.
        let to = goal - b.pos;
        let dist = to.len();
        let grad = map.grad(b.pos);
        let dir = to.norm_or(b.face);
        let climb = grad.dot(dir);
        let c = crate::map::cell_of(b.pos);
        let mut max = st.speed * hurry * (1.0 - climb.clamp(-0.1, 0.6));
        if map.road[c] {
            max *= 1.25;
        } else if map.forest[c] > 60 {
            max *= 0.7;
        }
        if b.carry != 0 {
            max *= if b.kind == Kind::Wagon { 0.8 } else { 0.75 };
        }
        let want = if dist < 0.15 { V2::default() } else { dir * (dist * 1.6).min(max) };
        let mut vel = b.vel + ((want - b.vel) * 6.0).clamp_len(st.accel) * DT;

        // Contacts: push apart by mass, exchange momentum, and take crush damage from hostile impacts.
        let mut shove = V2::default();
        let mut hurt = 0.0;
        self.grid.each(b.pos, st.radius + 1.2, |n| {
            if n.id == id {
                return;
            }
            let o = KINDS[n.kind as usize].stats();
            let (d, rr) = (b.pos - n.pos, st.radius + o.radius);
            let d2 = d.len2();
            if d2 >= rr * rr {
                return;
            }
            let l = d2.sqrt();
            let nrm = if l > 1e-3 {
                d * (1.0 / l)
            } else if id > n.id {
                v2(0.7, 0.7)
            } else {
                v2(-0.7, -0.7)
            };
            let share = o.mass / (st.mass + o.mass);
            shove += nrm * ((rr - l) * share * 0.55);
            // Bodies of different sides and equal weight jostle; slide friends past each other.
            shove += nrm.right() * ((rr - l) * 0.12);
            let closing = -(b.vel - n.vel).dot(nrm);
            if closing > 0.0 {
                let hostile = soldier && self.at_war(b.nation, n.nation);
                vel += nrm * (closing * share * if hostile { 1.0 } else { 0.5 });
                if hostile && closing > 2.5 {
                    let mut k = share * closing * closing * 0.9;
                    // A horse that runs onto a spear wall takes the worst of it.
                    if b.kind == Kind::Cavalry && n.kind == Kind::Spear as u8 {
                        k *= 9.0;
                    }
                    hurt += k;
                }
            }
        });
        let shove = shove.clamp_len(0.5);
        let vel = vel.clamp_len(12.0);
        let mut pos = b.pos + vel * DT + shove;
        let mut vel = vel;
        self.each_solid(map, pos, |at, r| {
            let d = pos - at;
            let rr = r + st.radius;
            if d.len2() < rr * rr {
                let n = d.norm_or(v2(1.0, 0.0));
                pos = at + n * rr;
                // Slide round the wall instead of stopping against it.
                let t = n.right();
                let side = if t.dot(dir) >= 0.0 { t } else { -t };
                vel = side * (vel.dot(side).max(max * 0.7));
            }
        });
        if !map.walkable(pos) && map.walkable(b.pos) {
            let (x, y) = (v2(pos.x, b.pos.y), v2(b.pos.x, pos.y));
            pos = if map.walkable(x) {
                x
            } else if map.walkable(y) {
                y
            } else {
                b.pos
            };
            vel = vel * 0.3;
        }

        let moving = vel.len2() > 0.6;
        let aim = match (moving && target == NIL && !matches!(act, Act::Shoot { .. }), look) {
            (true, _) | (_, None) => {
                if moving {
                    vel
                } else {
                    b.face
                }
            }
            (_, Some(l)) => l,
        }
        .norm_or(b.face);
        let turn = if st.radius > 0.8 { 0.22 } else { 0.4 };
        let mut face = b.face.lerp(aim, turn);
        if face.len2() < 0.05 {
            face = b.face + b.face.right() * 0.5;
        }
        Out { pos, vel, face: face.norm_or(v2(0.0, 1.0)), hurt, target, act }
    }

    fn strike(&self, b: &Body, e: &Body, on: u32, n: V2) -> Act {
        let st = b.kind.stats();
        let nat = &self.nations[b.nation as usize];
        let r = &self.regs[b.group as usize];
        let speed = (b.vel - e.vel).dot(n).max(0.0);
        let mut dmg = st.dmg
            * (0.7 + 0.6 * hashf(on, self.tick, 7))
            * (0.6 + r.morale * 0.004)
            * (1.0 + nat.tech[0] as f32 * 0.08 + nat.ruler.martial as f32 * 0.01)
            * (1.0 + speed * 0.12);
        if b.kind == Kind::Spear && e.kind == Kind::Cavalry {
            dmg *= 2.2;
        }
        // Hits from behind land harder.
        if e.face.dot(n) > 0.5 {
            dmg *= 1.5;
        }
        // Uphill fighters are at a disadvantage.
        let map = self.map.as_ref().expect("map");
        dmg *= 1.0 + ((map.h(b.pos) - map.h(e.pos)) * 0.06).clamp(-0.2, 0.2);
        Act::Hit { on, dmg, push: n * (st.mass * (0.9 + speed * 0.5)) }
    }

    /// Launch an arrow on the ballistic path that meets the target.
    fn shoot(&mut self, map: &Map, by: u32, on: u32) {
        let b = &self.bodies[by as usize];
        let from = b.pos;
        let dmg = b.kind.stats().dmg * (1.0 + self.nations[b.nation as usize].tech[0] as f32 * 0.08);
        let (nation, z) = (b.nation, map.h(from) + 1.6);
        self.launch(map, from, z, on, dmg, nation);
    }
    pub fn launch(&mut self, map: &Map, from: V2, z: f32, on: u32, dmg: f32, nation: u8) {
        const V: f32 = 30.0;
        const G: f32 = 9.81;
        let t = &self.bodies[on as usize];
        let far = t.pos.dist(from);
        let (tp, tv) = (t.pos, t.vel);
        let aim = tp + tv * (far / (V * 0.85)) + self.rng.disc() * (0.4 + far * 0.03);
        let d = aim - from;
        let x = d.len().max(1.0);
        let y = map.h(aim) + 1.0 - z;
        let disc = V * V * V * V - G * (G * x * x + 2.0 * y * V * V);
        if disc < 0.0 {
            return;
        }
        let tan = (V * V - disc.sqrt()) / (G * x);
        let cos = 1.0 / (1.0 + tan * tan).sqrt();
        self.arrows.push(Arrow { pos: from, z, vel: d * (V * cos / x), vz: V * cos * tan, dmg, nation });
    }

    fn fly_arrows(&mut self, map: &Map) {
        let mut arrows = std::mem::take(&mut self.arrows);
        arrows.retain_mut(|a| {
            // Short sub-steps so that a fast arrow cannot pass through a man.
            for _ in 0..4 {
                let h = DT / 4.0;
                a.vz -= 9.81 * h;
                a.pos += a.vel * h;
                a.z += a.vz * h;
                let ground = map.h(a.pos);
                if a.z < ground || !a.pos.finite() {
                    return false;
                }
                if a.z < ground + 2.4 {
                    let mut hit = None;
                    self.grid.each(a.pos, 1.3, |n| {
                        if hit.is_none() && n.kind != Kind::Worker as u8 && self.at_war(a.nation, n.nation) {
                            let r = KINDS[n.kind as usize].stats().radius + 0.12;
                            if self.bodies[n.id as usize].hp > 0.0 && (n.pos - a.pos).len2() < r * r {
                                hit = Some(n.id);
                            }
                        }
                    });
                    if let Some(i) = hit {
                        let b = &mut self.bodies[i as usize];
                        b.hp -= a.dmg * (1.0 - b.kind.stats().armor) * 1.6;
                        b.vel += a.vel * (2.0 / b.kind.stats().mass);
                        if b.hp <= 0.0 && b.kind.is_soldier() {
                            let on = b.nation as usize;
                            self.nations[a.nation as usize].rel[on].killed += 1;
                        }
                        return false;
                    }
                }
            }
            true
        });
        self.arrows = arrows;
    }

    pub fn kill(&mut self, i: u32) {
        let b = self.bodies[i as usize].clone();
        self.bodies[i as usize].alive = false;
        self.free.push(i);
        self.events.push(Event::Death { pos: b.pos, vel: b.vel, face: b.face, kind: b.kind, nation: b.nation });
        match b.kind {
            Kind::Worker => self.sites[b.group as usize].workers.retain(|w| *w != i),
            Kind::Wagon => self.wagon_lost(b.group as usize, b.pos),
            _ => {
                let r = &mut self.regs[b.group as usize];
                r.members.retain(|m| *m != i);
                r.morale -= 75.0 / r.max as f32;
                if r.members.is_empty() && !self.provs.iter().any(|p| p.muster.iter().any(|m| m.0 as u32 == b.group))
                {
                    self.regs[b.group as usize].alive = false;
                    let (n, name) = (b.nation, self.reg_name(b.group as u16));
                    self.news(n, Some(b.pos), false, format!("{name} was wiped out"));
                }
            }
        }
    }
}
