//! Models for the physical bodies of rig.rs: big heads, bean-shaped bodies and rubber limbs.
//! Each shape is modelled around the point that carries it; game/shaders/rig.gdshader puts it in place.
use crate::mesh::{rgb, Mb, C, DARK, PLASTER, STEEL, THATCH, TINT, WOODC};
use crate::rig::BANNER;

const TORSO: f32 = 0.0;
const HEAD: f32 = 1.0;
const ARM_R: f32 = 2.0;
const ARM_L: f32 = 3.0;
const LEG_R: f32 = 4.0;
const LEG_L: f32 = 5.0;
const FOOT_R: f32 = 6.0;
const FOOT_L: f32 = 7.0;
const WEAPON: f32 = 8.0;
const SACK: f32 = 10.0;
const HORSE: f32 = 11.0;
const NECK: f32 = 12.0;
const HORSE_HEAD: f32 = 13.0;
const HORSE_LEG: f32 = 14.0;
const CART: f32 = 18.0;
const WHEEL: f32 = 19.0;
const LOAD: f32 = 20.0;
const POLE: f32 = 21.0;
const CLOTH: f32 = 22.0;
const HAND_R: f32 = 24.0;
const HAND_L: f32 = 25.0;

const SKIN: C = rgb(0.98, 0.76, 0.60);
const BOOT: C = rgb(0.36, 0.24, 0.19);
const TROUSER: C = rgb(0.44, 0.40, 0.46);
const GOLD: C = rgb(1.0, 0.80, 0.28);
/// Nation colour, darker.
const SLEEVE: C = [0.98, 0.94, 0.86, 0.62];

/// `fine` models are for the nearest bodies, the others for the crowd behind them.
pub fn model(kind: u8, fine: bool) -> Mb {
    let mut m = Mb::new();
    let k = if fine { 8 } else { 5 };
    match kind {
        BANNER => {
            m.part(POLE, 0.0, 0.0).cone([0.0, 0.0, 0.0], 0.06, 0.05, 5.0, 6, WOODC);
            m.ball([0.0, 5.08, 0.0], [0.14, 0.14, 0.14], 6, 4, GOLD);
            m.cloth(CLOTH);
        }
        3 => {
            horse(&mut m, rgb(0.62, 0.39, 0.24), k, fine);
            m.part(HORSE, 0.0, 0.0);
            m.ball([0.0, 0.16, 0.55], [0.38, 0.27, 0.52], k, rings(k), TINT);
            man(&mut m, kind, k, fine);
        }
        5 => {
            horse(&mut m, rgb(0.80, 0.63, 0.44), k, fine);
            cart(&mut m, k, fine);
            man(&mut m, kind, k, fine);
        }
        _ => man(&mut m, kind, k, fine),
    }
    m
}

/// Rings of a ball with `k` sides.
fn rings(k: usize) -> usize {
    if k > 5 {
        5
    } else {
        3
    }
}

