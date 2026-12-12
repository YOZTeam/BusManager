//! Customer reviews: data and the reputation score (writing the reviews and the panel are in the game).

use bevy_ecs::prelude::*;
use bevy_math::*;
use serde::{Deserialize, Serialize};

pub const KEEP: usize = 60;
pub const START_SCORE: f32 = 3.5;

#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Review {
    pub day: u64,
    pub stars: u8,
    pub author: String,
    pub text: String,
}

#[derive(Resource)]
pub struct Reviews {
    pub list: Vec<Review>,
    /// Running average of the stars (recent reviews count more).
    pub score: f32,
    pub total: u32,
    pub open: bool,
    pub version: u32,
    pub last_hour: u64,
    pub last_boarded: u64,
    pub seed: u64,
}

impl Default for Reviews {
    fn default() -> Self {
        Self {
            list: Vec::new(),
            score: START_SCORE,
            total: 0,
            open: false,
            version: 0,
            last_hour: u64::MAX,
            last_boarded: 0,
            seed: 0x2545_F491_4F6C_DD1D,
        }
    }
}

impl Reviews {
    /// Good reviews bring riders, bad ones scare them away: 0.88 (1 star) .. 1.12 (5 stars).
    pub fn demand_mult(&self) -> f32 {
        1.0 + 0.06 * (self.score - 3.0)
    }

    pub fn push(&mut self, r: Review) {
        self.score = self.score * 0.94 + r.stars as f32 * 0.06;
        self.total += 1;
        self.list.push(r);
        let cut = self.list.len().saturating_sub(KEEP);
        self.list.drain(..cut);
        self.version += 1;
    }

    pub fn rand(&mut self) -> f32 {
        // xorshift
        let mut x = self.seed;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.seed = x;
        ((x >> 40) as f32) / (1u64 << 24) as f32
    }

    pub fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        let i = (self.rand() * items.len() as f32) as usize;
        &items[i.min(items.len() - 1)]
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct ReviewsSave {
    #[serde(default)]
    pub list: Vec<Review>,
    #[serde(default)]
    pub score: f32,
    #[serde(default)]
    pub total: u32,
}

pub fn collect(r: &Reviews) -> ReviewsSave {
    ReviewsSave {
        list: r.list.clone(),
        score: r.score,
        total: r.total,
    }
}

pub fn restore(s: &ReviewsSave) -> Reviews {
    let mut r = Reviews::default();
    if s.score > 0.5 {
        r.score = s.score.clamp(1.0, 5.0);
    }
    r.list = s.list.clone();
    r.total = s.total;
    r
}

pub const FIRST: [&str; 16] = [
    "Maya", "Omar", "Lena", "Yusuf", "Sofia", "Karim", "Nora", "Daniel", "Amira", "Tom", "Ines",
    "Hugo", "Layla", "Marco", "Eva", "Samir",
];
pub const LAST: [&str; 14] = [
    "B.", "K.", "M.", "R.", "S.", "T.", "L.", "H.", "D.", "N.", "A.", "F.", "G.", "Z.",
];

/// What riders can talk about, with the sentiment the current state gives it.
pub enum Aspect {
    Crowd(usize, f32),
    Clean(String, f32),
    Condition(String, f32),
    Price(String, f64),
    Comfort(String),
    Shelter(usize),
    Equip(String, u8),
    Bare(String, u8),
    Worn(String, u8),
}
