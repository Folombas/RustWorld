//! River water and its stone embankments.

use bevy::prelude::*;

use crate::city::materials::CityMaterials;
use crate::city::mesh_builder::MeshBuilder;
use crate::config::*;
use crate::plan::{river_bank_polyline, river_center, river_normal_south, river_tangent};
use crate::util::color::palette::*;
use crate::util::color::{mix, shade};

/// Offset of the quay wall's river face from the river centre line.
const QUAY_INNER: f32 = RIVER_HALF_WIDTH - 0.15;
/// Offset of the outer edge of the stone quay.
const QUAY_OUTER: f32 = RIVER_HALF_WIDTH + 1.15;
const QUAY_TOP_Y: f32 = 0.30;
const WALL_BOTTOM_Y: f32 = -3.2;

pub fn spawn_river(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mats: Res<CityMaterials>) {
    // ---- Water surface -----------------------------------------------------
    let mut center_pts = Vec::new();
    let mut x = -RIVER_RENDER_X;
    while x <= RIVER_RENDER_X + 0.001 {
        center_pts.push(river_center(x));
        x += 3.0;
    }
    let mut water = MeshBuilder::new();
    water.add_ribbon(
        &center_pts,
        RIVER_HALF_WIDTH * 2.0 + 0.6,
        RIVER_WATER_Y,
        Color::WHITE,
        Some(26.0),
    );
    let water_mesh = meshes.add(water.build());
    commands.spawn((
        Name::new("RiverWater"),
        Mesh3d(water_mesh),
        MeshMaterial3d(mats.water.clone()),
    ));

    // ---- Stone quays + embankment walls --------------------------------------
    let mut quays = MeshBuilder::new();
    for side in [-1.0f32, 1.0f32] {
        let inner = river_bank_polyline(-RIVER_RENDER_X, RIVER_RENDER_X, 4.0, side, -0.15);
        let outer = river_bank_polyline(-RIVER_RENDER_X, RIVER_RENDER_X, 4.0, side, 1.15);

        // River face of the quay wall.
        for i in 0..inner.len() - 1 {
            let a = inner[i];
            let b = inner[i + 1];
            let a_lo = Vec3::new(a.x, WALL_BOTTOM_Y, a.y);
            let a_hi = Vec3::new(a.x, QUAY_TOP_Y, a.y);
            let b_lo = Vec3::new(b.x, WALL_BOTTOM_Y, b.y);
            let b_hi = Vec3::new(b.x, QUAY_TOP_Y, b.y);
            // Subtle stone-block colour variation.
            let band = ((a.x * 0.11).sin() * 0.5 + 0.5) * 0.5 + ((a.x * 0.037 + 1.3).sin() * 0.5 + 0.5) * 0.5;
            let c = mix(BRIDGE_STONE_DARK, COBBLE_DARK, band * 0.7);
            if side > 0.0 {
                quays.add_quad(a_lo, a_hi, b_hi, b_lo, c);
            } else {
                quays.add_quad(a_lo, b_lo, b_hi, a_hi, c);
            }
        }

        // Outer face (mostly hidden under the bank, closes the gap at the ends).
        for i in 0..outer.len() - 1 {
            let a = outer[i];
            let b = outer[i + 1];
            let a_lo = Vec3::new(a.x, -0.4, a.y);
            let a_hi = Vec3::new(a.x, QUAY_TOP_Y, a.y);
            let b_lo = Vec3::new(b.x, -0.4, b.y);
            let b_hi = Vec3::new(b.x, QUAY_TOP_Y, b.y);
            let c = shade(BRIDGE_STONE_DARK, 0.9);
            if side > 0.0 {
                quays.add_quad(a_lo, b_lo, b_hi, a_hi, c);
            } else {
                quays.add_quad(a_lo, a_hi, b_hi, b_lo, c);
            }
        }

        // Top of the quay: a stone promenade edge with alternating slab tones.
        let top_mid: Vec<Vec2> = (0..inner.len())
            .map(|i| {
                let a = inner[i];
                let b = outer[i];
                // Straight segment between the two offsets at the same x.
                (a + b) * 0.5
            })
            .collect();
        let _ = top_mid;
        let cap = river_bank_polyline(
            -RIVER_RENDER_X,
            RIVER_RENDER_X,
            4.0,
            side,
            (QUAY_INNER + QUAY_OUTER) * 0.5 - RIVER_HALF_WIDTH,
        );
        quays.add_ribbon(&cap, QUAY_OUTER - QUAY_INNER, QUAY_TOP_Y, BRIDGE_STONE, None);
        // Darker shadow line under the lip.
        let lip = river_bank_polyline(-RIVER_RENDER_X, RIVER_RENDER_X, 4.0, side, 1.15);
        for i in 0..lip.len() - 1 {
            let a = lip[i];
            let b = lip[i + 1];
            let c = shade(BRIDGE_STONE, 0.72);
            let a0 = Vec3::new(a.x, QUAY_TOP_Y - 0.14, a.y);
            let a1 = Vec3::new(a.x, QUAY_TOP_Y, a.y);
            let b0 = Vec3::new(b.x, QUAY_TOP_Y - 0.14, b.y);
            let b1 = Vec3::new(b.x, QUAY_TOP_Y, b.y);
            // Outward-facing lip (away from the river).
            if side > 0.0 {
                quays.add_quad(a0, b0, b1, a1, c);
            } else {
                quays.add_quad(a0, a1, b1, b0, c);
            }
        }
        // A thin shadow strip on the water side just below the coping.
        let edge = river_bank_polyline(-RIVER_RENDER_X, RIVER_RENDER_X, 4.0, side, -0.15);
        for i in 0..edge.len() - 1 {
            let a = edge[i];
            let b = edge[i + 1];
            let n = river_normal_south(a.x) * side * 0.02;
            let c = shade(BRIDGE_STONE, 0.55);
            let a0 = Vec3::new(a.x - n.x, QUAY_TOP_Y - 0.22, a.y - n.y);
            let a1 = Vec3::new(a.x - n.x, QUAY_TOP_Y, a.y - n.y);
            let b0 = Vec3::new(b.x - n.x, QUAY_TOP_Y - 0.22, b.y - n.y);
            let b1 = Vec3::new(b.x - n.x, QUAY_TOP_Y, b.y - n.y);
            if side > 0.0 {
                quays.add_quad(a0, a1, b1, b0, c);
            } else {
                quays.add_quad(a0, b0, b1, a1, c);
            }
        }
    }
    let _ = river_tangent(0.0);
    let quay_mesh = meshes.add(quays.build());
    commands.spawn((
        Name::new("RiverQuays"),
        Mesh3d(quay_mesh),
        MeshMaterial3d(mats.matte.clone()),
    ));
}
