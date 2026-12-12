//! Shared core types of the simulation: tuning constants, the company's money, waiting passengers.

use bevy_ecs::prelude::*;
use bevy_time::{Real, Time};

use crate::demand;
use crate::osm;

// --- Economy tuning ---------------------------------------------------------
pub const START_MONEY: f64 = 18_000.0;
pub const BUS_SPEED: f32 = 36.0; // m/s on the map (game pace: 1 game hour = 6 real minutes)
pub const DWELL_SECONDS: f32 = 3.0;
pub const PASSENGER_RATE: f32 = 0.4; // passengers per real second per unit of stop demand (1 game hour = 6 real minutes)
pub const CLEAN_LOSS_PER_RIDER: f32 = 0.03; // percent
pub const MAX_WAITING: f32 = 60.0;

#[derive(Resource)]
pub struct Economy {
    pub money: f64,
    pub income: f64,
    /// Running costs (fuel/driving, servicing). Buying buses is an investment and not counted.
    pub costs: f64,
    pub boarded: u64,
    pub msg: String,
    pub msg_until: f64,
}

impl Default for Economy {
    fn default() -> Self {
        Self {
            money: START_MONEY,
            income: 0.0,
            costs: 0.0,
            boarded: 0,
            msg: String::new(),
            msg_until: 0.0,
        }
    }
}

impl Economy {
    pub fn say(&mut self, real: &Time<Real>, msg: impl Into<String>) {
        self.msg = msg.into();
        self.msg_until = real.elapsed_secs_f64() + 4.0;
    }
}

/// Waiting passengers per stop (fractional so slow rates accumulate smoothly).
#[derive(Resource, Default)]
pub struct StopQueues {
    /// Total waiting per stop (sum of `by_dest`).
    pub waiting: Vec<f32>,
    /// Destination stops of each stop and how many riders wait for each of them.
    pub dest: Vec<Vec<usize>>,
    pub by_dest: Vec<Vec<f32>>,
}

impl StopQueues {
    pub fn new(stops: &[osm::Stop]) -> Self {
        let cands = demand::build(stops);
        Self {
            waiting: vec![0.0; stops.len()],
            by_dest: cands.iter().map(|c| vec![0.0; c.dest.len()]).collect(),
            dest: cands.into_iter().map(|c| c.dest).collect(),
        }
    }
}

/// Share of each stop's riders per destination (fixed per map).
#[derive(Resource, Default)]
pub struct DestWeights(pub Vec<Vec<f32>>);

/// Marks everything that belongs to the running game, so it can be cleared when the game ends.
#[derive(Component)]
pub struct GameWorld;
