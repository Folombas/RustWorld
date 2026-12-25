//! `MeshBuilder` — a small procedural mesh toolkit.
//!
//! Any static prop (a building, a tree, a lamp post) is assembled from
//! primitives into a *single* mesh with per-vertex colours and flat or smooth
//! normals. That keeps draw calls low and lets every structure share one matte
//! vertex-coloured material.

use bevy::asset::RenderAssetUsages;
use bevy::mesh::Indices;
use bevy::prelude::*;
use bevy::render::render_resource::PrimitiveTopology;
use std::f32::consts::{PI, TAU};

use crate::util::color::{mix, vertex};

#[allow(dead_code)]
#[derive(Default)]
pub struct MeshBuilder {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    colors: Vec<[f32; 4]>,
    uvs: Vec<[f32; 2]>,
    indices: Vec<u32>,
}

#[allow(dead_code)]
impl MeshBuilder {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_empty(&self) -> bool {
        self.indices.is_empty()
    }

    pub fn vertex_count(&self) -> usize {
        self.positions.len()
    }

    #[inline]
    pub fn push_vertex(&mut self, p: Vec3, n: Vec3, c: Color, uv: Vec2) -> u32 {
        let idx = self.positions.len() as u32;
        self.positions.push([p.x, p.y, p.z]);
        self.normals.push([n.x, n.y, n.z]);
        self.colors.push(vertex(c));
        self.uvs.push([uv.x, uv.y]);
        idx
    }

    #[inline]
    pub fn push_vertex_col(&mut self, p: Vec3, n: Vec3, c: [f32; 4], uv: Vec2) -> u32 {
        let idx = self.positions.len() as u32;
        self.positions.push([p.x, p.y, p.z]);
        self.normals.push([n.x, n.y, n.z]);
        self.colors.push(c);
        self.uvs.push([uv.x, uv.y]);
        idx
    }

    #[inline]
    fn tri(&mut self, a: u32, b: u32, c: u32) {
        self.indices.extend_from_slice(&[a, b, c]);
    }

    /// Flat-shaded triangle. Vertices must be counter-clockwise when viewed from the front.
    pub fn add_triangle(&mut self, a: Vec3, b: Vec3, c: Vec3, color: Color) {
        let n = (b - a).cross(c - a).normalize_or_zero();
        let ia = self.push_vertex(a, n, color, Vec2::ZERO);
        let ib = self.push_vertex(b, n, color, Vec2::ZERO);
        let ic = self.push_vertex(c, n, color, Vec2::ZERO);
        self.tri(ia, ib, ic);
    }

    /// Flat-shaded quad (a, b, c, d in CCW order seen from the front).
    pub fn add_quad(&mut self, a: Vec3, b: Vec3, c: Vec3, d: Vec3, color: Color) {
        let n = (b - a).cross(c - a).normalize_or_zero();
        let ia = self.push_vertex(a, n, color, Vec2::ZERO);
        let ib = self.push_vertex(b, n, color, Vec2::ZERO);
        let ic = self.push_vertex(c, n, color, Vec2::ZERO);
        let id = self.push_vertex(d, n, color, Vec2::ZERO);
        self.tri(ia, ib, ic);
        self.tri(ia, ic, id);
    }

    /// Quad with explicit UVs.
    pub fn add_quad_uv(
        &mut self,
        a: Vec3,
        b: Vec3,
        c: Vec3,
        d: Vec3,
        color: Color,
        uvs: [Vec2; 4],
    ) {
        let n = (b - a).cross(c - a).normalize_or_zero();
        let ia = self.push_vertex(a, n, color, uvs[0]);
        let ib = self.push_vertex(b, n, color, uvs[1]);
        let ic = self.push_vertex(c, n, color, uvs[2]);
        let id = self.push_vertex(d, n, color, uvs[3]);
        self.tri(ia, ib, ic);
        self.tri(ia, ic, id);
    }

