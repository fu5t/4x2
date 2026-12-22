//! The static world: terrain, provinces, roads and houses. Rebuilt from the seed, so it is never sent or saved.
use crate::math::*;
use rayon::prelude::*;
use std::cmp::Reverse;
use std::collections::BinaryHeap;

pub const SIZE: f32 = 2048.0;
pub const N: usize = 256;
pub const CELL: f32 = SIZE / N as f32;
pub const NONE: u8 = 255;

#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
pub enum SiteKind {
    Farm,
    Lumber,
    Mine,
}
#[derive(Clone)]
pub struct SiteSpot {
    pub prov: u8,
    pub kind: SiteKind,
    pub pos: V2,
}
#[derive(Clone)]
pub struct House {
    pub pos: V2,
    pub r: f32,
    pub face: V2,
    pub style: u8,
}

pub struct Map {
    pub seed: u32,
    pub height: Vec<f32>, // (N+1)^2 vertices
    pub prov: Vec<u8>,    // N^2 cells
    pub road: Vec<bool>,
    pub forest: Vec<u8>, // 0..255 density
    pub blocked: Vec<bool>,
    pub towns: Vec<V2>,
    pub sites: Vec<SiteSpot>,
    pub neighbors: Vec<Vec<u8>>,
    pub nation_of: Vec<u8>,
    pub capitals: Vec<u8>,
    pub houses: Vec<House>,
    /// Ground kept free in each town for its tower, barracks and smithy, in that order.
    pub yards: Vec<[V2; 3]>,
    /// Open ground round each town where regiments camp: the place and the way they face.
    pub camps: Vec<Vec<(V2, V2)>>,
    house_cells: Vec<Vec<u16>>, // 16 m cells
}

pub fn cell_of(p: V2) -> usize {
    let c = |v: f32| ((v / CELL).max(0.0) as usize).min(N - 1);
    c(p.y) * N + c(p.x)
}
pub fn center(c: usize) -> V2 {
    v2(((c % N) as f32 + 0.5) * CELL, ((c / N) as f32 + 0.5) * CELL)
}
/// Size of the tower, barracks and smithy at level 1.
pub const YARD_R: [f32; 3] = [2.4, 4.0, 3.4];
/// Distance from the square to the camps, and how near a unit must be to count as at the town.
pub const CAMP_R: f32 = 66.0;
pub const TOWN_R: f32 = 85.0;
const HN: usize = 128;
fn hcell(p: V2) -> (usize, usize) {
    let c = |v: f32| ((v / 16.0).max(0.0) as usize).min(HN - 1);
    (c(p.x), c(p.y))
}

const DIRS: [(i32, i32, u32); 8] =
    [(1, 0, 10), (-1, 0, 10), (0, 1, 10), (0, -1, 10), (1, 1, 14), (1, -1, 14), (-1, 1, 14), (-1, -1, 14)];

impl Map {
    pub fn h(&self, p: V2) -> f32 {
        let fx = (p.x / CELL).clamp(0.0, N as f32 - 0.001);
        let fy = (p.y / CELL).clamp(0.0, N as f32 - 0.001);
        let (x, y) = (fx as usize, fy as usize);
        let (tx, ty) = (fx - x as f32, fy - y as f32);
        let g = |x: usize, y: usize| self.height[y * (N + 1) + x];
        let a = g(x, y) + (g(x + 1, y) - g(x, y)) * tx;
        let b = g(x, y + 1) + (g(x + 1, y + 1) - g(x, y + 1)) * tx;
        a + (b - a) * ty
    }
    /// Uphill gradient, metres per metre.
    pub fn grad(&self, p: V2) -> V2 {
        v2(self.h(p + v2(4.0, 0.0)) - self.h(p - v2(4.0, 0.0)), self.h(p + v2(0.0, 4.0)) - self.h(p - v2(0.0, 4.0)))
            * 0.125
    }
    pub fn walkable(&self, p: V2) -> bool {
        p.x > 1.0 && p.y > 1.0 && p.x < SIZE - 1.0 && p.y < SIZE - 1.0 && !self.blocked[cell_of(p)]
    }
    pub fn houses_near(&self, p: V2) -> impl Iterator<Item = &House> {
        let (x, y) = hcell(p);
        self.house_cells[y * HN + x].iter().map(move |i| &self.houses[*i as usize])
    }

