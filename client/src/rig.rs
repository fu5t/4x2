//! Physical bodies for everything that moves near the camera. Each soldier, horse, cart and banner is a set of
//! points with mass, held by links and pulled by springy muscles towards a pose; nothing is played back from a clip.
//! Feet stand on the ground and step when the body leaves them behind. Death only switches the muscles off.
//! This is for the eye alone: it follows the simulation and never feeds back into it, so players need not agree on it.
use godot::prelude::Vector3;
use sim::map::Map;
use sim::math::{hashf, v2, V2};
use sim::state::Kind;

// Points of a man.
pub const PEL: usize = 0;
const SHO_R: usize = 1;
const SHO_L: usize = 2;
const HEAD: usize = 3;
const ELB_R: usize = 4;
const HAND_R: usize = 5;
const ELB_L: usize = 6;
const HAND_L: usize = 7;
const KNEE_R: usize = 8;
const FOOT_R: usize = 9;
const KNEE_L: usize = 10;
const FOOT_L: usize = 11;
/// End of the weapon.
const TIP: usize = 12;
// Points of a horse: rump, both shoulders, head, then knee and hoof of each leg.
const RUMP: usize = 13;
const WITH_R: usize = 14;
const WITH_L: usize = 15;
const MUZZLE: usize = 16;
const KNEES: usize = 17;
const HOOVES: usize = 21;
// Points of a cart: back, both front corners, load.
const CART: usize = 25;
const CART_R: usize = 26;
const CART_L: usize = 27;
const LOAD: usize = 28;
pub const MAX: usize = 29;

/// Kind number of a banner, after the simulation's six kinds.
pub const BANNER: u8 = 6;
/// Banner points: foot and top of the pole, then the upper and the lower edge of the cloth.
const CLOTH: usize = 5;

/// Pull of the earth on a swinging leg. Short legs step fast, so it is stronger than life.
const LEG_G: f32 = 22.0;
const PEL_H: f32 = 0.72;
const HORSE_H: f32 = 1.12;
const CART_H: f32 = 0.82;

/// Two points kept a distance apart. The weights are inverse masses.
struct Link(usize, usize, f32, f32, f32);
const MAN: [Link; 12] = [
    Link(PEL, SHO_R, 0.56, 0.4, 1.0),
    Link(PEL, SHO_L, 0.56, 0.4, 1.0),
    Link(SHO_R, SHO_L, 0.48, 1.0, 1.0),
    Link(HEAD, SHO_R, 0.44, 1.0, 0.6),
    Link(HEAD, SHO_L, 0.44, 1.0, 0.6),
    Link(SHO_R, ELB_R, 0.28, 0.3, 1.0),
    Link(ELB_R, HAND_R, 0.28, 1.0, 1.0),
    Link(SHO_L, ELB_L, 0.28, 0.3, 1.0),
    Link(ELB_L, HAND_L, 0.28, 1.0, 1.0),
    Link(PEL, KNEE_R, 0.39, 0.3, 1.0),
    Link(PEL, KNEE_L, 0.39, 0.3, 1.0),
    // Feet of the living are placed by their steps, so shins only bend the knees.
    Link(HAND_R, TIP, 1.0, 0.5, 1.0),
];
const SHINS: [Link; 2] = [Link(KNEE_R, FOOT_R, 0.37, 1.0, 1.0), Link(KNEE_L, FOOT_L, 0.37, 1.0, 1.0)];
const HORSE: [Link; 9] = [
    Link(RUMP, WITH_R, 1.14, 1.0, 1.0),
    Link(RUMP, WITH_L, 1.14, 1.0, 1.0),
    Link(WITH_R, WITH_L, 0.44, 1.0, 1.0),
    Link(MUZZLE, WITH_R, 0.86, 1.0, 0.3),
    Link(MUZZLE, WITH_L, 0.86, 1.0, 0.3),
    Link(WITH_R, KNEES, 0.56, 0.1, 1.0),
    Link(WITH_L, KNEES + 1, 0.56, 0.1, 1.0),
    Link(RUMP, KNEES + 2, 0.60, 0.1, 1.0),
    Link(RUMP, KNEES + 3, 0.60, 0.1, 1.0),
];
const CART_LINKS: [Link; 3] =
    [Link(CART, CART_R, 1.90, 1.0, 1.0), Link(CART, CART_L, 1.90, 1.0, 1.0), Link(CART_R, CART_L, 1.2, 1.0, 1.0)];

/// How close to the ground the middle of each point may come.
#[rustfmt::skip]
const RADIUS: [f32; MAX] = [
    0.20, 0.17, 0.17, 0.25, 0.07, 0.09, 0.07, 0.09, 0.09, 0.06, 0.09, 0.06, 0.04,
    0.30, 0.28, 0.28, 0.16, 0.08, 0.08, 0.08, 0.08, 0.06, 0.06, 0.06, 0.06,
    0.45, 0.45, 0.45, 0.8,
];

#[derive(Clone, Copy, Default)]
struct Step {
    /// Progress of the swing, 1 or more when the foot stands.
    t: f32,
    long: f32,
}

/// What the simulation says about a body right now.
#[derive(Clone, Copy, Default)]
pub struct Drive {
    pub pos: V2,
    pub vel: V2,
    pub face: V2,
    pub act: u8,
    pub cd: u8,
    pub armed: bool,
    pub carry: bool,
    pub hp: f32,
    pub odo: f32,
}

