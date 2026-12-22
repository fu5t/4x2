//! Keeps the physical bodies (rig.rs) of everything near the camera, moves them on all cores and hands their points
//! to the graphics card in one texture.
use crate::rig::{Drive, Rig, Stick, BANNER};
use crate::{people, Crowd};
use godot::classes::image::Format;
use godot::classes::*;
use godot::prelude::*;
use rayon::prelude::*;
use sim::map::Map;
use sim::math::V2;

const WIDTH: usize = 1024;
/// Bodies nearer than this are physical, unless there are more than `MOST` of them.
const REACH: f32 = 260.0;
const MOST: usize = 3000;
/// Within this distance a body gets its detailed model.
const FINE: f32 = 24.0;

pub struct Crew {
    models: Vec<[Crowd; 2]>,
    mat: Gd<ShaderMaterial>,
    tex: Option<Gd<ImageTexture>>,
    rows: usize,
    points: Vec<f32>,
    /// By number of the simulation's body, and of its regiment.
    bodies: Vec<Option<Box<Rig>>>,
    banners: Vec<Option<Box<Rig>>>,
    sticks: Vec<Stick>,
    now: f64,
    reach: f32,
    count: usize,
}

impl Crew {
    pub fn new(land: &mut Gd<Node3D>) -> Crew {
        let mut mat = ShaderMaterial::new_gd();
        mat.set_shader(&load::<Shader>("res://shaders/rig.gdshader"));
        let m = mat.clone().upcast::<Material>();
        let models = (0..=BANNER)
            .map(|k| [true, false].map(|fine| Crowd::new(land, &people::model(k, fine).build(), &m, true)))
            .collect();
        Crew { models, mat, tex: None, rows: 0, points: vec![], bodies: vec![], banners: vec![], sticks: vec![], now: 0.0, reach: REACH, count: 0 }
    }

    /// Start a frame: forget who has been out of sight for some time.
    pub fn begin(&mut self, now: f64) {
        self.now = now;
        for r in self.bodies.iter_mut().chain(&mut self.banners) {
            if r.as_ref().is_some_and(|r| now - r.seen > 2.0) {
                *r = None;
            }
        }
        self.reach = if self.count > MOST { self.reach * 0.93 } else { (self.reach * 1.01).min(REACH) };
        self.count = 0;
    }
    pub fn reach(&self, detail: f32) -> f32 {
        self.reach * detail
    }

    /// This body is in view near the camera: tell its muscles what the simulation wants.
    pub fn want(&mut self, id: usize, kind: u8, nation: u8, to: Drive, map: &Map) {
        let list = if kind == BANNER { &mut self.banners } else { &mut self.bodies };
        if list.len() <= id {
            list.resize_with(id + 1, || None);
        }
        let old = list[id].take().filter(|r| r.kind == kind && r.nation == nation);
        let mut r = old.unwrap_or_else(|| Box::new(Rig::new(kind, nation, id as u32, to, map)));
        r.to = to;
        r.seen = self.now;
        list[id] = Some(r);
        self.count += 1;
    }

    /// Move a body that is too far away for limbs. Returns its lean and hop.
    pub fn stick(&mut self, id: usize, to: &Drive, dt: f32) -> Vector3 {
        if self.sticks.len() <= id {
            self.sticks.resize(id + 1, Stick::default());
        }
        self.sticks[id].advance(to, dt);
        self.sticks[id].off
    }

    /// The body that just died at `pos`, if it was in view. `gone` tells whether a body number is free.
    pub fn fallen(&mut self, pos: V2, kind: u8, nation: u8, gone: impl Fn(usize) -> bool) -> Option<Box<Rig>> {
        let near = |r: &Rig| r.kind == kind && r.nation == nation && r.place().dist(pos) < 3.0;
        let i = (0..self.bodies.len())
            .filter(|i| self.bodies[*i].as_ref().is_some_and(|r| near(r)) && gone(*i))
            .min_by(|a, b| {
                let d = |i: &usize| self.bodies[*i].as_ref().map_or(0.0, |r| r.place().dist(pos));
                d(a).total_cmp(&d(b))
            })?;
        self.bodies[i].take()
    }

    /// Move everything in view by `dt` seconds of game time.
    pub fn advance<'a>(&'a mut self, map: &Map, dt: f32, dead: impl Iterator<Item = &'a mut Box<Rig>>) {
        let now = self.now;
        let mut all: Vec<&mut Box<Rig>> =
            self.bodies.iter_mut().chain(&mut self.banners).flatten().filter(|r| r.seen == now).chain(dead).collect();
        all.par_iter_mut().with_min_len(16).for_each(|r| r.advance(map, dt));
    }

    /// Add one body to this frame's picture.
    fn put(models: &mut [[Crowd; 2]], points: &mut Vec<f32>, r: &Rig, d: f32, color: [f32; 4], carry: bool, sink: f32) {
        let first = (points.len() / 4) as f32;
        for p in r.points() {
            points.extend([p.x, p.y - sink, p.z, 1.0]);
        }
        let o = r.points()[0];
        let buf = &mut models[r.kind as usize][(d > FINE) as usize].buf;
        buf.extend([first, carry as u8 as f32, r.seed, o.x]);
        buf.extend([r.odo(), r.is_limp() as u8 as f32, 0.0, o.y]);
        buf.extend([0.0, 0.0, 0.0, o.z]);
        buf.extend(color);
    }
    pub fn show(&mut self, r: &Rig, eye: Vector3, color: [f32; 4], sink: f32) {
        Self::put(&mut self.models, &mut self.points, r, r.points()[0].distance_to(eye), color, false, sink);
    }

    /// Send the living in view, with `color` by body, and everything shown before, to the graphics card.
    pub fn finish(&mut self, eye: Vector3, color: impl Fn(&Rig, usize) -> [f32; 4]) {
        for list in [&self.bodies, &self.banners] {
            for (i, r) in list.iter().enumerate() {
                let Some(r) = r.as_ref().filter(|r| r.seen == self.now) else { continue };
                let d = r.points()[0].distance_to(eye);
                Self::put(&mut self.models, &mut self.points, r, d, color(r, i), r.to.carry, 0.0);
            }
        }
        if !self.points.is_empty() {
            let rows = (self.points.len() / 4).div_ceil(WIDTH);
            let grown = rows > self.rows;
            if grown {
                self.rows = rows.next_power_of_two();
            }
            self.points.resize(self.rows * WIDTH * 4, 0.0);
            let bytes: Vec<u8> = self.points.iter().flat_map(|v| v.to_le_bytes()).collect();
            let img = Image::create_from_data(
                WIDTH as i32,
                self.rows as i32,
                false,
                Format::RGBAF,
                &PackedByteArray::from(bytes),
            )
            .expect("image");
            match &mut self.tex {
                Some(t) if !grown => t.update(&img),
                _ => {
                    let t = ImageTexture::create_from_image(&img).expect("texture");
                    self.mat.set_shader_parameter("points", &t.to_variant());
                    self.tex = Some(t);
                }
            }
            self.points.clear();
        }
        self.models.iter_mut().flatten().for_each(|c| c.flush());
    }
}
