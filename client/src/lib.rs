//! Bridge between the simulation and Godot: draws the world and passes on orders.
//! Rules of play never live here. The interface scripts are in game/ui.
mod crew;
mod land;
mod mesh;
mod people;
mod rig;

use godot::classes::multi_mesh::TransformFormat;
use godot::classes::*;
use godot::prelude::*;
use crew::Crew;
use mesh::{Prop, PROPS};
use net::client::{Client, Shared};
use net::server::Server;
use net::{Start, ToServer};
use rig::{Drive, Rig};
use sim::map::{Map, NONE, SIZE};
use sim::math::{hashf, v2, V2};
use sim::state::*;
use sim::Sim;
use std::sync::Arc;
use std::time::Instant;

struct Ext;
#[gdextension]
unsafe impl ExtensionLibrary for Ext {}

/// Banners nearer than this are real cloth.
const CLOTH: f32 = 300.0;
const FAR: f32 = 1100.0;
const GOOD_COLORS: [[f32; 3]; GOODS] =
    [[1.0, 0.80, 0.30], [0.72, 0.46, 0.26], [0.60, 0.55, 0.66], [0.74, 0.83, 0.94], [1.0, 0.88, 0.30]];

/// One mesh drawn many times from a buffer that is refilled every frame.
struct Crowd {
    node: Gd<MultiMeshInstance3D>,
    mm: Gd<MultiMesh>,
    buf: Vec<f32>,
    cap: usize,
}
impl Crowd {
    fn new(parent: &mut Gd<Node3D>, mesh: &Gd<ArrayMesh>, mat: &Gd<Material>, shadow: bool) -> Crowd {
        let mut mm = MultiMesh::new_gd();
        mm.set_transform_format(TransformFormat::TRANSFORM_3D);
        mm.set_use_custom_data(true);
        mm.set_mesh(mesh);
        mm.set_custom_aabb(Aabb::new(Vector3::new(0.0, -50.0, 0.0), Vector3::new(SIZE, 300.0, SIZE)));
        let mut node = MultiMeshInstance3D::new_alloc();
        node.set_multimesh(&mm);
        node.set_material_override(mat);
        if !shadow {
            node.set_cast_shadows_setting(geometry_instance_3d::ShadowCastingSetting::OFF);
        }
        parent.add_child(&node);
        Crowd { node, mm, buf: vec![], cap: 0 }
    }
    fn flush(&mut self) {
        let n = self.buf.len() / 16;
        self.node.set_visible(n > 0);
        if n > 0 {
            if n > self.cap {
                self.cap = n.next_power_of_two().max(64);
                self.mm.set_instance_count(self.cap as i32);
            }
            self.buf.resize(self.cap * 16, 0.0);
            self.mm.set_buffer(&PackedFloat32Array::from(self.buf.as_slice()));
            self.mm.set_visible_instance_count(n as i32);
        }
        self.buf.clear();
    }
    /// Model with its forward axis along `f`, scaled, with a nation or goods colour.
    fn put(&mut self, p: Vector3, f: V2, s: Vector3, c: [f32; 4]) {
        let b = [f.y * s.x, 0.0, f.x * s.z, p.x, 0.0, s.y, 0.0, p.y, -f.x * s.x, 0.0, f.y * s.z, p.z];
        self.buf.extend(b);
        self.buf.extend(c);
    }
}

struct Corpse {
    pos: V2,
    vel: V2,
    face: V2,
    kind: Kind,
    nation: u8,
    at: f64,
    rig: Option<Box<Rig>>,
}

struct View {
    crew: Crew,
    /// Simple models for whoever is too far away for a physical body.
    units: Vec<Crowd>,
    props: Vec<Crowd>,
    /// Banners and arrows, which move every frame.
    live: [Crowd; 2],
    /// Grass, flowers and stones around the camera.
    turf: [Crowd; 3],
    turf_at: Option<(i32, i32)>,
    land: Gd<Node3D>,
}

#[derive(GodotClass)]
#[class(base = Node3D)]
struct GameWorld {
    base: Base<Node3D>,
    client: Option<Client>,
    server: Option<Server>,
    view: Option<Arc<Sim>>,
    old: Option<Arc<Sim>>,
    view_at: Instant,
    gap: f32,
    epoch: u32,
    parts: Option<View>,
    corpses: Vec<Corpse>,
    news: Vec<(u8, Option<V2>, bool, String)>,
    clock: f64,
    palette: Option<Gd<ImageTexture>>,
    pal_rows: Vec<u8>,
    clashes: Vec<V2>,
    #[export]
    unit_material: Option<Gd<Material>>,
    #[export]
    prop_material: Option<Gd<Material>>,
    #[export]
    ground_material: Option<Gd<ShaderMaterial>>,
    #[export]
    detail: f32,
}

#[godot_api]
impl INode3D for GameWorld {
    fn init(base: Base<Node3D>) -> Self {
        GameWorld {
            base,
            client: None,
            server: None,
            view: None,
            old: None,
            view_at: Instant::now(),
            gap: 0.1,
            epoch: 0,
            parts: None,
            corpses: vec![],
            news: vec![],
            clock: 0.0,
            palette: None,
            pal_rows: vec![],
            clashes: vec![],
            unit_material: None,
            prop_material: None,
            ground_material: None,
            detail: 1.0,
        }
    }

