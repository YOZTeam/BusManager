//! The line editor: a scheduled time for each stop and terminus stops.
//!
//! * Time: minutes after the line's departure at which the driver should reach the stop. Arriving early or
//!   late changes nothing for the bus: it lets people on and off and drives on without waiting. The editor
//!   only shows how often the line is on time.
//! * Terminus: everybody gets off, the driver waits until the stop's time (no wait when late), then
//!   people board for the way on. A physical stop can be a terminus at most twice (out-and-back lines
//!   pass it on the way out and on the way back).

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::{
    ops::TIME_SCALE,
    osm::{MapData, Route},
    style,
    ui::{button, text, Action, BtnKind, GameUi, UiAction, UiFonts},
    Lines, BUS_SPEED,
};

/// Latest scheduled time: four hours after departure.
pub const MAX_DUE: u16 = 240;
/// More than this many game minutes late counts as late.
pub const GRACE_MIN: f64 = 2.0;
/// A stop can be a terminus this many times per line.
pub const MAX_TERMINUS_PER_STOP: usize = 2;
const PAGE: usize = 9;

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct StopRule {
    /// Minutes after departure at which the driver should be here.
    pub due: Option<u16>,
    pub terminus: bool,
}

/// Number of stops a bus visits on one loop, counting the return to the first stop as the last one.
pub fn visits(route: &Route) -> usize {
    route.stop_at.iter().flatten().count() + 1
}

/// Which visit of the loop path point `idx` is. Reaching point 0 again is the last visit.
pub fn ordinal(route: &Route, idx: usize) -> usize {
    if idx == 0 {
        visits(route) - 1
    } else {
        route.stop_at[..idx].iter().flatten().count()
    }
}

/// The stop of each visit, in order.
pub fn visit_stops(route: &Route) -> Vec<usize> {
    let mut v: Vec<usize> = route.stop_at.iter().flatten().copied().collect();
    if let Some(first) = v.first().copied() {
        v.push(first);
    }
    v
}

/// A rules list of exactly the right length for `route` (old saves and re-planned lines).
pub fn fit(route: &Route, rules: &[StopRule]) -> Vec<StopRule> {
    let n = visits(route);
    let mut v: Vec<StopRule> = rules.iter().copied().take(n).collect();
    v.resize(n, StopRule::default());
    // The first and the last visit are the ends of the loop and cannot be terminus stops.
    v[0].terminus = false;
    v[n - 1].terminus = false;
    v
}

/// Game minutes the bus should wait at a terminus: until `depart + due`, never negative.
pub fn terminus_wait(now: f64, depart: f64, due: u16) -> f64 {
    (depart + due as f64 - now).max(0.0)
}

/// Seconds of game time that `game_minutes` last at the normal pace.
pub fn real_seconds(game_minutes: f64) -> f32 {
    (game_minutes * 60.0 / TIME_SCALE as f64) as f32
}

/// Whether arriving at `now` for a stop due at `depart + due` counts as on time (early is fine).
pub fn on_time(now: f64, depart: f64, due: u16) -> bool {
    now - (depart + due as f64) <= GRACE_MIN
}

/// Times for every visit worked out from the road length and the stop dwell time.
pub fn estimate(route: &Route) -> Vec<u16> {
    let mut out = Vec::new();
    let mut dist = 0.0f32;
    let mut stops = 0u32;
    let n = route.path.len();
    out.push(0);
    for i in 1..=n {
        let (a, b) = (route.path[i - 1], route.path[i % n]);
        dist += a.distance(b);
        let at_stop = if i == n {
            true
        } else {
            route.stop_at[i].is_some()
        };
        if at_stop {
            stops += 1;
            let secs = dist / BUS_SPEED + stops as f32 * 3.0;
            out.push((secs * TIME_SCALE / 60.0).ceil().min(MAX_DUE as f32) as u16);
        }
    }
    out.truncate(visits(route));
    out
}

