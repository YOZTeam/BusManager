//! Buses on the road: riders appear at stops, buses drive their lines, riders board and pay.

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use bevy_math::*;
use bevy_time::{Real, Time};
use bevy_transform::components::Transform;

use crate::{
    core::{
        DestWeights, Economy, StopQueues, BUS_SPEED, CLEAN_LOSS_PER_RIDER, DWELL_SECONDS,
        PASSENGER_RATE,
    },
    demand,
    dispatch::{self, Bus, Phase},
    extdepot::ExtDepots,
    finance,
    fleet::Fleet,
    lines::Lines,
    modes::Conditions,
    ops::{self, DepotSite, GameClock, Staff},
    osm::MapData,
    research::Research,
    stoprules as lineedit,
    stopup::StopUpgrades,
};

pub const HEADWAY_SHARE: f64 = 0.5;

pub fn headway_ok(last: f64, now: f64, gap: f64) -> bool {
    last > now || now - last >= gap
}

/// Developer/test option: `BUSMANAGER_WEAR=50` makes buses wear out 50x faster.
pub fn wear_multiplier() -> f32 {
    static M: std::sync::OnceLock<f32> = std::sync::OnceLock::new();
    *M.get_or_init(|| {
        std::env::var("BUSMANAGER_WEAR")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(1.0)
    })
}

pub fn spawn_passengers(
    time: Res<Time>,
    clock: Res<GameClock>,
    map: Res<MapData>,
    mut queues: ResMut<StopQueues>,
    weights: Res<DestWeights>,
    research: Res<Research>,
    buses: Query<&Bus>,
    lines: Res<Lines>,
    upgrades: Res<StopUpgrades>,
    cond: Res<Conditions>,
) {
    let dt = time.delta_secs();
    let tod = ops::demand_factor(clock.minute_of_day());
    // Only stops that a running bus (a shift in progress) serves create demand.
    // The ticket prices of those lines decide how many people come (average over the buses).
    let mut served = vec![false; map.stops.len()];
    let mut price = vec![(0.0f32, 0u32); map.stops.len()];
    for b in &buses {
        let factor = lines
            .0
            .get(b.line)
            .map_or(1.0, |l| finance::fare_factor(l.fare));
        for s in b.route.stop_at.iter().flatten() {
            if let Some(x) = served.get_mut(*s) {
                *x = true;
                price[*s].0 += factor;
                price[*s].1 += 1;
            }
        }
    }
    for (i, s) in map.stops.iter().enumerate() {
        let (Some(slots), Some(w)) = (queues.by_dest.get_mut(i), weights.0.get(i)) else {
            continue;
        };
        if !served[i] {
            // Nobody comes without a line; the people already waiting give up.
            let keep = (1.0 - 0.2 * dt).max(0.0);
            slots.iter_mut().for_each(|x| *x *= keep);
            queues.waiting[i] = slots.iter().sum();
            continue;
        }
        let fare_mult = if price[i].1 > 0 {
            price[i].0 / price[i].1 as f32
        } else {
            1.0
        };
        let new = s.demand
            * PASSENGER_RATE
            * tod
            * dt
            * research.demand_mult()
            * fare_mult
            * upgrades.demand_mult(i)
            * cond.demand;
        for (slot, share) in slots.iter_mut().zip(w) {
            *slot += new * share;
        }
        // The platform only holds so many people: scale everybody down together.
        let total: f32 = slots.iter().sum();
        let cap = upgrades.cap(i);
        if total > cap {
            let k = cap / total;
            slots.iter_mut().for_each(|x| *x *= k);
        }
        queues.waiting[i] = slots.iter().sum();
    }
}

/// Turns a bus smoothly towards the direction of travel (corners are no longer snapped).
pub fn turn_towards(tf: &mut Transform, dir: Vec2) {
    let target = Quat::from_rotation_z(dir.y.atan2(dir.x));
    tf.rotation = tf.rotation.slerp(target, 0.25);
}

/// Moves `pos` along `path` (from index `pi`) by up to `remaining` meters. Returns the distance driven.
pub fn follow(tf: &mut Transform, path: &[Vec2], pi: &mut usize, remaining: &mut f32) -> f32 {
    let mut traveled = 0.0;
    while *remaining > 0.0 && *pi < path.len() {
        let pos = tf.translation.truncate();
        let to = path[*pi] - pos;
        let d = to.length();
        if d <= *remaining {
            tf.translation = path[*pi].extend(4.0);
            *remaining -= d;
            traveled += d;
            *pi += 1;
            if d > 1e-3 {
                turn_towards(tf, to);
            }
        } else {
            let dir = to / d;
            tf.translation += (dir * *remaining).extend(0.0);
            turn_towards(tf, dir);
            traveled += *remaining;
            *remaining = 0.0;
        }
    }
    traveled
}

