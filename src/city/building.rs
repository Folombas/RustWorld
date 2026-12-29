//! Procedural buildings.
//!
//! Every building is generated in its own local frame (facade facing +Z,
//! origin at the footprint centre on the ground) and spawned with a yaw
//! rotation matching `Facing`. A building consists of:
//!   * one vertex-coloured "matte" mesh (walls, roof, trim, doors, details),
//!   * one mesh per window type actually used (warm / cool / dark glass),
//!   * zero or more neon meshes (one per neon colour).
//!
//! Windows share materials across the whole city, so the night-time emissive
//! update is a handful of material tweaks.

use bevy::prelude::*;
use std::f32::consts::FRAC_PI_2;

use crate::city::materials::CityMaterials;
use crate::city::mesh_builder::MeshBuilder;
use crate::plan::*;
use crate::util::color::{hex, mix, palette::*, shade};
use crate::util::rng::Rng;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Face {
    Front,
    Back,
    Left,
    Right,
}

#[derive(Clone, Copy)]
enum WinKind {
    Warm,
    Cool,
    Dark,
}

struct BuildingMeshes {
    matte: MeshBuilder,
    warm: MeshBuilder,
    cool: MeshBuilder,
    dark: MeshBuilder,
    neon: Vec<(usize, MeshBuilder)>,
}

impl BuildingMeshes {
    fn new() -> Self {
        Self {
            matte: MeshBuilder::new(),
            warm: MeshBuilder::new(),
            cool: MeshBuilder::new(),
            dark: MeshBuilder::new(),
            neon: Vec::new(),
        }
    }

    fn neon_builder(&mut self, idx: usize) -> &mut MeshBuilder {
        if let Some(pos) = self.neon.iter().position(|(i, _)| *i == idx) {
            &mut self.neon[pos].1
        } else {
            self.neon.push((idx, MeshBuilder::new()));
            &mut self.neon.last_mut().unwrap().1
        }
    }

    /// Merge another building's geometry into this one, transformed by `mat`.
    /// Used for chunk-based batching: all buildings in a chunk share one mesh
    /// per material, drastically reducing draw calls.
    fn merge_transformed(&mut self, other: &BuildingMeshes, mat: Mat4) {
        self.matte.append_transformed(&other.matte, mat);
        self.warm.append_transformed(&other.warm, mat);
        self.cool.append_transformed(&other.cool, mat);
        self.dark.append_transformed(&other.dark, mat);
        for (idx, builder) in &other.neon {
            self.neon_builder(*idx).append_transformed(builder, mat);
        }
    }

    /// Add a window of a specific kind to one of the four facades.
    /// `along` is the coordinate along the facade (X for front/back, Z for
    /// left/right), `face_x`/`face_z` are the positive face distances from the
    /// building centre, `w`/`h` the window size.
    #[allow(clippy::too_many_arguments)]
    fn window_typed(
        &mut self,
        kind: WinKind,
        face: Face,
        along: f32,
        y: f32,
        face_x: f32,
        face_z: f32,
        w: f32,
        h: f32,
        frame: Option<Color>,
    ) {
        let t = 0.10;
        // Backing frame in the matte mesh (slightly larger, nearly flush).
        if let Some(fc) = frame {
            match face {
                Face::Front => {
                    self.matte.add_box(
                        Vec3::new(along, y, face_z),
                        Vec3::new(w + 0.34, h + 0.34, t),
                        fc,
                    );
                }
                Face::Back => {
                    self.matte.add_box(
                        Vec3::new(along, y, -face_z),
                        Vec3::new(w + 0.34, h + 0.34, t),
                        fc,
                    );
                }
                Face::Right => {
                    self.matte.add_box(
                        Vec3::new(face_x, y, along),
                        Vec3::new(t, h + 0.34, w + 0.34),
                        fc,
                    );
                }
                Face::Left => {
                    self.matte.add_box(
                        Vec3::new(-face_x, y, along),
                        Vec3::new(t, h + 0.34, w + 0.34),
                        fc,
                    );
                }
            }
        }
        let target = match kind {
            WinKind::Warm => &mut self.warm,
            WinKind::Cool => &mut self.cool,
            WinKind::Dark => &mut self.dark,
        };
        match face {
            Face::Front => target.add_box(
                Vec3::new(along, y, face_z + 0.04),
                Vec3::new(w, h, t),
                Color::WHITE,
            ),
            Face::Back => target.add_box(
                Vec3::new(along, y, -face_z - 0.04),
                Vec3::new(w, h, t),
                Color::WHITE,
            ),
            Face::Right => target.add_box(
                Vec3::new(face_x + 0.04, y, along),
                Vec3::new(t, h, w),
                Color::WHITE,
            ),
            Face::Left => target.add_box(
                Vec3::new(-face_x - 0.04, y, along),
                Vec3::new(t, h, w),
                Color::WHITE,
            ),
        };
    }

    /// Add a window with a random "lit" type (warm / cool / dark).
    #[allow(clippy::too_many_arguments)]
    fn window(
        &mut self,
        face: Face,
        along: f32,
        y: f32,
        face_x: f32,
        face_z: f32,
        w: f32,
        h: f32,
        frame: Option<Color>,
        rng: &mut Rng,
    ) {
        let roll = rng.unit();
        let kind = if roll < 0.55 {
            WinKind::Warm
        } else if roll < 0.75 {
            WinKind::Cool
        } else {
            WinKind::Dark
        };
        self.window_typed(kind, face, along, y, face_x, face_z, w, h, frame);
    }
}

// ---------------------------------------------------------------------------
// Entry point
// ---------------------------------------------------------------------------

/// Chunk size in plan units for building batching.
/// Buildings within the same chunk share one mesh per material,
/// reducing draw calls from ~600 to ~80.
const BUILDING_CHUNK_SIZE: f32 = 128.0;

