//! Terrain meshes and the textures that the ground shader reads.
use godot::classes::image::Format;
use godot::classes::mesh::{ArrayType, PrimitiveType};
use godot::classes::{ArrayMesh, Image, ImageTexture};
use godot::prelude::*;
use rayon::prelude::*;
use sim::map::*;
use sim::math::*;

pub const CHUNKS: usize = 8;

/// One terrain tile of 32 x 32 cells.
pub fn chunk(m: &Map, cx: usize, cy: usize) -> Gd<ArrayMesh> {
    const S: usize = N / CHUNKS;
    let (mut v, mut n, mut idx) = (vec![], vec![], vec![]);
    for y in 0..=S {
        for x in 0..=S {
            let p = v2((cx * S + x) as f32 * CELL, (cy * S + y) as f32 * CELL);
            let g = |d: V2| m.h(p + d);
            let e = CELL * 0.75;
            let nx = g(v2(-e, 0.0)) - g(v2(e, 0.0));
            let nz = g(v2(0.0, -e)) - g(v2(0.0, e));
            v.push(Vector3::new(p.x, m.height[(cy * S + y) * (N + 1) + cx * S + x], p.y));
            n.push(Vector3::new(nx, 2.0 * e, nz).normalized());
        }
    }
    let w = (S + 1) as i32;
    for y in 0..S as i32 {
        for x in 0..S as i32 {
            let a = y * w + x;
            idx.extend([a, a + 1, a + w, a + 1, a + w + 1, a + w]);
        }
    }
    let mut arrays = VarArray::new();
    arrays.resize(ArrayType::MAX.ord() as usize, &Variant::nil());
    arrays.set(ArrayType::VERTEX.ord() as usize, &PackedVector3Array::from(v).to_variant());
    arrays.set(ArrayType::NORMAL.ord() as usize, &PackedVector3Array::from(n).to_variant());
    arrays.set(ArrayType::INDEX.ord() as usize, &PackedInt32Array::from(idx).to_variant());
    let mut mesh = ArrayMesh::new_gd();
    mesh.add_surface_from_arrays(PrimitiveType::TRIANGLES, &arrays);
    mesh
}

fn texture(w: usize, h: usize, f: Format, bytes: Vec<u8>) -> Gd<ImageTexture> {
    let img = Image::create_from_data(w as i32, h as i32, false, f, &PackedByteArray::from(bytes)).expect("image");
    ImageTexture::create_from_image(&img).expect("texture")
}

/// Province number per metre, with the blocky cells rounded off.
pub fn provinces(m: &Map) -> Gd<ImageTexture> {
    const W: usize = 2048;
    let mut out = vec![NONE; W * W];
    out.par_chunks_mut(W).enumerate().for_each(|(y, row)| {
        for (x, o) in row.iter_mut().enumerate() {
            let p = v2(x as f32 + 0.5, y as f32 + 0.5);
            let q = p + v2(noise(3, p.x / 11.0, p.y / 11.0) - 0.5, noise(4, p.x / 11.0, p.y / 11.0) - 0.5) * 7.0;
            let (cx, cy) = ((q.x / CELL) as i32, (q.y / CELL) as i32);
            let mut votes: [(u8, f32); 9] = [(NONE, 0.0); 9];
            let mut k = 0;
            for dy in -1..=1 {
                for dx in -1..=1 {
                    let (gx, gy) = (cx + dx, cy + dy);
                    if gx < 0 || gy < 0 || gx >= N as i32 || gy >= N as i32 {
                        continue;
                    }
                    let id = m.prov[gy as usize * N + gx as usize];
                    let d = (center(gy as usize * N + gx as usize) - q).len2() / (CELL * CELL);
                    let w = (1.6 - d).max(0.0);
                    match votes[..k].iter_mut().find(|v| v.0 == id) {
                        Some(v) => v.1 += w,
                        None => {
                            votes[k] = (id, w);
                            k += 1;
                        }
                    }
                }
            }
            *o = votes[..k].iter().fold((NONE, 0.0), |a, b| if b.1 > a.1 { *b } else { a }).0;
        }
    });
    texture(W, W, Format::R8, out)
}

/// Red road, green forest, blue farmland, alpha height (0..1 is -20..44 m).
pub fn ground(m: &Map) -> Gd<ImageTexture> {
    let mut out = vec![0u8; N * N * 4];
    for c in 0..N * N {
        let p = center(c);
        out[c * 4] = if m.road[c] { 255 } else { 0 };
        out[c * 4 + 1] = m.forest[c];
        out[c * 4 + 3] = (((m.h(p) + 20.0) / 64.0).clamp(0.0, 1.0) * 255.0) as u8;
    }
    for s in &m.sites {
        let (r, ch) = if s.kind == SiteKind::Farm { (27.0, 2) } else { (11.0, 0) };
        for c in 0..N * N {
            if center(c).dist(s.pos) < r && m.h(center(c)) > 1.0 {
                out[c * 4 + ch] = if ch == 2 { 255 } else { 150 };
            }
        }
    }
    for t in &m.towns {
        for c in 0..N * N {
            let d = center(c).dist(*t);
            if d < 40.0 {
                out[c * 4] = out[c * 4].max((230.0 * ((40.0 - d) / 24.0).min(1.0)) as u8);
            }
        }
    }
    texture(N, N, Format::RGBA8, out)
}

/// Row 0 owner, row 1 controller. Alpha is the nation number.
pub fn palette(rows: &[[[f32; 4]; 128]; 2]) -> Gd<Image> {
    let bytes: Vec<u8> = rows.iter().flatten().flatten().map(|v| (v.clamp(0.0, 1.0) * 255.0) as u8).collect();
    Image::create_from_data(128, 2, false, Format::RGBA8, &PackedByteArray::from(bytes)).expect("image")
}
