//! Own bus stations: rules and data (placing and the map markers are in the game).

use bevy_ecs::prelude::*;
use bevy_math::*;

use crate::{
    core::{DestWeights, StopQueues},
    osm::{MapData, Stop},
};

pub const BUILD_COST: f64 = 600.0;
/// Charged every 30th game day, per own station.
pub const MONTHLY_COST: f64 = 90.0;
/// Share of the build price and of the stop upgrades paid back when you demolish a station.
pub const REFUND_SHARE: f64 = 0.5;

/// Money back for demolishing a station that has `level` stop upgrades.
pub fn refund(level: u8) -> f64 {
    let upgrades: f64 = crate::stopup::LEVELS
        .iter()
        .take(level as usize)
        .map(|l| l.1)
        .sum();
    ((BUILD_COST + upgrades) * REFUND_SHARE).round()
}

/// Closer than this (meters) to another stop is not allowed.
pub const MIN_GAP: f32 = 40.0;

/// A station the player built.
pub struct OwnStation {
    pub pos: Vec2,
    pub name: String,
    /// Index in `MapData::stops` (kept forever, also after demolishing).
    pub stop: usize,
    pub gone: bool,
}

#[derive(Resource, Default)]
pub struct Stations {
    /// The stations the player built, in the order they were built (demolished ones stay listed).
    pub own: Vec<OwnStation>,
    pub placing: bool,
}

impl Stations {
    pub fn monthly_cost(&self) -> f64 {
        self.own.iter().filter(|o| !o.gone).count() as f64 * MONTHLY_COST
    }
}

/// Switches a station off: no demand, no destination, no marker. The stop keeps its number.
pub fn tombstone(map: &mut MapData, queues: &mut StopQueues, weights: &mut DestWeights, i: usize) {
    map.stops[i].demand = 0.0;
    queues.waiting[i] = 0.0;
    queues.by_dest[i].iter_mut().for_each(|v| *v = 0.0);
    *weights = DestWeights(
        crate::demand::build(&map.stops)
            .into_iter()
            .map(|c| c.weight)
            .collect(),
    );
}

/// Adds a stop at a road node near `pos` and refreshes the passenger model. Returns its index.
pub fn add_station(
    map: &mut MapData,
    queues: &mut StopQueues,
    weights: &mut DestWeights,
    pos: Vec2,
    name: String,
) -> Option<usize> {
    let (node, npos) = map.nearest_node(pos, 120.0)?;
    let demand = map.demand_near(npos);
    map.stops.push(Stop {
        osm_id: -(map.stops.len() as i64) - 1,
        name,
        pos: npos,
        node,
        demand,
    });
    let old = std::mem::take(&mut queues.waiting);
    let fresh = StopQueues::new(&map.stops);
    *queues = fresh;
    for (i, w) in old.iter().enumerate() {
        // Riders already waiting stay (spread evenly over the stop's destinations).
        queues.waiting[i] = *w;
        let n = queues.by_dest[i].len().max(1) as f32;
        for v in queues.by_dest[i].iter_mut() {
            *v = *w / n;
        }
    }
    *weights = DestWeights(
        crate::demand::build(&map.stops)
            .into_iter()
            .map(|c| c.weight)
            .collect(),
    );
    Some(map.stops.len() - 1)
}

/// No other stop within `MIN_GAP` meters of this road point.
pub fn is_free(map: &MapData, npos: Vec2) -> bool {
    map.stops
        .iter()
        .all(|s| s.removed() || s.pos.distance(npos) >= MIN_GAP)
}

/// Loading a save: puts the player's stations back before any line is rebuilt.
pub fn restore(world: &mut World, map: &mut MapData, list: &[(f32, f32, String)], gone: &[usize]) {
    let mut st = Stations::default();
    let mut queues = world.remove_resource::<StopQueues>().unwrap_or_default();
    let mut weights = world.remove_resource::<DestWeights>().unwrap_or_default();
    for (k, (x, y, name)) in list.iter().enumerate() {
        if let Some(i) = add_station(
            map,
            &mut queues,
            &mut weights,
            Vec2::new(*x, *y),
            name.clone(),
        ) {
            let demolished = gone.contains(&k);
            if demolished {
                tombstone(map, &mut queues, &mut weights, i);
            }
            st.own.push(OwnStation {
                pos: map.stops[i].pos,
                name: name.clone(),
                stop: i,
                gone: demolished,
            });
        }
    }
    world.insert_resource(queues);
    world.insert_resource(weights);
    world.insert_resource(st);
}
