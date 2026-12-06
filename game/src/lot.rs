//! Depot v2: the player's lot. Parking stands are bought and placed one by one, the lot can be
//! expanded, and rooms (workshop, wash bay, ...) can be built. This module draws all of that in the
//! 3D depot and handles the build tools and the "Build" panel.

use bevy::prelude::*;
use bevy::window::PrimaryWindow;

use crate::{
    depot::{DepotCamera, View, BAY_L, BAY_W},
    fleet::{
        cell_at, footprint_center, Cell, Fleet, Item, Placed, Room, CELL, GRID_COLS, GRID_ROWS,
        LOT_EXPAND_COST, LOT_LEVEL_COLS,
    },
    style,
    ui::{button, fmt_money, text, Action, BtnKind, UiAction, UiFonts},
    Economy, GameWorld, UiBlock,
};

/// Which side panel of the depot is open (`Closed` shows only the selected bus).
#[derive(Resource, Default, Clone, Copy, PartialEq, Eq, Debug)]
pub enum DepotPanel {
    #[default]
    Closed,
    Shop,
    Build,
}

/// The active build tool.
#[derive(Resource, Default, Clone, Copy, PartialEq, Eq, Debug)]
pub enum BuildTool {
    #[default]
    None,
    Place(Item),
    Remove,
}

impl BuildTool {
    /// Tool codes used by `Action::BuildTool`: 0 none, 1 demolish, 2.. = item code + 2.
    pub fn from_code(n: u8) -> BuildTool {
        match n {
            0 => BuildTool::None,
            1 => BuildTool::Remove,
            n => Item::from_code(n - 2)
                .map(BuildTool::Place)
                .unwrap_or(BuildTool::None),
        }
    }
}

/// Cell under the cursor while a build tool is active.
#[derive(Resource, Default)]
pub struct BuildHover(pub Option<Cell>);

#[derive(Component)]
pub struct LotVisual;

/// Where an item's top-left corner goes when the cursor is over `cell` (the item is centred on it).
pub fn anchor(item: Item, cell: Cell) -> Cell {
    let (w, h) = item.size();
    (cell.0 - (w - 1) / 2, cell.1 - (h - 1) / 2)
}

/// What the lot looks like; used both for the game and for the menu backdrop.
pub struct LotState {
    pub placed: Vec<Placed>,
    pub level: u8,
    pub show_grid: bool,
    /// Item being placed: (item, c, r, fits).
    pub ghost: Option<(Item, i32, i32, bool)>,
    /// Item under the cursor with the demolish tool.
    pub doomed: Option<Placed>,
    /// Building shown from the inside (roof off, furniture visible).
    pub inside: Option<Placed>,
}

/// A fully built lot for the main-menu backdrop (also used to park its buses).
pub fn demo_layout() -> Vec<Placed> {
    let mut v = Vec::new();
    for r in [0, 6] {
        for c in 5..13 {
            v.push(Placed {
                item: Item::Stand,
                c,
                r,
            });
        }
    }
    for (room, (c, r)) in [
        (Room::Workshop, (0, 0)),
        (Room::WashBay, (0, 3)),
        (Room::FuelStation, (0, 5)),
        (Room::BreakRoom, (0, 8)),
    ] {
        v.push(Placed {
            item: Item::Room(room),
            c,
            r,
        });
    }
    v
}

/// The building of a room: (centre on the ground, width, depth). It sits on the west side of its
/// footprint and the door faces east (+x).
/// Empty space between a room's walls and the edge of its cells.
const ROOM_MARGIN: f32 = 1.8;

pub fn building_box(pl: &Placed) -> (Vec3, f32, f32) {
    let (w, h) = pl.item.size();
    let p = pl.center();
    let (fw, fd) = (w as f32 * CELL, h as f32 * CELL);
    // Leave a clear alley around every building so two next to each other stay two buildings.
    let (bw, bd, margin) = if pl.item == Item::Room(Room::FuelStation) {
        (fw * 0.45, fd - 2.0, 1.0)
    } else {
        (fw - 2.0 * ROOM_MARGIN, fd - 2.0 * ROOM_MARGIN, ROOM_MARGIN)
    };
    (
        Vec3::new(p.x - fw / 2.0 + margin + bw / 2.0, 0.0, p.z),
        bw,
        bd,
    )
}