#[derive(Clone)]
pub struct Rig {
    pub kind: u8,
    pub nation: u8,
    pub seed: f32,
    pub to: Drive,
    /// Kept in step with the renderer: rigs not seen for a while are dropped.
    pub seen: f64,
    pub asleep: bool,
    at: Drive,
    n: usize,
    x: [Vector3; MAX],
    v: [Vector3; MAX],
    steps: [Step; 6],
    limp: bool,
    stun: f32,
    calm: f32,
    /// A worker is raising the tool, not striking with it.
    lift: bool,
    time: f32,
}

/// Directions of a body part: x to its right hand side as modelled, y up, z forward.
struct Frame {
    x: Vector3,
    y: Vector3,
    z: Vector3,
}
impl Frame {
    fn of(&self, x: f32, y: f32, z: f32) -> Vector3 {
        self.x * x + self.y * y + self.z * z
    }
}
fn unit(v: Vector3, or: Vector3) -> Vector3 {
    let l = v.length();
    if l > 1e-4 {
        v / l
    } else {
        or
    }
}
fn vec3(p: V2, y: f32) -> Vector3 {
    Vector3::new(p.x, y, p.y)
}

impl Rig {
    pub fn new(kind: u8, nation: u8, id: u32, to: Drive, map: &Map) -> Rig {
        let n = match kind {
            3 => 25,
            5 => MAX,
            BANNER => 2 + CLOTH * 2,
            _ => 13,
        };
        let seed = hashf(id, 1, 1);
        let mut r = Rig {
            kind,
            nation,
            seed,
            to,
            seen: 0.0,
            asleep: false,
            at: to,
            n,
            x: [Vector3::ZERO; MAX],
            v: [Vector3::ZERO; MAX],
            steps: [Step { t: 1.0, ..Default::default() }; 6],
            limp: false,
            stun: 0.0,
            calm: 0.0,
            lift: true,
            time: seed * 60.0,
        };
        r.stand(map);
        r
    }

    /// Put every point roughly where the muscles would hold it.
    fn stand(&mut self, map: &Map) {
        let o = vec3(self.to.pos, map.h(self.to.pos));
        let z = vec3(self.to.face, 0.0);
        let f = Frame { x: Vector3::UP.cross(z), y: Vector3::UP, z };
        if self.kind == BANNER {
            self.x[0] = o;
            self.x[1] = o + Vector3::UP * 5.0;
            for i in 0..CLOTH {
                self.x[2 + i] = o + f.of(0.0, 4.85, i as f32 * 0.42);
                self.x[2 + CLOTH + i] = o + f.of(0.0, 3.6, i as f32 * 0.42);
            }
            return;
        }
        let up = match self.kind {
            3 => 0.72,
            5 => 0.42,
            _ => 0.0,
        };
        let man = [
            (0.0, PEL_H, 0.0),
            (0.24, 1.24, 0.0),
            (-0.24, 1.24, 0.0),
            (0.0, 1.60, 0.0),
            (0.30, 0.98, 0.0),
            (0.30, 0.75, 0.15),
            (-0.30, 0.98, 0.0),
            (-0.30, 0.75, 0.15),
            (0.13, 0.36, 0.05),
            (0.13, 0.06, 0.0),
            (-0.13, 0.36, 0.05),
            (-0.13, 0.06, 0.0),
            (0.30, 1.75, 0.2),
        ];
        for (i, p) in man.iter().enumerate() {
            self.x[i] = o + f.of(p.0, p.1 + up, p.2);
        }
        if self.n > RUMP {
            let c = o + f.z * self.horse_at();
            self.x[RUMP] = c + f.of(0.0, HORSE_H, -0.6);
            self.x[WITH_R] = c + f.of(0.22, HORSE_H, 0.52);
            self.x[WITH_L] = c + f.of(-0.22, HORSE_H, 0.52);
            self.x[MUZZLE] = c + f.of(0.0, 1.72, 1.1);
            for k in 0..4 {
                let h = Self::hoof(k);
                self.x[KNEES + k] = c + f.of(h.0, 0.55, h.1 + 0.05);
                self.x[HOOVES + k] = c + f.of(h.0, 0.06, h.1);
            }
        }
        if self.n > CART {
            self.x[CART] = o + f.of(0.0, CART_H, -1.6);
            self.x[CART_R] = o + f.of(0.6, CART_H, 0.2);
            self.x[CART_L] = o + f.of(-0.6, CART_H, 0.2);
            self.x[LOAD] = o + f.of(0.0, 1.5, -0.8);
        }
    }
    fn horse_at(&self) -> f32 {
        if self.kind == 5 {
            1.75
        } else {
            0.0
        }
    }
    fn hoof(k: usize) -> (f32, f32) {
        [(0.2, 0.52), (-0.2, 0.52), (0.2, -0.6), (-0.2, -0.6)][k]
    }

    /// The muscles stop. `push` is the speed that the last blow gave.
    pub fn drop_dead(&mut self, push: V2) {
        self.limp = true;
        self.asleep = false;
        let push = push.clamp_len(9.0);
        let k = |i: u32| hashf((self.seed * 1e6) as u32, i, 5) - 0.5;
        let spin = Vector3::new(k(1), k(2), k(3)) * 5.0;
        let c = self.x[PEL];
        for i in 0..self.n {
            let heavy = if i >= RUMP { 0.35 } else { 1.0 };
            let lift = if matches!(i, SHO_R | SHO_L | HEAD) { 1.5 } else { 0.5 };
            self.v[i] += (vec3(push * 0.8, 1.8 + push.len() * 0.35) * lift + spin.cross(self.x[i] - c)) * heavy;
        }
    }

