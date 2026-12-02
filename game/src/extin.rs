//! Looking inside an external depot: a hall with one stall per stand, the buses parked there and
//! the staff who work at that depot. Opened from the depots window ("Look inside").

use bevy::prelude::*;

use crate::{
    busmodel::{self, BusAssets},
    crew::{Crew, Role},
    depot::{DepotView, View},
    extdepot::ExtDepots,
    fleet::{Catalog, Fleet},
    people::{build_human, HumanKit},
    style,
    ui::{button, text, Action, BtnKind, GameUi, UiAction, UiFonts},
    GameWorld,
};

/// Centre of the hall scene, far away from the main depot.
pub const HALL: Vec3 = Vec3::new(70_000.0, 0.0, 70_000.0);
const PITCH_X: f32 = 4.4;
const PITCH_Z: f32 = 16.0;
const COLS: usize = 10;

#[derive(Resource, Default)]
pub struct ExtIn {
    /// External depot (0-based index in `ExtDepots::list`) being looked at.
    pub open: Option<usize>,
    /// Camera before going in: (target, height).
    saved: Option<(Vec3, f32)>,
    built: Option<(usize, u32, u32, u32)>,
}

impl ExtIn {
    /// Half sizes of the hall the camera may roam, when inside.
    pub fn bounds(&self, stands: usize) -> Option<(Vec3, f32, f32)> {
        self.open.map(|_| {
            let (w, d) = hall_size(stands);
            (HALL, w / 2.0 + 10.0, d / 2.0 + 10.0)
        })
    }
}

/// Stalls per row, rows, and the hall's width and depth in metres.
pub fn layout(stands: usize) -> (usize, usize) {
    let cols = COLS.min(stands.max(1));
    (cols, stands.max(1).div_ceil(cols))
}

pub fn hall_size(stands: usize) -> (f32, f32) {
    let (cols, rows) = layout(stands);
    (cols as f32 * PITCH_X + 8.0, rows as f32 * PITCH_Z + 16.0)
}

/// Centre of stall `i`, relative to the hall's centre.
pub fn stall(i: usize, stands: usize) -> Vec3 {
    let (cols, rows) = layout(stands);
    let (w, d) = hall_size(stands);
    let (c, r) = (i % cols, i / cols);
    let _ = rows;
    Vec3::new(
        -w / 2.0 + 4.0 + PITCH_X * (c as f32 + 0.5),
        0.0,
        -d / 2.0 + 4.0 + PITCH_Z * (r as f32 + 0.5),
    )
}

#[derive(Component)]
pub struct HallPiece;
#[derive(Component)]
pub struct HallBanner;
#[derive(Component)]
pub struct HallBody;

pub fn spawn_hall_ui(mut commands: Commands) {
    commands.spawn((
        GameUi,
        HallBanner,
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
            HallBody,
            Node {
                align_items: AlignItems::Center,
                column_gap: Val::Px(14.0),
                ..default()
            }
        )],
    ));
}

fn leave(hall: &mut ExtIn, view: &mut DepotView) {
    if let Some((t, h)) = hall.saved.take() {
        view.target = t;
        view.height = h;
    }
    hall.open = None;
}

pub fn actions(
    mut events: EventReader<UiAction>,
    mut hall: ResMut<ExtIn>,
    mut dview: ResMut<DepotView>,
    mut view: ResMut<View>,
    mut ext: ResMut<ExtDepots>,
    indoor: Res<crate::indoor::Indoor>,
) {
    for UiAction(a) in events.read() {
        match *a {
            Action::ExtLook(k) => {
                let k = k as usize;
                let Some(d) = ext.list.get(k) else { continue };
                let (w, dd) = hall_size(d.stands as usize);
                if hall.saved.is_none() && indoor.room.is_none() {
                    hall.saved = Some((dview.target, dview.height));
                }
                hall.open = Some(k);
                dview.target = HALL;
                dview.height = (dd.max(w * 0.6) + 10.0).clamp(40.0, 150.0);
                *view = View::Depot;
                ext.open = false;
                ext.version += 1;
            }
            Action::ExtLeave => leave(&mut hall, &mut dview),
            _ => {}
        }
    }
    if hall.open.is_some() && (*view != View::Depot || ext.list.len() <= hall.open.unwrap_or(0)) {
        leave(&mut hall, &mut dview);
    }
}