    /// Axis-aligned box.
    pub fn add_box(&mut self, center: Vec3, size: Vec3, color: Color) {
        let h = size * 0.5;
        let (x0, x1) = (center.x - h.x, center.x + h.x);
        let (y0, y1) = (center.y - h.y, center.y + h.y);
        let (z0, z1) = (center.z - h.z, center.z + h.z);
        let p = |x: f32, y: f32, z: f32| Vec3::new(x, y, z);
        // +X, -X
        self.add_quad(
            p(x1, y0, z1),
            p(x1, y0, z0),
            p(x1, y1, z0),
            p(x1, y1, z1),
            color,
        );
        self.add_quad(
            p(x0, y0, z0),
            p(x0, y0, z1),
            p(x0, y1, z1),
            p(x0, y1, z0),
            color,
        );
        // +Y, -Y
        self.add_quad(
            p(x0, y1, z1),
            p(x1, y1, z1),
            p(x1, y1, z0),
            p(x0, y1, z0),
            color,
        );
        self.add_quad(
            p(x0, y0, z0),
            p(x1, y0, z0),
            p(x1, y0, z1),
            p(x0, y0, z1),
            color,
        );
        // +Z, -Z
        self.add_quad(
            p(x0, y0, z1),
            p(x1, y0, z1),
            p(x1, y1, z1),
            p(x0, y1, z1),
            color,
        );
        self.add_quad(
            p(x1, y0, z0),
            p(x0, y0, z0),
            p(x0, y1, z0),
            p(x1, y1, z0),
            color,
        );
    }

    /// Box defined by XZ rectangle and vertical extent.
    #[allow(clippy::too_many_arguments)]
    pub fn add_box_rect(
        &mut self,
        min_x: f32,
        min_z: f32,
        max_x: f32,
        max_z: f32,
        y0: f32,
        y1: f32,
        color: Color,
    ) {
        self.add_box(
            Vec3::new(
                (min_x + max_x) * 0.5,
                (y0 + y1) * 0.5,
                (min_z + max_z) * 0.5,
            ),
            Vec3::new(max_x - min_x, y1 - y0, max_z - min_z),
            color,
        );
    }

    /// Box rotated around Y by `yaw`.
    pub fn add_box_rot(&mut self, center: Vec3, size: Vec3, yaw: f32, color: Color) {
        let h = size * 0.5;
        let rot = Quat::from_rotation_y(yaw);
        let p = |x: f32, y: f32, z: f32| center + rot * Vec3::new(x, y, z);
        let (x0, x1) = (-h.x, h.x);
        let (y0, y1) = (-h.y, h.y);
        let (z0, z1) = (-h.z, h.z);
        self.add_quad(
            p(x1, y0, z1),
            p(x1, y0, z0),
            p(x1, y1, z0),
            p(x1, y1, z1),
            color,
        );
        self.add_quad(
            p(x0, y0, z0),
            p(x0, y0, z1),
            p(x0, y1, z1),
            p(x0, y1, z0),
            color,
        );
        self.add_quad(
            p(x0, y1, z1),
            p(x1, y1, z1),
            p(x1, y1, z0),
            p(x0, y1, z0),
            color,
        );
        self.add_quad(
            p(x0, y0, z0),
            p(x1, y0, z0),
            p(x1, y0, z1),
            p(x0, y0, z1),
            color,
        );
        self.add_quad(
            p(x0, y0, z1),
            p(x1, y0, z1),
            p(x1, y1, z1),
            p(x0, y1, z1),
            color,
        );
        self.add_quad(
            p(x1, y0, z0),
            p(x0, y0, z0),
            p(x0, y1, z0),
            p(x1, y1, z0),
            color,
        );
    }