/// Furniture of a room seen from the inside: (material 0 wood, 1 steel, 2 room colour, 3 dark,
/// 4 blue, 5 red; offset from the building centre; size).
pub fn interior_items(room: Room, bw: f32, bd: f32) -> Vec<(u8, Vec3, Vec3)> {
    let mut v: Vec<(u8, Vec3, Vec3)> = Vec::new();
    match room {
        Room::Workshop => {
            for z in [-bd * 0.22, bd * 0.22] {
                v.push((1, Vec3::new(0.5, 0.3, z), Vec3::new(4.2, 0.25, 2.0)));
                for (dx, dz) in [(-1.9, -0.8), (-1.9, 0.8), (2.9, -0.8), (2.9, 0.8)] {
                    v.push((3, Vec3::new(dx, 1.1, z + dz), Vec3::new(0.25, 2.2, 0.25)));
                }
            }
            v.push((
                0,
                Vec3::new(-bw / 2.0 + 0.9, 0.5, 0.0),
                Vec3::new(1.0, 1.0, bd * 0.35),
            ));
            for z in [-bd / 2.0 + 1.2, bd / 2.0 - 1.2] {
                v.push((
                    5,
                    Vec3::new(-bw / 2.0 + 0.9, 0.85, z),
                    Vec3::new(1.0, 1.7, 1.4),
                ));
            }
        }
        Room::WashBay => {
            for x in [-bw * 0.15, bw * 0.15] {
                for z in [-bd * 0.38, bd * 0.38] {
                    v.push((4, Vec3::new(x, 1.5, z), Vec3::new(0.4, 3.0, 0.4)));
                }
                v.push((4, Vec3::new(x, 3.0, 0.0), Vec3::new(0.5, 0.5, bd * 0.8)));
                v.push((3, Vec3::new(x, 1.3, -bd * 0.22), Vec3::new(0.5, 2.4, 0.5)));
                v.push((3, Vec3::new(x, 1.3, bd * 0.22), Vec3::new(0.5, 2.4, 0.5)));
            }
            v.push((1, Vec3::new(0.0, 0.16, 0.0), Vec3::new(bw * 0.8, 0.03, 0.6)));
            v.push((
                4,
                Vec3::new(-bw / 2.0 + 1.0, 0.8, 0.0),
                Vec3::new(1.4, 1.6, 1.4),
            ));
        }
        Room::FuelStation => {
            v.push((0, Vec3::new(1.4, 0.5, 0.0), Vec3::new(0.8, 1.0, bd * 0.35)));
            v.push((
                1,
                Vec3::new(-bw / 2.0 + 0.6, 1.0, 0.0),
                Vec3::new(0.5, 2.0, bd * 0.6),
            ));
            for z in [-2.0, 0.0, 2.0] {
                v.push((
                    5,
                    Vec3::new(-bw / 2.0 + 1.0, 1.3, z),
                    Vec3::new(0.3, 0.4, 0.8),
                ));
            }
        }
        Room::BreakRoom => {
            v.push((0, Vec3::new(0.5, 0.4, 0.0), Vec3::new(2.0, 0.8, 1.2)));
            for (dx, dz) in [(-0.8, 1.2), (1.8, 1.2), (-0.8, -1.2), (1.8, -1.2)] {
                v.push((3, Vec3::new(dx + 0.0, 0.25, dz), Vec3::new(0.5, 0.5, 0.5)));
            }
            v.push((
                2,
                Vec3::new(-bw / 2.0 + 1.0, 0.4, 0.0),
                Vec3::new(1.0, 0.8, 3.0),
            ));
            v.push((
                1,
                Vec3::new(bw / 2.0 - 1.0, 0.6, -bd / 2.0 + 1.0),
                Vec3::new(0.6, 1.2, 0.6),
            ));
        }
        Room::Storage => {
            // Rows of shelves with boxes on them, and a pallet by the door.
            for z in [-bd * 0.28, 0.0, bd * 0.28] {
                v.push((1, Vec3::new(-0.4, 1.0, z), Vec3::new(bw * 0.55, 2.0, 0.5)));
                for k in 0..3 {
                    let x = -0.4 + (k as f32 - 1.0) * bw * 0.17;
                    v.push((0, Vec3::new(x, 1.3, z), Vec3::new(0.8, 0.5, 0.45)));
                }
            }
            v.push((
                0,
                Vec3::new(bw / 2.0 - 1.0, 0.15, 0.0),
                Vec3::new(1.2, 0.3, 1.2),
            ));
        }
        Room::ChangingRoom => {
            // As many lockers as fit along the wall.
            let lockers = ((bd - 1.0).floor() as i32).clamp(1, 7);
            for i in 0..lockers {
                let z = -bd / 2.0 + 1.0 + i as f32 * 1.0;
                let m = if i % 2 == 0 { 2 } else { 1 };
                v.push((
                    m,
                    Vec3::new(-bw / 2.0 + 0.5, 1.0, z),
                    Vec3::new(0.6, 2.0, 0.9),
                ));
            }
            for x in [-0.5, 2.5] {
                v.push((0, Vec3::new(x, 0.25, 0.0), Vec3::new(0.6, 0.5, bd * 0.6)));
            }
        }
    }
    v
}