/// How many visits of `rules` are a terminus at `stop`.
pub fn terminus_count(route: &Route, rules: &[StopRule], stop: usize) -> usize {
    visit_stops(route)
        .iter()
        .zip(rules)
        .filter(|(s, r)| **s == stop && r.terminus)
        .count()
}

// --- The window -------------------------------------------------------------------------------------

#[derive(Resource, Default)]
pub struct LineEdit {
    pub open: Option<usize>,
    pub page: usize,
    pub version: u32,
}

#[derive(Component)]
pub struct LineEditModal;

pub fn actions(
    mut events: EventReader<UiAction>,
    mut edit: ResMut<LineEdit>,
    mut lines: ResMut<Lines>,
    mut eco: ResMut<crate::Economy>,
    real: Res<Time<Real>>,
) {
    for UiAction(a) in events.read() {
        match *a {
            Action::OpenLineEdit(i) => {
                edit.open = Some(i);
                edit.page = 0;
                edit.version += 1;
            }
            Action::CloseLineEdit => {
                edit.open = None;
                edit.version += 1;
            }
            Action::LePage(d) => {
                edit.page = (edit.page as i32 + d as i32).max(0) as usize;
                edit.version += 1;
            }
            Action::LeDue(k, d) => {
                let Some(line) = edit.open.and_then(|i| lines.0.get_mut(i)) else {
                    continue;
                };
                let k = k as usize;
                if k >= line.rules.len() {
                    continue;
                }
                let base = line.rules[k]
                    .due
                    .or_else(|| (0..k).rev().find_map(|j| line.rules[j].due))
                    .unwrap_or(0) as i32;
                line.rules[k].due = Some((base + d as i32).clamp(0, MAX_DUE as i32) as u16);
                edit.version += 1;
            }
            Action::LeTerminus(k) => {
                let Some(line) = edit.open.and_then(|i| lines.0.get_mut(i)) else {
                    continue;
                };
                let k = k as usize;
                let n = line.rules.len();
                if k == 0 || k + 1 >= n {
                    continue;
                }
                if line.rules[k].terminus {
                    line.rules[k].terminus = false;
                } else {
                    let stop = visit_stops(&line.route)[k];
                    if terminus_count(&line.route, &line.rules, stop) >= MAX_TERMINUS_PER_STOP {
                        eco.say(
                            &real,
                            format!(
                                "A stop can be a terminus at most {MAX_TERMINUS_PER_STOP} times"
                            ),
                        );
                        continue;
                    }
                    line.rules[k].terminus = true;
                    if line.rules[k].due.is_none() {
                        line.rules[k].due = estimate(&line.route).get(k).copied();
                    }
                }
                edit.version += 1;
            }
            Action::LeEstimate => {
                if let Some(line) = edit.open.and_then(|i| lines.0.get_mut(i)) {
                    let est = estimate(&line.route);
                    for (r, e) in line.rules.iter_mut().zip(est) {
                        r.due = Some(e);
                    }
                    edit.version += 1;
                }
            }
            Action::LeClear => {
                if let Some(line) = edit.open.and_then(|i| lines.0.get_mut(i)) {
                    for r in line.rules.iter_mut() {
                        *r = StopRule::default();
                    }
                    edit.version += 1;
                }
            }
            _ => {}
        }
    }
}

