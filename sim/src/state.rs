//! All mutable game state. Everything here is saved, sent to late joiners and hashed for desync checks.
use crate::map::{SiteKind, NONE};
use crate::math::*;
use serde::{Deserialize, Serialize};

pub const TPS: u32 = 10;
pub const DT: f32 = 0.1;
pub const DAY: u32 = 20; // ticks
pub const NIL: u32 = u32::MAX;

pub const FOOD: usize = 0;
pub const WOOD: usize = 1;
pub const IRON: usize = 2;
pub const ARMS: usize = 3;
pub const GOLD: usize = 4;
pub const GOODS: usize = 5;
pub const GOOD_NAMES: [&str; GOODS] = ["food", "wood", "iron", "arms", "gold"];
pub type Stock = [f32; GOODS];

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[repr(u8)]
pub enum Kind {
    Spear,
    Sword,
    Archer,
    Cavalry,
    Worker,
    Wagon,
}
pub const UNIT_KINDS: [Kind; 4] = [Kind::Spear, Kind::Sword, Kind::Archer, Kind::Cavalry];

pub struct Stats {
    pub radius: f32,
    pub mass: f32,
    pub speed: f32,
    pub accel: f32,
    pub hp: f32,
    pub dmg: f32,
    pub reach: f32,
    pub cooldown: u8,
    pub armor: f32, // share of a hit that is stopped
}
impl Kind {
    pub fn stats(self) -> &'static Stats {
        const S: [Stats; 6] = [
            Stats { radius: 0.45, mass: 85.0, speed: 3.2, accel: 9.0, hp: 100.0, dmg: 17.0, reach: 2.4, cooldown: 13, armor: 0.25 },
            Stats { radius: 0.45, mass: 95.0, speed: 3.0, accel: 9.0, hp: 110.0, dmg: 24.0, reach: 1.3, cooldown: 11, armor: 0.40 },
            Stats { radius: 0.42, mass: 70.0, speed: 3.4, accel: 10.0, hp: 75.0, dmg: 11.0, reach: 1.2, cooldown: 38, armor: 0.05 },
            Stats { radius: 0.85, mass: 520.0, speed: 7.0, accel: 6.0, hp: 170.0, dmg: 25.0, reach: 1.8, cooldown: 12, armor: 0.30 },
            Stats { radius: 0.40, mass: 70.0, speed: 2.4, accel: 8.0, hp: 50.0, dmg: 0.0, reach: 0.0, cooldown: 0, armor: 0.0 },
            Stats { radius: 1.15, mass: 700.0, speed: 5.0, accel: 3.0, hp: 120.0, dmg: 0.0, reach: 0.0, cooldown: 0, armor: 0.2 },
        ];
        &S[self as usize]
    }
    pub fn is_soldier(self) -> bool {
        (self as u8) < 4
    }
    /// Soldiers per regiment, and gold to raise it. Each soldier also needs one unit of arms.
    pub fn regiment(self) -> (u16, f32) {
        match self {
            Kind::Spear => (60, 30.0),
            Kind::Sword => (60, 45.0),
            Kind::Archer => (50, 40.0),
            _ => (30, 70.0),
        }
    }
}

/// One physical thing that moves: a soldier, a worker or a wagon.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Body {
    pub alive: bool,
    pub kind: Kind,
    pub nation: u8,
    /// Workers: 0 walking out, 1 working, 2 hauling back. Soldiers: ticks left of the swing pose.
    pub state: u8,
    pub cd: u8,
    /// Good being carried plus one, or 0.
    pub carry: u8,
    pub timer: u16,
    /// Regiment, site or wagon this body belongs to.
    pub group: u32,
    pub target: u32,
    pub hp: f32,
    pub odo: f32,
    pub pos: V2,
    pub vel: V2,
    pub face: V2,
    pub goal: V2,
    pub prev: V2,
    pub pface: V2,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Arrow {
    pub pos: V2,
    pub z: f32,
    pub vel: V2,
    pub vz: f32,
    pub dmg: f32,
    pub nation: u8,
}

