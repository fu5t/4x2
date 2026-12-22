use net::client::Client;
use net::server::Server;
use net::*;
use sim::math::v2;
use sim::state::*;
use std::net::TcpStream;
use std::time::{Duration, Instant};

fn wait(what: &str, secs: u64, mut f: impl FnMut() -> bool) {
    let t = Instant::now();
    while !f() {
        assert!(t.elapsed() < Duration::from_secs(secs), "timed out: {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}
fn tick(c: &Client) -> u32 {
    c.shared.lock().unwrap().world.as_ref().map_or(0, |w| w.tick)
}
fn trouble(c: &Client) -> Vec<String> {
    let s = c.shared.lock().unwrap();
    let bad = s.chat.iter().filter(|(f, t)| f.is_empty() && t.contains("out of step")).map(|c| c.1.clone());
    bad.chain(s.error.clone()).collect()
}
/// Pause and compare the worlds bit for bit.
fn compare(cs: &[&Client]) {
    cs[0].send(&ToServer::Speed(0));
    std::thread::sleep(Duration::from_millis(600));
    let top = cs.iter().map(|c| tick(c)).max().unwrap();
    wait("everyone at the same tick", 20, || cs.iter().all(|c| tick(c) == top));
    let sums: Vec<u64> = cs.iter().map(|c| c.shared.lock().unwrap().world.as_ref().unwrap().checksum()).collect();
    assert!(sums.iter().all(|s| *s == sums[0]), "{sums:?}");
}

#[test]
fn players_join_late_give_orders_and_leave() {
    let srv = Server::start(0, Start::New { seed: 11, nations: 6 }, 0).unwrap();
    let at = format!("127.0.0.1:{}", srv.port);
    let a = Client::connect(&at, "Ann").unwrap();
    wait("first world", 20, || a.shared.lock().unwrap().world.is_some());
    a.send(&ToServer::Claim(Some(0)));
    a.send(&ToServer::Speed(8));
    wait("time passes", 20, || tick(&a) > 150);

    let b = Client::connect(&at, "Bob").unwrap();
    wait("second world", 20, || tick(&b) > 150);
    b.send(&ToServer::Claim(Some(0))); // taken
    b.send(&ToServer::Claim(Some(1)));
    b.send(&ToServer::Order(Cmd::War { on: 0 }));
    let world = b.shared.lock().unwrap().world.clone().unwrap();
    let regs: Vec<u16> = (0..world.regs.len() as u16).filter(|r| world.regs[*r as usize].nation == 1).collect();
    let to = world.provs[world.nations[0].capital as usize].pos;
    b.send(&ToServer::Order(Cmd::Move { regs, to, dir: v2(0.3, 0.7) }));
    wait("war", 20, || a.shared.lock().unwrap().world.as_ref().unwrap().at_war(0, 1));

    let t = tick(&a);
    let c = Client::connect(&at, "Cid").unwrap();
    wait("third world", 20, || tick(&c) > t + 200);
    compare(&[&a, &b, &c]);
    // Orders given while paused take effect at once.
    a.send(&ToServer::Order(Cmd::Tax { level: 2 }));
    wait("paused order", 5, || b.shared.lock().unwrap().world.as_ref().unwrap().nations[0].tax == 2);

    drop(a); // the host's own view leaves; the others play on
    b.send(&ToServer::Speed(8));
    let t = tick(&b);
    wait("nation handed back", 20, || {
        tick(&c) > t + 100 && c.shared.lock().unwrap().world.as_ref().unwrap().nations[0].human.is_none()
    });
    compare(&[&b, &c]);
    assert_eq!(trouble(&b), Vec::<String>::new());
    assert_eq!(trouble(&c), Vec::<String>::new());
}

#[test]
fn a_drifted_player_is_reloaded() {
    let srv = Server::start(0, Start::New { seed: 12, nations: 4 }, 0).unwrap();
    let at = format!("127.0.0.1:{}", srv.port);
    let a = Client::connect(&at, "Ann").unwrap();
    wait("first world", 20, || a.shared.lock().unwrap().world.is_some());
    let mut raw = TcpStream::connect(&at).unwrap();
    write_all(&mut raw, &encode(&ToServer::Hello { protocol: PROTOCOL, name: "Eve".into() })).unwrap();
    let mut begins = 0;
    let mut ticks = 0;
    a.send(&ToServer::Speed(4));
    while begins < 2 {
        match read_msg::<ToClient>(&mut raw, MAX_FRAME).unwrap() {
            ToClient::Begin { epoch, .. } => {
                begins += 1;
                if begins == 1 {
                    wait("ann reports", 10, || tick(&a) > 25);
                    let bad = ToServer::Report { epoch, tick: 20, sum: 1 };
                    write_all(&mut raw, &encode(&bad)).unwrap();
                }
            }
            ToClient::Tick(_) => ticks += 1,
            _ => {}
        }
        assert!(ticks < 5000, "never reloaded");
    }
}

#[test]
fn wrong_version_and_noise_are_refused() {
    let srv = Server::start(0, Start::New { seed: 12, nations: 4 }, 0).unwrap();
    let at = format!("127.0.0.1:{}", srv.port);
    let mut raw = TcpStream::connect(&at).unwrap();
    write_all(&mut raw, &encode(&ToServer::Hello { protocol: 999, name: "Old".into() })).unwrap();
    assert!(matches!(read_msg::<ToClient>(&mut raw, 1024).unwrap(), ToClient::Refused(_)));
    let mut raw = TcpStream::connect(&at).unwrap();
    write_all(&mut raw, &[255; 64]).unwrap();
    assert!(read_msg::<ToClient>(&mut raw, 1024).is_err());
}

#[test]
fn a_loaded_game_frees_the_nations_of_its_save() {
    let mut s = sim::Sim::new(11, 6);
    s.nations[0].human = Some("Ann".into());
    let srv = Server::start(0, Start::Load(s.save()), 0).unwrap();
    let a = Client::connect(&format!("127.0.0.1:{}", srv.port), "Ann").unwrap();
    let human = |a: &Client| a.shared.lock().unwrap().world.as_ref().map(|w| w.nations[0].human.clone());
    wait("nation freed", 20, || human(&a) == Some(None));
    a.send(&ToServer::Claim(Some(0)));
    wait("claimed again", 20, || human(&a) == Some(Some("Ann".into())));
}
