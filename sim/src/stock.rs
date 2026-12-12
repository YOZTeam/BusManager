//! The parts storage: stock, orders and what the mechanics use (the delivery van is in the game).

use bevy_ecs::prelude::*;
use bevy_math::*;
use serde::{Deserialize, Serialize};

use crate::fleet::{Fleet, Room, PARTS};

pub const KINDS: usize = PARTS.len();
/// An order costs this share of the shop price.
pub const ORDER_FACTOR: f64 = 0.6;
/// A renewal from stock only costs this share of the shop price (the mechanic's time).
pub const LABOUR_FACTOR: f64 = 0.25;
/// How many parts one storage building holds.
pub const CAPACITY_PER_ROOM: u32 = 40;
/// Game minutes from ordering to the van arriving.
pub const DELIVERY_MIN: f64 = 20.0;

#[derive(Clone, Serialize, Deserialize, Debug, Default, PartialEq)]
pub struct PendingOrder {
    pub id: u32,
    pub units: [u32; KINDS],
    /// Game minute at which the van leaves the warehouse and arrives.
    pub due: f64,
    /// A van is on its way (not saved: after loading the van starts again).
    #[serde(skip)]
    pub sent: bool,
}

#[derive(Resource, Default, Clone, Debug)]
pub struct Stock {
    /// Parts in the storage (one unit renews one part fully).
    pub units: [u32; KINDS],
    /// Part of a unit already used up, in percent points (always below 100).
    pub used: [f32; KINDS],
    pub orders: Vec<PendingOrder>,
    pub next_id: u32,
    /// What the player is about to order (not saved).
    pub draft: [u32; KINDS],
    /// Changes when the storage panel must be redrawn.
    pub version: u32,
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct StockSave {
    #[serde(default)]
    pub units: [u32; KINDS],
    #[serde(default)]
    pub used: [f32; KINDS],
    #[serde(default)]
    pub orders: Vec<PendingOrder>,
    #[serde(default)]
    pub next_id: u32,
}

pub fn collect(s: &Stock) -> StockSave {
    StockSave {
        units: s.units,
        used: s.used,
        orders: s.orders.clone(),
        next_id: s.next_id,
    }
}

pub fn restore(s: &StockSave) -> Stock {
    Stock {
        units: s.units,
        used: s.used,
        orders: s.orders.clone(),
        next_id: s.next_id,
        ..Default::default()
    }
}

impl Stock {
    /// Parts kept (and on their way) — what has to fit into the storage.
    pub fn held(&self) -> u32 {
        self.units.iter().sum::<u32>()
            + self
                .orders
                .iter()
                .map(|o| o.units.iter().sum::<u32>())
                .sum::<u32>()
    }

    pub fn capacity(fleet: &Fleet) -> u32 {
        CAPACITY_PER_ROOM * fleet.room_count(Room::Storage) as u32
    }

    pub fn unit_price(k: usize) -> f64 {
        PARTS[k].1 * ORDER_FACTOR
    }

    pub fn draft_units(&self) -> u32 {
        self.draft.iter().sum()
    }

    pub fn draft_cost(&self) -> f64 {
        (0..KINDS)
            .map(|k| self.draft[k] as f64 * Self::unit_price(k))
            .sum()
    }

    /// Percent points of part `k` the stock can still renew.
    pub fn available(&self, k: usize) -> f32 {
        (self.units[k] as f32 * 100.0 - self.used[k]).max(0.0)
    }

    /// Uses up to `points` percent points of part `k` from the stock; returns what was used.
    pub fn take_points(&mut self, k: usize, points: f32) -> f32 {
        let got = points.min(self.available(k)).max(0.0);
        self.used[k] += got;
        while self.used[k] >= 100.0 - 1e-3 && self.units[k] > 0 {
            self.used[k] -= 100.0;
            self.units[k] -= 1;
        }
        if self.units[k] == 0 {
            self.used[k] = 0.0;
        }
        if got > 0.0 {
            self.version += 1;
        }
        got
    }

    /// Puts an order's parts on the shelves and removes the order.
    pub fn deliver(&mut self, id: u32) {
        if let Some(i) = self.orders.iter().position(|o| o.id == id) {
            let o = self.orders.remove(i);
            for k in 0..KINDS {
                self.units[k] += o.units[k];
            }
            self.version += 1;
        }
    }
}