fn man(m: &mut Mb, kind: u8, k: usize, fine: bool) {
    let soldier = kind < 4;
    let coat = if soldier { TINT } else { rgb(0.90, 0.80, 0.62) };
    let sleeve = if soldier { SLEEVE } else { rgb(0.97, 0.92, 0.80) };
    m.part(TORSO, 0.0, 0.0);
    m.ball([0.0, 0.06, 0.0], [0.25, 0.25, 0.21], k, rings(k), coat);
    m.tube([0.0, 0.06, 0.0], 0.25, 0.27, 0.36, 0.84, k, coat);
    m.ball([0.0, 0.42, 0.0], [0.27, 0.20, 0.227], k, rings(k), coat);
    if fine {
        m.tube([0.0, 0.05, 0.0], 0.268, 0.268, 0.09, 0.86, k, BOOT);
        m.cube([0.0, 0.095, 0.235], [0.11, 0.10, 0.04], GOLD);
        if soldier && kind != 2 {
            // Shoulder plates.
            m.ball([0.25, 0.47, 0.0], [0.13, 0.11, 0.14], 6, 4, STEEL);
            m.ball([-0.25, 0.47, 0.0], [0.13, 0.11, 0.14], 6, 4, STEEL);
        }
    }
    m.part(ARM_R, 0.0, 0.0).noodle(0.095, 0.075, k.min(6), if fine { 5 } else { 2 }, sleeve);
    m.part(ARM_L, 0.0, 0.0).noodle(0.095, 0.075, k.min(6), if fine { 5 } else { 2 }, sleeve);
    m.part(LEG_R, 0.0, 0.0).noodle(0.125, 0.10, k.min(6), if fine { 5 } else { 2 }, TROUSER);
    m.part(LEG_L, 0.0, 0.0).noodle(0.125, 0.10, k.min(6), if fine { 5 } else { 2 }, TROUSER);
    for p in [FOOT_R, FOOT_L] {
        m.part(p, 0.0, 0.0);
        if fine {
            m.ball([0.0, 0.03, 0.07], [0.115, 0.10, 0.20], 6, 4, BOOT);
        } else {
            m.cube([0.0, 0.03, 0.07], [0.2, 0.16, 0.34], BOOT);
        }
    }
    for p in [HAND_R, HAND_L] {
        m.part(p, 0.0, 0.0);
        if fine {
            m.ball([0.0, 0.0, 0.0], [0.105, 0.105, 0.105], 6, 4, SKIN);
        } else {
            m.cube([0.0, 0.0, 0.0], [0.17, 0.17, 0.17], SKIN);
        }
    }

    m.part(HEAD, 0.0, 0.0);
    m.ball([0.0, 0.02, 0.0], [0.245, 0.27, 0.24], k, if fine { 7 } else { 4 }, SKIN);
    if fine {
        for x in [-0.09, 0.09] {
            m.ball([x, 0.03, 0.215], [0.034, 0.055, 0.03], 5, 4, DARK);
        }
        m.ball([0.0, -0.045, 0.24], [0.04, 0.035, 0.04], 5, 4, rgb(0.95, 0.62, 0.50));
    }
    match kind {
        0 => {
            // Kettle hat.
            m.dome([0.0, 0.10, 0.0], [0.265, 0.24, 0.265], k, rings(k) - 1, STEEL);
            m.cone([0.0, 0.08, 0.0], 0.40, 0.27, 0.06, k, STEEL);
        }
        1 | 3 => {
            m.dome([0.0, 0.06, -0.01], [0.275, 0.29, 0.275], k, rings(k) - 1, STEEL);
            if fine {
                m.cube([0.0, 0.02, 0.265], [0.055, 0.22, 0.04], STEEL);
            }
            // Plume or crest in the nation's colour.
            let tall = if kind == 3 { 0.20 } else { 0.12 };
            m.ball([0.0, 0.34, -0.06], [0.05, tall, 0.22], 5, 4, TINT);
        }
        2 => {
            m.dome([0.0, 0.05, -0.02], [0.275, 0.27, 0.28], k, rings(k) - 1, SLEEVE);
            m.cone([0.0, 0.24, -0.10], 0.17, 0.0, 0.30, 5, SLEEVE);
            if fine {
                m.cube([0.17, 0.30, 0.0], [0.03, 0.30, 0.09], rgb(0.95, 0.35, 0.28));
            }
        }
        _ => {
            m.cone([0.0, 0.13, 0.0], 0.46, 0.25, 0.07, k, THATCH);
            m.dome([0.0, 0.16, 0.0], [0.25, 0.20, 0.25], k, rings(k) - 1, THATCH);
            if fine {
                m.tube([0.0, 0.17, 0.0], 0.262, 0.255, 0.06, 1.0, k, rgb(0.86, 0.36, 0.28));
            }
        }
    }

    m.part(WEAPON, 0.0, 0.0);
    match kind {
        0 => {
            m.cube([0.0, 0.0, 0.35], [0.06, 0.06, 2.5], WOODC);
            m.spike([0.0, 0.0, 1.58], 0.085, 0.36, STEEL);
        }
        1 | 3 => {
            m.cube([0.0, 0.0, 0.0], [0.07, 0.07, 0.26], BOOT);
            m.cube([0.0, 0.0, 0.14], [0.30, 0.08, 0.07], GOLD);
            m.cube([0.0, 0.0, 0.52], [0.13, 0.05, 0.72], STEEL);
            m.spike([0.0, 0.0, 0.88], 0.075, 0.16, STEEL);
        }
        4 => {
            m.cube([0.0, 0.0, 0.25], [0.06, 0.06, 1.1], WOODC);
            m.cube([0.0, 0.0, 0.74], [0.07, 0.42, 0.09], STEEL);
        }
        _ => {}
    }
    m.part(HAND_L, 0.0, 0.0);
    match kind {
        0 | 1 | 3 => {
            let r = if kind == 1 { 0.40 } else { 0.35 };
            m.disc([-0.02, 0.04, 0.10], r, 0.07, if fine { 12 } else { 7 }, TINT, GOLD);
            if fine {
                m.ball([-0.02, 0.04, 0.17], [0.10, 0.10, 0.07], 6, 4, GOLD);
            }
        }
        2 => {
            for s in [-1.0, 1.0] {
                m.bar([0.0, 0.0, 0.06], [0.0, s * 0.38, 0.02], 0.035, WOODC);
                m.bar([0.0, s * 0.38, 0.02], [0.0, s * 0.62, -0.16], 0.028, WOODC);
                if fine {
                    m.bar([0.0, s * 0.62, -0.16], [0.0, 0.0, -0.17], 0.008, PLASTER);
                }
            }
        }
        _ => {}
    }
    if kind == 2 {
        m.part(TORSO, 0.0, 0.0);
        m.bar([0.16, 0.05, -0.24], [-0.10, 0.60, -0.26], 0.085, BOOT);
        if fine {
            m.bar([-0.08, 0.58, -0.26], [-0.13, 0.72, -0.26], 0.06, rgb(0.95, 0.35, 0.28));
        }
    }
    if kind == 4 {
        m.part(SACK, 0.0, 0.0);
        m.ball([0.0, 0.42, -0.44], [0.34, 0.36, 0.29], k, rings(k), TINT);
        m.ball([0.0, 0.80, -0.40], [0.12, 0.10, 0.11], 5, 3, TINT);
    }
}

