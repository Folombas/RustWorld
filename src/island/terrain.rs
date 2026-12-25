//! Island terrain: heightmap baked from SlavaDobro/Game, chunked meshes and height queries.
//!
//! The donor grid (`assets/terrain/height.bin`, magic `DLHM`) is 257×257 vertices with 4 m
//! cells over `[-512, 512]` metres. After loading we reshape it for RustWorld:
//!   * a rounded plateau is flattened to `CITY_ELEV` for the city and the industrial pad;
//!   * the city's east-west river is carved along the existing procedural river curve,
//!     with an outflow spillway descending to the sea on the east coast.
//!
//! Rendered heights are shifted down by `CITY_ELEV` so the plateau lies at `y = 0`.

use std::path::{Path, PathBuf};

use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};

use crate::config::{RIVER_HALF_WIDTH, RIVER_WATER_Y};
use crate::island::{
    CITY_ELEV, CITY_SCALE, CITY_X, CITY_Z, plateau_mask, smoothstep,
    terrain_material::{self, TerrainMaterial},
};
use crate::plan::river_center_z;

/// Number of cells along each side of the map.
pub const GRID: usize = 256;
/// Size of one cell in metres.
pub const CELL: f32 = 4.0;
/// Cells per chunk side. The map is split into 8×8 chunk meshes.
pub const CHUNK: usize = 32;
pub const CHUNKS: usize = GRID / CHUNK;
/// Half of the map extent in metres. The map spans `[-HALF, HALF]` on X and Z.
pub const HALF: f32 = GRID as f32 * CELL * 0.5;
/// Sea level in donor grid coordinates.
pub const WATER_LEVEL: f32 = 0.0;

/// Channel half-width in world metres.
pub const CHANNEL_HALF: f32 = (RIVER_HALF_WIDTH + 1.4) * CITY_SCALE;
/// Water surface in the city river, in world render coordinates.
pub const CITY_RIVER_Y: f32 = RIVER_WATER_Y * CITY_SCALE;
/// Channel bed depth below the plateau, world metres.
const CHANNEL_DEPTH: f32 = 2.4;
/// Local x where the city channel ends and the spillway to the sea begins.
const SPILL_START: f32 = 278.0;
/// Local x where the spillway reaches the sea.
const SPILL_END: f32 = 435.0;

/// Folder with the game's assets (next to Cargo.toml under `cargo run`, next to the exe otherwise).
pub fn assets_dir() -> PathBuf {
    bevy::asset::io::file::FileAssetReader::get_base_path().join("assets")
}

/// Reads a grid file written by the donor's terrain exporter: magic, u32 side, f32 cell, side² f32.
pub fn read_grid(path: &Path, magic: &[u8; 4]) -> Result<Vec<f32>, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if bytes.len() < 12 || &bytes[0..4] != magic {
        return Err(format!(
            "{}: not a {} file",
            path.display(),
            String::from_utf8_lossy(magic)
        ));
    }
    let side = u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as usize;
    let cell = f32::from_le_bytes(bytes[8..12].try_into().unwrap());
    if side != Heightmap::SIDE || (cell - CELL).abs() > 1e-3 {
        return Err(format!(
            "{}: grid {side} x {cell} m, the game expects {} x {CELL} m",
            path.display(),
            Heightmap::SIDE
        ));
    }
    let data = &bytes[12..];
    if data.len() != side * side * 4 {
        return Err(format!("{}: truncated", path.display()));
    }
    Ok(data
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| f32::from_le_bytes(*c))
        .collect())
}

#[derive(Resource)]
pub struct Heightmap {
    /// Natural base terrain (after our plateau shaping) for earthwork blend weights.
    pub base: Vec<f32>,
    /// Current terrain heights in donor grid coordinates (sea level = 0).
    pub height: Vec<f32>,
    /// Initial water depth (river, sea, city channel) used for sand/bed blend weights.
    pub initial_water: Vec<f32>,
}

impl Heightmap {
    pub const SIDE: usize = GRID + 1;

