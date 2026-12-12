//! The bus lines of the company and how they are built from planned stops.

use std::sync::Arc;

use bevy_color::Color;
use bevy_ecs::prelude::*;
use bevy_math::*;
use busmanager_proto::Waypoint;
use serde::{Deserialize, Serialize};

use crate::{
    ops::{DepotSite, Timetable},
    osm::{MapData, Route},
};

/// A planned stop or waypoint as it is saved with a line (so the line can be rebuilt on loading).
#[derive(Clone, Serialize, Deserialize)]
pub enum SavedWp {
    Stop { idx: usize, x: f32, y: f32 },
    Via { x: f32, y: f32 },
}

impl From<Waypoint> for SavedWp {
    fn from(w: Waypoint) -> Self {
        match w {
            Waypoint::Stop { index, x, y } => SavedWp::Stop {
                idx: index as usize,
                x,
                y,
            },
            Waypoint::Via { x, y } => SavedWp::Via { x, y },
        }
    }
}

impl From<&SavedWp> for Waypoint {
    fn from(w: &SavedWp) -> Self {
        match *w {
            SavedWp::Stop { idx, x, y } => Waypoint::Stop {
                index: idx as u32,
                x,
                y,
            },
            SavedWp::Via { x, y } => Waypoint::Via { x, y },
        }
    }
}

pub struct BusLine {
    pub name: String,
    pub route: Arc<Route>,
    pub color: Color,
    pub timetable: Timetable,
    /// Road path depot -> first stop and back (None when the road network does not connect them).
    pub depot_leg: Option<Vec<Vec2>>,
    pub home_leg: Option<Vec<Vec2>>,
    pub depot_len: f32,
    pub income: f64,
    pub cost: f64,
    /// Ticket price on this line.
    pub fare: f64,
    /// Scheduled time and terminus flag of every stop visit (see `lineedit`).
    pub rules: Vec<crate::stoprules::StopRule>,
    /// Arrivals at stops with a scheduled time: on time / late.
    pub on_time: u32,
    pub late: u32,
    /// How the line was planned (stops and waypoints), so it can be rebuilt when loading a save.
    pub recipe: Vec<SavedWp>,
}

/// Builds a line from planned items: route along roads plus the legs to and from the depot.
pub fn build_line(
    map: &MapData,
    depot: &DepotSite,
    items: &[(petgraph::graph::NodeIndex, Option<usize>)],
    name: String,
    color: Color,
    timetable: Timetable,
    recipe: Vec<SavedWp>,
) -> Option<BusLine> {
    let route = map.route_through(items)?;
    let rules = crate::stoprules::fit(&route, &[]);
    if route.path.len() < 2 {
        return None;
    }
    let first = items.first()?.0;
    let depot_leg = map.leg(depot.node, first);
    let home_leg = map.leg(first, depot.node);
    let depot_len = depot_leg
        .as_ref()
        .map(|p| p.windows(2).map(|w| w[0].distance(w[1])).sum())
        .unwrap_or(0.0);
    Some(BusLine {
        name,
        route: Arc::new(route),
        color,
        timetable,
        depot_leg,
        home_leg,
        depot_len,
        income: 0.0,
        cost: 0.0,
        fare: crate::finance::BASE_FARE,
        rules,
        on_time: 0,
        late: 0,
        recipe,
    })
}

#[derive(Resource, Default)]
pub struct Lines(pub Vec<BusLine>);

/// Seconds a bus needs to leave the depot yard.
pub const EXIT_SECONDS: f32 = 30.0;

impl BusLine {
    /// Game minutes a bus needs from the start of its depot exit until it is at the first stop.
    pub fn lead_minutes(&self) -> f64 {
        let secs = EXIT_SECONDS + self.depot_len / crate::core::BUS_SPEED;
        secs as f64 * crate::ops::TIME_SCALE as f64 / 60.0 + 1.0
    }
}

/// Colour of the i-th line.
pub fn palette(i: usize) -> Color {
    const COLORS: [(u8, u8, u8); 8] = [
        (0xe5, 0x39, 0x35),
        (0x1e, 0x88, 0xe5),
        (0x8e, 0x24, 0xaa),
        (0xfb, 0x8c, 0x00),
        (0x00, 0x89, 0x7b),
        (0xd8, 0x1b, 0x60),
        (0x6d, 0x4c, 0x41),
        (0x3f, 0x51, 0xb5),
    ];
    let (r, g, b) = COLORS[i % COLORS.len()];
    Color::srgb(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0)
}

/// Finds the stop or road point of a saved waypoint again on the (maybe changed) map.
pub fn restore_wp(
    map: &MapData,
    w: &SavedWp,
) -> Option<(petgraph::graph::NodeIndex, Option<usize>)> {
    match *w {
        SavedWp::Stop { idx, x, y } => {
            let p = Vec2::new(x, y);
            let stop = map
                .stops
                .get(idx)
                .filter(|s| s.pos.distance(p) < 1.0)
                .map(|s| (idx, s))
                .or_else(|| {
                    map.stops
                        .iter()
                        .enumerate()
                        .filter(|(_, s)| s.pos.distance(p) < 40.0)
                        .min_by(|a, b| a.1.pos.distance(p).total_cmp(&b.1.pos.distance(p)))
                })?;
            Some((stop.1.node, Some(stop.0)))
        }
        SavedWp::Via { x, y } => map
            .nearest_node(Vec2::new(x, y), 80.0)
            .map(|(n, _)| (n, None)),
    }
}
