use sim::math::v2;
use sim::state::*;
use sim::Sim;

fn run(s: &mut Sim, ticks: u32) {
    for _ in 0..ticks {
        s.step(&[]);
    }
}

#[test]
fn same_seed_same_world_on_any_thread_count() {
    let go = |threads| {
        let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build().unwrap();
        pool.install(|| {
            let mut s = Sim::new(3, 6);
            s.declare_war(0, 1);
            run(&mut s, 1200);
            s.checksum()
        })
    };
    assert_eq!(go(1), go(4));
}

#[test]
fn late_joiner_stays_in_step() {
    let mut a = Sim::new(4, 6);
    a.declare_war(0, 1);
    run(&mut a, 700);
    let mut b = Sim::load(&a.save()).unwrap();
    assert_eq!(a.checksum(), b.checksum());
    let order = [(0u8, Cmd::Move { regs: vec![0, 1, 2], to: a.provs[5].pos, dir: v2(1.0, 0.0) })];
    a.step(&order);
    b.step(&order);
    run(&mut a, 700);
    run(&mut b, 700);
    assert_eq!(a.checksum(), b.checksum());
}

#[test]
fn garbage_snapshot_is_refused() {
    assert!(Sim::load(&[7; 400]).is_none());
}

/// Food reaches a town only on wagons: with no wagons arriving, stock can only fall.
#[test]
fn goods_only_arrive_by_wagon() {
    let mut s = Sim::new(5, 4);
    let mut prev: Vec<f32> = s.provs.iter().map(|p| p.stock[WOOD]).collect();
    let mut raised = 0;
    for _ in 0..800 {
        let near: Vec<bool> = s
            .provs
            .iter()
            .map(|p| s.wagons.iter().any(|w| w.alive && s.bodies[w.body as usize].pos.dist(p.pos) < 30.0))
            .collect();
        s.step(&[]);
        for (i, p) in s.provs.iter().enumerate() {
            if p.stock[WOOD] > prev[i] {
                raised += 1;
                assert!(near[i], "wood appeared in {} with no wagon near", p.name);
            }
            prev[i] = p.stock[WOOD];
        }
    }
    assert!(raised > 0, "no wood was ever delivered");
}

#[test]
fn soldiers_march_where_ordered() {
    let mut s = Sim::new(6, 4);
    s.nations.iter_mut().for_each(|n| n.human = Some("x".into()));
    let r = s.regs.iter().position(|r| r.nation == 0).unwrap();
    let from = s.regs[r].pos;
    let to = s.provs.iter().map(|p| p.pos).filter(|p| p.dist(from) > 150.0).min_by_key(|p| p.dist(from) as u32).unwrap();
    s.step(&[(0, Cmd::Move { regs: vec![r as u16], to, dir: v2(1.0, 0.0) })]);
    run(&mut s, 3000);
    let far = s.regs[r].members.iter().filter(|m| s.bodies[**m as usize].pos.dist(to) > 40.0).count();
    assert!(far * 5 < s.regs[r].members.len(), "{far} men did not arrive");
}

#[test]
fn nobody_can_order_foreign_troops() {
    let mut s = Sim::new(6, 4);
    let r = s.regs.iter().position(|r| r.nation == 1).unwrap() as u16;
    s.apply(0, Cmd::Move { regs: vec![r, 9999], to: v2(900.0, 900.0), dir: v2(0.0, 0.0) });
    s.apply(0, Cmd::Move { regs: vec![r], to: v2(f32::NAN, 0.0), dir: v2(0.0, 0.0) });
    s.apply(0, Cmd::Ship { from: 250, to: 3, good: 9, amt: f32::NAN });
    s.apply(0, Cmd::Build { prov: 250, what: Building::Farm });
    s.apply(0, Cmd::Answer { from: 200, accept: true });
    s.apply(77, Cmd::Tax { level: 1 });
    assert_eq!(s.regs[r as usize].order, Order::Hold);
}

#[test]
fn spears_beat_a_cavalry_charge_head_on() {
    // Several worlds, because the houses around one fight can decide it.
    let (mut spears, mut horse) = (0, 0);
    for seed in 1..=5 {
        let mut s = Sim::new(seed, 2);
        s.nations.iter_mut().for_each(|n| n.human = Some("x".into()));
        s.declare_war(0, 1);
        let r0 = s.regs.len();
        let home = s.provs[s.nations[0].capital as usize].pos;
        let at = s.provs.iter().map(|p| p.pos).find(|p| p.dist(home) > 400.0).unwrap();
        s.muster_at(0, Kind::Spear, at, 1.0, 3);
        s.muster_at(0, Kind::Spear, at, 1.0, 4);
        let c0 = s.regs.len();
        s.muster_at(1, Kind::Cavalry, at, -1.0, 3);
        s.muster_at(1, Kind::Cavalry, at, -1.0, 4);
        s.step(&[(1, Cmd::Attack { regs: vec![c0 as u16, c0 as u16 + 1], target: r0 as u16 })]);
        run(&mut s, 400);
        let men = |r: usize| s.regs[r].members.len();
        spears += men(r0) + men(r0 + 1);
        horse += men(c0) + men(c0 + 1);
    }
    assert!(horse < 200, "horse left {horse}");
    assert!(spears > 300, "spears left {spears}");
}

/// Men and wagons walk round every building, and nobody is posted inside one.
#[test]
fn nobody_stands_inside_a_building() {
    for seed in [1, 7] {
        let mut s = Sim::new(seed, 8);
        run(&mut s, 400);
        let map = s.map();
        for b in s.bodies.iter().filter(|b| b.alive) {
            s.each_solid(&map, b.pos, |at, r| assert!(b.pos.dist(at) > r - 0.5, "{:?} at {:?}", b.kind, b.pos));
        }
    }
}

#[test]
fn ruler_and_heir_have_different_names() {
    for seed in 1..12 {
        for n in &Sim::new(seed, 8).nations {
            assert_ne!(n.ruler.name, n.heir.name);
        }
    }
}

/// In peace regiments camp beside their town, each on its own ground.
#[test]
fn armies_camp_outside_the_houses() {
    for seed in [1, 7, 9] {
        let mut s = Sim::new(seed, 8);
        run(&mut s, 200);
        for (i, r) in s.regs.iter().enumerate().filter(|(_, r)| r.order == Order::Hold) {
            let town = s.provs.iter().map(|p| p.pos.dist(r.pos)).fold(9e9, f32::min);
            assert!(town > 50.0, "seed {seed}: unit {i} stands {town} m from the square");
            let near = s.regs.iter().enumerate().filter(|(j, o)| *j != i && o.order == Order::Hold && o.pos.dist(r.pos) < 14.0);
            assert_eq!(near.count(), 0, "seed {seed}: unit {i} shares its camp");
        }
    }
}
