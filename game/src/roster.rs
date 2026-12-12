//! The Timetable menu: who may run when.
//!
//! * Each depot has shifts it operates (Early / Late / Night).
//! * Each bus can be limited to some shifts and can have a fixed driver.
//! * Each line can be limited to a bus group (Minibus, Solo, Double-decker, Articulated); the default
//!   is "All".
//!
//! `pick` is what the dispatcher asks when a trip needs a bus and a driver.

use bevy::prelude::*;

use crate::{
    extdepot::ExtDepots,
    fleet::{Catalog, Fleet},
    ops::{Shift, Staff},
    style,
    ui::{button, text, Action, BtnKind, GameUi, UiFonts},
    Lines,
};

pub use busmanager_sim::roster::*;

// --- Actions -----------------------------------------------------------------------------------------

pub fn roster_actions(
    mut events: EventReader<crate::ui::UiAction>,
    mut r: ResMut<Roster>,
    fleet: Res<Fleet>,
    research: Res<crate::research::Research>,
    mut eco: ResMut<crate::Economy>,
    real: Res<Time<Real>>,
) {
    for crate::ui::UiAction(a) in events.read() {
        match *a {
            Action::ToggleTimetable => {
                if !r.open && !research.done[crate::research::TIMETABLES] {
                    eco.say(
                        &real,
                        "Research Timetables first (Research menu, Operations)",
                    );
                    continue;
                }
                r.open = !r.open;
                r.version += 1;
            }
            Action::TtTab(t) => {
                r.tab = match t {
                    1 => Tab::Buses,
                    2 => Tab::Lines,
                    _ => Tab::Depots,
                };
                r.page = 0;
                r.version += 1;
            }
            Action::TtPage(d) => {
                let max = fleet.buses.len().saturating_sub(1) / PER_PAGE;
                r.page = (r.page as i32 + d as i32).clamp(0, max as i32) as usize;
                r.version += 1;
            }
            _ => {}
        }
    }
}

// --- UI ----------------------------------------------------------------------------------------------

#[derive(Component)]
pub struct TimetableModal;

fn shift_buttons(p: &mut ChildSpawnerCommands, f: &UiFonts, mask: u8, act: impl Fn(u8) -> Action) {
    for (i, s) in Shift::ALL.iter().enumerate() {
        let kind = if mask & bit(*s) != 0 {
            BtnKind::Primary
        } else {
            BtnKind::Small
        };
        p.spawn(button(f, s.short(), act(i as u8), kind));
    }
}

#[allow(clippy::too_many_arguments)]
pub fn roster_ui(
    mut commands: Commands,
    fonts: Res<UiFonts>,
    r: Res<Roster>,
    fleet: Res<Fleet>,
    staff: Res<Staff>,
    lines: Res<Lines>,
    catalog: Res<Catalog>,
    ext: Res<ExtDepots>,
    existing: Query<Entity, With<TimetableModal>>,
    mut last: Local<Option<(u32, u32, u32, usize)>>,
) {
    let key = (r.version, staff.version, fleet.version, lines.0.len());
    if *last == Some(key) {
        return;
    }
    *last = Some(key);
    for e in &existing {
        commands.entity(e).despawn();
    }
    if !r.open {
        return;
    }
    let f = &*fonts;
    commands
        .spawn((
            TimetableModal,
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
                    width: Val::Px(760.0),
                    max_width: Val::Percent(96.0),
                    max_height: Val::Vh(90.0),
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(10.0),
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
                    h.spawn(text(f, true, 24.0, style::TEXT, "Timetable"));
                    h.spawn(button(f, "Close", Action::ToggleTimetable, BtnKind::Small));
                });
                p.spawn(Node {
                    column_gap: Val::Px(6.0),
                    ..default()
                })
                .with_children(|t| {
                    for (i, (tab, name)) in [
                        (Tab::Depots, "Depots"),
                        (Tab::Buses, "Buses and drivers"),
                        (Tab::Lines, "Line groups"),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        let kind = if r.tab == tab {
                            BtnKind::Primary
                        } else {
                            BtnKind::Small
                        };
                        t.spawn(button(f, name, Action::TtTab(i as u8), kind));
                    }
                });
                match r.tab {
                    Tab::Depots => depots_tab(p, f, &r, &ext, &fleet),
                    Tab::Buses => buses_tab(p, f, &r, &fleet, &staff, &catalog, &ext),
                    Tab::Lines => lines_tab(p, f, &r, &lines, &fleet, &catalog),
                }
            });
        });
}

fn note(p: &mut ChildSpawnerCommands, f: &UiFonts, t: &str) {
    p.spawn(text(f, false, 12.0, style::MUTED, t));
}

