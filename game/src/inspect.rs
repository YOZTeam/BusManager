//! Ticket inspectors: they ride buses on the map and fine passengers without a ticket.
//!
//! * Inspectors come from a "Ticket inspectors" contract (one rides per contract) or are hired by the
//!   company (monthly wage each). Each one rides a running bus for a while, then reports the fines.
//! * They only ride buses with a working ticket and card validator: without one there is nothing to check.
//! * Own inspectors also raise ticket income a little, because fewer people dare to ride for free.

use bevy::prelude::*;

use crate::{
    contracts::Contracts,
    dispatch::{Bus, Phase},
    finance::Finance,
    fleet::Fleet,
    ops::GameClock,
    style,
    ui::{button, fmt_money, text, Action, BtnKind, UiFonts},
    Economy,
};

pub use busmanager_sim::inspect::*;

/// On a bus that carries an inspector right now.
#[derive(Component)]
pub struct OnBoard {
    until: f64,
    /// Inspectors in the group.
    size: u32,
}

#[derive(Component)]
pub struct InspectorBadge;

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
    buses: Query<(Entity, &Bus, Option<&OnBoard>, Option<&Children>)>,
    badges: Query<(), With<InspectorBadge>>,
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
    for (e, bus, on, kids) in &buses {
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
            for k in kids.into_iter().flatten() {
                if badges.contains(*k) {
                    commands.entity(*k).despawn();
                }
            }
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
        .filter(|(_, b, on, _)| {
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
    commands
        .entity(pick)
        .insert(OnBoard {
            until: now + RIDE_MIN,
            size,
        })
        .with_children(|c| {
            let sprite = match crate::render::BUS_IMAGES.get() {
                Some(i) => Sprite {
                    image: i.outline.clone(),
                    color: Color::srgb(0.98, 0.82, 0.12),
                    custom_size: Some(Vec2::new(5.0 + 2.0 * size as f32, 9.0)),
                    ..default()
                },
                None => Sprite::from_color(
                    Color::srgb(0.98, 0.82, 0.12),
                    Vec2::new(5.0 + 2.0 * size as f32, 9.0),
                ),
            };
            c.spawn((InspectorBadge, sprite, Transform::from_xyz(0.0, 0.0, 0.6)));
        });
}

// --- Contracts tab card ------------------------------------------------------------------------------

pub fn card(
    body: &mut ChildSpawnerCommands,
    f: &UiFonts,
    insp: &Inspectors,
    con: &Contracts,
    validators: usize,
    buses: usize,
) {
    body.spawn(crate::finance::card()).with_children(|c| {
        c.spawn(text(
            f,
            true,
            14.0,
            style::TEXT,
            format!(
                "Ticket inspectors · {} own, {} from security companies",
                insp.own,
                insp.capacity(con) - insp.own
            ),
        ));
        c.spawn(text(
            f,
            false,
            12.0,
            style::MUTED,
            format!(
                "Inspectors work in groups of 3 to 5; a whole group rides one bus for a while and fines passengers without a ticket (about {} each). Hire a security company in the contracts below ({} inspectors each) or employ your own (at least 3 form a group). \
                 Only buses with a ticket and card validator can be checked: {validators} of {buses} have one. \
                 Own inspectors cost {} a day and add 1% ticket income each.",
                fmt_money(FINE),
                CONTRACT_STAFF,
                fmt_money(WAGE)
            ),
        ));
        c.spawn(text(
            f,
            false,
            12.0,
            style::TEXT,
            format!(
                "{} checks so far · {} collected in fines",
                insp.checks,
                fmt_money(insp.fines)
            ),
        ));
        c.spawn(Node {
            column_gap: Val::Px(8.0),
            ..default()
        })
        .with_children(|r| {
            r.spawn(button(f, "Hire inspector", Action::InspectorHire(1), BtnKind::Primary));
            r.spawn(button(f, "Dismiss one", Action::InspectorHire(-1), BtnKind::Small));
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fines_scale_with_riders_and_never_vanish() {
        assert_eq!(catch(0.0, 4), FINE);
        assert!(catch(100.0, 4) > catch(10.0, 4));
        assert!(catch(100.0, 5) > catch(100.0, 3));
    }

    #[test]
    fn capacity_and_bonus() {
        let con = Contracts::default();
        let i = Inspectors {
            own: 3,
            ..default()
        };
        assert_eq!(i.capacity(&con), 3);
        assert!((0..50).all(|n| (3..=5).contains(&group_size(n as f64 * 7.0))));
        assert!((i.income_bonus() - 0.03).abs() < 1e-6);
    }

    #[test]
    fn save_round_trip_caps_the_staff() {
        let s = InspectSave {
            own: 99,
            checks: 4,
            fines: 140.0,
        };
        let r = restore(&s);
        assert_eq!((r.own, r.checks), (MAX_OWN, 4));
    }
}