/// Cargo lying on the ground after a wagon was destroyed.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Drop {
    pub pos: V2,
    pub good: u8,
    pub amt: f32,
    pub days: u8,
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub enum Dest {
    Town(u8),
    Regiment(u16),
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Wagon {
    pub alive: bool,
    pub body: u32,
    pub dest: Dest,
    /// Site this wagon returns to, or NIL when it is a one-way trip.
    pub home: u32,
    pub returning: bool,
    pub good: u8,
    pub amt: f32,
    pub path: Vec<V2>,
    pub at: u16,
    pub born: u32,
    /// Tick when it last passed a waypoint.
    pub moved: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Site {
    pub prov: u8,
    pub kind: SiteKind,
    pub pos: V2,
    pub level: u8,
    pub pile: f32,
    pub workers: Vec<u32>,
    pub wagons_out: u8,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[repr(u8)]
pub enum Building {
    Farm,
    Lumber,
    Mine,
    Smithy,
    Barracks,
    Tower,
    Market,
}
pub const BUILDINGS: [Building; 7] = [
    Building::Farm,
    Building::Lumber,
    Building::Mine,
    Building::Smithy,
    Building::Barracks,
    Building::Tower,
    Building::Market,
];
pub const MAX_LEVEL: u8 = 4;
impl Building {
    /// Gold from the treasury, then wood that must be hauled to the town, then days of work.
    pub fn cost(self, level: u8) -> (f32, f32, f32) {
        let k = 1.0 + level as f32 * 0.6;
        let (g, w, d) = match self {
            Building::Farm => (25.0, 15.0, 20.0),
            Building::Lumber => (25.0, 10.0, 20.0),
            Building::Mine => (40.0, 25.0, 30.0),
            Building::Smithy => (50.0, 30.0, 30.0),
            Building::Barracks => (50.0, 35.0, 30.0),
            Building::Tower => (60.0, 45.0, 40.0),
            Building::Market => (60.0, 30.0, 30.0),
        };
        (g * k, w * k, d)
    }
    pub fn site(self) -> Option<SiteKind> {
        match self {
            Building::Farm => Some(SiteKind::Farm),
            Building::Lumber => Some(SiteKind::Lumber),
            Building::Mine => Some(SiteKind::Mine),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Project {
    pub what: Building,
    pub wood_left: f32,
    pub days_left: f32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Province {
    pub name: String,
    pub owner: u8,
    pub controller: u8,
    pub pos: V2,
    pub pop: f32,
    pub stock: Stock,
    /// Goods on wagons heading here, so that the same need is not served twice.
    pub incoming: Stock,
    pub sites: Vec<u32>,
    pub smithy: u8,
    pub barracks: u8,
    pub tower: u8,
    pub market: u8,
    pub build: Option<Project>,
    pub capture: f32,
    pub capturer: u8,
    pub hungry: bool,
    /// Soldiers still to walk out of the gate: regiment and count.
    pub muster: Vec<(u16, u16)>,
    pub tower_cd: u8,
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub enum Order {
    Hold,
    Move,
    Attack(u16),
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Regiment {
    pub alive: bool,
    pub nation: u8,
    pub kind: Kind,
    pub num: u16,
    pub max: u16,
    pub members: Vec<u32>,
    pub pos: V2,
    pub dir: V2,
    pub want_dir: V2,
    pub order: Order,
    pub path: Vec<V2>,
    pub at: u16,
    pub morale: f32,
    pub supply: f32, // days of food carried
    pub supply_coming: bool,
    pub routing: bool,
    /// Speed limit while marching with slower units.
    pub pace: f32,
    pub engaged: bool,
    pub foe: u16, // nearest hostile regiment, or u16::MAX
    pub kills: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Trait {
    Brave,
    Craven,
    Just,
    Cruel,
    Greedy,
    Generous,
    Ambitious,
    Content,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Person {
    pub name: String,
    pub age: u16,
    pub martial: u8,
    pub steward: u8,
    pub diplomacy: u8,
    pub quirk: Trait,
}

#[derive(Clone, Copy, Default, Debug, Serialize, Deserialize)]
pub struct Rel {
    pub war: bool,
    pub ally: bool,
    pub opinion: i16,
    pub truce_until: u32,
    pub war_since: u32,
    /// Enemy soldiers killed in the current war.
    pub killed: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Deal {
    Alliance,
    WhitePeace,
    /// The proposer keeps the provinces it occupies.
    Demand,
    /// The proposer gives up the provinces the other side occupies.
    Concede,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Offer {
    pub from: u8,
    pub deal: Deal,
    pub expires: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Nation {
    pub name: String,
    pub color: [f32; 3],
    pub alive: bool,
    /// Player name when a person controls it.
    pub human: Option<String>,
    pub capital: u8,
    pub ruler: Person,
    pub heir: Person,
    pub house: String,
    pub stability: f32, // 0..100
    pub tax: u8,        // 0 low, 1 normal, 2 high
    pub tech: [u8; 3],  // arms, farming, trade
    pub focus: u8,
    pub research: f32,
    pub rel: Vec<Rel>,
    pub offers: Vec<Offer>,
    pub raised: u16,
    pub ai_next: u32,
}

/// Orders. The only thing that is ever sent over the network during play.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Cmd {
    /// Issued by the server when a player takes or leaves a nation.
    Control { nation: u8, player: Option<String> },
    Move { regs: Vec<u16>, to: V2, dir: V2 },
    Attack { regs: Vec<u16>, target: u16 },
    Halt { regs: Vec<u16> },
    Disband { reg: u16 },
    Recruit { prov: u8, kind: Kind },
    Build { prov: u8, what: Building },
    Ship { from: u8, to: u8, good: u8, amt: f32 },
    Tax { level: u8 },
    Focus { tech: u8 },
    War { on: u8 },
    BreakAlliance { with: u8 },
    Propose { to: u8, deal: Deal },
    Answer { from: u8, accept: bool },
}

/// Things that just happened, for effects and messages. Not part of the game state.
#[derive(Clone, Debug)]
pub enum Event {
    Death { pos: V2, vel: V2, face: V2, kind: Kind, nation: u8 },
    Clash { pos: V2 },
    /// `to` is a nation, or NONE for everyone.
    News { to: u8, pos: Option<V2>, text: String, big: bool },
}

#[derive(Serialize, Deserialize)]
pub struct Sim {
    pub seed: u32,
    pub n_nations: u8,
    pub tick: u32,
    pub rng: Rng,
    pub bodies: Vec<Body>,
    pub free: Vec<u32>,
    pub arrows: Vec<Arrow>,
    pub drops: Vec<Drop>,
    pub wagons: Vec<Wagon>,
    pub sites: Vec<Site>,
    pub provs: Vec<Province>,
    pub regs: Vec<Regiment>,
    pub nations: Vec<Nation>,
    #[serde(skip)]
    pub map: Option<std::sync::Arc<crate::map::Map>>,
    #[serde(skip)]
    pub events: Vec<Event>,
    #[serde(skip)]
    pub grid: crate::phys::Grid,
}

impl Sim {
    /// A copy for the interface and the renderer to read while the simulation runs on.
    pub fn view(&self) -> Sim {
        Sim {
            seed: self.seed,
            n_nations: self.n_nations,
            tick: self.tick,
            rng: self.rng.clone(),
            bodies: self.bodies.clone(),
            free: vec![],
            arrows: self.arrows.clone(),
            drops: self.drops.clone(),
            wagons: self.wagons.clone(),
            sites: self.sites.clone(),
            provs: self.provs.clone(),
            regs: self.regs.clone(),
            nations: self.nations.clone(),
            map: self.map.clone(),
            events: vec![],
            grid: Default::default(),
        }
    }
    pub fn map(&self) -> std::sync::Arc<crate::map::Map> {
        self.map.clone().expect("map is always attached")
    }
    pub fn at_war(&self, a: u8, b: u8) -> bool {
        a != b && a != NONE && b != NONE && self.nations[a as usize].rel[b as usize].war
    }
    pub fn news(&mut self, to: u8, pos: Option<V2>, big: bool, text: String) {
        self.events.push(Event::News { to, pos, text, big });
    }
    pub fn spawn(&mut self, kind: Kind, nation: u8, group: u32, pos: V2) -> u32 {
        let b = Body {
            alive: true,
            kind,
            nation,
            state: 0,
            cd: 0,
            carry: 0,
            timer: 0,
            group,
            target: NIL,
            hp: kind.stats().hp,
            odo: 0.0,
            pos,
            vel: V2::default(),
            face: v2(0.0, 1.0),
            goal: pos,
            prev: pos,
            pface: v2(0.0, 1.0),
        };
        if let Some(i) = self.free.pop() {
            self.bodies[i as usize] = b;
            i
        } else {
            self.bodies.push(b);
            self.bodies.len() as u32 - 1
        }
    }
    pub fn treasury(&self, n: u8) -> f32 {
        let p = &self.provs[self.nations[n as usize].capital as usize];
        if p.controller == n {
            p.stock[GOLD]
        } else {
            0.0
        }
    }
    pub fn soldiers(&self, n: u8) -> usize {
        self.regs.iter().filter(|r| r.alive && r.nation == n).map(|r| r.members.len()).sum()
    }
}