    /// A body that fell before anyone looked: let it settle at once.
    pub fn settle(&mut self, map: &Map) {
        for _ in 0..70 {
            self.step(map, 1.0 / 40.0, 1.0);
        }
        self.asleep = true;
    }

    pub fn is_limp(&self) -> bool {
        self.limp
    }
    pub fn place(&self) -> V2 {
        self.to.pos
    }
    pub fn odo(&self) -> f32 {
        self.to.odo
    }
    pub fn points(&self) -> &[Vector3] {
        &self.x[..self.n]
    }

    /// Advance by `dt` seconds of game time.
    pub fn advance(&mut self, map: &Map, dt: f32) {
        if self.asleep || dt <= 0.0 {
            return;
        }
        if !self.limp {
            let jump = self.to.pos - self.at.pos;
            if jump.len() > 2.5 + dt * 12.0 {
                // Out of sight for a while: carry the pose over instead of dragging it.
                let d = vec3(jump, map.h(self.to.pos) - map.h(self.at.pos));
                self.x[..self.n].iter_mut().for_each(|x| *x += d);
                self.at.pos = self.to.pos;
            }
            self.react();
        }
        let n = (dt * 50.0).ceil().clamp(1.0, 8.0);
        let h = (dt / n).min(0.034);
        let from = self.at;
        for k in 1..=n as i32 {
            let t = k as f32 / n;
            self.at.pos = from.pos.lerp(self.to.pos, t);
            self.at.vel = from.vel.lerp(self.to.vel, t);
            self.step(map, h, t);
        }
        self.at = self.to;
    }

    /// Blows given and taken since the last frame become real impulses.
    fn react(&mut self) {
        let f = self.frame();
        if self.to.act > self.at.act && self.to.act < 9 && self.kind < 4 {
            match self.kind {
                0 => {
                    self.v[HAND_R] += f.z * 9.0;
                    self.v[TIP] += f.z * 11.0;
                }
                2 => self.v[HAND_R] += f.of(1.0, 1.0, -5.0),
                _ => {
                    self.v[HAND_R] += f.of(-3.0, -4.0, 7.0);
                    self.v[TIP] += f.of(-5.0, -9.0, 15.0);
                }
            }
            if self.kind != 2 {
                self.v[SHO_R] += f.z * 3.0;
                self.v[SHO_L] -= f.z * 1.0;
            }
        }
        if self.to.hp < self.at.hp - 1.0 {
            let k = ((self.at.hp - self.to.hp) * 0.16).min(4.5);
            let side = hashf(self.time.to_bits(), 3, 3) - 0.5;
            let blow = f.of(side * 1.6, 0.3, -1.0) * k;
            self.v[SHO_R] += blow * if side > 0.0 { 1.3 } else { 0.6 };
            self.v[SHO_L] += blow * if side > 0.0 { 0.6 } else { 1.3 };
            self.v[HEAD] += blow * 1.5;
            self.v[HAND_L] += blow + f.y * k * 0.7;
            // Knocked off balance: the feet have to catch up with the hips.
            self.v[PEL] += blow * 0.7;
            self.stun = 0.3 + k * 0.09;
        }
    }

    fn frame(&self) -> Frame {
        let up = unit((self.x[SHO_R] + self.x[SHO_L]) * 0.5 - self.x[PEL], Vector3::UP);
        let x = unit(self.x[SHO_R] - self.x[SHO_L], Vector3::RIGHT);
        let z = unit(x.cross(up), Vector3::BACK);
        Frame { x: up.cross(z), y: up, z }
    }
    /// Frame of a horse or cart from its back and two front points.
    fn trunk(&self, i: usize) -> Frame {
        let z = unit((self.x[i + 1] + self.x[i + 2]) * 0.5 - self.x[i], Vector3::BACK);
        let x = unit(self.x[i + 1] - self.x[i + 2], Vector3::RIGHT);
        let y = unit(z.cross(x), Vector3::UP);
        Frame { x: y.cross(z), y, z }
    }

    /// A muscle: a damped spring towards `to`, which itself moves at `tv`.
    fn pull(&mut self, i: usize, to: Vector3, tv: Vector3, kp: f32, kd: f32, h: f32) {
        self.v[i] += ((to - self.x[i]) * kp + (tv - self.v[i]) * kd) * h;
    }
    fn link(&mut self, l: &Link) {
        self.hold(l.0, l.1, l.2, l.3, l.4);
    }
    fn hold(&mut self, a: usize, b: usize, len: f32, wa: f32, wb: f32) {
        let d = self.x[b] - self.x[a];
        let l = d.length().max(1e-4);
        let k = d * ((l - len) / (l * (wa + wb)));
        self.x[a] += k * wa;
        self.x[b] -= k * wb;
    }
    /// Joints that cannot fold up completely.
    fn apart(&mut self, a: usize, b: usize, min: f32) {
        if self.x[a].distance_squared_to(self.x[b]) < min * min {
            self.hold(a, b, min, 1.0, 1.0);
        }
    }