fn figure(
    commands: &mut Commands,
    parent: Entity,
    kit: &HumanKit,
    id: u32,
    shirt: Handle<StandardMaterial>,
    at: Vec3,
) {
    let e = commands
        .spawn((Transform::from_translation(at), Visibility::default()))
        .id();
    commands.entity(e).with_children(|c| {
        build_human(c, kit, e, id, shirt);
    });
    commands.entity(parent).add_child(e);
}

fn role_color(r: Role) -> Color {
    match r {
        Role::Mechanic => style::CBM_BLUE,
        Role::Researcher => style::CBM_PURPLE,
        Role::Cleaner => style::CBM_GREEN,
        Role::Service => style::CBM_ORANGE,
    }
}

/// Builds the hall when it is opened and whenever the depot's buses, stands or crew change.
#[allow(clippy::too_many_arguments)]
pub fn sync_scene(
    mut commands: Commands,
    mut hall: ResMut<ExtIn>,
    ext: Res<ExtDepots>,
    fleet: Res<Fleet>,
    crew: Res<Crew>,
    catalog: Res<Catalog>,
    assets: Res<BusAssets>,
    kit: Res<HumanKit>,
    asset_server: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    old: Query<Entity, With<HallPiece>>,
) {
    let Some(k) = hall.open else {
        if hall.built.is_some() {
            hall.built = None;
            for e in &old {
                commands.entity(e).despawn();
            }
        }
        return;
    };
    let Some(d) = ext.list.get(k) else { return };
    let key = (k, fleet.version, crew.version, d.stands as u32);
    if hall.built == Some(key) {
        return;
    }
    hall.built = Some(key);
    for e in &old {
        commands.entity(e).despawn();
    }
    let stands = d.stands as usize;
    let (w, dd) = hall_size(stands);
    let cube = meshes.add(Cuboid::new(1.0, 1.0, 1.0));
    let mat = |c: Color, rough: f32, materials: &mut Assets<StandardMaterial>| {
        materials.add(StandardMaterial {
            base_color: c,
            perceptual_roughness: rough,
            ..default()
        })
    };
    let floor = mat(style::rgb(0x6b, 0x70, 0x76), 0.95, &mut materials);
    let pad = mat(style::rgb(0x80, 0x86, 0x8d), 0.95, &mut materials);
    let wall = mat(style::rgb(0xb9, 0xa8, 0x8e), 0.85, &mut materials);
    let stripe = mat(style::rgb(0xf2, 0xc9, 0x2c), 0.7, &mut materials);

    let root = commands
        .spawn((
            HallPiece,
            GameWorld,
            Transform::from_translation(HALL),
            Visibility::default(),
        ))
        .id();
    let piece = |commands: &mut Commands, m: &Handle<StandardMaterial>, c: Vec3, s: Vec3| {
        let e = commands
            .spawn((
                Mesh3d(cube.clone()),
                MeshMaterial3d(m.clone()),
                Transform::from_translation(c).with_scale(s),
            ))
            .id();
        commands.entity(root).add_child(e);
    };
    piece(
        &mut commands,
        &floor,
        Vec3::new(0.0, -0.15, 0.0),
        Vec3::new(w, 0.3, dd),
    );
    // walls (front side, +z, stays low so the camera sees the aisle)
    let (t, hgt) = (0.6, 5.0);
    piece(
        &mut commands,
        &wall,
        Vec3::new(0.0, hgt / 2.0, -dd / 2.0),
        Vec3::new(w + t, hgt, t),
    );
    for sx in [-1.0, 1.0] {
        piece(
            &mut commands,
            &wall,
            Vec3::new(sx * w / 2.0, hgt / 2.0, 0.0),
            Vec3::new(t, hgt, dd),
        );
    }
    piece(
        &mut commands,
        &wall,
        Vec3::new(0.0, 0.6, dd / 2.0),
        Vec3::new(w + t, 1.2, t),
    );
    piece(
        &mut commands,
        &stripe,
        Vec3::new(0.0, 1.25, dd / 2.0),
        Vec3::new(w + t, 0.12, t + 0.05),
    );
    // stalls
    for i in 0..stands {
        let c = stall(i, stands);
        piece(
            &mut commands,
            &pad,
            c + Vec3::new(0.0, 0.02, 0.0),
            Vec3::new(PITCH_X - 0.5, 0.05, PITCH_Z - 3.0),
        );
    }
    // buses that are in the hall
    let here: Vec<usize> = fleet
        .buses
        .iter()
        .enumerate()
        .filter(|(_, b)| b.home == k + 1 && b.line.is_none() && b.depart.is_none())
        .map(|(i, _)| i)
        .collect();
    for (n, bi) in here.into_iter().enumerate().take(stands) {
        let fb = &fleet.buses[bi];
        let Some(spec) = catalog.0.get(fb.spec) else {
            continue;
        };
        let c = stall(n, stands);
        let e = busmodel::spawn_bus_visual(
            &mut commands,
            &assets,
            &asset_server,
            &mut materials,
            spec,
            fb.paint
                .map(|p| style::rgb(p.rgb.0, p.rgb.1, p.rgb.2))
                .unwrap_or(spec.color),
            fb.paint.map(|p| p.style()).unwrap_or(0),
            Transform::from_translation(c + Vec3::Y * 0.05),
        );
        commands.entity(root).add_child(e);
    }
    // staff of this depot, standing in the front aisle
    let team: Vec<&crate::crew::Worker> =
        crew.workers.iter().filter(|x| x.depot == k + 1).collect();
    for (n, wk) in team.iter().enumerate() {
        let shirt = mat(role_color(wk.role), 0.8, &mut materials);
        let per_row = ((w - 6.0) / 1.6).floor().max(1.0) as usize;
        let (col, row) = (n % per_row, n / per_row);
        let at = Vec3::new(
            -w / 2.0 + 3.5 + col as f32 * 1.6,
            0.0,
            dd / 2.0 - 2.0 - row as f32 * 1.6,
        );
        figure(&mut commands, root, &kit, wk.id, shirt, at);
    }
}

