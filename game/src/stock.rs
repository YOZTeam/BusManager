//! Spare parts: the Parts storage building keeps a stock of parts for the mechanics, and parts are
//! ordered from there. An order costs 60% of the shop price; a delivery van drives into the depot,
//! stops at the storage, unloads crates and leaves. Mechanics and manual part renewals use the
//! stock first.

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::{
    depot::{Sun, STREET_X},
    fleet::{Fleet, Room, PARTS},
    ops::GameClock,
    style,
    ui::{fmt_money, Action, UiAction},
    yard::BusTraffic,
    Economy, GameWorld,
};

pub const KINDS: usize = PARTS.len();
/// An order costs this share of the shop price.
pub const ORDER_FACTOR: f64 = 0.6;
/// A renewal from stock only costs this share of the shop price (the mechanic's time).
pub const LABOUR_FACTOR: f64 = 0.25;
/// How many parts one storage building holds.
pub const CAPACITY_PER_ROOM: u32 = 40;
/// Game minutes from ordering to the van arriving.
pub const DELIVERY_MIN: f64 = 20.0;

#[derive(Clone, Serialize, Deserialize, Debug, Default, PartialEq)]
pub struct PendingOrder {
    pub id: u32,
    pub units: [u32; KINDS],
    /// Game minute at which the van leaves the warehouse and arrives.
    pub due: f64,
    /// A van is on its way (not saved: after loading the van starts again).
    #[serde(skip)]
    pub sent: bool,
}

#[derive(Resource, Default, Clone, Debug)]
pub struct Stock {
    /// Parts in the storage (one unit renews one part fully).
    pub units: [u32; KINDS],
    /// Part of a unit already used up, in percent points (always below 100).
    pub used: [f32; KINDS],
    pub orders: Vec<PendingOrder>,
    pub next_id: u32,
    /// What the player is about to order (not saved).
    pub draft: [u32; KINDS],
    /// Changes when the storage panel must be redrawn.
    pub version: u32,
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct StockSave {
    #[serde(default)]
    pub units: [u32; KINDS],
    #[serde(default)]
    pub used: [f32; KINDS],
    #[serde(default)]
    pub orders: Vec<PendingOrder>,
    #[serde(default)]
    pub next_id: u32,
}

pub fn collect(s: &Stock) -> StockSave {
    StockSave {
        units: s.units,
        used: s.used,
        orders: s.orders.clone(),
        next_id: s.next_id,
    }
}

pub fn restore(s: &StockSave) -> Stock {
    Stock {
        units: s.units,
        used: s.used,
        orders: s.orders.clone(),
        next_id: s.next_id,
        ..default()
    }
}

impl Stock {
    /// Parts kept (and on their way) — what has to fit into the storage.
    pub fn held(&self) -> u32 {
        self.units.iter().sum::<u32>()
            + self
                .orders
                .iter()
                .map(|o| o.units.iter().sum::<u32>())
                .sum::<u32>()
    }

    pub fn capacity(fleet: &Fleet) -> u32 {
        CAPACITY_PER_ROOM * fleet.room_count(Room::Storage) as u32
    }

    pub fn unit_price(k: usize) -> f64 {
        PARTS[k].1 * ORDER_FACTOR
    }

    pub fn draft_units(&self) -> u32 {
        self.draft.iter().sum()
    }

    pub fn draft_cost(&self) -> f64 {
        (0..KINDS)
            .map(|k| self.draft[k] as f64 * Self::unit_price(k))
            .sum()
    }

    /// Percent points of part `k` the stock can still renew.
    pub fn available(&self, k: usize) -> f32 {
        (self.units[k] as f32 * 100.0 - self.used[k]).max(0.0)
    }

    /// Uses up to `points` percent points of part `k` from the stock; returns what was used.
    pub fn take_points(&mut self, k: usize, points: f32) -> f32 {
        let got = points.min(self.available(k)).max(0.0);
        self.used[k] += got;
        while self.used[k] >= 100.0 - 1e-3 && self.units[k] > 0 {
            self.used[k] -= 100.0;
            self.units[k] -= 1;
        }
        if self.units[k] == 0 {
            self.used[k] = 0.0;
        }
        if got > 0.0 {
            self.version += 1;
        }
        got
    }

