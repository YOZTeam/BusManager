//! Where staff can walk in the depot: a grid of free and blocked ground, and path finding on it,
//! so people walk around rooms and parked buses instead of through them.

use bevy::prelude::*;
use std::{cmp::Ordering, collections::BinaryHeap};

/// Side of a grid square in metres.
pub const SQUARE: f32 = 1.0;

/// An upright box on the ground that people cannot enter.
#[derive(Clone, Copy, Debug)]
pub struct Block {
    pub centre: Vec2,
    pub half: Vec2,
}

#[derive(Clone, Debug)]
pub struct Grid {
    x0: f32,
    z0: f32,
    w: usize,
    h: usize,
    blocked: Vec<bool>,
}

#[derive(Clone, Copy, PartialEq)]
struct Node {
    f: f32,
    i: usize,
}

impl Eq for Node {}
impl Ord for Node {
    fn cmp(&self, o: &Self) -> Ordering {
        o.f.total_cmp(&self.f)
    }
}
impl PartialOrd for Node {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}

impl Grid {
    /// A grid over the rectangle `min..max` with the given boxes blocked (each grown by `margin`).
    pub fn new(min: Vec2, max: Vec2, blocks: &[Block], margin: f32) -> Grid {
        let w = (((max.x - min.x) / SQUARE).ceil() as usize).max(1);
        let h = (((max.y - min.y) / SQUARE).ceil() as usize).max(1);
        let mut g = Grid {
            x0: min.x,
            z0: min.y,
            w,
            h,
            blocked: vec![false; w * h],
        };
        for b in blocks {
            let lo = b.centre - b.half - Vec2::splat(margin);
            let hi = b.centre + b.half + Vec2::splat(margin);
            let (cx0, cz0) = g.cell_of(lo);
            let (cx1, cz1) = g.cell_of(hi);
            for cz in cz0..=cz1 {
                for cx in cx0..=cx1 {
                    // A square is blocked when its centre lies inside the grown box.
                    let c = g.centre_of(cx, cz);
                    if c.x > lo.x && c.x < hi.x && c.y > lo.y && c.y < hi.y {
                        let i = cz * g.w + cx;
                        g.blocked[i] = true;
                    }
                }
            }
        }
        g
    }

    fn cell_of(&self, p: Vec2) -> (usize, usize) {
        let cx = ((p.x - self.x0) / SQUARE)
            .floor()
            .clamp(0.0, (self.w - 1) as f32) as usize;
        let cz = ((p.y - self.z0) / SQUARE)
            .floor()
            .clamp(0.0, (self.h - 1) as f32) as usize;
        (cx, cz)
    }

    fn centre_of(&self, cx: usize, cz: usize) -> Vec2 {
        Vec2::new(
            self.x0 + (cx as f32 + 0.5) * SQUARE,
            self.z0 + (cz as f32 + 0.5) * SQUARE,
        )
    }

    pub fn contains(&self, p: Vec2) -> bool {
        p.x >= self.x0
            && p.y >= self.z0
            && p.x < self.x0 + self.w as f32 * SQUARE
            && p.y < self.z0 + self.h as f32 * SQUARE
    }

    pub fn is_blocked(&self, p: Vec2) -> bool {
        if !self.contains(p) {
            return false;
        }
        let (cx, cz) = self.cell_of(p);
        self.blocked[cz * self.w + cx]
    }

    /// The closest free square centre to `p` (`p` itself when it is free).
    pub fn nearest_free(&self, p: Vec2) -> Vec2 {
        if !self.is_blocked(p) {
            return p;
        }
        let (cx, cz) = self.cell_of(p);
        let mut best: Option<(f32, Vec2)> = None;
        for r in 1..=40i32 {
            for dz in -r..=r {
                for dx in -r..=r {
                    if dx.abs() != r && dz.abs() != r {
                        continue;
                    }
                    let (x, z) = (cx as i32 + dx, cz as i32 + dz);
                    if x < 0 || z < 0 || x >= self.w as i32 || z >= self.h as i32 {
                        continue;
                    }
                    if self.blocked[z as usize * self.w + x as usize] {
                        continue;
                    }
                    let c = self.centre_of(x as usize, z as usize);
                    let d = c.distance(p);
                    if best.is_none_or(|(bd, _)| d < bd) {
                        best = Some((d, c));
                    }
                }
            }
            if best.is_some() {
                break;
            }
        }
        best.map_or(p, |b| b.1)
    }