/// A card laid out as one row (title left, controls right).
fn row_card() -> impl Bundle {
    (
        Node {
            justify_content: JustifyContent::SpaceBetween,
            align_items: AlignItems::Center,
            column_gap: Val::Px(8.0),
            padding: UiRect::all(Val::Px(10.0)),
            flex_shrink: 0.0,
            ..default()
        },
        BackgroundColor(style::DARK),
        BorderRadius::all(Val::Px(10.0)),
    )
}

fn row() -> Node {
    Node {
        justify_content: JustifyContent::SpaceBetween,
        align_items: AlignItems::Center,
        column_gap: Val::Px(8.0),
        ..default()
    }
}

fn depots_tab(
    p: &mut ChildSpawnerCommands,
    f: &UiFonts,
    r: &Roster,
    ext: &ExtDepots,
    fleet: &Fleet,
) {
    note(
        p,
        f,
        "Shifts a depot operates: its buses only start trips in these shifts (Early 05-13, Late 13-21, Night 21-05).",
    );
    for home in 0..=ext.list.len() {
        let n = fleet.buses.iter().filter(|b| b.home == home).count();
        p.spawn(row_card()).with_children(|c| {
            c.spawn(text(
                f,
                true,
                14.0,
                style::TEXT,
                format!("{} · {n} buses", ext.depot_name(home)),
            ));
            c.spawn(Node {
                column_gap: Val::Px(6.0),
                ..default()
            })
            .with_children(|b| {
                shift_buttons(b, f, r.depot_mask(home), |s| {
                    Action::DepotShift(home as u8, s)
                });
            });
        });
    }
}

fn buses_tab(
    p: &mut ChildSpawnerCommands,
    f: &UiFonts,
    r: &Roster,
    fleet: &Fleet,
    staff: &Staff,
    catalog: &Catalog,
    ext: &ExtDepots,
) {
    note(
        p,
        f,
        "Limit a bus to some shifts and give it a fixed driver (click the driver to cycle). A fixed driver only drives that bus.",
    );
    if fleet.buses.is_empty() {
        note(p, f, "No buses yet.");
        return;
    }
    let pages = fleet.buses.len().div_ceil(PER_PAGE);
    for b in fleet.buses.iter().skip(r.page * PER_PAGE).take(PER_PAGE) {
        let spec = catalog.0.get(b.spec);
        let driver = match r.bus_driver.get(&b.id).and_then(|d| staff.get(*d)) {
            Some(d) => format!("{} ({})", d.name, d.shift.short()),
            None => "Auto".to_string(),
        };
        p.spawn(row_card()).with_children(|c| {
            c.spawn(text(
                f,
                true,
                13.0,
                style::TEXT,
                format!(
                    "{} · {} · {}",
                    b.plate,
                    spec.map_or("?", |s| s.category.label()),
                    ext.depot_name(b.home)
                ),
            ));
            c.spawn(Node {
                column_gap: Val::Px(6.0),
                align_items: AlignItems::Center,
                ..default()
            })
            .with_children(|x| {
                shift_buttons(x, f, r.bus_mask(b.id), |s| Action::BusShift(b.id, s));
                x.spawn(button(
                    f,
                    format!("Driver: {driver}"),
                    Action::BusDriver(b.id),
                    if r.bus_driver.contains_key(&b.id) {
                        BtnKind::Primary
                    } else {
                        BtnKind::Small
                    },
                ));
            });
        });
    }
    p.spawn(row()).with_children(|c| {
        c.spawn(button(f, "Previous", Action::TtPage(-1), BtnKind::Small));
        c.spawn(text(
            f,
            false,
            12.0,
            style::MUTED,
            format!("Page {} of {pages}", r.page + 1),
        ));
        c.spawn(button(f, "Next", Action::TtPage(1), BtnKind::Small));
    });
}

