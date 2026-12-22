//! Low-poly models built in code. Vertex colour is the paint, its alpha is how much nation colour shows.
//! UV holds the moving part and its pivot height, UV2.x the pivot depth; the shaders do the animation.
use godot::classes::mesh::{ArrayType, PrimitiveType};
use godot::classes::ArrayMesh;
use godot::prelude::*;

pub const BODY: f32 = 0.0;
pub const CARGO: f32 = 5.0;
pub const FLAG: f32 = 9.0;

pub type C = [f32; 4];
pub const fn rgb(r: f32, g: f32, b: f32) -> C {
    [r, g, b, 0.0]
}
pub const TINT: C = [0.9, 0.9, 0.9, 1.0];
const SKIN: C = rgb(0.98, 0.76, 0.60);
pub const STEEL: C = rgb(0.76, 0.81, 0.88);
pub const LEATHER: C = rgb(0.55, 0.36, 0.24);
pub const WOODC: C = rgb(0.70, 0.46, 0.27);
const HORSE: C = rgb(0.62, 0.39, 0.24);
const CLOTH: C = rgb(0.90, 0.80, 0.62);
const STONE: C = rgb(0.76, 0.76, 0.78);
pub const DARK: C = rgb(0.17, 0.15, 0.19);
pub const PLASTER: C = rgb(0.99, 0.93, 0.80);
const ROOF: C = rgb(0.93, 0.38, 0.27);
pub const THATCH: C = rgb(0.96, 0.78, 0.38);

#[derive(Default)]
pub struct Mb {
    v: Vec<Vector3>,
    n: Vec<Vector3>,
    c: Vec<Color>,
    uv: Vec<Vector2>,
    uv2: Vec<Vector2>,
    part: f32,
    pivot: (f32, f32),
}
fn v3(x: f32, y: f32, z: f32) -> Vector3 {
    Vector3::new(x, y, z)
}

