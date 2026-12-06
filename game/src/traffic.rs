//! Cars and traffic lights around the 3D depot, so the streets are not empty.
//!
//! Cars follow fixed routes on the main street and on the south part of the side street (the north
//! part is used by the depot's own buses). They keep their distance, stop at red lights and queue.

use bevy::prelude::*;

use crate::{
    depot::{LOT_CX, LOT_CZ, MAIN_Z, ROAD_REACH, STREET_X},
    style, GameWorld,
};

// --- Traffic lights ---------------------------------------------------------------------

/// Seconds of one full cycle: green, yellow and all-red for the main street, then the same for
/// the side street.
pub const CYCLE: f32 = 36.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Light {
    Red,
    Yellow,
    Green,
}

/// The two signal groups at a time: `[main street, side street]`.
pub fn lights(t: f32) -> [Light; 2] {
    let t = t.rem_euclid(CYCLE);
    let group = |start: f32| {
        let u = t - start;
        if (0.0..14.0).contains(&u) {
            Light::Green
        } else if (14.0..16.0).contains(&u) {
            Light::Yellow
        } else {
            Light::Red
        }
    };
    [group(0.0), group(18.0)]
}

#[derive(Resource, Default)]
pub struct Signals {
    pub t: f32,
}

#[derive(Resource)]
pub struct SignalMats {
    off: Handle<StandardMaterial>,
    red: Handle<StandardMaterial>,
    yellow: Handle<StandardMaterial>,
    green: Handle<StandardMaterial>,
}

#[derive(Component)]
pub struct Lamp {
    group: usize,
    color: Light,
}

pub fn update_signals(
    time: Res<Time>,
    mut sig: ResMut<Signals>,
    mats: Res<SignalMats>,
    mut lamps: Query<(&Lamp, &mut MeshMaterial3d<StandardMaterial>)>,
) {
    sig.t += time.delta_secs();
    let now = lights(sig.t);
    for (l, mut m) in &mut lamps {
        let want = if now[l.group] == l.color {
            match l.color {
                Light::Red => &mats.red,
                Light::Yellow => &mats.yellow,
                Light::Green => &mats.green,
            }
        } else {
            &mats.off
        };
        if m.0 != *want {
            m.0 = want.clone();
        }
    }
}

// --- Cars -------------------------------------------------------------------------------

const CAR_LEN: f32 = 4.4;
/// Metres per second.
const CRUISE: f32 = 9.0;

#[derive(Component)]
pub struct Car {
    route: Vec<Vec3>,
    len: f32,
    s: f32,
    v: f32,
    cruise: f32,
    heading: Vec2,
    /// Distance along the route of the stop line, and the signal group that controls it.
    line: Option<(f32, usize)>,
}

fn route_len(p: &[Vec3]) -> f32 {
    p.windows(2).map(|w| w[0].distance(w[1])).sum()
}

fn follow(path: &[Vec3], mut dist: f32) -> (Vec3, Vec2) {
    let mut heading = Vec2::X;
    let mut pos = path[0];
    for w in path.windows(2) {
        let seg = w[1] - w[0];
        let len = seg.length();
        if len < 1e-3 {
            continue;
        }
        heading = Vec2::new(seg.x, seg.z) / len;
        if dist <= len {
            return (w[0] + seg / len * dist, heading);
        }
        dist -= len;
        pos = w[1];
    }
    (pos, heading)
}

struct RouteDef {
    points: Vec<Vec3>,
    /// Index of the waypoint that is the stop line.
    line: usize,
    group: usize,
    cars: usize,
}

