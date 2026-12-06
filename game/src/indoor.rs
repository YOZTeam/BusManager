//! Indoor view: click a room of your depot to look inside (roof off, furniture, the staff that
//! are resting or working there). "Leave building" or a click elsewhere goes back outside.

use bevy::{prelude::*, window::PrimaryWindow};

use crate::{
    depot::{DepotCamera, DepotHover, DepotView, View},
    fleet::{cell_at, Fleet, Item, Placed},
    lot::{building_box, BuildTool, DepotPanel},
    people::Person,
    style,
    ui::{button, text, Action, BtnKind, GameUi, UiAction, UiFonts},
    UiBlock,
};

#[derive(Resource, Default)]
pub struct Indoor {
    pub room: Option<Placed>,
    /// Camera before going inside: (target, height).
    saved: Option<(Vec3, f32)>,
}

#[derive(Component)]
pub struct IndoorBanner;
#[derive(Component)]
pub struct IndoorBody;

pub fn spawn_indoor_ui(mut commands: Commands) {
    commands.spawn((
        GameUi,
        IndoorBanner,
        Interaction::default(),
        Node {
            display: Display::None,
            position_type: PositionType::Absolute,
            top: Val::Px(14.0),
            left: Val::Px(340.0),
            padding: UiRect::axes(Val::Px(14.0), Val::Px(10.0)),
            border: UiRect::all(Val::Px(1.0)),
            ..default()
        },
        BackgroundColor(style::PANEL),
        style::panel_shadow(),
        BorderColor(style::PANEL_BORDER),
        BorderRadius::all(Val::Px(12.0)),
        children![(
            IndoorBody,
            Node {
                align_items: AlignItems::Center,
                column_gap: Val::Px(14.0),
                ..default()
            }
        )],
    ));
}

impl Indoor {
    fn enter(&mut self, pl: Placed, view: &mut DepotView) {
        if self.saved.is_none() {
            self.saved = Some((view.target, view.height));
        }
        let (bp, _, _) = building_box(&pl);
        view.target = bp;
        view.height = 26.0;
        self.room = Some(pl);
    }

    fn leave(&mut self, view: &mut DepotView) {
        if let Some((t, h)) = self.saved.take() {
            view.target = t;
            view.height = h;
        }
        self.room = None;
    }
}

/// Click a room to go in; click anywhere else (not on the room) to come out.
#[allow(clippy::too_many_arguments)]
pub fn indoor_pick(
    window: Single<&Window, With<PrimaryWindow>>,
    cam: Single<(&Camera, &GlobalTransform), With<DepotCamera>>,
    mouse: Res<ButtonInput<MouseButton>>,
    block: Res<UiBlock>,
    view: Res<View>,
    panel: Res<DepotPanel>,
    tool: Res<BuildTool>,
    hover: Res<DepotHover>,
    fleet: Res<Fleet>,
    mut dview: ResMut<DepotView>,
    mut indoor: ResMut<Indoor>,
) {
    // Leave when the depot is not what is shown any more or the player starts building.
    if indoor.room.is_some() && (*view != View::Depot || *panel == DepotPanel::Build) {
        indoor.leave(&mut dview);
        return;
    }
    if *view != View::Depot
        || *panel == DepotPanel::Build
        || *tool != BuildTool::None
        || block.0
        || !mouse.just_pressed(MouseButton::Left)
    {
        return;
    }
    let Some(cursor) = window.cursor_position() else {
        return;
    };
    let (camera, gt) = *cam;
    let Ok(ray) = camera.viewport_to_world(gt, cursor) else {
        return;
    };
    // Ground point under the cursor.
    let dir = *ray.direction;
    let hit = (dir.y.abs() > 1e-4)
        .then(|| -ray.origin.y / dir.y)
        .filter(|t| *t > 0.0)
        .map(|t| ray.origin + dir * t);
    let room = hit
        .and_then(|p| cell_at(p.x, p.z))
        .and_then(|c| fleet.placed_at(c))
        .map(|i| fleet.placed[i])
        .filter(|p| matches!(p.item, Item::Room(_)));
    match room {
        Some(pl) if hover.0.is_none() => indoor.enter(pl, &mut dview),
        _ => {
            if indoor.room.is_some() && hover.0.is_none() {
                indoor.leave(&mut dview);
            }
        }
    }
}

pub fn indoor_actions(
    mut events: EventReader<UiAction>,
    mut indoor: ResMut<Indoor>,
    mut dview: ResMut<DepotView>,
    fleet: Res<Fleet>,
) {
    for UiAction(a) in events.read() {
        if *a == Action::LeaveRoom {
            indoor.leave(&mut dview);
        }
    }
    // The room can be demolished while we look at it.
    if let Some(pl) = indoor.room {
        if !fleet.placed.contains(&pl) {
            indoor.leave(&mut dview);
        }
    }
}