    fn step(&mut self, map: &Map, h: f32, blend: f32) {
        self.time += h;
        if self.kind == BANNER {
            return self.step_banner(map, h);
        }
        let old = self.x;
        let (o, vel) = (self.at.pos, self.at.vel);
        let y0 = map.h(o);
        let grad = if self.limp { V2::default() } else { map.grad(o) };
        let mut fixed = [false; MAX];
        if self.limp {
            for i in 0..self.n {
                self.v[i].y -= 15.0 * h;
                self.v[i] *= 1.0 - 0.4 * h;
            }
        } else {
            self.stun = (self.stun - h).max(0.0);
            let face = self.at.face.lerp(self.to.face, blend).norm_or(self.to.face);
            let z = vec3(face, 0.0);
            let f = Frame { x: Vector3::UP.cross(z), y: Vector3::UP, z };
            let ground = |p: Vector3| y0 + grad.dot(v2(p.x, p.z) - o);
            let here = vec3(o, y0);
            let av = vec3(vel, grad.dot(vel));
            let mut seat = None;
            if self.n > RUMP {
                self.drive_horse(&f, here + f.z * self.horse_at(), av, &ground, h, &mut fixed);
                let t = self.trunk(RUMP);
                seat = Some(self.x[RUMP] + t.of(0.0, 0.46, 0.62));
            }
            if self.n > CART {
                seat = Some(self.drive_cart(&f, here, av, &ground, h));
            }
            self.drive_man(&f, here, av, seat, &ground, h, &mut fixed);
        }
        for i in 0..self.n {
            if !fixed[i] {
                self.x[i] += self.v[i] * h;
            }
        }
        for _ in 0..3 {
            for l in &MAN[..11] {
                self.link(l);
            }
            self.hold(HAND_R, TIP, self.reach(), 0.3, 1.0);
            self.apart(HEAD, PEL, 0.76);
            if self.limp || self.n > RUMP {
                SHINS.iter().for_each(|l| self.link(l));
            }
            if self.limp {
                self.apart(KNEE_R, KNEE_L, 0.2);
                self.apart(FOOT_R, PEL, 0.35);
                self.apart(FOOT_L, PEL, 0.35);
                self.apart(HAND_R, PEL, 0.25);
                self.apart(HAND_L, PEL, 0.25);
            } else {
                // Bend each knee between a foot that stands and the hip.
                for l in &SHINS {
                    self.hold(l.0, l.1, l.2, 1.0, 0.0);
                }
            }
            if self.n > RUMP {
                HORSE.iter().for_each(|l| self.link(l));
                self.apart(MUZZLE, RUMP, 1.6);
                for k in 0..4 {
                    self.hold(KNEES + k, HOOVES + k, 0.52, 1.0, if self.limp { 1.0 } else { 0.0 });
                }
                if self.limp {
                    self.apart(HOOVES, HOOVES + 1, 0.3);
                    self.apart(HOOVES + 2, HOOVES + 3, 0.3);
                }
            }
            if self.n > CART {
                CART_LINKS.iter().for_each(|l| self.link(l));
                self.apart(CART, LOAD, 1.0);
            }
        }
        let inv = 1.0 / h;
        let mut fast = 0.0f32;
        for i in 0..self.n {
            let p = self.x[i];
            let low = RADIUS[i] + if self.limp { map.h(v2(p.x, p.z)) } else { y0 + grad.dot(v2(p.x, p.z) - o) };
            let mut v = (p - old[i]) * inv;
            if p.y < low {
                self.x[i].y = low;
                // Weight on the ground: friction, and a little bounce when thrown down hard.
                let rub = 1.0 / (1.0 + 14.0 * h);
                v = Vector3::new(v.x * rub, if v.y < -2.5 { -v.y * 0.25 } else { 0.0 }, v.z * rub);
            }
            self.v[i] = v.limit_length(Some(22.0));
            fast = fast.max(v.length_squared());
        }
        if self.limp {
            self.calm = if fast < 0.09 { self.calm + h } else { (self.calm - h).max(0.0) };
            self.asleep = self.calm > 0.6 || self.time > 600.0;
        }
    }

    /// Length of what is held in the right hand.
    fn reach(&self) -> f32 {
        match self.kind {
            0 => 1.5,
            1 | 3 => 0.9,
            4 => 0.8,
            _ => 0.4,
        }
    }

