//! Staff in the 3D depot: drivers walk to their buses, mechanics / cleaners / service staff go to
//! the buses (or rooms) they work at, researchers sit at desks. Everybody comes out of the
//! changing room (or the gate if there is none) when their hours start and walks back at the end.

use bevy::prelude::*;

use crate::{
    crew::Role,
    depot::{bay_pos, lot_edge, View, BAY_W, LOT_CZ},
    fleet::{Fleet, FleetBus, Item, Placed, Room, CELL},
    ops::{GameClock, Staff},
    GameWorld,
};

const SPEED: f32 = 3.2;
const MAX_PEOPLE: usize = 80;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Driver,
    Role(Role),
}

#[derive(Component)]
pub struct Person {
    pub id: u32,
    pub target: Vec3,
    pub leaving: bool,
    pub sitting: bool,
    /// Walk cycle (radians) and whether the person is walking right now.
    pub phase: f32,
    pub moving: bool,
    /// Corners still to walk to on the way to `goal`, and what that route was made for.
    pub route: Vec<Vec2>,
    pub goal: Vec3,
    pub ver: u32,
}

// --- The humanoid body -----------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LimbKind {
    Thigh,
    Knee,
    Arm,
}

/// A joint of a person that swings while walking.
#[derive(Component)]
pub struct Limb {
    pub kind: LimbKind,
    /// +1 / -1: the two sides swing in opposite directions.
    pub side: f32,
    pub owner: Entity,
}

/// Meshes and colours shared by every person.
#[derive(Resource)]
pub struct HumanKit {
    torso: Handle<Mesh>,
    head: Handle<Mesh>,
    arm: Handle<Mesh>,
    thigh: Handle<Mesh>,
    shin: Handle<Mesh>,
    hand: Handle<Mesh>,
    shoe: Handle<Mesh>,
    eye: Handle<Mesh>,
    nose: Handle<Mesh>,
    mouth: Handle<Mesh>,
    hair: Handle<Mesh>,
    skins: Vec<Handle<StandardMaterial>>,
    hairs: Vec<Handle<StandardMaterial>>,
    pants: Vec<Handle<StandardMaterial>>,
    shoe_mat: Handle<StandardMaterial>,
    eye_mat: Handle<StandardMaterial>,
    mouth_mat: Handle<StandardMaterial>,
}

impl FromWorld for HumanKit {
    fn from_world(world: &mut World) -> Self {
        let mut meshes = world.resource_mut::<Assets<Mesh>>();
        let torso = meshes.add(Capsule3d::new(0.16, 0.34));
        let head = meshes.add(Sphere::new(0.135));
        let arm = meshes.add(Capsule3d::new(0.05, 0.36));
        let thigh = meshes.add(Capsule3d::new(0.075, 0.30));
        let shin = meshes.add(Capsule3d::new(0.062, 0.30));
        let hand = meshes.add(Sphere::new(0.06));
        let shoe = meshes.add(Cuboid::new(0.14, 0.09, 0.27));
        let eye = meshes.add(Sphere::new(0.016));
        let nose = meshes.add(Cuboid::new(0.025, 0.04, 0.035));
        let mouth = meshes.add(Cuboid::new(0.06, 0.012, 0.01));
        let hair = meshes.add(Sphere::new(0.145));
        let mut mats = world.resource_mut::<Assets<StandardMaterial>>();
        let mut mat = |c: Color| {
            mats.add(StandardMaterial {
                base_color: c,
                perceptual_roughness: 0.8,
                ..default()
            })
        };
        HumanKit {
            torso,
            head,
            arm,
            thigh,
            shin,
            hand,
            shoe,
            eye,
            nose,
            mouth,
            hair,
            skins: vec![
                mat(Color::srgb(0.87, 0.70, 0.55)),
                mat(Color::srgb(0.70, 0.52, 0.38)),
                mat(Color::srgb(0.50, 0.34, 0.24)),
            ],
            hairs: vec![
                mat(Color::srgb(0.10, 0.08, 0.07)),
                mat(Color::srgb(0.30, 0.19, 0.10)),
                mat(Color::srgb(0.62, 0.45, 0.22)),
                mat(Color::srgb(0.55, 0.55, 0.57)),
            ],
            pants: vec![
                mat(Color::srgb(0.16, 0.19, 0.27)),
                mat(Color::srgb(0.23, 0.23, 0.25)),
                mat(Color::srgb(0.30, 0.25, 0.18)),
            ],
            shoe_mat: mat(Color::srgb(0.08, 0.08, 0.09)),
            eye_mat: mat(Color::srgb(0.05, 0.05, 0.06)),
            mouth_mat: mat(Color::srgb(0.55, 0.22, 0.22)),
        }
    }
}

