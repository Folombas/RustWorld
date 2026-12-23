//! Ground plane (grass), formal lawn parterres and garden beds' bases.

use bevy::math::Rect;
use bevy::prelude::*;

use crate::city::materials::CityMaterials;
use crate::city::mesh_builder::MeshBuilder;
use crate::config::*;
use crate::plan::{river_offset_point, CityPlan};
use crate::util::color::{hex, palette::*};

pub fn spawn_terrain(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mats: Res<CityMaterials>,
    plan: Res<CityPlan>,
) {
    // ---- Grass ground ---------------------------------------------------------
    // The riverside strip is built from two explicit edge curves (no folding
    // along the meandering river); the far land is two straight ribbons. The
    // river channel between the strips stays open for water and quays.
    const NEAR_STRIP: f32 = 84.0;
    for side in [-1.0f32, 1.0f32] {
        let mut inner = Vec::new();
        let mut outer = Vec::new();
        let mut x = -GROUND_HALF_X;
        while x <= GROUND_HALF_X + 0.001 {
            inner.push(river_offset_point(x, side * (RIVER_HALF_WIDTH + 0.75)));
            outer.push(river_offset_point(x, side * (RIVER_HALF_WIDTH + NEAR_STRIP)));
            x += 4.0;
        }
        let mut b = MeshBuilder::new();
        b.add_strip_uv(&inner, &outer, 0.0, Color::WHITE, Some(9.0));
        let mesh = meshes.add(b.build());
        commands.spawn((
            Name::new("GrassGround"),
            Mesh3d(mesh),
            MeshMaterial3d(mats.grass.clone()),
        ));
    }
    {
        // Far land: north and south of the riverside strips, slightly lower to
        // avoid z-fighting where the two meshes overlap.
        let mut far = MeshBuilder::new();
        let far_y = -0.12;
        let z_far = GROUND_HALF_Z + 20.0;
        let z_near = NEAR_STRIP + 4.0;
        let (z0, z1) = (-z_far, -z_near);
        let (zc, w) = ((z0 + z1) * 0.5, z1 - z0);
        let line_n: Vec<Vec2> = (-15..=15).map(|i| Vec2::new(i as f32 * 100.0, zc)).collect();
        far.add_ribbon(&line_n, w, far_y, Color::WHITE, Some(9.0));
        let (z0, z1) = (z_near, z_far);
        let (zc, w) = ((z0 + z1) * 0.5, z1 - z0);
        let line_s: Vec<Vec2> = (-15..=15).map(|i| Vec2::new(i as f32 * 100.0, zc)).collect();
        far.add_ribbon(&line_s, w, far_y, Color::WHITE, Some(9.0));
        let mesh = meshes.add(far.build());
        commands.spawn((
            Name::new("GrassFarGround"),
            Mesh3d(mesh),
            MeshMaterial3d(mats.grass.clone()),
        ));
    }

    // ---- Formal raised lawn parterres (on plazas and in parks) ---------------
    let mut lawns = MeshBuilder::new();
    let grass_a = hex(0x5F9A3C);
    let grass_b = hex(0x6EAB48);
    let rim = STONE_TRIM;
    let rim_side = hex(0xc2b8a3);
    for bed in &plan.lawn_beds {
        let r = bed.rect;
        let top = 0.165;
        // Mowing stripes along X: alternating bands (non-overlapping quads).
        let stripe_w = 2.0;
        let mut x = r.min.x;
        let mut i = 0;
        while x < r.max.x - 0.001 {
            let x1 = (x + stripe_w).min(r.max.x);
            let c = if i % 2 == 0 { grass_a } else { grass_b };
            lawns.add_quad(
                Vec3::new(x, top, r.max.y),
                Vec3::new(x1, top, r.max.y),
                Vec3::new(x1, top, r.min.y),
                Vec3::new(x, top, r.min.y),
                c,
            );
            x = x1;
            i += 1;
        }
        // Stone kerb around the lawn.
        let w = 0.32;
        let h = 0.24;
        add_kerb(&mut lawns, Rect::from_corners(r.min, vec2(r.max.x, r.min.y + w)), 0.0, h, rim, rim_side);
        add_kerb(&mut lawns, Rect::from_corners(vec2(r.min.x, r.max.y - w), r.max), 0.0, h, rim, rim_side);
        add_kerb(&mut lawns, Rect::from_corners(vec2(r.min.x, r.min.y + w), vec2(r.min.x + w, r.max.y - w)), 0.0, h, rim, rim_side);
        add_kerb(&mut lawns, Rect::from_corners(vec2(r.max.x - w, r.min.y + w), vec2(r.max.x, r.max.y - w)), 0.0, h, rim, rim_side);
    }
    if !lawns.is_empty() {
        let mesh = meshes.add(lawns.build());
        commands.spawn((
            Name::new("LawnParterres"),
            Mesh3d(mesh),
            MeshMaterial3d(mats.matte.clone()),
        ));
    }
}

/// Raised slab with a distinct top colour.
pub fn add_kerb(b: &mut MeshBuilder, r: Rect, y0: f32, y1: f32, top: Color, side: Color) {
    let (x0, x1, z0, z1) = (r.min.x, r.max.x, r.min.y, r.max.y);
    b.add_quad(
        Vec3::new(x0, y1, z1),
        Vec3::new(x1, y1, z1),
        Vec3::new(x1, y1, z0),
        Vec3::new(x0, y1, z0),
        top,
    );
    // +Z / -Z / +X / -X sides.
    b.add_quad(
        Vec3::new(x0, y0, z1),
        Vec3::new(x1, y0, z1),
        Vec3::new(x1, y1, z1),
        Vec3::new(x0, y1, z1),
        side,
    );
    b.add_quad(
        Vec3::new(x1, y0, z0),
        Vec3::new(x0, y0, z0),
        Vec3::new(x0, y1, z0),
        Vec3::new(x1, y1, z0),
        side,
    );
    b.add_quad(
        Vec3::new(x1, y0, z1),
        Vec3::new(x1, y0, z0),
        Vec3::new(x1, y1, z0),
        Vec3::new(x1, y1, z1),
        side,
    );
    b.add_quad(
        Vec3::new(x0, y0, z0),
        Vec3::new(x0, y0, z1),
        Vec3::new(x0, y1, z1),
        Vec3::new(x0, y1, z0),
        side,
    );
}