fn routes() -> Vec<RouteDef> {
    let (xs, zs) = (STREET_X, MAIN_Z);
    let (xw, xe) = (LOT_CX - ROAD_REACH + 5.0, LOT_CX + ROAD_REACH - 5.0);
    let zend = LOT_CZ + ROAD_REACH - 5.0;
    let (ze, zw) = (zs + 2.2, zs - 2.2);
    let p = |x: f32, z: f32| Vec3::new(x, 0.0, z);
    vec![
        // Along the main street to the east.
        RouteDef {
            points: vec![p(xw, ze), p(xs - 13.5, ze), p(xe, ze)],
            line: 1,
            group: 0,
            cars: 6,
        },
        // ... and to the west.
        RouteDef {
            points: vec![p(xe, zw), p(xs + 13.5, zw), p(xw, zw)],
            line: 1,
            group: 0,
            cars: 6,
        },
        // Turning right from the main street into the side street.
        RouteDef {
            points: vec![
                p(xw, ze),
                p(xs - 13.5, ze),
                p(xs - 6.0, ze),
                p(xs - 3.4, ze + 0.5),
                p(xs - 2.2, ze + 2.2),
                p(xs - 2.2, zend),
            ],
            line: 1,
            group: 0,
            cars: 3,
        },
        // Coming up the side street and turning right onto the main street.
        RouteDef {
            points: vec![
                p(xs + 2.2, zend),
                p(xs + 2.2, zs + 13.5),
                p(xs + 2.2, ze + 3.0),
                p(xs + 3.4, ze + 0.6),
                p(xs + 6.0, ze),
                p(xe, ze),
            ],
            line: 1,
            group: 1,
            cars: 3,
        },
    ]
}