    fn process(&mut self, dt: f64) {
        self.clock += dt;
        let Some(shared) = self.client.as_ref().map(|c| c.shared.clone()) else { return };
        let (world, at, epoch, events) = {
            let mut s: std::sync::MutexGuard<Shared> = shared.lock().unwrap();
            (s.world.clone(), s.at, s.epoch, std::mem::take(&mut s.events))
        };
        let Some(world) = world else { return };
        if epoch != self.epoch {
            self.epoch = epoch;
            self.old = None;
            self.view = Some(world.clone());
            self.corpses.clear();
            self.build_land(&world);
            self.signals().map_changed().emit();
        }
        if !self.view.as_ref().is_some_and(|v| Arc::ptr_eq(v, &world)) {
            let at = at.unwrap_or_else(Instant::now);
            let gap = at.saturating_duration_since(self.view_at).as_secs_f32();
            // Smooth over uneven arrival, but follow a change of speed quickly.
            self.gap = (self.gap * 0.8 + gap.clamp(0.008, 0.25) * 0.2).clamp(0.008, 0.25);
            self.view_at = at;
            self.old = self.view.replace(world);
        }
        self.take_events(events);
        // The bodies keep the game's time: they freeze in a pause and hurry at high speed.
        let speed = shared.lock().unwrap().speed as f32;
        self.draw((dt as f32 * speed).min(0.25));
    }

    fn exit_tree(&mut self) {
        self.leave();
    }
}

fn v3(p: V2, y: f32) -> Vector3 {
    Vector3::new(p.x, y, p.y)
}
fn stock(s: &Stock) -> VarDictionary {
    let mut d = VarDictionary::new();
    for g in 0..GOODS {
        d.set(GOOD_NAMES[g], s[g]);
    }
    d
}
fn building(i: i32) -> Option<Building> {
    BUILDINGS.get(i as usize).copied()
}
fn person(p: &Person) -> VarDictionary {
    vdict! {
        "name" => p.name.as_str(), "age" => p.age as i32, "martial" => p.martial as i32,
        "steward" => p.steward as i32, "diplomacy" => p.diplomacy as i32, "trait" => format!("{:?}", p.quirk).as_str(),
    }
}

impl GameWorld {
    fn send(&self, m: ToServer) {
        if let Some(c) = &self.client {
            c.send(&m);
        }
    }
    fn my_nation(&self) -> Option<u8> {
        let s = self.client.as_ref()?.shared.lock().unwrap();
        s.players.iter().find(|p| p.id == s.me)?.nation
    }
    fn color(s: &Sim, n: u8) -> [f32; 4] {
        s.nations.get(n as usize).map_or([0.5, 0.5, 0.5, 1.0], |n| [n.color[0], n.color[1], n.color[2], 1.0])
    }

    /// Workers and wagons show the colour of their load.
    fn body_color(s: &Sim, b: &Body) -> [f32; 4] {
        if b.carry > 0 && b.kind as u8 >= Kind::Worker as u8 {
            let g = GOOD_COLORS[(b.carry as usize - 1).min(GOODS - 1)];
            return [g[0], g[1], g[2], 1.0];
        }
        Self::color(s, b.nation)
    }

    fn take_events(&mut self, events: Vec<Event>) {
        for e in events {
            match e {
                Event::Death { pos, vel, face, kind, nation } => {
                    if self.corpses.len() >= 5000 {
                        self.corpses.drain(..500);
                    }
                    let gone = |i: usize| {
                        self.view.as_ref().and_then(|v| v.bodies.get(i)).is_none_or(|b| !b.alive || b.pos.dist(pos) > 4.0)
                    };
                    let rig = self.parts.as_mut().and_then(|p| p.crew.fallen(pos, kind as u8, nation, gone));
                    let rig = rig.map(|mut r| {
                        r.drop_dead(vel);
                        r
                    });
                    self.corpses.push(Corpse { pos, vel, face, kind, nation, at: self.clock, rig });
                }
                Event::Clash { pos } => {
                    if self.clashes.len() < 64 {
                        self.clashes.push(pos)
                    }
                }
                Event::News { to, pos, text, big } => self.news.push((to, pos, big, text)),
            }
        }
        let now = self.clock;
        self.corpses.retain(|c| now - c.at < 90.0);
    }

    fn build_land(&mut self, s: &Sim) {
        let m = s.map();
        if let Some(p) = &mut self.parts {
            p.land.queue_free();
        }
        let mut land = Node3D::new_alloc();
        self.base_mut().add_child(&land);
        let ground = self.ground_material.clone().expect("ground material is set in the scene");
        let mut g2 = ground.clone();
        g2.set_shader_parameter("ids", &land::provinces(&m).to_variant());
        g2.set_shader_parameter("mask", &land::ground(&m).to_variant());
        for cy in 0..land::CHUNKS {
            for cx in 0..land::CHUNKS {
                let mut mi = MeshInstance3D::new_alloc();
                mi.set_mesh(&land::chunk(&m, cx, cy));
                mi.set_material_override(&ground);
                land.add_child(&mi);
            }
        }
        let pmat = self.prop_material.clone().expect("prop material is set in the scene");
        let umat = self.unit_material.clone().expect("unit material is set in the scene");
        let meshes: Vec<Gd<ArrayMesh>> = PROPS.iter().map(|p| mesh::prop(*p).build()).collect();
        self.plant(&m, &mut land, &meshes, &pmat);
        let units = (0..6).map(|k| Crowd::new(&mut land, &mesh::unit_far(k).build(), &umat, false)).collect();
        let crew = Crew::new(&mut land);
        let props = meshes.iter().map(|k| Crowd::new(&mut land, k, &pmat, true)).collect();
        let live = [
            Crowd::new(&mut land, &meshes[Prop::Banner as usize], &pmat, false),
            Crowd::new(&mut land, &meshes[Prop::Arrow as usize], &pmat, false),
        ];
        let turf = [Prop::Tuft, Prop::Flower, Prop::Rock].map(|k| Crowd::new(&mut land, &meshes[k as usize], &pmat, false));
        self.parts = Some(View { turf, turf_at: None, crew, units, props, live, land });
        self.pal_rows.clear();
    }

