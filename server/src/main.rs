//! Headless tools: simulation reports, benchmarks and determinism checks.
use sim::math::{v2, V2};
use sim::state::*;
use sim::Sim;
use std::time::Instant;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let num = |i: usize, d: u32| a.get(i).and_then(|v| v.parse().ok()).unwrap_or(d);
    match a.first().map(|s| s.as_str()) {
        Some("run") => run(num(1, 1), num(2, 200)),
        Some("hash") => hash(num(1, 1), num(2, 100)),
        Some("towns") => towns(num(1, 1), num(2, 200)),
        Some("bench") => bench(num(1, 10000)),
        Some("stage") => std::fs::write(a.get(2).expect("file"), armies(num(1, 480)).save()).expect("write"),
        Some("map") => map(num(1, 1)),
        _ => println!("usage: server run|hash <seed> <days> | bench <soldiers> | stage <soldiers> <save file> | map <seed>"),
    }
}

/// Let the computer players run the world and print what happens.
fn run(seed: u32, days: u32) {
    let mut s = Sim::new(seed, 8);
    println!("provinces {} sites {} houses {}", s.provs.len(), s.sites.len(), s.map().houses.len());
    let mut lost = 0;
    for d in 0..days {
        for _ in 0..DAY {
            s.step(&[]);
            for e in &s.events {
                match e {
                    Event::News { text, .. } if days <= 1500 && !text.contains("finished") => println!("  day {d}: {text}"),
                    Event::Death { kind: Kind::Wagon, .. } => lost += 1,
                    _ => {}
                }
            }
        }
        if d % (days / 10).max(1) == 0 || d + 1 == days {
            println!("== day {d}: bodies {} wagons {} lost {lost}", s.bodies.iter().filter(|b| b.alive).count(), s.wagons.iter().filter(|w| w.alive).count());
            for (i, n) in s.nations.iter().enumerate().filter(|(_, n)| n.alive) {
                let mine: Vec<_> = s.provs.iter().filter(|p| p.controller == i as u8).collect();
                let sum = |g: usize| mine.iter().map(|p| p.stock[g]).sum::<f32>();
                println!("  {:10} prov {:2} pop {:6.0} food {:5.0} wood {:4.0} iron {:4.0} arms {:4.0} gold {:4.0} men {:4} stab {:.0} tech {:?} hungry {}",
                    n.name, mine.len(), mine.iter().map(|p| p.pop).sum::<f32>(), sum(0), sum(1), sum(2), sum(3), s.treasury(i as u8), s.soldiers(i as u8), n.stability, n.tech, mine.iter().filter(|p| p.hungry).count());
            }
        }
    }
}

/// Print checksums. Two machines must print the same lines.
fn hash(seed: u32, days: u32) {
    let mut s = Sim::new(seed, 8);
    s.declare_war(0, 1);
    s.declare_war(2, 3);
    for t in 0..days * DAY {
        s.step(&[]);
        if (t + 1) % (days * DAY / 10).max(1) == 0 {
            println!("{} {:016x}", s.tick, s.checksum());
        }
    }
}

/// Two armies of the given total size collide on open ground.
fn bench(men: u32) {
    let mut s = armies(men);
    println!("bodies {}", s.bodies.iter().filter(|b| b.alive).count());
    for round in 0..6 {
        let (t, mut worst) = (Instant::now(), 0.0f64);
        for _ in 0..100 {
            let u = Instant::now();
            s.step(&[]);
            worst = worst.max(u.elapsed().as_secs_f64() * 1000.0);
        }
        println!("ticks {:4}: mean {:.2} ms worst {:.2} ms, men {} vs {}", (round + 1) * 100, t.elapsed().as_secs_f64() * 10.0, worst, s.soldiers(0), s.soldiers(1));
    }
}

/// `stage` saves this moment, for looking at a battle in the game (see game/tools/shots.gd, scene clash).
fn armies(men: u32) -> Sim {
    let mut s = Sim::new(1, 2);
    s.declare_war(0, 1);
    // Fight on the driest, flattest ground there is.
    let map = s.map();
    let spots = |c: V2| (-5..=5).flat_map(move |x| (-7..=7).map(move |y| c + v2(x as f32, y as f32) * 16.0));
    let room = |c: V2| spots(c).filter(|p| map.walkable(*p) && map.h(*p) > 2.0).count();
    let c = s.provs.iter().map(|p| p.pos).max_by_key(|p| room(*p)).expect("a province");
    let mut n = 0;
    while n < men {
        for side in 0..2u8 {
            let kind = UNIT_KINDS[(n / 120 % 4) as usize];
            n += s.muster_at(side, kind, c, side as f32 * 2.0 - 1.0, (n / 120) as usize);
        }
    }
    s
}

/// Text map, one character per 32 m.
fn map(seed: u32) {
    let s = Sim::new(seed, 8);
    let m = s.map();
    for y in 0..64 {
        let l: String = (0..64)
            .map(|x| {
                let c = (y * 4 + 2) * 256 + x * 4 + 2;
                let p = m.prov[c];
                if m.height[(y * 4 + 2) * 257 + x * 4 + 2] < 0.4 { '~' } else if m.blocked[c] { '^' } else if p == 255 { '.' } else { (b'A' + m.nation_of[p as usize]) as char }
            })
            .collect();
        println!("{l}");
    }
}

/// Why are towns hungry? One line per town.
fn towns(seed: u32, days: u32) {
    let mut s = Sim::new(seed, 8);
    for _ in 0..days * DAY {
        s.step(&[]);
    }
    jams(&s);
    for (i, p) in s.provs.iter().enumerate() {
        let sites: Vec<String> = p.sites.iter().map(|k| {
            let t = &s.sites[*k as usize];
            format!("{:?} l{} w{} pile {:.0} dist {:.0} out {}", t.kind, t.level, t.workers.len(), t.pile, t.pos.dist(p.pos), t.wagons_out)
        }).collect();
        println!("{i} n{} pop {:.0} hungry {} stock {:.0?} inc {:.0?} want {:.0?} | {}", p.controller, p.pop, p.hungry, p.stock, p.incoming, s.wanted(i), sites.join(" ; "));
    }
}

/// Wagons that have been on the road for a long time, to find places where traffic jams.
fn jams(s: &Sim) {
    let mut old: Vec<_> = s.wagons.iter().filter(|w| w.alive).map(|w| ((s.tick - w.born) / DAY, w)).collect();
    old.sort_by_key(|o| std::cmp::Reverse(o.0));
    println!("wagons {} older than 60 days {}", old.len(), old.iter().filter(|o| o.0 > 60).count());
    for (d, w) in old.iter().take(14) {
        let b = &s.bodies[w.body as usize];
        let town = s.provs.iter().map(|p| p.pos.dist(b.pos)).fold(f32::MAX, f32::min);
        let next = w.path.get(w.at as usize).copied().unwrap_or(b.pos);
        println!("  {d} days, {:?} back {} at {:.0},{:.0} next {:.0},{:.0} step {}/{} speed {:.1} town {town:.0}", w.dest, w.returning, b.pos.x, b.pos.y, next.x, next.y, w.at, w.path.len(), b.vel.len());
    }
}
