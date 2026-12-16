//! The server over real sockets on this computer.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};

use busmanager_proto::*;
use busmanager_server::world::SimBackend;
use busmanager_server::{Config, NoWorld, Room, Server};
use busmanager_sim::linecmd::test_map;
use busmanager_sim::session::GameMode;

/// Test passwords are made at run time (and an open server has none), so no secret is written in the code.
fn no_password() -> String {
    String::new()
}

fn secret(tag: &str) -> String {
    format!("{tag}-{}", std::process::id())
}

struct Client {
    stream: TcpStream,
    dec: Decoder,
}

impl Client {
    fn connect(server: &Server) -> Client {
        let stream = TcpStream::connect(server.addr).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_millis(200)))
            .unwrap();
        Client {
            stream,
            dec: Decoder::default(),
        }
    }

    fn send(&mut self, m: &ClientMsg) {
        self.stream.write_all(&encode(m).unwrap()).unwrap();
    }

    fn hello(&mut self, name: &str, pw: &str) {
        self.send(&ClientMsg::Hello {
            protocol: PROTOCOL_VERSION,
            name: name.into(),
            password: pw.into(),
            game_version: "test".into(),
        });
    }

    /// The next message, or `None` when the connection closed or nothing came in `secs`.
    fn next(&mut self, secs: u64) -> Option<ServerMsg> {
        let end = Instant::now() + Duration::from_secs(secs);
        let mut buf = [0u8; 4096];
        while Instant::now() < end {
            if let Ok(Some(m)) = self.dec.next_msg::<ServerMsg>() {
                return Some(m);
            }
            match self.stream.read(&mut buf) {
                Ok(0) => return None,
                Ok(n) => self.dec.push(&buf[..n]),
                Err(e)
                    if matches!(
                        e.kind(),
                        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                    ) => {}
                Err(_) => return None,
            }
        }
        None
    }

    /// Skip messages until `want` says yes.
    fn until(&mut self, secs: u64, want: impl Fn(&ServerMsg) -> bool) -> Option<ServerMsg> {
        let end = Instant::now() + Duration::from_secs(secs);
        while Instant::now() < end {
            match self.next(1) {
                Some(m) if want(&m) => return Some(m),
                Some(_) => {}
                None => {
                    if self.closed() {
                        return None;
                    }
                }
            }
        }
        None
    }

    fn closed(&mut self) -> bool {
        let mut b = [0u8; 1];
        matches!(self.stream.read(&mut b), Ok(0) | Err(_))
            && self.dec.next_msg::<ServerMsg>().ok().flatten().is_none()
    }

    fn join(server: &Server, name: &str) -> Client {
        let mut c = Client::connect(server);
        c.hello(name, &no_password());
        let w = c.next(3).expect("welcome");
        assert!(matches!(w, ServerMsg::Welcome { .. }), "{w:?}");
        c
    }
}

fn server(password: &str, max: usize) -> Server {
    let room = Room::new(
        Config {
            bind: "127.0.0.1".into(),
            port: 0,
            password: password.into(),
            max_players: max,
            name: "test".into(),
            ..Config::default()
        },
        Box::new(NoWorld),
    );
    Server::start(room).unwrap()
}

#[test]
fn join_chat_and_leave() {
    let s = server(&no_password(), 4);
    let mut a = Client::join(&s, "Adam");
    assert_eq!(a.next(2), Some(ServerMsg::Owner(1)));
    assert!(matches!(a.next(2), Some(ServerMsg::Locks(_))));
    assert_eq!(
        a.next(2),
        Some(ServerMsg::Clock {
            paused: false,
            speed: 1
        })
    );
    let mut b = Client::join(&s, "Eve");
    assert_eq!(
        a.until(3, |m| matches!(m, ServerMsg::PlayerJoined(..))),
        Some(ServerMsg::PlayerJoined(2, "Eve".into()))
    );
    b.send(&ClientMsg::Chat("hello Adam".into()));
    let want = ServerMsg::Chat {
        from: 2,
        text: "hello Adam".into(),
    };
    assert_eq!(
        a.until(3, |m| matches!(m, ServerMsg::Chat { .. })),
        Some(want.clone())
    );
    assert_eq!(
        b.until(3, |m| matches!(m, ServerMsg::Chat { .. })),
        Some(want)
    );
    // Eve vanishes without saying goodbye.
    drop(b);
    assert_eq!(
        a.until(3, |m| matches!(m, ServerMsg::PlayerLeft(_))),
        Some(ServerMsg::PlayerLeft(2))
    );
    a.send(&ClientMsg::Ping(42));
    assert_eq!(
        a.until(3, |m| matches!(m, ServerMsg::Pong(_))),
        Some(ServerMsg::Pong(42))
    );
    s.stop();
}