    /// Trees never move, so each tile of forest gets its own fixed buffers and distance limits.
    fn plant(&self, m: &Map, land: &mut Gd<Node3D>, meshes: &[Gd<ArrayMesh>], mat: &Gd<Material>) {
        const T: usize = 16;
        let span = SIZE / T as f32;
        let mut lots: Vec<[Vec<(V2, f32, f32)>; 2]> = (0..T * T).map(|_| [vec![], vec![]]).collect();
        for c in 0..sim::map::N * sim::map::N {
            let f = m.forest[c] as f32 / 255.0;
            let lone = f == 0.0 && !m.blocked[c] && !m.road[c] && hashf(c as u32, 1, 7) < 0.012;
            let yards = m.yards.get(m.prov[c] as usize).copied().unwrap_or_default();
            let n = if lone { 1 } else { (f * 2.6 + hashf(c as u32, 2, 7)) as u32 };
            if f == 0.0 && !lone {
                continue;
            }
            for i in 0..n {
                let h = |k| hashf(c as u32, i * 8 + k, 91);
                let p = sim::map::center(c) + v2(h(1) - 0.5, h(2) - 0.5) * 8.0;
                let y = m.h(p);
                if y < 1.2 || m.houses_near(p).any(|h| h.pos.dist(p) < 6.0) || yards.iter().any(|q| q.dist(p) < 7.0) {
                    continue;
                }
                let pine = (h(3) + y / 60.0 > 0.75) as usize;
                let at = ((p.y / span) as usize).min(T - 1) * T + ((p.x / span) as usize).min(T - 1);
                lots[at][pine].push((p, y, 0.75 + h(4) * 0.8));
            }
        }
        for (at, lot) in lots.iter().enumerate() {
            let mid = Vector3::new(((at % T) as f32 + 0.5) * span, 0.0, ((at / T) as f32 + 0.5) * span);
            for (k, trees) in lot.iter().enumerate().filter(|(_, t)| !t.is_empty()) {
                for far in [false, true] {
                    let kind = [[Prop::Oak, Prop::Pine], [Prop::OakFar, Prop::PineFar]][far as usize][k];
                    let mut mm = MultiMesh::new_gd();
                    mm.set_transform_format(TransformFormat::TRANSFORM_3D);
                    mm.set_use_custom_data(true);
                    mm.set_mesh(&meshes[kind as usize]);
                    mm.set_instance_count(trees.len() as i32);
                    let mut buf = Vec::with_capacity(trees.len() * 16);
                    for (p, y, s) in trees {
                        let q = v3(*p, *y - 0.1) - mid;
                        let shade = 0.72 + hashf(p.x as u32, p.y as u32, 5) * 0.5;
                        buf.extend([*s, 0.0, 0.0, q.x, 0.0, *s, 0.0, q.y, 0.0, 0.0, *s, q.z]);
                        buf.extend([0.62 * shade, 0.74 * shade, 0.22 * shade, 2.0]);
                    }
                    mm.set_buffer(&PackedFloat32Array::from(buf));
                    let mut node = MultiMeshInstance3D::new_alloc();
                    node.set_multimesh(&mm);
                    node.set_material_override(mat);
                    node.set_position(mid);
                    let split = 190.0 * self.detail;
                    if far {
                        node.set_visibility_range_begin(split);
                        node.set_cast_shadows_setting(geometry_instance_3d::ShadowCastingSetting::OFF);
                    } else {
                        node.set_visibility_range_end(split);
                    }
                    land.add_child(&node);
                }
            }
        }
    }

    /// Ground cover follows the camera. Every plant has its fixed place, so nothing jumps when it is planted anew.
    fn grow_turf(parts: &mut View, m: &Map, eye: Vector3) {
        const STEP: f32 = 1.1;
        const R: i32 = 48;
        let low = eye.y - m.h(v2(eye.x, eye.z)) < 45.0;
        let at = low.then(|| ((eye.x / STEP / 4.0) as i32 * 4, (eye.z / STEP / 4.0) as i32 * 4));
        if at == parts.turf_at {
            return;
        }
        parts.turf_at = at;
        if let Some((cx, cy)) = at {
            for y in cy - R..=cy + R {
                for x in cx - R..=cx + R {
                    let h = |k| hashf(x as u32, y as u32, k);
                    let p = v2(x as f32 + h(41), y as f32 + h(42)) * STEP;
                    if (x - cx).pow(2) + (y - cy).pow(2) > R * R || p.x < 0.0 || p.y < 0.0 || p.x >= SIZE || p.y >= SIZE {
                        continue;
                    }
                    let c = sim::map::cell_of(p);
                    // Meadows grow in patches.
                    let lush = sim::math::noise(77, p.x / 14.0, p.y / 14.0);
                    if m.road[c] || m.h(p) < 2.6 || h(43) > lush * 1.1 - 0.15 {
                        continue;
                    }
                    if m.towns.iter().any(|t| t.dist(p) < 34.0) || m.sites.iter().any(|t| t.pos.dist(p) < 30.0) {
                        continue;
                    }
                    let steep = m.grad(p).len2() > 0.12;
                    let k = if steep || h(44) < 0.02 { 2 } else { (h(44) < 0.13) as usize };
                    if steep && h(45) > 0.10 {
                        continue;
                    }
                    let c = match k {
                        0 => [0.50 + h(46) * 0.10, 0.80, 0.34, 3.0],
                        1 => [[1.0, 0.97, 0.92, 1.0], [1.0, 0.62, 0.70, 1.0], [0.66, 0.62, 1.0, 1.0]][(h(47) * 2.99) as usize],
                        _ => [0.7, 0.7, 0.72, 1.0],
                    };
                    let f = v2(h(48) - 0.5, h(49) - 0.5).norm_or(v2(0.0, 1.0));
                    parts.turf[k].put(v3(p, m.h(p) - 0.02), f, Vector3::ONE * (0.8 + h(50) * 0.7), c);
                }
            }
        }
        parts.turf.iter_mut().for_each(|c| c.flush());
    }

