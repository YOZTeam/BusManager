//! Researches and the map tiles they open (rules and data; the screens are in the game).

use crate::{core::Economy, ops::GameClock};
use bevy_ecs::prelude::*;
use bevy_math::*;
use bevy_time::{Real, Time};

pub struct Tech {
    pub name: &'static str,
    pub blurb: &'static str,
    pub cost: f64,
    pub days: f64,
    /// Index of the tech that has to be finished first.
    pub needs: Option<usize>,
    /// Index into `CATEGORIES`.
    pub cat: usize,
}

pub const CATEGORIES: [&str; 3] = ["Depot", "Operations", "Growth"];

/// Unlocks the Timetable menu.
pub const TIMETABLES: usize = 6;

pub const TECHS: [Tech; 7] = [
    Tech {
        name: "Lot expansion I",
        blurb: "Turns the next strip of green land into depot area (then buy it)",
        cost: 3_000.0,
        days: 2.0,
        needs: None,
        cat: 0,
    },
    Tech {
        name: "Lot expansion II",
        blurb: "Turns the rest of the green land into depot area (then buy it)",
        cost: 6_000.0,
        days: 4.0,
        needs: Some(0),
        cat: 0,
    },
    Tech {
        name: "Efficient engines",
        blurb: "Your buses use 10% less fuel",
        cost: 3_500.0,
        days: 3.0,
        needs: None,
        cat: 1,
    },
    Tech {
        name: "Driver training",
        blurb: "Driver wages are 8% lower",
        cost: 4_000.0,
        days: 3.0,
        needs: None,
        cat: 1,
    },
    Tech {
        name: "City marketing",
        blurb: "15% more passengers at your stops",
        cost: 5_000.0,
        days: 4.0,
        needs: None,
        cat: 2,
    },
    Tech {
        name: "External depots",
        blurb: "Build extra depots (indoor parking, up to 100 stands each) anywhere on your map",
        cost: 12_000.0,
        days: 6.0,
        needs: Some(1),
        cat: 0,
    },
    Tech {
        name: "Timetables",
        blurb: "Unlocks the Timetable menu: shifts per depot and bus, fixed drivers and bus groups per line",
        cost: 2_500.0,
        days: 2.0,
        needs: None,
        cat: 1,
    },
];

/// Indices of the techs with an effect on the simulation.
pub const ENGINES: usize = 2;
pub const TRAINING: usize = 3;
pub const MARKETING: usize = 4;

/// Farthest a tile can be from the home tile, in tiles, along either axis.
pub const GRID_MAX: i32 = 99;

/// Tile `k` (1-based) of the arm going `d` (0 North, 1 East, 2 South, 3 West) from the home tile.
/// Old saves stored their researched tiles this way.
pub fn dir_tile(d: usize, k: u8) -> (i32, i32) {
    let k = k as i32;
    match d {
        0 => (0, k),
        1 => (k, 0),
        2 => (0, -k),
        _ => (-k, 0),
    }
}

/// Cost and duration of the next tile research when `n` tiles are already researched.
pub fn dir_cost(n: usize) -> f64 {
    4_000.0 + 600.0 * n.min(60) as f64
}

pub fn dir_days(n: usize) -> f64 {
    (2.0 + 0.25 * n as f64).min(14.0)
}

/// Whether tile `t` may be researched now: it touches the home tile or an opened tile.
pub fn can_research(r: &Research, t: (i32, i32)) -> bool {
    if t == (0, 0) || t.0.abs() > GRID_MAX || t.1.abs() > GRID_MAX || r.grid.contains(&t) {
        return false;
    }
    [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|(dx, dy)| {
        let n = (t.0 + dx, t.1 + dy);
        n == (0, 0) || r.grid.contains(&n)
    })
}

/// Compass name of a tile relative to home, e.g. "2 east, 1 north".
pub fn tile_label(t: (i32, i32)) -> String {
    let mut parts = Vec::new();
    if t.1 != 0 {
        parts.push(format!(
            "{} {}",
            t.1.abs(),
            if t.1 > 0 { "north" } else { "south" }
        ));
    }
    if t.0 != 0 {
        parts.push(format!(
            "{} {}",
            t.0.abs(),
            if t.0 > 0 { "east" } else { "west" }
        ));
    }
    if parts.is_empty() {
        "home tile".into()
    } else {
        parts.join(", ")
    }
}

#[derive(Resource, Default)]
pub struct Research {
    pub done: [bool; TECHS.len()],
    /// Tech being researched and the game minute it finishes.
    pub active: Option<(usize, f64)>,
    /// Map tiles researched so far (home tile excluded).
    pub grid: Vec<(i32, i32)>,
    /// Tile being researched and the game minute it finishes.
    pub tile_active: Option<((i32, i32), f64)>,
    /// Tile picked on the little map (preview).
    pub selected: Option<(i32, i32)>,
    pub open: bool,
    /// Selected category tab.
    pub tab: usize,
    /// Bumped when anything changes (the UI rebuilds).
    pub version: u32,
}

impl Research {
    /// Research needed before the lot can go from `level` to `level + 1`.
    pub fn lot_unlocked(&self, level: usize) -> bool {
        self.done.get(level).copied().unwrap_or(true)
    }

    pub fn fuel_mult(&self) -> f32 {
        if self.done[ENGINES] {
            0.9
        } else {
            1.0
        }
    }

    pub fn wage_mult(&self) -> f64 {
        if self.done[TRAINING] {
            0.92
        } else {
            1.0
        }
    }

    pub fn demand_mult(&self) -> f32 {
        if self.done[MARKETING] {
            1.15
        } else {
            1.0
        }
    }

    /// Old saves: everything that was already bought counts as researched.
    pub fn from_lot_level(level: u8) -> Self {
        let mut r = Self::default();
        for i in 0..(level as usize).min(TECHS.len()) {
            r.done[i] = true;
        }
        r
    }
}

#[derive(Default)]
pub enum ExpState {
    #[default]
    Idle,
    Downloading,
    Error(String),
}

pub fn research_tick(
    mut research: ResMut<Research>,
    clock: Res<GameClock>,
    mut eco: ResMut<Economy>,
    real: Res<Time<Real>>,
) {
    if let Some((i, end)) = research.active {
        if clock.abs >= end {
            research.done[i] = true;
            research.active = None;
            research.version += 1;
            eco.say(&real, format!("Research finished: {}", TECHS[i].name));
        }
    }
    if let Some((t, end)) = research.tile_active {
        if clock.abs >= end {
            research.grid.push(t);
            research.tile_active = None;
            research.version += 1;
            eco.say(
                &real,
                format!(
                    "Research finished: map tile {} (downloading)",
                    tile_label(t)
                ),
            );
        }
    }
}
