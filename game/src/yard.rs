//! Traffic rules for buses driving in the depot yard: nobody drives through anybody.
//!
//! Every moving bus is a `Mover`. Each frame `blocked` says which of them must wait:
//! * a lane (the road along a row of stands) can be used by several buses in the same direction,
//!   never by buses driving in opposite directions at once;
//! * a bus waits when it would touch a bus that has the right of way. The right of way goes to the
//!   bus that already uses a lane, then to the one that is closer to the end of its path.

use bevy::prelude::*;

/// Which way a bus drives in the yard.
/// Outlines of the buses driving in the yard right now (segment ends), so people stay clear.
#[derive(Resource, Default)]
pub struct BusTraffic(pub Vec<(Vec2, Vec2)>);

impl Mover {
    /// The bus as a line from tail to nose (the centre line), for people to keep away from.
    pub fn centre_line(&self) -> (Vec2, Vec2) {
        self.outline(0.0)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Way {
    /// Out of its bay, along the lane, to the street.
    Out,
    /// From the street, along the lane, into its bay.
    In,
}

#[derive(Clone, Debug)]
pub struct Mover {
    pub id: u32,
    pub pos: Vec3,
    /// Direction of travel.
    pub heading: Vec3,
    pub way: Way,
    /// The lane the bus uses (the lane's z position in decimetres).
    pub lane: i32,
    /// Length of the bus.
    pub length: f32,
    /// Distance driven along the path, and the total path length.
    pub dist: f32,
    pub path_len: f32,
    /// Distance at which the bus enters the lane, and at which it leaves it.
    pub entrance: f32,
    pub exit_at: f32,
}

/// Half the width of a bus plus a safety margin.
const HALF_WIDTH: f32 = 1.3;
/// Buses closer than this (between their outlines) touch.
const CLEARANCE: f32 = 2.0 * HALF_WIDTH + 0.5;
/// How far ahead a bus looks.
const LOOKAHEAD: f32 = 2.5;
/// Slack around the entrance of a lane, in metres.
const WINDOW: f32 = 0.3;

impl Mover {
    /// Whether the bus is on its lane now.
    pub fn holds(&self) -> bool {
        self.dist > self.entrance + WINDOW && self.dist < self.exit_at
    }

    fn at_entrance(&self) -> bool {
        self.dist <= self.entrance + WINDOW && self.dist >= self.entrance - 2.0
    }

    fn outline(&self, shift: f32) -> (Vec2, Vec2) {
        let h = Vec2::new(self.heading.x, self.heading.z).normalize_or_zero();
        let half = (self.length * 0.5 - HALF_WIDTH).max(0.5);
        let c = Vec2::new(self.pos.x, self.pos.z) + h * shift;
        (c - h * half, c + h * half)
    }

    /// Who goes first: lane users, then whoever is closer to the end, then the lower id.
    fn rank(&self) -> (bool, f32, std::cmp::Reverse<u32>) {
        (
            self.holds(),
            -(self.path_len - self.dist),
            std::cmp::Reverse(self.id),
        )
    }
}

fn outranks(b: &Mover, a: &Mover) -> bool {
    let (rb, ra) = (b.rank(), a.rank());
    match (rb.0.cmp(&ra.0), rb.1.total_cmp(&ra.1)) {
        (std::cmp::Ordering::Equal, std::cmp::Ordering::Equal) => rb.2 > ra.2,
        (std::cmp::Ordering::Equal, o) => o.is_gt(),
        (o, _) => o.is_gt(),
    }
}

/// Smallest distance between two line segments.
pub fn segment_distance(a: (Vec2, Vec2), b: (Vec2, Vec2)) -> f32 {
    fn point_segment(p: Vec2, s: (Vec2, Vec2)) -> f32 {
        let d = s.1 - s.0;
        let l = d.length_squared();
        if l < 1e-9 {
            return p.distance(s.0);
        }
        let t = ((p - s.0).dot(d) / l).clamp(0.0, 1.0);
        p.distance(s.0 + d * t)
    }
    // Crossing segments touch.
    let r = a.1 - a.0;
    let s = b.1 - b.0;
    let denom = r.perp_dot(s);
    if denom.abs() > 1e-9 {
        let q = b.0 - a.0;
        let t = q.perp_dot(s) / denom;
        let u = q.perp_dot(r) / denom;
        if (0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u) {
            return 0.0;
        }
    }
    point_segment(a.0, b)
        .min(point_segment(a.1, b))
        .min(point_segment(b.0, a))
        .min(point_segment(b.1, a))
}

/// For every mover (in the order given): must it wait this frame?
pub fn blocked(movers: &[Mover]) -> Vec<bool> {
    let mut order: Vec<usize> = (0..movers.len()).collect();
    order.sort_by_key(|i| movers[*i].id);
    let mut wait = vec![false; movers.len()];
    let mut lanes: Vec<(i32, Way)> = movers
        .iter()
        .filter(|m| m.holds())
        .map(|m| (m.lane, m.way))
        .collect();
    for i in order {
        let a = &movers[i];
        if !a.holds() && a.at_entrance() {
            if lanes.iter().any(|(l, w)| *l == a.lane && *w != a.way) {
                wait[i] = true;
                continue;
            }
            lanes.push((a.lane, a.way));
        }
        let ahead = a.outline(LOOKAHEAD);
        wait[i] = movers.iter().enumerate().any(|(j, b)| {
            j != i && outranks(b, a) && segment_distance(ahead, b.outline(0.0)) < CLEARANCE
        });
    }
    wait
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bus(id: u32, x: f32, z: f32, heading: Vec3, way: Way, dist: f32) -> Mover {
        Mover {
            id,
            pos: Vec3::new(x, 0.0, z),
            heading,
            way,
            lane: 100,
            length: 12.0,
            dist,
            path_len: 200.0,
            entrance: 0.0,
            exit_at: 120.0,
        }
    }

    #[test]
    fn segments_that_cross_touch() {
        let a = (Vec2::new(-1.0, 0.0), Vec2::new(1.0, 0.0));
        let b = (Vec2::new(0.0, -1.0), Vec2::new(0.0, 1.0));
        assert_eq!(segment_distance(a, b), 0.0);
        let c = (Vec2::new(0.0, 3.0), Vec2::new(0.0, 5.0));
        assert!((segment_distance(a, c) - 3.0).abs() < 1e-5);
    }

    #[test]
    fn a_bus_behind_another_waits() {
        let front = bus(1, 10.0, 0.0, Vec3::X, Way::Out, 60.0);
        let back = bus(2, 0.0, 0.0, Vec3::X, Way::Out, 50.0);
        let w = blocked(&[front, back]);
        assert_eq!(w, vec![false, true]);
    }

    #[test]
    fn buses_far_apart_do_not_wait() {
        let a = bus(1, 40.0, 0.0, Vec3::X, Way::Out, 60.0);
        let b = bus(2, 0.0, 0.0, Vec3::X, Way::Out, 50.0);
        assert_eq!(blocked(&[a, b]), vec![false, false]);
    }

    #[test]
    fn parallel_stands_do_not_block_each_other() {
        let a = bus(1, 0.0, 0.0, Vec3::Z, Way::Out, 1.0);
        let b = bus(2, 5.0, 0.0, Vec3::Z, Way::Out, 1.0);
        assert_eq!(blocked(&[a, b]), vec![false, false]);
    }

    #[test]
    fn a_bus_wanting_to_leave_waits_for_one_coming_home_in_the_lane() {
        // The one coming home is in the lane; the other is still at its bay.
        let coming = bus(5, 30.0, 40.0, -Vec3::X, Way::In, 80.0);
        let leaving = bus(1, 0.0, 0.0, Vec3::Z, Way::Out, 0.0);
        let w = blocked(&[leaving, coming]);
        assert_eq!(w, vec![true, false]);
    }

    #[test]
    fn a_bus_coming_home_waits_at_the_stop_line_for_a_bus_leaving() {
        let mut coming = bus(5, 0.0, -20.0, Vec3::Z, Way::In, 100.0);
        coming.entrance = 100.0;
        coming.exit_at = 200.0;
        let leaving = bus(1, 20.0, 40.0, Vec3::X, Way::Out, 60.0);
        let w = blocked(&[coming, leaving]);
        assert_eq!(w, vec![true, false]);
    }

    #[test]
    fn two_buses_at_opposite_entrances_do_not_both_go() {
        let mut coming = bus(5, 0.0, -20.0, Vec3::Z, Way::In, 100.0);
        coming.entrance = 100.0;
        coming.exit_at = 200.0;
        let leaving = bus(1, 40.0, 40.0, Vec3::Z, Way::Out, 0.0);
        let w = blocked(&[coming, leaving]);
        // The lower id goes first, the other waits.
        assert_eq!(w, vec![true, false]);
    }

    #[test]
    fn a_bus_joining_a_lane_gives_way_to_the_one_already_on_it() {
        // One drives east along the lane, one comes from its bay and would cross in front of it.
        let on_lane = bus(9, 0.0, 0.0, Vec3::X, Way::Out, 40.0);
        let joining = bus(1, 6.0, -5.0, Vec3::Z, Way::Out, 4.0);
        let w = blocked(&[on_lane, joining]);
        assert_eq!(w[0], false);
        assert_eq!(w[1], true);
    }
}