/// Builds the signals at the crossing and the cars on their routes.
pub fn spawn(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) {
    let cube = meshes.add(Cuboid::new(1.0, 1.0, 1.0));
    let pole = meshes.add(Cylinder::new(0.14, 1.0));
    let dark = materials.add(StandardMaterial {
        base_color: Color::srgb(0.16, 0.17, 0.19),
        perceptual_roughness: 0.6,
        ..default()
    });
    let lamp = |c: [f32; 3]| StandardMaterial {
        base_color: Color::srgb(c[0], c[1], c[2]),
        emissive: LinearRgba::rgb(c[0] * 4.0, c[1] * 4.0, c[2] * 4.0),
        ..default()
    };
    let mats = SignalMats {
        off: materials.add(StandardMaterial {
            base_color: Color::srgb(0.08, 0.08, 0.09),
            perceptual_roughness: 0.4,
            ..default()
        }),
        red: materials.add(lamp([1.0, 0.15, 0.1])),
        yellow: materials.add(lamp([1.0, 0.75, 0.1])),
        green: materials.add(lamp([0.15, 1.0, 0.35])),
    };

    // One signal on each corner of the crossing; the pole stands on the far right of its road.
    // (corner x, corner z, direction the lamps look, signal group)
    let d = 7.0;
    let heads = [
        (STREET_X + d, MAIN_Z + d, Vec2::new(-1.0, 0.0), 0),
        (STREET_X - d, MAIN_Z - d, Vec2::new(1.0, 0.0), 0),
        (STREET_X - d, MAIN_Z + d, Vec2::new(0.0, -1.0), 1),
        (STREET_X + d, MAIN_Z - d, Vec2::new(0.0, 1.0), 1),
    ];
    for (x, z, face, group) in heads {
        commands.spawn((
            Mesh3d(pole.clone()),
            MeshMaterial3d(dark.clone()),
            Transform::from_xyz(x, 2.25, z).with_scale(Vec3::new(1.0, 4.5, 1.0)),
            GameWorld,
        ));
        // Box size across X and Z; the lamps sit on the side the traffic looks at.
        let (sx, sz) = if face.x != 0.0 {
            (0.7, 0.9)
        } else {
            (0.9, 0.7)
        };
        commands.spawn((
            Mesh3d(cube.clone()),
            MeshMaterial3d(dark.clone()),
            Transform::from_xyz(x, 5.4, z).with_scale(Vec3::new(sx, 2.0, sz)),
            GameWorld,
        ));
        for (k, color) in [Light::Red, Light::Yellow, Light::Green]
            .into_iter()
            .enumerate()
        {
            let pos = Vec3::new(
                x + face.x * (sx / 2.0 + 0.02),
                6.02 - k as f32 * 0.62,
                z + face.y * (sz / 2.0 + 0.02),
            );
            let scale = if face.x != 0.0 {
                Vec3::new(0.06, 0.42, 0.42)
            } else {
                Vec3::new(0.42, 0.42, 0.06)
            };
            commands.spawn((
                Lamp { group, color },
                Mesh3d(cube.clone()),
                MeshMaterial3d(mats.off.clone()),
                Transform::from_translation(pos).with_scale(scale),
                GameWorld,
            ));
        }
    }
    commands.insert_resource(mats);
    commands.insert_resource(Signals::default());

    // Cars.
    let body = meshes.add(Cuboid::new(1.9, 0.75, CAR_LEN));
    let cabin = meshes.add(Cuboid::new(1.6, 0.62, 2.3));
    let light = meshes.add(Cuboid::new(0.4, 0.2, 0.08));
    let head = materials.add(StandardMaterial {
        base_color: Color::srgb(1.0, 0.95, 0.8),
        emissive: LinearRgba::rgb(2.5, 2.3, 1.6),
        ..default()
    });
    let tail = materials.add(StandardMaterial {
        base_color: Color::srgb(0.9, 0.1, 0.1),
        emissive: LinearRgba::rgb(1.5, 0.1, 0.1),
        ..default()
    });
    let glass = materials.add(StandardMaterial {
        base_color: Color::srgb(0.22, 0.3, 0.38),
        perceptual_roughness: 0.15,
        ..default()
    });
    let colors = [
        (0xd8, 0x4b, 0x3b),
        (0x3b, 0x6f, 0xc8),
        (0xe9, 0xe6, 0xd6),
        (0x2f, 0x34, 0x3b),
        (0xe8, 0xc5, 0x3a),
        (0x4c, 0x9a, 0x5a),
        (0x9a, 0xa4, 0xb0),
        (0x8a, 0x4b, 0x7c),
    ];
    let paints: Vec<_> = colors
        .iter()
        .map(|c| {
            materials.add(StandardMaterial {
                base_color: style::rgb(c.0, c.1, c.2),
                perceptual_roughness: 0.45,
                ..default()
            })
        })
        .collect();

    let mut placed: Vec<Vec3> = Vec::new();
    let mut n = 0usize;
    for r in routes() {
        let len = route_len(&r.points);
        let line_s = route_len(&r.points[..=r.line]);
        for k in 0..r.cars {
            // Spread along the route, nudged away from cars that are already there.
            let mut s = (k as f32 + 0.35) * len / r.cars as f32;
            for _ in 0..40 {
                let (pos, _) = follow(&r.points, s);
                if placed.iter().all(|q| q.distance(pos) > 8.0) {
                    break;
                }
                s += 7.0;
            }
            let s = s.min(len - 1.0);
            let (pos, heading) = follow(&r.points, s);
            placed.push(pos);
            let color = paints[(n * 5 + 3) % paints.len()].clone();
            n += 1;
            commands
                .spawn((
                    Car {
                        route: r.points.clone(),
                        len,
                        s,
                        v: 0.0,
                        cruise: CRUISE * (0.9 + 0.05 * (n % 4) as f32),
                        heading,
                        line: Some((line_s, r.group)),
                    },
                    Transform::from_translation(pos + Vec3::Y * 0.15)
                        .looking_to(Vec3::new(heading.x, 0.0, heading.y), Vec3::Y),
                    Visibility::default(),
                    crate::quality::Detail(crate::quality::detail_for(n)),
                    GameWorld,
                ))
                .with_children(|c| {
                    c.spawn((
                        Mesh3d(body.clone()),
                        MeshMaterial3d(color.clone()),
                        Transform::from_xyz(0.0, 0.62, 0.0),
                    ));
                    c.spawn((
                        Mesh3d(cabin.clone()),
                        MeshMaterial3d(glass.clone()),
                        Transform::from_xyz(0.0, 1.3, 0.2),
                    ));
                    // The front looks towards -Z.
                    for sx in [-0.6, 0.6] {
                        c.spawn((
                            Mesh3d(light.clone()),
                            MeshMaterial3d(head.clone()),
                            Transform::from_xyz(sx, 0.7, -CAR_LEN / 2.0 - 0.02),
                        ));
                        c.spawn((
                            Mesh3d(light.clone()),
                            MeshMaterial3d(tail.clone()),
                            Transform::from_xyz(sx, 0.7, CAR_LEN / 2.0 + 0.02),
                        ));
                    }
                });
        }
    }
}