    fn drive_man(
        &mut self,
        f: &Frame,
        here: Vector3,
        av: Vector3,
        seat: Option<Vector3>,
        ground: &dyn Fn(Vector3) -> f32,
        h: f32,
        fixed: &mut [bool; MAX],
    ) {
        let d = self.to;
        let up = Vector3::UP;
        let speed = av.length();
        let t = self.time;
        let working = self.kind == Kind::Worker as u8 && d.act == 9;
        // A dazed body keeps its feet but hangs in its muscles.
        let m = if self.stun > 0.0 { 0.35 } else { 1.0 };

        if let Some(s) = seat {
            self.pull(PEL, s, av, 420.0, 24.0, h);
            let b = if self.n > CART { self.trunk(CART) } else { self.trunk(RUMP) };
            let out = if self.kind == 3 { 0.36 } else { 0.16 };
            let ahead = if self.kind == 3 { 0.12 } else { 0.55 };
            for (k, s) in [(FOOT_R, 1.0), (FOOT_L, -1.0)] {
                self.pull(k, self.x[PEL] + b.of(s * out, -0.55, ahead), av, 150.0, 10.0, h);
                self.pull(k - 1, self.x[PEL] + b.of(s * (out + 0.05), -0.18, ahead + 0.2), av, 70.0, 6.0, h);
            }
        } else {
            let swing = self.walk(0, 2, FOOT_R, here, f, av, 0.36, 0.13, ground, h, fixed);
            // Only legs on the ground can carry. Between steps the body falls, and a blow buckles the knees.
            let legs = [FOOT_R, FOOT_L].iter().filter(|i| fixed[**i]).count() as f32;
            let carry = [0.0, 0.8, 1.0][legs as usize] * m;
            let lean = f.x * (swing * 0.11);
            let p = here + up * (PEL_H + 0.02) + lean;
            let (x, v) = (self.x[PEL], self.v[PEL]);
            let mut push = (p - x) * (190.0 * (0.4 + 0.6 * m)) + (av - v) * (17.0 * (0.4 + 0.6 * m));
            push.y = ((p.y - x.y) * 330.0 + (av.y - v.y) * 16.0) * carry - 9.0 * (1.0 - carry);
            self.v[PEL] += push * h;
            for (k, foot) in [(KNEE_R, FOOT_R), (KNEE_L, FOOT_L)] {
                let mid = (self.x[PEL] + self.x[foot]) * 0.5 + f.z * 0.2;
                self.pull(k, mid, av, 160.0, 14.0, h);
            }
        }

        // Standing still is work: now and then the balance slips, and the muscles catch it.
        if hashf((t * 60.0) as u32, (self.seed * 1e6) as u32, 6) < h * 0.9 {
            let k = |i: u32| hashf(t.to_bits(), i, 6) - 0.5;
            let slip = Vector3::new(k(1), 0.0, k(2)) * 1.6;
            self.v[SHO_R] += slip;
            self.v[SHO_L] += slip;
            self.v[HEAD] += slip * 1.5;
        }
        let bend = if working { 0.18 } else if d.carry { 0.14 } else if d.armed { 0.08 } else { 0.0 };
        let lean = f.z * (speed * 0.045 + bend);
        let mid = self.x[PEL] + up * 0.51 + lean;
        self.pull(SHO_R, mid + f.x * 0.24, av, 105.0 * m, 4.8 * m, h);
        self.pull(SHO_L, mid - f.x * 0.24, av, 105.0 * m, 4.8 * m, h);
        let neck = (self.x[SHO_R] + self.x[SHO_L]) * 0.5;
        self.pull(HEAD, neck + up * 0.37 + lean * 0.35, av, 85.0 * m, 3.6 * m, h);

        // Arms hang by their weight; hands reach for what they do.
        for i in [ELB_R, ELB_L, HAND_R, HAND_L] {
            self.v[i].y -= 6.0 * h;
        }
        let b = self.frame();
        let hit = d.act > 0 && d.act < 9;
        let (r, l) = (self.x[SHO_R], self.x[SHO_L]);
        self.pull(ELB_R, r + b.of(0.14, -0.2, -0.05), av, 30.0, 4.0, h);
        self.pull(ELB_L, l + b.of(-0.14, -0.2, -0.05), av, 30.0, 4.0, h);
        // Right hand and direction of the weapon, left hand, and the strength of each.
        let (hand, tip, left, kr, kl) = match self.kind {
            0 if hit => ((0.02, -0.08, 0.56), (0.0, 0.0, 1.0), (0.10, -0.12, 0.42), 260.0, 140.0),
            0 if d.armed => ((0.14, -0.10, -0.14), (-0.06, 0.05, 1.0), (0.10, -0.12, 0.44), 150.0, 140.0),
            0 => ((0.10, -0.26, 0.30), (0.0, 1.0, 0.08), (0.0, -0.26, 0.34), 130.0, 90.0),
            1 | 3 if hit => ((-0.12, -0.25, 0.48), (-0.3, -0.55, 0.8), (0.0, -0.2, 0.30), 200.0, 120.0),
            1 | 3 if d.armed && d.cd <= 5 => ((0.16, 0.34, -0.05), (0.1, 0.9, -0.45), (0.06, -0.1, 0.46), 170.0, 140.0),
            1 | 3 if d.armed => ((0.10, -0.15, 0.36), (0.0, 0.75, 0.65), (0.06, -0.1, 0.44), 150.0, 140.0),
            1 | 3 => ((0.10, -0.36, 0.24), (0.1, 0.55, 0.8), (-0.05, -0.32, 0.26), 90.0, 90.0),
            2 if hit => ((0.22, 0.10, -0.22), (0.0, 0.0, 1.0), (0.10, 0.02, 0.54), 120.0, 200.0),
            2 if d.cd > 0 && d.cd < 16 => ((-0.12, 0.06, 0.06), (0.0, 0.0, 1.0), (0.10, 0.04, 0.55), 200.0, 200.0),
            2 => ((0.08, -0.46, 0.08), (0.0, 0.0, 1.0), (-0.02, -0.36, 0.28), 40.0, 70.0),
            4 if working => {
                // Lift until the tool is really up, then let it fall until it really hits the ground.
                let (tool, over) = (self.x[TIP].y, self.x[HEAD].y + 0.15);
                if self.lift && tool > over {
                    self.lift = false;
                } else if !self.lift && tool < ground(self.x[TIP]) + 0.18 {
                    self.lift = true;
                    self.v[TIP].y = self.v[TIP].y.abs() * 0.4;
                    self.v[HAND_R].y += 1.0;
                }
                if self.lift {
                    ((0.0, 0.34, 0.10), (0.0, 0.8, -0.6), (0.30, 0.26, 0.16), 130.0, 110.0)
                } else {
                    ((-0.08, -0.40, 0.44), (0.0, -0.7, 0.75), (0.28, -0.42, 0.40), 330.0, 260.0)
                }
            }
            4 if d.carry => ((0.02, 0.04, 0.22), (0.0, 0.3, -1.0), (-0.02, 0.04, 0.22), 120.0, 120.0),
            4 => ((0.08, -0.40, 0.16), (0.0, 0.7, 0.7), (-0.06, -0.48, 0.06), 60.0, 30.0),
            _ => ((-0.08, -0.26, 0.42), (0.0, 0.0, 1.0), (0.08, -0.26, 0.42), 120.0, 120.0),
        };
        self.pull(HAND_R, r + b.of(hand.0, hand.1, hand.2), av, kr * m, 6.0 * m, h);
        self.pull(HAND_L, l + b.of(left.0, left.1, left.2), av, kl * m, 5.5 * m, h);
        // At rest a spear points to the sky, whatever the body does.
        let f2 = if d.armed || hit || working { b } else { Frame { x: f.x, y: up, z: f.z } };
        let way = unit(f2.of(tip.0, tip.1, tip.2), up) * self.reach();
        self.pull(TIP, self.x[HAND_R] + way, av, 150.0 * m, 6.5 * m, h);
    }

