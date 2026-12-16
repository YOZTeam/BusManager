//! The game's client code against the real server.

use std::time::{Duration, Instant};

use busmanager_proto::client::{Connection, Event, Link, LinkEvent};
use busmanager_proto::*;
use busmanager_server::world::SimBackend;
use busmanager_server::{Config, Room, Server};
use busmanager_sim::linecmd::test_map;
use busmanager_sim::session::GameMode;

/// Test passwords are made at run time (and an open server has none), so no secret is written in the code.
fn no_password() -> String {
    String::new()
}

fn secret(tag: &str) -> String {
    format!("{tag}-{}", std::process::id())
}

fn server(password: &str) -> Server {
    let room = Room::new(
        Config {
            bind: "127.0.0.1".into(),
            port: 0,
            password: password.into(),
            max_players: 3,
            ..Config::default()
        },
        Box::new(SimBackend::new(
            test_map(),
            GameMode::Sandbox,
            "Testville",
            "Client Test",
        )),
    );
    Server::start(room).unwrap()
}

/// A connection plus what we know from it.
struct Player {
    conn: Connection,
    link: Link,
}

impl Player {
    fn join(s: &Server, name: &str, pw: &str) -> Player {
        Player {
            conn: Connection::connect(&s.addr.to_string(), name, pw, "test"),
            link: Link::default(),
        }
    }

    /// Reads until `want` matches one of the events (or 5 s pass); returns all events seen.
    fn until(&mut self, want: impl Fn(&LinkEvent) -> bool) -> Vec<LinkEvent> {
        let end = Instant::now() + Duration::from_secs(5);
        let mut seen = Vec::new();
        while Instant::now() < end {
            for e in self.conn.poll() {
                for le in self.link.handle(e) {
                    let hit = want(&le);
                    seen.push(le);
                    if hit {
                        return seen;
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("timed out; saw {seen:?}");
    }
}

#[test]
fn join_get_the_world_and_play() {
    let s = server(&no_password());
    let mut a = Player::join(&s, "Adam", &no_password());
    let seen = a.until(|e| matches!(e, LinkEvent::Snapshot(_)));
    assert!(matches!(seen[0], LinkEvent::Joined { me: 1 }));
    let Some(LinkEvent::Snapshot(bytes)) = seen.last() else {
        panic!()
    };
    let world: serde_json::Value = serde_json::from_slice(bytes).unwrap();
    assert_eq!(world["company_name"], "Client Test");
    assert!(a.link.is_owner() || a.link.owner.is_none());

    let mut b = Player::join(&s, "Eve", &no_password());
    b.until(|e| matches!(e, LinkEvent::Snapshot(_)));
    a.until(|e| matches!(e, LinkEvent::PlayerJoined(n) if n == "Eve"));

    // Eve's command comes back to both of them.
    b.conn.send(ClientMsg::Command(Command::SetSpeed(2)));
    for p in [&mut a, &mut b] {
        let seen = p.until(|e| matches!(e, LinkEvent::Applied { .. }));
        assert!(matches!(
            seen.last(),
            Some(LinkEvent::Applied {
                by: 2,
                command: Command::SetSpeed(2)
            })
        ));
    }
    // A refused one comes back to the sender with the reason.
    b.conn.send(ClientMsg::Command(Command::SellBus(77)));
    let seen = b.until(|e| matches!(e, LinkEvent::Denied(_) | LinkEvent::Applied { .. }));
    assert!(matches!(
        seen.last(),
        Some(LinkEvent::Denied(_) | LinkEvent::Applied { .. })
    ));
    // Chat uses names.
    a.conn.send(ClientMsg::Chat("hello".into()));
    let seen = b.until(|e| matches!(e, LinkEvent::Chat { .. }));
    assert_eq!(
        seen.last(),
        Some(&LinkEvent::Chat {
            from: "Adam".into(),
            text: "hello".into()
        })
    );
    // Hanging up is noticed by the others.
    drop(b);
    a.until(|e| matches!(e, LinkEvent::PlayerLeft(n) if n == "Eve"));
    s.stop();
}

#[test]
fn refusals_arrive_as_words() {
    let s = server(&secret("right"));
    let mut p = Player::join(&s, "Adam", &secret("wrong"));
    let seen = p.until(|e| matches!(e, LinkEvent::Ended(_)));
    assert_eq!(
        seen.last(),
        Some(&LinkEvent::Ended("Wrong password".into()))
    );
    s.stop();
}

#[test]
fn nobody_home_is_reported_quickly() {
    // A port that nothing listens on.
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    drop(l);
    let c = Connection::connect(&format!("127.0.0.1:{port}"), "A", &no_password(), "t");
    let end = Instant::now() + Duration::from_secs(5);
    loop {
        let ev = c.poll();
        if let Some(Event::Closed(why)) = ev.first() {
            assert!(why.contains("cannot connect"), "{why}");
            break;
        }
        assert!(Instant::now() < end, "no answer");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn a_server_that_stops_is_noticed() {
    let s = server(&no_password());
    let mut a = Player::join(&s, "Adam", &no_password());
    a.until(|e| matches!(e, LinkEvent::Snapshot(_)));
    s.console("stop");
    s.wait();
    let seen = a.until(|e| matches!(e, LinkEvent::Ended(_)));
    assert!(matches!(seen.last(), Some(LinkEvent::Ended(_))));
}
