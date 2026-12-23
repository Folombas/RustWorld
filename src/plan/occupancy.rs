//! Occupancy index used by the plan generator to keep trees and props from
//! growing through roads, buildings or each other.

use bevy::math::Rect;
use bevy::prelude::*;

#[derive(Clone, Debug)]
enum Footprint {
    Rect(Rect),
    Circle(Vec2, f32),
    Ribbon { pts: Vec<Vec2>, half_w: f32 },
}

/// Distance from point `p` to segment `a..b`.
fn dist_point_segment(p: Vec2, a: Vec2, b: Vec2) -> f32 {
    let ab = b - a;
    let len_sq = ab.length_squared();
    if len_sq < 1e-8 {
        return p.distance(a);
    }
    let t = ((p - a).dot(ab) / len_sq).clamp(0.0, 1.0);
    p.distance(a + ab * t)
}

#[derive(Default, Debug)]
pub struct Occupancy {
    shapes: Vec<Footprint>,
}

impl Occupancy {
    pub fn reserve_rect(&mut self, rect: Rect) {
        self.shapes.push(Footprint::Rect(rect));
    }

    pub fn reserve_circle(&mut self, center: Vec2, radius: f32) {
        self.shapes.push(Footprint::Circle(center, radius));
    }

    pub fn reserve_ribbon(&mut self, pts: Vec<Vec2>, half_w: f32) {
        self.shapes.push(Footprint::Ribbon { pts, half_w });
    }

    /// True if a circle of `radius` at `p` does not touch anything reserved.
    pub fn is_free(&self, p: Vec2, radius: f32) -> bool {
        self.shapes.iter().all(|s| match s {
            Footprint::Rect(r) => {
                p.x + radius <= r.min.x
                    || p.x - radius >= r.max.x
                    || p.y + radius <= r.min.y
                    || p.y - radius >= r.max.y
            }
            Footprint::Circle(c, cr) => p.distance_squared(*c) > (cr + radius) * (cr + radius),
            Footprint::Ribbon { pts, half_w } => {
                let r = half_w + radius;
                pts.windows(2)
                    .all(|w| dist_point_segment(p, w[0], w[1]) > r)
            }
        })
    }
}