impl Mb {
    pub fn new() -> Self {
        Self::default()
    }
    /// Following shapes belong to this moving part, which turns about (y, z).
    pub fn part(&mut self, p: f32, y: f32, z: f32) -> &mut Self {
        self.part = p;
        self.pivot = (y, z);
        self
    }
    fn tri(&mut self, a: Vector3, b: Vector3, c: Vector3, col: C) {
        let n = (c - a).cross(b - a);
        let n = if n.length_squared() > 1e-12 { n.normalized() } else { Vector3::UP };
        for p in [a, b, c] {
            self.v.push(p);
            self.n.push(n);
            self.c.push(Color::from_rgba(col[0], col[1], col[2], col[3]));
            self.uv.push(Vector2::new(self.part, self.pivot.0));
            self.uv2.push(Vector2::new(self.pivot.1, 0.0));
        }
    }
    fn quad(&mut self, a: Vector3, b: Vector3, c: Vector3, d: Vector3, col: C) {
        self.tri(a, b, c, col);
        self.tri(a, c, d, col);
    }
    /// Axis-aligned box from its centre and size. `top` scales the upper face, for tapered shapes.
    fn taper(&mut self, p: [f32; 3], s: [f32; 3], top: f32, col: C) -> &mut Self {
        let (x, y, z) = (s[0] / 2.0, s[1] / 2.0, s[2] / 2.0);
        let o = v3(p[0], p[1], p[2]);
        let q = |a: f32, b: f32, c: f32| {
            let k = if b > 0.0 { top } else { 1.0 };
            o + v3(a * x * k, b * y, c * z * k)
        };
        let (a, b, c, d) = (q(-1., -1., -1.), q(1., -1., -1.), q(1., -1., 1.), q(-1., -1., 1.));
        let (e, f, g, h) = (q(-1., 1., -1.), q(1., 1., -1.), q(1., 1., 1.), q(-1., 1., 1.));
        self.quad(e, f, g, h, col);
        self.quad(d, h, g, c, col);
        self.quad(b, f, e, a, col);
        self.quad(c, g, f, b, col);
        self.quad(a, e, h, d, col);
        self
    }
    pub fn cube(&mut self, p: [f32; 3], s: [f32; 3], col: C) -> &mut Self {
        self.taper(p, s, 1.0, col)
    }
    /// Upright cylinder or cone with `k` sides, from the base centre.
    pub fn cone(&mut self, p: [f32; 3], r0: f32, r1: f32, h: f32, k: usize, col: C) -> &mut Self {
        let o = v3(p[0], p[1], p[2]);
        let at = |i: usize, r: f32, y: f32| {
            let a = i as f32 / k as f32 * std::f32::consts::TAU;
            o + v3(a.cos() * r, y, a.sin() * r)
        };
        for i in 0..k {
            let (a, b, c, d) = (at(i, r0, 0.0), at(i + 1, r0, 0.0), at(i + 1, r1, h), at(i, r1, h));
            if r1 > 0.0 {
                self.quad(a, b, c, d, col);
                self.tri(d, c, o + v3(0.0, h, 0.0), col);
            } else {
                self.tri(a, b, d, col);
            }
        }
        self
    }
    /// Gabled roof over a box footprint, ridge along z.
    fn gable(&mut self, p: [f32; 3], s: [f32; 3], col: C, end: C) -> &mut Self {
        let (x, h, z) = (s[0] / 2.0, s[1], s[2] / 2.0);
        let o = v3(p[0], p[1], p[2]);
        let (a, b, c, d) = (o + v3(-x, 0., -z), o + v3(x, 0., -z), o + v3(x, 0., z), o + v3(-x, 0., z));
        let (r, t) = (o + v3(0., h, -z), o + v3(0., h, z));
        self.quad(a, r, t, d, col);
        self.quad(c, t, r, b, col);
        self.tri(b, r, a, end);
        self.tri(d, t, c, end);
        // The edge of the roof is a thick slab.
        let w = 0.22;
        let (px, pz) = (v3(x, 0.0, 0.0), v3(0.0, 0.0, z));
        let edge = [col[0] * 0.78, col[1] * 0.74, col[2] * 0.78, col[3]];
        for s in [-1.0, 1.0] {
            let low = o + px * s - v3(0.0, w * 0.5, 0.0);
            self.bar_flat(low - pz * 1.03, low + pz * 1.03, w, edge);
            for e in [-1.03, 1.03] {
                self.beam(o + px * (s * 1.02) + pz * e, o + v3(0.0, h, 0.0) + pz * e, w * 0.6, edge);
            }
        }
        self
    }
    /// Triangle with a normal per corner, for round shapes. `t` is the place along a limb.
    fn soft(&mut self, p: [Vector3; 3], n: [Vector3; 3], t: [f32; 3], col: C) {
        if (p[1] - p[0]).cross(p[2] - p[0]).length_squared() < 1e-12 && t[0] == t[1] && t[1] == t[2] {
            return;
        }
        for i in 0..3 {
            self.v.push(p[i]);
            self.n.push(n[i]);
            self.c.push(Color::from_rgba(col[0], col[1], col[2], col[3]));
            self.uv.push(Vector2::new(self.part, t[i]));
            self.uv2.push(Vector2::ZERO);
        }
    }
    /// Rings of a shape turned about y: (radius x, y, radius z, slope of the normal), from top to bottom.
    fn turned(&mut self, o: [f32; 3], rings: &[(f32, f32, f32, f32)], k: usize, col: C) {
        let o = v3(o[0], o[1], o[2]);
        let at = |r: &(f32, f32, f32, f32), i: usize| {
            let a = i as f32 / k as f32 * std::f32::consts::TAU;
            let (c, s) = (a.cos(), a.sin());
            let flat = (1.0 - r.3 * r.3).max(0.0).sqrt();
            (o + v3(c * r.0, r.1, s * r.2), v3(c * flat, r.3, s * flat).normalized())
        };
        let t = [self.pivot.0; 3];
        for w in rings.windows(2) {
            for i in 0..k {
                let (a, b, c, d) = (at(&w[0], i), at(&w[0], i + 1), at(&w[1], i + 1), at(&w[1], i));
                self.soft([a.0, c.0, b.0], [a.1, c.1, b.1], t, col);
                self.soft([a.0, d.0, c.0], [a.1, d.1, c.1], t, col);
            }
        }
    }
    fn arc(r: [f32; 3], rings: usize, to: f32) -> Vec<(f32, f32, f32, f32)> {
        (0..=rings)
            .map(|i| {
                let (s, c) = (i as f32 / rings as f32 * to).sin_cos();
                (r[0] * s, r[1] * c, r[2] * s, c)
            })
            .collect()
    }
    /// Smooth ellipsoid.
    pub fn ball(&mut self, p: [f32; 3], r: [f32; 3], k: usize, rings: usize, col: C) -> &mut Self {
        self.turned(p, &Self::arc(r, rings, std::f32::consts::PI), k, col);
        self
    }
    /// Upper half of a ball.
    pub fn dome(&mut self, p: [f32; 3], r: [f32; 3], k: usize, rings: usize, col: C) -> &mut Self {
        self.turned(p, &Self::arc(r, rings, std::f32::consts::FRAC_PI_2), k, col);
        self
    }
    /// Smooth open cylinder from radius `r0` at the bottom to `r1`, `flat` times as deep as wide.
    pub fn tube(&mut self, p: [f32; 3], r0: f32, r1: f32, h: f32, flat: f32, k: usize, col: C) -> &mut Self {
        self.turned(p, &[(r1, h, r1 * flat, 0.0), (r0, 0.0, r0 * flat, 0.0)], k, col);
        self
    }
    /// Rubber limb. The shader bends it along its joints.
    pub fn noodle(&mut self, r0: f32, r1: f32, k: usize, n: usize, col: C) -> &mut Self {
        self.limb(r0, r1, 0.0, 1.0, k, n, col)
    }
    /// Cuff or hoof on the last part of a limb.
    pub fn noodle_end(&mut self, r: f32, k: usize, col: C) -> &mut Self {
        self.limb(r * 0.95, r * 1.15, 0.82, 1.0, k, 1, col)
    }
    fn limb(&mut self, r0: f32, r1: f32, from: f32, to: f32, k: usize, n: usize, col: C) -> &mut Self {
        let at = |i: usize, j: usize| {
            let (s, c) = (i as f32 / k as f32 * std::f32::consts::TAU).sin_cos();
            let u = j as f32 / n as f32;
            let r = r0 + (r1 - r0) * u;
            (v3(c * r, 0.0, s * r), v3(c, 0.0, s), from + (to - from) * u)
        };
        for j in 0..n {
            for i in 0..k {
                let (a, b, c, d) = (at(i, j), at(i, j + 1), at(i + 1, j + 1), at(i + 1, j));
                self.soft([a.0, b.0, c.0], [a.1, b.1, c.1], [a.2, b.2, c.2], col);
                self.soft([a.0, c.0, d.0], [a.1, c.1, d.1], [a.2, c.2, d.2], col);
            }
        }
        self
    }
    /// Four-sided point along z.
    pub fn spike(&mut self, p: [f32; 3], r: f32, l: f32, col: C) -> &mut Self {
        let o = v3(p[0], p[1], p[2]);
        let q = [v3(r, 0., 0.), v3(0., r, 0.), v3(-r, 0., 0.), v3(0., -r, 0.)];
        for i in 0..4 {
            self.tri(o + q[(i + 1) % 4], o + q[i], o + v3(0.0, 0.0, l), col);
            self.tri(o + q[i], o + q[(i + 1) % 4], o - v3(0.0, 0.0, l * 0.3), col);
        }
        self
    }
    /// Square bar between two places.
    pub fn bar(&mut self, a: [f32; 3], b: [f32; 3], r: f32, col: C) -> &mut Self {
        let (a, b) = (v3(a[0], a[1], a[2]), v3(b[0], b[1], b[2]));
        let d = (b - a).normalized();
        let x = if d.x.abs() < 0.9 { Vector3::RIGHT } else { Vector3::UP };
        let u = d.cross(x).normalized() * r;
        let w = d.cross(u);
        let q = [u + w, w - u, -u - w, u - w];
        for i in 0..4 {
            let (s, t) = (q[i], q[(i + 1) % 4]);
            self.quad(a + t, b + t, b + s, a + s, col);
        }
        self.quad(b + q[3], b + q[0], b + q[1], b + q[2], col);
        self.quad(a + q[2], a + q[1], a + q[0], a + q[3], col);
        self
    }
    /// Closes a cone from below.
    fn under(&mut self, y: f32, r: f32, k: usize, col: C) {
        let at = |i: usize| {
            let (s, c) = (i as f32 / k as f32 * std::f32::consts::TAU).sin_cos();
            v3(c * r, y, s * r)
        };
        for i in 0..k {
            self.tri(v3(0.0, y + 0.25, 0.0), at(i), at(i + 1), col);
        }
    }
    fn bar_flat(&mut self, a: Vector3, b: Vector3, r: f32, col: C) {
        let m = (a + b) * 0.5;
        self.cube([m.x, m.y, m.z], [r, r, (b.z - a.z).abs()], col);
    }
    fn beam(&mut self, a: Vector3, b: Vector3, r: f32, col: C) {
        self.bar([a.x, a.y, a.z], [b.x, b.y, b.z], r, col);
    }
    /// Ball with flat faces and a lumpy surface, for leaves and rocks.
    fn lump(&mut self, p: [f32; 3], r: [f32; 3], k: usize, rings: usize, col: C) -> &mut Self {
        let o = v3(p[0], p[1], p[2]);
        let at = |i: usize, j: usize| {
            let (s, c) = (j as f32 / rings as f32 * std::f32::consts::PI).sin_cos();
            let a = (i % k) as f32 + if j % 2 == 0 { 0.5 } else { 0.0 };
            let (sa, ca) = (a / k as f32 * std::f32::consts::TAU).sin_cos();
            let q = 0.92 + 0.16 * sim::math::hashf((i % k) as u32, j as u32, (p[0] * 9.0 + p[1] * 7.0) as i32 as u32);
            let q = if j == 0 || j == rings { 1.0 } else { q };
            o + v3(r[0] * s * ca * q, r[1] * c * q, r[2] * s * sa * q)
        };
        for j in 0..rings {
            // Lighter on top, darker below, as if the sky painted it.
            let f = 1.10 - 0.30 * j as f32 / (rings - 1).max(1) as f32;
            let c = [col[0] * f, col[1] * f, col[2] * f, col[3]];
            for i in 0..k {
                let (a, b, d, e) = (at(i, j), at(i + 1, j), at(i, j + 1), at(i + 1, j + 1));
                if j % 2 == 0 {
                    // The lower ring is turned back by half a face.
                    if j > 0 {
                        self.tri(a, e, b, c);
                    }
                    self.tri(a, d, e, c);
                } else {
                    self.tri(a, d, b, c);
                    if j + 1 < rings {
                        self.tri(b, d, e, c);
                    }
                }
            }
        }
        self
    }
    /// Round shield facing z, with a rim.
    pub fn disc(&mut self, p: [f32; 3], r: f32, w: f32, k: usize, col: C, rim: C) -> &mut Self {
        let o = v3(p[0], p[1], p[2]);
        let at = |i: usize, r: f32, z: f32| {
            let (s, c) = (i as f32 / k as f32 * std::f32::consts::TAU).sin_cos();
            o + v3(c * r, s * r, z)
        };
        for i in 0..k {
            let j = i + 1;
            self.tri(o + v3(0., 0., w * 1.3), at(j, r * 0.84, w), at(i, r * 0.84, w), col);
            self.quad(at(i, r * 0.84, w), at(j, r * 0.84, w), at(j, r, w * 0.8), at(i, r, w * 0.8), rim);
            self.quad(at(i, r, w * 0.8), at(j, r, w * 0.8), at(j, r, 0.0), at(i, r, 0.0), rim);
            self.tri(o, at(i, r, 0.0), at(j, r, 0.0), WOODC);
        }
        self
    }
    /// Wheel lying along x, for a part whose turning is done by the shader.
    pub fn wheel_at(&mut self, p: [f32; 3], r: f32, w: f32, k: usize, col: C, hub: C) -> &mut Self {
        let at = |i: usize, x: f32, r: f32| {
            let (s, c) = (i as f32 / k as f32 * std::f32::consts::TAU).sin_cos();
            v3(p[0] + x, p[1] + c * r, p[2] + s * r)
        };
        for i in 0..k {
            let c = if i % 3 == 0 { [col[0] * 0.72, col[1] * 0.72, col[2] * 0.72, 0.0] } else { col };
            self.quad(at(i, -w, r), at(i, w, r), at(i + 1, w, r), at(i + 1, -w, r), DARK);
            for (x, s) in [(w, 1.0), (-w, -1.0)] {
                let (a, b) = if s > 0.0 { (i, i + 1) } else { (i + 1, i) };
                self.tri(at(a, x, r), v3(p[0] + x, p[1], p[2]), at(b, x, r), c);
                self.tri(at(a, x * 1.6, r * 0.3), v3(p[0] + x * 1.8, p[1], p[2]), at(b, x * 1.6, r * 0.3), hub);
            }
        }
        self
    }
    /// Both sides of a banner's cloth. x is the side, y the edge and the limb place the column.
    pub fn cloth(&mut self, part: f32) -> &mut Self {
        self.part(part, 0.0, 0.0);
        for i in 0..4 {
            let (a, b) = (i as f32, (i + 1) as f32);
            for s in [1.0, -1.0] {
                let (p, q) = (v3(s, 0., 0.), v3(s, 1., 0.));
                let n = [Vector3::RIGHT; 3];
                let (one, two) = ([(p, a), (p, b), (q, b)], [(p, a), (q, b), (q, a)]);
                for t in [one, two] {
                    let t = if s > 0.0 { t } else { [t[0], t[2], t[1]] };
                    self.soft(t.map(|v| v.0), n, t.map(|v| v.1), TINT);
                }
            }
        }
        self
    }
    #[cfg(test)]
    pub fn triangles(&self) -> usize {
        self.v.len() / 3
    }
    pub fn build(&self) -> Gd<ArrayMesh> {
        let mut arrays = VarArray::new();
        arrays.resize(ArrayType::MAX.ord() as usize, &Variant::nil());
        let pack: Vec<(ArrayType, Variant)> = vec![
            (ArrayType::VERTEX, PackedVector3Array::from(self.v.as_slice()).to_variant()),
            (ArrayType::NORMAL, PackedVector3Array::from(self.n.as_slice()).to_variant()),
            (ArrayType::COLOR, PackedColorArray::from(self.c.as_slice()).to_variant()),
            (ArrayType::TEX_UV, PackedVector2Array::from(self.uv.as_slice()).to_variant()),
            (ArrayType::TEX_UV2, PackedVector2Array::from(self.uv2.as_slice()).to_variant()),
        ];
        for (k, v) in pack {
            arrays.set(k.ord() as usize, &v);
        }
        let mut m = ArrayMesh::new_gd();
        m.add_surface_from_arrays(PrimitiveType::TRIANGLES, &arrays);
        m
    }
}