    /// Smooth-shaded vertical cylinder / frustum standing on `base`.
    #[allow(clippy::too_many_arguments)]
    pub fn add_frustum(
        &mut self,
        base: Vec3,
        r_bottom: f32,
        r_top: f32,
        height: f32,
        segments: u32,
        color: Color,
        cap_top: bool,
    ) {
        let seg = segments.max(3);
        let mut ring_idx: Vec<(u32, u32)> = Vec::with_capacity(seg as usize + 1);
        for i in 0..=seg {
            let a = i as f32 / seg as f32 * TAU;
            let (s, c) = a.sin_cos();
            let n = Vec3::new(c, 0.0, s);
            let pb = base + Vec3::new(c * r_bottom, 0.0, s * r_bottom);
            let pt = base + Vec3::new(c * r_top, height, s * r_top);
            let ib = self.push_vertex(pb, n, color, Vec2::new(i as f32 / seg as f32, 0.0));
            let it = self.push_vertex(pt, n, color, Vec2::new(i as f32 / seg as f32, 1.0));
            ring_idx.push((ib, it));
        }
        for i in 0..seg as usize {
            let (b0, t0) = ring_idx[i];
            let (b1, t1) = ring_idx[i + 1];
            // outward winding: bottom_i, top_i, top_{i+1}, bottom_{i+1}
            if r_top > 1e-4 {
                self.tri(b0, t0, t1);
                self.tri(b0, t1, b1);
            } else {
                // cone: bottom_i, apex, bottom_{i+1} (apex duplicated has smooth normal, fine)
                self.tri(b0, t0, b1);
            }
        }
        if cap_top && r_top > 1e-4 {
            let mut center_idx = None;
            for i in 0..seg {
                let a0 = i as f32 / seg as f32 * TAU;
                let a1 = (i + 1) as f32 / seg as f32 * TAU;
                let p0 = base + Vec3::new(a0.cos() * r_top, height, a0.sin() * r_top);
                let p1 = base + Vec3::new(a1.cos() * r_top, height, a1.sin() * r_top);
                let ic = *center_idx.get_or_insert_with(|| {
                    self.push_vertex(
                        base + Vec3::new(0.0, height, 0.0),
                        Vec3::Y,
                        color,
                        Vec2::splat(0.5),
                    )
                });
                let i0 = self.push_vertex(p0, Vec3::Y, color, Vec2::ZERO);
                let i1 = self.push_vertex(p1, Vec3::Y, color, Vec2::ZERO);
                self.tri(ic, i1, i0);
            }
        }
    }

    pub fn add_cylinder(
        &mut self,
        base: Vec3,
        radius: f32,
        height: f32,
        segments: u32,
        color: Color,
    ) {
        self.add_frustum(base, radius, radius, height, segments, color, true);
    }

    /// Flat disc facing up (or down).
    pub fn add_disc(
        &mut self,
        center: Vec3,
        radius: f32,
        segments: u32,
        color: Color,
        face_up: bool,
    ) {
        self.add_ring(center, 0.0, radius, segments, color, face_up);
    }

    /// Flat ring (annulus) at `center.y`; `r_inner == 0` gives a disc.
    pub fn add_ring(
        &mut self,
        center: Vec3,
        r_inner: f32,
        r_outer: f32,
        segments: u32,
        color: Color,
        face_up: bool,
    ) {
        let seg = segments.max(3);
        let n = if face_up { Vec3::Y } else { Vec3::NEG_Y };
        let mut inner = Vec::with_capacity(seg as usize + 1);
        let mut outer = Vec::with_capacity(seg as usize + 1);
        for i in 0..=seg {
            let a = i as f32 / seg as f32 * TAU;
            let (s, c) = a.sin_cos();
            inner.push(self.push_vertex(
                center + Vec3::new(c * r_inner, 0.0, s * r_inner),
                n,
                color,
                Vec2::new(c, s),
            ));
            outer.push(self.push_vertex(
                center + Vec3::new(c * r_outer, 0.0, s * r_outer),
                n,
                color,
                Vec2::new(c, s),
            ));
        }
        for i in 0..seg as usize {
            let (i0, i1, o0, o1) = (inner[i], inner[i + 1], outer[i], outer[i + 1]);
            if face_up {
                self.tri(i0, i1, o1);
                if r_inner > 1e-4 {
                    self.tri(i0, o1, o0);
                }
            } else {
                self.tri(i0, o1, i1);
                if r_inner > 1e-4 {
                    self.tri(i0, o0, o1);
                }
            }
        }
    }

