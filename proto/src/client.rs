//! The client side of a connection: plain TCP in background threads, so the game never waits on the
//! network, plus [`Link`], which keeps track of what the server told us.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::Duration;

use crate::{
    encode, ClientMsg, Command, Decoder, Locks, PlayerId, Reject, ServerMsg, SnapshotAssembler,
    DEFAULT_PORT, PROTOCOL_VERSION,
};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(8);
/// How often a quiet client pings, so the server does not drop it (it waits 60 s).
const KEEPALIVE: Duration = Duration::from_secs(15);

#[derive(Debug, PartialEq)]
pub enum Event {
    Message(ServerMsg),
    /// The connection is over: could not connect, the server went away, or it sent nonsense.
    Closed(String),
}

/// A connection that is being made or is up. Dropping it (or [`Connection::close`]) hangs up.
pub struct Connection {
    events: Receiver<Event>,
    out: Sender<ClientMsg>,
}

/// `host`, `host:port`, `[::1]:port`: the default port is added when missing.
pub fn with_default_port(address: &str) -> String {
    let a = address.trim();
    let has_port = match a.rsplit_once(':') {
        Some((head, tail)) => {
            tail.chars().all(|c| c.is_ascii_digit())
                && !tail.is_empty()
                && (!head.contains(':') || head.ends_with(']'))
        }
        None => false,
    };
    if has_port {
        a.to_string()
    } else if a.contains(':') && !a.starts_with('[') {
        format!("[{a}]:{DEFAULT_PORT}") // a bare IPv6 address
    } else {
        format!("{a}:{DEFAULT_PORT}")
    }
}

impl Connection {
    /// Starts connecting; never blocks. The first message sent is the hello with these details.
    pub fn connect(address: &str, name: &str, password: &str, game_version: &str) -> Connection {
        let (etx, events) = mpsc::channel::<Event>();
        let (out, orx) = mpsc::channel::<ClientMsg>();
        let address = with_default_port(address);
        let hello = ClientMsg::Hello {
            protocol: PROTOCOL_VERSION,
            name: name.to_string(),
            password: password.to_string(),
            game_version: game_version.to_string(),
        };
        thread::spawn(move || {
            let stream = match open(&address) {
                Ok(s) => s,
                Err(e) => {
                    let _ = etx.send(Event::Closed(e));
                    return;
                }
            };
            let Ok(read_half) = stream.try_clone() else {
                let _ = etx.send(Event::Closed("cannot use the connection".into()));
                return;
            };
            let rtx = etx.clone();
            thread::spawn(move || read_loop(read_half, rtx));
            write_loop(stream, hello, orx, etx);
        });
        Connection { events, out }
    }

    pub fn send(&self, msg: ClientMsg) {
        let _ = self.out.send(msg);
    }

    /// Everything that arrived since the last call.
    pub fn poll(&self) -> Vec<Event> {
        self.events.try_iter().collect()
    }

    /// Says goodbye and hangs up.
    pub fn close(&self) {
        let _ = self.out.send(ClientMsg::Bye);
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        self.close();
    }
}

fn open(address: &str) -> Result<TcpStream, String> {
    let addrs: Vec<_> = address
        .to_socket_addrs()
        .map_err(|_| format!("cannot find {address}"))?
        .collect();
    let mut last = format!("cannot find {address}");
    for a in addrs {
        match TcpStream::connect_timeout(&a, CONNECT_TIMEOUT) {
            Ok(s) => {
                let _ = s.set_nodelay(true);
                return Ok(s);
            }
            Err(e) => last = format!("cannot connect to {address}: {e}"),
        }
    }
    Err(last)
}

fn read_loop(mut stream: TcpStream, tx: Sender<Event>) {
    let mut dec = Decoder::default();
    let mut buf = [0u8; 8192];
    loop {
        match stream.read(&mut buf) {
            Ok(0) | Err(_) => {
                let _ = tx.send(Event::Closed("the server closed the connection".into()));
                return;
            }
            Ok(n) => dec.push(&buf[..n]),
        }
        loop {
            match dec.next_msg::<ServerMsg>() {
                Ok(Some(m)) => {
                    if tx.send(Event::Message(m)).is_err() {
                        return;
                    }
                }
                Ok(None) => break,
                Err(_) => {
                    let _ = tx.send(Event::Closed("the server sent data we cannot read".into()));
                    return;
                }
            }
        }
    }
}