    pub fn load() -> Self {
        let dir = assets_dir().join("terrain");
        let mut height = read_grid(&dir.join("height.bin"), b"DLHM").unwrap_or_else(|e| {
            panic!("Cannot load island terrain ({e}). Expected assets/terrain/height.bin")
        });
        let donor_water = read_grid(&dir.join("water.bin"), b"DLWD").unwrap_or_else(|e| {
            warn!("No donor water grid ({e}), deriving initial water from the sea");
            vec![0.0; Self::SIDE * Self::SIDE]
        });

        let mut initial_water = vec![0.0f32; Self::SIDE * Self::SIDE];

        // ---- Reshape: city/industrial plateau + city river channel + spillway ----------
        for j in 0..Self::SIDE {
            for i in 0..Self::SIDE {
                let p = vertex_pos(i, j);
                let idx = Self::idx(i, j);
                let h0 = height[idx];
                let mask = plateau_mask(p);
                let mut h = if mask > 0.0 {
                    h0 * (1.0 - mask) + CITY_ELEV * mask
                } else {
                    h0
                };

                // City river: follows the procedural plan's river centre line in the city's
                // local frame, scaled onto the island, then drops to the sea on the east.
                let lx = (p.x - CITY_X) / CITY_SCALE;
                let mut channel_w = 0.0f32;
                let mut surface_target = 0.0f32;
                if (-294.0..=SPILL_END).contains(&lx) {
                    let lz = river_center_z(lx.clamp(-290.0, SPILL_START));
                    let center_z = CITY_Z + CITY_SCALE * lz;
                    let d = (p.y - center_z).abs();
                    let cross = 1.0 - smoothstep(CHANNEL_HALF - 2.6, CHANNEL_HALF + 0.2, d);
                    let along = smoothstep(-294.0, -278.0, lx);
                    channel_w = cross * along;
                    if channel_w > 0.0 {
                        let bed = if lx <= SPILL_START {
                            CITY_ELEV - CHANNEL_DEPTH
                        } else {
                            let t = smoothstep(SPILL_START, SPILL_END, lx);
                            (CITY_ELEV - CHANNEL_DEPTH) + (-4.5 - (CITY_ELEV - CHANNEL_DEPTH)) * t
                        };
                        let carved = h + (bed - h) * channel_w;
                        if carved < h {
                            h = carved;
                        }
                        let surf = if lx <= SPILL_START {
                            CITY_ELEV + CITY_RIVER_Y
                        } else {
                            let t = smoothstep(SPILL_START, SPILL_END, lx);
                            (CITY_ELEV + CITY_RIVER_Y) * (1.0 - t)
                        };
                        surface_target = (surf - h).max(0.0) * channel_w;
                    }
                }
                height[idx] = h;

                // Initial water: untouched natural areas keep the donor grid (river and sea),
                // reshaped cells start from the sea baseline; the city channel is pre-filled.
                let iw0 = if mask > 0.01 || channel_w > 0.01 {
                    (WATER_LEVEL - h).max(0.0)
                } else {
                    donor_water[idx].max((WATER_LEVEL - h).max(0.0))
                };
                initial_water[idx] = iw0.max(surface_target);
            }
        }

        info!(
            "island terrain loaded: {}x{} grid, {} m cells; city plateau at donor height {CITY_ELEV} m",
            Self::SIDE,
            Self::SIDE,
            CELL
        );

        // The plateau is not "earthworks"; keep the ground under the city green.
        let base = height.clone();
        Self {
            base,
            height,
            initial_water,
        }
    }

    #[inline]
    pub fn idx(i: usize, j: usize) -> usize {
        j * Self::SIDE + i
    }

    #[inline]
    pub fn get(&self, i: usize, j: usize) -> f32 {
        self.height[Self::idx(i, j)]
    }

    /// Donor-grid height at world position (x, z).
    pub fn height_at(&self, p: Vec2) -> f32 {
        sample(&self.height, p)
    }

    pub fn in_bounds(p: Vec2, margin: f32) -> bool {
        p.x.abs() <= HALF - margin && p.y.abs() <= HALF - margin
    }
}

/// World XZ position of grid vertex (i, j).
#[inline]
pub fn vertex_pos(i: usize, j: usize) -> Vec2 {
    Vec2::new(i as f32 * CELL - HALF, j as f32 * CELL - HALF)
}

/// Grid coordinates (fractional) of a world XZ position.
#[inline]
pub fn to_grid(p: Vec2) -> Vec2 {
    (p + Vec2::splat(HALF)) / CELL
}

fn sample(heights: &[f32], p: Vec2) -> f32 {
    let g = to_grid(p).clamp(Vec2::ZERO, Vec2::splat(GRID as f32 - 0.0001));
    let (i, j) = (g.x as usize, g.y as usize);
    let (fx, fz) = (g.x - i as f32, g.y - j as f32);
    let s = Heightmap::SIDE;
    let h00 = heights[j * s + i];
    let h10 = heights[j * s + i + 1];
    let h01 = heights[(j + 1) * s + i];
    let h11 = heights[(j + 1) * s + i + 1];
    // Same diagonal split (00 -> 11) as the mesh.
    if fz > fx {
        h00 + fx * (h11 - h01) + fz * (h01 - h00)
    } else {
        h00 + fx * (h10 - h00) + fz * (h11 - h10)
    }
}

/// Cheap deterministic hash in [0, 1).
pub fn hash2(i: u32, j: u32) -> f32 {
    let mut h = i.wrapping_mul(0x8da6_b343) ^ j.wrapping_mul(0xd816_3841) ^ 0x9e37_79b9;
    h ^= h >> 13;
    h = h.wrapping_mul(0x5bd1_e995);
    h ^= h >> 15;
    (h & 0x00ff_ffff) as f32 / 16_777_216.0
}