    fn draw(&mut self, dt: f32) {
        let (Some(s), Some(cam)) = (self.view.clone(), self.base().get_viewport().and_then(|v| v.get_camera_3d()))
        else {
            return;
        };
        self.update_palette(&s);
        let t = (self.view_at.elapsed().as_secs_f32() / self.gap).min(1.0);
        let old = self.old.clone();
        let m = s.map();
        let eye = cam.get_global_position();
        let planes: Vec<Plane> = cam.get_frustum().iter_shared().collect();
        let sees = |p: Vector3, r: f32| planes.iter().all(|q| q.distance_to(p) < r);
        self.draw_props(&s, &|p: Vector3, big: bool| {
            let d = p.distance_to(eye);
            d < if big { 2600.0 } else { 700.0 } && planes.iter().all(|q| q.distance_to(p) < 9.0 + d * 0.02)
        });
        let clock = self.clock;
        let detail = self.detail;
        let Some(parts) = &mut self.parts else { return };
        parts.crew.begin(clock);
        let near = parts.crew.reach(detail);
        Self::grow_turf(parts, &m, eye);

        for (i, b) in s.bodies.iter().enumerate().filter(|(_, b)| b.alive) {
            let (p0, f0, v0) = match old.as_ref().and_then(|o| o.bodies.get(i)) {
                Some(o) if o.alive && o.kind == b.kind && (o.pos - b.pos).len2() < 144.0 => (o.pos, o.face, o.vel),
                _ => (b.pos, b.face, b.vel),
            };
            let p = p0.lerp(b.pos, t);
            let q = v3(p, m.h(p));
            let d = q.distance_to(eye);
            if d > FAR || !sees(q, 4.0) {
                continue;
            }
            let face = f0.lerp(b.face, t).norm_or(b.face);
            // Odometer minus what is still to be travelled in this frame's blend.
            let odo = b.odo - p.dist(b.pos);
            let act = if b.kind == Kind::Worker { if b.state == 1 { 9 } else { 0 } } else { b.state };
            let vel = v0.lerp(b.vel, t);
            let armed = b.kind.is_soldier() && b.target != u32::MAX;
            let to = Drive { pos: p, vel, face, act, cd: b.cd, armed, carry: b.carry > 0, hp: b.hp, odo };
            if d < near {
                parts.crew.want(i, b.kind as u8, b.nation, to, &m);
                continue;
            }
            let o = parts.crew.stick(i, &to, dt);
            let buf = &mut parts.units[b.kind as usize].buf;
            buf.extend([face.x, o.x, (b.carry > 0) as u8 as f32, q.x]);
            buf.extend([face.y, o.z, 0.0, q.y + o.y]);
            buf.extend([0.0, hashf(i as u32, 1, 1), 0.0, q.z]);
            buf.extend(Self::body_color(&s, b));
        }
        let mut late = 24;
        let mut shown = vec![false; self.corpses.len()];
        for (i, b) in self.corpses.iter_mut().enumerate() {
            let age = (clock - b.at) as f32;
            let slide = age.min(0.5);
            let p = b.pos + b.vel * (slide * (1.0 - slide));
            let q = v3(p, m.h(p) - ((age - 80.0) * 0.1).max(0.0));
            let d = q.distance_to(eye);
            if d > FAR * 0.5 || !sees(q, 4.0) {
                continue;
            }
            if d < near && b.rig.is_none() && late > 0 {
                late -= 1;
                let to = Drive { pos: b.pos, face: b.face, ..Default::default() };
                let mut r = Box::new(Rig::new(b.kind as u8, b.nation, i as u32, to, &m));
                r.drop_dead(b.vel);
                r.settle(&m);
                b.rig = Some(r);
            }
            if d < near && b.rig.is_some() {
                shown[i] = true;
                continue;
            }
            let buf = &mut parts.units[b.kind as usize].buf;
            buf.extend([b.face.x, 0.0, 0.0, q.x, b.face.y, 0.0, 0.0, q.y]);
            buf.extend([0.0, hashf(i as u32, 2, 1), age.max(0.01), q.z]);
            let big = matches!(b.kind, Kind::Cavalry | Kind::Wagon);
            let c = Self::color(&s, b.nation);
            buf.extend([c[0], c[1], c[2], if big { 2.0 } else { 1.0 }]);
        }
        parts.units.iter_mut().for_each(|c| c.flush());

        for (i, r) in s.regs.iter().enumerate().filter(|(_, r)| r.alive && !r.members.is_empty()) {
            let was = old.as_ref().and_then(|o| o.regs.get(i)).map_or(r.pos, |o| o.pos);
            let p = was.lerp(r.pos, t);
            let q = v3(p, m.h(p));
            let d = q.distance_to(eye);
            if d > FAR || !sees(q, 8.0) {
                continue;
            }
            if d < CLOTH * detail {
                let vel = ((r.pos - was) * (1.0 / DT)).clamp_len(8.0);
                let to = Drive { pos: p, vel, face: v2(0.8, 0.6), ..Default::default() };
                parts.crew.want(i, rig::BANNER, r.nation, to, &m);
            } else {
                parts.live[0].put(q, v2(0.8, 0.6), Vector3::ONE * 1.15, Self::color(&s, r.nation));
            }
        }
        let dead = self.corpses.iter_mut().zip(&shown).filter(|(_, s)| **s).filter_map(|(c, _)| c.rig.as_mut());
        parts.crew.advance(&m, dt, dead);
        for c in self.corpses.iter().zip(&shown).filter(|(_, s)| **s).map(|(c, _)| c) {
            let sink = ((clock - c.at) as f32 - 80.0).max(0.0) * 0.1;
            if let Some(r) = &c.rig {
                parts.crew.show(r, eye, Self::color(&s, c.nation), sink);
            }
        }
        parts.crew.finish(eye, |r, i| match s.bodies.get(i) {
            Some(b) if r.kind != rig::BANNER => Self::body_color(&s, b),
            _ => Self::color(&s, r.nation),
        });
        for a in &s.arrows {
            let back = DT * (1.0 - t);
            let q = v3(a.pos - a.vel * back, a.z - a.vz * back);
            if q.distance_to(eye) > 500.0 || !sees(q, 2.0) {
                continue;
            }
            let f = v3(a.vel, a.vz).normalized();
            let r = Vector3::UP.cross(f).normalized();
            let u = f.cross(r);
            parts.live[1].buf.extend([r.x, u.x, f.x, q.x, r.y, u.y, f.y, q.y, r.z, u.z, f.z, q.z]);
            parts.live[1].buf.extend([1.0, 1.0, 1.0, 1.0]);
        }
        parts.live.iter_mut().for_each(|c| c.flush());
    }