fn write_loop(mut stream: TcpStream, hello: ClientMsg, rx: Receiver<ClientMsg>, tx: Sender<Event>) {
    let mut next = Some(hello);
    let mut ping = 0u32;
    loop {
        let msg = match next.take() {
            Some(m) => m,
            None => match rx.recv_timeout(KEEPALIVE) {
                Ok(m) => m,
                Err(RecvTimeoutError::Timeout) => {
                    ping = ping.wrapping_add(1);
                    ClientMsg::Ping(ping)
                }
                // The Connection was dropped: hang up.
                Err(RecvTimeoutError::Disconnected) => break,
            },
        };
        let bye = matches!(msg, ClientMsg::Bye);
        let Ok(bytes) = encode(&msg) else {
            continue;
        };
        if stream.write_all(&bytes).is_err() {
            let _ = tx.send(Event::Closed("lost the connection".into()));
            return;
        }
        if bye {
            break;
        }
    }
    let _ = stream.shutdown(std::net::Shutdown::Both);
}

/// Why a join was refused, in words for the player.
pub fn reject_text(r: &Reject) -> String {
    match r {
        Reject::Protocol(server, client) => format!(
            "The server speaks protocol {server}, this game speaks {client}: update the game or use a matching server"
        ),
        Reject::WrongPassword => "Wrong password".into(),
        Reject::Full => "The server is full".into(),
        Reject::NameTaken => "Somebody with that name is already playing".into(),
        Reject::BadName => "That name is not allowed (1 to 24 letters, no control characters)".into(),
        Reject::Kicked => "You were kicked by the Owner".into(),
    }
}

/// What the game should do about a message, after [`Link`] has updated what it knows.
#[derive(Debug, PartialEq)]
pub enum LinkEvent {
    /// The server accepted us.
    Joined {
        me: PlayerId,
    },
    /// The whole game arrived (a save file's bytes).
    Snapshot(Vec<u8>),
    /// A command was accepted: apply it, whoever sent it.
    Applied {
        by: PlayerId,
        command: Command,
    },
    /// One of ours was refused.
    Denied(String),
    Chat {
        from: String,
        text: String,
    },
    /// A line from the server itself (or the rule's answer to us).
    Notice(String),
    PlayerJoined(String),
    PlayerLeft(String),
    /// The Owner changed, or the locks did: look at the fields.
    Rights,
    /// The shared clock (on join).
    Clock {
        paused: bool,
        speed: u8,
    },
    /// Joining failed or the connection ended; the text says why.
    Ended(String),
}

/// What we know about the server and the other players.
#[derive(Default)]
pub struct Link {
    pub me: Option<PlayerId>,
    pub players: BTreeMap<PlayerId, String>,
    pub owner: Option<PlayerId>,
    pub locks: Locks,
    asm: SnapshotAssembler,
}

impl Link {
    pub fn name(&self, id: PlayerId) -> String {
        self.players.get(&id).cloned().unwrap_or_else(|| {
            if id == 0 {
                "Server".into()
            } else {
                format!("Player {id}")
            }
        })
    }

    pub fn is_owner(&self) -> bool {
        self.me.is_some() && self.me == self.owner
    }

