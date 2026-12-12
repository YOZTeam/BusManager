//! Where things are in the depot yard (the paths buses drive out and in), without any drawing.

#![allow(unused_imports)]
use std::collections::{HashMap, HashSet};

use bevy_ecs::prelude::*;
use bevy_math::*;
use serde::{Deserialize, Serialize};

use crate::fleet::{
    footprint_center, Cell, Fleet, Item, CELL, GRID_COLS, GRID_ROWS, GRID_X0, GRID_Z0,
};

pub const BAY_W: f32 = 5.0;
pub const BAY_L: f32 = 20.0;

/// Centre of the lot (the scene is laid out around it).
pub const LOT_CX: f32 = GRID_X0 + GRID_COLS as f32 * CELL / 2.0;
pub const LOT_CZ: f32 = GRID_Z0 + GRID_ROWS as f32 * CELL / 2.0;
pub const LOT_W: f32 = GRID_COLS as f32 * CELL + 10.0;
pub const LOT_D: f32 = GRID_ROWS as f32 * CELL + 10.0;
/// The side street east of the lot (runs along Z); buses leave north and come back from the north.
pub const STREET_X: f32 = LOT_CX + LOT_W / 2.0 + 14.0;
/// The main street (along X) in front of the depot.
pub const MAIN_Z: f32 = LOT_CZ + LOT_D / 2.0 + 14.0;
/// How far the streets and the city around the depot reach from the lot.
pub const ROAD_REACH: f32 = 240.0;
/// Where buses leave the scene.
pub const FAR_Z: f32 = LOT_CZ - 170.0;

pub fn far_z() -> f32 {
    FAR_Z
}

/// The rows (z positions) on which vehicles can drive along the stands.
pub fn free_lanes(fleet: &Fleet) -> Vec<f32> {
    exit_lanes(fleet)
}

pub fn lane_z(bay: Cell, fleet: &Fleet) -> f32 {
    // Drive forward (+z) to the first free row, then out along it.
    let mut row = bay.1 + Item::Stand.size().1;
    while row < GRID_ROWS && fleet.placed_at((bay.0, row)).is_some() {
        row += 1;
    }
    if row >= GRID_ROWS {
        GRID_Z0 + GRID_ROWS as f32 * CELL + 2.5
    } else {
        GRID_Z0 + (row as f32 + 0.5) * CELL
    }
}

/// Path of a departing bus: out of its bay, along a lane, east to the side street, then north
/// (right-hand traffic) until it leaves the scene.
pub fn exit_path(bay: Cell, fleet: &Fleet) -> Vec<Vec3> {
    let p = bay_pos(bay);
    let z = lane_z(bay, fleet);
    vec![
        p,
        Vec3::new(p.x, 0.0, z),
        Vec3::new(STREET_X + 2.2, 0.0, z),
        Vec3::new(STREET_X + 2.2, 0.0, FAR_Z),
    ]
}

/// Path of a bus coming home: down the side street, along the lane, then reversing into its bay.
pub fn enter_path(bay: Cell, fleet: &Fleet) -> Vec<Vec3> {
    let p = bay_pos(bay);
    let z = lane_z(bay, fleet);
    vec![
        Vec3::new(STREET_X - 2.2, 0.0, FAR_Z),
        Vec3::new(STREET_X - 2.2, 0.0, z),
        Vec3::new(p.x, 0.0, z),
        p,
    ]
}

pub fn path_length(path: &[Vec3]) -> f32 {
    path.windows(2).map(|w| w[0].distance(w[1])).sum()
}

pub fn exit_length(bay: Cell, fleet: &Fleet) -> f32 {
    path_length(&exit_path(bay, fleet))
}

/// Position and heading after driving `dist` metres along `path`.
pub fn follow(path: &[Vec3], mut dist: f32) -> (Vec3, Vec3) {
    let mut heading = Vec3::Z;
    let mut pos = path[0];
    for w in path.windows(2) {
        let seg = w[1] - w[0];
        let len = seg.length();
        heading = seg / len.max(1e-3);
        if dist <= len {
            return (w[0] + heading * dist, heading);
        }
        dist -= len;
        pos = w[1];
    }
    (pos, heading)
}

pub fn bay_pos(bay: Cell) -> Vec3 {
    footprint_center(Item::Stand, bay.0, bay.1)
}

/// The lanes (z positions) on which buses leave the yard.
pub fn exit_lanes(fleet: &Fleet) -> Vec<f32> {
    let mut lanes: Vec<f32> = Vec::new();
    for p in &fleet.placed {
        if p.item == Item::Stand {
            let z = lane_z((p.c, p.r), fleet);
            if !lanes.iter().any(|l| (l - z).abs() < 0.01) {
                lanes.push(z);
            }
        }
    }
    lanes.sort_by(f32::total_cmp);
    lanes
}

/// Distance a bus holds back while it waits for another one (per bus id).
#[derive(Resource, Default)]
pub struct Lags(pub std::collections::HashMap<u32, f32>);

impl Lags {
    /// Seconds a bus has lost waiting, so the dispatcher can let it finish its way out.
    pub fn secs(&self, id: u32) -> f32 {
        self.0.get(&id).copied().unwrap_or(0.0) / crate::dispatch::EXIT_SPEED
    }
}