    /// Places for regiments in a ring outside the houses, side by side from the start of the longest open stretch.
    fn find_camps(&self, town: V2) -> Vec<(V2, V2)> {
        const TURN: [(f32, f32); 4] = [(1.0, 0.0), (0.9239, 0.3827), (0.7071, 0.7071), (0.3827, 0.9239)];
        let out = |i: usize| {
            let (x, y) = TURN[i % 4];
            (0..i / 4).fold(v2(x, y), |d, _| d.right())
        };
        // A regiment is about 26 m wide and 6 m deep.
        let fits = |i: usize, far: f32, roads: bool, woods: bool| {
            let (d, at) = (out(i), town + out(i) * far);
            self.sites.iter().all(|s| s.pos.dist(at) > 24.0)
                && self.towns.iter().all(|t| t.dist(at) > CAMP_R - 1.0)
                && [-12.0f32, -6.0, 0.0, 6.0, 12.0].iter().all(|x| {
                    [-3.0f32, 3.0].iter().all(|y| {
                        let p = at + d.right() * *x + d * *y;
                        self.walkable(p) && (woods || self.forest[cell_of(p)] < 60) && (roads || !self.road[cell_of(p)])
                    })
                })
        };
        let open: Vec<bool> = (0..16).map(|i| fits(i, CAMP_R, false, false)).collect();
        let run = |s: usize| (0..16).take_while(|k| open[(s + k) % 16]).count();
        let first = (0..16).fold(0, |a, b| if run(b) > run(a) { b } else { a });
        // Then a second row. Towns short of open ground fell trees for camps, and at worst camp across a road.
        let mut all: Vec<(V2, V2)> = vec![];
        let (near, second) = (CAMP_R, CAMP_R + 15.0);
        let tries = [(near, false, false), (second, false, false), (near, false, true), (second, false, true), (near, true, true), (second, true, true)];
        for (far, roads, woods) in tries {
            if all.len() >= 6 {
                break;
            }
            for i in (0..16).map(|k| (first + k) % 16) {
                let at = town + out(i) * far;
                if fits(i, far, roads, woods) && all.iter().all(|c| c.0.dist(at) > 14.5) {
                    all.push((at, out(i)));
                }
            }
        }
        all
    }

    pub fn nearest_open(&self, c: usize) -> Option<usize> {
        if !self.blocked[c] {
            return Some(c);
        }
        let (cx, cy) = ((c % N) as i32, (c / N) as i32);
        for r in 1..24i32 {
            let mut best = None;
            for dy in -r..=r {
                for dx in -r..=r {
                    let (x, y) = (cx + dx, cy + dy);
                    if dx.abs().max(dy.abs()) != r || x < 0 || y < 0 || x >= N as i32 || y >= N as i32 {
                        continue;
                    }
                    let k = y as usize * N + x as usize;
                    let d = dx * dx + dy * dy;
                    if !self.blocked[k] && best.map_or(true, |(bd, _)| d < bd) {
                        best = Some((d, k));
                    }
                }
            }
            if let Some((_, k)) = best {
                return Some(k);
            }
        }
        None
    }

    fn step_cost(&self, a: usize, b: usize, base: u32) -> u32 {
        let vh = |c: usize| self.height[(c / N) * (N + 1) + c % N];
        let climb = (vh(a) - vh(b)).abs();
        let ground = if self.road[b] { 4 } else { 9 + self.forest[b] as u32 / 32 };
        base * ground / 4 + (climb * climb * 3.0) as u32
    }