pub fn spawn_buildings(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mats: Res<CityMaterials>,
    plan: Res<CityPlan>,
    root: Res<crate::island::CityRoot>,
) {
    // Group buildings by chunk and merge their geometry per material.
    let mut chunks: std::collections::HashMap<(i32, i32), BuildingMeshes> =
        std::collections::HashMap::new();

    for spec in &plan.buildings {
        let cx = (spec.pos.x / BUILDING_CHUNK_SIZE).floor() as i32;
        let cz = (spec.pos.y / BUILDING_CHUNK_SIZE).floor() as i32;
        let chunk = chunks.entry((cx, cz)).or_insert_with(BuildingMeshes::new);

        let local = build_building_meshes(spec);
        let yaw = spec.facing.yaw();
        let mat = Mat4::from_translation(Vec3::new(spec.pos.x, 0.05, spec.pos.y))
            .mul_mat4(&Mat4::from_rotation_y(yaw));
        chunk.merge_transformed(&local, mat);
    }

    // Spawn one entity per material per chunk.
    for ((cx, cz), m) in chunks {
        let chunk_tf = Transform::from_xyz(0.0, 0.0, 0.0);
        let chunk_name = format!("Buildings_{cx}_{cz}");

        if !m.matte.is_empty() {
            commands.spawn((
                Name::new(format!("{chunk_name}_Matte")),
                Mesh3d(meshes.add(m.matte.build())),
                MeshMaterial3d(mats.matte.clone()),
                chunk_tf,
                ChildOf(root.0),
            ));
        }
        let groups: [(MeshBuilder, Handle<StandardMaterial>, &'static str); 3] = [
            (m.warm, mats.window_warm.clone(), "WarmWindows"),
            (m.cool, mats.window_cool.clone(), "CoolWindows"),
            (m.dark, mats.window_dark.clone(), "DarkWindows"),
        ];
        for (b, mat, name) in groups {
            if !b.is_empty() {
                commands.spawn((
                    Name::new(format!("{chunk_name}_{name}")),
                    Mesh3d(meshes.add(b.build())),
                    MeshMaterial3d(mat),
                    chunk_tf,
                    ChildOf(root.0),
                ));
            }
        }
        for (idx, b) in m.neon {
            if !b.is_empty() {
                commands.spawn((
                    Name::new(format!("{chunk_name}_Neon{idx}")),
                    Mesh3d(meshes.add(b.build())),
                    MeshMaterial3d(mats.neon_handle(idx)),
                    chunk_tf,
                    ChildOf(root.0),
                ));
            }
        }
    }
}

/// Build a single building's geometry in local space (origin at footprint centre).
/// Returns the mesh builders; caller is responsible for transform/merging.
fn build_building_meshes(spec: &BuildingSpec) -> BuildingMeshes {
    let mut m = BuildingMeshes::new();
    let mut rng = Rng::new((spec.seed as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0x5A5A_00F0);
    match spec.style {
        BuildingStyle::Manor => build_manor(&mut m, spec, &mut rng),
        BuildingStyle::CivicHall => build_civic_hall(&mut m, spec, &mut rng),
        BuildingStyle::CivicTheater => build_civic_theater(&mut m, spec, &mut rng),
        BuildingStyle::Historic => build_historic(&mut m, spec, &mut rng),
        BuildingStyle::Tower => build_tower(&mut m, spec, &mut rng),
        BuildingStyle::Cottage => build_cottage(&mut m, spec, &mut rng),
        BuildingStyle::PanelBlock => build_panel_block(&mut m, spec, &mut rng),
        BuildingStyle::Mall => build_mall(&mut m, spec, &mut rng),
    }
    m
}

// ===========================================================================
// Mayor's Manor
// ===========================================================================

fn build_manor(m: &mut BuildingMeshes, spec: &BuildingSpec, rng: &mut Rng) {
    let wall = spec.wall;
    let trim = spec.accent;
    let roof = spec.roof;
    let stone = hex(0xcdbfa4);
    let _ = hex(0x000000);

    let main_w = 24.0f32;
    let main_d = 14.0f32;
    let zf = main_d * 0.5;
    let gh = 4.8f32;
    let fh = 3.9f32;
    let main_h = gh + 2.0 * fh; // 12.6

    // ---- Main block ---------------------------------------------------------
    m.matte.add_box(
        Vec3::new(0.0, main_h * 0.5, 0.0),
        Vec3::new(main_w, main_h, main_d),
        wall,
    );
    m.matte.add_box(
        Vec3::new(0.0, 0.42, 0.0),
        Vec3::new(main_w + 0.5, 0.84, main_d + 0.5),
        stone,
    );
    m.matte.add_box(
        Vec3::new(0.0, gh, 0.0),
        Vec3::new(main_w + 0.24, 0.28, main_d + 0.24),
        trim,
    );
    m.matte.add_box(
        Vec3::new(0.0, main_h + 0.08, 0.0),
        Vec3::new(main_w + 0.8, 0.6, main_d + 0.8),
        trim,
    );

    // Pilasters on front and back.
    for z in [zf + 0.06, -zf - 0.06] {
        for x in [-11.7f32, -8.0, -4.2, 4.2, 8.0, 11.7] {
            m.matte.add_box(
                Vec3::new(x, (0.84 + main_h) * 0.5, z),
                Vec3::new(0.6, main_h - 0.84, 0.2),
                trim,
            );
        }
    }
    // Pilasters on the visible outer sides above the wings.
    for x in [main_w * 0.5 + 0.06, -main_w * 0.5 - 0.06] {
        for z in [-4.6f32, 0.0, 4.6] {
            m.matte.add_box(
                Vec3::new(x, (main_h + 8.8) * 0.5, z),
                Vec3::new(0.2, main_h - 8.8, 0.6),
                trim,
            );
        }
    }

    // Main green roof.
    m.matte.add_hip_roof(
        Vec3::new(0.0, main_h + 0.3, 0.0),
        main_w,
        main_d,
        3.4,
        0.55,
        roof,
    );

    // Cupola on the roof.
    let cy = main_h + 3.05;
    m.matte
        .add_frustum(Vec3::new(0.0, cy, 0.0), 1.65, 1.55, 1.5, 8, trim, true);
    m.matte.add_frustum(
        Vec3::new(0.0, cy + 1.5, 0.0),
        1.95,
        0.0,
        1.75,
        8,
        roof,
        false,
    );
    m.matte
        .add_octahedron(Vec3::new(0.0, cy + 3.42, 0.0), 0.24, 0.3, GOLD);

    // ---- Wings --------------------------------------------------------------
    let wing_w = 8.8f32;
    let wing_d = 12.2f32;
    let wing_cx = 16.4f32;
    let wing_cz = -0.8f32;
    let wing_h = 8.6f32;
    for sx in [-1.0f32, 1.0f32] {
        let cx = sx * wing_cx;
        m.matte.add_box(
            Vec3::new(cx, wing_h * 0.5, wing_cz),
            Vec3::new(wing_w, wing_h, wing_d),
            wall,
        );
        m.matte.add_box(
            Vec3::new(cx, 0.42, wing_cz),
            Vec3::new(wing_w + 0.4, 0.84, wing_d + 0.4),
            stone,
        );
        m.matte.add_box(
            Vec3::new(cx, gh, wing_cz),
            Vec3::new(wing_w + 0.2, 0.26, wing_d + 0.2),
            trim,
        );
        m.matte.add_box(
            Vec3::new(cx, wing_h + 0.06, wing_cz),
            Vec3::new(wing_w + 0.6, 0.5, wing_d + 0.6),
            trim,
        );
        m.matte.add_hip_roof(
            Vec3::new(cx, wing_h + 0.3, wing_cz),
            wing_w,
            wing_d,
            2.3,
            0.45,
            roof,
        );
        // Wing corner pilasters.
        for dx in [-1.0f32, 1.0f32] {
            m.matte.add_box(
                Vec3::new(
                    cx + dx * (wing_w * 0.5 - 0.15),
                    (0.84 + wing_h) * 0.5,
                    wing_cz + wing_d * 0.5 + 0.05,
                ),
                Vec3::new(0.55, wing_h - 0.84, 0.2),
                trim,
            );
        }
    }

    // ---- Portico ------------------------------------------------------------
    let px_vals = [-5.8f32, -3.48, -1.16, 1.16, 3.48, 5.8];
    let col_z = zf + 2.9;
    let col_base = 0.74f32;
    let col_h = 8.3f32;
    // Stylobate + steps.
    m.matte.add_box(
        Vec3::new(0.0, 0.37, zf + 1.6),
        Vec3::new(14.8, 0.74, 3.8),
        trim,
    );
    for i in 0..4 {
        let top = 0.185 * (i + 1) as f32;
        let depth = (4 - i) as f32 * 0.55;
        m.matte.add_box(
            Vec3::new(0.0, top * 0.5, zf + 3.5 + depth * 0.5),
            Vec3::new(13.8, top, depth),
            shade(trim, 0.94),
        );
    }
    for x in px_vals {
        m.matte.add_box(
            Vec3::new(x, col_base + 0.14, col_z),
            Vec3::new(1.06, 0.28, 1.06),
            trim,
        );
        m.matte
            .add_cylinder(Vec3::new(x, col_base + 0.28, col_z), 0.4, col_h, 10, trim);
        m.matte.add_box(
            Vec3::new(x, col_base + 0.28 + col_h + 0.14, col_z),
            Vec3::new(1.12, 0.28, 1.12),
            trim,
        );
    }
    let ent_y = col_base + 0.28 + col_h + 0.28 + 0.5; // 10.1
    m.matte.add_box(
        Vec3::new(0.0, ent_y, zf + 1.45),
        Vec3::new(14.8, 1.0, 4.8),
        trim,
    );
    // Pediment (gable with ridge along Z, triangle facing +Z).
    let ped_y = ent_y + 0.5;
    m.matte.add_gable_roof_rot(
        Vec3::new(0.0, ped_y, zf + 1.45),
        4.8,
        14.8,
        2.8,
        0.08,
        0.35,
        trim,
        trim,
        FRAC_PI_2,
    );
    // Round window + gold surround in the pediment.
    let ped_front = ped_y + 2.4;
    m.matte.add_box(
        Vec3::new(0.0, ped_y + 0.95, ped_front - 0.05),
        Vec3::new(1.35, 1.35, 0.16),
        GOLD,
    );
    m.window_typed(
        WinKind::Dark,
        Face::Front,
        0.0,
        ped_y + 0.95,
        1.0,
        ped_front,
        0.85,
        0.85,
        None,
    );

    // Entrance: door in the back wall of the portico.
    m.matte.add_box(
        Vec3::new(0.0, 2.25, zf + 0.02),
        Vec3::new(3.7, 4.4, 0.12),
        trim,
    );
    m.matte.add_box(
        Vec3::new(0.0, 1.92, zf + 0.08),
        Vec3::new(2.7, 3.75, 0.14),
        hex(0x4d3120),
    );
    m.matte.add_box(
        Vec3::new(0.0, 3.98, zf + 0.08),
        Vec3::new(2.7, 0.42, 0.14),
        hex(0x2d1f16),
    );
    m.window_typed(
        WinKind::Warm,
        Face::Front,
        0.0,
        4.36,
        1.0,
        zf,
        2.2,
        0.34,
        None,
    );
    m.matte.add_box(
        Vec3::new(0.0, 0.12, zf + 0.9),
        Vec3::new(3.6, 0.24, 1.6),
        trim,
    );

    // ---- Windows ------------------------------------------------------------
    // Main block front (flanking the portico).
    for sx in [-1.0f32, 1.0f32] {
        for x in [8.4f32, 10.5] {
            let wx = sx * x;
            m.window(
                Face::Front,
                wx,
                2.55,
                main_w * 0.5,
                zf,
                1.25,
                2.9,
                Some(trim),
                rng,
            );
            m.window(
                Face::Front,
                wx,
                6.75,
                main_w * 0.5,
                zf,
                1.15,
                2.15,
                Some(trim),
                rng,
            );
            m.window(
                Face::Front,
                wx,
                10.65,
                main_w * 0.5,
                zf,
                1.15,
                2.05,
                Some(trim),
                rng,
            );
        }
    }
    // Main block back.
    for x in [-8.6f32, -4.3, 0.0, 4.3, 8.6] {
        m.window(
            Face::Back,
            x,
            2.6,
            main_w * 0.5,
            zf,
            1.2,
            2.7,
            Some(trim),
            rng,
        );
        m.window(
            Face::Back,
            x,
            6.75,
            main_w * 0.5,
            zf,
            1.15,
            2.15,
            Some(trim),
            rng,
        );
        m.window(
            Face::Back,
            x,
            10.65,
            main_w * 0.5,
            zf,
            1.15,
            2.05,
            Some(trim),
            rng,
        );
    }
    // Wings: front, back, outer side.
    let wing_front = wing_cz + wing_d * 0.5;
    let wing_back = -(wing_cz - wing_d * 0.5);
    let wing_outer = wing_cx + wing_w * 0.5;
    for sx in [-1.0f32, 1.0f32] {
        for dx in [-2.1f32, 2.1] {
            let wx = sx * wing_cx + dx;
            m.window(
                Face::Front,
                wx,
                2.55,
                wing_outer,
                wing_front,
                1.15,
                2.5,
                Some(trim),
                rng,
            );
            m.window(
                Face::Front,
                wx,
                6.55,
                wing_outer,
                wing_front,
                1.1,
                2.0,
                Some(trim),
                rng,
            );
            m.window(
                Face::Back,
                wx,
                2.55,
                wing_outer,
                wing_back,
                1.15,
                2.5,
                Some(trim),
                rng,
            );
            m.window(
                Face::Back,
                wx,
                6.55,
                wing_outer,
                wing_back,
                1.1,
                2.0,
                Some(trim),
                rng,
            );
        }
        let side_face = if sx > 0.0 { Face::Right } else { Face::Left };
        for z in [-3.6f32, 2.0] {
            m.window(
                side_face,
                z + wing_cz,
                2.55,
                wing_outer,
                wing_front,
                1.15,
                2.5,
                Some(trim),
                rng,
            );
            m.window(
                side_face,
                z + wing_cz,
                6.55,
                wing_outer,
                wing_front,
                1.1,
                2.0,
                Some(trim),
                rng,
            );
        }
    }
}

// ===========================================================================
// City Hall (dome)
// ===========================================================================

fn build_civic_hall(m: &mut BuildingMeshes, spec: &BuildingSpec, rng: &mut Rng) {
    let wall = spec.wall;
    let trim = spec.accent;
    let roof = spec.roof;
    let w = spec.width;
    let d = spec.depth;
    let xf = w * 0.5;
    let zf = d * 0.5;
    let gh = 4.8f32;
    let fh = 4.0f32;
    let h = gh + 2.0 * fh; // 12.8

    // Main body.
    m.matte
        .add_box(Vec3::new(0.0, h * 0.5, 0.0), Vec3::new(w, h, d), wall);
    m.matte.add_box(
        Vec3::new(0.0, 0.45, 0.0),
        Vec3::new(w + 0.7, 0.9, d + 0.7),
        hex(0xcfc5b0),
    );
    m.matte.add_box(
        Vec3::new(0.0, gh, 0.0),
        Vec3::new(w + 0.3, 0.3, d + 0.3),
        trim,
    );
    m.matte.add_box(
        Vec3::new(0.0, h + 0.1, 0.0),
        Vec3::new(w + 1.0, 0.6, d + 1.0),
        trim,
    );
    // Corner piers.
    for sx in [-1.0f32, 1.0f32] {
        for sz in [-1.0f32, 1.0f32] {
            m.matte.add_box(
                Vec3::new(sx * (xf - 0.3), (h + 0.9) * 0.5, sz * (zf - 0.3)),
                Vec3::new(1.1, h - 0.9, 1.1),
                trim,
            );
        }
    }
    // Low hip roof base under the dome.
    m.matte
        .add_hip_roof(Vec3::new(0.0, h + 0.35, 0.0), w, d, 1.9, 0.55, roof);

    // Dome.
    let drum_y = h + 1.25;
    let drum_r = 5.3f32;
    let drum_h = 3.3f32;
    m.matte
        .add_cylinder(Vec3::new(0.0, drum_y, 0.0), drum_r, drum_h, 20, trim);
    // Drum pilasters and windows.
    for k in 0..16 {
        let a = k as f32 / 16.0 * std::f32::consts::TAU + 0.19;
        let (s, c) = a.sin_cos();
        let yaw = FRAC_PI_2 - a;
        if k % 2 == 0 {
            m.matte.add_box_rot(
                Vec3::new(
                    c * (drum_r + 0.12),
                    drum_y + drum_h * 0.5,
                    s * (drum_r + 0.12),
                ),
                Vec3::new(0.5, drum_h - 0.2, 0.42),
                yaw,
                trim,
            );
        } else {
            m.dark.add_box_rot(
                Vec3::new(
                    c * (drum_r + 0.06),
                    drum_y + drum_h * 0.55,
                    s * (drum_r + 0.06),
                ),
                Vec3::new(0.85, 1.6, 0.24),
                yaw,
                Color::WHITE,
            );
        }
    }
    // Cornice ring on top of the drum.
    m.matte.add_cylinder(
        Vec3::new(0.0, drum_y + drum_h - 0.1, 0.0),
        drum_r + 0.35,
        0.42,
        20,
        trim,
    );
    let dome_y = drum_y + drum_h + 0.3;
    let dome_r = drum_r + 0.05;
    m.matte.add_dome(
        Vec3::new(0.0, dome_y, 0.0),
        dome_r,
        4.1,
        20,
        6,
        shade(roof, 0.82),
        shade(roof, 1.12),
    );
    // Lantern and finial.
    let top_y = dome_y + 4.05;
    m.matte
        .add_cylinder(Vec3::new(0.0, top_y, 0.0), 0.95, 1.7, 10, trim);
    for k in 0..6 {
        let a = k as f32 / 6.0 * std::f32::consts::TAU;
        m.dark.add_box_rot(
            Vec3::new(a.cos() * 0.96, top_y + 0.9, a.sin() * 0.96),
            Vec3::new(0.36, 0.9, 0.16),
            FRAC_PI_2 - a,
            Color::WHITE,
        );
    }
    m.matte.add_frustum(
        Vec3::new(0.0, top_y + 1.7, 0.0),
        1.25,
        0.0,
        1.5,
        10,
        roof,
        false,
    );
    m.matte
        .add_octahedron(Vec3::new(0.0, top_y + 3.45, 0.0), 0.3, 0.36, GOLD);
    m.matte
        .add_cylinder(Vec3::new(0.0, top_y + 3.7, 0.0), 0.06, 1.0, 6, GOLD);

    // ---- Front pavilion + portico -------------------------------------------
    let pav_d = 1.2f32;
    let pav_w = 15.0f32;
    m.matte.add_box(
        Vec3::new(0.0, (h + 0.5) * 0.5, zf + pav_d * 0.5 - 0.3),
        Vec3::new(pav_w, h + 0.5, pav_d),
        wall,
    );
    m.matte.add_box(
        Vec3::new(0.0, h + 0.25, zf + pav_d * 0.5 - 0.3),
        Vec3::new(pav_w + 0.4, 0.45, pav_d + 0.4),
        trim,
    );
    // Pilasters on the pavilion.
    for x in [-7.0f32, -2.7, 2.7, 7.0] {
        m.matte.add_box(
            Vec3::new(x, (h + 0.9) * 0.5, zf + 0.93),
            Vec3::new(0.65, h - 0.9, 0.22),
            trim,
        );
    }
    // Stylobate and steps.
    m.matte.add_box(
        Vec3::new(0.0, 0.4, zf + 1.9),
        Vec3::new(14.8, 0.8, 3.8),
        trim,
    );
    for i in 0..4 {
        let top = 0.2 * (i + 1) as f32;
        let depth = (4 - i) as f32 * 0.6;
        m.matte.add_box(
            Vec3::new(0.0, top * 0.5, zf + 3.8 + depth * 0.5),
            Vec3::new(14.0, top, depth),
            shade(trim, 0.94),
        );
    }
    let col_z = zf + 2.3;
    let col_base = 0.8f32;
    let col_h = 8.85f32;
    for x in [-5.9f32, -3.54, -1.18, 1.18, 3.54, 5.9] {
        m.matte.add_box(
            Vec3::new(x, col_base + 0.15, col_z),
            Vec3::new(1.1, 0.3, 1.1),
            trim,
        );
        m.matte
            .add_cylinder(Vec3::new(x, col_base + 0.3, col_z), 0.42, col_h, 10, trim);
        m.matte.add_box(
            Vec3::new(x, col_base + 0.3 + col_h + 0.15, col_z),
            Vec3::new(1.16, 0.3, 1.16),
            trim,
        );
    }
    let ent_y = col_base + 0.3 + col_h + 0.3 + 0.55; // 10.8
    m.matte.add_box(
        Vec3::new(0.0, ent_y, zf + 1.65),
        Vec3::new(15.0, 1.1, 4.7),
        trim,
    );
    let ped_y = ent_y + 0.55;
    m.matte.add_gable_roof_rot(
        Vec3::new(0.0, ped_y, zf + 1.65),
        4.7,
        15.0,
        2.95,
        0.1,
        0.36,
        trim,
        trim,
        FRAC_PI_2,
    );
    // Gold seal + dark roundel in the pediment.
    let ped_front = ped_y + 2.35;
    m.matte.add_box(
        Vec3::new(0.0, ped_y + 0.95, ped_front - 0.05),
        Vec3::new(1.45, 1.45, 0.16),
        GOLD,
    );
    m.window_typed(
        WinKind::Dark,
        Face::Front,
        0.0,
        ped_y + 0.95,
        1.0,
        ped_front,
        0.92,
        0.92,
        None,
    );

    // Entrance: portal on the pavilion face (z = zf + 0.9).
    let face = zf + 0.9;
    m.matte
        .add_box(Vec3::new(0.0, 2.35, face), Vec3::new(4.6, 4.7, 0.14), trim);
    m.matte.add_box(
        Vec3::new(0.0, 1.95, face + 0.06),
        Vec3::new(3.4, 3.9, 0.14),
        hex(0x4a3120),
    );
    m.window_typed(
        WinKind::Warm,
        Face::Front,
        0.0,
        4.25,
        1.0,
        face,
        2.8,
        0.46,
        None,
    );

    // ---- Windows ------------------------------------------------------------
    let xs = [-16.2f32, -13.2, -10.2, 10.2, 13.2, 16.2];
    for x in xs {
        m.window(Face::Front, x, 2.8, xf, zf, 1.3, 2.7, Some(trim), rng);
        m.window(Face::Front, x, 6.85, xf, zf, 1.25, 2.25, Some(trim), rng);
        m.window(Face::Front, x, 10.85, xf, zf, 1.25, 2.2, Some(trim), rng);

        m.window(Face::Back, x, 2.8, xf, zf, 1.3, 2.7, Some(trim), rng);
        m.window(Face::Back, x, 6.85, xf, zf, 1.25, 2.25, Some(trim), rng);
        m.window(Face::Back, x, 10.85, xf, zf, 1.25, 2.2, Some(trim), rng);
    }
    for z in [-5.2f32, -1.75, 1.75, 5.2] {
        for sx in [-1.0f32, 1.0f32] {
            let face_side = if sx > 0.0 { Face::Right } else { Face::Left };
            m.window(face_side, z, 2.8, xf, zf, 1.25, 2.7, Some(trim), rng);
            m.window(face_side, z, 6.85, xf, zf, 1.2, 2.25, Some(trim), rng);
            m.window(face_side, z, 10.85, xf, zf, 1.2, 2.2, Some(trim), rng);
        }
    }
}

// ===========================================================================
// Civic Theater
// ===========================================================================

fn build_civic_theater(m: &mut BuildingMeshes, spec: &BuildingSpec, rng: &mut Rng) {
    let wall = spec.wall;
    let trim = spec.accent;
    let roof = spec.roof;
    let w = spec.width;
    let d = spec.depth;
    let xf = w * 0.5;
    let zf = d * 0.5;
    let gh = 4.6f32;
    let fh = 3.9f32;
    let h = gh + 2.0 * fh; // 12.4

    m.matte
        .add_box(Vec3::new(0.0, h * 0.5, 0.0), Vec3::new(w, h, d), wall);
    m.matte.add_box(
        Vec3::new(0.0, 0.42, 0.0),
        Vec3::new(w + 0.6, 0.84, d + 0.6),
        hex(0xcdbfa4),
    );
    m.matte.add_box(
        Vec3::new(0.0, gh, 0.0),
        Vec3::new(w + 0.26, 0.28, d + 0.26),
        trim,
    );
    m.matte.add_box(
        Vec3::new(0.0, h + 0.08, 0.0),
        Vec3::new(w + 0.9, 0.56, d + 0.9),
        trim,
    );
    // Corner piers.
    for sx in [-1.0f32, 1.0f32] {
        for sz in [-1.0f32, 1.0f32] {
            m.matte.add_box(
                Vec3::new(sx * (xf - 0.3), (h + 0.84) * 0.5, sz * (zf - 0.3)),
                Vec3::new(1.0, h - 0.84, 1.0),
                trim,
            );
        }
    }
    // Roof.
    m.matte
        .add_hip_roof(Vec3::new(0.0, h + 0.3, 0.0), w, d, 2.7, 0.5, roof);

    // ---- Portico ------------------------------------------------------------
    m.matte.add_box(
        Vec3::new(0.0, 0.38, zf + 1.8),
        Vec3::new(13.6, 0.76, 3.6),
        trim,
    );
    for i in 0..4 {
        let top = 0.19 * (i + 1) as f32;
        let depth = (4 - i) as f32 * 0.55;
        m.matte.add_box(
            Vec3::new(0.0, top * 0.5, zf + 3.6 + depth * 0.5),
            Vec3::new(12.8, top, depth),
            shade(trim, 0.94),
        );
    }
    let col_z = zf + 2.2;
    let col_base = 0.76f32;
    let col_h = 8.45f32;
    for x in [-5.4f32, -3.24, -1.08, 1.08, 3.24, 5.4] {
        m.matte.add_box(
            Vec3::new(x, col_base + 0.14, col_z),
            Vec3::new(1.04, 0.28, 1.04),
            trim,
        );
        m.matte
            .add_cylinder(Vec3::new(x, col_base + 0.28, col_z), 0.4, col_h, 10, trim);
        m.matte.add_box(
            Vec3::new(x, col_base + 0.28 + col_h + 0.14, col_z),
            Vec3::new(1.1, 0.28, 1.1),
            trim,
        );
    }
    let ent_y = col_base + 0.28 + col_h + 0.28 + 0.6; // 10.37
    m.matte.add_box(
        Vec3::new(0.0, ent_y, zf + 1.6),
        Vec3::new(13.8, 1.2, 4.4),
        trim,
    );
    let ped_y = ent_y + 0.6;
    m.matte.add_gable_roof_rot(
        Vec3::new(0.0, ped_y, zf + 1.6),
        4.4,
        13.8,
        3.0,
        0.1,
        0.36,
        trim,
        trim,
        FRAC_PI_2,
    );
    // Gold lyre-ish emblem (simple gold disc with dark centre).
    let ped_front = ped_y + 2.2;
    m.matte.add_box(
        Vec3::new(0.0, ped_y + 0.9, ped_front - 0.05),
        Vec3::new(1.3, 1.3, 0.16),
        GOLD,
    );
    m.window_typed(
        WinKind::Dark,
        Face::Front,
        0.0,
        ped_y + 0.9,
        1.0,
        ped_front,
        0.8,
        0.8,
        None,
    );

    // ---- Marquee canopy with glowing bulbs ----------------------------------
    let mq_z = zf + 0.65;
    m.matte.add_box(
        Vec3::new(0.0, 5.15, mq_z),
        Vec3::new(10.6, 0.26, 1.9),
        hex(0x4a241d),
    );
    m.matte.add_box(
        Vec3::new(0.0, 5.0, mq_z + 0.96),
        Vec3::new(10.7, 0.5, 0.12),
        GOLD,
    );
    m.matte
        .add_box(Vec3::new(0.0, 5.28, mq_z), Vec3::new(10.8, 0.1, 2.0), trim);
    for k in 0..14 {
        let x = -4.9 + k as f32 * (9.8 / 13.0);
        m.warm
            .add_octahedron(Vec3::new(x, 4.79, mq_z + 1.05), 0.115, 0.115, Color::WHITE);
    }
    // Thin neon underline on the marquee edge.
    m.neon_builder(3).add_box(
        Vec3::new(0.0, 5.24, mq_z + 1.03),
        Vec3::new(10.5, 0.08, 0.06),
        Color::WHITE,
    );

    // Entrance: portal and illuminated poster cases.
    m.matte.add_box(
        Vec3::new(0.0, 2.2, zf + 0.03),
        Vec3::new(4.7, 4.4, 0.14),
        trim,
    );
    m.matte.add_box(
        Vec3::new(0.0, 1.9, zf + 0.09),
        Vec3::new(3.8, 3.8, 0.14),
        hex(0x3a2418),
    );
    m.window_typed(
        WinKind::Warm,
        Face::Front,
        0.0,
        3.94,
        1.0,
        zf + 0.05,
        3.2,
        0.34,
        None,
    );
    for sx in [-1.0f32, 1.0f32] {
        m.matte.add_box(
            Vec3::new(sx * 4.4, 2.2, zf + 0.02),
            Vec3::new(1.7, 2.7, 0.12),
            trim,
        );
        m.window_typed(
            WinKind::Warm,
            Face::Front,
            sx * 4.4,
            2.2,
            1.0,
            zf,
            1.35,
            2.3,
            None,
        );
    }

    // ---- Vertical neon sign on the right of the facade -----------------------
    let sx = 11.9f32;
    m.matte.add_box(
        Vec3::new(sx, 7.4, zf + 0.22),
        Vec3::new(1.0, 9.4, 0.42),
        hex(0x24201d),
    );
    for y in [3.9f32, 7.4, 10.9] {
        m.neon_builder(1).add_box(
            Vec3::new(sx, y, zf + 0.46),
            Vec3::new(0.46, 2.7, 0.14),
            Color::WHITE,
        );
    }

    // ---- Windows ------------------------------------------------------------
    for x in [-13.6f32, -10.9, -8.2, 8.2, 10.9, 13.6] {
        m.window(Face::Front, x, 2.7, xf, zf, 1.15, 2.5, Some(trim), rng);
        m.window(Face::Front, x, 6.7, xf, zf, 1.15, 2.1, Some(trim), rng);
        m.window(Face::Front, x, 10.65, xf, zf, 1.15, 2.05, Some(trim), rng);
    }
    for x in [-12.6f32, -8.4, -4.2, 0.0, 4.2, 8.4, 12.6] {
        m.window(Face::Back, x, 2.7, xf, zf, 1.15, 2.5, Some(trim), rng);
        m.window(Face::Back, x, 6.7, xf, zf, 1.15, 2.1, Some(trim), rng);
        m.window(Face::Back, x, 10.65, xf, zf, 1.15, 2.05, Some(trim), rng);
    }
    for z in [-4.2f32, 0.0, 4.2] {
        for sx in [-1.0f32, 1.0f32] {
            let face_side = if sx > 0.0 { Face::Right } else { Face::Left };
            m.window(face_side, z, 2.7, xf, zf, 1.15, 2.5, Some(trim), rng);
            m.window(face_side, z, 6.7, xf, zf, 1.15, 2.1, Some(trim), rng);
            m.window(face_side, z, 10.65, xf, zf, 1.15, 2.05, Some(trim), rng);
        }
    }
}

// ===========================================================================
// Historic townhouse
// ===========================================================================

fn build_historic(m: &mut BuildingMeshes, spec: &BuildingSpec, rng: &mut Rng) {
    let w = spec.width;
    let d = spec.depth;
    let xf = w * 0.5;
    let zf = d * 0.5;
    let floors = spec.floors.max(2);
    let gh = 4.0f32;
    let fh = 3.05f32;
    let h = gh + (floors - 1) as f32 * fh;
    let wall = spec.wall;
    let trim = spec.accent;
    let roof = spec.roof;

    // Body.
    m.matte
        .add_box(Vec3::new(0.0, h * 0.5, 0.0), Vec3::new(w, h, d), wall);
    m.matte.add_box(
        Vec3::new(0.0, 0.28, 0.0),
        Vec3::new(w + 0.14, 0.56, d + 0.14),
        mix(wall, hex(0x5f584e), 0.42),
    );
    m.matte.add_box(
        Vec3::new(0.0, gh, 0.0),
        Vec3::new(w + 0.16, 0.22, d + 0.16),
        trim,
    );
    m.matte.add_box(
        Vec3::new(0.0, h + 0.07, 0.0),
        Vec3::new(w + 0.5, 0.38, d + 0.5),
        trim,
    );
    // Corner boards on the facade.
    for sx in [-1.0f32, 1.0f32] {
        m.matte.add_box(
            Vec3::new(sx * (xf - 0.3), (0.56 + h) * 0.5, zf + 0.04),
            Vec3::new(0.5, h - 0.56, 0.16),
            trim,
        );
    }

    // Roof (three variants).
    let roof_h = 2.2 + rng.range(0.0, 0.9);
    let roll = rng.unit();
    let front_gable = roll < 0.3;
    if front_gable {
        m.matte.add_gable_roof_rot(
            Vec3::new(0.0, h + 0.08, 0.0),
            d,
            w,
            roof_h,
            0.36,
            0.22,
            roof,
            wall,
            FRAC_PI_2,
        );
    } else if roll < 0.62 {
        m.matte.add_hip_roof(
            Vec3::new(0.0, h + 0.08, 0.0),
            w,
            d,
            roof_h * 0.92,
            0.36,
            roof,
        );
    } else {
        m.matte.add_gable_roof(
            Vec3::new(0.0, h + 0.08, 0.0),
            w,
            d,
            roof_h,
            0.36,
            0.22,
            roof,
            wall,
        );
    }

    // Chimneys.
    let chimney_c = mix(roof, hex(0x6e4a3a), 0.55);
    let n_ch = if w > 13.5 { 2 } else { 1 };
    for k in 0..n_ch {
        let cx = if n_ch == 1 {
            if rng.chance(0.5) { -w * 0.26 } else { w * 0.26 }
        } else if k == 0 {
            -w * 0.28
        } else {
            w * 0.28
        };
        let cz = -zf * 0.25;
        let cy = h + roof_h * 0.78 + 0.55;
        m.matte
            .add_box(Vec3::new(cx, cy, cz), Vec3::new(0.68, 1.7, 0.68), chimney_c);
        m.matte.add_box(
            Vec3::new(cx, cy + 0.9, cz),
            Vec3::new(0.84, 0.16, 0.84),
            hex(0x6a655d),
        );
    }

    // ---- Ground floor shopfront ----------------------------------------------
    let door_x = rng.range(-w * 0.2, w * 0.2);
    let door_col = hex(0x4d3321);
    m.matte.add_box(
        Vec3::new(door_x, 0.08, zf + 0.34),
        Vec3::new(1.9, 0.16, 0.7),
        trim,
    );
    m.matte.add_box(
        Vec3::new(door_x, 1.36, zf + 0.02),
        Vec3::new(1.56, 2.72, 0.1),
        trim,
    );
    m.matte.add_box(
        Vec3::new(door_x, 1.31, zf + 0.06),
        Vec3::new(1.2, 2.42, 0.1),
        door_col,
    );
    m.window_typed(
        WinKind::Warm,
        Face::Front,
        door_x,
        2.14,
        xf,
        zf + 0.04,
        0.6,
        0.55,
        None,
    );
    // Canopy over the door (sometimes).
    if rng.chance(0.65) {
        let awn_cols = [
            hex(0xa23c34),
            hex(0x2f6e5a),
            hex(0x2f5d88),
            hex(0xb07f2c),
            hex(0x7a3f6b),
        ];
        let ac = *rng.pick(&awn_cols);
        m.matte.add_box(
            Vec3::new(door_x, 3.0, zf + 0.58),
            Vec3::new(2.35, 0.14, 1.35),
            ac,
        );
        m.matte.add_box(
            Vec3::new(door_x, 2.83, zf + 1.22),
            Vec3::new(2.35, 0.24, 0.08),
            shade(ac, 0.82),
        );
    }
    // Big shop windows flanking the door.
    let win_w = (w * 0.24).clamp(1.9, 2.5);
    for sx in [-1.0f32, 1.0f32] {
        let wx = sx * (xf - 0.62 - win_w * 0.5);
        if (wx - door_x).abs() < win_w * 0.5 + 0.95 {
            continue;
        }
        m.matte.add_box(
            Vec3::new(wx, 1.95, zf + 0.01),
            Vec3::new(win_w + 0.26, 2.52, 0.1),
            trim,
        );
        let kind = if rng.chance(0.78) {
            WinKind::Warm
        } else {
            WinKind::Cool
        };
        m.window_typed(
            kind,
            Face::Front,
            wx,
            1.95,
            xf,
            zf + 0.035,
            win_w,
            2.2,
            None,
        );
        // Stall riser panel.
        m.matte.add_box(
            Vec3::new(wx, 0.62, zf + 0.05),
            Vec3::new(win_w + 0.1, 0.5, 0.12),
            shade(wall, 0.72),
        );
    }

    // ---- Upper floors --------------------------------------------------------
    let n = ((w - 2.0) / 2.65).floor().max(2.0) as i32;
    let usable = w - 2.2;
    for f in 1..floors {
        let yc = gh + (f - 1) as f32 * fh + 1.75;
        for k in 0..n {
            let t = if n <= 1 {
                0.5
            } else {
                k as f32 / (n - 1) as f32
            };
            let x = -usable * 0.5 + t * usable;
            m.window(Face::Front, x, yc, xf, zf, 1.05, 1.75, Some(trim), rng);
        }
    }
    // Back facade windows.
    let nb = ((w - 2.2) / 2.9).floor().max(2.0) as i32;
    let usable_b = w - 2.6;
    for f in 1..floors {
        let yc = gh + (f - 1) as f32 * fh + 1.75;
        for k in 0..nb {
            let t = if nb <= 1 {
                0.5
            } else {
                k as f32 / (nb - 1) as f32
            };
            let x = -usable_b * 0.5 + t * usable_b;
            m.window(Face::Back, x, yc, xf, zf, 1.05, 1.7, None, rng);
        }
    }
    for k in 0..nb {
        let t = if nb <= 1 {
            0.5
        } else {
            k as f32 / (nb - 1) as f32
        };
        let x = -usable_b * 0.5 + t * usable_b;
        m.window(Face::Back, x, 2.05, xf, zf, 1.15, 1.5, None, rng);
    }
    // Attic window for front-gable roofs.
    if front_gable {
        m.window_typed(
            WinKind::Warm,
            Face::Front,
            0.0,
            h + roof_h * 0.34,
            xf,
            zf,
            0.72,
            0.9,
            Some(trim),
        );
    }
}

// ===========================================================================
// Modern glass tower
// ===========================================================================

fn build_tower(m: &mut BuildingMeshes, spec: &BuildingSpec, rng: &mut Rng) {
    let w = spec.width;
    let d = spec.depth;
    let xf = w * 0.5;
    let zf = d * 0.5;
    let floors = spec.floors.max(4);
    let wall = spec.wall;
    let accent = spec.accent;
    let ph = 5.4f32; // podium height
    let fh = 3.6f32;
    let h = ph + (floors - 1) as f32 * fh; // shaft top
    let pw = w + 2.4;
    let pd = d + 2.4;

    let podium_col = mix(wall, hex(0x2f3a44), 0.38);
    let dark_glass = hex(0x1c2a36);

    // ---- Podium -------------------------------------------------------------
    m.matte.add_box(
        Vec3::new(0.0, ph * 0.5, 0.0),
        Vec3::new(pw, ph, pd),
        podium_col,
    );
    m.matte.add_box(
        Vec3::new(0.0, 0.25, 0.0),
        Vec3::new(pw + 0.3, 0.5, pd + 0.3),
        shade(accent, 0.55),
    );
    m.matte.add_box(
        Vec3::new(0.0, ph - 0.12, 0.0),
        Vec3::new(pw + 0.55, 0.42, pd + 0.55),
        accent,
    );
    // Podium entrance portal (front).
    let pz = pd * 0.5;
    m.matte.add_box(
        Vec3::new(0.0, 2.6, pz + 0.04),
        Vec3::new(8.4, 4.8, 0.26),
        accent,
    );
    for x in [-2.7f32, -0.9, 0.9, 2.7] {
        m.cool.add_box(
            Vec3::new(x, 2.55, pz + 0.19),
            Vec3::new(1.55, 4.1, 0.14),
            Color::WHITE,
        );
    }
    // Lobby glazing on back and sides.
    for x in [-6.3f32, -3.15, 0.0, 3.15, 6.3] {
        m.cool.add_box(
            Vec3::new(x, 2.7, -pz - 0.08),
            Vec3::new(2.3, 2.9, 0.14),
            Color::WHITE,
        );
    }
    for sx in [-1.0f32, 1.0f32] {
        for z in [-6.3f32, -3.15, 0.0, 3.15, 6.3] {
            m.cool.add_box(
                Vec3::new(sx * (pw * 0.5 + 0.08), 2.7, z),
                Vec3::new(0.14, 2.9, 2.3),
                Color::WHITE,
            );
        }
    }

    // ---- Shaft ----------------------------------------------------------------
    m.matte.add_box(
        Vec3::new(0.0, (h + ph) * 0.5, 0.0),
        Vec3::new(w, h - ph, d),
        dark_glass,
    );
    // Floor slabs as protruding bands.
    for f in 1..floors {
        let y = ph + f as f32 * fh;
        m.matte.add_box(
            Vec3::new(0.0, y, 0.0),
            Vec3::new(w + 0.3, 0.55, d + 0.3),
            wall,
        );
    }
    // Corner piers.
    let shaft_h = h - ph;
    let y_mid = (h + ph) * 0.5;
    for sx in [-1.0f32, 1.0f32] {
        for sz in [-1.0f32, 1.0f32] {
            m.matte.add_box(
                Vec3::new(sx * (xf - 0.5), y_mid, sz * (zf - 0.5)),
                Vec3::new(1.0, shaft_h, 1.0),
                wall,
            );
        }
    }
    // Mullions: 4 bays per facade.
    let bays = 4;
    let inner_w = w - 2.0;
    let inner_d = d - 2.0;
    let mut fx = Vec::new();
    for k in 1..bays {
        fx.push(-inner_w * 0.5 + inner_w * k as f32 / bays as f32);
    }
    let mut fz = Vec::new();
    for k in 1..bays {
        fz.push(-inner_d * 0.5 + inner_d * k as f32 / bays as f32);
    }
    for &x in &fx {
        for z in [zf + 0.06, -zf - 0.06] {
            m.matte
                .add_box(Vec3::new(x, y_mid, z), Vec3::new(0.42, shaft_h, 0.4), wall);
        }
    }
    for &z in &fz {
        for x in [xf + 0.06, -xf - 0.06] {
            m.matte
                .add_box(Vec3::new(x, y_mid, z), Vec3::new(0.4, shaft_h, 0.42), wall);
        }
    }

    // Crown / roof cap.
    m.matte.add_box(
        Vec3::new(0.0, h + 0.7, 0.0),
        Vec3::new(w + 0.8, 1.4, d + 0.8),
        shade(wall, 0.82),
    );
    m.matte.add_box(
        Vec3::new(0.0, h + 1.5, 0.0),
        Vec3::new(w + 1.15, 0.24, d + 1.15),
        accent,
    );

    // Rooftop penthouse + antenna.
    let pent_h = 2.8f32;
    let pent_y = h + 1.62 + pent_h * 0.5;
    m.matte.add_box(
        Vec3::new(0.0, pent_y, 0.0),
        Vec3::new(w * 0.42, pent_h, d * 0.42),
        shade(wall, 0.88),
    );
    m.matte.add_box(
        Vec3::new(0.0, pent_y + pent_h * 0.5 + 0.08, 0.0),
        Vec3::new(w * 0.42 + 0.3, 0.16, d * 0.42 + 0.3),
        accent,
    );
    let ant_base = h + 1.62 + pent_h;
    m.matte
        .add_cylinder(Vec3::new(0.0, ant_base, 0.0), 0.17, 8.0, 6, accent);
    for (ay, aw) in [(3.4f32, 1.9f32), (5.2, 1.4), (6.6, 1.0)] {
        m.matte.add_box(
            Vec3::new(0.0, ant_base + ay, 0.0),
            Vec3::new(aw, 0.12, 0.12),
            accent,
        );
        m.matte.add_box(
            Vec3::new(0.0, ant_base + ay, 0.0),
            Vec3::new(0.12, 0.12, aw),
            accent,
        );
    }
    let primary = (spec.seed as usize) % 6;
    let secondary = (primary + 2) % 6;
    m.neon_builder(5).add_octahedron(
        Vec3::new(0.0, ant_base + 8.25, 0.0),
        0.26,
        0.3,
        Color::WHITE,
    );

    // ---- Windows (curtain wall) -----------------------------------------------
    let win_h = 2.5f32;
    let bay_w = inner_w / bays as f32 - 0.75;
    let bay_d = inner_d / bays as f32 - 0.75;
    let pick_kind = |rng: &mut Rng| -> WinKind {
        let r = rng.unit();
        if r < 0.16 {
            WinKind::Warm
        } else if r < 0.84 {
            WinKind::Cool
        } else {
            WinKind::Dark
        }
    };
    for f in 1..floors {
        let yc = ph + (f - 1) as f32 * fh + 1.82;
        for k in 0..bays {
            let x = -inner_w * 0.5 + inner_w * (k as f32 + 0.5) / bays as f32;
            let z = -inner_d * 0.5 + inner_d * (k as f32 + 0.5) / bays as f32;
            let kf = pick_kind(rng);
            m.window_typed(kf, Face::Front, x, yc, xf, zf, bay_w, win_h, None);
            let kb = pick_kind(rng);
            m.window_typed(kb, Face::Back, x, yc, xf, zf, bay_w, win_h, None);
            let kr = pick_kind(rng);
            m.window_typed(kr, Face::Right, z, yc, xf, zf, bay_d, win_h, None);
            let kl = pick_kind(rng);
            m.window_typed(kl, Face::Left, z, yc, xf, zf, bay_d, win_h, None);
        }
    }

    // ---- Neon ------------------------------------------------------------------
    // Podium fascia bar above the portal.
    m.neon_builder(primary).add_box(
        Vec3::new(0.0, ph - 0.42, pz + 0.31),
        Vec3::new(pw * 0.52, 0.3, 0.2),
        Color::WHITE,
    );
    // Vertical neon strips on front and back corners of the shaft.
    let strip_base = ph + 1.8;
    let strip_top = h - 2.2;
    let strip_h = strip_top - strip_base;
    let strip_cy = (strip_base + strip_top) * 0.5;
    for sx in [-1.0f32, 1.0f32] {
        let x = sx * (xf - 2.0);
        for (sz, zface) in [(1.0f32, zf), (-1.0f32, -zf)] {
            let zsign = sz;
            m.matte.add_box(
                Vec3::new(x, strip_cy, zface + zsign * 0.16),
                Vec3::new(0.52, strip_h + 0.5, 0.3),
                hex(0x23272d),
            );
            m.neon_builder(primary).add_box(
                Vec3::new(x, strip_cy, zface + zsign * 0.36),
                Vec3::new(0.34, strip_h, 0.14),
                Color::WHITE,
            );
        }
    }
    // Crown ring in the secondary colour.
    let crown_y = h + 0.72;
    m.neon_builder(secondary).add_box(
        Vec3::new(0.0, crown_y, zf + 0.56),
        Vec3::new(w + 0.85, 0.34, 0.2),
        Color::WHITE,
    );
    m.neon_builder(secondary).add_box(
        Vec3::new(0.0, crown_y, -zf - 0.56),
        Vec3::new(w + 0.85, 0.34, 0.2),
        Color::WHITE,
    );
    m.neon_builder(secondary).add_box(
        Vec3::new(xf + 0.56, crown_y, 0.0),
        Vec3::new(0.2, 0.34, d + 0.85),
        Color::WHITE,
    );
    m.neon_builder(secondary).add_box(
        Vec3::new(-xf - 0.56, crown_y, 0.0),
        Vec3::new(0.2, 0.34, d + 0.85),
        Color::WHITE,
    );
    // Wide vertical accent on the facade centre of the podium (double-height LED strip).
    m.neon_builder(secondary).add_box(
        Vec3::new(0.0, ph - 0.42, pz + 0.34),
        Vec3::new(pw * 0.2, 0.34, 0.16),
        Color::WHITE,
    );
}

// ===========================================================================
// Suburban cottage
// ===========================================================================

fn build_cottage(m: &mut BuildingMeshes, spec: &BuildingSpec, rng: &mut Rng) {
    let w = spec.width;
    let d = spec.depth;
    let xf = w * 0.5;
    let zf = d * 0.5;
    let floors = spec.floors.clamp(1, 2);
    let floor_h = 2.85f32;
    let h = floors as f32 * floor_h;
    let wall = spec.wall;
    let roof = spec.roof;
    let accent = spec.accent;
    let white = hex(0xf4f1e8);

    // Walls + plinth.
    m.matte
        .add_box(Vec3::new(0.0, h * 0.5, 0.0), Vec3::new(w, h, d), wall);
    m.matte.add_box(
        Vec3::new(0.0, 0.22, 0.0),
        Vec3::new(w + 0.2, 0.44, d + 0.2),
        hex(0x9a9083),
    );
    // Corner boards + eave trim.
    for sx in [-1.0f32, 1.0f32] {
        for sz in [-1.0f32, 1.0f32] {
            m.matte.add_box(
                Vec3::new(sx * (xf - 0.06), h * 0.5 + 0.2, sz * (zf - 0.06)),
                Vec3::new(0.24, h - 0.2, 0.24),
                accent,
            );
        }
    }
    m.matte.add_box(
        Vec3::new(0.0, h - 0.1, 0.0),
        Vec3::new(w + 0.26, 0.22, d + 0.26),
        white,
    );

    // Roof.
    let roof_h = 2.15 + rng.range(0.0, 0.45);
    let front_gable = rng.chance(0.38);
    let gable_col = shade(wall, 0.94);
    if front_gable {
        m.matte.add_gable_roof_rot(
            Vec3::new(0.0, h, 0.0),
            d,
            w,
            roof_h,
            0.55,
            0.24,
            roof,
            gable_col,
            FRAC_PI_2,
        );
    } else {
        m.matte.add_gable_roof(
            Vec3::new(0.0, h, 0.0),
            w,
            d,
            roof_h,
            0.55,
            0.24,
            roof,
            gable_col,
        );
    }
    // Chimney.
    let cx = if rng.chance(0.5) { -w * 0.24 } else { w * 0.24 };
    let chim_col = if rng.chance(0.5) {
        hex(0x8b5a45)
    } else {
        hex(0x8d877c)
    };
    let ch_base = h + roof_h * 0.72;
    m.matte.add_box(
        Vec3::new(cx, ch_base + 0.45, -zf * 0.28),
        Vec3::new(0.66, 1.75, 0.66),
        chim_col,
    );
    m.matte.add_box(
        Vec3::new(cx, ch_base + 1.4, -zf * 0.28),
        Vec3::new(0.82, 0.15, 0.82),
        hex(0x6a655d),
    );

    // ---- Porch + front door -----------------------------------------------------
    let pz = zf + 0.75;
    m.matte.add_box(
        Vec3::new(0.0, 0.16, pz),
        Vec3::new(2.4, 0.32, 1.5),
        hex(0xb3a996),
    );
    m.matte.add_box(
        Vec3::new(0.0, 0.075, zf + 1.76),
        Vec3::new(1.7, 0.15, 0.56),
        hex(0xa69c89),
    );
    for sx in [-1.0f32, 1.0f32] {
        m.matte.add_box(
            Vec3::new(sx * 0.98, 1.46, zf + 1.38),
            Vec3::new(0.17, 2.3, 0.17),
            white,
        );
    }
    m.matte.add_box(
        Vec3::new(0.0, 2.64, pz),
        Vec3::new(2.6, 0.15, 1.9),
        shade(roof, 0.92),
    );
    // Little porch pediment facing the street.
    m.matte.add_gable_roof_rot(
        Vec3::new(0.0, 2.7, pz),
        1.9,
        2.6,
        0.72,
        0.14,
        0.14,
        roof,
        gable_col,
        FRAC_PI_2,
    );

    // Door.
    let door_col = mix(accent, hex(0x3f2a1b), 0.5);
    m.matte.add_box(
        Vec3::new(0.0, 1.32, zf + 0.015),
        Vec3::new(1.42, 2.3, 0.1),
        white,
    );
    m.matte.add_box(
        Vec3::new(0.0, 1.24, zf + 0.06),
        Vec3::new(1.06, 2.06, 0.12),
        door_col,
    );
    m.window_typed(
        WinKind::Warm,
        Face::Front,
        0.0,
        1.75,
        xf,
        zf + 0.05,
        0.42,
        0.5,
        None,
    );

    // ---- Windows ------------------------------------------------------------------
    let shutter_col = accent;
    let add_shuttered =
        |m: &mut BuildingMeshes, wx: f32, y: f32, ww: f32, wh: f32, rng: &mut Rng| {
            m.window(Face::Front, wx, y, xf, zf, ww, wh, Some(white), rng);
            for s in [-1.0f32, 1.0f32] {
                m.matte.add_box(
                    Vec3::new(wx + s * (ww * 0.5 + 0.34), y, zf + 0.03),
                    Vec3::new(0.34, wh + 0.16, 0.08),
                    shutter_col,
                );
            }
        };
    let wx_side = xf - 1.95;
    add_shuttered(m, -wx_side, 1.72, 1.15, 1.35, rng);
    add_shuttered(m, wx_side, 1.72, 1.15, 1.35, rng);
    // Side windows.
    for sx in [-1.0f32, 1.0f32] {
        let face = if sx > 0.0 { Face::Right } else { Face::Left };
        m.window(face, 0.0, 1.72, xf, zf, 1.05, 1.3, Some(white), rng);
    }
    // Back windows.
    for sx in [-1.0f32, 1.0f32] {
        m.window(
            Face::Back,
            sx * w * 0.26,
            1.72,
            xf,
            zf,
            1.05,
            1.3,
            Some(white),
            rng,
        );
    }
    if floors >= 2 {
        let wy = floor_h + 1.58;
        let ux = xf - 2.1;
        add_shuttered(m, -ux, wy, 1.05, 1.25, rng);
        add_shuttered(m, ux, wy, 1.05, 1.25, rng);
        for sx in [-1.0f32, 1.0f32] {
            let face = if sx > 0.0 { Face::Right } else { Face::Left };
            m.window(face, 0.0, wy, xf, zf, 1.0, 1.2, Some(white), rng);
            m.window(
                Face::Back,
                sx * w * 0.26,
                wy,
                xf,
                zf,
                1.0,
                1.2,
                Some(white),
                rng,
            );
        }
    }
    // Attic window in a front gable.
    if front_gable {
        m.window_typed(
            WinKind::Warm,
            Face::Front,
            0.0,
            h + roof_h * 0.33,
            xf,
            zf,
            0.78,
            0.92,
            Some(white),
        );
    }
}

// ===========================================================================
// Panel apartment block («муравейник»)
// ===========================================================================

/// Dense Soviet-style panel block: drab walls, repetitive window grid,
/// balcony rows and a flat roof. Built to read as a bleak residential silhouette.
fn build_panel_block(m: &mut BuildingMeshes, spec: &BuildingSpec, rng: &mut Rng) {
    let w = spec.width;
    let d = spec.depth;
    let xf = w * 0.5;
    let zf = d * 0.5;
    let floors = spec.floors.max(6);
    let fh = 2.8f32; // standard panel floor height
    let h = floors as f32 * fh;
    let wall = spec.wall;
    let band = shade(wall, 0.86); // panel joint bands
    let balcony_c = hex(0x8f8d86);

    // Main volume + parapet.
    m.matte
        .add_box(Vec3::new(0.0, h * 0.5, 0.0), Vec3::new(w, h, d), wall);
    m.matte.add_box(
        Vec3::new(0.0, h + 0.45, 0.0),
        Vec3::new(w + 0.3, 0.9, d + 0.3),
        shade(wall, 0.92),
    );
    // Technical penthouse on the roof.
    m.matte.add_box(
        Vec3::new(w * 0.22, h + 1.6, 0.0),
        Vec3::new(w * 0.3, 2.4, d * 0.4),
        shade(wall, 0.8),
    );

    // Horizontal panel joints every floor (thin protruding bands on all facades).
    for f in 1..floors {
        let y = f as f32 * fh;
        m.matte.add_box(
            Vec3::new(0.0, y, 0.0),
            Vec3::new(w + 0.16, 0.14, d + 0.16),
            band,
        );
    }

    // Window grid. Slum windows are mostly dark, few warm lights (bleak look).
    let pick_kind = |rng: &mut Rng| -> WinKind {
        let r = rng.unit();
        if r < 0.12 {
            WinKind::Warm
        } else if r < 0.35 {
            WinKind::Cool
        } else {
            WinKind::Dark
        }
    };
    let win_w = 1.5f32;
    let win_h = 1.5f32;
    let bays_x = ((w - 2.0) / 3.1).floor().max(2.0) as usize;
    let bays_z = ((d - 2.0) / 3.1).floor().max(2.0) as usize;
    for f in 1..=floors {
        let yc = (f as f32 - 0.5) * fh + 0.15;
        for k in 0..bays_x {
            let x = -xf + 1.0 + (w - 2.0) * (k as f32 + 0.5) / bays_x as f32;
            m.window_typed(
                pick_kind(rng),
                Face::Front,
                x,
                yc,
                xf,
                zf,
                win_w,
                win_h,
                None,
            );
            m.window_typed(
                pick_kind(rng),
                Face::Back,
                x,
                yc,
                xf,
                zf,
                win_w,
                win_h,
                None,
            );
        }
        for k in 0..bays_z {
            let z = -zf + 1.0 + (d - 2.0) * (k as f32 + 0.5) / bays_z as f32;
            m.window_typed(
                pick_kind(rng),
                Face::Right,
                z,
                yc,
                xf,
                zf,
                win_w,
                win_h,
                None,
            );
            m.window_typed(
                pick_kind(rng),
                Face::Left,
                z,
                yc,
                xf,
                zf,
                win_w,
                win_h,
                None,
            );
        }
    }

    // Balcony rows on the front facade: slab + railing every floor, every other bay.
    for f in 1..floors {
        let y = f as f32 * fh;
        for k in (0..bays_x).step_by(2) {
            let x = -xf + 1.0 + (w - 2.0) * (k as f32 + 0.5) / bays_x as f32;
            m.matte.add_box(
                Vec3::new(x, y + 0.08, zf + 0.65),
                Vec3::new(2.3, 0.16, 1.3),
                balcony_c,
            );
            m.matte.add_box(
                Vec3::new(x, y + 0.55, zf + 1.28),
                Vec3::new(2.3, 0.85, 0.08),
                shade(balcony_c, 0.9),
            );
            for sx in [-1.0f32, 1.0] {
                m.matte.add_box(
                    Vec3::new(x + sx * 1.11, y + 0.55, zf + 0.65),
                    Vec3::new(0.08, 0.85, 1.3),
                    shade(balcony_c, 0.9),
                );
            }
        }
    }

    // Entrance: dark doorway with a small canopy.
    m.matte.add_box(
        Vec3::new(0.0, 1.1, zf + 0.06),
        Vec3::new(2.2, 2.2, 0.14),
        hex(0x2e2c28),
    );
    m.matte.add_box(
        Vec3::new(0.0, 2.5, zf + 0.45),
        Vec3::new(3.2, 0.16, 1.0),
        shade(wall, 0.75),
    );

    // Dirt streaks: a few darker vertical strips for a weathered look.
    for _ in 0..3 {
        let x = rng.range(-xf + 1.0, xf - 1.0);
        let sw = rng.range(0.5, 1.1);
        m.matte.add_box(
            Vec3::new(x, h * 0.5, zf + 0.03),
            Vec3::new(sw, h * rng.range(0.5, 0.9), 0.06),
            shade(wall, 0.72),
        );
    }
}

// ===========================================================================
// Shopping centre / boutique row
// ===========================================================================

/// Retail building: glass front, lit sign band and an entrance canopy.
/// Large footprints become a full shopping centre, small ones a boutique.
fn build_mall(m: &mut BuildingMeshes, spec: &BuildingSpec, rng: &mut Rng) {
    let w = spec.width;
    let d = spec.depth;
    let xf = w * 0.5;
    let zf = d * 0.5;
    let big = w >= 30.0;
    let wall = spec.wall;
    let accent = spec.accent;
    let floors = spec.floors.max(1);
    let fh = if big { 4.6 } else { 3.4 };
    let h = floors as f32 * fh + 0.6;

    // Main volume + roof cap.
    m.matte
        .add_box(Vec3::new(0.0, h * 0.5, 0.0), Vec3::new(w, h, d), wall);
    m.matte.add_box(
        Vec3::new(0.0, h + 0.25, 0.0),
        Vec3::new(w + 0.4, 0.5, d + 0.4),
        spec.roof,
    );
    // Rooftop HVAC boxes.
    for k in 0..3 {
        let x = -xf + w * (k as f32 + 0.5) / 3.0;
        m.matte.add_box(
            Vec3::new(x, h + 1.1, 0.0),
            Vec3::new(2.4, 1.3, d * 0.4),
            shade(spec.roof, 1.15),
        );
    }

    // Glass front: two rows of large panes (one row for boutiques).
    let rows = if big { 2 } else { 1 };
    let pane_h = if big { 3.2 } else { 2.4 };
    let bays = ((w - 3.0) / 4.2).floor().max(2.0) as usize;
    for r in 0..rows {
        let yc = 1.2 + r as f32 * (h - 2.4) / rows.max(1) as f32 + pane_h * 0.5;
        for k in 0..bays {
            let x = -xf + 1.5 + (w - 3.0) * (k as f32 + 0.5) / bays as f32;
            let kind = if rng.chance(0.3) {
                WinKind::Warm
            } else {
                WinKind::Cool
            };
            m.window_typed(kind, Face::Front, x, yc, xf, zf, 3.4, pane_h, Some(accent));
        }
    }
    // Side glazing for the big mall.
    if big {
        for sz in [-1.0f32, 1.0] {
            for k in 0..3 {
                let z = -zf + d * (k as f32 + 0.5) / 3.0;
                m.window_typed(
                    WinKind::Cool,
                    if sz > 0.0 { Face::Right } else { Face::Left },
                    z,
                    h * 0.55,
                    xf,
                    zf,
                    3.0,
                    2.6,
                    None,
                );
            }
        }
    }

    // Entrance portal with canopy in the centre of the front.
    m.matte.add_box(
        Vec3::new(0.0, 1.6, zf + 0.08),
        Vec3::new(4.6, 3.2, 0.18),
        accent,
    );
    m.cool.add_box(
        Vec3::new(0.0, 1.5, zf + 0.2),
        Vec3::new(3.8, 2.8, 0.12),
        Color::WHITE,
    );
    m.matte.add_box(
        Vec3::new(0.0, 3.4, zf + 0.9),
        Vec3::new(6.0, 0.22, 1.9),
        shade(accent, 1.3),
    );

    // Sign band above the entrance + neon strip along the facade top.
    let sign_y = h - 0.55;
    m.matte.add_box(
        Vec3::new(0.0, sign_y, zf + 0.12),
        Vec3::new(w * 0.7, 0.9, 0.24),
        accent,
    );
    m.neon_builder(0).add_box(
        Vec3::new(0.0, sign_y, zf + 0.28),
        Vec3::new(w * 0.66, 0.42, 0.1),
        Color::WHITE,
    );
    // Boutique awning over the shop front.
    if !big {
        m.matte.add_box(
            Vec3::new(0.0, 3.1, zf + 0.75),
            Vec3::new(w * 0.92, 0.14, 1.5),
            shade(wall, 0.7),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_building_chunk_size_reasonable() {
        // Chunk size should divide the city area into a manageable number
        // of chunks for draw call batching (target: 10-30 chunks).
        const CITY_SPAN: f32 = 516.0; // CITY_X1 - CITY_X0
        let chunks_per_axis = (CITY_SPAN / BUILDING_CHUNK_SIZE).ceil() as i32;
        let total_chunks = chunks_per_axis * chunks_per_axis;
        assert!(
            (9..=64).contains(&total_chunks),
            "building chunk count {total_chunks} outside reasonable range 9..=64"
        );
    }

    #[test]
    fn test_merge_transformed_preserves_geometry() {
        let mut a = BuildingMeshes::new();
        a.matte.add_box(Vec3::ZERO, Vec3::ONE, Color::WHITE);
        let vertex_count_before = a.matte.vertex_count();

        let mut b = BuildingMeshes::new();
        b.matte.add_box(Vec3::ZERO, Vec3::ONE, Color::WHITE);

        let mat = Mat4::from_translation(Vec3::new(10.0, 0.0, 0.0));
        a.merge_transformed(&b, mat);

        assert_eq!(
            a.matte.vertex_count(),
            vertex_count_before + b.matte.vertex_count(),
            "merge should add all vertices from source"
        );
    }
}
