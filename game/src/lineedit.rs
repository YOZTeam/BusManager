//! The line editor: a scheduled time for each stop and terminus stops.
//!
//! * Time: minutes after the line's departure at which the driver should reach the stop. Arriving early or
//!   late changes nothing for the bus: it lets people on and off and drives on without waiting. The editor
//!   only shows how often the line is on time.
//! * Terminus: everybody gets off, the driver waits until the stop's time (no wait when late), then
//!   people board for the way on. A physical stop can be a terminus at most twice (out-and-back lines
//!   pass it on the way out and on the way back).

use bevy::prelude::*;

pub use busmanager_sim::stoprules::*;

use crate::{
    osm::MapData,
    style,
    ui::{button, text, Action, BtnKind, GameUi, UiAction, UiFonts},
    Lines,
};

const PAGE: usize = 9;

// --- The window -------------------------------------------------------------------------------------

#[derive(Resource, Default)]
pub struct LineEdit {
    pub open: Option<usize>,
    pub page: usize,
    pub version: u32,
}

#[derive(Component)]
pub struct LineEditModal;

pub fn actions(mut events: EventReader<UiAction>, mut edit: ResMut<LineEdit>) {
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
