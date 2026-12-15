//! The rules of Bus Manager without windows, graphics or UI. The game and the dedicated server both
//! run this crate, so a co-op game plays the same on every computer.
//!
//! Moving in stages (see `docs/MULTIPLAYER.md`): leaf modules first, then the rules of each command
//! group, then the systems that advance time.

#![allow(
    clippy::type_complexity,
    clippy::field_reassign_with_default,
    clippy::too_many_arguments
)]

pub mod buildcmd;
pub mod company;
pub mod companycmd;
pub mod contracts;
pub mod core;
pub mod crew;
pub mod demand;
pub mod dispatch;
pub mod extdepot;
pub mod finance;
pub mod fleet;
pub mod fleetcmd;
pub mod host;
pub mod inspect;
pub mod layout;
pub mod linecmd;
pub mod lines;
pub mod market;
pub mod modes;
pub mod moneycmd;
pub mod movement;
pub mod ops;
pub mod osm;
pub mod reply;
pub mod research;
pub mod reviews;
pub mod roster;
pub mod savegame;
pub mod session;
pub mod social;
pub mod staffcmd;
pub mod stations;
pub mod stock;
pub mod stoprules;
pub mod stopup;
pub mod util;
