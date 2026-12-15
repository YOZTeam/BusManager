//! Who is connected and what they may do. No sockets in here: messages go in, a list of
//! [`Action`]s comes out, so every rule can be tested without a network.

use std::collections::BTreeMap;

use busmanager_proto::{
    check_name, Admin, ClientMsg, Command, Locks, PlayerId, Reject, ServerMsg, MAX_SPEED,
    PROTOCOL_VERSION,
};

use crate::config::Config;

/// The id the server itself acts under (console commands).
pub const SERVER: PlayerId = 0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum To {
    One(PlayerId),
    All,
    AllBut(PlayerId),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    Send(To, ServerMsg),
    /// Close this player's connection (after what was sent to them).
    Close(PlayerId),
    /// A line for the server console.
    Log(String),
}

/// The game world behind the room. The room checks who may do what; the backend says whether the
/// game rules allow it and changes the world.
pub trait Backend: Send {
    /// `Ok(text)`: done (the text, if any, is for the player who asked). `Err`: refused, with the reason.
    fn apply(&mut self, player: PlayerId, command: &Command) -> Result<Option<String>, String>;
    /// The whole game state as bytes, for a player who joins (None: nothing to show yet).
    fn snapshot(&mut self) -> Option<Vec<u8>> {
        None
    }
    /// Write the game to disk. `Ok(text)` says where.
    fn save(&mut self) -> Result<Option<String>, String> {
        Ok(None)
    }
    /// Advance the world by `dt` seconds of game time (never called while paused).
    fn tick(&mut self, _dt: f32) {}
}

/// Used until a world can be loaded: only the lobby (chat, shared clock) works.
pub struct NoWorld;

impl Backend for NoWorld {
    fn apply(&mut self, _: PlayerId, _: &Command) -> Result<Option<String>, String> {
        Err("this server has no game world loaded yet".into())
    }
}

pub struct Room {
    cfg: Config,
    players: BTreeMap<PlayerId, String>,
    owner: Option<PlayerId>,
    locks: Locks,
    paused: bool,
    speed: u8,
    backend: Box<dyn Backend>,
    since_save: f32,
    since_sync: f32,
    /// The world changed since the last snapshot went out.
    dirty: bool,
}

/// What a console line did.
#[derive(Debug, Default, PartialEq)]
pub struct ConsoleResult {
    pub actions: Vec<Action>,
    /// Text to print on the console.
    pub text: String,
    pub stop: bool,
}

fn same_secret(a: &str, b: &str) -> bool {
    // Compare every byte, so the time taken does not tell how much of a guess was right.
    let (a, b) = (a.as_bytes(), b.as_bytes());
    let mut diff = a.len() ^ b.len();
    for i in 0..a.len().max(b.len()) {
        diff |= (*a.get(i).unwrap_or(&0) ^ *b.get(i).unwrap_or(&0)) as usize;
    }
    diff == 0
}

impl Room {
    pub fn new(cfg: Config, backend: Box<dyn Backend>) -> Room {
        Room {
            cfg,
            players: BTreeMap::new(),
            owner: None,
            locks: Locks::default(),
            paused: true,
            speed: 1,
            backend,
            since_save: 0.0,
            since_sync: 0.0,
            dirty: false,
        }
    }

    pub fn config(&self) -> &Config {
        &self.cfg
    }

    pub fn player_count(&self) -> usize {
        self.players.len()
    }

    pub fn owner(&self) -> Option<PlayerId> {
        self.owner
    }

    pub fn locks(&self) -> Locks {
        self.locks
    }

    pub fn clock(&self) -> (bool, u8) {
        (self.paused, self.speed)
    }

    pub fn name_of(&self, id: PlayerId) -> Option<&str> {
        self.players.get(&id).map(String::as_str)
    }

