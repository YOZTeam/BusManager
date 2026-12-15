//! Sockets. One thread accepts connections, each connection has a reader and a writer thread, and
//! one loop owns the [`Room`] and does all the thinking, so the rules never run in two places at once.
//!
//! The wire format is the length-prefixed postcard frames of `busmanager-proto` over plain TCP.

use std::collections::HashMap;
use std::io::{self, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, SyncSender, TrySendError};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use busmanager_proto::{encode, ClientMsg, Decoder, PlayerId, ServerMsg};

use crate::room::{Action, Room, To};

/// A client has this long to say hello.
const HELLO_TIMEOUT: Duration = Duration::from_secs(5);
/// A joined client that sends nothing at all (not even a ping) this long is dropped.
const IDLE_TIMEOUT: Duration = Duration::from_secs(60);
/// A client that cannot take what we send for this long is dropped.
const WRITE_TIMEOUT: Duration = Duration::from_secs(10);
/// Messages waiting to be written to one slow client before it is dropped.
const QUEUE: usize = 512;
/// Messages per second a player may send, and how many may come in one burst.
const RATE: f64 = 30.0;
const BURST: f64 = 60.0;
/// After this many refused messages in a row the connection is closed.
const MAX_FLOOD: u32 = 300;

type ConnId = u64;

enum Input {
    Connected(ConnId, TcpStream),
    Msg(ConnId, ClientMsg),
    Gone(ConnId),
    Console(String),
}

/// Token bucket: `allow(now)` with `now` in seconds.
#[derive(Debug)]
pub struct RateLimit {
    tokens: f64,
    last: f64,
}

impl RateLimit {
    pub fn new(now: f64) -> Self {
        RateLimit {
            tokens: BURST,
            last: now,
        }
    }

    pub fn allow(&mut self, now: f64) -> bool {
        self.tokens = (self.tokens + (now - self.last).max(0.0) * RATE).min(BURST);
        self.last = now;
        if self.tokens >= 1.0 {
            self.tokens -= 1.0;
            true
        } else {
            false
        }
    }
}

struct Conn {
    tx: SyncSender<Vec<u8>>,
    player: Option<PlayerId>,
    rate: RateLimit,
    flood: u32,
}

/// A running server.
pub struct Server {
    pub addr: SocketAddr,
    input: Sender<Input>,
    stop: Arc<AtomicBool>,
    threads: Vec<JoinHandle<()>>,
}

#[derive(Clone)]
pub struct StopHandle(Arc<AtomicBool>);

impl StopHandle {
    pub fn request_stop(&self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

#[derive(Clone)]
pub struct ConsoleHandle(Sender<Input>);

impl ConsoleHandle {
    pub fn send(&self, line: String) {
        let _ = self.0.send(Input::Console(line));
    }
}

pub fn log(text: &str) {
    println!("[server] {text}");
}

impl Server {
    /// Start listening and running `room`.
    pub fn start(room: Room) -> io::Result<Server> {
        let cfg = room.config().clone();
        let listener = TcpListener::bind((cfg.bind.as_str(), cfg.port))?;
        listener.set_nonblocking(true)?;
        let addr = listener.local_addr()?;
        let (tx, rx) = mpsc::channel::<Input>();
        let stop = Arc::new(AtomicBool::new(false));
        let mut threads = Vec::new();

        let (atx, astop) = (tx.clone(), stop.clone());
        threads.push(thread::spawn(move || accept_loop(listener, atx, astop)));
        let (mtx, mstop) = (tx.clone(), stop.clone());
        threads.push(thread::spawn(move || main_loop(room, rx, mtx, mstop)));
        log(&format!(
            "{} listening on {addr} (max {} players{})",
            cfg.name,
            cfg.max_players,
            if cfg.password.is_empty() {
                ""
            } else {
                ", password protected"
            }
        ));
        Ok(Server {
            addr,
            input: tx,
            stop,
            threads,
        })
    }

    /// Type a console line (like `kick Eve`) into the server.
    pub fn console(&self, line: impl Into<String>) {
        let _ = self.input.send(Input::Console(line.into()));
    }

    /// A cheap copy for another thread (a Ctrl-C handler) that can only ask the server to stop.
    pub fn stop_handle(&self) -> StopHandle {
        StopHandle(self.stop.clone())
    }

    /// A cheap copy for another thread (stdin) that can only type console lines.
    pub fn console_handle(&self) -> ConsoleHandle {
        ConsoleHandle(self.input.clone())
    }

    pub fn is_running(&self) -> bool {
        !self.stop.load(Ordering::Relaxed)
    }

    pub fn request_stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    /// Wait until the server has stopped (console `stop`, or [`Server::request_stop`]).
    pub fn wait(mut self) {
        for t in self.threads.drain(..) {
            let _ = t.join();
        }
    }

    pub fn stop(self) {
        self.request_stop();
        self.wait();
    }
}

fn accept_loop(listener: TcpListener, tx: Sender<Input>, stop: Arc<AtomicBool>) {
    let mut next: ConnId = 1;
    while !stop.load(Ordering::Relaxed) {
        match listener.accept() {
            Ok((stream, _)) => {
                let id = next;
                next += 1;
                let _ = stream.set_nonblocking(false);
                let _ = stream.set_nodelay(true);
                if tx.send(Input::Connected(id, stream)).is_err() {
                    return;
                }
            }
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(20));
            }
            Err(e) => {
                log(&format!("accept failed: {e}"));
                thread::sleep(Duration::from_millis(200));
            }
        }
    }
}