    /// Smooth dome (upper hemisphere / cap) standing on `center` (its equator
    /// plane). Radius `radius`, vertical height `height`.
    #[allow(clippy::too_many_arguments)]
    pub fn add_dome(
        &mut self,
        center: Vec3,
        radius: f32,
        height: f32,
        lon: u32,
        lat: u32,
        color_bottom: Color,
        color_top: Color,
    ) {
        let cols = lon.max(4);
        let rows = lat.max(2);
        let mut grid = Vec::with_capacity(((rows + 1) * (cols + 1)) as usize);
        for i in 0..=rows {
            let phi = std::f32::consts::FRAC_PI_2 * i as f32 / rows as f32;
            let (sp, cp) = phi.sin_cos();
            for j in 0..=cols {
                let th = TAU * j as f32 / cols as f32;
                let (st, ct) = th.sin_cos();
                let p = center + Vec3::new(cp * ct * radius, sp * height, cp * st * radius);
                let n = Vec3::new(cp * ct, sp * (radius / height).max(0.3), cp * st)
                    .normalize_or_zero();
                let c = mix(color_bottom, color_top, i as f32 / rows as f32);
                grid.push(self.push_vertex(
                    p,
                    n,
                    c,
                    Vec2::new(j as f32 / cols as f32, i as f32 / rows as f32),
                ));
            }
        }
        let stride = cols + 1;
        for i in 0..rows {
            for j in 0..cols {
                let a = grid[(i * stride + j) as usize];
                let b = grid[((i + 1) * stride + j) as usize];
                let c = grid[((i + 1) * stride + j + 1) as usize];
                let d = grid[(i * stride + j + 1) as usize];
                // Rows go up the dome, columns around it: this winding faces outward.
                self.tri(a, b, c);
                self.tri(a, c, d);
            }
        }
    }

    /// Smooth shaded horizontal fan (for plazas): counter-clockwise triangle fan.
    #[allow(clippy::too_many_arguments)]
    pub fn add_arc(
        &mut self,
        center: Vec3,
        r_inner: f32,
        r_outer: f32,
        a0: f32,
        a1: f32,
        segments: u32,
        color: Color,
    ) {
        let seg = segments.max(1);
        for i in 0..seg {
            let t0 = i as f32 / seg as f32;
            let t1 = (i + 1) as f32 / seg as f32;
            let b0 = a0 + (a1 - a0) * t0;
            let b1 = a0 + (a1 - a0) * t1;
            let (s0, c0) = b0.sin_cos();
            let (s1, c1) = b1.sin_cos();
            let p = |r: f32, s: f32, c: f32| center + Vec3::new(c * r, 0.0, s * r);
            self.add_quad(
                p(r_inner, s0, c0),
                p(r_inner, s1, c1),
                p(r_outer, s1, c1),
                p(r_outer, s0, c0),
                color,
            );
        }
    }

    /// Flat ribbon following a polyline (mitred corners), facing up.
    /// With `uv_scale = Some(s)` UVs are planar (world XZ / s), otherwise zero.
    pub fn add_ribbon(
        &mut self,
        pts: &[Vec2],
        width: f32,
        y: f32,
        color: Color,
        uv_scale: Option<f32>,
    ) {
        if pts.len() < 2 {
            return;
        }
        let half = width * 0.5;
        let mut left: Vec<Vec2> = Vec::with_capacity(pts.len());
        let mut right: Vec<Vec2> = Vec::with_capacity(pts.len());
        for i in 0..pts.len() {
            let t_prev = if i > 0 {
                (pts[i] - pts[i - 1]).normalize_or_zero()
            } else {
                Vec2::ZERO
            };
            let t_next = if i + 1 < pts.len() {
                (pts[i + 1] - pts[i]).normalize_or_zero()
            } else {
                Vec2::ZERO
            };
            let mut t = t_prev + t_next;
            if t.length_squared() < 1e-6 {
                t = if t_next != Vec2::ZERO { t_next } else { t_prev };
            }
            let t = t.normalize_or_zero();
            let n = Vec2::new(-t.y, t.x);
            // Miter scale so the ribbon keeps its width at corners.
            let denom = if t_prev != Vec2::ZERO {
                t_prev.dot(t).abs().max(0.4)
            } else {
                1.0
            };
            let off = n * (half / denom);
            left.push(pts[i] - off);
            right.push(pts[i] + off);
        }
        let n = Vec3::Y;
        let mut acc_idx: Option<u32> = None;
        for i in 0..pts.len() - 1 {
            let l0 = Vec2::new(left[i].x, left[i].y);
            let l1 = Vec2::new(left[i + 1].x, left[i + 1].y);
            let r0 = Vec2::new(right[i].x, right[i].y);
            let r1 = Vec2::new(right[i + 1].x, right[i + 1].y);
            let uv = |p: Vec2| match uv_scale {
                Some(s) => Vec2::new(p.x / s, p.y / s),
                None => Vec2::ZERO,
            };
            let a = self.push_vertex(Vec3::new(r0.x, y, r0.y), n, color, uv(r0));
            let b = self.push_vertex(Vec3::new(r1.x, y, r1.y), n, color, uv(r1));
            let c = self.push_vertex(Vec3::new(l1.x, y, l1.y), n, color, uv(l1));
            let d = self.push_vertex(Vec3::new(l0.x, y, l0.y), n, color, uv(l0));
            let _ = &mut acc_idx;
            self.tri(a, b, c);
            self.tri(a, c, d);
        }
    }

