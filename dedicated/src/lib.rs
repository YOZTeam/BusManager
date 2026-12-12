//! The Bus Manager dedicated server: who is connected, what they may do, and the sockets.
//!
//! `room` has the rules and no network; `net` has the sockets and no rules.

pub mod config;
pub mod net;
pub mod room;
pub mod world;

pub use config::{parse, Config, Parsed};
pub use net::Server;
pub use room::{Backend, NoWorld, Room};
