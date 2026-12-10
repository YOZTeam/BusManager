//! The language of Bus Manager co-op and multiplayer: what a client may ask for (`Command`), what
//! the server answers (`ServerMsg`) and how both travel (`encode` / `Decoder`, length-prefixed
//! binary frames).
//!
//! Rules every message follows:
//! * Commands are **requests**, never results. The server decides and tells everybody what happened.
//! * Commands are **idempotent where possible** (`SetPaused(true)`, not "toggle"), so a repeated or
//!   late message does no harm.
//! * Nothing here carries a file path, a script or a secret. Every field has a size limit that
//!   [`Command::validate`] and [`ClientMsg::validate`] check before the server looks at it.

use serde::{Deserialize, Serialize};

/// Bumped whenever a message changes shape. Client and server must match exactly.
pub const PROTOCOL_VERSION: u16 = 1;
/// Default TCP port of a Bus Manager server.
pub const DEFAULT_PORT: u16 = 26500;
/// Largest frame (bytes after the length prefix) either side accepts.
pub const MAX_FRAME: usize = 64 * 1024;
pub const MAX_NAME: usize = 24;
pub const MAX_CHAT: usize = 200;
pub const MAX_PLAYERS: usize = 8;
/// Highest game speed (x1 .. x3).
pub const MAX_SPEED: u8 = 3;

/// Number of a player in one session (0 = the Owner, who joined first).
pub type PlayerId = u8;

/// Something a player asks the game to do. The first group of commands (time) is already used by the
/// game; the rest of the actions move over one by one (see docs/MULTIPLAYER.md).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Command {
    /// Pause or resume the shared clock.
    SetPaused(bool),
    /// Resume and set the game speed (1..=MAX_SPEED).
    SetSpeed(u8),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Invalid {
    Speed(u8),
    EmptyName,
    NameTooLong,
    ChatTooLong,
    ChatEmpty,
    ControlCharacters,
}

impl std::fmt::Display for Invalid {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Invalid::Speed(s) => write!(f, "speed {s} is not allowed"),
            Invalid::EmptyName => write!(f, "name is empty"),
            Invalid::NameTooLong => write!(f, "name is too long"),
            Invalid::ChatTooLong => write!(f, "message is too long"),
            Invalid::ChatEmpty => write!(f, "message is empty"),
            Invalid::ControlCharacters => write!(f, "text contains control characters"),
        }
    }
}

impl Command {
    /// Checks the values of the command itself (not whether the player may do it right now).
    pub fn validate(&self) -> Result<(), Invalid> {
        match self {
            Command::SetPaused(_) => Ok(()),
            Command::SetSpeed(s) if (1..=MAX_SPEED).contains(s) => Ok(()),
            Command::SetSpeed(s) => Err(Invalid::Speed(*s)),
        }
    }

    /// Short text for logs (`-debug`).
    pub fn describe(&self) -> String {
        match self {
            Command::SetPaused(true) => "pause".into(),
            Command::SetPaused(false) => "resume".into(),
            Command::SetSpeed(s) => format!("speed x{s}"),
        }
    }
}

/// Client -> server.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ClientMsg {
    Hello {
        protocol: u16,
        name: String,
        /// Empty when the server has no password.
        password: String,
        game_version: String,
    },
    Command(Command),
    Chat(String),
    Ping(u32),
    Bye,
}

/// Why the server refused a player.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Reject {
    /// Different protocol versions: `(server, client)`.
    Protocol(u16, u16),
    WrongPassword,
    Full,
    NameTaken,
    BadName,
    Kicked,
}

/// Server -> client.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ServerMsg {
    Welcome {
        protocol: u16,
        you: PlayerId,
        players: Vec<(PlayerId, String)>,
    },
    Reject(Reject),
    /// A command was accepted and applied; everybody gets this, the sender included.
    Applied {
        by: PlayerId,
        command: Command,
    },
    /// A command was refused (wrong rights, not enough money, ...).
    Denied {
        reason: String,
    },
    Chat {
        from: PlayerId,
        text: String,
    },
    PlayerJoined(PlayerId, String),
    PlayerLeft(PlayerId),
    Pong(u32),
}

impl ClientMsg {
    pub fn validate(&self) -> Result<(), Invalid> {
        match self {
            ClientMsg::Hello { name, .. } => check_name(name),
            ClientMsg::Command(c) => c.validate(),
            ClientMsg::Chat(t) => check_chat(t),
            ClientMsg::Ping(_) | ClientMsg::Bye => Ok(()),
        }
    }
}

pub fn check_name(name: &str) -> Result<(), Invalid> {
    let n = name.trim();
    if n.is_empty() {
        return Err(Invalid::EmptyName);
    }
    if n.chars().count() > MAX_NAME {
        return Err(Invalid::NameTooLong);
    }
    if n.chars().any(char::is_control) {
        return Err(Invalid::ControlCharacters);
    }
    Ok(())
}

pub fn check_chat(text: &str) -> Result<(), Invalid> {
    let t = text.trim();
    if t.is_empty() {
        return Err(Invalid::ChatEmpty);
    }
    if t.chars().count() > MAX_CHAT {
        return Err(Invalid::ChatTooLong);
    }
    if t.chars().any(|c| c.is_control() && c != '\n') {
        return Err(Invalid::ControlCharacters);
    }
    Ok(())
}

#[derive(Debug, PartialEq, Eq)]
pub enum FrameError {
    /// The length prefix is above [`MAX_FRAME`]: the connection must be closed.
    TooLarge(usize),
    /// The bytes are not a valid message of this protocol version.
    Malformed,
}