#[test]
fn refusals_close_the_connection() {
    let s = server(&secret("right"), 1);
    let mut c = Client::connect(&s);
    c.hello("Adam", "wrong");
    assert_eq!(c.next(3), Some(ServerMsg::Reject(Reject::WrongPassword)));
    assert_eq!(c.next(3), None);
    assert!(c.closed());

    let mut a = Client::connect(&s);
    a.hello("Adam", &secret("right"));
    assert!(matches!(a.next(3), Some(ServerMsg::Welcome { .. })));
    let mut full = Client::connect(&s);
    full.hello("Eve", &secret("right"));
    assert_eq!(full.next(3), Some(ServerMsg::Reject(Reject::Full)));

    let mut old = Client::connect(&s);
    old.send(&ClientMsg::Hello {
        protocol: 999,
        name: "Old".into(),
        password: secret("right"),
        game_version: "0".into(),
    });
    assert_eq!(
        old.next(3),
        Some(ServerMsg::Reject(Reject::Protocol(PROTOCOL_VERSION, 999)))
    );
    s.stop();
}

#[test]
fn shared_clock_reaches_everybody() {
    let s = server(&no_password(), 4);
    let mut a = Client::join(&s, "A");
    let mut b = Client::join(&s, "B");
    b.send(&ClientMsg::Command(Command::SetPaused(true)));
    let want = ServerMsg::Applied {
        by: 2,
        command: Command::SetPaused(true),
    };
    for c in [&mut a, &mut b] {
        assert_eq!(
            c.until(3, |m| matches!(m, ServerMsg::Applied { .. })),
            Some(want.clone())
        );
    }
    // A game command with no world loaded is refused, to the sender only.
    a.send(&ClientMsg::Command(Command::SellBus(1)));
    assert!(matches!(
        a.until(3, |m| matches!(m, ServerMsg::Denied { .. })),
        Some(ServerMsg::Denied { .. })
    ));
    s.stop();
}

#[test]
fn owner_kicks_and_locks() {
    let s = server(&no_password(), 4);
    let mut a = Client::join(&s, "A");
    let mut b = Client::join(&s, "B");
    b.send(&ClientMsg::Admin(Admin::Kick(1)));
    assert!(matches!(
        b.until(3, |m| matches!(m, ServerMsg::Denied { .. })),
        Some(ServerMsg::Denied { .. })
    ));
    a.send(&ClientMsg::Admin(Admin::LockSelling(true)));
    assert_eq!(
        b.until(3, |m| matches!(m, ServerMsg::Locks(_))),
        Some(ServerMsg::Locks(Locks { selling: true }))
    );
    a.send(&ClientMsg::Admin(Admin::Kick(2)));
    assert_eq!(
        b.until(3, |m| matches!(m, ServerMsg::Reject(_))),
        Some(ServerMsg::Reject(Reject::Kicked))
    );
    assert!(b.closed() || b.next(2).is_none());
    assert_eq!(
        a.until(3, |m| matches!(m, ServerMsg::PlayerLeft(_))),
        Some(ServerMsg::PlayerLeft(2))
    );
    s.stop();
}

#[test]
fn garbage_and_oversized_frames_only_cost_that_connection() {
    let s = server(&no_password(), 4);
    let mut good = Client::join(&s, "Good");

    let mut bad = Client::connect(&s);
    bad.stream.write_all(&[0xff; 64]).unwrap();
    assert!(bad.until(3, |_| true).is_none());

    // Length prefix claiming 4 GiB.
    let mut huge = Client::connect(&s);
    huge.stream.write_all(&u32::MAX.to_le_bytes()).unwrap();
    assert!(huge.until(3, |_| true).is_none());

    // A valid frame that is not a Hello cannot start a session.
    let mut rude = Client::connect(&s);
    rude.send(&ClientMsg::Chat("hi".into()));
    assert!(matches!(rude.next(3), Some(ServerMsg::Reject(_))));
    assert!(rude.until(3, |_| true).is_none());

    good.send(&ClientMsg::Ping(1));
    assert_eq!(
        good.until(3, |m| matches!(m, ServerMsg::Pong(_))),
        Some(ServerMsg::Pong(1))
    );
    s.stop();
}

#[test]
fn flooding_is_refused() {
    let s = server(&no_password(), 4);
    let mut a = Client::join(&s, "A");
    let frame = encode(&ClientMsg::Ping(0)).unwrap();
    let mut all = Vec::new();
    for _ in 0..200 {
        all.extend_from_slice(&frame);
    }
    a.stream.write_all(&all).unwrap();
    assert!(a
        .until(5, |m| matches!(m, ServerMsg::Denied { .. }))
        .is_some());
    // After the burst has passed the player is served again.
    std::thread::sleep(Duration::from_secs(3));
    a.send(&ClientMsg::Ping(77));
    assert!(a.until(5, |m| matches!(m, ServerMsg::Pong(77))).is_some());
    s.stop();
}

