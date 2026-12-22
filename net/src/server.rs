use crate::*;
use sim::Sim;
use std::collections::BTreeMap;
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

enum In {
    Joined { id: u32, name: String, sock: TcpStream },
    Msg(u32, ToServer),
    Left(u32),
}

struct Peer {
    name: String,
    nation: Option<u8>,
    out: Sender<Arc<Vec<u8>>>,
    sock: TcpStream,
    /// Receives ticks. False while waiting for a snapshot.
    live: bool,
    acked: u32,
    /// Which `Begin` it is playing from, so that reports from an abandoned state are ignored.
    epoch: u32,
    since: Instant,
}

pub struct Server {
    pub port: u16,
    stop: Arc<AtomicBool>,
}
impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        // Wake the listener so that it can see the flag.
        let _ = TcpStream::connect(("127.0.0.1", self.port));
    }
}

impl Server {
    /// Start in the background. Port 0 picks a free one. `tick` is the date of a loaded game, or 0.
    pub fn start(port: u16, start: Start, tick: u32) -> io::Result<Server> {
        let l = TcpListener::bind(("0.0.0.0", port))?;
        let port = l.local_addr()?.port();
        let stop = Arc::new(AtomicBool::new(false));
        let (tx, rx) = channel();
        let s2 = stop.clone();
        thread::spawn(move || {
            let mut next = 0;
            for c in l.incoming() {
                if s2.load(Ordering::Relaxed) {
                    break;
                }
                let Ok(c) = c else {
                    thread::sleep(Duration::from_millis(50));
                    continue;
                };
                next += 1;
                let (id, tx) = (next, tx.clone());
                thread::spawn(move || greet(id, c, tx));
            }
        });
        let s3 = stop.clone();
        thread::spawn(move || Game::new(start, tick).run(rx, s3));
        Ok(Server { port, stop })
    }
}

fn greet(id: u32, mut c: TcpStream, tx: Sender<In>) {
    let _ = c.set_nodelay(true);
    let _ = c.set_read_timeout(Some(Duration::from_secs(5)));
    // Strangers may only send a short greeting.
    let name = match read_msg::<ToServer>(&mut c, 1024) {
        Ok(ToServer::Hello { protocol: PROTOCOL, name }) => name,
        Ok(ToServer::Hello { .. }) => {
            let m = ToClient::Refused("This game is a different version. Both players need the same build.".into());
            let _ = write_all(&mut c, &encode(&m));
            return;
        }
        _ => return,
    };
    let _ = c.set_read_timeout(None);
    let name: String = name.chars().filter(|c| !c.is_control()).take(24).collect();
    let name = if name.trim().is_empty() { format!("Player {id}") } else { name };
    let Ok(sock) = c.try_clone() else { return };
    if tx.send(In::Joined { id, name, sock }).is_err() {
        return;
    }
    while let Ok(m) = read_msg::<ToServer>(&mut c, MAX_FRAME) {
        if tx.send(In::Msg(id, m)).is_err() {
            return;
        }
    }
    let _ = tx.send(In::Left(id));
}

struct Game {
    peers: BTreeMap<u32, Peer>,
    /// State to start a newcomer from, plus every tick since.
    base: Start,
    log: Vec<Step>,
    tick: u32,
    epochs: u32,
    orders: Vec<(u8, Cmd)>,
    speed: u8,
    /// An outstanding snapshot request: number, who was asked, log length it covers, when.
    asked: Option<(u32, u32, usize, Instant)>,
    asks: u32,
    sums: BTreeMap<u32, u64>,
}

impl Game {
    fn new(start: Start, tick: u32) -> Self {
        // A save remembers who played. Nobody is connected yet, so free those nations.
        let mut orders = vec![];
        if let Start::Load(s) = &start {
            for (i, n) in Sim::load(s).iter().flat_map(|s| s.nations.iter().enumerate()) {
                if n.human.is_some() {
                    orders.push((i as u8, Cmd::Control { nation: i as u8, player: None }));
                }
            }
        }
        Game {
            peers: BTreeMap::new(),
            base: start,
            tick,
            log: vec![],
            epochs: 0,
            orders,
            speed: 0,
            asked: None,
            asks: 0,
            sums: BTreeMap::new(),
        }
    }

