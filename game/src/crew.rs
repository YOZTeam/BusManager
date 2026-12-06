//! Non-driver staff: mechanics, researchers, cleaners and service staff. Each role has company
//! work hours (edited in the staff menu, "Work hours" tab); drivers only work on their shifts.
//! While on duty they do their job in the depot without anybody clicking anything.

use bevy::prelude::*;

use crate::{
    fleet::{Fleet, Room},
    ops::{hhmm, mix, GameClock, FIRST, LAST},
    research::Research,
    ui::{Action, UiAction},
    Economy,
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

    fn wage(self, skill: u8) -> f64 {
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

    fn make(&mut self, role: Role, seed: u64) -> Worker {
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

pub fn actions(
    mut events: EventReader<UiAction>,
    mut crew: ResMut<Crew>,
    mut eco: ResMut<Economy>,
    real: Res<Time<Real>>,
    sv: Res<crate::staffui::StaffView>,
    ext: Res<crate::extdepot::ExtDepots>,
) {
    for UiAction(a) in events.read() {
        match *a {
            Action::Hire(id) if id >= ID_BASE => {
                let depot = (sv.site as usize).min(ext.list.len());
                if let Some(name) = crew.hire(id, depot) {
                    eco.say(
                        &real,
                        format!(
                            "{name} hired at {} · paid daily at midnight",
                            ext.depot_name(depot)
                        ),
                    );
                }
            }
            Action::CrewMove(id) => {
                let n = ext.list.len() + 1;
                if let Some(w) = crew.workers.iter_mut().find(|w| w.id == id) {
                    w.depot = (w.depot + 1) % n;
                    let msg = format!("{} now works at {}", w.name, ext.depot_name(w.depot));
                    crew.version += 1;
                    eco.say(&real, msg);
                }
            }
            Action::Fire(id) if id >= ID_BASE => {
                if let Some(name) = crew.fire(id) {
                    eco.say(&real, format!("{name} left the company"));
                }
            }
            Action::CrewStart(r, d) | Action::CrewEnd(r, d) => {
                if let Some(role) = Role::from_index(r as usize) {
                    crew.shift_hours(role, matches!(*a, Action::CrewEnd(..)), d as i32);
                }
            }
            _ => {}
        }
    }
}

/// The work itself: on-duty crew repairs, washes and refuels parked buses and speeds up research.
#[allow(clippy::too_many_arguments)]
pub fn work(
    clock: Res<GameClock>,
    crew: Res<Crew>,
    mut fleet: ResMut<Fleet>,
    mut research: ResMut<Research>,
    mut eco: ResMut<Economy>,
    session: Res<crate::save::Session>,
    ext: Res<crate::extdepot::ExtDepots>,
    mut stock: ResMut<crate::stock::Stock>,
    mut last: Local<f64>,
    mut pending: Local<(f64, bool)>,
) {
    let dt = (clock.abs - *last).clamp(0.0, 30.0);
    *last = clock.abs;
    if dt <= 0.0 || crew.workers.is_empty() {
        return;
    }
    let ext_depots = ext.list.len();
    let minute = clock.minute_of_day();
    let free = session.mode.wage_factor() <= 0.0;
    // A changing room gets the crew to work ready and on time.
    let dt = dt as f32
        * if fleet.has_room(Room::ChangingRoom) {
            1.1
        } else {
            1.0
        };

    // Researchers shave time off whatever is being researched.
    let p = crew.power(Role::Researcher, minute);
    if p > 0.0 {
        let shave = (p * dt * 0.08).min(dt * 1.5) as f64;
        if let Some((_, end)) = research.active.as_mut() {
            *end -= shave;
        }
        if let Some((_, end)) = research.tile_active.as_mut() {
            *end -= shave;
        }
    }

    let mut changed = false;
    let mut spend = 0.0_f64;
    for role in [Role::Mechanic, Role::Cleaner, Role::Service] {
        let Some(room) = role.room() else { continue };
        // The main depot crew works with the depot's rooms; a crew at an external depot brings
        // portable equipment (60% as fast). Buses of an external depot without a crew of their
        // own get a hand from the main depot crew (30%).
        for depot in 0..=ext_depots {
            let (p, needs_room) = if depot == 0 {
                (crew.power_at(role, 0, minute), true)
            } else {
                let own = crew.power_at(role, depot, minute) * 0.6;
                if own > 0.0 {
                    (own, false)
                } else {
                    (crew.power_at(role, 0, minute) * 0.3, true)
                }
            };
            if p <= 0.0 || (needs_room && !fleet.has_room(room)) {
                continue;
            }
            let need = |b: &crate::fleet::FleetBus| match role {
                Role::Mechanic => b.condition < 100.0 || b.parts.iter().any(|x| *x < 100.0),
                Role::Cleaner => b.clean < 100.0,
                _ => b.fuel < 100.0,
            };
            let todo: Vec<usize> = fleet
                .buses
                .iter()
                .enumerate()
                .filter(|(_, b)| b.line.is_none() && b.depart.is_none() && b.home == depot)
                .filter(|(_, b)| need(b))
                .map(|(i, _)| i)
                .collect();
            if todo.is_empty() {
                continue;
            }
            // Total work done, shared between the buses that need it.
            let share = p * dt * 0.6 / todo.len() as f32;
            for i in todo {
                let b = &mut fleet.buses[i];
                match role {
                    Role::Mechanic => {
                        let before = b.condition;
                        b.condition = (b.condition + share).min(100.0);
                        // New parts come from the storage; without stock only the body is fixed.
                        for (k, x) in b.parts.iter_mut().enumerate() {
                            let want = (share * 1.5).min(100.0 - *x);
                            if want > 0.0 {
                                *x += stock.take_points(k, want);
                            }
                        }
                        spend += (b.condition - before) as f64 * 1.0;
                    }
                    Role::Cleaner => {
                        b.clean = (b.clean + share * 1.5).min(100.0);
                    }
                    _ => {
                        let before = b.fuel;
                        b.fuel = (b.fuel + share * 2.0).min(100.0);
                        spend += (b.fuel - before) as f64 * 0.3;
                    }
                }
                changed = true;
            }
        }
    }
    if spend > 0.0 && !free {
        eco.money -= spend;
        eco.costs += spend;
    }
    pending.0 += dt as f64;
    pending.1 |= changed;
    if pending.0 >= 10.0 {
        if pending.1 {
            fleet.version += 1;
        }
        *pending = (0.0, false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hours_wrap_over_midnight() {
        assert!(within((18 * 60, 2 * 60), 23 * 60));
        assert!(within((18 * 60, 2 * 60), 60));
        assert!(!within((18 * 60, 2 * 60), 12 * 60));
        assert!(within((9 * 60, 18 * 60), 9 * 60));
        assert!(!within((9 * 60, 18 * 60), 18 * 60));
    }

    #[test]
    fn hire_fire_and_hours() {
        let mut c = Crew::default();
        c.refresh(1);
        assert_eq!(c.candidates.len(), 16);
        let id = c.candidates[0].id;
        let role = c.candidates[0].role;
        assert!(c.hire(id, 0).is_some());
        assert_eq!(c.count(role), 1);
        assert!(c.power(role, c.hours[role.index()].0) > 0.0);
        assert_eq!(c.power(role, c.hours[role.index()].1), 0.0);
        c.shift_hours(Role::Researcher, false, -2);
        assert_eq!(c.hours[Role::Researcher.index()].0, 8 * 60);
        c.shift_hours(Role::Cleaner, true, -8);
        assert_eq!(c.hours[Role::Cleaner.index()].1, 22 * 60);
        assert!(c.fire(id).is_some());
    }

    #[test]
    fn crew_power_is_counted_per_depot() {
        let mut c = Crew::default();
        c.refresh(1);
        let ids: Vec<u32> = c
            .candidates
            .iter()
            .filter(|w| w.role == Role::Mechanic)
            .map(|w| w.id)
            .take(2)
            .collect();
        c.hire(ids[0], 0);
        c.hire(ids[1], 2);
        let noon = 12 * 60;
        let main = c.power_at(Role::Mechanic, 0, noon);
        let far = c.power_at(Role::Mechanic, 2, noon);
        assert!(main > 0.0 && far > 0.0);
        assert_eq!(c.power_at(Role::Mechanic, 1, noon), 0.0);
        assert_eq!(c.power(Role::Mechanic, noon), main + far);
        assert_eq!(c.workers.iter().find(|w| w.id == ids[1]).unwrap().depot, 2);
    }
}