    /// Buildings and heaps of goods. The size of a heap is the amount that is really there.
    fn draw_props(&mut self, s: &Sim, sees: &dyn Fn(Vector3, bool) -> bool) {
        let m = s.map();
        let Some(parts) = &mut self.parts else { return };
        let pr = &mut parts.props;
        let one = Vector3::ONE;
        let ground = |p: V2| v3(p, m.h(p));
        for h in &m.houses {
            let k = [Prop::HouseA, Prop::HouseB, Prop::HouseC, Prop::HouseA][h.style as usize];
            let q = ground(h.pos);
            if sees(q, true) {
                pr[k as usize].put(q, h.face, one * (h.r / 3.1), [0.6, 0.6, 0.6, 1.0]);
            }
        }
        let heap = |pr: &mut Vec<Crowd>, p: V2, good: usize, amt: f32| {
            if amt >= 1.0 && sees(ground(p), false) {
                let g = GOOD_COLORS[good];
                let k = (0.35 + (amt / 40.0).sqrt() * 0.7).min(2.6);
                pr[Prop::Heap as usize].put(ground(p), v2(0.6, 0.8), one * k, [g[0], g[1], g[2], 1.0]);
            }
        };
        for (p, yard) in s.provs.iter().zip(&m.yards) {
            if !sees(ground(p.pos), true) && !yard.iter().any(|q| sees(ground(*q), true)) {
                continue;
            }
            let c = Self::color(s, p.controller);
            let ring = [v2(0.0, -10.5), v2(10.0, -3.2), v2(6.2, 8.5), v2(-6.2, 8.5), v2(-10.0, -3.2)];
            for g in 0..GOODS {
                heap(pr, p.pos + ring[g], g, p.stock[g]);
            }
            pr[Prop::Well as usize].put(ground(p.pos + v2(2.5, -2.5)), v2(0.0, 1.0), one, c);
            // Public buildings stand at the rim of the town, beyond the houses.
            let spots = [
                (p.tower, Prop::Tower, yard[0]),
                (p.barracks, Prop::Barracks, yard[1]),
                (p.smithy, Prop::Smithy, yard[2]),
                (p.market, Prop::Market, p.pos + v2(10.0, 4.0)),
            ];
            for (lvl, k, q) in spots {
                if lvl > 0 {
                    let f = (p.pos - q).norm_or(v2(0.0, 1.0));
                    let k2 = one * (0.85 + lvl as f32 * 0.15);
                    pr[k as usize].put(ground(q), f, k2, c);
                }
            }
            if p.build.is_some() {
                pr[Prop::Scaffold as usize].put(ground(p.pos + v2(12.0, -11.0)), v2(0.0, 1.0), one, c);
            }
        }
        for t in &s.sites {
            if !sees(ground(t.pos), true) {
                continue;
            }
            let g = match t.kind {
                sim::map::SiteKind::Farm => (Prop::Barn, FOOD),
                sim::map::SiteKind::Lumber => (Prop::LumberHut, WOOD),
                sim::map::SiteKind::Mine => (Prop::MineHead, IRON),
            };
            let town = s.provs[t.prov as usize].pos;
            let f = (town - t.pos).norm_or(v2(0.0, 1.0));
            let k = one * (0.85 + t.level as f32 * 0.12);
            pr[g.0 as usize].put(ground(t.pos - f * 6.0), f, k, [0.6, 0.6, 0.6, 1.0]);
            heap(pr, t.pos + f.right() * 4.0, g.1, t.pile);
        }
        for d in &s.drops {
            heap(pr, d.pos, d.good as usize, d.amt);
        }
        pr.iter_mut().for_each(|c| c.flush());
    }

    fn update_palette(&mut self, s: &Sim) {
        let key: Vec<u8> = s.provs.iter().flat_map(|p| [p.owner, p.controller]).collect();
        if key == self.pal_rows {
            return;
        }
        self.pal_rows = key;
        let mut rows = [[[0.0; 4]; 128]; 2];
        for (i, p) in s.provs.iter().enumerate().take(128) {
            for (r, n) in [p.owner, p.controller].into_iter().enumerate() {
                let c = Self::color(s, n);
                rows[r][i] = [c[0], c[1], c[2], (n as f32 * 8.0 + 4.0) / 255.0];
            }
        }
        let img = land::palette(&rows);
        let tex = ImageTexture::create_from_image(&img).expect("texture");
        if let Some(g) = &mut self.ground_material {
            g.set_shader_parameter("pal", &tex.to_variant());
        }
        self.palette = Some(tex);
        self.signals().borders_changed().emit();
    }
}