    /// Puts an order's parts on the shelves and removes the order.
    pub fn deliver(&mut self, id: u32) {
        if let Some(i) = self.orders.iter().position(|o| o.id == id) {
            let o = self.orders.remove(i);
            for k in 0..KINDS {
                self.units[k] += o.units[k];
            }
            self.version += 1;
        }
    }
}

/// Order buttons: change the amount of one part, and place the order.
pub fn stock_actions(
    mut events: EventReader<UiAction>,
    mut stock: ResMut<Stock>,
    fleet: Res<Fleet>,
    mut eco: ResMut<Economy>,
    clock: Res<GameClock>,
    real: Res<Time<Real>>,
) {
    for UiAction(a) in events.read() {
        match *a {
            Action::PartQty(k, d) => {
                let k = k as usize;
                if k >= KINDS {
                    continue;
                }
                let room =
                    Stock::capacity(&fleet).saturating_sub(stock.held() + stock.draft_units());
                let cur = stock.draft[k];
                let next = if d >= 0 {
                    cur + (d as u32).min(room)
                } else {
                    cur.saturating_sub(d.unsigned_abs() as u32)
                };
                if next != cur {
                    stock.draft[k] = next;
                    stock.version += 1;
                }
            }
            Action::PartOrder => {
                let n = stock.draft_units();
                let cost = stock.draft_cost();
                if !fleet.has_room(Room::Storage) {
                    eco.say(&real, "Build a parts storage first");
                } else if n == 0 {
                    eco.say(&real, "Choose some parts to order");
                } else if n + stock.held() > Stock::capacity(&fleet) {
                    eco.say(&real, "The storage is too small for this order");
                } else if eco.money < cost {
                    eco.say(
                        &real,
                        format!("Not enough money: the order costs {}", fmt_money(cost)),
                    );
                } else {
                    eco.money -= cost;
                    eco.costs += cost;
                    let id = stock.next_id;
                    stock.next_id += 1;
                    let units = stock.draft;
                    stock.orders.push(PendingOrder {
                        id,
                        units,
                        due: clock.abs + DELIVERY_MIN,
                        sent: false,
                    });
                    stock.draft = [0; KINDS];
                    stock.version += 1;
                    eco.say(
                        &real,
                        format!("Parts ordered for {}: a van is on its way", fmt_money(cost)),
                    );
                }
            }
            _ => {}
        }
    }
}

// --- The delivery van ---------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Debug)]
enum Phase {
    In,
    Unload,
    Out,
}

#[derive(Component)]
pub struct Van {
    order: u32,
    phase: Phase,
    path: Vec<Vec3>,
    /// Distance along the path (In and Out), or seconds spent unloading.
    s: f32,
    t: f32,
    /// Seconds waited for a bus, and the time since the van stopped listening to buses.
    waited: f32,
    grace: f32,
    crates: usize,
    door: Vec3,
}

#[derive(Component)]
pub struct VanCrate {
    order: u32,
    index: usize,
    from: Vec3,
    to: Vec3,
}

/// Where the van is now (buses give way to it).
#[derive(Resource, Default)]
pub struct VanMover(pub Option<(Vec3, Vec3)>);

const VAN_SPEED: f32 = 9.0;
const VAN_LEN: f32 = 6.0;
const CRATE_GAP: f32 = 0.7;
const CRATE_TIME: f32 = 1.8;
const PATIENCE: f32 = 4.0;

/// The lane (z) on which the van reaches the storage: the free row nearest to its door.
fn lane_for(fleet: &Fleet, door_z: f32) -> f32 {
    crate::depot::free_lanes(fleet)
        .into_iter()
        .min_by(|a, b| (a - door_z).abs().total_cmp(&(b - door_z).abs()))
        .unwrap_or(door_z)
}

fn van_paths(fleet: &Fleet) -> Option<(Vec<Vec3>, Vec<Vec3>, Vec3)> {
    let door = crate::people::door_of(fleet, Room::Storage)?;
    let lane = lane_for(fleet, door.z);
    let stop = Vec3::new(door.x + 3.8, 0.0, lane);
    let far = crate::depot::far_z();
    let inbound = vec![
        Vec3::new(STREET_X - 2.2, 0.0, far),
        Vec3::new(STREET_X - 2.2, 0.0, lane),
        stop,
    ];
    let outbound = vec![
        stop,
        Vec3::new(STREET_X + 2.2, 0.0, lane),
        Vec3::new(STREET_X + 2.2, 0.0, far),
    ];
    Some((inbound, outbound, door))
}

fn path_len(p: &[Vec3]) -> f32 {
    p.windows(2).map(|w| w[0].distance(w[1])).sum()
}

fn along(path: &[Vec3], mut dist: f32) -> (Vec3, Vec3) {
    let mut heading = Vec3::Z;
    let mut pos = path[0];
    for w in path.windows(2) {
        let seg = w[1] - w[0];
        let len = seg.length();
        heading = seg / len.max(1e-3);
        if dist <= len {
            return (w[0] + heading * dist, heading);
        }
        dist -= len;
        pos = w[1];
    }
    (pos, heading)
}

/// Orders that are due: a van drives in (or, without a depot scene, the parts just arrive).
#[allow(clippy::too_many_arguments)]
pub fn dispatch_vans(
    mut commands: Commands,
    clock: Res<GameClock>,
    fleet: Res<Fleet>,
    mut stock: ResMut<Stock>,
    vans: Query<&Van>,
    scene: Query<(), With<Sun>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let mut deliver_now: Vec<u32> = Vec::new();
    let has_scene = !scene.is_empty();
    for o in stock.orders.iter_mut() {
        if o.sent {
            // Its van is gone (the scene was rebuilt): the parts arrive anyway.
            if !vans.iter().any(|v| v.order == o.id) {
                deliver_now.push(o.id);
            }
            continue;
        }
        if clock.abs < o.due {
            continue;
        }
        o.sent = true;
        let Some((inbound, outbound, door)) = van_paths(&fleet).filter(|_| has_scene) else {
            deliver_now.push(o.id);
            continue;
        };
        let units: u32 = o.units.iter().sum();
        let start = inbound[0];
        let _ = outbound;
        spawn_van(
            &mut commands,
            &mut meshes,
            &mut materials,
            Van {
                order: o.id,
                phase: Phase::In,
                path: inbound,
                s: 0.0,
                t: 0.0,
                waited: 0.0,
                grace: 0.0,
                crates: units.clamp(1, 6) as usize,
                door,
            },
            start,
        );
    }
    for id in deliver_now {
        stock.deliver(id);
    }
}

fn spawn_van(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    van: Van,
    at: Vec3,
) {
    let cube = meshes.add(Cuboid::new(1.0, 1.0, 1.0));
    let wheel = meshes.add(Cylinder::new(0.42, 0.3));
    let mut paint = |r, g, b| {
        materials.add(StandardMaterial {
            base_color: Color::srgb(r, g, b),
            perceptual_roughness: 0.5,
            ..default()
        })
    };
    let white = paint(0.93, 0.94, 0.95);
    let stripe = paint(0.17, 0.43, 0.72);
    let glass = paint(0.10, 0.14, 0.18);
    let tyre = paint(0.07, 0.07, 0.08);
    let lamp = materials.add(StandardMaterial {
        base_color: Color::srgb(1.0, 0.95, 0.7),
        emissive: LinearRgba::rgb(2.0, 1.8, 1.0),
        ..default()
    });
    let h = van.path[1] - van.path[0];
    let rot = Quat::from_rotation_y(h.x.atan2(h.z));
    commands
        .spawn((
            van,
            Transform::from_translation(at).with_rotation(rot),
            Visibility::default(),
            GameWorld,
        ))
        .with_children(|c| {
            let mut part = |m: &Handle<Mesh>, mat: &Handle<StandardMaterial>, p: Vec3, s: Vec3| {
                c.spawn((
                    Mesh3d(m.clone()),
                    MeshMaterial3d(mat.clone()),
                    Transform::from_translation(p).with_scale(s),
                ));
            };
            // Tall box body, lower cab at the front (z is forward), blue stripe, dark glass.
            part(
                &cube,
                &white,
                Vec3::new(0.0, 1.55, -0.4),
                Vec3::new(2.0, 2.1, 5.2),
            );
            part(
                &cube,
                &white,
                Vec3::new(0.0, 1.15, 2.8),
                Vec3::new(2.0, 1.4, 1.2),
            );
            part(
                &cube,
                &stripe,
                Vec3::new(0.0, 0.95, -0.4),
                Vec3::new(2.04, 0.3, 5.2),
            );
            part(
                &cube,
                &stripe,
                Vec3::new(0.0, 0.8, 2.8),
                Vec3::new(2.04, 0.3, 1.2),
            );
            part(
                &cube,
                &glass,
                Vec3::new(0.0, 1.6, 3.36),
                Vec3::new(1.8, 0.6, 0.1),
            );
            for x in [-1.02, 1.02] {
                part(
                    &cube,
                    &glass,
                    Vec3::new(x, 1.65, 2.75),
                    Vec3::new(0.05, 0.6, 0.9),
                );
            }
            part(
                &cube,
                &glass,
                Vec3::new(0.0, 0.35, 3.42),
                Vec3::new(1.9, 0.3, 0.1),
            );
            for x in [-0.7, 0.7] {
                part(
                    &cube,
                    &lamp,
                    Vec3::new(x, 0.72, 3.42),
                    Vec3::new(0.3, 0.2, 0.1),
                );
            }
            for (x, z) in [(-1.0, 2.2), (1.0, 2.2), (-1.0, -1.9), (1.0, -1.9)] {
                c.spawn((
                    Mesh3d(wheel.clone()),
                    MeshMaterial3d(tyre.clone()),
                    Transform::from_xyz(x, 0.42, z)
                        .with_rotation(Quat::from_rotation_z(std::f32::consts::FRAC_PI_2)),
                ));
            }
        });
}

/// Drives the van: in, stops at the storage, unloads crates, leaves.
#[allow(clippy::too_many_arguments)]
pub fn drive_vans(
    mut commands: Commands,
    time: Res<Time>,
    fleet: Res<Fleet>,
    mut stock: ResMut<Stock>,
    buses: Res<BusTraffic>,
    mut mover: ResMut<VanMover>,
    mut vans: Query<(Entity, &mut Van, &mut Transform), Without<VanCrate>>,
    mut crates: Query<(Entity, &VanCrate, &mut Transform), Without<Van>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let dt = time.delta_secs().min(0.1);
    mover.0 = None;
    for (e, mut van, mut tf) in &mut vans {
        match van.phase {
            Phase::In | Phase::Out => {
                let total = path_len(&van.path);
                let (pos, heading) = along(&van.path, van.s);
                // Wait while a bus is in the way, but not for ever.
                let fwd = Vec2::new(heading.x, heading.z);
                let here = Vec2::new(pos.x, pos.z);
                let ahead = (here + fwd * 1.0, here + fwd * (VAN_LEN * 0.5 + 3.0));
                let blocked = van.grace <= 0.0
                    && buses
                        .0
                        .iter()
                        .any(|l| crate::yard::segment_distance(ahead, *l) < 3.2);
                if van.grace > 0.0 {
                    van.grace -= dt;
                }
                if blocked {
                    van.waited += dt;
                    if van.waited > PATIENCE {
                        van.waited = 0.0;
                        van.grace = 3.0;
                    }
                } else {
                    van.waited = 0.0;
                    let remaining = total - van.s;
                    let v = if van.phase == Phase::In {
                        VAN_SPEED.min(1.5 + remaining * 1.2)
                    } else {
                        VAN_SPEED.min(1.5 + van.s * 2.0)
                    };
                    van.s = (van.s + v * dt).min(total);
                }
                let (pos, heading) = along(&van.path, van.s);
                tf.translation = pos;
                tf.rotation = tf
                    .rotation
                    .slerp(Quat::from_rotation_y(heading.x.atan2(heading.z)), 0.1);
                mover.0 = Some((pos, heading));
                if van.s >= total - 1e-3 {
                    if van.phase == Phase::In {
                        van.phase = Phase::Unload;
                        van.t = 0.0;
                        spawn_crates(&mut commands, &mut meshes, &mut materials, &van, pos);
                    } else {
                        commands.entity(e).despawn();
                        mover.0 = None;
                    }
                }
            }
            Phase::Unload => {
                van.t += dt;
                let (pos, heading) = (tf.translation, tf.rotation * Vec3::Z);
                mover.0 = Some((pos, heading));
                let done = van.crates as f32 * CRATE_GAP + CRATE_TIME + 0.8;
                if van.t >= done {
                    let id = van.order;
                    stock.deliver(id);
                    if let Some((_, out, _)) = van_paths(&fleet) {
                        van.path = out;
                    } else {
                        van.path = vec![pos, pos + Vec3::Z * 40.0];
                    }
                    van.phase = Phase::Out;
                    van.s = 0.0;
                }
            }
        }
    }
    // Crates slide from the van to the door in an arc, one after the other.
    for (e, c, mut tf) in &mut crates {
        let Some((_, van, _)) = vans.iter().find(|(_, v, _)| v.order == c.order) else {
            commands.entity(e).despawn();
            continue;
        };
        let p = ((van.t - c.index as f32 * CRATE_GAP) / CRATE_TIME).clamp(0.0, 1.0);
        if p >= 1.0 {
            commands.entity(e).despawn();
            continue;
        }
        let mut at = c.from.lerp(c.to, p);
        at.y += (p * std::f32::consts::PI).sin() * 0.6;
        tf.translation = at;
    }
}

fn spawn_crates(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    van: &Van,
    van_pos: Vec3,
) {
    let cube = meshes.add(Cuboid::new(0.7, 0.55, 0.7));
    let wood = materials.add(StandardMaterial {
        base_color: Color::srgb(0.66, 0.5, 0.3),
        perceptual_roughness: 0.9,
        ..default()
    });
    let side = if van.door.z >= van_pos.z { 1.0 } else { -1.0 };
    for i in 0..van.crates {
        let from = van_pos + Vec3::new(0.0, 1.4, side * 1.3);
        let to = van.door + Vec3::new(0.4, 0.3, 0.0);
        commands.spawn((
            VanCrate {
                order: van.order,
                index: i,
                from,
                to,
            },
            Mesh3d(cube.clone()),
            MeshMaterial3d(wood.clone()),
            Transform::from_translation(from),
            GameWorld,
        ));
    }
}

/// One line about the next delivery.
pub fn van_text(stock: &Stock, clock: &GameClock) -> String {
    match stock
        .orders
        .iter()
        .map(|o| o.due)
        .fold(None, |m: Option<f64>, d| Some(m.map_or(d, |x| x.min(d))))
    {
        Some(due) if due > clock.abs => format!("Next delivery in {:.0} min", due - clock.abs),
        Some(_) => "A delivery van is arriving".to_string(),
        None => "No parts on order".to_string(),
    }
}

/// Colour of a stock bar.
pub fn stock_color(units: u32) -> Color {
    match units {
        0 => style::DANGER,
        1..=2 => Color::srgb(0.95, 0.65, 0.15),
        _ => style::TEXT,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mechanics_use_up_stock_unit_by_unit() {
        let mut s = Stock {
            units: [2, 0, 0, 0, 0, 0, 0],
            ..default()
        };
        assert_eq!(s.available(0), 200.0);
        assert_eq!(s.take_points(0, 60.0), 60.0);
        assert_eq!(s.units[0], 2);
        assert_eq!(s.take_points(0, 50.0), 50.0);
        assert_eq!(s.units[0], 1);
        assert!((s.used[0] - 10.0).abs() < 1e-3);
        // Only 90 points are left.
        assert!((s.take_points(0, 500.0) - 90.0).abs() < 1e-3);
        assert_eq!(s.units[0], 0);
        assert_eq!(s.take_points(0, 10.0), 0.0);
        assert_eq!(s.take_points(1, 10.0), 0.0);
    }

    #[test]
    fn a_delivery_puts_the_order_on_the_shelves_once() {
        let mut s = Stock::default();
        s.orders.push(PendingOrder {
            id: 7,
            units: [3, 0, 0, 1, 0, 0, 0],
            due: 10.0,
            sent: true,
        });
        s.deliver(7);
        assert_eq!(s.units[0], 3);
        assert_eq!(s.units[3], 1);
        s.deliver(7);
        assert_eq!(s.units[0], 3);
        assert!(s.orders.is_empty());
    }

    #[test]
    fn ordering_costs_sixty_percent_and_respects_capacity() {
        let mut s = Stock::default();
        s.draft = [2, 0, 0, 1, 0, 0, 0];
        let expected = 2.0 * PARTS[0].1 * 0.6 + PARTS[3].1 * 0.6;
        assert!((s.draft_cost() - expected).abs() < 1e-6);
        s.orders.push(PendingOrder {
            units: [10; KINDS],
            ..default()
        });
        assert_eq!(s.held(), 70);
    }

    #[test]
    fn saved_stock_comes_back_without_van_flags() {
        let mut s = Stock::default();
        s.units[2] = 5;
        s.orders.push(PendingOrder {
            id: 1,
            units: [1; KINDS],
            due: 99.0,
            sent: true,
        });
        let json = serde_json::to_string(&collect(&s)).unwrap();
        let back = restore(&serde_json::from_str(&json).unwrap());
        assert_eq!(back.units[2], 5);
        assert_eq!(back.orders.len(), 1);
        assert!(!back.orders[0].sent);
        // Old saves have no stock at all.
        let old: StockSave = serde_json::from_str("{}").unwrap();
        assert_eq!(restore(&old).held(), 0);
    }

    #[test]
    fn the_van_path_follows_the_lane_to_the_door() {
        let path = vec![
            Vec3::ZERO,
            Vec3::new(0.0, 0.0, 10.0),
            Vec3::new(-6.0, 0.0, 10.0),
        ];
        assert!((path_len(&path) - 16.0).abs() < 1e-4);
        let (p, h) = along(&path, 13.0);
        assert!((p - Vec3::new(-3.0, 0.0, 10.0)).length() < 1e-4);
        assert!((h - Vec3::NEG_X).length() < 1e-4);
    }

    #[test]
    fn a_van_drives_in_unloads_and_leaves() {
        use std::time::Duration;
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()));
        app.init_asset::<Mesh>().init_asset::<StandardMaterial>();
        app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
            Duration::from_millis(100),
        ));
        let mut fleet = Fleet::default();
        fleet.lot_level = 2;
        assert!(fleet.place(crate::fleet::Item::Stand, 8, 6));
        assert!(fleet.place(crate::fleet::Item::Room(Room::Storage), 2, 2));
        let mut stock = Stock::default();
        stock.orders.push(PendingOrder {
            id: 3,
            units: [4, 0, 0, 2, 0, 0, 0],
            due: 100.0,
            sent: false,
        });
        app.insert_resource(fleet)
            .insert_resource(stock)
            .insert_resource(GameClock {
                abs: 100.0,
                last_day: 0,
            })
            .init_resource::<BusTraffic>()
            .init_resource::<VanMover>();
        app.world_mut().spawn(Sun);
        app.add_systems(Update, (dispatch_vans, drive_vans).chain());
        let mut seen = false;
        let mut crates = false;
        for _ in 0..2000 {
            app.update();
            let w = app.world_mut();
            seen |= w.query::<&Van>().iter(w).count() == 1;
            crates |= w.query::<&VanCrate>().iter(w).count() > 0;
        }
        let w = app.world_mut();
        assert!(seen, "a van came");
        assert!(crates, "crates were unloaded");
        assert_eq!(w.query::<&Van>().iter(w).count(), 0, "the van left");
        assert_eq!(w.query::<&VanCrate>().iter(w).count(), 0);
        let s = w.resource::<Stock>();
        assert_eq!((s.units[0], s.units[3]), (4, 2));
        assert!(s.orders.is_empty());
    }

    #[test]
    fn without_a_scene_the_parts_just_arrive() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()));
        app.init_asset::<Mesh>().init_asset::<StandardMaterial>();
        let mut stock = Stock::default();
        stock.orders.push(PendingOrder {
            id: 1,
            units: [2; KINDS],
            due: 5.0,
            sent: false,
        });
        app.insert_resource(Fleet::default())
            .insert_resource(stock)
            .insert_resource(GameClock {
                abs: 10.0,
                last_day: 0,
            })
            .init_resource::<BusTraffic>()
            .init_resource::<VanMover>();
        app.add_systems(Update, (dispatch_vans, drive_vans).chain());
        app.update();
        assert_eq!(app.world().resource::<Stock>().units[0], 2);
    }
}