#[allow(clippy::too_many_arguments)]
pub fn move_buses(
    mut commands: Commands,
    time: Res<Time>,
    real: Res<Time<Real>>,
    clock: Res<GameClock>,
    map: Res<MapData>,
    depot: Res<DepotSite>,
    mut queues: ResMut<StopQueues>,
    mut eco: ResMut<Economy>,
    mut lines: ResMut<Lines>,
    mut fleet: ResMut<Fleet>,
    mut staff: ResMut<Staff>,
    ext: Res<ExtDepots>,
    cond: Res<Conditions>,
    mut buses: Query<(Entity, &mut Bus, &mut Transform)>,
    mut last_departure: Local<HashMap<usize, f64>>,
) {
    let dt = time.delta_secs();
    for (entity, mut bus, mut tf) in &mut buses {
        let mut traveled = 0.0f32;
        let fare = lines.0.get(bus.line).map_or(finance::BASE_FARE, |l| l.fare)
            * cond.income as f64
            * fleet.get(bus.fleet).map_or(1.0, |b| b.fare_mult());
        let mut earned = 0.0f64;
        let mut boarded_now = 0.0f32;
        let mut arrived_home = false;

        match bus.phase {
            Phase::Layover => {}
            Phase::Wait => {
                // Buses never leave the first stop bunched together: when one left a moment ago
                // this one waits, whatever its own departure time says.
                let gap = lines.0.get(bus.line).map_or(1.0, |l| {
                    (l.timetable.interval as f64 * HEADWAY_SHARE).max(1.0)
                });
                let last = last_departure.get(&bus.line).copied().unwrap_or(f64::MIN);
                let spaced = headway_ok(last, clock.abs, gap);
                if clock.abs >= bus.wait_until && spaced {
                    last_departure.insert(bus.line, clock.abs);
                    // Doors open at the first stop; the line starts.
                    bus.phase = Phase::Running;
                    bus.depart_at = clock.abs;
                    bus.next = 1 % bus.route.path.len();
                    if let Some(si) = bus.route.stop_at[0] {
                        let space = (bus.capacity - bus.load).floor().max(0.0);
                        let b = &mut *bus;
                        let board =
                            demand::board(&mut queues, si, &mut b.cargo, space, &b.route, 0);
                        bus.load += board;
                        earned += board as f64 * fare;
                        eco.boarded += board as u64;
                        boarded_now += board;
                    }
                }
            }
            Phase::Approach => {
                let mut remaining = BUS_SPEED * dt;
                let b = &mut *bus;
                traveled += follow(&mut tf, &b.path, &mut b.pi, &mut remaining);
                if b.pi >= b.path.len() {
                    b.phase = Phase::Wait;
                    tf.translation = b.route.path[0].extend(4.0);
                }
            }
            Phase::Returning => {
                let mut remaining = BUS_SPEED * dt;
                let b = &mut *bus;
                traveled += follow(&mut tf, &b.path, &mut b.pi, &mut remaining);
                arrived_home = b.pi >= b.path.len();
            }
            Phase::Running => {
                if bus.dwell > 0.0 {
                    bus.dwell -= dt;
                    continue;
                }
                let mut remaining = BUS_SPEED * dt;
                for _ in 0..64 {
                    if remaining <= 0.0 {
                        break;
                    }
                    let pos = tf.translation.truncate();
                    let idx = bus.next;
                    let target = bus.route.path[idx];
                    let to = target - pos;
                    let d = to.length();

                    if d <= remaining {
                        tf.translation = target.extend(4.0);
                        remaining -= d;
                        traveled += d;
                        bus.next = (idx + 1) % bus.route.path.len();
                        if d > 1e-3 {
                            tf.rotation = Quat::from_rotation_z(to.y.atan2(to.x));
                        }

                        // Reached a stop: some riders get off, waiting passengers board and pay.
                        if let Some(si) = bus.route.stop_at[idx] {
                            let k = lineedit::ordinal(&bus.route, idx);
                            let rule = lines
                                .0
                                .get(bus.line)
                                .and_then(|l| l.rules.get(k))
                                .copied()
                                .unwrap_or_default();
                            let gone = if rule.terminus {
                                // Terminus: everybody leaves the bus here.
                                let all: f32 = bus.cargo.iter().map(|c| c.1).sum();
                                bus.cargo.clear();
                                all
                            } else {
                                demand::alight(&mut bus.cargo, si)
                            };
                            bus.load = (bus.load - gone).max(0.0);
                            let mut hold = 0.0f32;
                            if let Some(due) = rule.due {
                                if let Some(l) = lines.0.get_mut(bus.line) {
                                    if lineedit::on_time(clock.abs, bus.depart_at, due) {
                                        l.on_time += 1;
                                    } else {
                                        l.late += 1;
                                    }
                                }
                                if rule.terminus {
                                    hold = lineedit::real_seconds(lineedit::terminus_wait(
                                        clock.abs,
                                        bus.depart_at,
                                        due,
                                    ));
                                }
                            }
                            // At the last stop of the loop nobody boards.
                            let board = if idx == 0 {
                                0.0
                            } else {
                                let space = (bus.capacity - bus.load).floor().max(0.0);
                                let b = &mut *bus;
                                demand::board(&mut queues, si, &mut b.cargo, space, &b.route, idx)
                            };
                            bus.load += board;
                            earned += board as f64 * fare;
                            eco.boarded += board as u64;
                            boarded_now += board;
                            bus.dwell = DWELL_SECONDS.max(hold);
                        }
                        // Back at the first stop: the loop is complete.
                        if idx == 0 {
                            bus.phase = Phase::Layover;
                            bus.since = clock.abs;
                            bus.load = 0.0;
                            bus.cargo.clear();
                            break;
                        }
                        if bus.dwell > 0.0 {
                            break;
                        }
                    } else {
                        let dir = to / d;
                        tf.translation += (dir * remaining).extend(0.0);
                        tf.rotation = Quat::from_rotation_z(dir.y.atan2(dir.x));
                        traveled += remaining;
                        remaining = 0.0;
                    }
                }
            }
        }

        let cost = traveled as f64 * bus.run_cost * cond.cost as f64;
        if cost != 0.0 || earned != 0.0 {
            eco.money += earned - cost;
            eco.income += earned;
            eco.costs += cost;
            if let Some(line) = lines.0.get_mut(bus.line) {
                line.income += earned;
                line.cost += cost;
            }
        }

        // Wear: fuel, condition and cleanliness. A worn-out bus goes back to the depot for service.
        let mut worn_out = false;
        if let Some(fb) = fleet.get_mut(bus.fleet) {
            if traveled > 0.0 || boarded_now > 0.0 {
                fb.fuel = (fb.fuel - traveled * bus.fuel_per_m * fb.parts_fuel_mult()).max(0.0);
                fb.condition = (fb.condition
                    - traveled * bus.wear_per_m * cond.wear * fb.parts_wear_mult())
                .max(0.0);
                fb.wear_parts(traveled / 1000.0, cond.wear);
                fb.clean = (fb.clean - boarded_now * CLEAN_LOSS_PER_RIDER).max(0.0);
            }
            worn_out = fb.needs_service();
        }
        if worn_out && !bus.retire && bus.phase != Phase::Returning {
            bus.retire = true;
            let plate = fleet
                .get(bus.fleet)
                .map(|b| b.plate.clone())
                .unwrap_or_default();
            eco.say(
                &real,
                format!("{plate} needs service and is returning to the depot"),
            );
            if matches!(bus.phase, Phase::Running | Phase::Approach | Phase::Wait) {
                let pos = tf.translation.truncate();
                let h = fleet.get(bus.fleet).map(|b| b.home).unwrap_or(0);
                let site = ext.site(h, &depot);
                let home = if h == 0 {
                    lines.0.get(bus.line).and_then(|l| l.home_leg.clone())
                } else {
                    None
                };
                if !dispatch::start_return(&mut bus, pos, &map, &site, home.as_ref()) {
                    arrived_home = true;
                }
            }
        }

        if arrived_home {
            let (fid, did) = (bus.fleet, bus.driver);
            commands.entity(entity).despawn();
            fleet.park(fid);
            if let Some(d) = staff.get_mut(did) {
                d.bus = None;
            }
            staff.version += 1;
        }
    }
}

#[cfg(test)]
mod headway_tests {
    use super::headway_ok;

    #[test]
    fn a_second_bus_waits_until_the_gap_has_passed() {
        assert!(headway_ok(f64::MIN, 100.0, 7.5));
        assert!(!headway_ok(100.0, 100.0, 7.5));
        assert!(!headway_ok(100.0, 107.0, 7.5));
        assert!(headway_ok(100.0, 107.5, 7.5));
    }

    #[test]
    fn a_loaded_older_game_is_not_blocked() {
        assert!(headway_ok(500.0, 100.0, 7.5));
    }
}