    /// A* over the terrain grid that prefers roads. Returns waypoints, the last being `to` itself.
    pub fn path(&self, from: V2, to: V2) -> Vec<V2> {
        let (Some(s), Some(g)) = (self.nearest_open(cell_of(from)), self.nearest_open(cell_of(to))) else {
            return vec![];
        };
        let end = if g == cell_of(to) { to } else { center(g) };
        if s == g {
            return vec![end];
        }
        let (gx, gy) = ((g % N) as i32, (g / N) as i32);
        let heur = |c: usize| {
            let dx = ((c % N) as i32 - gx).unsigned_abs();
            let dy = ((c / N) as i32 - gy).unsigned_abs();
            10 * dx.max(dy) + 4 * dx.min(dy)
        };
        let mut cost = vec![u32::MAX; N * N];
        let mut from_dir = vec![0u8; N * N];
        let mut heap = BinaryHeap::new();
        cost[s] = 0;
        heap.push(Reverse((heur(s), s as u32)));
        while let Some(Reverse((f, c))) = heap.pop() {
            let c = c as usize;
            if c == g {
                break;
            }
            if f > cost[c] + heur(c) {
                continue;
            }
            let (x, y) = ((c % N) as i32, (c / N) as i32);
            for (d, &(dx, dy, base)) in DIRS.iter().enumerate() {
                let (nx, ny) = (x + dx, y + dy);
                if nx < 0 || ny < 0 || nx >= N as i32 || ny >= N as i32 {
                    continue;
                }
                let n = ny as usize * N + nx as usize;
                // No cutting across the corner of a blocked cell.
                if self.blocked[n]
                    || self.blocked[y as usize * N + nx as usize]
                    || self.blocked[ny as usize * N + x as usize]
                {
                    continue;
                }
                let nc = cost[c] + self.step_cost(c, n, base);
                if nc < cost[n] {
                    cost[n] = nc;
                    from_dir[n] = d as u8;
                    heap.push(Reverse((nc + heur(n), n as u32)));
                }
            }
        }
        if cost[g] == u32::MAX {
            return vec![];
        }
        let mut out = vec![end];
        let mut c = g;
        while c != s {
            let (dx, dy, _) = DIRS[from_dir[c] as usize];
            c = ((c / N) as i32 - dy) as usize * N + ((c % N) as i32 - dx) as usize;
            out.push(center(c));
        }
        out.pop(); // the cell we already stand in
        out.reverse();
        if out.is_empty() {
            out.push(end);
        }
        // Drop waypoints in the middle of straight runs.
        let mut slim: Vec<V2> = Vec::with_capacity(out.len() / 2 + 1);
        for i in 0..out.len() {
            if i > 0 && i + 1 < out.len() {
                let (a, b) = (out[i] - out[i - 1], out[i + 1] - out[i]);
                if a == b {
                    continue;
                }
            }
            slim.push(out[i]);
        }
        slim
    }

    pub fn generate(seed: u32, nations: usize) -> Map {
        // Some seeds make a landmass too small for the nations asked for, so try the next one.
        for k in 0..400u32 {
            if let Some(m) = Self::try_generate(seed, seed.wrapping_add(k.wrapping_mul(7919)), nations) {
                return m;
            }
        }
        panic!("no playable map near seed {seed}");
    }

