use crate::*;
use sim::state::Event;
use sim::Sim;
use std::net::{Shutdown, TcpStream, ToSocketAddrs};
use std::sync::mpsc::{channel, TryRecvError};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

/// What the game window reads. The simulation runs on its own thread and only takes this lock to swap.
#[derive(Default)]
pub struct Shared {
    pub world: Option<Arc<Sim>>,
    /// When `world` was published, and the time one tick lasts at this speed.
    pub at: Option<Instant>,
    pub events: Vec<Event>,
    pub chat: Vec<(String, String)>,
    pub players: Vec<Player>,
    pub me: u32,
    pub speed: u8,
    pub error: Option<String>,
    /// Milliseconds the last tick took to simulate.
    pub cost: f32,
    /// Counts fresh starts, so that the view can rebuild the map.
    pub epoch: u32,
}

pub struct Client {
    sock: TcpStream,
    /// Shared with the simulation thread, so that two messages can never be mixed up on the wire.
    out: Arc<Mutex<TcpStream>>,
    pub shared: Arc<Mutex<Shared>>,
}
impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.sock.shutdown(Shutdown::Both);
    }
}

impl Client {
    pub fn connect(addr: &str, name: &str) -> io::Result<Client> {
        let addr = if addr.contains(':') { addr.to_string() } else { format!("{addr}:{PORT}") };
        let mut last = io::Error::new(io::ErrorKind::NotFound, "address not found");
        for a in addr.to_socket_addrs()? {
            match TcpStream::connect_timeout(&a, Duration::from_secs(5)) {
                Ok(s) => return Self::with(s, name),
                Err(e) => last = e,
            }
        }
        Err(last)
    }
    fn with(mut sock: TcpStream, name: &str) -> io::Result<Client> {
        sock.set_nodelay(true)?;
        write_all(&mut sock, &encode(&ToServer::Hello { protocol: PROTOCOL, name: name.into() }))?;
        let shared = Arc::new(Mutex::new(Shared::default()));
        let out = Arc::new(Mutex::new(sock.try_clone()?));
        let (s2, c2, o2) = (shared.clone(), sock.try_clone()?, out.clone());
        thread::spawn(move || {
            let r = simulate(c2, &o2, &s2);
            let mut s = s2.lock().unwrap();
            if s.error.is_none() {
                s.error = Some(match r {
                    Err(e) if e.kind() == io::ErrorKind::InvalidData => format!("Bad data from the server: {e}"),
                    _ => "Connection to the game was lost".into(),
                });
            }
        });
        Ok(Client { sock, out, shared })
    }
    pub fn send(&self, m: &ToServer) {
        let _ = write_all(&mut self.out.lock().unwrap(), &encode(m));
    }
}

fn simulate(mut sock: TcpStream, out: &Mutex<TcpStream>, shared: &Mutex<Shared>) -> io::Result<()> {
    let send = |m: &ToServer| write_all(&mut out.lock().unwrap(), &encode(m));
    // Reading has its own thread, so that this one can see whether more ticks are waiting.
    let (tx, rx) = channel();
    thread::spawn(move || loop {
        let m = read_msg::<ToClient>(&mut sock, MAX_FRAME);
        let end = m.is_err();
        if tx.send(m).is_err() || end {
            return;
        }
    });
    let mut sim: Option<Sim> = None;
    let mut shown = Instant::now() - Duration::from_secs(1);
    let mut epoch = 0;
    let mut next = None;
    let mut events: Vec<Event> = vec![];
    loop {
        let m = match next.take() {
            Some(m) => m,
            None => rx.recv().map_err(|_| io::Error::from(io::ErrorKind::UnexpectedEof))?,
        };
        match m? {
            ToClient::Refused(why) => {
                shared.lock().unwrap().error = Some(why);
                return Ok(());
            }
            ToClient::Begin { id, epoch: e, start } => {
                epoch = e;
                let s = match start {
                    Start::New { seed, nations } => Sim::new(seed, nations),
                    Start::Load(b) => Sim::load(&b)
                        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "snapshot cannot be read"))?,
                };
                let mut sh = shared.lock().unwrap();
                sh.me = id;
                sh.epoch += 1;
                sh.world = Some(Arc::new(s.view()));
                sh.at = Some(Instant::now());
                sim = Some(s);
            }
            ToClient::Tick(step) => {
                let Some(s) = &mut sim else { continue };
                let t = Instant::now();
                if step.advance {
                    s.step(&step.orders);
                } else {
                    s.events.clear();
                    for (n, c) in step.orders {
                        s.apply(n, c);
                    }
                }
                events.append(&mut s.events);
                let cost = t.elapsed().as_secs_f32() * 1000.0;
                if step.advance && s.tick % REPORT == 0 {
                    send(&ToServer::Report { epoch, tick: s.tick, sum: s.checksum() })?;
                }
                // When catching up, skip views that nobody could see anyway.
                match rx.try_recv() {
                    Ok(m) => next = Some(m),
                    Err(TryRecvError::Empty | TryRecvError::Disconnected) => {}
                }
                if next.is_none() || shown.elapsed() > Duration::from_millis(30) {
                    shown = Instant::now();
                    let v = Arc::new(s.view());
                    let mut sh = shared.lock().unwrap();
                    sh.world = Some(v);
                    sh.at = Some(shown);
                    sh.cost = cost;
                    sh.events.append(&mut events);
                    let n = sh.events.len();
                    if n > 20_000 {
                        sh.events.drain(..n - 20_000);
                    }
                }
            }
            ToClient::AskSnapshot(ask) => {
                if let Some(s) = &sim {
                    send(&ToServer::Snapshot { ask, bytes: s.save() })?;
                }
            }
            ToClient::Speed(v) => shared.lock().unwrap().speed = v,
            ToClient::Players(p) => shared.lock().unwrap().players = p,
            ToClient::Chat { from, text } => shared.lock().unwrap().chat.push((from, text)),
        }
    }
}