pub fn sync_banner(
    mut commands: Commands,
    fonts: Res<UiFonts>,
    indoor: Res<Indoor>,
    view: Res<View>,
    people: Query<&Person>,
    body: Single<Entity, With<IndoorBody>>,
    mut banner: Single<&mut Node, (With<IndoorBanner>, Without<IndoorBody>)>,
    stock: Res<crate::stock::Stock>,
    clock: Res<crate::ops::GameClock>,
    fleet: Res<Fleet>,
    eco: Res<crate::Economy>,
    mut last: Local<Option<(Option<Placed>, usize, u32, u32, u32)>>,
) {
    let on = indoor.room.is_some() && *view == View::Depot;
    let want = if on { Display::Flex } else { Display::None };
    if banner.display != want {
        banner.display = want;
    }
    let Some(pl) = indoor.room.filter(|_| on) else {
        *last = None;
        return;
    };
    let Placed {
        item: Item::Room(room),
        ..
    } = pl
    else {
        return;
    };
    let (bp, bw, bd) = building_box(&pl);
    let inside = people
        .iter()
        .filter(|p| {
            let d = p.target - bp;
            d.x.abs() <= bw / 2.0 && d.z.abs() <= bd / 2.0 && !p.leaving
        })
        .count();
    let key = (
        indoor.room,
        inside,
        stock.version,
        (clock.abs / 2.0) as u32,
        (eco.money / 50.0) as u32,
    );
    if *last == Some(key) {
        return;
    }
    *last = Some(key);
    let f = &*fonts;
    commands.entity(*body).despawn_related::<Children>();
    if room == crate::fleet::Room::Storage {
        commands.entity(*body).with_children(|p| {
            storage_panel(p, f, &stock, &clock, &fleet, inside);
        });
        return;
    }
    commands.entity(*body).with_children(|p| {
        p.spawn(text(
            f,
            true,
            15.0,
            style::TEXT,
            format!("Inside: {}", room.label()),
        ));
        p.spawn(text(
            f,
            false,
            12.0,
            style::MUTED,
            format!("{inside} staff here · {}", room.blurb()),
        ));
        p.spawn(button(
            f,
            "Leave building",
            Action::LeaveRoom,
            BtnKind::Primary,
        ));
    });
}

/// The storage's inside: what is on the shelves and the order form.
fn storage_panel(
    p: &mut ChildSpawnerCommands,
    f: &UiFonts,
    stock: &crate::stock::Stock,
    clock: &crate::ops::GameClock,
    fleet: &Fleet,
    inside: usize,
) {
    use crate::{fleet::PARTS, stock::Stock, ui::fmt_money};
    let cap = Stock::capacity(fleet);
    p.spawn(Node {
        flex_direction: FlexDirection::Column,
        row_gap: Val::Px(4.0),
        ..default()
    })
    .with_children(|c| {
        c.spawn(Node {
            justify_content: JustifyContent::SpaceBetween,
            align_items: AlignItems::Center,
            column_gap: Val::Px(30.0),
            ..default()
        })
        .with_children(|h| {
            h.spawn(text(
                f,
                true,
                15.0,
                style::TEXT,
                format!(
                    "Inside: Parts storage · {} of {} parts held · {} staff here",
                    stock.held(),
                    cap,
                    inside
                ),
            ));
            h.spawn(button(
                f,
                "Leave building",
                Action::LeaveRoom,
                BtnKind::Primary,
            ));
        });
        c.spawn(text(
            f,
            false,
            12.0,
            style::MUTED,
            format!(
                "Mechanics fit parts from here. Ordered parts cost 60% of the shop price. {}",
                crate::stock::van_text(stock, clock)
            ),
        ));
        for (k, (name, _, _)) in PARTS.iter().enumerate() {
            c.spawn(Node {
                align_items: AlignItems::Center,
                column_gap: Val::Px(8.0),
                ..default()
            })
            .with_children(|r| {
                r.spawn((
                    Node {
                        min_width: Val::Px(92.0),
                        ..default()
                    },
                    children![text(f, true, 13.0, style::TEXT, *name)],
                ));
                r.spawn((
                    Node {
                        min_width: Val::Px(70.0),
                        ..default()
                    },
                    children![text(
                        f,
                        false,
                        13.0,
                        crate::stock::stock_color(stock.units[k]),
                        format!("In stock {}", stock.units[k])
                    )],
                ));
                r.spawn(button(f, "–", Action::PartQty(k as u8, -1), BtnKind::Small));
                r.spawn((
                    Node {
                        min_width: Val::Px(26.0),
                        justify_content: JustifyContent::Center,
                        ..default()
                    },
                    children![text(
                        f,
                        true,
                        14.0,
                        style::TEXT,
                        format!("{}", stock.draft[k])
                    )],
                ));
                r.spawn(button(f, "+", Action::PartQty(k as u8, 1), BtnKind::Small));
                r.spawn(button(f, "+5", Action::PartQty(k as u8, 5), BtnKind::Small));
                r.spawn(text(
                    f,
                    false,
                    12.0,
                    style::MUTED,
                    format!("{} each", fmt_money(Stock::unit_price(k))),
                ));
            });
        }
        c.spawn(Node {
            align_items: AlignItems::Center,
            column_gap: Val::Px(12.0),
            ..default()
        })
        .with_children(|r| {
            r.spawn(button(
                f,
                format!(
                    "Order {} parts · {}",
                    stock.draft_units(),
                    fmt_money(stock.draft_cost())
                ),
                Action::PartOrder,
                BtnKind::Primary,
            ));
        });
    });
}