    fn run(mut self, rx: Receiver<In>, stop: Arc<AtomicBool>) {
        let mut due = Instant::now();
        while !stop.load(Ordering::Relaxed) {
            let wait = due.saturating_duration_since(Instant::now()).min(Duration::from_millis(100));
            match rx.recv_timeout(wait) {
                Ok(m) => self.handle(m),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
            self.serve_waiting();
            if Instant::now() < due {
                continue;
            }
            let speed = self.speed.max(1) as u64;
            due = (due + Duration::from_micros(100_000 / speed)).max(Instant::now() - Duration::from_millis(100));
            // Wait for the slowest player, so that nobody falls behind for good.
            let slack = 15 + 10 * speed as u32;
            let live: Vec<u32> = self.peers.values().filter(|p| p.live).map(|p| p.acked).collect();
            let behind = live.iter().any(|a| self.tick > a + slack);
            if live.is_empty() || behind {
                continue;
            }
            if self.speed > 0 {
                self.advance(true);
            } else if !self.orders.is_empty() {
                self.advance(false);
            }
        }
        for p in self.peers.values() {
            let _ = p.sock.shutdown(Shutdown::Both);
        }
    }

    fn advance(&mut self, advance: bool) {
        let step = Step { orders: std::mem::take(&mut self.orders), advance };
        self.cast(&ToClient::Tick(step.clone()), true);
        self.log.push(step);
        self.tick += advance as u32;
        // A fresh base now and then keeps the log short, so joining stays quick.
        if self.log.len() > 3000 && self.asked.is_none() {
            self.ask();
        }
        let old = self.tick.saturating_sub(2000);
        self.sums = self.sums.split_off(&old);
    }

    fn cast(&self, m: &ToClient, live_only: bool) {
        let b = Arc::new(encode(m));
        for p in self.peers.values().filter(|p| p.live || !live_only) {
            let _ = p.out.send(b.clone());
        }
    }
    fn send(&self, id: u32, m: &ToClient) {
        if let Some(p) = self.peers.get(&id) {
            let _ = p.out.send(Arc::new(encode(m)));
        }
    }
    fn ask(&mut self) {
        // The longest-connected player who is in step is the reference.
        if let Some((id, _)) = self.peers.iter().find(|(_, p)| p.live) {
            let id = *id;
            self.asks += 1;
            self.asked = Some((self.asks, id, self.log.len(), Instant::now()));
            self.send(id, &ToClient::AskSnapshot(self.asks));
        }
    }

    fn serve_waiting(&mut self) {
        let waiting: Vec<u32> = self.peers.iter().filter(|(_, p)| !p.live).map(|(i, _)| *i).collect();
        if waiting.is_empty() {
            return;
        }
        let any_live = self.peers.values().any(|p| p.live);
        if let Some((_, from, _, at)) = self.asked {
            let gone = !self.peers.get(&from).is_some_and(|p| p.live);
            if !gone && at.elapsed() < Duration::from_secs(20) {
                return;
            }
            self.asked = None;
        } else if any_live && self.peers.values().filter(|p| !p.live).any(|p| p.since.elapsed() < Duration::from_secs(20))
            && !self.log.is_empty()
        {
            self.ask();
            return;
        }
        for id in waiting {
            self.begin(id);
        }
    }

    fn begin(&mut self, id: u32) {
        self.epochs += 1;
        let epoch = self.epochs;
        self.send(id, &ToClient::Begin { id, epoch, start: self.base.clone() });
        self.send(id, &ToClient::Speed(self.speed));
        for t in &self.log {
            self.send(id, &ToClient::Tick(t.clone()));
        }
        let t = self.tick;
        if let Some(p) = self.peers.get_mut(&id) {
            p.live = true;
            p.epoch = epoch;
            p.acked = t; // gives a newcomer time to load; the next report corrects it
        }
        self.players();
    }
    fn players(&self) {
        let l = self.peers.iter().map(|(i, p)| Player { id: *i, name: p.name.clone(), nation: p.nation }).collect();
        self.cast(&ToClient::Players(l), false);
    }

    fn handle(&mut self, m: In) {
        match m {
            In::Joined { id, name, sock } => {
                let (out, rx) = channel::<Arc<Vec<u8>>>();
                let Ok(mut w) = sock.try_clone() else { return };
                thread::spawn(move || {
                    for b in rx {
                        if write_all(&mut w, &b).is_err() {
                            break;
                        }
                    }
                    let _ = w.shutdown(Shutdown::Both);
                });
                let text = format!("{name} joined");
                self.peers.insert(id, Peer { name, nation: None, out, sock, live: false, acked: 0, epoch: 0, since: Instant::now() });
                self.cast(&ToClient::Chat { from: String::new(), text }, false);
            }
            In::Left(id) => {
                if let Some(p) = self.peers.remove(&id) {
                    if let Some(n) = p.nation {
                        self.orders.push((n, Cmd::Control { nation: n, player: None }));
                    }
                    let text = format!("{} left", p.name);
                    self.cast(&ToClient::Chat { from: String::new(), text }, false);
                    self.players();
                }
            }
            In::Msg(id, m) => self.message(id, m),
        }
    }

    fn message(&mut self, id: u32, m: ToServer) {
        let Some(p) = self.peers.get_mut(&id) else { return };
        match m {
            ToServer::Hello { .. } => {}
            ToServer::Claim(n) => {
                if n.is_some() && self.peers.values().any(|p| p.nation == n) {
                    return;
                }
                let p = self.peers.get_mut(&id).expect("checked above");
                if let Some(old) = p.nation.take() {
                    self.orders.push((old, Cmd::Control { nation: old, player: None }));
                }
                if let Some(n) = n.filter(|n| *n < 64) {
                    p.nation = Some(n);
                    self.orders.push((n, Cmd::Control { nation: n, player: Some(p.name.clone()) }));
                }
                self.players();
            }
            // The nation comes from the connection, so nobody can give orders for someone else.
            ToServer::Order(c) => {
                if let Some(n) = p.nation {
                    if !matches!(c, Cmd::Control { .. }) && self.orders.len() < 4096 {
                        self.orders.push((n, c));
                    }
                }
            }
            ToServer::Report { epoch, tick, sum } => {
                if !p.live || epoch != p.epoch {
                    return;
                }
                p.acked = tick;
                let reference = *self.sums.entry(tick).or_insert(sum);
                if reference != sum {
                    // Someone drifted. Everyone but the longest-connected player reloads from that player.
                    let name = p.name.clone();
                    self.sums.clear();
                    let first = self.peers.iter().find(|(_, p)| p.live).map(|(i, _)| *i);
                    for (i, p) in self.peers.iter_mut() {
                        if Some(*i) != first {
                            p.live = false;
                            p.since = Instant::now();
                        }
                    }
                    let text = format!("{name} went out of step at tick {tick}. Reloading.");
                    self.cast(&ToClient::Chat { from: String::new(), text }, false);
                }
            }
            ToServer::Speed(s) => {
                if SPEEDS.contains(&s) && s != self.speed {
                    self.speed = s;
                    self.cast(&ToClient::Speed(s), false);
                }
            }
            ToServer::Snapshot { ask, bytes } => {
                if let Some((n, from, at, _)) = self.asked {
                    if n == ask && from == id {
                        self.log.drain(..at);
                        self.base = Start::Load(bytes);
                        self.asked = None;
                        let waiting: Vec<u32> =
                            self.peers.iter().filter(|(_, p)| !p.live).map(|(i, _)| *i).collect();
                        for w in waiting {
                            self.begin(w);
                        }
                    }
                }
            }
            ToServer::Chat(t) => {
                let text: String = t.chars().filter(|c| !c.is_control()).take(300).collect();
                let from = p.name.clone();
                self.cast(&ToClient::Chat { from, text }, false);
            }
        }
    }
}