fn mat(materials: &mut Assets<StandardMaterial>, c: Color, rough: f32) -> Handle<StandardMaterial> {
    materials.add(StandardMaterial {
        base_color: c,
        perceptual_roughness: rough,
        ..default()
    })
}

fn glow(materials: &mut Assets<StandardMaterial>, c: Color) -> Handle<StandardMaterial> {
    materials.add(StandardMaterial {
        base_color: c,
        unlit: true,
        alpha_mode: AlphaMode::Blend,
        ..default()
    })
}

pub fn spawn_lot(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    st: &LotState,
) {
    let cube = meshes.add(Cuboid::new(1.0, 1.0, 1.0));
    let pad = mat(materials, style::rgb(0x7d, 0x80, 0x86), 0.9);
    let line = mat(materials, style::rgb(0xf2, 0xf2, 0xee), 0.8);
    let wall = mat(materials, style::rgb(0xe6, 0xdf, 0xcf), 0.85);
    let door = mat(materials, style::rgb(0x3a, 0x40, 0x48), 0.6);
    let locked = glow(materials, Color::srgba(0.80, 0.52, 0.18, 0.45));
    let free = glow(materials, Color::srgba(0.20, 0.75, 0.35, 0.16));
    let del = glow(materials, Color::srgba(0.85, 0.25, 0.25, 0.45));
    let hov_ok = glow(materials, Color::srgba(0.25, 0.9, 0.4, 0.55));
    let hov_bad = glow(materials, Color::srgba(0.95, 0.3, 0.3, 0.55));

    let mut put = |m: &Handle<StandardMaterial>, pos: Vec3, scale: Vec3| {
        commands.spawn((
            Mesh3d(cube.clone()),
            MeshMaterial3d(m.clone()),
            Transform::from_translation(pos).with_scale(scale),
            LotVisual,
            GameWorld,
        ));
    };
    // The paved depot area: only what you own is asphalt, the rest stays green land until a
    // research turns it into depot area.
    {
        let asphalt = mat(materials, style::rgb(0x6f, 0x72, 0x78), 0.9);
        let mark = mat(materials, style::rgb(0xe8, 0xc5, 0x3a), 0.8);
        let x0 = crate::fleet::GRID_X0 - 5.0;
        let x1 = crate::depot::lot_edge(st.level);
        let z0 = crate::fleet::GRID_Z0 - 5.0;
        let z1 = crate::fleet::GRID_Z0 + GRID_ROWS as f32 * CELL + 5.0;
        put(
            &asphalt,
            Vec3::new((x0 + x1) / 2.0, -0.05, (z0 + z1) / 2.0),
            Vec3::new(x1 - x0, 0.2, z1 - z0),
        );
        if x1 < crate::depot::lot_edge(2) - 0.1 {
            // Survey marks where the depot ends for now.
            let mut z = z0 + 1.0;
            while z < z1 - 1.0 {
                put(
                    &mark,
                    Vec3::new(x1 + 0.3, 0.07, z),
                    Vec3::new(0.35, 0.04, 2.0),
                );
                z += 4.0;
            }
        }
    }
    let cell_center =
        |c: i32, r: i32| footprint_center(Item::Stand, c, r) - Vec3::new(0.0, 0.0, 1.5 * CELL);

    // Land that still has to be bought, and (while building) the free spots of your lot.
    for c in 0..GRID_COLS {
        for r in 0..GRID_ROWS {
            let owned = c < LOT_LEVEL_COLS[(st.level as usize).min(2)];
            let p = cell_center(c, r);
            if !owned {
                if c >= 5 && st.show_grid {
                    put(
                        &locked,
                        p + Vec3::new(0.0, 0.1, 0.0),
                        Vec3::new(CELL - 0.3, 0.04, CELL - 0.3),
                    );
                }
            } else if st.show_grid && !st.placed.iter().any(|q| q.covers((c, r))) {
                put(
                    &free,
                    p + Vec3::new(0.0, 0.09, 0.0),
                    Vec3::new(CELL - 0.3, 0.03, CELL - 0.3),
                );
            }
        }
    }

    for pl in &st.placed {
        let p = pl.center();
        let (w, _) = pl.item.size();
        match pl.item {
            Item::Stand => {
                put(
                    &pad,
                    p + Vec3::new(0.0, 0.07, 0.0),
                    Vec3::new(BAY_W - 0.3, 0.03, BAY_L),
                );
                for dx in [-BAY_W / 2.0, BAY_W / 2.0] {
                    put(
                        &line,
                        p + Vec3::new(dx, 0.1, 0.0),
                        Vec3::new(0.14, 0.02, BAY_L),
                    );
                }
                put(
                    &line,
                    p + Vec3::new(0.0, 0.1, -BAY_L / 2.0),
                    Vec3::new(BAY_W, 0.02, 0.14),
                );
            }
            Item::Room(r) => {
                let (cr, cg, cb) = r.color();
                let accent = mat(materials, style::rgb(cr, cg, cb), 0.7);
                let fw = w as f32 * CELL;
                let (bp, bw, bd) = building_box(pl);
                let bx = bp.x;
                if st.inside == Some(*pl) {
                    // Cut-away: floor, knee-high walls and the furniture.
                    let floor = mat(materials, style::rgb(0xcf, 0xca, 0xbc), 0.9);
                    let wood = mat(materials, style::rgb(0x8a, 0x62, 0x3d), 0.8);
                    let steel = mat(materials, style::rgb(0xa9, 0xb0, 0xb8), 0.5);
                    let dark = mat(materials, style::rgb(0x2f, 0x33, 0x3a), 0.7);
                    let blue = mat(materials, style::rgb(0x3a, 0x8f, 0xd8), 0.6);
                    let red = mat(materials, style::rgb(0xc8, 0x2e, 0x2e), 0.6);
                    put(
                        &floor,
                        bp + Vec3::new(0.0, 0.12, 0.0),
                        Vec3::new(bw, 0.1, bd),
                    );
                    let t = 0.4;
                    put(
                        &wall,
                        bp + Vec3::new(-bw / 2.0, 0.6, 0.0),
                        Vec3::new(t, 1.2, bd),
                    );
                    for dz in [-bd / 2.0, bd / 2.0] {
                        put(&wall, bp + Vec3::new(0.0, 0.6, dz), Vec3::new(bw, 1.2, t));
                    }
                    let seg = (bd - 4.0).max(1.0) / 2.0;
                    for dz in [-(2.0 + seg / 2.0), 2.0 + seg / 2.0] {
                        put(
                            &wall,
                            bp + Vec3::new(bw / 2.0, 0.6, dz),
                            Vec3::new(t, 1.2, seg),
                        );
                    }
                    put(
                        &accent,
                        bp + Vec3::new(0.0, 1.25, -bd / 2.0),
                        Vec3::new(bw + 0.4, 0.12, t + 0.1),
                    );
                    put(
                        &accent,
                        bp + Vec3::new(-bw / 2.0, 1.25, 0.0),
                        Vec3::new(t + 0.1, 0.12, bd),
                    );
                    for (m, off, size) in interior_items(r, bw, bd) {
                        let mh = match m {
                            0 => &wood,
                            1 => &steel,
                            2 => &accent,
                            3 => &dark,
                            4 => &blue,
                            _ => &red,
                        };
                        put(mh, bp + off, size);
                    }
                } else {
                    // Neighbouring rooms get slightly different walls and a dark base.
                    let tints = [(0xe6, 0xdf, 0xcf), (0xd3, 0xd8, 0xde), (0xe9, 0xd5, 0xbd)];
                    let (tr, tg, tb) = tints[((pl.c + pl.r).rem_euclid(3)) as usize];
                    let wall_here = mat(materials, style::rgb(tr, tg, tb), 0.85);
                    let base = mat(materials, style::rgb(0x4a, 0x4f, 0x57), 0.8);
                    put(
                        &wall_here,
                        bp + Vec3::new(0.0, 2.4, 0.0),
                        Vec3::new(bw, 4.8, bd),
                    );
                    put(
                        &base,
                        bp + Vec3::new(0.0, 0.3, 0.0),
                        Vec3::new(bw + 0.4, 0.6, bd + 0.4),
                    );
                    put(
                        &accent,
                        bp + Vec3::new(0.0, 5.0, 0.0),
                        Vec3::new(bw + 0.6, 0.5, bd + 0.6),
                    );
                    put(
                        &door,
                        bp + Vec3::new(bw / 2.0 + 0.05, 1.5, 0.0),
                        Vec3::new(0.15, 3.0, (bd * 0.35).min(4.0)),
                    );
                    put(
                        &accent,
                        bp + Vec3::new(bw / 2.0 + 0.08, 4.0, 0.0),
                        Vec3::new(0.15, 1.0, (bd * 0.55).min(6.0)),
                    );
                }
                if r == Room::FuelStation {
                    // Pump island with a canopy.
                    let cx = bx + bw / 2.0 + (fw - bw - 2.0) / 2.0 + 0.5;
                    put(
                        &accent,
                        Vec3::new(cx, 3.4, p.z),
                        Vec3::new(fw - bw - 2.5, 0.4, bd * 0.6),
                    );
                    put(&door, Vec3::new(cx, 1.0, p.z), Vec3::new(0.8, 2.0, 1.4));
                }
            }
        }
    }

    // Tool overlays.
    if let Some(d) = &st.doomed {
        let (w, h) = d.item.size();
        put(
            &del,
            d.center() + Vec3::new(0.0, 0.2, 0.0),
            Vec3::new(w as f32 * CELL, 0.05, h as f32 * CELL),
        );
    }
    if let Some((item, c, r, ok)) = st.ghost {
        let (w, h) = item.size();
        put(
            if ok { &hov_ok } else { &hov_bad },
            footprint_center(item, c, r) + Vec3::new(0.0, 0.25, 0.0),
            Vec3::new(w as f32 * CELL - 0.2, 0.05, h as f32 * CELL - 0.2),
        );
    }
}