    fn try_generate(id: u32, seed: u32, nations: usize) -> Option<Map> {
        let mut rng = Rng::new(seed ^ 0xABCD);
        let mut height = vec![0f32; (N + 1) * (N + 1)];
        height.par_chunks_mut(N + 1).enumerate().for_each(|(y, row)| {
            for (x, out) in row.iter_mut().enumerate() {
                let (u, w) = (x as f32 / N as f32, y as f32 / N as f32);
                let (dx, dy) = (u * 2.0 - 1.0, w * 2.0 - 1.0);
                let edge = (dx * dx * dx * dx + dy * dy * dy * dy).min(1.0);
                let base = fbm(seed, u * 5.0, w * 5.0, 5);
                let land = (base - 0.29 - edge * 0.40) * 90.0;
                let r = 1.0 - (fbm(seed + 77, u * 6.0, w * 6.0, 4) * 2.0 - 1.0).abs();
                let ridge = ((r - 0.84) * 6.25).max(0.0);
                let inland = (land / 14.0).clamp(0.0, 1.0);
                let mut h = land.min(14.0 + (land - 14.0) * 0.35) + ridge * ridge * 62.0 * inland;
                if h < 0.0 {
                    h *= 1.6;
                }
                *out = h;
            }
        });
        let mut m = Map {
            seed: id,
            height,
            prov: vec![NONE; N * N],
            road: vec![false; N * N],
            forest: vec![0; N * N],
            blocked: vec![true; N * N],
            towns: vec![],
            sites: vec![],
            neighbors: vec![],
            nation_of: vec![],
            capitals: vec![],
            houses: vec![],
            yards: vec![],
            camps: vec![],
            house_cells: vec![vec![]; HN * HN],
        };
        m.update_blocked();
        let comp = m.largest_component();

        // Towns: a jittered grid, kept where there is room on the main landmass.
        const G: usize = 10;
        let gs = SIZE / G as f32;
        for gy in 0..G {
            for gx in 0..G {
                let mut best: Option<(f32, V2)> = None;
                for _ in 0..12 {
                    let p = v2((gx as f32 + rng.range(0.2, 0.8)) * gs, (gy as f32 + rng.range(0.2, 0.8)) * gs);
                    let h = m.h(p);
                    if !comp[cell_of(p)] || h < 3.0 || h > 32.0 {
                        continue;
                    }
                    let s = m.grad(p).len() * 60.0 + h * 0.1;
                    if best.map_or(true, |(b, _)| s < b) && m.towns.iter().all(|t| t.dist(p) > 125.0) {
                        best = Some((s, p));
                    }
                }
                if let Some((_, p)) = best {
                    m.towns.push(p);
                }
            }
        }
        if m.towns.len() < nations * 4 {
            return None;
        }
        for t in m.towns.clone() {
            m.flatten(t, 42.0, 30.0);
        }
        m.update_blocked();
        let comp = m.largest_component();
        m.towns.retain(|t| comp[cell_of(*t)]);
        if m.towns.len() < nations * 4 {
            return None;
        }

        // Provinces: nearest town, with a warp so that borders look natural.
        for c in 0..N * N {
            let p = center(c);
            if m.h(p) < 0.0 {
                continue;
            }
            let q = p + v2(
                fbm(seed + 5, p.x / 90.0, p.y / 90.0, 3) - 0.5,
                fbm(seed + 6, p.x / 90.0, p.y / 90.0, 3) - 0.5,
            ) * 110.0;
            let mut best = (f32::MAX, NONE);
            for (i, t) in m.towns.iter().enumerate() {
                let d = (*t - q).len2();
                if d < best.0 {
                    best = (d, i as u8);
                }
            }
            if best.0 < 260.0 * 260.0 {
                m.prov[c] = best.1;
            }
            let f = fbm(seed + 9, p.x / 150.0, p.y / 150.0, 4);
            let steep = m.grad(p).len();
            let near = best.0.sqrt();
            if f > 0.50 && steep < 0.6 && near > 62.0 && m.h(p) < 48.0 {
                m.forest[c] = (((f - 0.50) * 6.0).min(1.0) * 255.0) as u8;
            }
        }

        // Neighbours.
        let np = m.towns.len();
        m.neighbors = vec![vec![]; np];
        for y in 0..N - 1 {
            for x in 0..N - 1 {
                let a = m.prov[y * N + x];
                for b in [m.prov[y * N + x + 1], m.prov[(y + 1) * N + x]] {
                    if a != b && a != NONE && b != NONE && !m.neighbors[a as usize].contains(&b) {
                        m.neighbors[a as usize].push(b);
                        m.neighbors[b as usize].push(a);
                    }
                }
            }
        }
        for n in &mut m.neighbors {
            n.sort();
        }
        if m.neighbors.iter().any(|n| n.is_empty()) {
            return None;
        }

        // Work sites around each town.
        for p in 0..np {
            let t = m.towns[p];
            let mut placed: Vec<V2> = vec![];
            let ore = noise(seed + 31, t.x / 260.0, t.y / 260.0);
            let mut kinds = vec![SiteKind::Farm, SiteKind::Lumber];
            if ore > 0.42 {
                kinds.push(SiteKind::Mine)
            }
            for kind in kinds {
                let mut best: Option<(f32, V2)> = None;
                for i in 0..400 {
                    // The second half of the tries accepts poorer spots, for cramped provinces.
                    let strict = i < 160;
                    if !strict && (best.is_some() || kind != SiteKind::Farm) {
                        break;
                    }
                    let q = t + rng.disc() * 135.0;
                    let c = cell_of(q);
                    if q.dist(t) < if strict { 72.0 } else { 58.0 }
                        || !comp[c]
                        || (strict && m.prov[c] != p as u8)
                        || m.towns.iter().any(|o| o.dist(q) < 56.0)
                        || m.h(q) < 2.0
                        || placed.iter().any(|o| o.dist(q) < 52.0)
                    {
                        continue;
                    }
                    let slope = m.grad(q).len();
                    let s = match kind {
                        SiteKind::Farm => -slope * 10.0 - m.forest[c] as f32 / 100.0,
                        SiteKind::Lumber => m.forest[c] as f32 / 60.0 - slope * 3.0,
                        SiteKind::Mine => m.h(q) / 12.0 - slope,
                    };
                    if best.map_or(true, |(b, _)| s > b) {
                        best = Some((s, q));
                    }
                }
                if let Some((_, q)) = best {
                    placed.push(q);
                    m.sites.push(SiteSpot { prov: p as u8, kind, pos: q });
                    m.flatten(q, 16.0, 16.0);
                }
            }
            if !m.sites.iter().any(|s| s.prov == p as u8 && s.kind == SiteKind::Farm) {
                return None;
            }
        }
        for s in m.sites.clone() {
            let r = if s.kind == SiteKind::Lumber { 12.0 } else { 30.0 };
            for c in 0..N * N {
                let d = center(c).dist(s.pos);
                if d < r {
                    m.forest[c] = 0
                } else if s.kind == SiteKind::Lumber && d < 45.0 && m.towns[s.prov as usize].dist(center(c)) > 50.0 {
                    m.forest[c] = m.forest[c].max(170)
                }
            }
        }
        m.update_blocked();
        // Ground that cannot be reached on foot is closed, so every open cell has a path to every other.
        let comp = m.largest_component();
        for c in 0..N * N {
            m.blocked[c] |= !comp[c];
        }
        if m.towns.iter().chain(m.sites.iter().map(|s| &s.pos)).any(|p| m.blocked[cell_of(*p)]) {
            return None;
        }

        // Roads: every town to its nearest neighbours, and every site to its town.
        let mut links: Vec<(V2, V2)> = vec![];
        for a in 0..np {
            for &b in &m.neighbors[a] {
                if (b as usize) > a && m.towns[a].dist(m.towns[b as usize]) < 330.0 {
                    links.push((m.towns[a], m.towns[b as usize]));
                }
            }
        }
        for s in &m.sites {
            links.push((s.pos, m.towns[s.prov as usize]));
        }
        for (a, b) in links {
            let path = m.path(a, b);
            if path.is_empty() {
                return None;
            }
            let mut p = a;
            for q in path {
                let steps = (p.dist(q) / (CELL * 0.5)).ceil().max(1.0);
                for i in 0..=steps as u32 {
                    let c = cell_of(p.lerp(q, i as f32 / steps));
                    m.road[c] = true;
                    m.forest[c] = 0;
                }
                p = q;
            }
        }

        // Houses: solid circles that bodies must walk around.
        let clear = |m: &Map, p: V2, r: f32| {
            [v2(0.0, 0.0), v2(r, 0.0), v2(-r, 0.0), v2(0.0, r), v2(0.0, -r)]
                .iter()
                .all(|o| m.walkable(p + *o) && !m.road[cell_of(p + *o)])
        };
        for t in 0..np {
            let tp = m.towns[t];
            let mut here: Vec<(V2, f32)> = vec![];
            // Public buildings choose first: the tower by the square, the others beyond the houses.
            let mut yard = [v2(-9.0, -11.0), v2(47.0, 6.0), v2(-47.0, 9.0)];
            for (k, at) in yard.iter_mut().enumerate() {
                let r = YARD_R[k];
                let (out, side) = (at.norm_or(v2(1.0, 0.0)), at.norm_or(v2(1.0, 0.0)).right());
                let far = at.len();
                let spot = [0.0f32, 0.4, -0.4, 1.0, -1.0, 2.5, -2.5]
                    .iter()
                    .flat_map(|s| [out + side * *s, side * *s - out])
                    .flat_map(|d| [1.0, 1.15].map(|f| tp + d.norm_or(out) * (far * f)))
                    .find(|p| clear(&m, *p, r) && here.iter().all(|(q, qr)| q.dist(*p) > r + qr + 2.4));
                *at = spot.unwrap_or(tp + *at);
                here.push((*at, r));
            }
            m.yards.push(yard);
            let public = here.len();
            for i in 0..260 {
                if here.len() >= 20 + public {
                    break;
                }
                let p = tp + rng.disc() * 42.0;
                let r = rng.range(2.6, 3.8);
                let d = p.dist(tp);
                let on_road = [v2(0.0, 0.0), v2(r, 0.0), v2(-r, 0.0), v2(0.0, r), v2(0.0, -r)]
                    .iter()
                    .any(|o| m.road[cell_of(p + *o)]);
                if d < 15.0 || on_road || !m.walkable(p) || here.iter().any(|(q, qr)| q.dist(p) < r + qr + 2.4) {
                    continue;
                }
                here.push((p, r));
                m.houses.push(House { pos: p, r, face: (tp - p).norm_or(v2(0.0, 1.0)), style: (i % 4) as u8 });
            }
        }
        for t in 0..np {
            let camps = m.find_camps(m.towns[t]);
            for (at, dir) in &camps {
                for x in -3..=3 {
                    for y in -1..=1 {
                        m.forest[cell_of(*at + dir.right() * (x as f32 * 4.5) + *dir * (y as f32 * 5.0))] = 0;
                    }
                }
            }
            m.camps.push(camps);
        }
        for (i, h) in m.houses.iter().enumerate() {
            let (a, b) = (hcell(h.pos - v2(7.0, 7.0)), hcell(h.pos + v2(7.0, 7.0)));
            for y in a.1..=b.1 {
                for x in a.0..=b.0 {
                    m.house_cells[y * HN + x].push(i as u16);
                }
            }
        }

        // Nations: capitals far apart, then territory grown one province at a time.
        // A capital needs room for its army, so towns with few camps count as much closer.
        let roomy = |p: usize| m.camps[p].len() >= 4;
        let any = rng.below(np);
        let mut caps = vec![(0..np).map(|k| (any + k) % np).find(|p| roomy(*p)).unwrap_or(any) as u8];
        while caps.len() < nations {
            let far = (0..np)
                .filter(|p| m.neighbors[*p].len() > 1)
                .map(|p| {
                    let d = caps.iter().map(|c| m.towns[*c as usize].dist(m.towns[p])).fold(f32::MAX, f32::min);
                    (if roomy(p) { d } else { d * 0.4 }, p)
                })
                .fold((-1.0f32, 0), |a, b| if b.0 > a.0 { b } else { a });
            caps.push(far.1 as u8);
        }
        m.nation_of = vec![NONE; np];
        for (i, c) in caps.iter().enumerate() {
            m.nation_of[*c as usize] = i as u8;
        }
        loop {
            let mut grew = false;
            for (n, cap) in caps.iter().enumerate() {
                let ct = m.towns[*cap as usize];
                let best = (0..np)
                    .filter(|p| {
                        m.nation_of[*p] == NONE && m.neighbors[*p].iter().any(|q| m.nation_of[*q as usize] == n as u8)
                    })
                    .map(|p| (m.towns[p].dist(ct), p))
                    .fold((f32::MAX, usize::MAX), |a, b| if b.0 < a.0 { b } else { a });
                if best.1 != usize::MAX {
                    m.nation_of[best.1] = n as u8;
                    grew = true;
                }
            }
            if !grew {
                break;
            }
        }
        if m.nation_of.contains(&NONE) {
            return None;
        }
        m.capitals = caps;
        Some(m)
    }