    /// `dt` real seconds have passed. Returns what to send (snapshots) and log (saves).
    pub fn tick(&mut self, dt: f32) -> Vec<Action> {
        let mut out = Vec::new();
        if self.players.is_empty() {
            return out;
        }
        if !self.paused {
            self.backend.tick(dt * self.speed as f32);
            self.dirty = true;
        }
        self.since_save += dt;
        let every = self.cfg.autosave_min as f32 * 60.0;
        if every > 0.0 && self.since_save >= every {
            out.extend(self.save_now());
        }
        self.since_sync += dt;
        let sync = self.cfg.sync_secs as f32;
        if sync > 0.0 && self.since_sync >= sync && self.dirty {
            self.since_sync = 0.0;
            self.dirty = false;
            out.extend(self.snapshot_to(To::All));
        }
        out
    }

    fn snapshot_to(&mut self, to: To) -> Vec<Action> {
        let Some(bytes) = self.backend.snapshot() else {
            return Vec::new();
        };
        match busmanager_proto::split_snapshot(&bytes) {
            Ok(pieces) => pieces.into_iter().map(|m| Action::Send(to, m)).collect(),
            Err(_) => vec![Action::Log("the world is too large to send".into())],
        }
    }

    fn save_now(&mut self) -> Vec<Action> {
        self.since_save = 0.0;
        match self.backend.save() {
            Ok(Some(text)) => vec![Action::Log(text)],
            Ok(None) => Vec::new(),
            Err(e) => vec![Action::Log(format!("SAVE FAILED: {e}"))],
        }
    }

    /// The server is stopping: write the game down.
    pub fn shutdown(&mut self) -> Vec<Action> {
        self.save_now()
    }

    /// The first `ClientMsg::Hello` of a connection.
    pub fn join(&mut self, hello: &ClientMsg) -> Result<(PlayerId, Vec<Action>), Reject> {
        let ClientMsg::Hello {
            protocol,
            name,
            password,
            ..
        } = hello
        else {
            return Err(Reject::Protocol(PROTOCOL_VERSION, 0));
        };
        if *protocol != PROTOCOL_VERSION {
            return Err(Reject::Protocol(PROTOCOL_VERSION, *protocol));
        }
        if !self.cfg.password.is_empty() && !same_secret(&self.cfg.password, password) {
            return Err(Reject::WrongPassword);
        }
        let name = name.trim().to_string();
        if check_name(&name).is_err() {
            return Err(Reject::BadName);
        }
        if self.players.values().any(|n| n.eq_ignore_ascii_case(&name)) {
            return Err(Reject::NameTaken);
        }
        if self.players.len() >= self.cfg.max_players {
            return Err(Reject::Full);
        }
        // Ids start at 1 (0 is the server) and are reused after a player left.
        let id = (1..=u8::MAX)
            .find(|i| !self.players.contains_key(i))
            .ok_or(Reject::Full)?;
        let first = self.players.is_empty();
        self.players.insert(id, name.clone());
        let mut out = Vec::new();
        if first {
            self.owner = Some(id);
            // The world was frozen while nobody was here.
            self.paused = false;
        }
        out.push(Action::Send(
            To::One(id),
            ServerMsg::Welcome {
                protocol: PROTOCOL_VERSION,
                you: id,
                players: self.players.iter().map(|(i, n)| (*i, n.clone())).collect(),
            },
        ));
        out.push(Action::Send(
            To::One(id),
            ServerMsg::Owner(self.owner.unwrap_or(id)),
        ));
        out.push(Action::Send(To::One(id), ServerMsg::Locks(self.locks)));
        out.push(Action::Send(
            To::One(id),
            ServerMsg::Clock {
                paused: self.paused,
                speed: self.speed,
            },
        ));
        out.extend(self.snapshot_to(To::One(id)));
        out.push(Action::Send(
            To::AllBut(id),
            ServerMsg::PlayerJoined(id, name.clone()),
        ));
        out.push(Action::Log(format!("{name} joined as player {id}")));
        Ok((id, out))
    }