    /// Two feet that step in turn. Returns -1 to 1: which side carries the weight.
    fn walk(
        &mut self,
        slot: usize,
        stride: usize,
        foot: usize,
        here: Vector3,
        f: &Frame,
        av: Vector3,
        most: f32,
        wide: f32,
        ground: &dyn Fn(Vector3) -> f32,
        h: f32,
        fixed: &mut [bool; MAX],
    ) -> f32 {
        let mut weight = 0.0;
        for k in 0..2 {
            let side = if k == 0 { 1.0 } else { -1.0 };
            let other = self.steps[slot + 1 - k].t >= 1.0;
            let i = foot + k * stride;
            let home = here + f.x * (wide * side);
            if self.foot(slot + k, i, home, av, most, other, ground, h) {
                weight -= side;
            } else {
                fixed[i] = true;
            }
        }
        weight
    }

    /// Hold or move one foot. A standing foot does not slide: the body moves over it until it must step.
    /// A step is a throw: a kick off the ground, a pull towards the next foothold, and whatever ground comes first.
    /// Returns whether the foot is in the air.
    fn foot(
        &mut self,
        s: usize,
        i: usize,
        home: Vector3,
        av: Vector3,
        most: f32,
        may: bool,
        ground: &dyn Fn(Vector3) -> f32,
        h: f32,
    ) -> bool {
        let speed = av.length();
        let going = speed > 0.35;
        let way = if going { av / speed } else { Vector3::ZERO };
        let reach = (0.08 + speed * 0.12).min(most);
        let mut st = self.steps[s];
        let low = ground(self.x[i]) + RADIUS[i];
        if st.t >= 1.0 {
            let mut off = home - self.x[i];
            off.y = 0.0;
            let late = if going { off.dot(way) - reach * 0.75 } else { off.length() - 0.13 };
            let far = off.length() > most * 1.7;
            if (late > 0.0 && may) || far {
                st = Step { t: 0.0, long: (1.7 * reach / speed.max(0.5)).clamp(0.12, 0.3) };
                // Just enough kick to stay in the air for the length of the step.
                self.v[i] = av + Vector3::UP * (0.5 * LEG_G * st.long * (1.0 + 0.3 * self.seed));
            } else {
                self.x[i].y = low;
                self.v[i] = Vector3::ZERO;
            }
        }
        let flying = st.t < 1.0;
        if flying {
            st.t += h / st.long;
            let mut to = home + way * reach;
            to.y = self.x[i].y;
            // The leg swings like a spring that is released: it overshoots a little and never repeats exactly.
            let snap = 2.6 / st.long;
            let fall = self.v[i].y - LEG_G * h;
            self.pull(i, to, Vector3::new(av.x, 0.0, av.z), snap * snap, 1.5 * snap, h);
            self.v[i].y = fall;
            let landed = st.t > 0.4 && self.x[i].y + fall * h <= low;
            st.t = if landed || st.t > 2.5 { 1.0 } else { st.t.min(0.99) };
        }
        self.steps[s] = st;
        flying
    }