    /// Whether the straight line between two points crosses only free squares.
    pub fn clear_line(&self, a: Vec2, b: Vec2) -> bool {
        let d = b - a;
        let steps = (d.length() / (SQUARE * 0.4)).ceil().max(1.0) as i32;
        (0..=steps).all(|k| !self.is_blocked(a + d * (k as f32 / steps as f32)))
    }

    /// A walkable route from `from` to `to` (points to walk to, ending at `to`). When the target
    /// is blocked the route ends at the nearest free spot; `None` when there is no way.
    pub fn route(&self, from: Vec2, to: Vec2) -> Option<Vec<Vec2>> {
        let from = self.nearest_free(from);
        let goal = self.nearest_free(to);
        if self.clear_line(from, goal) {
            return Some(vec![goal]);
        }
        let (sx, sz) = self.cell_of(from);
        let (gx, gz) = self.cell_of(goal);
        let (start, end) = (sz * self.w + sx, gz * self.w + gx);
        let mut cost = vec![f32::INFINITY; self.w * self.h];
        let mut came = vec![usize::MAX; self.w * self.h];
        let mut open = BinaryHeap::new();
        cost[start] = 0.0;
        open.push(Node { f: 0.0, i: start });
        let heuristic = |i: usize| {
            let (x, z) = ((i % self.w) as f32, (i / self.w) as f32);
            ((x - gx as f32).powi(2) + (z - gz as f32).powi(2)).sqrt()
        };
        while let Some(Node { i, .. }) = open.pop() {
            if i == end {
                break;
            }
            let (x, z) = ((i % self.w) as i32, (i / self.w) as i32);
            for dz in -1..=1i32 {
                for dx in -1..=1i32 {
                    if dx == 0 && dz == 0 {
                        continue;
                    }
                    let (nx, nz) = (x + dx, z + dz);
                    if nx < 0 || nz < 0 || nx >= self.w as i32 || nz >= self.h as i32 {
                        continue;
                    }
                    let n = nz as usize * self.w + nx as usize;
                    if self.blocked[n] {
                        continue;
                    }
                    // No cutting corners of blocked squares.
                    if dx != 0
                        && dz != 0
                        && (self.blocked[z as usize * self.w + nx as usize]
                            || self.blocked[nz as usize * self.w + x as usize])
                    {
                        continue;
                    }
                    let step = if dx != 0 && dz != 0 { 1.414 } else { 1.0 };
                    let c = cost[i] + step;
                    if c < cost[n] {
                        cost[n] = c;
                        came[n] = i;
                        open.push(Node {
                            f: c + heuristic(n),
                            i: n,
                        });
                    }
                }
            }
        }
        if came[end] == usize::MAX && start != end {
            return None;
        }
        let mut cells = vec![end];
        let mut at = end;
        while at != start {
            at = came[at];
            cells.push(at);
        }
        cells.reverse();
        let pts: Vec<Vec2> = cells
            .iter()
            .map(|c| self.centre_of(c % self.w, c / self.w))
            .collect();
        // Cut the route down to the corners that matter.
        let mut out = Vec::new();
        let mut anchor = from;
        let mut k = 0;
        while k < pts.len() {
            let mut far = k;
            for j in (k..pts.len()).rev() {
                if self.clear_line(anchor, pts[j]) {
                    far = j;
                    break;
                }
            }
            out.push(pts[far]);
            anchor = pts[far];
            k = far + 1;
        }
        if let Some(last) = out.last_mut() {
            *last = goal;
        }
        Some(out)
    }
}

/// Pushes people apart who stand closer than `radius` (returns the movement for each).
pub fn separation(positions: &[Vec2], radius: f32) -> Vec<Vec2> {
    let mut push = vec![Vec2::ZERO; positions.len()];
    for i in 0..positions.len() {
        for j in (i + 1)..positions.len() {
            let d = positions[i] - positions[j];
            let l = d.length();
            if l < radius {
                let dir = if l < 1e-4 {
                    Vec2::new(((i * 7 + j) % 5) as f32 - 2.0, 1.0).normalize()
                } else {
                    d / l
                };
                let amount = (radius - l) * 0.5;
                push[i] += dir * amount;
                push[j] -= dir * amount;
            }
        }
    }
    push
}