    /// Flat strip between two explicit edge polylines of equal length. Unlike
    /// [`Self::add_ribbon`] this does not estimate edge normals from the centre
    /// line, so it stays fold-free even when the strip is very wide compared to
    /// the curvature radius of the guiding curve.
    pub fn add_strip_uv(
        &mut self,
        a: &[Vec2],
        b: &[Vec2],
        y: f32,
        color: Color,
        uv_scale: Option<f32>,
    ) {
        if a.len() < 2 || a.len() != b.len() {
            return;
        }
        let n = Vec3::Y;
        let uv = |p: Vec2| match uv_scale {
            Some(s) => Vec2::new(p.x / s, p.y / s),
            None => Vec2::ZERO,
        };
        for i in 0..a.len() - 1 {
            let a0 = a[i];
            let a1 = a[i + 1];
            let b0 = b[i];
            let b1 = b[i + 1];
            // Make sure the triangles face up no matter which edge is which.
            // y-component of cross(a1 - a0, b1 - a0) in the XZ plane.
            let up = (a1.y - a0.y) * (b1.x - a0.x) - (a1.x - a0.x) * (b1.y - a0.y);
            let p = |q: Vec2| Vec3::new(q.x, y, q.y);
            let ia0 = self.push_vertex(p(a0), n, color, uv(a0));
            let ia1 = self.push_vertex(p(a1), n, color, uv(a1));
            let ib1 = self.push_vertex(p(b1), n, color, uv(b1));
            let ib0 = self.push_vertex(p(b0), n, color, uv(b0));
            if up >= 0.0 {
                self.tri(ia0, ia1, ib1);
                self.tri(ia0, ib1, ib0);
            } else {
                self.tri(ia0, ib1, ia1);
                self.tri(ia0, ib0, ib1);
            }
        }
    }

    /// Organic blob (tree crown / bush): a UV sphere displaced by smooth noise
    /// with a vertical colour gradient and smooth normals.
    #[allow(clippy::too_many_arguments)]
    pub fn add_blob(
        &mut self,
        center: Vec3,
        radii: Vec3,
        seed: u32,
        color_bottom: Color,
        color_top: Color,
        lat: u32,
        lon: u32,
        roughness: f32,
    ) {
        let rows = lat.max(3);
        let cols = lon.max(4);
        let s = seed as f32;
        let mut grid: Vec<u32> = Vec::with_capacity(((rows + 1) * (cols + 1)) as usize);
        for i in 0..=rows {
            let lat_ang = -std::f32::consts::FRAC_PI_2 + PI * i as f32 / rows as f32;
            let (sl, cl) = lat_ang.sin_cos();
            for j in 0..=cols {
                let lon_ang = TAU * j as f32 / cols as f32;
                let (so, co) = lon_ang.sin_cos();
                let dir = Vec3::new(cl * co, sl, cl * so);
                // Smooth pseudo-noise from a handful of sine waves.
                let n = (dir.x * 3.1 + s * 0.37).sin()
                    * (dir.y * 2.7 + s * 0.71).sin()
                    * (dir.z * 3.3 + s * 0.13).sin()
                    + 0.5
                        * (dir.x * 5.3 - s * 0.19).sin()
                        * (dir.z * 4.7 + dir.y * 2.1 + s * 0.53).sin();
                let bump = 1.0 + roughness * n;
                let p =
                    center + Vec3::new(dir.x * radii.x, dir.y * radii.y, dir.z * radii.z) * bump;
                // Ellipsoid-ish smooth normal, slightly tilted by bump direction.
                let nrm = Vec3::new(dir.x / radii.x, dir.y / radii.y, dir.z / radii.z)
                    .normalize_or_zero();
                let t = (dir.y * 0.5 + 0.5).clamp(0.0, 1.0);
                let col = mix(color_bottom, color_top, t.powf(0.85));
                let idx = self.push_vertex(
                    p,
                    nrm,
                    col,
                    Vec2::new(j as f32 / cols as f32, i as f32 / rows as f32),
                );
                grid.push(idx);
            }
        }
        let stride = cols + 1;
        for i in 0..rows {
            for j in 0..cols {
                let a = grid[(i * stride + j) as usize];
                let b = grid[((i + 1) * stride + j) as usize];
                let c = grid[((i + 1) * stride + j + 1) as usize];
                let d = grid[(i * stride + j + 1) as usize];
                self.tri(a, b, c);
                self.tri(a, c, d);
            }
        }
    }