    fn drive_horse(
        &mut self,
        f: &Frame,
        c: Vector3,
        av: Vector3,
        ground: &dyn Fn(Vector3) -> f32,
        h: f32,
        fixed: &mut [bool; MAX],
    ) {
        let speed = av.length();
        for k in 0..4 {
            let at = Self::hoof(k);
            // Opposite corners go together, as in a trot.
            let pair = if k == 0 || k == 3 { [1, 2] } else { [0, 3] };
            let may = pair.iter().all(|p| self.steps[2 + p].t >= 1.0);
            let was = self.steps[2 + k].t < 1.0;
            let home = c + f.of(at.0, 0.0, at.1);
            fixed[HOOVES + k] = !self.foot(2 + k, HOOVES + k, home, av, 0.6, may, ground, h);
            if was && self.steps[2 + k].t >= 1.0 {
                // The leg takes the weight and throws the body up again.
                let kick = Vector3::UP * (0.22 * speed.min(7.0));
                if k < 2 {
                    self.v[WITH_R] += kick;
                    self.v[WITH_L] += kick;
                } else {
                    self.v[RUMP] += kick;
                }
            }
            let hip = if k < 2 { self.x[WITH_R + k] } else { self.x[RUMP] + f.x * at.0 };
            let bend = if k < 2 { 0.12 } else { -0.10 };
            self.pull(KNEES + k, (hip + self.x[HOOVES + k]) * 0.5 + f.z * bend, av, 160.0, 12.0, h);
        }
        for (i, x, z) in [(RUMP, 0.0, -0.6), (WITH_R, 0.22, 0.52), (WITH_L, -0.22, 0.52)] {
            let mut p = c + f.of(x, 0.0, z);
            p.y = ground(p) + HORSE_H;
            self.pull(i, p, av, 170.0, 9.0, h);
        }
        let t = self.trunk(RUMP);
        let neck = (self.x[WITH_R] + self.x[WITH_L]) * 0.5;
        self.pull(MUZZLE, neck + t.of(0.0, 0.60, 0.58), av, 80.0, 3.5, h);
    }

    /// Returns where the driver sits.
    fn drive_cart(&mut self, f: &Frame, here: Vector3, av: Vector3, ground: &dyn Fn(Vector3) -> f32, h: f32) -> Vector3 {
        let rough = av.length().min(5.0) * 0.012;
        for (i, x, z) in [(CART, 0.0, -1.6), (CART_R, 0.6, 0.2), (CART_L, -0.6, 0.2)] {
            let mut p = here + f.of(x, 0.0, z);
            // Every half metre of road has its own bump under each wheel.
            let bump = hashf((p.x * 2.0) as i32 as u32, (p.z * 2.0) as i32 as u32, 8) - 0.5;
            p.y = ground(p) + CART_H + bump * rough * 4.0;
            self.pull(i, p, av, 260.0, 9.0, h);
        }
        let c = self.trunk(CART);
        self.pull(LOAD, self.x[CART] + c.of(0.0, 0.70, 0.80), av, 170.0, 5.0, h);
        self.x[CART] + c.of(0.0, 0.42, 1.72)
    }

    /// Cloth tied to a pole, pushed by wind and by its own way through the air.
    fn step_banner(&mut self, map: &Map, h: f32) {
        let old = self.x;
        let foot = vec3(self.at.pos, map.h(self.at.pos));
        let av = vec3(self.at.vel, 0.0);
        self.x[0] = foot;
        self.pull(1, foot + Vector3::UP * 5.0, av, 90.0, 4.0, h);
        let gust = 5.0 + 3.0 * (self.time * 0.7 + self.seed * 9.0).sin();
        for i in 2..self.n {
            let k = i as f32;
            let flap = (self.time * 9.0 - ((i - 2) % CLOTH) as f32 * 1.6 + self.seed * 50.0).sin() * 2.6;
            let wind = Vector3::new(gust * 0.85 - flap * 0.5, 0.4 * (self.time * 3.0 + k).sin(), gust * 0.5 + flap * 0.85);
            let v = self.v[i];
            self.v[i] += ((wind - v) * 3.2 + Vector3::DOWN * 4.0) * h;
        }
        for i in 1..self.n {
            self.x[i] += self.v[i] * h;
        }
        for _ in 0..4 {
            self.hold(0, 1, 5.0, 0.0, 1.0);
            let pole = self.x[1] - self.x[0];
            self.x[2] = self.x[0] + pole * 0.97;
            self.x[2 + CLOTH] = self.x[0] + pole * 0.72;
            for i in 0..CLOTH {
                let (a, b) = (2 + i, 2 + CLOTH + i);
                if i > 0 {
                    let w = if i == 1 { 0.0 } else { 1.0 };
                    self.hold(a - 1, a, 0.42, w, 1.0);
                    self.hold(b - 1, b, 0.42, w, 1.0);
                    self.hold(a, b, 1.25, 1.0, 1.0);
                    self.hold(a - 1, b, 1.32, w, 1.0);
                }
            }
        }
        for i in 0..self.n {
            self.v[i] = ((self.x[i] - old[i]) / h).limit_length(Some(20.0));
        }
    }
}