impl std::fmt::Display for FrameError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FrameError::TooLarge(n) => write!(f, "frame of {n} bytes is too large"),
            FrameError::Malformed => write!(f, "malformed message"),
        }
    }
}

/// One frame: 4 bytes little-endian length, then the message.
pub fn encode<T: Serialize>(msg: &T) -> Result<Vec<u8>, FrameError> {
    let body = postcard::to_stdvec(msg).map_err(|_| FrameError::Malformed)?;
    if body.len() > MAX_FRAME {
        return Err(FrameError::TooLarge(body.len()));
    }
    let mut out = Vec::with_capacity(4 + body.len());
    out.extend_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend_from_slice(&body);
    Ok(out)
}

/// Collects the bytes read from a socket and hands out whole messages.
#[derive(Default)]
pub struct Decoder {
    buf: Vec<u8>,
}

impl Decoder {
    pub fn push(&mut self, bytes: &[u8]) {
        self.buf.extend_from_slice(bytes);
    }

    /// The next complete message, `Ok(None)` when more bytes are needed.
    pub fn next_msg<T: for<'a> Deserialize<'a>>(&mut self) -> Result<Option<T>, FrameError> {
        if self.buf.len() < 4 {
            return Ok(None);
        }
        let len = u32::from_le_bytes([self.buf[0], self.buf[1], self.buf[2], self.buf[3]]) as usize;
        if len > MAX_FRAME {
            return Err(FrameError::TooLarge(len));
        }
        if self.buf.len() < 4 + len {
            return Ok(None);
        }
        let msg = postcard::from_bytes(&self.buf[4..4 + len]).map_err(|_| FrameError::Malformed);
        self.buf.drain(..4 + len);
        msg.map(Some)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hello() -> ClientMsg {
        ClientMsg::Hello {
            protocol: PROTOCOL_VERSION,
            name: "Adam".into(),
            password: String::new(),
            game_version: "0.4.26".into(),
        }
    }

    #[test]
    fn round_trip_in_pieces() {
        let msgs = vec![
            hello(),
            ClientMsg::Command(Command::SetSpeed(2)),
            ClientMsg::Chat("hello".into()),
            ClientMsg::Ping(7),
            ClientMsg::Bye,
        ];
        let mut bytes = Vec::new();
        for m in &msgs {
            bytes.extend(encode(m).unwrap());
        }
        let mut dec = Decoder::default();
        let mut got = Vec::new();
        // Feed one byte at a time: a socket may deliver any split.
        for b in bytes {
            dec.push(&[b]);
            while let Some(m) = dec.next_msg::<ClientMsg>().unwrap() {
                got.push(m);
            }
        }
        assert_eq!(got, msgs);
    }

    #[test]
    fn server_messages_round_trip() {
        let m = ServerMsg::Welcome {
            protocol: PROTOCOL_VERSION,
            you: 0,
            players: vec![(0, "Adam".into()), (1, "Sara".into())],
        };
        let mut dec = Decoder::default();
        dec.push(&encode(&m).unwrap());
        assert_eq!(dec.next_msg::<ServerMsg>().unwrap(), Some(m));
        assert_eq!(dec.next_msg::<ServerMsg>().unwrap(), None);
    }

    #[test]
    fn oversized_length_is_refused() {
        let mut dec = Decoder::default();
        dec.push(&((MAX_FRAME as u32 + 1).to_le_bytes()));
        assert_eq!(
            dec.next_msg::<ClientMsg>(),
            Err(FrameError::TooLarge(MAX_FRAME + 1))
        );
    }

    #[test]
    fn garbage_is_malformed_not_a_panic() {
        let mut dec = Decoder::default();
        dec.push(&[3, 0, 0, 0, 0xff, 0xff, 0xff]);
        assert_eq!(dec.next_msg::<ClientMsg>(), Err(FrameError::Malformed));
        // Truncated data of a valid-looking prefix just waits for more bytes.
        let mut dec = Decoder::default();
        dec.push(&[9, 0, 0, 0, 1]);
        assert_eq!(dec.next_msg::<ClientMsg>(), Ok(None));
    }

    #[test]
    fn random_bytes_never_panic() {
        // Cheap fuzz: a simple generator, many shapes of input.
        let mut x: u32 = 12345;
        for _ in 0..2000 {
            let mut dec = Decoder::default();
            let n = (x % 40) as usize;
            let mut bytes = Vec::new();
            for _ in 0..n {
                x = x.wrapping_mul(1664525).wrapping_add(1013904223);
                bytes.push((x >> 24) as u8);
            }
            dec.push(&bytes);
            let _ = dec.next_msg::<ClientMsg>();
            let _ = dec.next_msg::<ServerMsg>();
        }
    }

    #[test]
    fn validation() {
        assert!(Command::SetSpeed(1).validate().is_ok());
        assert!(Command::SetSpeed(3).validate().is_ok());
        assert_eq!(Command::SetSpeed(0).validate(), Err(Invalid::Speed(0)));
        assert_eq!(Command::SetSpeed(4).validate(), Err(Invalid::Speed(4)));
        assert!(Command::SetPaused(true).validate().is_ok());
        assert_eq!(check_name("  "), Err(Invalid::EmptyName));
        assert_eq!(check_name(&"x".repeat(25)), Err(Invalid::NameTooLong));
        assert_eq!(check_name("a\u{7}b"), Err(Invalid::ControlCharacters));
        assert!(check_name("Adam").is_ok());
        assert_eq!(check_chat(""), Err(Invalid::ChatEmpty));
        assert_eq!(check_chat(&"x".repeat(201)), Err(Invalid::ChatTooLong));
        assert!(check_chat("two\nlines").is_ok());
        assert!(hello().validate().is_ok());
    }
}