    pub fn handle(&mut self, event: Event) -> Vec<LinkEvent> {
        let msg = match event {
            Event::Closed(why) => return vec![LinkEvent::Ended(why)],
            Event::Message(m) => m,
        };
        match msg {
            ServerMsg::Welcome { you, players, .. } => {
                self.me = Some(you);
                self.players = players.into_iter().collect();
                vec![LinkEvent::Joined { me: you }]
            }
            ServerMsg::Reject(r) => vec![LinkEvent::Ended(reject_text(&r))],
            ServerMsg::Applied { by, command } => vec![LinkEvent::Applied { by, command }],
            ServerMsg::Denied { reason } => vec![LinkEvent::Denied(reason)],
            ServerMsg::Chat { from, text } => vec![LinkEvent::Chat {
                from: self.name(from),
                text,
            }],
            ServerMsg::PlayerJoined(id, name) => {
                self.players.insert(id, name.clone());
                vec![LinkEvent::PlayerJoined(name)]
            }
            ServerMsg::PlayerLeft(id) => {
                let name = self.name(id);
                self.players.remove(&id);
                vec![LinkEvent::PlayerLeft(name)]
            }
            ServerMsg::Owner(id) => {
                self.owner = Some(id);
                vec![LinkEvent::Rights]
            }
            ServerMsg::Locks(l) => {
                self.locks = l;
                vec![LinkEvent::Rights]
            }
            ServerMsg::Clock { paused, speed } => vec![LinkEvent::Clock { paused, speed }],
            ServerMsg::Notice(t) => vec![LinkEvent::Notice(t)],
            ServerMsg::Snapshot { part, parts, bytes } => {
                match self.asm.push(part, parts, &bytes) {
                    Ok(Some(all)) => vec![LinkEvent::Snapshot(all)],
                    Ok(None) => Vec::new(),
                    Err(_) => vec![LinkEvent::Ended("the server sent a broken world".into())],
                }
            }
            ServerMsg::Pong(_) => Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_ports() {
        assert_eq!(
            with_default_port("play.example.com"),
            "play.example.com:26500"
        );
        assert_eq!(with_default_port(" 10.0.0.5 "), "10.0.0.5:26500");
        assert_eq!(with_default_port("10.0.0.5:1234"), "10.0.0.5:1234");
        assert_eq!(with_default_port("[::1]:99"), "[::1]:99");
        assert_eq!(with_default_port("::1"), "[::1]:26500");
    }

    #[test]
    fn link_tracks_players_and_rights() {
        let mut l = Link::default();
        let ev = l.handle(Event::Message(ServerMsg::Welcome {
            protocol: PROTOCOL_VERSION,
            you: 2,
            players: vec![(1, "Adam".into()), (2, "Eve".into())],
        }));
        assert_eq!(ev, vec![LinkEvent::Joined { me: 2 }]);
        l.handle(Event::Message(ServerMsg::Owner(1)));
        assert!(!l.is_owner());
        l.handle(Event::Message(ServerMsg::Owner(2)));
        assert!(l.is_owner());
        l.handle(Event::Message(ServerMsg::Locks(Locks { selling: true })));
        assert!(l.locks.selling);
        assert_eq!(
            l.handle(Event::Message(ServerMsg::Chat {
                from: 1,
                text: "hi".into()
            })),
            vec![LinkEvent::Chat {
                from: "Adam".into(),
                text: "hi".into()
            }]
        );
        assert_eq!(
            l.handle(Event::Message(ServerMsg::PlayerLeft(1))),
            vec![LinkEvent::PlayerLeft("Adam".into())]
        );
        assert_eq!(l.name(1), "Player 1");
        assert_eq!(l.name(0), "Server");
    }

    #[test]
    fn link_assembles_snapshots_and_survives_garbage() {
        let data = vec![9u8; crate::SNAPSHOT_CHUNK * 2 + 3];
        let mut l = Link::default();
        let mut got = Vec::new();
        for m in crate::split_snapshot(&data).unwrap() {
            got.extend(l.handle(Event::Message(m)));
        }
        assert_eq!(got, vec![LinkEvent::Snapshot(data)]);
        let bad = l.handle(Event::Message(ServerMsg::Snapshot {
            part: 3,
            parts: 9,
            bytes: vec![],
        }));
        assert!(matches!(bad[0], LinkEvent::Ended(_)));
    }

    #[test]
    fn rejects_and_closes_end_the_session_with_words() {
        let mut l = Link::default();
        assert_eq!(
            l.handle(Event::Message(ServerMsg::Reject(Reject::WrongPassword))),
            vec![LinkEvent::Ended("Wrong password".into())]
        );
        assert_eq!(
            l.handle(Event::Closed("gone".into())),
            vec![LinkEvent::Ended("gone".into())]
        );
        assert!(reject_text(&Reject::Protocol(1, 2)).contains("protocol 1"));
    }
}
