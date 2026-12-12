//! The depot crew: mechanics, researchers, cleaners and service staff, their shifts and wages.

use bevy_ecs::prelude::*;
use bevy_math::*;

use crate::{
    fleet::Room,
    ops::{hhmm, mix, FIRST, LAST},
};

/// Crew ids start here so they never clash with driver ids.
pub const ID_BASE: u32 = 1_000_000;
pub const STEP: u32 = 30;

#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
pub enum Role {
    Mechanic,
    Researcher,
    Cleaner,
    Service,
}

impl Role {
    pub const ALL: [Role; 4] = [
        Role::Mechanic,
        Role::Researcher,
        Role::Cleaner,
        Role::Service,
    ];

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn from_index(i: usize) -> Option<Role> {
        Self::ALL.get(i).copied()
    }

    pub fn plural(self) -> &'static str {
        match self {
            Role::Mechanic => "Mechanics",
            Role::Researcher => "Researchers",
            Role::Cleaner => "Cleaners",
            Role::Service => "Service staff",
        }
    }

    pub fn single(self) -> &'static str {
        match self {
            Role::Mechanic => "Mechanic",
            Role::Researcher => "Researcher",
            Role::Cleaner => "Cleaner",
            Role::Service => "Service worker",
        }
    }

    pub fn job(self) -> &'static str {
        match self {
            Role::Mechanic => "Repair parked buses (needs a workshop)",
            Role::Researcher => "Finish researches faster",
            Role::Cleaner => "Wash parked buses (needs a wash bay)",
            Role::Service => "Refuel parked buses (needs a fuel station)",
        }
    }

    pub fn room(self) -> Option<Room> {
        match self {
            Role::Mechanic => Some(Room::Workshop),
            Role::Cleaner => Some(Room::WashBay),
            Role::Service => Some(Room::FuelStation),
            Role::Researcher => None,
        }
    }

    pub fn default_hours(self) -> (u32, u32) {
        match self {
            Role::Mechanic => (7 * 60, 16 * 60),
            Role::Researcher => (9 * 60, 18 * 60),
            Role::Cleaner => (18 * 60, 2 * 60),
            Role::Service => (6 * 60, 22 * 60),
        }
    }

    pub fn wage(self, skill: u8) -> f64 {
        let (base, step) = match self {
            Role::Mechanic => (40.0, 14.0),
            Role::Researcher => (45.0, 15.0),
            Role::Cleaner => (25.0, 8.0),
            Role::Service => (30.0, 10.0),
        };
        base + step * skill as f64
    }
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Worker {
    pub id: u32,
    pub role: Role,
    pub name: String,
    /// 1..=5: how much work they get done per hour.
    pub skill: u8,
    pub wage: f64,
    /// Depot they work at: 0 = main depot, k = external depot k.
    #[serde(default)]
    pub depot: usize,
}

#[derive(Resource, Clone, Debug, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Crew {
    pub workers: Vec<Worker>,
    pub candidates: Vec<Worker>,
    pub next_id: u32,
    /// Work hours per role (start, end) as minutes of the day; end < start wraps over midnight.
    pub hours: [(u32, u32); 4],
    #[serde(skip)]
    pub version: u32,
}

impl Default for Crew {
    fn default() -> Self {
        let mut hours = [(0, 0); 4];
        for r in Role::ALL {
            hours[r.index()] = r.default_hours();
        }
        Crew {
            workers: Vec::new(),
            candidates: Vec::new(),
            next_id: ID_BASE,
            hours,
            version: 0,
        }
    }
}

/// Is `minute` inside the work hours `(start, end)`? Equal start and end means all day.
pub fn within(hours: (u32, u32), minute: u32) -> bool {
    let (s, e) = hours;
    if s == e {
        true
    } else if s < e {
        minute >= s && minute < e
    } else {
        minute >= s || minute < e
    }
}

impl Crew {
    pub fn on_duty(&self, role: Role, minute: u32) -> bool {
        within(self.hours[role.index()], minute)
    }

    pub fn count(&self, role: Role) -> usize {
        self.workers.iter().filter(|w| w.role == role).count()
    }

    /// Total skill of the workers of `role` who are on duty at `minute`.
    pub fn power(&self, role: Role, minute: u32) -> f32 {
        if !self.on_duty(role, minute) {
            return 0.0;
        }
        self.workers
            .iter()
            .filter(|w| w.role == role)
            .map(|w| w.skill as f32)
            .sum()
    }

    /// Like `power`, for the workers of one depot only.
    pub fn power_at(&self, role: Role, depot: usize, minute: u32) -> f32 {
        if !self.on_duty(role, minute) {
            return 0.0;
        }
        self.workers
            .iter()
            .filter(|w| w.role == role && w.depot == depot)
            .map(|w| w.skill as f32)
            .sum()
    }

    pub fn daily_wages(&self) -> f64 {
        self.workers.iter().map(|w| w.wage).sum()
    }

    pub fn make(&mut self, role: Role, seed: u64) -> Worker {
        let r = mix(seed.wrapping_add(self.next_id as u64 * 104_729));
        let skill = 1 + (mix(r) % 5) as u8;
        let w = Worker {
            id: self.next_id,
            role,
            name: format!(
                "{} {}",
                FIRST[(r % 24) as usize],
                LAST[((r >> 8) % 24) as usize]
            ),
            skill,
            wage: role.wage(skill),
            depot: 0,
        };
        self.next_id += 1;
        w
    }

    /// New pool of candidates for every role (called every morning).
    pub fn refresh(&mut self, day: u64) {
        self.candidates.clear();
        for role in Role::ALL {
            for k in 0..4u64 {
                let w = self.make(role, day * 977 + k * 31 + role.index() as u64);
                self.candidates.push(w);
            }
        }
        self.version += 1;
    }

    pub fn hire(&mut self, id: u32, depot: usize) -> Option<String> {
        let pos = self.candidates.iter().position(|c| c.id == id)?;
        let mut w = self.candidates.remove(pos);
        w.depot = depot;
        let name = w.name.clone();
        self.workers.push(w);
        self.version += 1;
        Some(name)
    }

    pub fn fire(&mut self, id: u32) -> Option<String> {
        let pos = self.workers.iter().position(|w| w.id == id)?;
        let w = self.workers.remove(pos);
        self.version += 1;
        Some(w.name)
    }

    /// Moves a work-hours edge by `steps` half hours.
    pub fn shift_hours(&mut self, role: Role, end: bool, steps: i32) {
        let h = &mut self.hours[role.index()];
        let v = if end { &mut h.1 } else { &mut h.0 };
        let day = 1440_i32;
        *v = ((*v as i32 + steps * STEP as i32).rem_euclid(day)) as u32;
        self.version += 1;
    }

    pub fn hours_label(&self, role: Role) -> String {
        let (s, e) = self.hours[role.index()];
        if s == e {
            "all day".to_string()
        } else {
            format!("{} – {}", hhmm(s), hhmm(e))
        }
    }
}
