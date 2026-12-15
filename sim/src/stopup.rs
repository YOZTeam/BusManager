//! Stop upgrades: shelter, benches and lighting, live information display.

use std::collections::HashMap;

use bevy_ecs::prelude::*;

use crate::{core::Economy, util::fmt_money};

/// (name, price, extra riders, people the platform holds, upkeep per month) for levels 1..=3.
pub const LEVELS: [(&str, f64, f32, f32, f64); 3] = [
    ("Shelter", 800.0, 1.10, 80.0, 15.0),
    ("Benches and lighting", 1_500.0, 1.20, 100.0, 30.0),
    ("Live info display", 3_000.0, 1.35, 130.0, 60.0),
];
/// People a plain stop holds.
pub const BASE_CAP: f32 = 60.0;

#[derive(Resource, Default)]
pub struct StopUpgrades {
    /// Level of each upgraded stop (1..=3).
    pub levels: HashMap<usize, u8>,
}

impl StopUpgrades {
    pub fn level(&self, stop: usize) -> u8 {
        self.levels.get(&stop).copied().unwrap_or(0)
    }

    /// Rider multiplier of a stop.
    pub fn demand_mult(&self, stop: usize) -> f32 {
        match self.level(stop) {
            0 => 1.0,
            l => LEVELS[l as usize - 1].2,
        }
    }

    /// People the platform holds.
    pub fn cap(&self, stop: usize) -> f32 {
        match self.level(stop) {
            0 => BASE_CAP,
            l => LEVELS[l as usize - 1].3,
        }
    }

    /// Paid every 30th game day.
    pub fn monthly_cost(&self) -> f64 {
        self.levels
            .values()
            .map(|&l| LEVELS[l as usize - 1].4)
            .sum()
    }

    pub fn describe(&self, stop: usize) -> Option<String> {
        match self.level(stop) {
            0 => None,
            l => Some(format!("{} (level {l})", LEVELS[l as usize - 1].0)),
        }
    }
}

/// Buys the next level of a stop. Returns a message for the player.
pub fn buy_next(up: &mut StopUpgrades, eco: &mut Economy, stop: usize, name: &str) -> String {
    let next = up.level(stop) as usize;
    let Some(&(level, price, ..)) = LEVELS.get(next) else {
        return "This stop is fully upgraded".to_string();
    };
    if eco.money < price {
        return format!("{level} costs {}", fmt_money(price));
    }
    eco.money -= price;
    up.levels.insert(stop, next as u8 + 1);
    format!("{name} upgraded: {level}")
}

pub fn collect(up: &StopUpgrades) -> Vec<(usize, u8)> {
    let mut v: Vec<_> = up.levels.iter().map(|(a, b)| (*a, *b)).collect();
    v.sort();
    v
}

pub fn restore(list: &[(usize, u8)], stops: usize) -> StopUpgrades {
    StopUpgrades {
        levels: list
            .iter()
            .filter(|(s, l)| *s < stops && (1..=3).contains(l))
            .copied()
            .collect(),
    }
}