/// The least body there is, for figures too far away to have limbs: a weight on a springy stick that hops from foot
/// to foot. Its head lags, sways and is knocked about by the same forces as a near one.
#[derive(Clone, Copy, Default)]
pub struct Stick {
    /// Lean of the head from the feet, and height of the hop.
    pub off: Vector3,
    vel: Vector3,
    was: V2,
    odo: f32,
    hp: f32,
}
impl Stick {
    pub fn advance(&mut self, to: &Drive, h: f32) {
        let h = h.min(0.05);
        // What the feet do and the head does not do yet.
        let jerk = (to.vel - self.was).clamp_len(3.0);
        self.was = to.vel;
        self.vel -= vec3(jerk, 0.0) * 0.7;
        if (to.odo - self.odo).abs() > 0.75 {
            self.odo = to.odo;
            let side = if self.vel.dot(vec3(to.face.right(), 0.0)) > 0.0 { -1.0 } else { 1.0 };
            self.vel += vec3(to.face.right() * (side * 0.7), 0.0);
            if self.off.y <= 0.02 {
                self.vel.y = 0.9;
            }
        }
        if to.hp < self.hp - 1.0 {
            self.vel -= vec3(to.face * 2.5, 0.0);
        }
        self.hp = to.hp;
        let lean = vec3(to.vel * 0.05, 0.0);
        let flat = Vector3::new(self.off.x, 0.0, self.off.z);
        let pull = (lean - flat) * 70.0 - Vector3::new(self.vel.x, 0.0, self.vel.z) * 3.5;
        self.vel += (pull + Vector3::DOWN * 9.0) * h;
        self.off = (self.off + self.vel * h).limit_length(Some(0.9));
        if self.off.y < 0.0 {
            self.off.y = 0.0;
            self.vel.y = 0.0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn walker(kind: u8, map: &Map) -> (Rig, V2) {
        let town = map.towns[0];
        let to = Drive { pos: town, face: v2(0.0, 1.0), hp: 100.0, ..Default::default() };
        (Rig::new(kind, 0, kind as u32, to, map), town)
    }

    /// Bodies keep up with the simulation at any speed and frame rate, and never fly apart.
    #[test]
    fn bodies_hold_together() {
        let map = Map::generate(7, 8);
        for kind in 0..=BANNER {
            for dt in [1.0 / 165.0, 1.0 / 60.0, 1.0 / 20.0, 0.25] {
                let (mut r, start) = walker(kind, &map);
                let vel = v2(0.0, 3.0);
                let mut t = 0.0;
                while t < 8.0 {
                    t += dt;
                    r.to.pos = start + vel * t;
                    r.to.vel = vel;
                    r.to.hp -= dt * 5.0;
                    r.to.act = if (t as i32) % 2 == 0 { 5 } else { 0 };
                    r.advance(&map, dt);
                    let o = vec3(r.to.pos, map.h(r.to.pos));
                    for (i, p) in r.points().iter().enumerate() {
                        assert!(p.distance_to(o) < 6.5, "kind {kind} dt {dt} t {t} point {i} is {} m away", p.distance_to(o));
                    }
                }
            }
        }
    }

    /// A standing foot must not slide, and the upper body must really swing while the legs run.
    #[test]
    fn feet_grip_and_bodies_wobble() {
        let map = Map::generate(7, 8);
        let (mut r, start) = walker(1, &map);
        let (dt, mut slid, mut side, mut steps) = (1.0 / 120.0, 0.0f32, [0.0f32; 2], 0);
        for i in 0..1200 {
            let t = i as f32 * dt;
            r.to.pos = start + v2(0.0, 3.0 * t);
            r.to.vel = v2(0.0, 3.0);
            let (was, foot) = (r.steps[0].t, r.x[FOOT_R]);
            r.advance(&map, dt);
            if was >= 1.0 && r.steps[0].t >= 1.0 {
                slid = slid.max(v2(r.x[FOOT_R].x - foot.x, r.x[FOOT_R].z - foot.z).len());
            }
            steps += (was >= 1.0 && r.steps[0].t < 1.0) as i32;
            if t > 2.0 {
                let off = r.x[HEAD].x - r.to.pos.x;
                side = [side[0].min(off), side[1].max(off)];
            }
        }
        println!("{steps} steps in 10 s, slid {slid} m, head swings {:.2} m", side[1] - side[0]);
        assert!(slid < 0.002 && (8..45).contains(&steps) && side[1] - side[0] > 0.08);
    }

    /// The dead come to rest on the ground.
    #[test]
    fn dead_lie_down() {
        let map = Map::generate(7, 8);
        for kind in 0..BANNER {
            let (mut r, start) = walker(kind, &map);
            r.drop_dead(v2(4.0, 2.0));
            for _ in 0..600 {
                r.advance(&map, 1.0 / 60.0);
            }
            let p = r.points()[HEAD];
            let up = p.y - map.h(v2(p.x, p.z));
            println!("kind {kind}: head {up} m up, {} m away, asleep {}", p.distance_to(vec3(start, p.y)), r.asleep);
            assert!(r.asleep && up < 1.3 && p.distance_to(vec3(start, p.y)) < 9.0);
        }
    }

    /// The crowd is drawn thousands of times over, so its models must stay small.
    #[test]
    fn models_are_small() {
        for kind in 0..=BANNER {
            let (fine, crowd) = (crate::people::model(kind, true).triangles(), crate::people::model(kind, false).triangles());
            println!("kind {kind}: {fine} triangles near, {crowd} in the crowd");
            // There are few wagons, and each is a man, a horse and a cart.
            let most = if kind == 5 { (2300, 850) } else { (2000, 650) };
            assert!(fine < most.0 && crowd < most.1);
        }
        for p in crate::mesh::PROPS {
            println!("{p:?}: {}", crate::mesh::prop(p).triangles());
        }
    }

    /// Cost of a big battle. Run with --release -- --ignored --nocapture.
    #[test]
    #[ignore]
    fn cost() {
        let map = Map::generate(7, 8);
        let mut all: Vec<Rig> = (0..2000).map(|i| walker((i % 4) as u8, &map).0).collect();
        let t = std::time::Instant::now();
        for _ in 0..100 {
            all.iter_mut().for_each(|r| r.advance(&map, 1.0 / 60.0));
        }
        println!("2000 bodies: {:.2} ms per frame on one core", t.elapsed().as_secs_f32() * 10.0);
    }
}
