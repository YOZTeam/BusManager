//! The second-hand bus market.

use bevy_ecs::prelude::*;
use bevy_math::*;

use crate::fleet::Paint;

#[derive(Clone, Debug)]
pub struct Used {
    /// Unique among today's offers (and the next days'): what a buy command refers to.
    pub id: u32,
    pub spec: usize,
    pub fuel: f32,
    pub condition: f32,
    pub clean: f32,
    pub paint: Paint,
    pub price: f64,
}

#[derive(Resource, Default)]
pub struct Market {
    pub day: u64,
    pub ready: bool,
    pub items: Vec<Used>,
    pub version: u32,
}
