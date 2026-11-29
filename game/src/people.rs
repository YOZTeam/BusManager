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

fn door_of(fleet: &Fleet, room: Room) -> Option<Vec3> {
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
        let mut mine: Vec<&crate::crew::Worker> =
            crew.workers.iter().filter(|w| w.role == role).collect();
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
    body: Handle<Mesh>,
    head: Handle<Mesh>,
    desk: Handle<Mesh>,
    skin: Handle<StandardMaterial>,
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
    mut shared: Local<Shared>,
    mut timer: Local<f32>,
) {
    if !shared.ready {
        shared.body = meshes.add(Capsule3d::new(0.26, 0.8));
        shared.head = meshes.add(Sphere::new(0.17));
        shared.desk = meshes.add(Cuboid::new(1.2, 0.7, 0.7));
        shared.skin = materials.add(StandardMaterial {
            base_color: Color::srgb(0.87, 0.70, 0.55),
            perceptual_roughness: 0.8,
            ..default()
        });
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
                        },
                        Transform::from_translation(o),
                        Visibility::default(),
                        GameWorld,
                    ));
                    let col = materials.add(StandardMaterial {
                        base_color: color_of(w.kind),
                        perceptual_roughness: 0.7,
                        ..default()
                    });
                    e.with_children(|c| {
                        c.spawn((
                            Mesh3d(shared.body.clone()),
                            MeshMaterial3d(col),
                            Transform::from_xyz(0.0, 0.8, 0.0),
                        ));
                        c.spawn((
                            Mesh3d(shared.head.clone()),
                            MeshMaterial3d(shared.skin.clone()),
                            Transform::from_xyz(0.0, 1.62, 0.0),
                        ));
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

    // Walk.
    for (e, p, mut t) in &mut people {
        let to = if p.leaving { o } else { p.target };
        let mut flat = t.translation;
        flat.y = 0.0;
        let d = to - flat;
        let dist = d.length();
        if dist > 0.08 {
            let step = (SPEED * dt).min(dist);
            let dir = d / dist;
            t.translation.x += dir.x * step;
            t.translation.z += dir.z * step;
            t.translation.y = 0.0;
            t.rotation = Quat::from_rotation_y((-dir.x).atan2(-dir.z));
        } else if p.leaving {
            commands.entity(e).despawn();
        } else if p.sitting {
            // Face the desk (east) and sit down.
            t.rotation = Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2);
            t.translation.y = -0.3;
        }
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
        crew.hire(id);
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
}