    fn flatten(&mut self, at: V2, inner: f32, blend: f32) {
        let target = self.h(at).max(3.0);
        let r = inner + blend;
        let lo = |v: f32| ((v - r) / CELL).max(0.0) as usize;
        let hi = |v: f32| (((v + r) / CELL) as usize + 1).min(N);
        for y in lo(at.y)..=hi(at.y) {
            for x in lo(at.x)..=hi(at.x) {
                let d = v2(x as f32 * CELL, y as f32 * CELL).dist(at);
                if d < inner + blend {
                    let t = ((d - inner) / blend).clamp(0.0, 1.0);
                    let t = t * t * (3.0 - 2.0 * t);
                    let h = &mut self.height[y * (N + 1) + x];
                    *h = target + (*h - target) * t;
                }
            }
        }
    }

    fn update_blocked(&mut self) {
        for c in 0..N * N {
            let (x, y) = (c % N, c / N);
            let hs = [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(a, b)| self.height[(y + b) * (N + 1) + x + a]);
            let (lo, hi) = hs.iter().fold((f32::MAX, f32::MIN), |(l, h), v| (l.min(*v), h.max(*v)));
            let edge = x < 2 || y < 2 || x > N - 3 || y > N - 3;
            self.blocked[c] = edge || lo < 0.4 || hi - lo > 8.5;
        }
    }

    fn largest_component(&self) -> Vec<bool> {
        let mut id = vec![0u16; N * N];
        let (mut best, mut best_n, mut next) = (0, 0, 0);
        for s in 0..N * N {
            if self.blocked[s] || id[s] != 0 {
                continue;
            }
            next += 1;
            id[s] = next;
            let (mut stack, mut n) = (vec![s], 0);
            while let Some(c) = stack.pop() {
                n += 1;
                for k in [c - 1, c + 1, c - N, c + N] {
                    if !self.blocked[k] && id[k] == 0 {
                        id[k] = next;
                        stack.push(k);
                    }
                }
            }
            if n > best_n {
                best_n = n;
                best = next;
            }
        }
        id.iter().map(|i| best != 0 && *i == best).collect()
    }
}
