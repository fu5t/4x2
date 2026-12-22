//! Deterministic maths. Only + - * / sqrt and floor are allowed in the simulation:
//! they are exact in IEEE 754, so every PC gets the same bits. Never use sin, cos, powf or exp here.
use serde::{Deserialize, Serialize};
use std::ops::{Add, AddAssign, Mul, Neg, Sub, SubAssign};

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct V2 {
    pub x: f32,
    pub y: f32,
}
pub const fn v2(x: f32, y: f32) -> V2 {
    V2 { x, y }
}
impl V2 {
    pub fn dot(self, o: V2) -> f32 {
        self.x * o.x + self.y * o.y
    }
    pub fn len2(self) -> f32 {
        self.dot(self)
    }
    pub fn len(self) -> f32 {
        self.len2().sqrt()
    }
    pub fn dist(self, o: V2) -> f32 {
        (self - o).len()
    }
    /// Unit vector, or `or` when too short to have a direction.
    pub fn norm_or(self, or: V2) -> V2 {
        let l = self.len();
        if l > 1e-4 {
            self * (1.0 / l)
        } else {
            or
        }
    }
    pub fn clamp_len(self, max: f32) -> V2 {
        let l = self.len();
        if l > max {
            self * (max / l)
        } else {
            self
        }
    }
    /// Right-hand perpendicular.
    pub fn right(self) -> V2 {
        v2(-self.y, self.x)
    }
    pub fn lerp(self, o: V2, t: f32) -> V2 {
        self + (o - self) * t
    }
    pub fn finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite()
    }
}
impl Add for V2 {
    type Output = V2;
    fn add(self, o: V2) -> V2 {
        v2(self.x + o.x, self.y + o.y)
    }
}
impl Sub for V2 {
    type Output = V2;
    fn sub(self, o: V2) -> V2 {
        v2(self.x - o.x, self.y - o.y)
    }
}
impl Mul<f32> for V2 {
    type Output = V2;
    fn mul(self, s: f32) -> V2 {
        v2(self.x * s, self.y * s)
    }
}
impl Neg for V2 {
    type Output = V2;
    fn neg(self) -> V2 {
        v2(-self.x, -self.y)
    }
}
impl AddAssign for V2 {
    fn add_assign(&mut self, o: V2) {
        *self = *self + o
    }
}
impl SubAssign for V2 {
    fn sub_assign(&mut self, o: V2) {
        *self = *self - o
    }
}

/// Stateless hash, used wherever code runs in parallel.
pub fn hash(a: u32, b: u32, c: u32) -> u32 {
    let mut h = a.wrapping_mul(0x9E37_79B1) ^ b.wrapping_mul(0x85EB_CA77) ^ c.wrapping_mul(0xC2B2_AE3D);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297A_2D39);
    h ^ (h >> 15)
}
/// Hash mapped to 0..1.
pub fn hashf(a: u32, b: u32, c: u32) -> f32 {
    (hash(a, b, c) >> 8) as f32 / 16_777_216.0
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Rng(u32, u32);
impl Rng {
    pub fn new(seed: u32) -> Self {
        Rng(seed, 0)
    }
    pub fn next(&mut self) -> u32 {
        self.1 = self.1.wrapping_add(1);
        hash(self.0, self.1, 0x51)
    }
    pub fn f(&mut self) -> f32 {
        (self.next() >> 8) as f32 / 16_777_216.0
    }
    pub fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.f()
    }
    pub fn below(&mut self, n: usize) -> usize {
        (self.next() as usize) % n.max(1)
    }
    /// A random point in the unit disc, by rejection so that no trigonometry is needed.
    pub fn disc(&mut self) -> V2 {
        loop {
            let p = v2(self.range(-1.0, 1.0), self.range(-1.0, 1.0));
            if p.len2() <= 1.0 {
                return p;
            }
        }
    }
}

fn smooth(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}
/// Value noise, 0..1.
pub fn noise(seed: u32, x: f32, y: f32) -> f32 {
    let (xf, yf) = (x.floor(), y.floor());
    let (xi, yi) = (xf as i32 as u32, yf as i32 as u32);
    let (tx, ty) = (smooth(x - xf), smooth(y - yf));
    let h = |dx: u32, dy: u32| hashf(seed, xi.wrapping_add(dx), yi.wrapping_add(dy));
    let a = h(0, 0) + (h(1, 0) - h(0, 0)) * tx;
    let b = h(0, 1) + (h(1, 1) - h(0, 1)) * tx;
    a + (b - a) * ty
}
pub fn fbm(seed: u32, x: f32, y: f32, oct: u32) -> f32 {
    let (mut s, mut amp, mut f, mut tot) = (0.0, 1.0, 1.0, 0.0);
    for o in 0..oct {
        s += noise(seed.wrapping_add(o * 101), x * f, y * f) * amp;
        tot += amp;
        amp *= 0.5;
        f *= 2.0;
    }
    s / tot
}