#[godot_api]
impl GameWorld {
    #[signal]
    fn map_changed();
    #[signal]
    fn borders_changed();

    // ---- Connection ----

    /// Host a game and join it. Returns an error message, or nothing when it worked.
    #[func]
    fn host(&mut self, seed: i64, nations: i32, name: GString, port: i32) -> GString {
        self.open(Start::New { seed: seed as u32, nations: nations.clamp(2, 12) as u8 }, 0, name, port)
    }
    #[func]
    fn host_saved(&mut self, path: GString, name: GString, port: i32) -> GString {
        let bytes = FileAccess::get_file_as_bytes(&path).to_vec();
        match Sim::load(&bytes) {
            Some(s) => self.open(Start::Load(bytes), s.tick, name, port),
            None => "This save cannot be read. It may come from another version.".into(),
        }
    }
    fn open(&mut self, start: Start, tick: u32, name: GString, port: i32) -> GString {
        self.leave();
        match Server::start(port as u16, start, tick) {
            Ok(s) => {
                let at = format!("127.0.0.1:{}", s.port);
                self.server = Some(s);
                self.join(at.as_str().into(), name)
            }
            Err(e) => format!("Cannot host on port {port}: {e}").as_str().into(),
        }
    }
    #[func]
    fn join(&mut self, addr: GString, name: GString) -> GString {
        self.client = None;
        self.view = None;
        self.epoch = 0;
        match Client::connect(&addr.to_string(), &name.to_string()) {
            Ok(c) => {
                self.client = Some(c);
                GString::new()
            }
            Err(e) => format!("Cannot reach {addr}: {e}").as_str().into(),
        }
    }
    #[func]
    fn leave(&mut self) {
        self.client = None;
        self.server = None;
        self.view = None;
        self.old = None;
    }
    #[func]
    fn save(&self, path: GString) -> bool {
        let (Some(v), Some(mut f)) = (&self.view, FileAccess::open(&path, file_access::ModeFlags::WRITE)) else {
            return false;
        };
        // The view leaves out the list of free slots; rebuild it so that the save is complete.
        let mut s = v.view();
        s.free = (0..s.bodies.len() as u32).filter(|i| !s.bodies[*i as usize].alive).collect();
        f.store_buffer(&PackedByteArray::from(s.save()))
    }

    // ---- Reading the world ----

    #[func]
    fn status(&self) -> VarDictionary {
        let mut d = VarDictionary::new();
        let Some(c) = &self.client else { return d };
        let mut s = c.shared.lock().unwrap();
        let me = s.players.iter().find(|p| p.id == s.me).and_then(|p| p.nation);
        d.set("me", me.map_or(-1, |n| n as i32));
        d.set("speed", s.speed as i32);
        d.set("error", s.error.clone().unwrap_or_default().as_str());
        d.set("cost", s.cost);
        d.set("ready", s.world.is_some());
        d.set("hosting", self.server.is_some());
        let players: VarArray =
            s.players.iter().map(|p| vdict! { "name" => p.name.as_str(), "nation" => p.nation.map_or(-1, |n| n as i32) }.to_variant()).collect();
        d.set("players", &players);
        let chat: VarArray =
            s.chat.drain(..).map(|(f, t)| vdict! { "from" => f.as_str(), "text" => t.as_str() }.to_variant()).collect();
        d.set("chat", &chat);
        if let Some(v) = &self.view {
            d.set("tick", v.tick);
            d.set("day", v.tick / DAY);
            d.set("bodies", v.bodies.iter().filter(|b| b.alive).count() as i32);
        }
        d
    }

    /// News since the last call that concerns nation `me`.
    #[func]
    fn take_news(&mut self, me: i32) -> VarArray {
        std::mem::take(&mut self.news)
            .into_iter()
            .filter(|n| n.0 == NONE || n.0 as i32 == me)
            .map(|(_, pos, big, text)| {
                let mut d = vdict! { "text" => text.as_str(), "big" => big };
                if let Some(p) = pos {
                    d.set("pos", self.at(p));
                }
                d.to_variant()
            })
            .collect()
    }
    /// Places where weapons met since the last call, for sound.
    #[func]
    fn take_clashes(&mut self) -> PackedVector3Array {
        let c = std::mem::take(&mut self.clashes);
        c.into_iter().map(|p| self.at(p)).collect()
    }
    fn at(&self, p: V2) -> Vector3 {
        v3(p, self.view.as_ref().map_or(0.0, |s| s.map().h(p)))
    }