/// Builds a person (about 1.75 m tall, facing -Z) below `c`. `owner` is the entity that carries the
/// `Person` component, if any; without one the figure just stands.
pub fn build_human(
    c: &mut ChildSpawnerCommands,
    kit: &HumanKit,
    owner: Entity,
    id: u32,
    shirt: Handle<StandardMaterial>,
) {
    let i = id as usize;
    let skin = kit.skins[i % kit.skins.len()].clone();
    let hair = kit.hairs[(i / 3) % kit.hairs.len()].clone();
    let pants = kit.pants[(i / 5) % kit.pants.len()].clone();
    let part = |mesh: &Handle<Mesh>, m: &Handle<StandardMaterial>, at: Vec3| {
        (
            Mesh3d(mesh.clone()),
            MeshMaterial3d(m.clone()),
            Transform::from_translation(at),
        )
    };
    // torso
    c.spawn((
        Mesh3d(kit.torso.clone()),
        MeshMaterial3d(shirt.clone()),
        Transform::from_xyz(0.0, 1.17, 0.0).with_scale(Vec3::new(1.25, 1.0, 0.75)),
    ));
    // head with face and hair
    c.spawn((
        Mesh3d(kit.head.clone()),
        MeshMaterial3d(skin.clone()),
        Transform::from_xyz(0.0, 1.62, 0.0).with_scale(Vec3::new(0.95, 1.08, 1.0)),
    ))
    .with_children(|h| {
        for sx in [-1.0, 1.0] {
            h.spawn(part(
                &kit.eye,
                &kit.eye_mat,
                Vec3::new(sx * 0.052, 0.03, -0.122),
            ));
        }
        h.spawn(part(&kit.nose, &skin, Vec3::new(0.0, -0.005, -0.135)));
        h.spawn(part(
            &kit.mouth,
            &kit.mouth_mat,
            Vec3::new(0.0, -0.06, -0.12),
        ));
    });
    c.spawn((
        Mesh3d(kit.hair.clone()),
        MeshMaterial3d(hair),
        Transform::from_xyz(0.0, 1.67, 0.025).with_scale(Vec3::new(0.97, 0.78, 1.0)),
    ));
    // arms: shoulder pivot, arm, hand
    for side in [-1.0_f32, 1.0] {
        c.spawn((
            Transform::from_xyz(side * 0.27, 1.40, 0.0),
            Visibility::default(),
            Limb {
                kind: LimbKind::Arm,
                side,
                owner,
            },
        ))
        .with_children(|a| {
            a.spawn(part(&kit.arm, &shirt, Vec3::new(0.0, -0.22, 0.0)));
            a.spawn(part(&kit.hand, &skin, Vec3::new(0.0, -0.45, 0.0)));
        });
        // legs: hip pivot, thigh, knee pivot, shin, shoe
        c.spawn((
            Transform::from_xyz(side * 0.1, 0.9, 0.0),
            Visibility::default(),
            Limb {
                kind: LimbKind::Thigh,
                side,
                owner,
            },
        ))
        .with_children(|t| {
            t.spawn(part(&kit.thigh, &pants, Vec3::new(0.0, -0.2, 0.0)));
            t.spawn((
                Transform::from_xyz(0.0, -0.42, 0.0),
                Visibility::default(),
                Limb {
                    kind: LimbKind::Knee,
                    side,
                    owner,
                },
            ))
            .with_children(|k| {
                k.spawn(part(&kit.shin, &pants, Vec3::new(0.0, -0.2, 0.0)));
                k.spawn(part(&kit.shoe, &kit.shoe_mat, Vec3::new(0.0, -0.42, -0.04)));
            });
        });
    }
}

