//! What is being played: game mode, city and the tiles opened so far.

use bevy_ecs::prelude::*;
use serde::{Deserialize, Serialize};

use crate::core::Economy;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum GameMode {
    Casual,
    #[default]
    Realistic,
    Sandbox,
}

impl GameMode {
    pub const ALL: [GameMode; 3] = [GameMode::Casual, GameMode::Realistic, GameMode::Sandbox];

    pub fn label(self) -> &'static str {
        match self {
            GameMode::Casual => "Casual",
            GameMode::Realistic => "Realistic",
            GameMode::Sandbox => "Sandbox",
        }
    }

    pub fn blurb(self) -> &'static str {
        match self {
            GameMode::Casual => {
                "A relaxed start: more money, cheaper drivers and fuel, slower wear, more riders and cheaper loans. No random events."
            }
            GameMode::Realistic => {
                "The full challenge: limited money, full wages and costs, and random events like fuel price surges, rain and road works."
            }
            GameMode::Sandbox => {
                "Unlimited money, no wages, no running costs or wear. Build any network you like, no pressure."
            }
        }
    }

    pub fn start_money(self) -> f64 {
        match self {
            GameMode::Casual => 40_000.0,
            GameMode::Realistic => 18_000.0,
            GameMode::Sandbox => 100_000_000.0,
        }
    }

    pub fn wage_factor(self) -> f64 {
        match self {
            GameMode::Casual => 0.7,
            GameMode::Realistic => 1.0,
            GameMode::Sandbox => 0.0,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Place {
    pub osm_type: String,
    pub osm_id: i64,
    pub display_name: String,
}

/// What is being played: the mode and the city.
#[derive(Resource, Clone)]
pub struct Session {
    pub mode: GameMode,
    pub place: Place,
    /// Neighbouring cities unlocked by research, merged into the same map.
    pub extra: Vec<Place>,
    /// Centre of map tile (0, 0); set when the first tile is opened.
    pub tile_origin: Option<(f64, f64)>,
    /// Map tiles opened by research and merged into the map.
    pub tiles: Vec<(i32, i32)>,
}

/// Sandbox: the bank account never runs dry.
pub fn sandbox_money(session: Res<Session>, mut eco: ResMut<Economy>) {
    if session.mode == GameMode::Sandbox && eco.money < 50_000_000.0 {
        eco.money = GameMode::Sandbox.start_money();
    }
}