fn reader(id: ConnId, mut stream: TcpStream, tx: Sender<Input>) {
    let started = Instant::now();
    let mut said_hello = false;
    let mut dec = Decoder::default();
    let mut buf = [0u8; 4096];
    let _ = stream.set_read_timeout(Some(HELLO_TIMEOUT));
    'read: loop {
        let n = match stream.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) =>
            {
                break
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        };
        dec.push(&buf[..n]);
        loop {
            match dec.next_msg::<ClientMsg>() {
                Ok(Some(m)) => {
                    if !said_hello {
                        if started.elapsed() > HELLO_TIMEOUT {
                            break 'read;
                        }
                        said_hello = true;
                        let _ = stream.set_read_timeout(Some(IDLE_TIMEOUT));
                    }
                    if tx.send(Input::Msg(id, m)).is_err() {
                        return;
                    }
                }
                Ok(None) => break,
                // Too large or not our protocol: nothing sensible can follow.
                Err(_) => break 'read,
            }
        }
    }
    let _ = tx.send(Input::Gone(id));
}

fn writer(mut stream: TcpStream, rx: Receiver<Vec<u8>>) {
    let _ = stream.set_write_timeout(Some(WRITE_TIMEOUT));
    while let Ok(bytes) = rx.recv() {
        if stream.write_all(&bytes).is_err() {
            break;
        }
    }
    // The queue is empty (or the client is gone): now the connection may close.
    let _ = stream.shutdown(std::net::Shutdown::Both);
}