/// Swings arms and legs while a person walks, bends the legs when sitting.
pub fn animate_people(people: Query<&Person>, mut limbs: Query<(&Limb, &mut Transform)>) {
    for (l, mut t) in &mut limbs {
        let (phase, moving, sitting) = match people.get(l.owner) {
            Ok(p) => (p.phase, p.moving, p.sitting && !p.moving && !p.leaving),
            Err(_) => (0.0, false, false),
        };
        let swing = if moving { 1.0 } else { 0.0 };
        let wave = (phase * l.side).sin() * swing;
        let angle = match l.kind {
            LimbKind::Thigh => {
                if sitting {
                    std::f32::consts::FRAC_PI_2
                } else {
                    wave * 0.65
                }
            }
            LimbKind::Knee => {
                if sitting {
                    -std::f32::consts::FRAC_PI_2
                } else {
                    // the knee bends while the leg swings forward
                    -((phase * l.side + 1.2).sin().max(0.0)) * 0.7 * swing
                }
            }
            LimbKind::Arm => {
                if sitting {
                    // reaching for the keyboard
                    1.0
                } else {
                    -wave * 0.55
                }
            }
        };
        t.rotation = Quat::from_rotation_x(angle);
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Want {
    pub id: u32,
    pub kind: Kind,
    pub target: Vec3,
    pub sitting: bool,
}

/// Where a room's door is (east side of the footprint).
fn door(p: &Placed) -> Vec3 {
    let (w, _) = p.item.size();
    let c = p.center();
    Vec3::new(c.x + w as f32 * CELL / 2.0 + 0.8, 0.0, c.z)
}

/// A spot inside the building of `room` (people resting or waiting there are seen from indoors).
fn inside_of(fleet: &Fleet, room: Room, slot: usize) -> Option<Vec3> {
    let p = fleet.placed.iter().find(|p| p.item == Item::Room(room))?;
    let (bp, bw, bd) = crate::lot::building_box(p);
    let cols = 3usize;
    let x = ((slot % cols) as f32 - 1.0) * (bw * 0.22).min(2.2);
    let z = (((slot / cols) % 3) as f32 - 1.0) * (bd * 0.25).min(2.2);
    Some(bp + Vec3::new(x + 0.8, 0.0, z))
}

pub fn door_of(fleet: &Fleet, room: Room) -> Option<Vec3> {
    fleet
        .placed
        .iter()
        .find(|p| p.item == Item::Room(room))
        .map(door)
}

/// Where people appear: the changing room door, otherwise the gate.
pub fn origin(fleet: &Fleet) -> Vec3 {
    door_of(fleet, Room::ChangingRoom).unwrap_or(Vec3::new(
        lot_edge(fleet.lot_level) - 3.0,
        0.0,
        LOT_CZ,
    ))
}

fn parked(b: &FleetBus) -> bool {
    b.line.is_none() && b.depart.is_none() && b.bay.is_some()
}

/// Everybody who should be visible right now.
pub fn wanted(staff: &Staff, crew: &crate::crew::Crew, fleet: &Fleet, minute: u32) -> Vec<Want> {
    let o = origin(fleet);
    let mut out = Vec::new();

    // Drivers
    let mut idle = 0usize;
    for d in &staff.drivers {
        if let Some(b) = d.bus.and_then(|id| fleet.get(id)) {
            if b.line.is_none() {
                if let Some(bay) = b.bay {
                    out.push(Want {
                        id: d.id,
                        kind: Kind::Driver,
                        target: bay_pos(bay) + Vec3::new(-(BAY_W / 2.0 + 1.0), 0.0, 0.0),
                        sitting: false,
                    });
                }
            }
        } else if d.shift.contains(minute) {
            let (target, sitting) = match inside_of(fleet, Room::BreakRoom, idle) {
                Some(t) => (t, true),
                None => (
                    o + Vec3::new(
                        -2.0 - (idle % 4) as f32 * 1.2,
                        0.0,
                        (idle / 4) as f32 * 1.3 - 2.0,
                    ),
                    false,
                ),
            };
            idle += 1;
            out.push(Want {
                id: d.id,
                kind: Kind::Driver,
                target,
                sitting,
            });
        }
    }

    // Crew
    for role in Role::ALL {
        let mut mine: Vec<&crate::crew::Worker> = crew
            .workers
            .iter()
            .filter(|w| w.role == role && w.depot == 0)
            .collect();
        if !crew.on_duty(role, minute) {
            continue;
        }
        mine.sort_by_key(|w| w.id);
        if role == Role::Researcher {
            for (k, w) in mine.iter().enumerate() {
                out.push(Want {
                    id: w.id,
                    kind: Kind::Role(role),
                    target: o + Vec3::new(-3.0, 0.0, 6.0 + k as f32 * 2.0),
                    sitting: true,
                });
            }
            continue;
        }
        let room = role.room();
        let needs = |b: &FleetBus| match role {
            Role::Mechanic => b.condition < 100.0 || b.parts.iter().any(|x| *x < 100.0),
            Role::Cleaner => b.clean < 100.0,
            _ => b.fuel < 100.0,
        };
        let has_room = room.is_some_and(|r| fleet.has_room(r));
        let todo: Vec<&FleetBus> = if has_room {
            fleet
                .buses
                .iter()
                .filter(|b| parked(b) && needs(b))
                .collect()
        } else {
            Vec::new()
        };
        let base = room.and_then(|r| door_of(fleet, r)).unwrap_or(o);
        for (i, w) in mine.iter().enumerate() {
            let target = if todo.is_empty() {
                room.and_then(|r| inside_of(fleet, r, i)).unwrap_or(
                    base + Vec3::new(0.8, 0.0, (i as f32 - mine.len() as f32 / 2.0) * 1.3),
                )
            } else {
                let b = todo[i % todo.len()];
                let slot = (i / todo.len()) as f32;
                bay_pos(b.bay.unwrap_or((0, 0)))
                    + Vec3::new(BAY_W / 2.0 + 1.0, 0.0, (slot - 0.5) * 1.6)
            };
            out.push(Want {
                id: w.id,
                kind: Kind::Role(role),
                target,
                sitting: false,
            });
        }
    }
    out.truncate(MAX_PEOPLE);
    out
}

fn color_of(kind: Kind) -> Color {
    match kind {
        Kind::Driver => Color::srgb(0.95, 0.75, 0.15),
        Kind::Role(Role::Mechanic) => Color::srgb(0.85, 0.45, 0.12),
        Kind::Role(Role::Researcher) => Color::srgb(0.30, 0.62, 0.30),
        Kind::Role(Role::Cleaner) => Color::srgb(0.22, 0.55, 0.85),
        Kind::Role(Role::Service) => Color::srgb(0.80, 0.22, 0.22),
    }
}

#[derive(Default)]
pub struct Shared {
    desk: Handle<Mesh>,
    desk_mat: Handle<StandardMaterial>,
    screen: Handle<StandardMaterial>,
    ready: bool,
}

#[allow(clippy::too_many_arguments)]
pub fn sync_people(
    mut commands: Commands,
    time: Res<Time>,
    view: Res<View>,
    staff: Res<Staff>,
    crew: Res<crate::crew::Crew>,
    fleet: Res<Fleet>,
    clock: Res<GameClock>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut people: Query<(Entity, &mut Person, &mut Transform)>,
    kit: Res<HumanKit>,
    mut shared: Local<Shared>,
    mut timer: Local<f32>,
    catalog: Res<crate::fleet::Catalog>,
    mut nav: Local<Option<Nav>>,
    traffic: Res<crate::yard::BusTraffic>,
) {
    if !shared.ready {
        shared.desk = meshes.add(Cuboid::new(1.2, 0.7, 0.7));
        shared.desk_mat = materials.add(StandardMaterial {
            base_color: Color::srgb(0.55, 0.40, 0.25),
            perceptual_roughness: 0.8,
            ..default()
        });
        shared.screen = materials.add(StandardMaterial {
            base_color: Color::srgb(0.5, 0.8, 1.0),
            emissive: LinearRgba::new(0.4, 0.8, 1.2, 1.0),
            ..default()
        });
        shared.ready = true;
    }
    let dt = time.delta_secs();
    let o = origin(&fleet);

    // Decide who should be around (a few times per second, only while the depot is shown).
    *timer += dt;
    if *view == View::Depot && *timer > 0.4 {
        *timer = 0.0;
        let want = wanted(&staff, &crew, &fleet, clock.minute_of_day());
        for w in &want {
            match people.iter_mut().find(|(_, p, _)| p.id == w.id) {
                Some((_, mut p, _)) => {
                    p.target = w.target;
                    p.sitting = w.sitting;
                    p.leaving = false;
                }
                None => {
                    let mut e = commands.spawn((
                        Person {
                            id: w.id,
                            target: w.target,
                            leaving: false,
                            sitting: w.sitting,
                            phase: (w.id % 7) as f32,
                            moving: false,
                            route: Vec::new(),
                            goal: Vec3::splat(f32::MAX),
                            ver: u32::MAX,
                        },
                        Transform::from_translation(o),
                        Visibility::default(),
                        GameWorld,
                    ));
                    let owner = e.id();
                    let col = materials.add(StandardMaterial {
                        base_color: color_of(w.kind),
                        perceptual_roughness: 0.7,
                        ..default()
                    });
                    e.with_children(|c| {
                        build_human(c, &kit, owner, w.id, col);
                        if w.kind == Kind::Role(Role::Researcher) {
                            c.spawn((
                                Mesh3d(shared.desk.clone()),
                                MeshMaterial3d(shared.desk_mat.clone()),
                                Transform::from_xyz(0.0, 0.65, -0.95),
                            ));
                            c.spawn((
                                Mesh3d(meshes.add(Cuboid::new(0.55, 0.38, 0.04))),
                                MeshMaterial3d(shared.screen.clone()),
                                Transform::from_xyz(0.0, 1.2, -1.15),
                            ));
                        }
                    });
                }
            }
        }
        for (_, mut p, _) in &mut people {
            if !want.iter().any(|w| w.id == p.id) && !p.leaving {
                p.leaving = true;
                p.target = o;
                p.sitting = false;
            }
        }
    }

    // Where people can walk: rebuilt when the depot changes.
    let key = (fleet.version, fleet.lot_level);
    if nav.as_ref().is_none_or(|n| n.key != key) {
        *nav = Some(Nav::build(&fleet, &catalog, key));
    }
    let nav = nav.as_ref().expect("just built");

    // Walk, around rooms and parked buses, and out of the way of buses that drive.
    let mut routes_made = 0;
    for (e, mut p, mut t) in &mut people {
        let target = if p.leaving { o } else { p.target };
        let mut flat = t.translation;
        flat.y = 0.0;
        let stale = (p.goal - target).length() > 0.01 || p.ver != nav.ver();
        if stale && routes_made < 8 {
            routes_made += 1;
            p.route = nav.plan(flat, target);
            p.goal = target;
            p.ver = nav.ver();
        }
        // The next corner, or the target itself.
        while p.route.len() > 1 && Vec2::new(flat.x, flat.z).distance(p.route[0]) < 0.25 {
            p.route.remove(0);
        }
        let to = match p.route.first() {
            Some(c) if (p.goal - target).length() < 0.01 => Vec3::new(c.x, 0.0, c.y),
            _ => target,
        };
        let here = Vec2::new(flat.x, flat.z);
        // Step out of the way of a bus that is about to drive over.
        if let Some(away) = traffic
            .0
            .iter()
            .find(|(a, b)| crate::walk::near_bus(here, *a, *b, 1.3, 0.2))
            .map(|(a, b)| {
                let d = *b - *a;
                let tt = ((here - *a).dot(d) / d.length_squared().max(1e-6)).clamp(0.0, 1.0);
                (here - (*a + d * tt)).try_normalize().unwrap_or(Vec2::X)
            })
        {
            t.translation.x += away.x * SPEED * 1.5 * dt;
            t.translation.z += away.y * SPEED * 1.5 * dt;
            p.moving = true;
            p.phase += SPEED * 1.5 * dt * 4.5;
            continue;
        }
        let d = to - flat;
        let dist = d.length();
        if dist > 0.08 {
            let step = (SPEED * dt).min(dist);
            let dir = d / dist;
            // Wait while a bus is close ahead.
            let ahead = here + Vec2::new(dir.x, dir.z) * 1.6;
            let bus_ahead = traffic
                .0
                .iter()
                .any(|(a, b)| crate::walk::near_bus(ahead, *a, *b, 1.3, 1.0));
            if bus_ahead {
                p.moving = false;
                continue;
            }
            p.phase += step * 4.5;
            p.moving = true;
            t.translation.x += dir.x * step;
            t.translation.z += dir.z * step;
            t.translation.y = 0.0;
            t.rotation = Quat::from_rotation_y((-dir.x).atan2(-dir.z));
        } else if p.leaving {
            commands.entity(e).despawn();
        } else if p.sitting {
            p.moving = false;
            // Face the desk (east) and sit down.
            t.rotation = Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2);
            t.translation.y = -0.3;
        } else {
            p.moving = false;
        }
    }

    // People do not walk through each other.
    let walkers: Vec<(Entity, Vec2)> = people
        .iter()
        .filter(|(_, p, _)| !p.sitting)
        .map(|(e, _, t)| (e, Vec2::new(t.translation.x, t.translation.z)))
        .collect();
    let positions: Vec<Vec2> = walkers.iter().map(|w| w.1).collect();
    let push = crate::walk::separation(&positions, 0.6);
    let ease = (dt * 6.0).min(1.0);
    for ((e, at), mv) in walkers.iter().zip(push) {
        let to = *at + mv * ease;
        if mv != Vec2::ZERO && !nav.blocked(to) {
            if let Ok((_, _, mut t)) = people.get_mut(*e) {
                t.translation.x = to.x;
                t.translation.z = to.y;
            }
        }
    }
}

// --- Where people can walk --------------------------------------------------------------------

/// Free and blocked ground of the depot, and the doors of the rooms.
pub struct Nav {
    key: (u32, u8),
    grid: crate::walk::Grid,
    rooms: Vec<(crate::walk::Block, Vec3)>,
}

impl Nav {
    fn build(fleet: &Fleet, catalog: &crate::fleet::Catalog, key: (u32, u8)) -> Nav {
        use crate::walk::{Block, Grid};
        let mut blocks = Vec::new();
        let mut rooms = Vec::new();
        for p in &fleet.placed {
            if let Item::Room(_) = p.item {
                let (bp, bw, bd) = crate::lot::building_box(p);
                let b = Block {
                    centre: Vec2::new(bp.x, bp.z),
                    half: Vec2::new(bw / 2.0, bd / 2.0),
                };
                blocks.push(b);
                rooms.push((b, door(p)));
            }
        }
        // Parked buses.
        for b in fleet.buses.iter().filter(|b| parked(b)) {
            let Some(bay) = b.bay else { continue };
            let spec = &catalog.0[b.spec];
            let c = bay_pos(bay);
            blocks.push(Block {
                centre: Vec2::new(c.x, c.z),
                half: Vec2::new(spec.width / 2.0, spec.length / 2.0),
            });
        }
        let min = Vec2::new(crate::fleet::GRID_X0 - 8.0, crate::fleet::GRID_Z0 - 8.0);
        let max = Vec2::new(
            lot_edge(fleet.lot_level) + 10.0,
            crate::fleet::GRID_Z0 + crate::fleet::GRID_ROWS as f32 * CELL + 8.0,
        );
        // Rooms keep a little more distance than buses so people do not rub along walls.
        Nav {
            key,
            grid: Grid::new(min, max, &blocks, 0.35),
            rooms,
        }
    }

    fn ver(&self) -> u32 {
        self.key.0
    }

    fn blocked(&self, p: Vec2) -> bool {
        self.grid.is_blocked(p)
    }

    /// The room whose walls enclose `p`, with its door.
    fn room_at(&self, p: Vec2) -> Option<Vec3> {
        self.rooms
            .iter()
            .find(|(b, _)| {
                (p.x - b.centre.x).abs() < b.half.x && (p.y - b.centre.y).abs() < b.half.y
            })
            .map(|(_, d)| *d)
    }

    /// Corners to walk along from `from` to `to`: out of and into rooms through their doors, around
    /// everything else.
    fn plan(&self, from: Vec3, to: Vec3) -> Vec<Vec2> {
        let a = Vec2::new(from.x, from.z);
        let b = Vec2::new(to.x, to.z);
        let mut out = Vec::new();
        let mut start = a;
        if let Some(d) = self.room_at(a) {
            start = Vec2::new(d.x, d.z);
            out.push(start);
        }
        let goal_door = self.room_at(b).map(|d| Vec2::new(d.x, d.z));
        let end = goal_door.unwrap_or(b);
        match self.grid.route(start, end) {
            Some(r) => out.extend(r),
            None => out.push(end),
        }
        if goal_door.is_some() {
            out.push(b);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{crew::Crew, fleet::Fleet};

    #[test]
    fn crew_appears_only_during_hours() {
        let mut crew = Crew::default();
        crew.refresh(1);
        let id = crew
            .candidates
            .iter()
            .find(|c| c.role == Role::Researcher)
            .unwrap()
            .id;
        crew.hire(id, 0);
        let staff = Staff::default();
        let fleet = Fleet::default();
        let day = wanted(&staff, &crew, &fleet, 10 * 60);
        assert_eq!(day.len(), 1);
        assert!(day[0].sitting);
        assert!(wanted(&staff, &crew, &fleet, 20 * 60).is_empty());
    }

    #[test]
    fn origin_is_changing_room_door_when_built() {
        let mut fleet = Fleet::default();
        let gate = origin(&fleet);
        fleet.lot_level = 2;
        assert!(fleet.place(Item::Room(Room::ChangingRoom), 0, 0));
        assert_ne!(origin(&fleet), gate);
    }

    #[test]
    fn staff_walk_around_a_parked_bus_and_a_room() {
        let catalog = crate::fleet::Catalog(crate::fleet::builtin_specs());
        let mut fleet = Fleet::default();
        fleet.lot_level = 2;
        assert!(fleet.place(Item::Stand, 8, 6));
        assert!(fleet.place(Item::Room(Room::Workshop), 2, 2));
        let id = fleet.add_at(0, 0, None, 100.0, 100.0, 100.0).unwrap();
        let bay = fleet.get(id).unwrap().bay.unwrap();
        let nav = Nav::build(&fleet, &catalog, (fleet.version, fleet.lot_level));
        let c = bay_pos(bay);
        // From one side of the parked bus to the other.
        let from = Vec3::new(c.x - 3.5, 0.0, c.z);
        let to = Vec3::new(c.x + 3.5, 0.0, c.z);
        let route = nav.plan(from, to);
        assert!(route.len() >= 2, "walks around: {route:?}");
        let mut at = Vec2::new(from.x, from.z);
        for p in &route {
            assert!(
                nav.grid.clear_line(at, *p),
                "{at:?} -> {p:?} goes through something"
            );
            at = *p;
        }
        // Into the workshop goes through its door.
        let inside = inside_of(&fleet, Room::Workshop, 0).unwrap();
        let r = nav.plan(Vec3::new(c.x, 0.0, c.z + 20.0), inside);
        assert_eq!(*r.last().unwrap(), Vec2::new(inside.x, inside.z));
        let door = door_of(&fleet, Room::Workshop).unwrap();
        assert!(r
            .iter()
            .any(|p| p.distance(Vec2::new(door.x, door.z)) < 1.5));
    }
}
