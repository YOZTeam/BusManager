//! Ticket inspectors: staff, fines and the chance to catch riders without a ticket.

use crate::contracts::{Contracts, Kind};
use bevy_ecs::prelude::*;
use bevy_math::*;
use serde::{Deserialize, Serialize};

pub const MAX_OWN: u32 = 8;
/// Inspectors a security company supplies.
pub const CONTRACT_STAFF: u32 = 9;
/// Inspectors travel in groups of 3 to 5; the whole group checks one bus.
pub const GROUP_MIN: u32 = 3;
/// Daily wage of an own inspector.
pub const WAGE: f64 = 28.0;
/// Fine for riding without a ticket.
pub const FINE: f64 = 35.0;
/// How long an inspector stays on one bus (game minutes).
pub const RIDE_MIN: f64 = 75.0;
/// Pause before the next inspector boards (game minutes).
pub const GAP_MIN: f64 = 20.0;

#[derive(Resource, Default)]
pub struct Inspectors {
    /// Inspectors the company employs.
    pub own: u32,
    pub checks: u32,
    pub fines: f64,
    pub next_board: f64,
    pub last_day: u64,
}

impl Inspectors {
    /// Inspectors available: our own plus those of the security companies we hired.
    pub fn capacity(&self, con: &Contracts) -> u32 {
        self.own
            + CONTRACT_STAFF
                * con
                    .active
                    .iter()
                    .filter(|c| c.kind == Kind::Inspectors)
                    .count() as u32
    }

    /// Ticket income bonus of the own inspectors.
    pub fn income_bonus(&self) -> f32 {
        self.own as f32 * 0.01
    }
}

/// Size of the group that boards at `now`: 3 to 5.
pub fn group_size(now: f64) -> u32 {
    GROUP_MIN + ((now as u64).wrapping_mul(0x9E37_79B9) >> 7) as u32 % 3
}

/// Fines caught by a group during one ride: a few percent of the riders on board, more with more
/// inspectors.
pub fn catch(load: f32, size: u32) -> f64 {
    ((load * 0.015 * size as f32).round() as f64).max(1.0) * FINE
}

// --- Saving ------------------------------------------------------------------------------------------

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct InspectSave {
    #[serde(default)]
    pub own: u32,
    #[serde(default)]
    pub checks: u32,
    #[serde(default)]
    pub fines: f64,
}

pub fn collect(i: &Inspectors) -> InspectSave {
    InspectSave {
        own: i.own,
        checks: i.checks,
        fines: i.fines,
    }
}

pub fn restore(s: &InspectSave) -> Inspectors {
    Inspectors {
        own: s.own.min(MAX_OWN),
        checks: s.checks,
        fines: s.fines,
        ..Default::default()
    }
}