pub fn spawn_terrain(
    mut commands: Commands,
    heightmap: Res<Heightmap>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut terrain_materials: ResMut<Assets<TerrainMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    let material = terrain_material::create(&mut images, &mut terrain_materials);

    for cz in 0..CHUNKS {
        for cx in 0..CHUNKS {
            commands.spawn((
                Name::new(format!("IslandChunk_{cx}_{cz}")),
                Mesh3d(meshes.add(build_chunk_mesh(&heightmap, cx, cz))),
                MeshMaterial3d(material.clone()),
                Transform::default(),
            ));
        }
    }

    // Sea bed outside the playable map, seen through the transparent sea.
    commands.spawn((
        Name::new("OuterSeaBed"),
        Mesh3d(meshes.add(Plane3d::default().mesh().size(40_000.0, 40_000.0))),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::srgb(0.30, 0.33, 0.28),
            perceptual_roughness: 1.0,
            ..default()
        })),
        Transform::from_xyz(0.0, -13.0 - CITY_ELEV, 0.0),
    ));
}

/// Builds a smooth-shaded mesh for one chunk. Rendered at `height - CITY_ELEV`.
/// Vertex colors carry texture blend weights for `terrain.wesl`:
/// r = beach sand, g = earthworks, b = river/sea bed.
fn build_chunk_mesh(hm: &Heightmap, cx: usize, cz: usize) -> Mesh {
    let side = CHUNK + 1;
    let mut positions: Vec<[f32; 3]> = Vec::with_capacity(side * side);
    let mut normals: Vec<[f32; 3]> = Vec::with_capacity(side * side);
    let mut colors: Vec<[f32; 4]> = Vec::with_capacity(side * side);
    let last = Heightmap::SIDE - 1;

    for j in cz * CHUNK..=(cz + 1) * CHUNK {
        for i in cx * CHUNK..=(cx + 1) * CHUNK {
            let p = vertex_pos(i, j);
            positions.push([p.x, hm.get(i, j) - CITY_ELEV, p.y]);
            // Central differences over the whole map keep normals continuous across chunks.
            let (l, r) = (hm.get(i.saturating_sub(1), j), hm.get((i + 1).min(last), j));
            let (t, b) = (hm.get(i, j.saturating_sub(1)), hm.get(i, (j + 1).min(last)));
            let span_x = ((i + 1).min(last) - i.saturating_sub(1)) as f32 * CELL;
            let span_z = ((j + 1).min(last) - j.saturating_sub(1)) as f32 * CELL;
            let n = Vec3::new((l - r) / span_x, 1.0, (t - b) / span_z).normalize();
            normals.push(n.to_array());
            colors.push(blend_weights(hm, i, j));
        }
    }

    // Two triangles per cell split along the 00-11 diagonal (matches `height_at`).
    let mut indices: Vec<u32> = Vec::with_capacity(CHUNK * CHUNK * 6);
    for j in 0..CHUNK {
        for i in 0..CHUNK {
            let v00 = (j * side + i) as u32;
            let v10 = v00 + 1;
            let v01 = v00 + side as u32;
            let v11 = v01 + 1;
            indices.extend_from_slice(&[v00, v01, v11, v00, v11, v10]);
        }
    }

    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
    .with_inserted_indices(Indices::U32(indices))
}

/// Texture blend weights at a vertex (see `assets/shaders/terrain.wesl`).
fn blend_weights(hm: &Heightmap, i: usize, j: usize) -> [f32; 4] {
    let idx = Heightmap::idx(i, j);
    // Ground reshaped by terrain edits shows as bare earth, more so the deeper the cut/fill.
    let earth = smoothstep(0.6, 2.5, (hm.height[idx] - hm.base[idx]).abs());
    let wet = |a: usize, b: usize| hm.initial_water[Heightmap::idx(a, b)];
    let mut sand = 0.0f32;
    for dj in -3i32..=3 {
        for di in -3i32..=3 {
            let (a, b) = (i as i32 + di, j as i32 + dj);
            if a >= 0 && b >= 0 && (a as usize) < Heightmap::SIDE && (b as usize) < Heightmap::SIDE
            {
                let dist = Vec2::new(di as f32, dj as f32).length();
                let w = smoothstep(0.05, 0.3, wet(a as usize, b as usize))
                    * (1.0 - smoothstep(1.0, 3.2, dist));
                sand = sand.max(w);
            }
        }
    }
    let sand = sand * (1.0 - earth);
    let bed = smoothstep(0.2, 0.7, wet(i, j));
    [sand, earth, bed, 1.0]
}
