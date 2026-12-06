//! Extra surroundings of the 3D depot: more buildings, parks and trees, out to the farthest
//! place the camera can look at, so the city never looks empty or ends in view.

use bevy::{pbr::NotShadowCaster, prelude::*};

use crate::{style, GameWorld};

/// Measures of the scene (all relative to the middle of the lot).
pub struct Layout {
    pub lot_w: f32,
    pub lot_d: f32,
    /// Main street (along X), centre line.
    pub zs: f32,
    /// Side street (along Z), centre line.
    pub xs: f32,
    pub street_w: f32,
    pub sidewalk: f32,
    /// How far the city is filled in every direction.
    pub reach: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct Plot {
    pub x: f32,
    pub z: f32,
    pub w: f32,
    pub d: f32,
    pub floors: u32,
    pub wall: usize,
    /// Which way the front looks along Z (+1 / -1).
    pub face: f32,
}

#[derive(Clone, Copy)]
struct Rect {
    x: f32,
    z: f32,
    hx: f32,
    hz: f32,
}

impl Rect {
    fn hits(&self, o: &Rect, margin: f32) -> bool {
        (self.x - o.x).abs() < self.hx + o.hx + margin
            && (self.z - o.z).abs() < self.hz + o.hz + margin
    }
}

/// A repeatable random number in 0..1.
fn rnd(i: i32, j: i32, k: u32) -> f32 {
    let mut x = (i as u32).wrapping_mul(374_761_393)
        ^ (j as u32).wrapping_mul(668_265_263)
        ^ k.wrapping_mul(2_246_822_519);
    x = (x ^ (x >> 13)).wrapping_mul(1_274_126_177);
    x ^= x >> 16;
    (x & 0xffff) as f32 / 65535.0
}

const CELL: f32 = 26.0;

/// What to add: building plots and tree positions `(x, z, size)`. `existing` are the buildings
/// that are already there as `(x, z, width, depth)`.
pub fn plan(l: &Layout, existing: &[(f32, f32, f32, f32)]) -> (Vec<Plot>, Vec<(f32, f32, f32)>) {
    let band = l.street_w / 2.0 + l.sidewalk + 2.0;
    let keep_out = [
        // the depot lot, the garage behind it and the trees west of it
        Rect {
            x: (-l.lot_w / 2.0 - 30.0 + l.lot_w / 2.0 + 10.0) / 2.0,
            z: (-l.lot_d / 2.0 - 20.0 + l.zs - band) / 2.0,
            hx: (l.lot_w + 40.0) / 2.0,
            hz: (l.zs - band + l.lot_d / 2.0 + 20.0) / 2.0,
        },
        // main street and its sidewalks
        Rect {
            x: 0.0,
            z: l.zs,
            hx: 1.0e4,
            hz: band,
        },
        // side street
        Rect {
            x: l.xs,
            z: 0.0,
            hx: band,
            hz: 1.0e4,
        },
    ];
    let old: Vec<Rect> = existing
        .iter()
        .map(|(x, z, w, d)| Rect {
            x: *x,
            z: *z,
            hx: w / 2.0,
            hz: d / 2.0,
        })
        .collect();

    let mut plots: Vec<Plot> = Vec::new();
    let mut trees: Vec<(f32, f32, f32)> = Vec::new();
    let n = (l.reach / CELL).ceil() as i32;
    for i in -n..=n {
        for j in -n..=n {
            let cx = i as f32 * CELL + (rnd(i, j, 1) - 0.5) * 4.0;
            let cz = j as f32 * CELL + (rnd(i, j, 2) - 0.5) * 4.0;
            if cx.hypot(cz) > l.reach {
                continue;
            }
            let w = 12.0 + (rnd(i, j, 3) * 3.0).floor() * 2.0;
            let d = 12.0 + (rnd(i, j, 4) * 3.0).floor() * 2.0;
            let r = Rect {
                x: cx,
                z: cz,
                hx: w / 2.0,
                hz: d / 2.0,
            };
            if keep_out.iter().any(|k| r.hits(k, 1.0)) || old.iter().any(|o| r.hits(o, 3.0)) {
                continue;
            }
            // A fifth of the plots become small parks.
            if rnd(i, j, 5) < 0.2 {
                for t in 0..5 {
                    let tx = cx + (rnd(i, j, 10 + t) - 0.5) * (CELL - 8.0);
                    let tz = cz + (rnd(i, j, 20 + t) - 0.5) * (CELL - 8.0);
                    trees.push((tx, tz, 0.8 + rnd(i, j, 30 + t) * 0.6));
                }
                continue;
            }
            let dist = cx.hypot(cz);
            let tall = if dist > 150.0 {
                3 + (rnd(i, j, 6) * 3.0) as u32
            } else {
                3 + (rnd(i, j, 6) * 4.0) as u32
            };
            plots.push(Plot {
                x: cx,
                z: cz,
                w,
                d,
                floors: tall,
                wall: (rnd(i, j, 7) * 5.0) as usize % 5,
                face: if cz > l.zs { -1.0 } else { 1.0 },
            });
            // A tree beside the building.
            trees.push((cx + w / 2.0 + 2.5, cz + d / 2.0 - 2.0, 0.8));
        }
    }
    // Trees along the sidewalks (both sides of both streets).
    let mut x = -l.reach;
    while x < l.reach {
        if (x - l.xs).abs() > band + 4.0 {
            for side in [-1.0, 1.0] {
                trees.push((x, l.zs + side * (l.street_w / 2.0 + 1.6), 0.7));
            }
        }
        x += 21.0;
    }
    let mut z = -l.reach;
    while z < l.reach {
        if (z - l.zs).abs() > band + 4.0 {
            for side in [-1.0, 1.0] {
                trees.push((l.xs + side * (l.street_w / 2.0 + 1.6), z + 9.0, 0.7));
            }
        }
        z += 21.0;
    }
    (plots, trees)
}

/// Builds what `plan` made.
pub fn spawn(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    off: Vec3,
    plots: &[Plot],
    trees: &[(f32, f32, f32)],
) {
    let cube = meshes.add(Cuboid::new(1.0, 1.0, 1.0));
    let trunk = meshes.add(Cylinder::new(0.35, 1.0));
    let cone = meshes.add(Cone {
        radius: 1.0,
        height: 1.0,
    });
    let ball = meshes.add(Sphere::new(1.0));
    let bark = materials.add(style::rgb(0x6b, 0x4a, 0x30));
    let pines = [
        materials.add(style::rgb(0x2f, 0x6b, 0x3a)),
        materials.add(style::rgb(0x3b, 0x80, 0x45)),
    ];
    let leaf = [
        materials.add(style::rgb(0x4c, 0x8f, 0x4a)),
        materials.add(style::rgb(0x6a, 0x9f, 0x3f)),
        materials.add(style::rgb(0x3f, 0x7d, 0x52)),
    ];
    let walls = [
        materials.add(style::rgb(0xe3, 0xd5, 0xb8)),
        materials.add(style::rgb(0xcf, 0x9a, 0x7e)),
        materials.add(style::rgb(0xd9, 0xdc, 0xdf)),
        materials.add(style::rgb(0xb7, 0xc4, 0xa6)),
        materials.add(style::rgb(0xc9, 0xb1, 0x8a)),
    ];
    let roofs = [
        materials.add(style::rgb(0x8a, 0x4b, 0x3c)),
        materials.add(style::rgb(0x5b, 0x60, 0x68)),
    ];
    let win = materials.add(StandardMaterial {
        base_color: Color::srgb(0.30, 0.43, 0.55),
        perceptual_roughness: 0.2,
        ..default()
    });
    let win_lit = materials.add(StandardMaterial {
        base_color: Color::srgb(0.98, 0.86, 0.5),
        emissive: LinearRgba::rgb(0.6, 0.5, 0.2),
        ..default()
    });

    let detail = std::cell::Cell::new(0u8);
    let caster = std::cell::Cell::new(false);
    let mut put = |mesh: &Handle<Mesh>,
                   mat: &Handle<StandardMaterial>,
                   pos: Vec3,
                   scale: Vec3,
                   shadow: bool| {
        let mut e = commands.spawn((
            Mesh3d(mesh.clone()),
            MeshMaterial3d(mat.clone()),
            Transform::from_translation(pos + off).with_scale(scale),
            GameWorld,
        ));
        e.insert(crate::quality::Detail(detail.get()));
        if !shadow {
            e.insert(NotShadowCaster);
            if caster.get() {
                e.insert(crate::quality::FarCaster);
            }
        }
    };

    for (i, p) in plots.iter().enumerate() {
        detail.set(crate::quality::detail_for(i));
        let near = p.x.hypot(p.z) < 120.0;
        let h = p.floors as f32 * 3.2;
        caster.set(true);
        put(
            &cube,
            &walls[p.wall],
            Vec3::new(p.x, h / 2.0, p.z),
            Vec3::new(p.w, h, p.d),
            near,
        );
        put(
            &cube,
            &roofs[i % 2],
            Vec3::new(p.x, h + 0.25, p.z),
            Vec3::new(p.w + 0.6, 0.5, p.d + 0.6),
            near,
        );
        caster.set(false);
        let fz = p.z + p.face * (p.d / 2.0 + 0.04);
        for f in 0..p.floors {
            let y = 2.2 + f as f32 * 3.2;
            // One dark band per floor with a few lit windows on it.
            put(
                &cube,
                &win,
                Vec3::new(p.x, y, fz),
                Vec3::new(p.w - 2.0, 1.4, 0.1),
                false,
            );
            if (i as u32 * 7 + f * 3).is_multiple_of(4) {
                let k = ((i as u32 + f) % 3) as f32 - 1.0;
                put(
                    &cube,
                    &win_lit,
                    Vec3::new(p.x + k * (p.w / 4.0), y, fz + p.face * 0.02),
                    Vec3::new(1.5, 1.4, 0.1),
                    false,
                );
            }
        }
    }

    for (i, (x, z, s)) in trees.iter().enumerate() {
        detail.set(crate::quality::detail_for(i + 1));
        if i % 3 == 0 {
            // A round tree.
            put(
                &trunk,
                &bark,
                Vec3::new(*x, 1.0 * s, *z),
                Vec3::new(*s, 2.0 * s, *s),
                false,
            );
            put(
                &ball,
                &leaf[i % 3],
                Vec3::new(*x, 3.4 * s, *z),
                Vec3::new(2.0 * s, 1.9 * s, 2.0 * s),
                false,
            );
        } else {
            put(
                &trunk,
                &bark,
                Vec3::new(*x, 1.1 * s, *z),
                Vec3::new(*s, 2.2 * s, *s),
                false,
            );
            put(
                &cone,
                &pines[i % 2],
                Vec3::new(*x, 4.4 * s, *z),
                Vec3::new(2.4 * s, 5.2 * s, 2.4 * s),
                false,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout() -> Layout {
        Layout {
            lot_w: 140.0,
            lot_d: 110.0,
            zs: 69.0,
            xs: 84.0,
            street_w: 11.0,
            sidewalk: 3.0,
            reach: 240.0,
        }
    }

    #[test]
    fn fills_the_city_without_touching_streets_or_the_lot() {
        let l = layout();
        let (plots, trees) = plan(&l, &[]);
        assert!(plots.len() > 60, "{} plots", plots.len());
        assert!(trees.len() > 80);
        for p in &plots {
            assert!(
                (p.z - l.zs).abs() > p.d / 2.0 + 8.0,
                "on the main street: {p:?}"
            );
            assert!(
                (p.x - l.xs).abs() > p.w / 2.0 + 8.0,
                "on the side street: {p:?}"
            );
            let on_lot = p.x.abs() < l.lot_w / 2.0 + p.w / 2.0
                && p.z > -l.lot_d / 2.0 - 16.0 - p.d / 2.0
                && p.z < l.lot_d / 2.0 + p.d / 2.0;
            assert!(!on_lot, "on the depot: {p:?}");
        }
    }

    #[test]
    fn keeps_clear_of_existing_buildings() {
        let l = layout();
        let existing = [(-116.0, 0.0, 14.0, 20.0), (120.0, -150.0, 14.0, 20.0)];
        let (plots, _) = plan(&l, &existing);
        for p in &plots {
            for (x, z, w, d) in existing {
                let apart = (p.x - x).abs() >= p.w / 2.0 + w / 2.0
                    || (p.z - z).abs() >= p.d / 2.0 + d / 2.0;
                assert!(apart, "{p:?} overlaps a building");
            }
        }
    }

    #[test]
    fn is_repeatable() {
        let l = layout();
        let a = plan(&l, &[]);
        let b = plan(&l, &[]);
        assert_eq!(a.0.len(), b.0.len());
        assert_eq!(a.1.len(), b.1.len());
    }
}