    #[func]
    fn nations(&self) -> VarArray {
        let Some(s) = &self.view else { return VarArray::new() };
        let me = self.my_nation();
        (0..s.nations.len())
            .map(|i| {
                let n = &s.nations[i];
                let id = i as u8;
                let mine = s.provs.iter().filter(|p| p.controller == id);
                let mut d = vdict! {
                    "id" => i as i32, "name" => n.name.as_str(), "house" => n.house.as_str(),
                    "color" => Color::from_rgb(n.color[0], n.color[1], n.color[2]), "alive" => n.alive,
                    "human" => n.human.clone().unwrap_or_default().as_str(),
                    "provinces" => mine.clone().count() as i32, "pop" => mine.map(|p| p.pop).sum::<f32>(),
                    "men" => s.soldiers(id) as i32, "gold" => s.treasury(id), "stability" => n.stability,
                    "tax" => n.tax as i32, "focus" => n.focus as i32, "research" => n.research,
                    "capital" => n.capital as i32,
                };
                let mut goods = [0.0; GOODS];
                for p in s.provs.iter().filter(|p| p.controller == id) {
                    (0..GOODS).for_each(|g| goods[g] += p.stock[g]);
                }
                d.set("goods", &stock(&goods));
                d.set("ruler", &person(&n.ruler));
                d.set("heir", &person(&n.heir));
                let tech: VarArray = n.tech.iter().map(|t| (*t as i32).to_variant()).collect();
                d.set("tech", &tech);
                d.set("tech_cost", sim::realm::research_cost(n.tech[n.focus as usize]));
                if let Some(m) = me.filter(|m| *m != id && (*m as usize) < s.nations.len()) {
                    let r = &s.nations[m as usize].rel[i];
                    d.set("war", r.war);
                    d.set("ally", r.ally);
                    d.set("opinion", n.rel[m as usize].opinion as i32);
                    d.set("score", if r.war { s.war_score(m, id) } else { 0.0 });
                    d.set("truce", r.truce_until.saturating_sub(s.tick) / DAY);
                }
                let rel: VarArray = (0..s.nations.len())
                    .map(|m| (if n.rel[m].war { -1 } else { n.rel[m].ally as i32 }).to_variant())
                    .collect();
                d.set("relations", &rel);
                let offers: VarArray = n
                    .offers
                    .iter()
                    .map(|o| vdict! { "from" => o.from as i32, "deal" => o.deal as i32 }.to_variant())
                    .collect();
                d.set("offers", &offers);
                d.to_variant()
            })
            .collect()
    }

    /// Light list for map labels: name, place, owner, controller, capture progress.
    #[func]
    fn towns(&self) -> VarArray {
        let Some(s) = &self.view else { return VarArray::new() };
        (0..s.provs.len())
            .map(|i| {
                let p = &s.provs[i];
                vdict! {
                    "id" => i as i32, "name" => p.name.as_str(), "pos" => self.at(p.pos), "owner" => p.owner as i32,
                    "controller" => p.controller as i32, "capture" => p.capture, "capturer" => p.capturer as i32,
                    "capital" => s.nations[p.owner as usize].capital as usize == i, "pop" => p.pop, "hungry" => p.hungry,
                    "building" => p.build.is_some(), "muster" => p.muster.len() as i32,
                    "barracks" => p.barracks as i32,
                }
                .to_variant()
            })
            .collect()
    }

    #[func]
    fn province(&self, i: i32) -> VarDictionary {
        let Some((s, p)) = self.view.as_ref().and_then(|s| Some((s, s.provs.get(i as usize)?))) else {
            return VarDictionary::new();
        };
        let me = self.my_nation().unwrap_or(NONE);
        let id = i as u8;
        let mut d = vdict! {
            "id" => i, "name" => p.name.as_str(), "owner" => p.owner as i32, "controller" => p.controller as i32,
            "pop" => p.pop, "hungry" => p.hungry, "mine" => p.controller == me, "pos" => self.at(p.pos),
        };
        d.set("stock", &stock(&p.stock));
        d.set("incoming", &stock(&p.incoming));
        d.set("wanted", &stock(&s.wanted(i as usize)));
        let why = |c: Cmd| s.refusal(me, &c).unwrap_or_default();
        let builds: VarArray = BUILDINGS
            .iter()
            .enumerate()
            .map(|(k, b)| {
                let l = s.level(i as usize, *b);
                let cost = b.cost(if l == NONE { 0 } else { l });
                vdict! {
                    "id" => k as i32, "name" => format!("{b:?}").as_str(), "level" => if l == NONE { -1 } else { l as i32 },
                    "gold" => cost.0, "wood" => cost.1, "days" => cost.2,
                    "refusal" => why(Cmd::Build { prov: id, what: *b }).as_str(),
                }
                .to_variant()
            })
            .collect();
        d.set("buildings", &builds);
        let units: VarArray = UNIT_KINDS
            .iter()
            .enumerate()
            .map(|(k, u)| {
                let (men, gold) = u.regiment();
                vdict! {
                    "id" => k as i32, "name" => format!("{u:?}").as_str(), "men" => men as i32, "gold" => gold,
                    "refusal" => why(Cmd::Recruit { prov: id, kind: *u }).as_str(),
                }
                .to_variant()
            })
            .collect();
        d.set("units", &units);
        if let Some(b) = &p.build {
            d.set("project", &vdict! { "name" => format!("{:?}", b.what).as_str(), "wood" => b.wood_left, "days" => b.days_left });
        }
        let sites: VarArray = p
            .sites
            .iter()
            .map(|k| {
                let t = &s.sites[*k as usize];
                vdict! {
                    "kind" => format!("{:?}", t.kind).as_str(), "level" => t.level as i32,
                    "workers" => t.workers.len() as i32, "pile" => t.pile, "wagons" => t.wagons_out as i32,
                    "pos" => self.at(t.pos),
                }
                .to_variant()
            })
            .collect();
        d.set("sites", &sites);
        d
    }

    #[func]
    fn regiments(&self) -> VarArray {
        let Some(s) = &self.view else { return VarArray::new() };
        let t = (self.view_at.elapsed().as_secs_f32() / self.gap).min(1.0);
        s.regs
            .iter()
            .enumerate()
            .filter(|(_, r)| r.alive && !r.members.is_empty())
            .map(|(i, r)| {
                let p = self.old.as_ref().and_then(|o| o.regs.get(i)).map_or(r.pos, |o| o.pos.lerp(r.pos, t));
                let goal = r.path.last().copied().unwrap_or(r.pos);
                vdict! {
                    "id" => i as i32, "nation" => r.nation as i32, "kind" => r.kind as i32, "pos" => self.at(p),
                    "men" => r.members.len() as i32, "max" => r.max as i32, "morale" => r.morale, "supply" => r.supply,
                    "routing" => r.routing, "moving" => !r.path.is_empty(), "goal" => self.at(goal), "kills" => r.kills,
                    "fighting" => r.engaged && r.foe != u16::MAX,
                }
                .to_variant()
            })
            .collect()
    }
    #[func]
    fn regiment_name(&self, i: i32) -> GString {
        self.view.as_ref().filter(|s| (i as usize) < s.regs.len()).map_or(GString::new(), |s| s.reg_name(i as u16).as_str().into())
    }

