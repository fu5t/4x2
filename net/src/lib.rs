//! Lockstep multiplayer. The server never simulates: it puts orders into numbered ticks and sends the
//! same stream to everyone. Every PC runs the same simulation, and checksums prove that they agree.
//! A late joiner gets a snapshot from a player who is in step, then the ticks since.
pub mod client;
pub mod server;

use serde::{de::DeserializeOwned, Deserialize, Serialize};
use sim::state::Cmd;
use std::io::{self, Read, Write};
use std::net::TcpStream;

pub const PORT: u16 = 4420;
/// Bump on any change to the simulation or the messages: versions must match exactly to stay in step.
pub const PROTOCOL: u32 = 3;
/// Ticks between checksums, which also tell the server how far each player has got.
pub const REPORT: u32 = 10;
pub const MAX_FRAME: usize = 64 << 20;
pub const SPEEDS: [u8; 5] = [0, 1, 2, 4, 8];

#[derive(Serialize, Deserialize, Clone, Debug)]
pub enum Start {
    New { seed: u32, nations: u8 },
    Load(Vec<u8>),
}
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Player {
    pub id: u32,
    pub name: String,
    pub nation: Option<u8>,
}
/// Orders to carry out. While the game is paused they are applied without time passing.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Step {
    pub orders: Vec<(u8, Cmd)>,
    pub advance: bool,
}
#[derive(Serialize, Deserialize, Clone, Debug)]
pub enum ToServer {
    Hello { protocol: u32, name: String },
    Claim(Option<u8>),
    Order(Cmd),
    Report { epoch: u32, tick: u32, sum: u64 },
    Speed(u8),
    Snapshot { ask: u32, bytes: Vec<u8> },
    Chat(String),
}
#[derive(Serialize, Deserialize, Clone, Debug)]
pub enum ToClient {
    Refused(String),
    /// Begin, or begin again after a desync, from this state.
    Begin { id: u32, epoch: u32, start: Start },
    Tick(Step),
    Speed(u8),
    Players(Vec<Player>),
    AskSnapshot(u32),
    Chat { from: String, text: String },
}

pub fn encode<T: Serialize>(m: &T) -> Vec<u8> {
    let body = postcard::to_stdvec(m).expect("messages are always serialisable");
    let mut out = (body.len() as u32).to_le_bytes().to_vec();
    out.extend(body);
    out
}
pub fn read_msg<T: DeserializeOwned>(s: &mut TcpStream, max: usize) -> io::Result<T> {
    let mut len = [0; 4];
    s.read_exact(&mut len)?;
    let len = u32::from_le_bytes(len) as usize;
    if len > max {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "message too large"));
    }
    let mut buf = vec![0; len];
    s.read_exact(&mut buf)?;
    postcard::from_bytes(&buf).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}
pub fn write_all(s: &mut TcpStream, bytes: &[u8]) -> io::Result<()> {
    s.write_all(bytes)
}