fn horse(m: &mut Mb, coat: C, k: usize, fine: bool) {
    let dark = rgb(coat[0] * 0.42, coat[1] * 0.38, coat[2] * 0.40);
    let nose = rgb(1.0, 0.86, 0.74);
    m.part(HORSE, 0.0, 0.0);
    m.ball([0.0, 0.0, 0.02], [0.34, 0.35, 0.40], k, rings(k), coat);
    m.ball([0.0, 0.0, 0.58], [0.31, 0.32, 0.62], k, rings(k), coat);
    m.ball([0.0, 0.03, 1.10], [0.34, 0.36, 0.36], k, rings(k), coat);
    m.bar([0.0, 0.18, -0.30], [0.0, -0.45, -0.52], 0.09, dark);
    m.part(NECK, 0.0, 0.0).noodle(0.22, 0.14, k.min(6), if fine { 4 } else { 1 }, coat);
    m.part(HORSE_HEAD, 0.0, 0.0);
    m.ball([0.0, 0.02, 0.02], [0.18, 0.20, 0.24], k, rings(k), coat);
    m.ball([0.0, -0.05, 0.30], [0.135, 0.13, 0.20], k, rings(k), nose);
    m.cube([0.0, 0.16, -0.16], [0.10, 0.34, 0.30], dark);
    if fine {
        for x in [-0.10, 0.10] {
            m.cone([x, 0.17, -0.04], 0.05, 0.0, 0.18, 4, coat);
            m.ball([x * 1.6, 0.07, 0.10], [0.035, 0.05, 0.045], 5, 4, DARK);
        }
    }
    for i in 0..4 {
        let c = if fine { 5 } else { 2 };
        m.part(HORSE_LEG + i as f32, 0.0, 0.0).noodle(0.13, 0.085, k.min(6), c, coat);
        m.noodle_end(0.105, k.min(6), dark);
    }
}

fn cart(m: &mut Mb, k: usize, fine: bool) {
    let (plank, rail) = (rgb(0.84, 0.60, 0.36), rgb(0.70, 0.46, 0.27));
    m.part(CART, 0.0, 0.0);
    m.cube([0.0, 0.0, 0.75], [1.35, 0.12, 2.2], plank);
    for x in [-0.68, 0.68] {
        m.cube([x, 0.28, 0.75], [0.09, 0.44, 2.25], rail);
        m.bar([x * 0.55, -0.02, 1.8], [x * 0.55, 0.12, 4.1], 0.045, rail);
    }
    m.cube([0.0, 0.28, -0.33], [1.35, 0.44, 0.09], rail);
    m.cube([0.0, 0.24, 1.72], [1.1, 0.12, 0.36], plank);
    for z in [0.1, 1.4] {
        for x in [-0.80, 0.80] {
            m.part(WHEEL, z, 0.0).wheel_at([x, 0.0, z], 0.45, 0.06, if fine { 12 } else { 7 }, rail, GOLD);
        }
    }
    m.part(LOAD, 0.0, 0.0);
    m.ball([0.0, 0.34, 0.45], [0.58, 0.44, 0.60], k, rings(k), TINT);
    m.ball([0.05, 0.36, 1.10], [0.54, 0.42, 0.50], k, rings(k), TINT);
    m.ball([-0.05, 0.78, 0.75], [0.42, 0.34, 0.50], k, rings(k), TINT);
}
