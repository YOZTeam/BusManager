//! External depots: rules and data (placing, screens and the hall view are in the game).

use bevy_ecs::prelude::*;
use bevy_math::*;
use serde::{Deserialize, Serialize};

use std::sync::{mpsc::Receiver, Mutex};

use petgraph::graph::NodeIndex;

use crate::{ops::DepotSite, osm::MapData};

/// Index of the "External depots" research.
pub const TECH: usize = 5;
/// Price of a new depot, including its first `BLOCK` stands.
pub const BUILD_COST: f64 = 8_000.0;
/// Stands are bought in blocks.
pub const BLOCK: u8 = 10;
pub const BLOCK_COST: f64 = 3_000.0;
pub const MAX_STANDS: u8 = 100;
pub const MAX_DEPOTS: usize = 5;
/// Charged every 30th game day: per depot plus per stand.
pub const MONTHLY_DEPOT: f64 = 250.0;
pub const MONTHLY_STAND: f64 = 5.0;
/// Depots closer than this (meters) to each other or to the main depot are not allowed.
pub const MIN_GAP: f32 = 80.0;
pub const NAME_MAX: usize = 24;

pub struct ExtDepot {
    pub name: String,
    /// True while the name is still the automatic "<city> Depot".
    pub auto: bool,
    pub pos: Vec2,
    pub node: NodeIndex,
    pub stands: u8,
}

#[derive(Resource, Default)]
pub struct ExtDepots {
    pub list: Vec<ExtDepot>,
    pub placing: bool,
    pub open: bool,
    pub version: u32,
    /// Depot being renamed and the text typed so far.
    pub renaming: Option<usize>,
    pub buf: String,
    pub lookups: Mutex<Vec<(usize, Receiver<Option<String>>)>>,
}

impl ExtDepots {
    /// "Main depot" for 0, the depot's name for k >= 1.
    pub fn depot_name(&self, home: usize) -> String {
        match home {
            0 => "Main depot".to_string(),
            k => self
                .list
                .get(k - 1)
                .map(|d| d.name.clone())
                .unwrap_or_else(|| "Main depot".to_string()),
        }
    }

    pub fn monthly_cost(&self) -> f64 {
        self.list
            .iter()
            .map(|d| MONTHLY_DEPOT + MONTHLY_STAND * d.stands as f64)
            .sum()
    }

    /// Where buses of depot `home` start and end their trips.
    pub fn site(&self, home: usize, main: &DepotSite) -> DepotSite {
        match home.checked_sub(1).and_then(|k| self.list.get(k)) {
            Some(d) => DepotSite {
                node: d.node,
                pos: d.pos,
            },
            None => *main,
        }
    }

    pub fn stands(&self) -> Vec<u8> {
        self.list.iter().map(|d| d.stands).collect()
    }
}

/// "<City> Depot" for a place name.
pub fn auto_name(city: &str) -> String {
    format!("{city} Depot")
}

// --- Saving ----------------------------------------------------------------------------------------

#[derive(Clone, Serialize, Deserialize)]
pub struct ExtSave {
    pub name: String,
    pub auto: bool,
    pub x: f32,
    pub y: f32,
    pub stands: u8,
}

pub fn collect(ext: &ExtDepots) -> Vec<ExtSave> {
    ext.list
        .iter()
        .map(|d| ExtSave {
            name: d.name.clone(),
            auto: d.auto,
            x: d.pos.x,
            y: d.pos.y,
            stands: d.stands,
        })
        .collect()
}

pub fn restore(map: &MapData, saved: &[ExtSave]) -> ExtDepots {
    let mut ext = ExtDepots::default();
    for s in saved.iter().take(MAX_DEPOTS) {
        let pos = Vec2::new(s.x, s.y);
        if let Some((node, p)) = map.nearest_node(pos, 400.0) {
            ext.list.push(ExtDepot {
                name: s.name.clone(),
                auto: s.auto,
                pos: p,
                node,
                stands: s.stands.clamp(BLOCK, MAX_STANDS),
            });
        }
    }
    ext
}

/// The road node under the cursor where a depot could go.
pub fn spot(
    map: &MapData,
    main: &DepotSite,
    ext: &ExtDepots,
    world: Vec2,
    reach: f32,
) -> Option<(NodeIndex, Vec2)> {
    let (n, p) = map.nearest_node(world, reach)?;
    let free =
        p.distance(main.pos) >= MIN_GAP && ext.list.iter().all(|d| d.pos.distance(p) >= MIN_GAP);
    free.then_some((n, p))
}