#[test]
fn silent_connection_is_dropped() {
    let s = server(&no_password(), 4);
    let mut quiet = Client::connect(&s);
    assert!(quiet.until(8, |_| true).is_none());
    assert!(quiet.closed());
    s.stop();
}

#[test]
fn console_say_and_stop() {
    let s = server(&no_password(), 4);
    let mut a = Client::join(&s, "A");
    s.console("say server going down");
    assert_eq!(
        a.until(3, |m| matches!(m, ServerMsg::Notice(_))),
        Some(ServerMsg::Notice("server going down".into()))
    );
    s.console("stop");
    let start = Instant::now();
    s.wait();
    assert!(start.elapsed() < Duration::from_secs(5));
}

#[test]
fn port_in_use_is_an_error() {
    let s = server(&no_password(), 2);
    let room = Room::new(
        Config {
            bind: "127.0.0.1".into(),
            port: s.addr.port(),
            ..Config::default()
        },
        Box::new(NoWorld),
    );
    assert!(Server::start(room).is_err());
    s.stop();
}

fn world_server() -> Server {
    let room = Room::new(
        Config {
            bind: "127.0.0.1".into(),
            port: 0,
            ..Config::default()
        },
        Box::new(SimBackend::new(
            test_map(),
            GameMode::Sandbox,
            "Testville",
            "Test Buses",
        )),
    );
    Server::start(room).unwrap()
}

/// Sends a command and waits for its verdict: `true` = applied, `false` = denied.
fn verdict(c: &mut Client, me: PlayerId, cmd: Command) -> (bool, String) {
    c.send(&ClientMsg::Command(cmd));
    let m = c
        .until(5, |m| {
            matches!(m, ServerMsg::Applied { by, .. } if *by == me)
                || matches!(m, ServerMsg::Denied { .. })
        })
        .expect("an answer");
    match m {
        ServerMsg::Applied { .. } => (true, String::new()),
        ServerMsg::Denied { reason } => (false, reason),
        _ => unreachable!(),
    }
}

#[test]
fn two_players_run_one_company() {
    let s = world_server();
    let mut a = Client::join(&s, "Adam");
    let mut b = Client::join(&s, "Eve");
    let buy = || Command::BuyBus {
        spec: 0,
        qty: 1,
        home: 0,
        equipment: 0,
        paint: None,
    };
    // No stand yet: the rules refuse, and say why.
    let (ok, why) = verdict(&mut b, 2, buy());
    assert!(!ok);
    assert!(why.contains("stand"), "{why}");
    // Adam builds a stand (the first cell of the lot that takes one) ...
    let mut built = false;
    'find: for row in 0..12 {
        for col in 0..12 {
            // Cells that do not fit are refused: try the next one.
            verdict(&mut a, 1, Command::PlaceItem { item: 0, col, row });
            // ... which Eve can use at once: the bus appears in the shared fleet.
            if verdict(&mut b, 2, buy()).0 {
                built = true;
                break 'find;
            }
        }
    }
    assert!(built, "no stand could be built");
    // Adam sees Eve's purchase announced to everyone.
    assert!(a
        .until(3, |m| matches!(m, ServerMsg::Applied { by: 2, .. }))
        .is_some());
    // Stand is taken now: a second bus is refused.
    assert!(!verdict(&mut b, 2, buy()).0);
    // Shared clock still works with a world behind it.
    let (ok, _) = verdict(&mut a, 1, Command::SetSpeed(3));
    assert!(ok);
    s.stop();
}

#[test]
fn a_world_server_keeps_running_while_time_passes() {
    let s = world_server();
    let mut a = Client::join(&s, "Adam");
    let (ok, _) = verdict(&mut a, 1, Command::SetSpeed(3));
    assert!(ok);
    std::thread::sleep(Duration::from_millis(600));
    a.send(&ClientMsg::Ping(5));
    assert_eq!(
        a.until(3, |m| matches!(m, ServerMsg::Pong(_))),
        Some(ServerMsg::Pong(5))
    );
    s.stop();
}

#[test]
fn a_joining_player_receives_the_whole_world() {
    let s = world_server();
    let mut a = Client::connect(&s);
    a.hello("Adam", &no_password());
    let mut asm = SnapshotAssembler::default();
    let mut bytes = None;
    while bytes.is_none() {
        let m = a
            .until(5, |m| matches!(m, ServerMsg::Snapshot { .. }))
            .expect("a snapshot piece");
        let ServerMsg::Snapshot {
            part,
            parts,
            bytes: b,
        } = m
        else {
            unreachable!()
        };
        bytes = asm.push(part, parts, &b).unwrap();
    }
    let world: serde_json::Value = serde_json::from_slice(&bytes.unwrap()).unwrap();
    assert_eq!(world["company_name"], "Test Buses");
    assert_eq!(world["mode"], "Sandbox");
    s.stop();
}