pub fn sync_banner(
    mut commands: Commands,
    fonts: Res<UiFonts>,
    hall: Res<ExtIn>,
    ext: Res<ExtDepots>,
    fleet: Res<Fleet>,
    crew: Res<Crew>,
    body: Single<Entity, With<HallBody>>,
    mut banner: Single<&mut Node, (With<HallBanner>, Without<HallBody>)>,
    mut last: Local<Option<(usize, u32, u32)>>,
) {
    let want = if hall.open.is_some() {
        Display::Flex
    } else {
        Display::None
    };
    if banner.display != want {
        banner.display = want;
    }
    let Some(k) = hall.open else {
        *last = None;
        return;
    };
    let Some(d) = ext.list.get(k) else { return };
    let key = (k, fleet.version, crew.version);
    if *last == Some(key) {
        return;
    }
    *last = Some(key);
    let buses = fleet
        .buses
        .iter()
        .filter(|b| b.home == k + 1 && b.line.is_none() && b.depart.is_none())
        .count();
    let staff = crew.workers.iter().filter(|w| w.depot == k + 1).count();
    let f = &*fonts;
    commands.entity(*body).despawn_related::<Children>();
    commands.entity(*body).with_children(|p| {
        p.spawn(text(
            f,
            true,
            15.0,
            style::TEXT,
            format!("Inside: {}", d.name),
        ));
        p.spawn(text(
            f,
            false,
            12.0,
            style::MUTED,
            format!(
                "{buses} parked / {} stands · {staff} staff here (hire them in the Staff menu)",
                d.stands
            ),
        ));
        p.spawn(button(
            f,
            "Leave building",
            Action::ExtLeave,
            BtnKind::Primary,
        ));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stalls_fit_inside_the_hall() {
        for stands in [1usize, 10, 33, 100] {
            let (w, d) = hall_size(stands);
            for i in 0..stands {
                let c = stall(i, stands);
                assert!(c.x.abs() < w / 2.0 && c.z.abs() < d / 2.0, "{stands}:{i}");
            }
        }
    }

    #[test]
    fn stalls_do_not_overlap() {
        let n = 40;
        for i in 0..n {
            for j in (i + 1)..n {
                let (a, b) = (stall(i, n), stall(j, n));
                assert!((a.x - b.x).abs() >= PITCH_X - 0.01 || (a.z - b.z).abs() >= PITCH_Z - 0.01);
            }
        }
    }
}