    /// A joined player's connection ended (or they said goodbye).
    pub fn leave(&mut self, id: PlayerId) -> Vec<Action> {
        let Some(name) = self.players.remove(&id) else {
            return Vec::new();
        };
        let mut out = vec![
            Action::Send(To::All, ServerMsg::PlayerLeft(id)),
            Action::Log(format!("{name} left")),
        ];
        if self.owner == Some(id) {
            self.owner = self.players.keys().next().copied();
            if let Some(o) = self.owner {
                out.push(Action::Send(To::All, ServerMsg::Owner(o)));
                out.push(Action::Log(format!(
                    "{} is the Owner now",
                    self.players[&o]
                )));
            }
        }
        if self.players.is_empty() {
            self.paused = true;
            self.locks = Locks::default();
            out.push(Action::Log("empty: the game is paused".into()));
            out.extend(self.save_now());
        }
        out
    }

    pub fn handle(&mut self, id: PlayerId, msg: ClientMsg) -> Vec<Action> {
        if !self.players.contains_key(&id) {
            return Vec::new();
        }
        let deny = |reason: &str| {
            vec![Action::Send(
                To::One(id),
                ServerMsg::Denied {
                    reason: reason.to_string(),
                },
            )]
        };
        if let Err(e) = msg.validate() {
            return deny(&format!("refused: {e}"));
        }
        match msg {
            ClientMsg::Hello { .. } => deny("already joined"),
            ClientMsg::Ping(n) => vec![Action::Send(To::One(id), ServerMsg::Pong(n))],
            ClientMsg::Bye => {
                let mut out = self.leave(id);
                out.push(Action::Close(id));
                out
            }
            ClientMsg::Chat(text) => vec![Action::Send(
                To::All,
                ServerMsg::Chat {
                    from: id,
                    text: text.trim().to_string(),
                },
            )],
            ClientMsg::Admin(a) => self.admin(id, a),
            ClientMsg::Command(c) => self.command(id, c),
        }
    }

    fn admin(&mut self, id: PlayerId, a: Admin) -> Vec<Action> {
        let deny = |reason: &str| {
            vec![Action::Send(
                To::One(id),
                ServerMsg::Denied {
                    reason: reason.to_string(),
                },
            )]
        };
        if self.owner != Some(id) {
            return deny("only the Owner can do that");
        }
        match a {
            Admin::Kick(target) => {
                if target == id {
                    return deny("you cannot kick yourself");
                }
                if !self.players.contains_key(&target) {
                    return deny("no such player");
                }
                let name = self.players[&target].clone();
                let mut out = vec![Action::Send(
                    To::One(target),
                    ServerMsg::Reject(Reject::Kicked),
                )];
                out.push(Action::Close(target));
                out.extend(self.leave(target));
                out.push(Action::Log(format!("{name} was kicked")));
                out
            }
            Admin::LockSelling(on) => {
                self.locks.selling = on;
                vec![
                    Action::Send(To::All, ServerMsg::Locks(self.locks)),
                    Action::Log(format!(
                        "selling buses is {}",
                        if on { "locked" } else { "open" }
                    )),
                ]
            }
        }
    }

    fn command(&mut self, id: PlayerId, c: Command) -> Vec<Action> {
        let denied = |reason: String| vec![Action::Send(To::One(id), ServerMsg::Denied { reason })];
        if self.locks.selling && self.owner != Some(id) && matches!(c, Command::SellBus(_)) {
            return denied("selling buses is locked by the Owner".into());
        }
        let mut note = None;
        match &c {
            Command::SetPaused(p) => self.paused = *p,
            Command::SetSpeed(s) => {
                self.speed = (*s).clamp(1, MAX_SPEED);
                self.paused = false;
            }
            other => match self.backend.apply(id, other) {
                Ok(text) => note = text,
                Err(e) => return denied(e),
            },
        }
        self.dirty = true;
        let mut out = vec![Action::Send(
            To::All,
            ServerMsg::Applied { by: id, command: c },
        )];
        if let Some(text) = note {
            out.push(Action::Send(To::One(id), ServerMsg::Notice(text)));
        }
        out
    }