pub fn ui(
    mut commands: Commands,
    fonts: Res<UiFonts>,
    edit: Res<LineEdit>,
    lines: Res<Lines>,
    map: Res<MapData>,
    existing: Query<Entity, With<LineEditModal>>,
    mut last: Local<Option<(u32, usize, u32)>>,
) {
    let stats: u32 = edit
        .open
        .and_then(|i| lines.0.get(i))
        .map_or(0, |l| l.on_time + l.late);
    let key = (edit.version, lines.0.len(), stats);
    if *last == Some(key) {
        return;
    }
    *last = Some(key);
    for e in &existing {
        commands.entity(e).despawn();
    }
    let Some(line) = edit.open.and_then(|i| lines.0.get(i)) else {
        return;
    };
    let f = &*fonts;
    let stops = visit_stops(&line.route);
    let pages = stops.len().div_ceil(PAGE).max(1);
    let page = edit.page.min(pages - 1);
    let total = line.on_time + line.late;
    let punctual = if total == 0 {
        "no arrivals measured yet".to_string()
    } else {
        format!(
            "{:.0}% on time ({} of {} arrivals)",
            line.on_time as f32 * 100.0 / total as f32,
            line.on_time,
            total
        )
    };
    commands
        .spawn((
            LineEditModal,
            GameUi,
            Interaction::default(),
            bevy::ui::FocusPolicy::Block,
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.55)),
            GlobalZIndex(60),
        ))
        .with_children(|root| {
            root.spawn((
                Node {
                    width: Val::Px(780.0),
                    max_width: Val::Percent(96.0),
                    max_height: Val::Vh(92.0),
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(8.0),
                    padding: UiRect::all(Val::Px(18.0)),
                    border: UiRect::all(Val::Px(1.0)),
                    ..default()
                },
                BackgroundColor(style::PANEL_SOLID),
                style::panel_shadow(),
                BorderColor(style::ACCENT),
                BorderRadius::all(Val::Px(14.0)),
            ))
            .with_children(|p| {
                p.spawn(Node {
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    ..default()
                })
                .with_children(|h| {
                    h.spawn(text(f, true, 22.0, style::TEXT, format!("{} · stops", line.name)));
                    h.spawn(button(f, "Close", Action::CloseLineEdit, BtnKind::Small));
                });
                p.spawn(text(f, false, 12.0, style::ACCENT, punctual));
                p.spawn(text(
                    f,
                    false,
                    11.0,
                    style::MUTED,
                    "Time = minutes after departure when the driver should be at the stop. Early or late makes no difference: \
                     the bus lets people on and off and drives on. At a terminus everybody gets off and the driver waits \
                     until the stop's time. A stop can be a terminus twice (out-and-back lines).",
                ));
                p.spawn(Node {
                    column_gap: Val::Px(6.0),
                    ..default()
                })
                .with_children(|r| {
                    r.spawn(button(f, "Estimate times", Action::LeEstimate, BtnKind::Primary));
                    r.spawn(button(f, "Clear times", Action::LeClear, BtnKind::Small));
                });
                for (k, &si) in stops.iter().enumerate().skip(page * PAGE).take(PAGE) {
                    let rule = line.rules.get(k).copied().unwrap_or_default();
                    let n = stops.len();
                    let name = map.stops.get(si).map_or("?", |s| s.name.as_str());
                    let label = if k == 0 {
                        format!("Start · {name}")
                    } else if k + 1 == n {
                        format!("End · back at {name}")
                    } else {
                        format!("{k} · {name}")
                    };
                    p.spawn((
                        Node {
                            align_items: AlignItems::Center,
                            column_gap: Val::Px(5.0),
                            padding: UiRect::all(Val::Px(5.0)),
                            ..default()
                        },
                        BackgroundColor(style::DARK),
                        BorderRadius::all(Val::Px(8.0)),
                    ))
                    .with_children(|r| {
                        r.spawn((
                            Node {
                                width: Val::Px(260.0),
                                overflow: Overflow::clip(),
                                ..default()
                            },
                            children![text(
                                f,
                                rule.terminus,
                                13.0,
                                if rule.terminus { style::ACCENT } else { style::TEXT },
                                label
                            )],
                        ));
                        if k > 0 {
                            for d in [-5i8, -1] {
                                r.spawn(button(f, format!("{d}"), Action::LeDue(k as u8, d), BtnKind::Small));
                            }
                            r.spawn((
                                Node {
                                    width: Val::Px(70.0),
                                    justify_content: JustifyContent::Center,
                                    ..default()
                                },
                                children![text(
                                    f,
                                    true,
                                    13.0,
                                    style::TEXT,
                                    match rule.due {
                                        Some(m) => format!("+{m} min"),
                                        None => "none".to_string(),
                                    }
                                )],
                            ));
                            for d in [1i8, 5] {
                                r.spawn(button(f, format!("+{d}"), Action::LeDue(k as u8, d), BtnKind::Small));
                            }
                            if k + 1 < n {
                                r.spawn(button(
                                    f,
                                    if rule.terminus { "Terminus ✔" } else { "Terminus" },
                                    Action::LeTerminus(k as u8),
                                    if rule.terminus { BtnKind::Primary } else { BtnKind::Small },
                                ));
                            }
                        }
                    });
                }
                if pages > 1 {
                    p.spawn(Node {
                        column_gap: Val::Px(8.0),
                        align_items: AlignItems::Center,
                        ..default()
                    })
                    .with_children(|r| {
                        r.spawn(button(f, "‹", Action::LePage(-1), BtnKind::Small));
                        r.spawn(text(f, false, 12.0, style::MUTED, format!("Page {} / {pages}", page + 1)));
                        r.spawn(button(f, "›", Action::LePage(1), BtnKind::Small));
                    });
                }
            });
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A square loop 0 -> 1 -> 2 -> 3 -> back, stops at points 0, 1 and 2 (stop ids 10, 11, 12).
    fn route() -> Route {
        Route {
            path: vec![
                Vec2::new(0.0, 0.0),
                Vec2::new(360.0, 0.0),
                Vec2::new(360.0, 360.0),
                Vec2::new(0.0, 360.0),
            ],
            stop_at: vec![Some(10), Some(11), Some(12), None],
        }
    }

    #[test]
    fn visits_count_the_return_to_the_first_stop() {
        let r = route();
        assert_eq!(visits(&r), 4);
        assert_eq!(ordinal(&r, 1), 1);
        assert_eq!(ordinal(&r, 2), 2);
        assert_eq!(ordinal(&r, 0), 3);
        assert_eq!(visit_stops(&r), vec![10, 11, 12, 10]);
    }

    #[test]
    fn rules_are_fitted_and_the_loop_ends_are_never_terminus() {
        let r = route();
        let bad = vec![
            StopRule {
                due: Some(3),
                terminus: true
            };
            9
        ];
        let fitted = fit(&r, &bad);
        assert_eq!(fitted.len(), 4);
        assert!(!fitted[0].terminus && !fitted[3].terminus);
        assert!(fitted[1].terminus && fitted[2].terminus);
        assert_eq!(fit(&r, &[]).len(), 4);
    }

    #[test]
    fn terminus_waits_only_when_early_and_punctuality_ignores_early() {
        assert_eq!(terminus_wait(100.0, 90.0, 20), 10.0);
        assert_eq!(terminus_wait(125.0, 90.0, 20), 0.0);
        assert!(on_time(105.0, 90.0, 20)); // early
        assert!(on_time(112.0, 90.0, 20)); // 2 minutes late is within the grace
        assert!(!on_time(113.0, 90.0, 20));
        assert!(real_seconds(10.0) > 0.0);
    }

    #[test]
    fn estimated_times_grow_along_the_line() {
        let r = route();
        let e = estimate(&r);
        assert_eq!(e.len(), 4);
        assert_eq!(e[0], 0);
        assert!(e.windows(2).all(|w| w[0] < w[1]), "{e:?}");
    }

    #[test]
    fn a_stop_is_a_terminus_at_most_twice() {
        let r = Route {
            path: vec![Vec2::ZERO, Vec2::X, Vec2::Y, Vec2::ONE, Vec2::NEG_X],
            stop_at: vec![Some(1), Some(2), Some(3), Some(2), Some(4)],
        };
        let mut rules = fit(&r, &[]);
        let stops = visit_stops(&r);
        assert_eq!(stops, vec![1, 2, 3, 2, 4, 1]);
        rules[1].terminus = true;
        assert_eq!(terminus_count(&r, &rules, 2), 1);
        rules[3].terminus = true;
        assert_eq!(terminus_count(&r, &rules, 2), MAX_TERMINUS_PER_STOP);
    }
}
