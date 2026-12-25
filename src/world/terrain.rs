//! Ground plane (grass), formal lawn parterres and garden beds' bases.

use bevy::math::Rect;
use bevy::prelude::*;

use crate::city::materials::CityMaterials;
use crate::city::mesh_builder::MeshBuilder;
use crate::plan::CityPlan;
use crate::util::color::{hex, palette::*};

pub fn spawn_terrain(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mats: Res<CityMaterials>,
    plan: Res<CityPlan>,
    root: Res<crate::island::CityRoot>,
) {
    let root = root.0;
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
        add_kerb(
            &mut lawns,
            Rect::from_corners(r.min, vec2(r.max.x, r.min.y + w)),
            0.0,
            h,
            rim,
            rim_side,
        );
        add_kerb(
            &mut lawns,
            Rect::from_corners(vec2(r.min.x, r.max.y - w), r.max),
            0.0,
            h,
            rim,
            rim_side,
        );
        add_kerb(
            &mut lawns,
            Rect::from_corners(vec2(r.min.x, r.min.y + w), vec2(r.min.x + w, r.max.y - w)),
            0.0,
            h,
            rim,
            rim_side,
        );
        add_kerb(
            &mut lawns,
            Rect::from_corners(vec2(r.max.x - w, r.min.y + w), vec2(r.max.x, r.max.y - w)),
            0.0,
            h,
            rim,
            rim_side,
        );
    }
    if !lawns.is_empty() {
        let mesh = meshes.add(lawns.build());
        commands.spawn((
            Name::new("LawnParterres"),
            Mesh3d(mesh),
            MeshMaterial3d(mats.matte.clone()),
            ChildOf(root),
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