/// Redraws the lot whenever something about it changes.
pub fn sync_lot(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    fleet: Res<Fleet>,
    panel: Res<DepotPanel>,
    tool: Res<BuildTool>,
    hover: Res<BuildHover>,
    existing: Query<Entity, With<LotVisual>>,
    indoor: Res<crate::indoor::Indoor>,
    mut last: Local<Option<(u32, DepotPanel, BuildTool, Option<Cell>, Option<Placed>)>>,
) {
    let key = (fleet.version, *panel, *tool, hover.0, indoor.room);
    if *last == Some(key) && !existing.is_empty() {
        return;
    }
    *last = Some(key);
    for e in &existing {
        commands.entity(e).despawn();
    }
    let build = *panel == DepotPanel::Build;
    let mut ghost = None;
    let mut doomed = None;
    if build {
        if let Some(cell) = hover.0 {
            match *tool {
                BuildTool::Place(item) => {
                    let (c, r) = anchor(item, cell);
                    ghost = Some((item, c, r, fleet.can_place(item, c, r).is_ok()));
                }
                BuildTool::Remove => {
                    doomed = fleet.placed_at(cell).map(|i| fleet.placed[i]);
                }
                BuildTool::None => {}
            }
        }
    }
    spawn_lot(
        &mut commands,
        &mut meshes,
        &mut materials,
        &LotState {
            placed: fleet.placed.clone(),
            level: fleet.lot_level,
            show_grid: build && *tool != BuildTool::None,
            ghost,
            doomed,
            inside: indoor.room,
        },
    );
}

