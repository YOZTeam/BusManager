//! Ticket inspectors: staff, fines and the chance to catch riders without a ticket.

use crate::contracts::{Contracts, Kind};
use crate::{
    core::Economy,
    dispatch::{Bus, Phase},
    finance::Finance,
    fleet::Fleet,
    ops::GameClock,
    util::fmt_money,
};
use bevy_ecs::prelude::*;
use bevy_time::{Real, Time};

use bevy_math::*;
use serde::{Deserialize, Serialize};

pub const MAX_OWN: u32 = 8;
/// Inspectors a security company supplies.
pub const CONTRACT_STAFF: u32 = 9;
/// Inspectors travel in groups of 3 to 5; the whole group checks one bus.
pub const GROUP_MIN: u32 = 3;
/// Daily wage of an own inspector.
pub const WAGE: f64 = 28.0;
/// Fine for riding without a ticket.
pub const FINE: f64 = 35.0;
/// How long an inspector stays on one bus (game minutes).
pub const RIDE_MIN: f64 = 75.0;
/// Pause before the next inspector boards (game minutes).
pub const GAP_MIN: f64 = 20.0;

#[derive(Resource, Default)]
pub struct Inspectors {
    /// Inspectors the company employs.
    pub own: u32,
    pub checks: u32,
    pub fines: f64,
    pub next_board: f64,
    pub last_day: u64,
}

impl Inspectors {
    /// Inspectors available: our own plus those of the security companies we hired.
    pub fn capacity(&self, con: &Contracts) -> u32 {
        self.own
            + CONTRACT_STAFF
                * con
                    .active
                    .iter()
                    .filter(|c| c.kind == Kind::Inspectors)
                    .count() as u32
    }

    /// Ticket income bonus of the own inspectors.
    pub fn income_bonus(&self) -> f32 {
        self.own as f32 * 0.01
    }
}

/// Size of the group that boards at `now`: 3 to 5.
pub fn group_size(now: f64) -> u32 {
    GROUP_MIN + ((now as u64).wrapping_mul(0x9E37_79B9) >> 7) as u32 % 3
}

/// Fines caught by a group during one ride: a few percent of the riders on board, more with more
/// inspectors.
pub fn catch(load: f32, size: u32) -> f64 {
    ((load * 0.015 * size as f32).round() as f64).max(1.0) * FINE
}

// --- Saving ------------------------------------------------------------------------------------------

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct InspectSave {
    #[serde(default)]
    pub own: u32,
    #[serde(default)]
    pub checks: u32,
    #[serde(default)]
    pub fines: f64,
}

pub fn collect(i: &Inspectors) -> InspectSave {
    InspectSave {
        own: i.own,
        checks: i.checks,
        fines: i.fines,
    }
}

pub fn restore(s: &InspectSave) -> Inspectors {
    Inspectors {
        own: s.own.min(MAX_OWN),
        checks: s.checks,
        fines: s.fines,
        ..Default::default()
    }
}

/// On a bus that carries an inspector right now.
#[derive(Component)]
pub struct OnBoard {
    pub until: f64,
    /// Inspectors in the group.
    pub size: u32,
}

#[allow(clippy::too_many_arguments)]
pub fn tick(
    mut commands: Commands,
    clock: Res<GameClock>,
    con: Res<Contracts>,
    fleet: Res<Fleet>,
    mut insp: ResMut<Inspectors>,
    mut eco: ResMut<Economy>,
    mut fin: ResMut<Finance>,
    real: Res<Time<Real>>,
    buses: Query<(Entity, &Bus, Option<&OnBoard>)>,
) {
    let now = clock.abs;
    let day = clock.day();
    // Wages
    if insp.last_day != day {
        if insp.last_day != 0 && insp.own > 0 {
            let w = insp.own as f64 * WAGE;
            eco.money -= w;
            eco.costs += w;
        }
        insp.last_day = day;
    }
    // Rides that are over (or on a bus that left the road)
    let mut riding = 0;
    let mut busy_staff = 0;
    for (e, bus, on) in &buses {
        let Some(on) = on else { continue };
        let gone = bus.phase == Phase::Returning;
        if now >= on.until || gone {
            if now >= on.until {
                let fine = catch(bus.load, on.size);
                eco.money += fine;
                eco.income += fine;
                insp.fines += fine;
                insp.checks += 1;
                let plate = fleet
                    .get(bus.fleet)
                    .map(|b| b.plate.clone())
                    .unwrap_or_default();
                eco.say(
                    &real,
                    format!("Inspector on {plate} fined passengers: {}", fmt_money(fine)),
                );
                fin.version += 1;
            }
            commands.entity(e).remove::<OnBoard>();
        } else {
            riding += 1;
            busy_staff += on.size;
        }
    }
    // Board a new one
    let _ = riding;
    let free = insp.capacity(&con).saturating_sub(busy_staff);
    if free < GROUP_MIN || now < insp.next_board {
        return;
    }
    let size = group_size(now).min(free);
    let candidates: Vec<_> = buses
        .iter()
        .filter(|(_, b, on)| {
            on.is_none()
                && b.phase == Phase::Running
                && b.load > 0.0
                && fleet
                    .get(b.fleet)
                    .is_some_and(|f| f.has_equipment(1) && f.equip_factor() > 0.0)
        })
        .map(|(e, ..)| e)
        .collect();
    if candidates.is_empty() {
        return;
    }
    let pick =
        candidates[((now as u64).wrapping_mul(2_654_435_761) >> 5) as usize % candidates.len()];
    insp.next_board = now + GAP_MIN;
    commands.entity(pick).insert(OnBoard {
        until: now + RIDE_MIN,
        size,
    });
}