    /// Pitched gable roof with ridge along local X and real thickness.
    /// `center` is the middle of the roof base (top of the walls).
    #[allow(clippy::too_many_arguments)]
    pub fn add_gable_roof(
        &mut self,
        center: Vec3,
        width: f32,
        depth: f32,
        height: f32,
        overhang: f32,
        thickness: f32,
        roof_color: Color,
        gable_color: Color,
    ) {
        self.add_gable_roof_rot(
            center,
            width,
            depth,
            height,
            overhang,
            thickness,
            roof_color,
            gable_color,
            0.0,
        );
    }

    /// Same as [`Self::add_gable_roof`], but the ridge is rotated by `yaw`
    /// around Y. `yaw = FRAC_PI_2` makes the ridge run along Z, so the gable
    /// triangle faces the front (+Z).
    #[allow(clippy::too_many_arguments)]
    pub fn add_gable_roof_rot(
        &mut self,
        center: Vec3,
        width: f32,
        depth: f32,
        height: f32,
        overhang: f32,
        thickness: f32,
        roof_color: Color,
        gable_color: Color,
        yaw: f32,
    ) {
        let rot = Quat::from_rotation_y(yaw);
        let hw = width * 0.5;
        let hd = depth * 0.5;
        let xe = hw + overhang;
        let ze = hd + overhang;
        let y0 = 0.0;
        let yr = height;
        let t = thickness;
        let p = |x: f32, y: f32, z: f32| center + rot * Vec3::new(x, y, z);

        // South (+Z) top slope.
        self.add_quad(
            p(-xe, y0, ze),
            p(xe, y0, ze),
            p(xe, yr, 0.0),
            p(-xe, yr, 0.0),
            roof_color,
        );
        // North (-Z) top slope.
        self.add_quad(
            p(xe, y0, -ze),
            p(-xe, y0, -ze),
            p(-xe, yr, 0.0),
            p(xe, yr, 0.0),
            roof_color,
        );
        // Undersides (shifted down by thickness).
        self.add_quad(
            p(xe, y0 - t, ze),
            p(-xe, y0 - t, ze),
            p(-xe, yr - t, 0.0),
            p(xe, yr - t, 0.0),
            roof_color,
        );
        self.add_quad(
            p(-xe, y0 - t, -ze),
            p(xe, y0 - t, -ze),
            p(xe, yr - t, 0.0),
            p(-xe, yr - t, 0.0),
            roof_color,
        );
        // Eave fascia (long edges).
        self.add_quad(
            p(xe, y0 - t, ze),
            p(xe, y0, ze),
            p(-xe, y0, ze),
            p(-xe, y0 - t, ze),
            roof_color,
        );
        self.add_quad(
            p(-xe, y0 - t, -ze),
            p(-xe, y0, -ze),
            p(xe, y0, -ze),
            p(xe, y0 - t, -ze),
            roof_color,
        );
        // Gable end fascias at x = ±xe (sloped strips).
        self.add_quad(
            p(xe, y0 - t, ze),
            p(xe, y0 - t, -ze),
            p(xe, yr, 0.0),
            p(xe, yr - t, 0.0),
            roof_color,
        );
        self.add_quad(
            p(-xe, y0 - t, -ze),
            p(-xe, y0 - t, ze),
            p(-xe, yr, 0.0),
            p(-xe, yr - t, 0.0),
            roof_color,
        );
        // Gable triangles on the wall planes (x = ±hw).
        self.add_triangle(p(hw, y0, hd), p(hw, y0, -hd), p(hw, yr, 0.0), gable_color);
        self.add_triangle(
            p(-hw, y0, -hd),
            p(-hw, y0, hd),
            p(-hw, yr, 0.0),
            gable_color,
        );
    }