/// Main-menu backdrop: a fully built lot.
pub fn menu_lot(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    spawn_lot(
        &mut commands,
        &mut meshes,
        &mut materials,
        &LotState {
            placed: demo_layout(),
            level: 2,
            show_grid: false,
            ghost: None,
            doomed: None,
            inside: None,
        },
    );
}

/// Cursor -> cell, click -> place or demolish.
pub fn build_input(
    window: Single<&Window, With<PrimaryWindow>>,
    cam: Single<(&Camera, &GlobalTransform), With<DepotCamera>>,
    mouse: Res<ButtonInput<MouseButton>>,
    block: Res<UiBlock>,
    panel: Res<DepotPanel>,
    tool: Res<BuildTool>,
    mut hover: ResMut<BuildHover>,
    mut fleet: ResMut<Fleet>,
    mut eco: ResMut<Economy>,
    real: Res<Time<Real>>,
) {
    let active = *panel == DepotPanel::Build && *tool != BuildTool::None && !block.0;
    let mut now = None;
    if active {
        if let Some(cursor) = window.cursor_position() {
            let (camera, gt) = *cam;
            if let Ok(ray) = camera.viewport_to_world(gt, cursor) {
                if ray.direction.y.abs() > 1e-4 {
                    let t = -ray.origin.y / ray.direction.y;
                    let g = ray.origin + *ray.direction * t;
                    now = cell_at(g.x, g.z);
                }
            }
        }
    }
    if hover.0 != now {
        hover.0 = now;
    }
    let Some(cell) = now else { return };
    if !mouse.just_pressed(MouseButton::Left) {
        return;
    }
    match *tool {
        BuildTool::Place(item) => {
            let (c, r) = anchor(item, cell);
            let price = item.price();
            if let Err(why) = fleet.can_place(item, c, r) {
                eco.say(&real, why);
            } else if eco.money < price {
                eco.say(
                    &real,
                    format!(
                        "Not enough money: {} costs {}",
                        item.label(),
                        fmt_money(price)
                    ),
                );
            } else if fleet.place(item, c, r) {
                eco.money -= price;
                eco.costs += price;
                if item != Item::Stand {
                    eco.say(&real, format!("{} built", item.label()));
                }
            }
        }
        BuildTool::Remove => match fleet.remove_at(cell) {
            Ok(p) => {
                let refund = p.item.price() * 0.5;
                eco.money += refund;
                eco.say(
                    &real,
                    format!("{} removed, refunded {}", p.item.label(), fmt_money(refund)),
                );
            }
            Err(why) => eco.say(&real, why),
        },
        BuildTool::None => {}
    }
}