/// Unit seen from far away, in the order of the simulation's `Kind`: a few faces that keep the shape of people.rs.
pub fn unit_far(k: usize) -> Mb {
    let mut m = Mb::new();
    m.part(BODY, 0.0, 0.0);
    let man = |m: &mut Mb, y: f32, z: f32, coat: C, hat: C| {
        m.taper([0.0, y + 0.95, z], [0.44, 0.66, 0.38], 1.1, coat);
        m.cube([0.0, y + 1.52, z], [0.42, 0.40, 0.42], SKIN);
        m.taper([0.0, y + 1.78, z], [0.52, 0.22, 0.52], 0.6, hat);
    };
    match k {
        3 => {
            m.cube([0.0, 1.12, 0.0], [0.6, 0.62, 1.7], HORSE);
            m.cube([0.0, 1.65, 0.95], [0.30, 0.75, 0.45], HORSE);
            m.taper([0.0, 0.42, 0.0], [0.35, 0.85, 1.2], 1.2, HORSE);
            man(&mut m, 0.62, 0.0, TINT, STEEL);
        }
        5 => {
            m.cube([0.0, 0.95, -0.75], [1.4, 0.55, 2.2], WOODC);
            m.cube([0.0, 1.0, 1.85], [0.6, 1.1, 1.7], rgb(0.80, 0.63, 0.44));
            m.part(CARGO, 0.85, -0.85).taper([0.0, 1.45, -0.90], [1.2, 0.8, 1.6], 0.6, TINT);
        }
        4 => {
            m.cube([0.0, 0.32, 0.0], [0.36, 0.64, 0.24], CLOTH);
            man(&mut m, 0.0, 0.0, CLOTH, THATCH);
            m.part(CARGO, 1.15, -0.32).cube([0.0, 1.15, -0.42], [0.60, 0.65, 0.5], TINT);
        }
        _ => {
            m.cube([0.0, 0.32, 0.0], [0.36, 0.64, 0.24], CLOTH);
            man(&mut m, 0.0, 0.0, TINT, if k == 2 { TINT } else { STEEL });
            if k == 0 {
                m.cube([0.32, 1.5, 0.2], [0.07, 2.6, 0.07], WOODC);
            }
        }
    }
    m
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(usize)]
pub enum Prop {
    HouseA,
    HouseB,
    HouseC,
    Barracks,
    Smithy,
    Tower,
    Market,
    Barn,
    LumberHut,
    MineHead,
    Heap,
    Banner,
    Arrow,
    Well,
    Scaffold,
    Oak,
    Pine,
    OakFar,
    PineFar,
    Tuft,
    Flower,
    Rock,
}
pub const PROPS: [Prop; 22] = [
    Prop::HouseA,
    Prop::HouseB,
    Prop::HouseC,
    Prop::Barracks,
    Prop::Smithy,
    Prop::Tower,
    Prop::Market,
    Prop::Barn,
    Prop::LumberHut,
    Prop::MineHead,
    Prop::Heap,
    Prop::Banner,
    Prop::Arrow,
    Prop::Well,
    Prop::Scaffold,
    Prop::Oak,
    Prop::Pine,
    Prop::OakFar,
    Prop::PineFar,
    Prop::Tuft,
    Prop::Flower,
    Prop::Rock,
];