    /// Where a ray from the camera meets the ground, or a point with y = -1000.
    #[func]
    fn pick(&self, from: Vector3, dir: Vector3) -> Vector3 {
        if let Some(s) = &self.view {
            let m = s.map();
            let mut a = from;
            let mut step = 4.0;
            for _ in 0..1500 {
                let b = a + dir * step;
                let p = v2(b.x, b.z);
                let inside = p.x > 0.0 && p.y > 0.0 && p.x < SIZE && p.y < SIZE;
                if b.y < if inside { m.h(p).max(0.0) } else { 0.0 } {
                    if step < 0.05 {
                        return b;
                    }
                    step *= 0.25;
                } else {
                    a = b;
                }
            }
        }
        Vector3::new(0.0, -1000.0, 0.0)
    }
    #[func]
    fn province_at(&self, p: Vector3) -> i32 {
        let q = v2(p.x, p.z);
        match &self.view {
            Some(s) if q.x > 0.0 && q.y > 0.0 && q.x < SIZE && q.y < SIZE => {
                let m = s.map();
                if let Some(t) = m.towns.iter().position(|t| t.dist(q) < 45.0) {
                    return t as i32;
                }
                match m.prov[sim::map::cell_of(q)] {
                    NONE => -1,
                    p => p as i32,
                }
            }
            _ => -1,
        }
    }
    /// The regiment that has a man closest to this spot, or -1.
    #[func]
    fn regiment_at(&self, p: Vector3) -> i32 {
        let q = v2(p.x, p.z);
        let Some(s) = &self.view else { return -1 };
        let best = s
            .bodies
            .iter()
            .filter(|b| b.alive && b.kind.is_soldier())
            .map(|b| ((b.pos - q).len2(), b.group as i32))
            .fold((16.0, -1), |a, b| if b.0 < a.0 { b } else { a });
        best.1
    }
    #[func]
    fn height(&self, p: Vector3) -> f32 {
        self.view.as_ref().map_or(0.0, |s| s.map().h(v2(p.x, p.z)))
    }
    #[func]
    fn map_size(&self) -> f32 {
        SIZE
    }

    // ---- Orders ----

    fn order(&self, c: Cmd) {
        self.send(ToServer::Order(c));
    }
    fn regs(a: &PackedInt32Array) -> Vec<u16> {
        a.as_slice().iter().map(|r| *r as u16).collect()
    }
    #[func]
    fn claim(&self, nation: i32) {
        self.send(ToServer::Claim((nation >= 0).then_some(nation as u8)));
    }
    #[func]
    fn set_speed(&self, s: i32) {
        self.send(ToServer::Speed(s as u8));
    }
    #[func]
    fn chat(&self, text: GString) {
        self.send(ToServer::Chat(text.to_string()));
    }
    #[func]
    fn order_move(&self, regs: PackedInt32Array, to: Vector3, dir: Vector3) {
        self.order(Cmd::Move { regs: Self::regs(&regs), to: v2(to.x, to.z), dir: v2(dir.x, dir.z) });
    }
    #[func]
    fn order_attack(&self, regs: PackedInt32Array, target: i32) {
        self.order(Cmd::Attack { regs: Self::regs(&regs), target: target as u16 });
    }
    #[func]
    fn order_halt(&self, regs: PackedInt32Array) {
        self.order(Cmd::Halt { regs: Self::regs(&regs) });
    }
    #[func]
    fn order_disband(&self, reg: i32) {
        self.order(Cmd::Disband { reg: reg as u16 });
    }
    #[func]
    fn order_recruit(&self, prov: i32, kind: i32) {
        if let Some(k) = UNIT_KINDS.get(kind as usize) {
            self.order(Cmd::Recruit { prov: prov as u8, kind: *k });
        }
    }
    #[func]
    fn order_build(&self, prov: i32, what: i32) {
        if let Some(b) = building(what) {
            self.order(Cmd::Build { prov: prov as u8, what: b });
        }
    }
    #[func]
    fn order_ship(&self, from: i32, to: i32, good: i32, amt: f32) {
        self.order(Cmd::Ship { from: from as u8, to: to as u8, good: good as u8, amt });
    }
    #[func]
    fn order_tax(&self, level: i32) {
        self.order(Cmd::Tax { level: level as u8 });
    }
    #[func]
    fn order_focus(&self, tech: i32) {
        self.order(Cmd::Focus { tech: tech as u8 });
    }
    #[func]
    fn order_war(&self, on: i32) {
        self.order(Cmd::War { on: on as u8 });
    }
    #[func]
    fn order_break_alliance(&self, with: i32) {
        self.order(Cmd::BreakAlliance { with: with as u8 });
    }
    #[func]
    fn order_propose(&self, to: i32, deal: i32) {
        let d = [Deal::Alliance, Deal::WhitePeace, Deal::Demand, Deal::Concede];
        if let Some(d) = d.get(deal as usize) {
            self.order(Cmd::Propose { to: to as u8, deal: *d });
        }
    }
    #[func]
    fn order_answer(&self, from: i32, accept: bool) {
        self.order(Cmd::Answer { from: from as u8, accept });
    }
}
