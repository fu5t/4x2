//! Low-poly models built in code. Vertex colour is the paint, its alpha is how much nation colour shows.
//! UV holds the moving part and its pivot height, UV2.x the pivot depth; the shaders do the animation.
use godot::classes::mesh::{ArrayType, PrimitiveType};
use godot::classes::ArrayMesh;
use godot::prelude::*;

pub const BODY: f32 = 0.0;
pub const LEG_L: f32 = 1.0;
pub const LEG_R: f32 = 2.0;
pub const ARM_R: f32 = 3.0;
pub const ARM_L: f32 = 4.0;
pub const CARGO: f32 = 5.0;
pub const WHEEL: f32 = 8.0;
pub const FLAG: f32 = 9.0;

type C = [f32; 4];
pub const fn rgb(r: f32, g: f32, b: f32) -> C {
    [r, g, b, 0.0]
}
pub const TINT: C = [0.9, 0.9, 0.9, 1.0];
const SKIN: C = rgb(0.80, 0.60, 0.47);
const STEEL: C = rgb(0.62, 0.65, 0.70);
const LEATHER: C = rgb(0.36, 0.25, 0.17);
const WOODC: C = rgb(0.48, 0.34, 0.21);
const CLOTH: C = rgb(0.55, 0.49, 0.38);
const STONE: C = rgb(0.60, 0.59, 0.56);
const DARK: C = rgb(0.16, 0.14, 0.13);
const PLASTER: C = rgb(0.86, 0.80, 0.68);
const ROOF: C = rgb(0.60, 0.27, 0.18);
const THATCH: C = rgb(0.70, 0.58, 0.32);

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
    fn part(&mut self, p: f32, y: f32, z: f32) -> &mut Self {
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
    fn cube(&mut self, p: [f32; 3], s: [f32; 3], col: C) -> &mut Self {
        self.taper(p, s, 1.0, col)
    }
    /// Upright cylinder or cone with `k` sides, from the base centre.
    fn cone(&mut self, p: [f32; 3], r0: f32, r1: f32, h: f32, k: usize, col: C) -> &mut Self {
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
    /// Wheel: a cylinder lying along x.
    fn wheel(&mut self, p: [f32; 3], r: f32, w: f32, col: C) -> &mut Self {
        self.part(WHEEL, p[1], p[2]);
        let k = 8;
        let at = |i: usize, x: f32| {
            let a = i as f32 / k as f32 * std::f32::consts::TAU;
            v3(p[0] + x, p[1] + a.cos() * r, p[2] + a.sin() * r)
        };
        for i in 0..k {
            let shade = if i % 2 == 0 { col } else { [col[0] * 0.75, col[1] * 0.75, col[2] * 0.75, 0.0] };
            self.quad(at(i, -w), at(i, w), at(i + 1, w), at(i + 1, -w), DARK);
            self.tri(at(i, w), v3(p[0] + w, p[1], p[2]), at(i + 1, w), shade);
            self.tri(at(i + 1, -w), v3(p[0] - w, p[1], p[2]), at(i, -w), shade);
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
        self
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

fn man(m: &mut Mb, y: f32, coat: C, hat: C) {
    m.part(BODY, 0.0, 0.0);
    m.taper([0.0, y + 1.14, 0.0], [0.44, 0.62, 0.27], 1.1, coat);
    m.cube([0.0, y + 0.86, 0.0], [0.46, 0.08, 0.29], LEATHER);
    m.cube([0.0, y + 1.60, 0.01], [0.21, 0.25, 0.22], SKIN);
    m.taper([0.0, y + 1.72, 0.0], [0.27, 0.15, 0.28], 0.6, hat);
}
fn legs(m: &mut Mb, col: C) {
    m.part(LEG_L, 0.84, 0.0).cube([-0.12, 0.42, 0.0], [0.17, 0.84, 0.19], col);
    m.part(LEG_R, 0.84, 0.0).cube([0.12, 0.42, 0.0], [0.17, 0.84, 0.19], col);
}

/// Detailed model for unit kind `k`, in the order of the simulation's `Kind`.
pub fn unit(k: usize) -> Mb {
    let mut m = Mb::new();
    match k {
        0 | 1 => {
            legs(&mut m, LEATHER);
            man(&mut m, 0.0, TINT, STEEL);
            m.part(ARM_R, 1.38, 0.0).cube([0.30, 1.12, 0.05], [0.13, 0.55, 0.14], if k == 0 { CLOTH } else { STEEL });
            if k == 0 {
                m.cube([0.32, 1.35, 0.14], [0.045, 2.7, 0.045], WOODC);
                m.taper([0.32, 2.82, 0.14], [0.10, 0.30, 0.05], 0.1, STEEL);
            } else {
                m.cube([0.32, 0.86, 0.45], [0.05, 0.09, 0.85], STEEL);
                m.cube([0.32, 0.86, 0.10], [0.06, 0.20, 0.07], LEATHER);
            }
            m.part(ARM_L, 1.38, 0.0);
            if k == 0 {
                m.cube([-0.34, 1.08, 0.20], [0.50, 0.62, 0.06], TINT);
                m.cube([-0.34, 1.08, 0.24], [0.14, 0.14, 0.05], STEEL);
            } else {
                m.taper([-0.32, 1.00, 0.20], [0.42, 0.82, 0.06], 1.15, TINT);
                m.cube([-0.32, 1.05, 0.24], [0.08, 0.70, 0.02], STEEL);
            }
        }
        2 => {
            legs(&mut m, CLOTH);
            man(&mut m, 0.0, TINT, rgb(0.30, 0.36, 0.22));
            m.cube([0.10, 1.22, -0.20], [0.15, 0.50, 0.13], LEATHER);
            m.part(ARM_R, 1.38, 0.0).cube([0.28, 1.14, 0.06], [0.12, 0.52, 0.13], CLOTH);
            m.part(ARM_L, 1.38, 0.0).cube([-0.28, 1.14, 0.06], [0.12, 0.52, 0.13], CLOTH);
            m.cube([-0.30, 1.05, 0.34], [0.04, 0.55, 0.06], WOODC);
            m.cube([-0.30, 1.42, 0.27], [0.04, 0.32, 0.06], WOODC);
            m.cube([-0.30, 0.68, 0.27], [0.04, 0.32, 0.06], WOODC);
        }
        3 => {
            let coat = rgb(0.33, 0.21, 0.13);
            horse(&mut m, coat, 0.0);
            m.cube([0.0, 1.52, -0.05], [0.66, 0.12, 0.80], TINT);
            man(&mut m, 0.70, TINT, STEEL);
            m.cube([-0.33, 1.25, 0.05], [0.14, 0.70, 0.18], LEATHER);
            m.cube([0.33, 1.25, 0.05], [0.14, 0.70, 0.18], LEATHER);
            m.part(ARM_R, 2.05, 0.0).cube([0.32, 1.85, 0.08], [0.13, 0.50, 0.14], STEEL);
            m.cube([0.34, 1.66, 0.62], [0.05, 0.08, 1.05], STEEL);
            m.part(ARM_L, 2.05, 0.0).cube([-0.36, 1.78, 0.14], [0.07, 0.55, 0.45], TINT);
        }
        4 => {
            legs(&mut m, rgb(0.38, 0.32, 0.26));
            man(&mut m, 0.0, CLOTH, THATCH);
            m.cube([0.0, 1.69, 0.0], [0.46, 0.04, 0.46], THATCH);
            m.part(ARM_R, 1.38, 0.0).cube([0.28, 1.14, 0.06], [0.12, 0.52, 0.13], CLOTH);
            m.cube([0.29, 0.90, 0.40], [0.04, 0.05, 0.95], WOODC);
            m.part(ARM_L, 1.38, 0.0).cube([-0.28, 1.14, 0.06], [0.12, 0.52, 0.13], CLOTH);
            m.part(CARGO, 1.25, -0.32).taper([0.0, 1.28, -0.36], [0.50, 0.55, 0.36], 0.75, TINT);
        }
        _ => {
            m.part(BODY, 0.0, 0.0);
            m.cube([0.0, 0.80, -0.75], [1.35, 0.10, 2.1], WOODC);
            m.cube([-0.66, 1.05, -0.75], [0.07, 0.42, 2.1], WOODC);
            m.cube([0.66, 1.05, -0.75], [0.07, 0.42, 2.1], WOODC);
            m.cube([0.0, 1.05, -1.78], [1.35, 0.42, 0.07], WOODC);
            m.cube([-0.30, 0.72, 0.95], [0.06, 0.07, 1.6], WOODC);
            m.cube([0.30, 0.72, 0.95], [0.06, 0.07, 1.6], WOODC);
            man(&mut m, 0.42, CLOTH, THATCH);
            for z in [-0.2, -1.4] {
                m.wheel([-0.78, 0.45, z], 0.45, 0.05, WOODC);
                m.wheel([0.78, 0.45, z], 0.45, 0.05, WOODC);
            }
            horse(&mut m, rgb(0.45, 0.33, 0.22), 1.55);
            m.part(CARGO, 0.85, -0.85);
            m.taper([0.0, 1.22, -0.90], [1.18, 0.75, 1.60], 0.62, TINT);
        }
    }
    m
}
fn horse(m: &mut Mb, coat: C, z: f32) {
    let mane = rgb(0.14, 0.10, 0.08);
    m.part(BODY, 0.0, 0.0);
    m.cube([0.0, 1.18, z], [0.52, 0.58, 1.50], coat);
    m.taper([0.0, 1.62, z + 0.80], [0.26, 0.75, 0.42], 0.75, coat);
    m.cube([0.0, 1.92, z + 1.05], [0.22, 0.26, 0.58], coat);
    m.cube([0.0, 1.72, z + 0.60], [0.08, 0.62, 0.14], mane);
    m.cube([0.0, 1.10, z - 0.82], [0.12, 0.62, 0.12], mane);
    for (p, x, dz) in [(LEG_L, -0.17, 0.58), (LEG_R, 0.17, 0.58), (LEG_R, -0.17, -0.58), (LEG_L, 0.17, -0.58)] {
        m.part(p, 0.92, z + dz).cube([x, 0.46, z + dz], [0.15, 0.92, 0.17], coat);
    }
}

/// Far model: a few faces that keep the silhouette.
pub fn unit_far(k: usize) -> Mb {
    let mut m = Mb::new();
    m.part(BODY, 0.0, 0.0);
    match k {
        3 => {
            m.cube([0.0, 0.95, 0.0], [0.5, 0.95, 1.7], rgb(0.33, 0.21, 0.13));
            m.cube([0.0, 1.90, 0.0], [0.5, 1.0, 0.4], TINT);
        }
        5 => {
            m.cube([0.0, 0.85, -0.75], [1.4, 0.7, 2.1], WOODC);
            m.cube([0.0, 1.05, 1.5], [0.5, 1.1, 1.6], rgb(0.45, 0.33, 0.22));
            m.part(CARGO, 0.85, -0.85).taper([0.0, 1.35, -0.90], [1.2, 0.7, 1.6], 0.6, TINT);
        }
        4 => {
            m.cube([0.0, 0.80, 0.0], [0.44, 1.6, 0.3], CLOTH);
            m.part(CARGO, 1.25, -0.32).cube([0.0, 1.28, -0.36], [0.50, 0.55, 0.36], TINT);
        }
        _ => {
            m.taper([0.0, 0.75, 0.0], [0.50, 1.5, 0.32], 1.1, TINT);
            m.cube([0.0, 1.65, 0.0], [0.27, 0.30, 0.27], if k == 2 { rgb(0.30, 0.36, 0.22) } else { STEEL });
            if k == 0 {
                m.cube([0.32, 1.5, 0.14], [0.05, 2.9, 0.05], WOODC);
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
}
pub const PROPS: [Prop; 19] = [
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
];

fn windows(m: &mut Mb, w: f32, z: f32, y: f32) {
    for x in [-0.28, 0.28] {
        m.cube([x * w, y, z], [0.5, 0.6, 0.06], DARK);
    }
}
pub fn prop(p: Prop) -> Mb {
    let mut m = Mb::new();
    match p {
        // Houses are drawn for a collision radius of 3 m.
        Prop::HouseA => {
            m.cube([0.0, 1.4, 0.0], [4.0, 2.8, 4.4], PLASTER);
            m.cube([0.0, 1.4, 0.0], [4.08, 0.16, 4.48], WOODC);
            m.gable([0.0, 2.8, 0.0], [4.8, 2.2, 5.0], ROOF, PLASTER);
            m.cube([1.1, 4.4, -1.0], [0.55, 1.6, 0.55], STONE);
            m.cube([0.0, 0.95, 2.22], [0.9, 1.9, 0.08], WOODC);
            windows(&mut m, 4.6, 2.22, 1.9);
        }
        Prop::HouseB => {
            m.cube([0.0, 1.1, 0.0], [3.8, 2.2, 4.6], rgb(0.62, 0.52, 0.40));
            m.gable([0.0, 2.2, 0.0], [4.8, 2.5, 5.4], THATCH, rgb(0.62, 0.52, 0.40));
            m.cube([0.0, 0.9, 2.32], [0.9, 1.8, 0.08], WOODC);
        }
        Prop::HouseC => {
            m.cube([0.0, 0.9, 0.0], [4.2, 1.8, 4.2], STONE);
            m.cube([0.0, 2.8, 0.0], [4.5, 2.0, 4.5], PLASTER);
            for x in [-2.2, 0.0, 2.2] {
                m.cube([x, 2.8, 0.0], [0.18, 2.0, 4.58], WOODC);
            }
            m.gable([0.0, 3.8, 0.0], [5.1, 2.4, 5.1], rgb(0.34, 0.36, 0.42), PLASTER);
            m.cube([0.0, 0.85, 2.12], [1.0, 1.7, 0.08], WOODC);
            windows(&mut m, 4.6, 2.30, 2.9);
        }
        Prop::Barracks => {
            m.cube([0.0, 1.6, 0.0], [4.4, 3.2, 6.4], STONE);
            m.gable([0.0, 3.2, 0.0], [5.2, 2.0, 7.0], rgb(0.30, 0.30, 0.34), STONE);
            m.cube([0.0, 1.1, 3.22], [1.5, 2.2, 0.08], WOODC);
            for x in [-1.6, 1.6] {
                m.cube([x, 1.9, 3.26], [0.8, 1.9, 0.05], TINT);
            }
        }
        Prop::Smithy => {
            m.cube([0.0, 1.3, -0.6], [4.4, 2.6, 3.2], STONE);
            m.gable([0.0, 2.6, 0.0], [5.0, 1.8, 5.0], rgb(0.34, 0.30, 0.28), WOODC);
            m.taper([-1.5, 3.4, -1.4], [1.2, 5.0, 1.2], 0.7, STONE);
            m.cube([0.0, 0.6, 1.6], [1.0, 0.7, 0.7], DARK);
            m.cube([1.4, 0.5, 1.5], [0.9, 0.9, 0.9], rgb(1.0, 0.42, 0.10));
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
            m.cube([0.0, 1.7, 0.0], [5.0, 3.4, 7.0], rgb(0.52, 0.22, 0.16));
            m.gable([0.0, 3.4, 0.0], [5.8, 2.6, 7.6], THATCH, rgb(0.52, 0.22, 0.16));
            m.cube([0.0, 1.3, 3.52], [2.2, 2.6, 0.08], WOODC);
        }
        Prop::LumberHut => {
            m.cube([0.0, 1.1, 0.0], [3.6, 2.2, 4.0], WOODC);
            m.gable([0.0, 2.2, 0.0], [4.6, 1.8, 4.8], rgb(0.33, 0.26, 0.18), WOODC);
            for (x, y) in [(3.2, 0.3), (3.8, 0.3), (4.4, 0.3), (3.5, 0.8), (4.1, 0.8)] {
                m.cube([x, y, 0.0], [0.5, 0.5, 4.2], rgb(0.55, 0.40, 0.25));
            }
        }
        Prop::MineHead => {
            m.taper([0.0, 2.2, -1.5], [8.0, 4.4, 6.0], 0.45, rgb(0.42, 0.40, 0.38));
            m.cube([0.0, 1.3, 1.45], [2.4, 2.6, 0.5], DARK);
            for x in [-1.3, 1.3] {
                m.cube([x, 1.4, 1.75], [0.3, 2.8, 0.3], WOODC);
            }
            m.cube([0.0, 2.8, 1.75], [3.2, 0.3, 0.35], WOODC);
            m.taper([4.6, 0.7, 1.0], [2.6, 1.4, 2.6], 0.3, rgb(0.50, 0.38, 0.32));
        }
        Prop::Heap => {
            m.taper([0.0, 0.35, 0.0], [1.6, 0.7, 1.6], 0.7, TINT);
            m.taper([0.15, 0.9, -0.1], [1.0, 0.5, 1.0], 0.5, TINT);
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
        Prop::Oak => {
            m.cone([0.0, 0.0, 0.0], 0.30, 0.18, 2.4, 5, LEATHER);
            let g = [0.30, 0.44, 0.17, 0.6];
            m.cone([0.0, 1.7, 0.0], 1.3, 2.1, 1.5, 6, g);
            m.cone([0.0, 3.2, 0.0], 2.1, 0.7, 2.0, 6, g);
        }
        Prop::Pine => {
            m.cone([0.0, 0.0, 0.0], 0.24, 0.15, 1.6, 5, LEATHER);
            let g = [0.15, 0.31, 0.18, 0.5];
            m.cone([0.0, 1.2, 0.0], 1.9, 0.5, 2.2, 6, g);
            m.cone([0.0, 2.8, 0.0], 1.4, 0.3, 2.0, 6, g);
            m.cone([0.0, 4.3, 0.0], 0.9, 0.0, 2.0, 6, g);
        }
        Prop::OakFar => {
            m.cone([0.0, 1.0, 0.0], 1.7, 0.0, 4.4, 4, [0.30, 0.44, 0.17, 0.6]);
        }
        Prop::PineFar => {
            m.cone([0.0, 0.8, 0.0], 1.6, 0.0, 5.4, 3, [0.15, 0.31, 0.18, 0.5]);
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