fn main_loop(mut room: Room, rx: Receiver<Input>, tx: Sender<Input>, stop: Arc<AtomicBool>) {
    let epoch = Instant::now();
    let mut conns: HashMap<ConnId, Conn> = HashMap::new();
    let mut by_player: HashMap<PlayerId, ConnId> = HashMap::new();
    let mut last_tick = Instant::now();
    let max_conns = room.config().max_players * 2 + 8;

    while !stop.load(Ordering::Relaxed) {
        match rx.recv_timeout(Duration::from_millis(50)) {
            Ok(input) => match input {
                Input::Connected(id, stream) => {
                    if conns.len() >= max_conns {
                        continue; // dropping the stream closes it
                    }
                    let (wtx, wrx) = mpsc::sync_channel::<Vec<u8>>(QUEUE);
                    let (Ok(rs), Ok(ws)) = (stream.try_clone(), stream.try_clone()) else {
                        continue;
                    };
                    let rtx = tx.clone();
                    thread::spawn(move || reader(id, rs, rtx));
                    thread::spawn(move || writer(ws, wrx));
                    conns.insert(
                        id,
                        Conn {
                            tx: wtx,
                            player: None,
                            rate: RateLimit::new(epoch.elapsed().as_secs_f64()),
                            flood: 0,
                        },
                    );
                }
                Input::Gone(id) => {
                    if let Some(c) = conns.remove(&id) {
                        if let Some(p) = c.player {
                            by_player.remove(&p);
                            let acts = room.leave(p);
                            dispatch(acts, &mut conns, &mut by_player, &stop);
                        }
                    }
                }
                Input::Msg(id, msg) => {
                    let Some(conn) = conns.get_mut(&id) else {
                        continue;
                    };
                    match conn.player {
                        None => match room.join(&msg) {
                            Ok((p, acts)) => {
                                conn.player = Some(p);
                                by_player.insert(p, id);
                                dispatch(acts, &mut conns, &mut by_player, &stop);
                            }
                            Err(reject) => {
                                send(conn, &ServerMsg::Reject(reject));
                                conns.remove(&id); // closes once the reject is written
                            }
                        },
                        Some(p) => {
                            if !conn.rate.allow(epoch.elapsed().as_secs_f64()) {
                                conn.flood += 1;
                                if conn.flood >= MAX_FLOOD {
                                    log(&format!("player {p} flooded the server: dropped"));
                                    conns.remove(&id);
                                    by_player.remove(&p);
                                    let acts = room.leave(p);
                                    dispatch(acts, &mut conns, &mut by_player, &stop);
                                } else if conn.flood == 1 {
                                    send(
                                        conn,
                                        &ServerMsg::Denied {
                                            reason: "too many messages, slow down".into(),
                                        },
                                    );
                                }
                                continue;
                            }
                            conn.flood = 0;
                            let acts = room.handle(p, msg);
                            dispatch(acts, &mut conns, &mut by_player, &stop);
                        }
                    }
                }
                Input::Console(line) => {
                    let r = room.console(&line);
                    if !r.text.is_empty() {
                        log(&r.text);
                    }
                    dispatch(r.actions, &mut conns, &mut by_player, &stop);
                    if r.stop {
                        stop.store(true, Ordering::Relaxed);
                    }
                }
            },
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        let now = Instant::now();
        let dt = now.duration_since(last_tick).as_secs_f32();
        last_tick = now;
        let acts = room.tick(dt);
        dispatch(acts, &mut conns, &mut by_player, &stop);
    }
    let acts = room.shutdown();
    dispatch(acts, &mut conns, &mut by_player, &stop);
    // Dropping the connections closes every writer once its queue is empty.
    log("stopped");
}

fn send(conn: &Conn, msg: &ServerMsg) {
    if let Ok(bytes) = encode(msg) {
        let _ = conn.tx.try_send(bytes);
    }
}

fn dispatch(
    actions: Vec<Action>,
    conns: &mut HashMap<ConnId, Conn>,
    by_player: &mut HashMap<PlayerId, ConnId>,
    stop: &AtomicBool,
) {
    let _ = stop;
    for a in actions {
        match a {
            Action::Log(t) => log(&t),
            Action::Close(p) => {
                if let Some(c) = by_player.remove(&p) {
                    conns.remove(&c); // the writer finishes its queue, then closes
                }
            }
            Action::Send(to, msg) => {
                let Ok(bytes) = encode(&msg) else {
                    log("a message was too large to send");
                    continue;
                };
                let targets: Vec<PlayerId> = match to {
                    To::One(p) => vec![p],
                    To::All => by_player.keys().copied().collect(),
                    To::AllBut(x) => by_player.keys().copied().filter(|p| *p != x).collect(),
                };
                for p in targets {
                    let Some(cid) = by_player.get(&p).copied() else {
                        continue;
                    };
                    let Some(conn) = conns.get(&cid) else {
                        continue;
                    };
                    match conn.tx.try_send(bytes.clone()) {
                        Ok(()) => {}
                        Err(TrySendError::Full(_)) => {
                            log(&format!("player {p} cannot keep up: dropped"));
                            conns.remove(&cid);
                            by_player.remove(&p);
                        }
                        Err(TrySendError::Disconnected(_)) => {}
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rate_limit_allows_bursts_then_refills() {
        let mut r = RateLimit::new(0.0);
        let burst = (0..200).filter(|_| r.allow(0.0)).count();
        assert_eq!(burst, BURST as usize);
        assert!(!r.allow(0.0));
        // One second later RATE messages fit again.
        let again = (0..200).filter(|_| r.allow(1.0)).count();
        assert_eq!(again, RATE as usize);
        // The bucket never holds more than a burst, however long it waited.
        let rested = (0..200).filter(|_| r.allow(1000.0)).count();
        assert_eq!(rested, BURST as usize);
        // A clock that goes backwards does not crash or mint tokens.
        assert!(!r.allow(0.0));
    }
}
