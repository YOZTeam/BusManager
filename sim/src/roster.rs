//! The roster: which buses and drivers work on which line and shift.

use std::collections::{HashMap, HashSet};

use bevy_ecs::prelude::*;
use bevy_math::*;
use serde::{Deserialize, Serialize};

use crate::{
    fleet::{Catalog, Category, Fleet, FleetBus},
    ops::{Shift, Staff},
};

pub const ALL_SHIFTS: u8 = 0b111;

pub fn bit(s: Shift) -> u8 {
    match s {
        Shift::Early => 1,
        Shift::Late => 2,
        Shift::Night => 4,
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug, Default)]
pub enum Group {
    #[default]
    All,
    Only(CatKey),
}

/// `Category` without needing it to be serialisable elsewhere.
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub enum CatKey {
    Minibus,
    Solo,
    Doubledecker,
    Articulated,
}

impl CatKey {
    pub fn of(c: Category) -> Self {
        match c {
            Category::Minibus => CatKey::Minibus,
            Category::Solo => CatKey::Solo,
            Category::Doubledecker => CatKey::Doubledecker,
            Category::Articulated => CatKey::Articulated,
        }
    }
}

impl Group {
    pub fn allows(self, c: Category) -> bool {
        match self {
            Group::All => true,
            Group::Only(k) => k == CatKey::of(c),
        }
    }

    pub fn from_index(i: u8) -> Group {
        match i {
            1 => Group::Only(CatKey::Minibus),
            2 => Group::Only(CatKey::Solo),
            3 => Group::Only(CatKey::Doubledecker),
            4 => Group::Only(CatKey::Articulated),
            _ => Group::All,
        }
    }

    pub fn index(self) -> u8 {
        match self {
            Group::All => 0,
            Group::Only(CatKey::Minibus) => 1,
            Group::Only(CatKey::Solo) => 2,
            Group::Only(CatKey::Doubledecker) => 3,
            Group::Only(CatKey::Articulated) => 4,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Group::All => "All",
            Group::Only(CatKey::Minibus) => "Minibus",
            Group::Only(CatKey::Solo) => "Solo",
            Group::Only(CatKey::Doubledecker) => "Double-decker",
            Group::Only(CatKey::Articulated) => "Artic.",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Depots,
    Buses,
    Lines,
}

#[derive(Resource, Default)]
pub struct Roster {
    /// Shifts a depot operates (missing = all).
    pub depot_shifts: HashMap<usize, u8>,
    /// Shifts a bus may run (missing = all).
    pub bus_shifts: HashMap<u32, u8>,
    /// Fixed driver of a bus (missing = any free driver).
    pub bus_driver: HashMap<u32, u32>,
    pub line_group: HashMap<usize, Group>,
    pub open: bool,
    pub tab: Tab,
    pub page: usize,
    pub version: u32,
}

pub const PER_PAGE: usize = 7;

impl Roster {
    pub fn depot_mask(&self, home: usize) -> u8 {
        self.depot_shifts.get(&home).copied().unwrap_or(ALL_SHIFTS)
    }

    pub fn bus_mask(&self, bus: u32) -> u8 {
        self.bus_shifts.get(&bus).copied().unwrap_or(ALL_SHIFTS)
    }

    pub fn group(&self, line: usize) -> Group {
        self.line_group.get(&line).copied().unwrap_or_default()
    }

    /// The bus may run a trip at `minute` (its own shifts and its depot's shifts).
    pub fn shift_ok(&self, b: &FleetBus, minute: u32) -> bool {
        let mask = self.bus_mask(b.id) & self.depot_mask(b.home);
        Shift::ALL
            .iter()
            .any(|s| mask & bit(*s) != 0 && s.contains(minute))
    }

    pub fn toggle(mask: u8, s: Shift) -> u8 {
        mask ^ bit(s)
    }
}

pub enum Pick {
    Found(u32, u32),
    NoBus,
    /// Buses are ready but not allowed (shift or group).
    NotAllowed,
    NoDriver,
}

/// A ready bus of `line` and a driver for a trip at `minute`, following the roster.
pub fn pick(
    fleet: &Fleet,
    staff: &Staff,
    roster: &Roster,
    catalog: &Catalog,
    line: usize,
    minute: u32,
) -> Pick {
    let group = roster.group(line);
    let reserved: HashSet<u32> = roster.bus_driver.values().copied().collect();
    let mut any_ready = false;
    let mut any_allowed = false;
    for b in fleet.ready_list(line) {
        any_ready = true;
        let cat = catalog.0.get(b.spec).map(|s| s.category);
        if !roster.shift_ok(b, minute) || cat.is_some_and(|c| !group.allows(c)) {
            continue;
        }
        any_allowed = true;
        let free = |d: &crate::ops::Driver| d.bus.is_none() && d.shift.contains(minute);
        let driver = match roster.bus_driver.get(&b.id).and_then(|d| staff.get(*d)) {
            Some(d) => free(d).then_some(d.id),
            None => staff
                .drivers
                .iter()
                .filter(|d| free(d) && !reserved.contains(&d.id))
                .max_by_key(|d| d.skill)
                .map(|d| d.id),
        };
        if let Some(d) = driver {
            return Pick::Found(b.id, d);
        }
    }
    if !any_ready {
        Pick::NoBus
    } else if !any_allowed {
        Pick::NotAllowed
    } else {
        Pick::NoDriver
    }
}

/// Lines a bus may be assigned to under the groups (used when a bus is added to a line).
pub fn bus_fits_line(roster: &Roster, cat: Category, line: usize) -> bool {
    roster.group(line).allows(cat)
}

// --- Saving ------------------------------------------------------------------------------------------

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct RosterSave {
    #[serde(default)]
    pub depot_shifts: Vec<(usize, u8)>,
    #[serde(default)]
    pub bus_shifts: Vec<(u32, u8)>,
    #[serde(default)]
    pub bus_driver: Vec<(u32, u32)>,
    #[serde(default)]
    pub line_group: Vec<(usize, Group)>,
}

pub fn collect(r: &Roster) -> RosterSave {
    RosterSave {
        depot_shifts: r.depot_shifts.iter().map(|(a, b)| (*a, *b)).collect(),
        bus_shifts: r.bus_shifts.iter().map(|(a, b)| (*a, *b)).collect(),
        bus_driver: r.bus_driver.iter().map(|(a, b)| (*a, *b)).collect(),
        line_group: r.line_group.iter().map(|(a, b)| (*a, *b)).collect(),
    }
}

pub fn restore(s: &RosterSave) -> Roster {
    Roster {
        depot_shifts: s.depot_shifts.iter().copied().collect(),
        bus_shifts: s.bus_shifts.iter().copied().collect(),
        bus_driver: s.bus_driver.iter().copied().collect(),
        line_group: s.line_group.iter().copied().collect(),
        ..Roster::default()
    }
}