/// Whether a person at `p` is in the way of a bus: its outline (a segment `a..b` with a half width
/// `half`) comes within `margin` of the person.
pub fn near_bus(p: Vec2, a: Vec2, b: Vec2, half: f32, margin: f32) -> bool {
    let d = b - a;
    let l = d.length_squared();
    let t = if l < 1e-6 {
        0.0
    } else {
        ((p - a).dot(d) / l).clamp(0.0, 1.0)
    };
    p.distance(a + d * t) < half + margin
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wall() -> Grid {
        // A wall across the middle with a gap at the far end.
        Grid::new(
            Vec2::new(0.0, 0.0),
            Vec2::new(30.0, 30.0),
            &[Block {
                centre: Vec2::new(15.0, 12.0),
                half: Vec2::new(12.0, 1.0),
            }],
            0.0,
        )
    }

    #[test]
    fn a_free_line_is_walked_straight() {
        let g = wall();
        let r = g.route(Vec2::new(2.0, 2.0), Vec2::new(28.0, 2.0)).unwrap();
        assert_eq!(r, vec![Vec2::new(28.0, 2.0)]);
    }

    #[test]
    fn the_route_goes_around_a_wall() {
        let g = wall();
        let from = Vec2::new(5.0, 5.0);
        let to = Vec2::new(5.0, 20.0);
        let r = g.route(from, to).unwrap();
        assert!(r.len() >= 2);
        let mut at = from;
        for p in &r {
            assert!(g.clear_line(at, *p), "{at:?} -> {p:?} crosses the wall");
            at = *p;
        }
        assert!(at.distance(to) < 1.0);
    }

    #[test]
    fn a_target_inside_a_block_ends_beside_it() {
        let g = wall();
        let r = g.route(Vec2::new(5.0, 5.0), Vec2::new(15.0, 12.0)).unwrap();
        let end = *r.last().unwrap();
        assert!(!g.is_blocked(end));
        assert!(end.distance(Vec2::new(15.0, 12.0)) < 3.0);
    }

    #[test]
    fn a_closed_pocket_has_no_route() {
        let ring = [
            Block {
                centre: Vec2::new(15.0, 15.0),
                half: Vec2::new(6.0, 0.6),
            },
            Block {
                centre: Vec2::new(15.0, 5.0),
                half: Vec2::new(6.0, 0.6),
            },
            Block {
                centre: Vec2::new(9.0, 10.0),
                half: Vec2::new(0.6, 6.0),
            },
            Block {
                centre: Vec2::new(21.0, 10.0),
                half: Vec2::new(0.6, 6.0),
            },
        ];
        let g = Grid::new(Vec2::ZERO, Vec2::new(30.0, 30.0), &ring, 0.0);
        assert!(g
            .route(Vec2::new(15.0, 10.0), Vec2::new(27.0, 27.0))
            .is_none());
    }

    #[test]
    fn people_standing_together_are_pushed_apart() {
        let p = [Vec2::new(0.0, 0.0), Vec2::new(0.2, 0.0)];
        let push = separation(&p, 0.6);
        assert!(push[0].x < 0.0 && push[1].x > 0.0);
        let far = separation(&[Vec2::ZERO, Vec2::new(3.0, 0.0)], 0.6);
        assert_eq!(far, vec![Vec2::ZERO, Vec2::ZERO]);
    }

    #[test]
    fn a_bus_outline_is_detected() {
        let (a, b) = (Vec2::new(0.0, -5.0), Vec2::new(0.0, 5.0));
        assert!(near_bus(Vec2::new(1.5, 0.0), a, b, 1.3, 0.8));
        assert!(!near_bus(Vec2::new(4.0, 0.0), a, b, 1.3, 0.8));
        assert!(near_bus(Vec2::new(0.0, 7.0), a, b, 1.3, 0.8));
    }
}