    /// A line typed on the server console (or sent by a panel).
    pub fn console(&mut self, line: &str) -> ConsoleResult {
        let line = line.trim();
        let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
        let rest = rest.trim();
        let mut r = ConsoleResult::default();
        match word.to_ascii_lowercase().as_str() {
            "" => {}
            "help" => r.text = crate::config::HELP.to_string(),
            "players" => {
                r.text = if self.players.is_empty() {
                    "nobody is connected".into()
                } else {
                    self.players
                        .iter()
                        .map(|(i, n)| {
                            let crown = if self.owner == Some(*i) {
                                " (Owner)"
                            } else {
                                ""
                            };
                            format!("{i}: {n}{crown}")
                        })
                        .collect::<Vec<_>>()
                        .join("\n")
                };
            }
            "say" if !rest.is_empty() => {
                r.actions
                    .push(Action::Send(To::All, ServerMsg::Notice(rest.to_string())));
                r.text = format!("said: {rest}");
            }
            "say" => r.text = "say what? Usage: say <text>".into(),
            "kick" => {
                let target = self
                    .players
                    .iter()
                    .find(|(_, n)| n.eq_ignore_ascii_case(rest))
                    .map(|(i, _)| *i);
                match target {
                    Some(t) => {
                        r.actions
                            .push(Action::Send(To::One(t), ServerMsg::Reject(Reject::Kicked)));
                        r.actions.push(Action::Close(t));
                        r.actions.extend(self.leave(t));
                        r.text = format!("kicked {rest}");
                    }
                    None => r.text = format!("no player called {rest:?}"),
                }
            }
            "pause" | "resume" => {
                self.paused = word.eq_ignore_ascii_case("pause");
                r.actions.push(Action::Send(
                    To::All,
                    ServerMsg::Applied {
                        by: SERVER,
                        command: Command::SetPaused(self.paused),
                    },
                ));
                r.text = if self.paused { "paused" } else { "running" }.into();
            }
            "speed" => match rest.parse::<u8>() {
                Ok(s) if (1..=MAX_SPEED).contains(&s) => {
                    self.speed = s;
                    self.paused = false;
                    r.actions.push(Action::Send(
                        To::All,
                        ServerMsg::Applied {
                            by: SERVER,
                            command: Command::SetSpeed(s),
                        },
                    ));
                    r.text = format!("speed x{s}");
                }
                _ => r.text = format!("speed must be 1 to {MAX_SPEED}"),
            },
            "save" => match self.backend.save() {
                Ok(Some(t)) => r.text = t,
                Ok(None) => r.text = "this server has no game world to save".into(),
                Err(e) => r.text = format!("save failed: {e}"),
            },
            "stop" | "exit" | "quit" => {
                r.stop = true;
                r.text = "stopping".into();
            }
            other => r.text = format!("unknown command {other:?}; type help"),
        }
        r
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg() -> Config {
        Config {
            max_players: 3,
            ..Config::default()
        }
    }

    fn hello(name: &str, pw: &str) -> ClientMsg {
        ClientMsg::Hello {
            protocol: PROTOCOL_VERSION,
            name: name.into(),
            password: pw.into(),
            game_version: "test".into(),
        }
    }

    fn room() -> Room {
        Room::new(cfg(), Box::new(NoWorld))
    }

    fn sent_to(actions: &[Action], who: PlayerId) -> Vec<&ServerMsg> {
        actions
            .iter()
            .filter_map(|a| match a {
                Action::Send(To::One(p), m) if *p == who => Some(m),
                Action::Send(To::All, m) => Some(m),
                Action::Send(To::AllBut(p), m) if *p != who => Some(m),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn first_player_is_owner_and_gets_the_state() {
        let mut r = room();
        let (id, out) = r.join(&hello("Adam", "")).unwrap();
        assert_eq!(id, 1);
        assert_eq!(r.owner(), Some(1));
        let msgs = sent_to(&out, 1);
        assert!(matches!(msgs[0], ServerMsg::Welcome { you: 1, .. }));
        assert!(msgs.contains(&&ServerMsg::Owner(1)));
        assert!(msgs.contains(&&ServerMsg::Clock {
            paused: false,
            speed: 1
        }));
    }

    #[test]
    fn join_rules() {
        let mut r = Room::new(
            Config {
                password: "secret".into(),
                max_players: 2,
                ..Config::default()
            },
            Box::new(NoWorld),
        );
        assert_eq!(
            r.join(&ClientMsg::Hello {
                protocol: 99,
                name: "A".into(),
                password: "secret".into(),
                game_version: String::new()
            }),
            Err(Reject::Protocol(PROTOCOL_VERSION, 99))
        );
        assert_eq!(
            r.join(&hello("Adam", "nope")).unwrap_err(),
            Reject::WrongPassword
        );
        assert_eq!(
            r.join(&hello("Adam", "secre")).unwrap_err(),
            Reject::WrongPassword
        );
        assert_eq!(
            r.join(&hello("Adam", "secretx")).unwrap_err(),
            Reject::WrongPassword
        );
        assert_eq!(r.join(&hello("", "secret")).unwrap_err(), Reject::BadName);
        assert!(r.join(&hello("Adam", "secret")).is_ok());
        assert_eq!(
            r.join(&hello("ADAM", "secret")).unwrap_err(),
            Reject::NameTaken
        );
        assert!(r.join(&hello("Eve", "secret")).is_ok());
        assert_eq!(r.join(&hello("Zed", "secret")).unwrap_err(), Reject::Full);
        // Not a Hello at all.
        assert!(r.join(&ClientMsg::Ping(1)).is_err());
    }

    #[test]
    fn ids_are_reused_and_owner_passes_on() {
        let mut r = room();
        r.join(&hello("A", "")).unwrap();
        r.join(&hello("B", "")).unwrap();
        r.join(&hello("C", "")).unwrap();
        let out = r.leave(1);
        assert_eq!(r.owner(), Some(2));
        assert!(out.contains(&Action::Send(To::All, ServerMsg::Owner(2))));
        let (id, _) = r.join(&hello("D", "")).unwrap();
        assert_eq!(id, 1);
        assert_eq!(r.owner(), Some(2));
        assert!(r.leave(9).is_empty());
    }

    #[test]
    fn empty_server_pauses_and_resets_locks() {
        let mut r = room();
        r.join(&hello("A", "")).unwrap();
        r.handle(1, ClientMsg::Admin(Admin::LockSelling(true)));
        assert!(r.locks().selling);
        r.leave(1);
        assert!(r.clock().0);
        assert!(!r.locks().selling);
        r.join(&hello("B", "")).unwrap();
        assert!(!r.clock().0);
    }

    #[test]
    fn shared_clock_any_player() {
        let mut r = room();
        r.join(&hello("A", "")).unwrap();
        r.join(&hello("B", "")).unwrap();
        let out = r.handle(2, ClientMsg::Command(Command::SetPaused(true)));
        assert_eq!(r.clock(), (true, 1));
        assert_eq!(
            out,
            vec![Action::Send(
                To::All,
                ServerMsg::Applied {
                    by: 2,
                    command: Command::SetPaused(true)
                }
            )]
        );
        r.handle(1, ClientMsg::Command(Command::SetSpeed(3)));
        assert_eq!(r.clock(), (false, 3));
        // Out-of-range speed is refused before it reaches the clock.
        let out = r.handle(1, ClientMsg::Command(Command::SetSpeed(9)));
        assert!(matches!(
            out[0],
            Action::Send(To::One(1), ServerMsg::Denied { .. })
        ));
        assert_eq!(r.clock(), (false, 3));
    }

    #[test]
    fn only_the_owner_administers() {
        let mut r = room();
        r.join(&hello("A", "")).unwrap();
        r.join(&hello("B", "")).unwrap();
        for a in [Admin::Kick(1), Admin::LockSelling(true)] {
            let out = r.handle(2, ClientMsg::Admin(a));
            assert!(matches!(
                out[0],
                Action::Send(To::One(2), ServerMsg::Denied { .. })
            ));
        }
        assert_eq!(r.player_count(), 2);
        assert!(!r.locks().selling);
    }

    #[test]
    fn kick_removes_and_tells_everybody() {
        let mut r = room();
        r.join(&hello("A", "")).unwrap();
        r.join(&hello("B", "")).unwrap();
        let out = r.handle(1, ClientMsg::Admin(Admin::Kick(2)));
        assert!(out.contains(&Action::Send(To::One(2), ServerMsg::Reject(Reject::Kicked))));
        assert!(out.contains(&Action::Close(2)));
        assert!(out.contains(&Action::Send(To::All, ServerMsg::PlayerLeft(2))));
        assert_eq!(r.player_count(), 1);
        // Cannot kick yourself or a stranger.
        for t in [1, 7] {
            let out = r.handle(1, ClientMsg::Admin(Admin::Kick(t)));
            assert!(matches!(
                out[0],
                Action::Send(To::One(1), ServerMsg::Denied { .. })
            ));
        }
        // The kicked player's later messages are ignored.
        assert!(r.handle(2, ClientMsg::Chat("hi".into())).is_empty());
    }

    struct Recorder(Vec<String>);
    impl Backend for Recorder {
        fn apply(&mut self, p: PlayerId, c: &Command) -> Result<Option<String>, String> {
            if matches!(c, Command::TakeLoan(9)) {
                return Err("no such loan".into());
            }
            self.0.push(format!("{p}:{}", c.describe()));
            Ok(Some("done".into()))
        }
    }

    #[test]
    fn commands_go_to_the_backend_and_failures_stay_private() {
        let mut r = Room::new(cfg(), Box::new(Recorder(Vec::new())));
        r.join(&hello("A", "")).unwrap();
        r.join(&hello("B", "")).unwrap();
        let ok = r.handle(2, ClientMsg::Command(Command::TakeLoan(1)));
        assert!(matches!(
            ok[0],
            Action::Send(To::All, ServerMsg::Applied { by: 2, .. })
        ));
        let bad = r.handle(2, ClientMsg::Command(Command::TakeLoan(9)));
        assert_eq!(
            bad,
            vec![Action::Send(
                To::One(2),
                ServerMsg::Denied {
                    reason: "no such loan".into()
                }
            )]
        );
        // Invalid values never reach the backend.
        let inv = r.handle(
            2,
            ClientMsg::Command(Command::BuyBus {
                spec: 0,
                qty: 200,
                home: 0,
                equipment: 0,
                paint: None,
            }),
        );
        assert!(matches!(
            inv[0],
            Action::Send(To::One(2), ServerMsg::Denied { .. })
        ));
    }

    #[test]
    fn selling_lock_binds_everybody_but_the_owner() {
        let mut r = Room::new(cfg(), Box::new(Recorder(Vec::new())));
        r.join(&hello("A", "")).unwrap();
        r.join(&hello("B", "")).unwrap();
        r.handle(1, ClientMsg::Admin(Admin::LockSelling(true)));
        let b = r.handle(2, ClientMsg::Command(Command::SellBus(5)));
        assert!(matches!(
            b[0],
            Action::Send(To::One(2), ServerMsg::Denied { .. })
        ));
        let a = r.handle(1, ClientMsg::Command(Command::SellBus(5)));
        assert!(matches!(
            a[0],
            Action::Send(To::All, ServerMsg::Applied { .. })
        ));
        r.handle(1, ClientMsg::Admin(Admin::LockSelling(false)));
        let b = r.handle(2, ClientMsg::Command(Command::SellBus(6)));
        assert!(matches!(
            b[0],
            Action::Send(To::All, ServerMsg::Applied { .. })
        ));
    }

    #[test]
    fn no_world_denies_game_commands_but_lobby_works() {
        let mut r = room();
        r.join(&hello("A", "")).unwrap();
        let out = r.handle(1, ClientMsg::Command(Command::SellBus(1)));
        assert!(matches!(
            out[0],
            Action::Send(To::One(1), ServerMsg::Denied { .. })
        ));
        let chat = r.handle(1, ClientMsg::Chat("  hello ".into()));
        assert_eq!(
            chat,
            vec![Action::Send(
                To::All,
                ServerMsg::Chat {
                    from: 1,
                    text: "hello".into()
                }
            )]
        );
        assert_eq!(
            r.handle(1, ClientMsg::Ping(5)),
            vec![Action::Send(To::One(1), ServerMsg::Pong(5))]
        );
        assert!(matches!(
            r.handle(1, ClientMsg::Chat("x".repeat(500)))[0],
            Action::Send(To::One(1), ServerMsg::Denied { .. })
        ));
        assert!(matches!(
            r.handle(1, hello("again", ""))[0],
            Action::Send(To::One(1), ServerMsg::Denied { .. })
        ));
    }

    #[test]
    fn world_only_ticks_when_running_and_scaled_by_speed() {
        struct Sum(std::sync::Arc<std::sync::Mutex<f32>>);
        impl Backend for Sum {
            fn apply(&mut self, _: PlayerId, _: &Command) -> Result<Option<String>, String> {
                Ok(None)
            }
            fn tick(&mut self, dt: f32) {
                *self.0.lock().unwrap() += dt;
            }
        }
        let total = std::sync::Arc::new(std::sync::Mutex::new(0.0));
        let mut r = Room::new(cfg(), Box::new(Sum(total.clone())));
        r.tick(1.0); // nobody here
        assert_eq!(*total.lock().unwrap(), 0.0);
        r.join(&hello("A", "")).unwrap();
        r.tick(1.0);
        r.handle(1, ClientMsg::Command(Command::SetSpeed(3)));
        r.tick(1.0);
        r.handle(1, ClientMsg::Command(Command::SetPaused(true)));
        r.tick(1.0);
        assert_eq!(*total.lock().unwrap(), 4.0);
    }

    #[test]
    fn console_commands() {
        let mut r = room();
        r.join(&hello("Adam", "")).unwrap();
        r.join(&hello("Eve", "")).unwrap();
        assert!(r.console("players").text.contains("1: Adam (Owner)"));
        assert!(r
            .console("say hi all")
            .actions
            .contains(&Action::Send(To::All, ServerMsg::Notice("hi all".into()))));
        assert!(r.console("say").actions.is_empty());
        let k = r.console("kick eve");
        assert!(k.actions.contains(&Action::Close(2)));
        assert_eq!(r.player_count(), 1);
        assert!(r.console("kick nobody").text.contains("no player"));
        r.console("pause");
        assert_eq!(r.clock(), (true, 1));
        r.console("speed 2");
        assert_eq!(r.clock(), (false, 2));
        assert!(r.console("speed 7").text.contains("must be"));
        assert!(r.console("frobnicate").text.contains("unknown"));
        assert!(r.console("stop").stop);
        assert!(r.console("help").text.contains("Usage"));
        assert_eq!(r.console("   "), ConsoleResult::default());
    }

    #[test]
    fn same_secret_checks_everything() {
        assert!(same_secret("", ""));
        assert!(same_secret("abc", "abc"));
        assert!(!same_secret("abc", "abd"));
        assert!(!same_secret("abc", "ab"));
        assert!(!same_secret("", "x"));
    }

    use std::sync::{Arc, Mutex};

    #[derive(Default)]
    struct Spy {
        saves: usize,
        snaps: usize,
    }
    struct SpyBackend(Arc<Mutex<Spy>>);
    impl Backend for SpyBackend {
        fn apply(&mut self, _: PlayerId, _: &Command) -> Result<Option<String>, String> {
            Ok(None)
        }
        fn snapshot(&mut self) -> Option<Vec<u8>> {
            self.0.lock().unwrap().snaps += 1;
            Some(vec![7; busmanager_proto::SNAPSHOT_CHUNK + 5])
        }
        fn save(&mut self) -> Result<Option<String>, String> {
            self.0.lock().unwrap().saves += 1;
            Ok(Some("saved".into()))
        }
    }

    fn spy_room(autosave_min: u32, sync_secs: u32) -> (Room, Arc<Mutex<Spy>>) {
        let spy = Arc::new(Mutex::new(Spy::default()));
        let r = Room::new(
            Config {
                autosave_min,
                sync_secs,
                ..cfg()
            },
            Box::new(SpyBackend(spy.clone())),
        );
        (r, spy)
    }

    fn snapshot_pieces(actions: &[Action]) -> usize {
        actions
            .iter()
            .filter(|a| matches!(a, Action::Send(_, ServerMsg::Snapshot { .. })))
            .count()
    }

    #[test]
    fn a_joining_player_gets_the_world_in_pieces() {
        let (mut r, _) = spy_room(5, 10);
        let (_, out) = r.join(&hello("A", "")).unwrap();
        assert_eq!(snapshot_pieces(&out), 2);
        // Only to the joiner, and before anybody hears of them.
        assert!(out
            .iter()
            .filter(|a| matches!(a, Action::Send(_, ServerMsg::Snapshot { .. })))
            .all(|a| matches!(a, Action::Send(To::One(1), _))));
        // A lobby-only backend has nothing to send.
        let (_, out) = room().join(&hello("A", "")).unwrap();
        assert_eq!(snapshot_pieces(&out), 0);
    }

    #[test]
    fn snapshots_go_out_on_a_timer_and_only_when_something_changed() {
        let (mut r, spy) = spy_room(0, 10);
        r.join(&hello("A", "")).unwrap();
        r.handle(1, ClientMsg::Command(Command::SetPaused(true)));
        let joined = spy.lock().unwrap().snaps;
        // Paused and nothing new since the command: the timer passes, a snapshot goes out once
        // (the command made it dirty) ...
        assert_eq!(snapshot_pieces(&r.tick(11.0)), 2);
        // ... and not again while nothing changes.
        assert_eq!(snapshot_pieces(&r.tick(11.0)), 0);
        assert_eq!(spy.lock().unwrap().snaps, joined + 1);
        // A running game changes all the time.
        r.handle(1, ClientMsg::Command(Command::SetPaused(false)));
        r.tick(1.0);
        assert_eq!(snapshot_pieces(&r.tick(11.0)), 2);
        // 0 turns the timer off.
        let (mut r, _) = spy_room(0, 0);
        r.join(&hello("A", "")).unwrap();
        assert_eq!(snapshot_pieces(&r.tick(1000.0)), 0);
    }

    #[test]
    fn saves_on_a_timer_when_empty_on_console_and_at_the_end() {
        let (mut r, spy) = spy_room(1, 0);
        r.join(&hello("A", "")).unwrap();
        r.tick(30.0);
        assert_eq!(spy.lock().unwrap().saves, 0);
        let out = r.tick(31.0);
        assert_eq!(spy.lock().unwrap().saves, 1);
        assert!(out.contains(&Action::Log("saved".into())));
        r.tick(30.0);
        assert_eq!(spy.lock().unwrap().saves, 1);
        assert_eq!(r.console("save").text, "saved");
        assert_eq!(spy.lock().unwrap().saves, 2);
        r.leave(1);
        assert_eq!(spy.lock().unwrap().saves, 3);
        r.shutdown();
        assert_eq!(spy.lock().unwrap().saves, 4);
        // Nobody is here: time does not run and nothing is written by the timer.
        r.tick(1000.0);
        assert_eq!(spy.lock().unwrap().saves, 4);
        // A lobby has nothing to save and says so.
        assert!(room().console("save").text.contains("no game world"));
    }
}
