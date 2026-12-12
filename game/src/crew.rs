//! Non-driver staff: mechanics, researchers, cleaners and service staff. Each role has company
//! work hours (edited in the staff menu, "Work hours" tab); drivers only work on their shifts.
//! While on duty they do their job in the depot without anybody clicking anything.

use bevy::prelude::*;

use crate::{
    fleet::{Fleet, Room},
    ops::GameClock,
    research::Research,
    Economy,
};

pub use busmanager_sim::crew::*;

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