pub fn lot_actions(
    mut events: EventReader<UiAction>,
    mut fleet: ResMut<Fleet>,
    mut eco: ResMut<Economy>,
    real: Res<Time<Real>>,
    mut panel: ResMut<DepotPanel>,
    mut tool: ResMut<BuildTool>,
    mut view: ResMut<View>,
    research: Res<crate::research::Research>,
) {
    for UiAction(a) in events.read() {
        match *a {
            Action::OpenPanel(n) => {
                let want = if n == 0 {
                    DepotPanel::Shop
                } else {
                    DepotPanel::Build
                };
                if *view == View::Depot && *panel == want {
                    *panel = DepotPanel::Closed;
                } else {
                    *panel = want;
                    *view = View::Depot;
                }
                *tool = BuildTool::None;
            }
            Action::SetView(v) => {
                if v == View::Depot {
                    // The plain depot button never shows the shop.
                    *panel = DepotPanel::Closed;
                }
                *tool = BuildTool::None;
            }
            Action::BuildTool(n) => {
                let want = BuildTool::from_code(n);
                *tool = if *tool == want { BuildTool::None } else { want };
                fleet.version += 1;
            }
            Action::ExpandLot => {
                let lvl = fleet.lot_level as usize;
                if lvl >= 2 {
                    continue;
                }
                let cost = LOT_EXPAND_COST[lvl];
                if !research.lot_unlocked(lvl) {
                    eco.say(&real, "Research the lot expansion first (flask button)");
                } else if eco.money < cost {
                    eco.say(
                        &real,
                        format!("Not enough money: expanding costs {}", fmt_money(cost)),
                    );
                } else {
                    eco.money -= cost;
                    eco.costs += cost;
                    fleet.lot_level += 1;
                    fleet.version += 1;
                    eco.say(&real, "The lot has been expanded");
                }
            }
            _ => {}
        }
    }
}