    /// Flat-shaded octahedron (8 triangles) — used for tiny flowers and fruit.
    pub fn add_octahedron(&mut self, center: Vec3, rx: f32, ry: f32, color: Color) {
        let top = center + Vec3::new(0.0, ry, 0.0);
        let bot = center + Vec3::new(0.0, -ry, 0.0);
        let ring = [
            center + Vec3::new(rx, 0.0, 0.0),
            center + Vec3::new(0.0, 0.0, rx),
            center + Vec3::new(-rx, 0.0, 0.0),
            center + Vec3::new(0.0, 0.0, -rx),
        ];
        for i in 0..4 {
            let a = ring[i];
            let b = ring[(i + 1) % 4];
            self.add_triangle(a, top, b, color);
            self.add_triangle(b, bot, a, color);
        }
    }

    /// Append another builder's geometry transformed by `mat` (used to merge
    /// tree variants into spatial chunk meshes).
    pub fn append_transformed(&mut self, other: &MeshBuilder, mat: Mat4) {
        let base = self.positions.len() as u32;
        let nmat = Mat3::from_mat4(mat);
        for i in 0..other.positions.len() {
            let p = mat.transform_point3(Vec3::from_array(other.positions[i]));
            let n = (nmat * Vec3::from_array(other.normals[i])).normalize_or_zero();
            self.positions.push([p.x, p.y, p.z]);
            self.normals.push([n.x, n.y, n.z]);
            self.colors.push(other.colors[i]);
            self.uvs.push(other.uvs[i]);
        }
        self.indices.extend(other.indices.iter().map(|i| i + base));
    }

    /// Hip roof: four slopes with a ridge along local X.
    #[allow(clippy::too_many_arguments)]
    pub fn add_hip_roof(
        &mut self,
        center: Vec3,
        width: f32,
        depth: f32,
        height: f32,
        overhang: f32,
        color: Color,
    ) {
        let xe = width * 0.5 + overhang;
        let ze = depth * 0.5 + overhang;
        let y0 = center.y;
        let yr = y0 + height;
        let rl = ((width - depth) * 0.5).max(0.0);
        // `y` is an absolute height: `y0` (the base) is `center.y`.
        let p = |x: f32, y: f32, z: f32| Vec3::new(center.x + x, y, center.z + z);
        // South & north slopes.
        self.add_quad(
            p(-xe, y0, ze),
            p(xe, y0, ze),
            p(rl, yr, 0.0),
            p(-rl, yr, 0.0),
            color,
        );
        self.add_quad(
            p(xe, y0, -ze),
            p(-xe, y0, -ze),
            p(-rl, yr, 0.0),
            p(rl, yr, 0.0),
            color,
        );
        // East & west hips (triangles; degenerate when rl == 0 is fine as a quad? use triangles).
        self.add_triangle(p(xe, y0, ze), p(xe, y0, -ze), p(rl, yr, 0.0), color);
        self.add_triangle(p(-xe, y0, -ze), p(-xe, y0, ze), p(-rl, yr, 0.0), color);
    }

    /// Square/rectangular pyramid (flat-sided spire) centred on `center`.
    pub fn add_pyramid(
        &mut self,
        center: Vec3,
        size_x: f32,
        size_z: f32,
        height: f32,
        color: Color,
    ) {
        self.add_hip_roof(center, size_x, size_z, height, 0.0, color);
    }

    /// Transform all geometry added since `start_vertex`/`start_index` marks?
    /// (Not needed: callers build in local space and pass a Transform to the entity.)
    pub fn build(self) -> Mesh {
        let mut mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        );
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, self.positions);
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals);
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, self.colors);
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, self.uvs);
        mesh.insert_indices(Indices::U32(self.indices));
        mesh
    }
}

/// Helper: yaw rotating local +X to the world direction `(dx, dz)`.
pub fn yaw_local_x(dx: f32, dz: f32) -> f32 {
    (-dz).atan2(dx)
}