fn lines_tab(
    p: &mut ChildSpawnerCommands,
    f: &UiFonts,
    r: &Roster,
    lines: &Lines,
    fleet: &Fleet,
    catalog: &Catalog,
) {
    note(
        p,
        f,
        "Which buses a line uses. \"All\" (default) lets any bus run it; a group lets only that category run it.",
    );
    if lines.0.is_empty() {
        note(p, f, "No lines yet.");
    }
    for (i, l) in lines.0.iter().enumerate() {
        let g = r.group(i);
        let wrong = fleet
            .buses
            .iter()
            .filter(|b| b.assigned == Some(i))
            .filter(|b| catalog.0.get(b.spec).is_some_and(|s| !g.allows(s.category)))
            .count();
        p.spawn(crate::finance::card()).with_children(|c| {
            c.spawn(text(
                f,
                true,
                14.0,
                style::TEXT,
                format!("Line {} · {}", i + 1, l.name),
            ));
            c.spawn(Node {
                column_gap: Val::Px(6.0),
                flex_wrap: FlexWrap::Wrap,
                ..default()
            })
            .with_children(|b| {
                for k in 0..5u8 {
                    let kind = if g.index() == k {
                        BtnKind::Primary
                    } else {
                        BtnKind::Small
                    };
                    b.spawn(button(
                        f,
                        Group::from_index(k).label(),
                        Action::LineGroup(i as u16, k),
                        kind,
                    ));
                }
            });
            if wrong > 0 {
                c.spawn(text(
                    f,
                    false,
                    12.0,
                    style::MUTED,
                    format!("{wrong} assigned bus(es) are not in this group and will not run this line."),
                ));
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fleet::Category;

    #[test]
    fn groups_allow_only_their_category() {
        assert!(Group::All.allows(Category::Articulated));
        let solo = Group::from_index(2);
        assert!(solo.allows(Category::Solo) && !solo.allows(Category::Minibus));
        for k in 0..5 {
            assert_eq!(Group::from_index(k).index(), k);
        }
    }

    #[test]
    fn shift_masks_decide_when_a_bus_may_run() {
        let mut r = Roster::default();
        let mut b = crate::fleet::test_bus(1);
        b.home = 0;
        assert!(r.shift_ok(&b, 8 * 60));
        r.bus_shifts.insert(1, bit(Shift::Late));
        assert!(!r.shift_ok(&b, 8 * 60));
        assert!(r.shift_ok(&b, 15 * 60));
        // The depot closes the late shift too
        r.depot_shifts.insert(0, bit(Shift::Early));
        assert!(!r.shift_ok(&b, 15 * 60));
        assert_eq!(Roster::toggle(ALL_SHIFTS, Shift::Night), 0b011);
    }

    #[test]
    fn roster_survives_saving() {
        let mut r = Roster::default();
        r.bus_driver.insert(3, 9);
        r.line_group.insert(1, Group::Only(CatKey::Solo));
        r.depot_shifts.insert(2, 1);
        let back = restore(&collect(&r));
        assert_eq!(back.bus_driver.get(&3), Some(&9));
        assert_eq!(back.group(1), Group::Only(CatKey::Solo));
        assert_eq!(back.depot_mask(2), 1);
        assert_eq!(back.depot_mask(0), ALL_SHIFTS);
    }
}

#[cfg(test)]
mod pick_tests {
    use super::*;
    use crate::fleet::Category;
    use crate::fleet::{builtin_specs, Item};
    use crate::ops::Driver;

    fn setup() -> (Fleet, Staff, Catalog) {
        let mut fleet = Fleet::default();
        assert!(fleet.place(Item::Stand, 5, 0));
        let mut b = crate::fleet::test_bus(1);
        b.bay = Some((5, 0));
        b.assigned = Some(0);
        fleet.buses.push(b);
        let mut staff = Staff::default();
        for (id, shift) in [(1, Shift::Early), (2, Shift::Early)] {
            staff.drivers.push(Driver {
                id,
                name: format!("D{id}"),
                skill: id as u8,
                shift,
                wage: 50.0,
                bus: None,
            });
        }
        (fleet, staff, Catalog(builtin_specs()))
    }

    #[test]
    fn picks_the_best_free_driver_by_default() {
        let (f, s, c) = setup();
        let r = Roster::default();
        assert!(matches!(pick(&f, &s, &r, &c, 0, 8 * 60), Pick::Found(1, 2)));
        // Nobody works at night
        assert!(matches!(
            pick(&f, &s, &r, &c, 0, 23 * 60),
            Pick::NotAllowed | Pick::NoDriver
        ));
    }

    #[test]
    fn a_fixed_driver_drives_only_his_bus() {
        let (f, s, c) = setup();
        let mut r = Roster::default();
        r.bus_driver.insert(1, 1);
        assert!(matches!(pick(&f, &s, &r, &c, 0, 8 * 60), Pick::Found(1, 1)));
        // A fixed driver is reserved: another bus would not get him
        let mut r2 = Roster::default();
        r2.bus_driver.insert(99, 2);
        assert!(matches!(
            pick(&f, &s, &r2, &c, 0, 8 * 60),
            Pick::Found(1, 1)
        ));
    }

    #[test]
    fn groups_and_shifts_can_leave_a_line_without_a_bus() {
        let (f, s, c) = setup();
        let mut r = Roster::default();
        // test bus is spec 0; make the line accept another category only
        let cat = c.0[0].category;
        let other = Category::ALL.iter().copied().find(|k| *k != cat).unwrap();
        r.line_group.insert(0, Group::Only(CatKey::of(other)));
        assert!(matches!(pick(&f, &s, &r, &c, 0, 8 * 60), Pick::NotAllowed));
        r.line_group.clear();
        r.bus_shifts.insert(1, bit(Shift::Late));
        assert!(matches!(pick(&f, &s, &r, &c, 0, 8 * 60), Pick::NotAllowed));
        assert!(matches!(pick(&f, &s, &r, &c, 5, 8 * 60), Pick::NoBus));
    }
}