/// Content of the "Build" panel.
pub fn build_body(
    p: &mut ChildSpawnerCommands,
    f: &UiFonts,
    fleet: &Fleet,
    tool: BuildTool,
    research: &crate::research::Research,
) {
    p.spawn(text(f, true, 12.0, style::MUTED, "BUILD ON YOUR LOT"));
    p.spawn(text(
        f,
        false,
        12.0,
        style::MUTED,
        format!(
            "Pick something, then click anywhere on your lot. {} stands · {} buses.",
            fleet.stand_count(),
            fleet.count_at(0)
        ),
    ));
    let items = [
        Item::Stand,
        Item::Room(Room::FuelStation),
        Item::Room(Room::Workshop),
        Item::Room(Room::WashBay),
        Item::Room(Room::BreakRoom),
        Item::Room(Room::ChangingRoom),
        Item::Room(Room::Storage),
    ];
    for item in items {
        let selected = tool == BuildTool::Place(item);
        let (count, blurb, upkeep) = match item {
            Item::Stand => (
                fleet.stand_count(),
                "Every bus needs its own stand".to_string(),
                0.0,
            ),
            Item::Room(r) => (fleet.room_count(r), r.blurb().to_string(), r.upkeep()),
        };
        let sub = if upkeep > 0.0 {
            format!("{blurb} · {}/day", fmt_money(upkeep))
        } else {
            blurb
        };
        p.spawn((
            Node {
                align_items: AlignItems::Center,
                column_gap: Val::Px(8.0),
                ..default()
            },
            children![
                (
                    Node {
                        flex_grow: 1.0,
                        flex_direction: FlexDirection::Column,
                        ..default()
                    },
                    children![
                        text(
                            f,
                            true,
                            13.0,
                            style::TEXT,
                            format!("{} · {count} built", item.label())
                        ),
                        text(f, false, 11.0, style::MUTED, sub),
                    ]
                ),
                button(
                    f,
                    if selected {
                        "Cancel".to_string()
                    } else {
                        format!("Place  {}", fmt_money(item.price()))
                    },
                    Action::BuildTool(item.code() + 2),
                    if selected {
                        BtnKind::Primary
                    } else {
                        BtnKind::Small
                    }
                ),
            ],
        ));
    }
    p.spawn(Node {
        column_gap: Val::Px(6.0),
        ..default()
    })
    .with_children(|row| {
        row.spawn(button(
            f,
            "Demolish (50% refund)",
            Action::BuildTool(1),
            if tool == BuildTool::Remove {
                BtnKind::Primary
            } else {
                BtnKind::Small
            },
        ));
    });

    p.spawn(text(f, true, 12.0, style::MUTED, "LOT SIZE"));
    let lvl = fleet.lot_level as usize;
    if lvl < 2 {
        let cost = LOT_EXPAND_COST[lvl];
        p.spawn((
            Node {
                align_items: AlignItems::Center,
                column_gap: Val::Px(8.0),
                ..default()
            },
            children![
                (
                    Node {
                        flex_grow: 1.0,
                        flex_direction: FlexDirection::Column,
                        ..default()
                    },
                    children![
                        text(
                            f,
                            true,
                            13.0,
                            style::TEXT,
                            format!("Lot level {} of 3", lvl + 1)
                        ),
                        text(
                            f,
                            false,
                            11.0,
                            style::MUTED,
                            format!(
                                "Green land becomes {} cells of depot area",
                                GRID_ROWS * (LOT_LEVEL_COLS[lvl + 1] - LOT_LEVEL_COLS[lvl])
                            )
                        ),
                    ]
                ),
                if research.lot_unlocked(lvl) {
                    button(
                        f,
                        format!("Expand  {}", fmt_money(cost)),
                        Action::ExpandLot,
                        BtnKind::Small,
                    )
                } else {
                    button(
                        f,
                        "Research first".to_string(),
                        Action::ToggleResearch,
                        BtnKind::Small,
                    )
                },
            ],
        ));
    } else {
        p.spawn(text(
            f,
            false,
            12.0,
            style::TEXT,
            "Lot level 3 of 3: fully expanded",
        ));
    }
    let up = fleet.upkeep();
    if up > 0.0 {
        p.spawn(text(
            f,
            false,
            11.0,
            style::MUTED,
            format!("Room upkeep: {} per day", fmt_money(up)),
        ));
    }
}

#[cfg(test)]
mod interior_tests {
    use super::*;

    #[test]
    fn every_room_has_furniture_inside_its_walls() {
        for room in Room::ALL {
            let pl = Placed {
                item: Item::Room(room),
                c: 0,
                r: 0,
            };
            let (_, bw, bd) = building_box(&pl);
            let items = interior_items(room, bw, bd);
            assert!(!items.is_empty(), "{room:?} is empty");
            for (_, off, size) in items {
                assert!(off.x.abs() + size.x / 2.0 <= bw / 2.0 + 0.5, "{room:?} x");
                assert!(off.z.abs() + size.z / 2.0 <= bd / 2.0 + 0.5, "{room:?} z");
            }
        }
    }
}