fn windows(m: &mut Mb, w: f32, z: f32, y: f32) {
    for x in [-0.28, 0.28] {
        m.cube([x * w, y, z], [0.72, 0.82, 0.10], WOODC);
        m.cube([x * w, y, z + 0.03], [0.5, 0.6, 0.10], rgb(0.44, 0.74, 0.88));
    }
}
pub fn prop(p: Prop) -> Mb {
    let mut m = Mb::new();
    match p {
        // Houses are drawn for a collision radius of 3 m.
        Prop::HouseA => {
            m.taper([0.0, 1.4, 0.0], [3.8, 2.8, 4.2], 1.10, PLASTER);
            m.cube([0.0, 0.2, 0.0], [4.1, 0.4, 4.5], STONE);
            m.cube([0.0, 1.5, 0.0], [4.12, 0.18, 4.52], WOODC);
            m.gable([0.0, 2.8, 0.0], [4.8, 2.2, 5.0], ROOF, PLASTER);
            m.cube([1.1, 4.4, -1.0], [0.55, 1.6, 0.55], STONE);
            m.cube([0.0, 0.95, 2.22], [0.9, 1.9, 0.08], WOODC);
            windows(&mut m, 4.6, 2.22, 1.9);
        }
        Prop::HouseB => {
            m.taper([0.0, 1.1, 0.0], [3.7, 2.2, 4.4], 1.10, rgb(0.95, 0.72, 0.50));
            m.cube([0.0, 0.2, 0.0], [4.0, 0.4, 4.7], STONE);
            m.gable([0.0, 2.2, 0.0], [4.8, 2.5, 5.4], THATCH, rgb(0.95, 0.72, 0.50));
            m.cube([0.0, 0.9, 2.32], [0.9, 1.8, 0.08], WOODC);
        }
        Prop::HouseC => {
            m.cube([0.0, 0.9, 0.0], [4.2, 1.8, 4.2], STONE);
            m.taper([0.0, 2.8, 0.0], [4.4, 2.0, 4.4], 1.05, PLASTER);
            for x in [-2.2, 0.0, 2.2] {
                m.cube([x, 2.8, 0.0], [0.18, 2.0, 4.58], WOODC);
            }
            m.gable([0.0, 3.8, 0.0], [5.1, 2.4, 5.1], rgb(0.36, 0.58, 0.78), PLASTER);
            m.cube([0.0, 0.85, 2.12], [1.0, 1.7, 0.08], WOODC);
            windows(&mut m, 4.6, 2.30, 2.9);
        }
        Prop::Barracks => {
            m.cube([0.0, 1.6, 0.0], [4.4, 3.2, 6.4], STONE);
            m.gable([0.0, 3.2, 0.0], [5.2, 2.0, 7.0], rgb(0.44, 0.46, 0.60), STONE);
            m.cube([0.0, 1.1, 3.22], [1.5, 2.2, 0.08], WOODC);
            for x in [-1.6, 1.6] {
                m.cube([x, 1.9, 3.26], [0.8, 1.9, 0.05], TINT);
            }
        }
        Prop::Smithy => {
            m.cube([0.0, 1.3, -0.6], [4.4, 2.6, 3.2], STONE);
            m.gable([0.0, 2.6, 0.0], [5.0, 1.8, 5.0], rgb(0.56, 0.42, 0.50), WOODC);
            m.taper([-1.5, 3.4, -1.4], [1.2, 5.0, 1.2], 0.7, STONE);
            m.cube([0.0, 0.6, 1.6], [1.0, 0.7, 0.7], DARK);
            m.cube([1.4, 0.5, 1.5], [0.9, 0.9, 0.9], rgb(1.0, 0.52, 0.16));
            for x in [-2.2, 2.2] {
                m.cube([x, 1.3, 2.2], [0.2, 2.6, 0.2], WOODC);
            }
        }
        Prop::Tower => {
            m.cone([0.0, 0.0, 0.0], 2.3, 1.8, 8.0, 10, STONE);
            m.cone([0.0, 8.0, 0.0], 2.4, 2.4, 1.1, 10, STONE);
            for i in 0..5 {
                let a = i as f32 / 5.0 * std::f32::consts::TAU;
                m.cube([a.cos() * 2.1, 9.4, a.sin() * 2.1], [0.7, 0.7, 0.7], STONE);
            }
            m.cube([0.0, 11.4, 0.0], [0.1, 5.0, 0.1], WOODC);
            m.part(FLAG, 0.0, 0.0);
            flag(&mut m, 13.0, 2.4, 1.3);
        }
        Prop::Market => {
            for (x, z, c) in [(-2.0, 0.0, TINT), (2.0, 0.6, PLASTER)] {
                m.cube([x, 0.5, z], [2.4, 1.0, 1.4], WOODC);
                m.gable([x, 2.2, z], [3.0, 0.8, 2.4], c, c);
                for dx in [-1.2, 1.2] {
                    m.cube([x + dx, 1.1, z + 0.9], [0.1, 2.2, 0.1], WOODC);
                }
                m.cube([x - 0.5, 1.15, z], [0.7, 0.3, 0.9], rgb(0.78, 0.30, 0.18));
                m.cube([x + 0.5, 1.15, z], [0.7, 0.3, 0.9], rgb(0.80, 0.66, 0.24));
            }
        }
        Prop::Barn => {
            m.cube([0.0, 1.7, 0.0], [5.0, 3.4, 7.0], rgb(0.88, 0.34, 0.28));
            m.gable([0.0, 3.4, 0.0], [5.8, 2.6, 7.6], THATCH, rgb(0.88, 0.34, 0.28));
            m.cube([0.0, 1.3, 3.52], [2.2, 2.6, 0.08], WOODC);
        }
        Prop::LumberHut => {
            m.cube([0.0, 1.1, 0.0], [3.6, 2.2, 4.0], WOODC);
            m.gable([0.0, 2.2, 0.0], [4.6, 1.8, 4.8], rgb(0.40, 0.66, 0.44), WOODC);
            for (x, y) in [(3.2, 0.3), (3.8, 0.3), (4.4, 0.3), (3.5, 0.8), (4.1, 0.8)] {
                m.cube([x, y, 0.0], [0.5, 0.5, 4.2], rgb(0.86, 0.62, 0.38));
            }
        }
        Prop::MineHead => {
            m.taper([0.0, 2.2, -1.5], [8.0, 4.4, 6.0], 0.45, rgb(0.64, 0.62, 0.70));
            m.cube([0.0, 1.3, 1.45], [2.4, 2.6, 0.5], DARK);
            for x in [-1.3, 1.3] {
                m.cube([x, 1.4, 1.75], [0.3, 2.8, 0.3], WOODC);
            }
            m.cube([0.0, 2.8, 1.75], [3.2, 0.3, 0.35], WOODC);
            m.taper([4.6, 0.7, 1.0], [2.6, 1.4, 2.6], 0.3, rgb(0.72, 0.54, 0.50));
        }
        Prop::Heap => {
            m.lump([0.0, 0.25, 0.0], [1.0, 0.55, 1.0], 7, 4, TINT);
            m.lump([0.15, 0.75, -0.1], [0.62, 0.48, 0.62], 6, 4, TINT);
        }
        Prop::Banner => {
            m.cube([0.0, 2.3, 0.0], [0.09, 4.6, 0.09], WOODC);
            m.cone([0.0, 4.6, 0.0], 0.12, 0.0, 0.3, 4, rgb(0.85, 0.70, 0.25));
            m.part(FLAG, 0.0, 0.0);
            flag(&mut m, 4.4, 1.7, 1.2);
        }
        Prop::Arrow => {
            m.cube([0.0, 0.0, 0.0], [0.05, 0.05, 0.95], WOODC);
            m.cube([0.0, 0.0, -0.42], [0.14, 0.02, 0.18], PLASTER);
            m.cube([0.0, 0.0, 0.50], [0.07, 0.07, 0.10], STEEL);
        }
        Prop::Well => {
            m.cone([0.0, 0.0, 0.0], 1.1, 1.1, 0.9, 8, STONE);
            for x in [-0.95, 0.95] {
                m.cube([x, 1.4, 0.0], [0.13, 2.0, 0.13], WOODC);
            }
            m.gable([0.0, 2.4, 0.0], [2.6, 0.7, 1.8], ROOF, WOODC);
        }
        Prop::Scaffold => {
            for (x, z) in [(-2.0, -2.0), (2.0, -2.0), (-2.0, 2.0), (2.0, 2.0)] {
                m.cube([x, 2.2, z], [0.16, 4.4, 0.16], WOODC);
            }
            for y in [1.6, 3.4] {
                m.cube([0.0, y, -2.0], [4.4, 0.12, 0.9], WOODC);
                m.cube([0.0, y, 2.0], [4.4, 0.12, 0.9], WOODC);
            }
            m.cube([0.0, 0.8, 0.0], [3.0, 1.6, 3.0], STONE);
        }
        // The share of instance colour in leaves gives every tree its own green.
        Prop::Oak => {
            m.cone([0.0, 0.0, 0.0], 0.34, 0.20, 2.4, 6, LEATHER);
            let g = [0.40, 0.76, 0.30, 0.55];
            m.lump([0.0, 3.3, 0.0], [1.9, 1.6, 1.9], 7, 5, g);
            m.lump([1.0, 2.5, 0.6], [1.15, 0.95, 1.15], 6, 4, g);
            m.lump([-0.8, 2.7, -0.9], [1.2, 1.0, 1.2], 6, 4, g);
        }
        Prop::Pine => {
            m.cone([0.0, 0.0, 0.0], 0.28, 0.17, 1.6, 6, LEATHER);
            let g = |f: f32| [0.18 * f, 0.56 * f, 0.40 * f, 0.35];
            m.cone([0.0, 1.0, 0.0], 1.95, 0.35, 2.3, 7, g(0.88));
            m.cone([0.0, 2.7, 0.0], 1.45, 0.25, 2.0, 7, g(1.0));
            m.cone([0.0, 4.2, 0.0], 1.0, 0.0, 2.1, 7, g(1.12));
            for (y, r, f) in [(1.0, 1.95, 0.6), (2.7, 1.45, 0.7), (4.2, 1.0, 0.8)] {
                m.under(y, r, 7, g(f));
            }
        }
        Prop::OakFar => {
            m.lump([0.0, 2.9, 0.0], [2.1, 1.9, 2.1], 5, 3, [0.40, 0.76, 0.30, 0.55]);
        }
        Prop::PineFar => {
            m.cone([0.0, 0.8, 0.0], 1.75, 0.0, 5.5, 4, [0.18, 0.56, 0.40, 0.35]);
        }
        Prop::Tuft => {
            // Blades in root colour below and light above are done by the shader.
            for i in 0..5 {
                let (s, c) = (i as f32 * 2.4).sin_cos();
                let (x, z, r) = (s * 0.10, c * 0.10, 0.035);
                let top = v3(x + s * 0.13, 0.30 + 0.05 * (i % 3) as f32, z + c * 0.13);
                let (a, b) = (v3(x - c * r, 0.0, z + s * r), v3(x + c * r, 0.0, z - s * r));
                for t in [[a, b, top], [b, a, top]] {
                    m.soft(t, [Vector3::UP; 3], [0.0; 3], TINT);
                }
            }
        }
        Prop::Flower => {
            m.bar([0.0, 0.0, 0.0], [0.03, 0.30, 0.0], 0.014, rgb(0.36, 0.62, 0.26));
            m.lump([0.03, 0.33, 0.0], [0.085, 0.05, 0.085], 5, 3, TINT);
            m.lump([0.03, 0.37, 0.0], [0.035, 0.03, 0.035], 4, 3, rgb(1.0, 0.84, 0.30));
        }
        Prop::Rock => {
            m.lump([0.0, 0.10, 0.0], [0.42, 0.30, 0.34], 6, 4, STONE);
        }
    }
    m
}
/// Two-sided cloth in strips, so that it can wave.
fn flag(m: &mut Mb, top: f32, w: f32, h: f32) {
    for i in 0..4 {
        let (a, b) = (i as f32 / 4.0 * w + 0.05, (i + 1) as f32 / 4.0 * w + 0.05);
        let q = [v3(0.0, top, a), v3(0.0, top, b), v3(0.0, top - h, b), v3(0.0, top - h, a)];
        m.quad(q[0], q[1], q[2], q[3], TINT);
        m.quad(q[3], q[2], q[1], q[0], TINT);
    }
}