/// Drives every car: keeps its distance, stops at red lights.
pub fn drive(
    time: Res<Time>,
    sig: Res<Signals>,
    mut cars: Query<(&mut Car, &mut Transform, &Visibility)>,
) {
    let dt = time.delta_secs().min(0.1);
    if dt <= 0.0 {
        return;
    }
    let now = lights(sig.t);
    let snap: Vec<(Vec2, Vec2)> = cars
        .iter()
        .map(|(c, t, v)| {
            if *v == Visibility::Hidden {
                // A car the quality setting hides is out of the traffic.
                (Vec2::splat(1.0e6), c.heading)
            } else {
                (Vec2::new(t.translation.x, t.translation.z), c.heading)
            }
        })
        .collect();
    let starts: Vec<Vec2> = cars
        .iter()
        .map(|(c, _, _)| Vec2::new(c.route[0].x, c.route[0].z))
        .collect();

    for (i, (mut car, mut tf, vis)) in cars.iter_mut().enumerate() {
        if *vis == Visibility::Hidden {
            continue;
        }
        let (pos, fwd) = snap[i];
        // How much room there is before something is in the way.
        let mut room = f32::INFINITY;
        for (j, (q, _)) in snap.iter().enumerate() {
            if i == j {
                continue;
            }
            let d = *q - pos;
            let along = d.dot(fwd);
            let side = (d.x * fwd.y - d.y * fwd.x).abs();
            if along > 0.1 && along < 16.0 && side < 2.2 {
                room = room.min(along - CAR_LEN - 1.5);
            }
        }
        if let Some((ls, group)) = car.line {
            let dist = ls - car.s;
            if dist > 0.0 {
                let stop = match now[group] {
                    Light::Green => false,
                    Light::Yellow => dist > 4.0,
                    Light::Red => true,
                };
                if stop {
                    room = room.min(dist);
                }
            }
        }
        let target = if room.is_finite() {
            (room * 1.2).clamp(0.0, car.cruise)
        } else {
            car.cruise
        };
        let target = if target < 0.15 { 0.0 } else { target };
        let dv = (target - car.v).clamp(-9.0 * dt, 2.5 * dt);
        car.v = (car.v + dv).max(0.0);
        car.s += car.v * dt;

        if car.s >= car.len {
            // Start again at the beginning of the route when nobody is there.
            if snap.iter().all(|(q, _)| q.distance(starts[i]) > 9.0) {
                car.s = 0.0;
            } else {
                car.s = car.len;
                car.v = 0.0;
            }
        }
        let (p, h) = follow(&car.route, car.s);
        car.heading = h;
        tf.translation = p + Vec3::Y * 0.15;
        tf.rotation = Transform::IDENTITY
            .looking_to(Vec3::new(h.x, 0.0, h.y), Vec3::Y)
            .rotation;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_two_roads_are_never_green_together() {
        let mut t = 0.0;
        while t < CYCLE * 2.0 {
            let [a, b] = lights(t);
            assert!(
                !(a != Light::Red && b != Light::Red),
                "both open at {t}: {a:?} {b:?}"
            );
            t += 0.25;
        }
    }

    #[test]
    fn both_roads_get_a_green() {
        let greens = |g: usize| {
            (0..(CYCLE * 4.0) as i32).any(|s| lights(s as f32 * 0.25)[g] == Light::Green)
        };
        assert!(greens(0) && greens(1));
    }

    #[test]
    fn yellow_comes_between_green_and_red() {
        assert_eq!(lights(13.9)[0], Light::Green);
        assert_eq!(lights(14.5)[0], Light::Yellow);
        assert_eq!(lights(16.5)[0], Light::Red);
        assert_eq!(lights(25.0)[1], Light::Green);
    }

    #[test]
    fn routes_lead_through_their_stop_line() {
        for r in routes() {
            assert!(r.line < r.points.len());
            assert!(route_len(&r.points) > 100.0);
            let (end, _) = follow(&r.points, 1.0e6);
            assert_eq!(end, *r.points.last().unwrap());
        }
    }

    #[test]
    fn follow_walks_along_the_polyline() {
        let p = [
            Vec3::ZERO,
            Vec3::new(10.0, 0.0, 0.0),
            Vec3::new(10.0, 0.0, 10.0),
        ];
        let (a, h) = follow(&p, 5.0);
        assert!((a - Vec3::new(5.0, 0.0, 0.0)).length() < 1e-4 && h == Vec2::X);
        let (b, h2) = follow(&p, 15.0);
        assert!((b - Vec3::new(10.0, 0.0, 5.0)).length() < 1e-4 && h2 == Vec2::Y);
    }
}
