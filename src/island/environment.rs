//! Island vegetation (trees, bushes and rocks modelled in Blender, CC0) scattered over
//! the donor terrain with `assets/models/trees.glb` and the Poly Haven foliage textures.

use bevy::{
    camera::visibility::VisibilityRange,
    gltf::{Gltf, GltfMesh},
    prelude::*,
};
use noise::{NoiseFn, Perlin};

use crate::island::smoothstep;
use crate::island::terrain::{HALF, Heightmap, hash2};
use crate::island::terrain_material::{card_texture, texture};
use crate::island::water::WaterSim;
use crate::island::{CITY_ELEV, is_built_up};

pub struct IslandEnvPlugin;

impl Plugin for IslandEnvPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, load_vegetation).add_systems(
            Update,
            spawn_vegetation.run_if(not(resource_exists::<VegetationSpawned>)),
        );
    }
}

/// Any vegetation or rock instance; cleared where roads are built.
/// Models made in Blender by tools/blender/trees_generate.py.
#[derive(Resource)]
struct VegetationAssets {
    gltf: Handle<Gltf>,
    spawned: bool,
}

/// Marker that vegetation has been spawned (for run condition).
#[derive(Resource)]
struct VegetationSpawned;

fn load_vegetation(mut commands: Commands, asset_server: Res<AssetServer>) {
    commands.insert_resource(VegetationAssets {
        gltf: asset_server.load("models/trees.glb"),
        spawned: false,
    });
}

/// Bark, foliage and rock materials from the CC0 Poly Haven textures (see textures/CREDITS.md).
struct VegetationMaterials {
    spruce_bark: Handle<StandardMaterial>,
    spruce_leaves: Handle<StandardMaterial>,
    pine_bark: Handle<StandardMaterial>,
    pine_leaves: Handle<StandardMaterial>,
    oak_bark: Handle<StandardMaterial>,
    oak_leaves: Handle<StandardMaterial>,
    birch_bark: Handle<StandardMaterial>,
    birch_leaves: Handle<StandardMaterial>,
    rock: Handle<StandardMaterial>,
}

/// Alpha cutoff of the foliage cards; their mips are built for the same value.
const LEAF_CUTOFF: f32 = 0.5;

impl VegetationMaterials {
    fn load(images: &mut Assets<Image>, materials: &mut Assets<StandardMaterial>) -> Self {
        let started = std::time::Instant::now();
        // Bark and rock: albedo, normal and AO/roughness/metal maps ("folder:prefix").
        let pbr_sets = [
            "trees/fir_tree_01:bark",
            "trees/pine_tree_01:bark",
            "trees/tree_small_02:branch",
            "aerial_rocks_02:",
        ];
        let card_names = ["spruce", "pine", "broadleaf"];
        let (pbr, card_images) = std::thread::scope(|s| {
            let pbr: Vec<_> = pbr_sets
                .iter()
                .map(|entry| {
                    s.spawn(move || {
                        let (set, part) = entry.split_once(':').unwrap();
                        let map = |m: &str| {
                            if part.is_empty() {
                                m.to_string()
                            } else {
                                format!("{part}_{m}")
                            }
                        };
                        [
                            texture(set, &map("diff"), 1024, true),
                            texture(set, &map("nor_gl"), 512, false),
                            texture(set, &map("arm"), 512, false),
                        ]
                    })
                })
                .collect();
            let cards: Vec<_> = card_names
                .iter()
                .map(|c| s.spawn(move || card_texture(c, LEAF_CUTOFF)))
                .collect();
            (
                pbr.into_iter()
                    .map(|h| h.join().unwrap())
                    .collect::<Vec<_>>(),
                cards
                    .into_iter()
                    .map(|h| h.join().unwrap())
                    .collect::<Vec<_>>(),
            )
        });
        let pbr: Vec<[Handle<Image>; 3]> = pbr
            .into_iter()
            .map(|maps| maps.map(|i| images.add(i)))
            .collect();
        let cards: Vec<Handle<Image>> = card_images.into_iter().map(|i| images.add(i)).collect();

        let mut surface = |maps: &[Handle<Image>; 3], tint: Color| {
            materials.add(StandardMaterial {
                base_color: tint,
                base_color_texture: Some(maps[0].clone()),
                normal_map_texture: Some(maps[1].clone()),
                metallic_roughness_texture: Some(maps[2].clone()),
                occlusion_texture: Some(maps[2].clone()),
                perceptual_roughness: 1.0,
                metallic: 1.0,
                ..default()
            })
        };
        let spruce_bark = surface(&pbr[0], Color::WHITE);
        let pine_bark = surface(&pbr[1], Color::WHITE);
        let oak_bark = surface(&pbr[2], Color::WHITE);
        // No birch bark in the library: lighten the broadleaf bark towards birch white.
        let birch_bark = surface(&pbr[2], Color::linear_rgb(2.6, 2.6, 2.5));
        let rock = surface(&pbr[3], Color::WHITE);

        // Foliage cards: alpha-tested, drawn from both sides but lit with the normals from
        // Blender, which point away from the crown (no back-face flipping), so the canopy
        // shades as one volume; some light passes through the leaves.
        let mut leaves = |card: &Handle<Image>, tint: Color| {
            materials.add(StandardMaterial {
                base_color: tint,
                base_color_texture: Some(card.clone()),
                alpha_mode: AlphaMode::Mask(LEAF_CUTOFF),
                cull_mode: None,
                double_sided: false,
                perceptual_roughness: 0.75,
                reflectance: 0.3,
                diffuse_transmission: 0.3,
                ..default()
            })
        };
        let spruce_leaves = leaves(&cards[0], Color::WHITE);
        let pine_leaves = leaves(&cards[1], Color::WHITE);
        let oak_leaves = leaves(&cards[2], Color::WHITE);
        let birch_leaves = leaves(&cards[2], Color::linear_rgb(1.15, 1.25, 0.85));
        info!("vegetation textures: {} ms", started.elapsed().as_millis());
        Self {
            spruce_bark,
            spruce_leaves,
            pine_bark,
            pine_leaves,
            oak_bark,
            oak_leaves,
            birch_bark,
            birch_leaves,
            rock,
        }
    }
}

// ---------------------------------------------------------------------------
// Chunk-based merging for vegetation (draw call reduction)
// ---------------------------------------------------------------------------

/// Chunk size in world meters for vegetation batching.
/// The island is 1024x1024m; 192m chunks give 6x6 = 36 chunks.
const TREE_CHUNK_SIZE: f32 = 192.0;

/// Raw geometry extracted from a glTF mesh, ready for transform+merge.
struct TreeGeometry {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    indices: Vec<u32>,
}

/// Extracts raw vertex data from a Bevy `Mesh` for later merging.
fn extract_geometry(mesh: &Mesh) -> Option<TreeGeometry> {
    use bevy::mesh::Indices;
    use bevy::render::mesh::VertexAttributeValues;
    let positions = match mesh.attribute(Mesh::ATTRIBUTE_POSITION) {
        Some(VertexAttributeValues::Float32x3(p)) => p.clone(),
        _ => return None,
    };
    let normals = match mesh.attribute(Mesh::ATTRIBUTE_NORMAL) {
        Some(VertexAttributeValues::Float32x3(n)) => n.clone(),
        _ => vec![[0.0, 1.0, 0.0]; positions.len()],
    };
    let uvs = match mesh.attribute(Mesh::ATTRIBUTE_UV_0) {
        Some(VertexAttributeValues::Float32x2(t)) => t.clone(),
        _ => vec![[0.0, 0.0]; positions.len()],
    };
    let indices = match mesh.indices() {
        Some(Indices::U32(i)) => i.clone(),
        Some(Indices::U16(i)) => i.iter().map(|&x| x as u32).collect(),
        None => (0..positions.len() as u32).collect(),
    };
    Some(TreeGeometry {
        positions,
        normals,
        uvs,
        indices,
    })
}

/// Accumulates transformed geometry for one material within a chunk.
#[derive(Default)]
struct GeometryAccum {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    indices: Vec<u32>,
}

impl GeometryAccum {
    fn is_empty(&self) -> bool {
        self.positions.is_empty()
    }

    fn append_transformed(&mut self, other: &TreeGeometry, mat: Mat4) {
        let base = self.positions.len() as u32;
        let nmat = Mat3::from_mat4(mat);
        for i in 0..other.positions.len() {
            let p = mat.transform_point3(Vec3::from_array(other.positions[i]));
            let n = (nmat * Vec3::from_array(other.normals[i])).normalize_or_zero();
            self.positions.push([p.x, p.y, p.z]);
            self.normals.push([n.x, n.y, n.z]);
            self.uvs.push(other.uvs[i]);
        }
        self.indices.extend(other.indices.iter().map(|i| i + base));
    }

    fn build(self) -> Mesh {
        use bevy::asset::RenderAssetUsages;
        use bevy::mesh::Indices;
        use bevy::render::render_resource::PrimitiveTopology;
        let mut mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        );
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, self.positions);
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals);
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, self.uvs);
        mesh.insert_indices(Indices::U32(self.indices));
        mesh
    }
}

/// Scatters the vegetation once the glTF file has loaded.
#[allow(clippy::too_many_arguments)]
fn spawn_vegetation(
    mut commands: Commands,
    mut assets: ResMut<VegetationAssets>,
    gltfs: Res<Assets<Gltf>>,
    gltf_meshes: Res<Assets<GltfMesh>>,
    mut meshes: ResMut<Assets<Mesh>>,
    heightmap: Res<Heightmap>,
    water: Res<WaterSim>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    if assets.spawned {
        return;
    }
    let Some(gltf) = gltfs.get(&assets.gltf) else {
        return;
    };
    let mesh = |name: &str| -> Option<Handle<Mesh>> {
        let handle = gltf.named_meshes.get(name)?;
        Some(gltf_meshes.get(handle)?.primitives.first()?.mesh.clone())
    };
    let names = [
        "Spruce_A_Bark",
        "Spruce_A_Leaves",
        "Spruce_B_Bark",
        "Spruce_B_Leaves",
        "Pine_A_Bark",
        "Pine_A_Leaves",
        "Pine_B_Bark",
        "Pine_B_Leaves",
        "Oak_A_Bark",
        "Oak_A_Leaves",
        "Oak_B_Bark",
        "Oak_B_Leaves",
        "Birch_A_Bark",
        "Birch_A_Leaves",
        "Bush_A_Bark",
        "Bush_A_Leaves",
        "Rock_A",
        "Rock_B",
    ];
    let mut found = Vec::new();
    for name in names {
        match mesh(name) {
            Some(m) => found.push(m),
            None => {
                error!("trees.glb has no mesh {name}; re-run tools/blender/trees_generate.py");
                assets.spawned = true;
                return;
            }
        }
    }
    assets.spawned = true;
    let m = VegetationMaterials::load(&mut images, &mut materials);

    // Material slots (order matches VegetationMaterials fields):
    // 0:spruce_bark 1:spruce_leaves 2:pine_bark 3:pine_leaves
    // 4:oak_bark 5:oak_leaves 6:birch_bark 7:birch_leaves 8:rock
    let material_handles = [
        m.spruce_bark.clone(),
        m.spruce_leaves.clone(),
        m.pine_bark.clone(),
        m.pine_leaves.clone(),
        m.oak_bark.clone(),
        m.oak_leaves.clone(),
        m.birch_bark.clone(),
        m.birch_leaves.clone(),
        m.rock.clone(),
    ];
    const NUM_MATS: usize = 9;

    // Extract raw geometry from all 18 glTF meshes.
    // found[i] corresponds to names[i].
    let mut geometries: Vec<Option<TreeGeometry>> = Vec::with_capacity(found.len());
    for handle in &found {
        let geom = meshes.get(handle).and_then(extract_geometry);
        geometries.push(geom);
    }

    // Model → (bark geometry idx, leaves geometry idx, bark mat idx, leaves mat idx)
    // found indices: 0-1 spruce_a, 2-3 spruce_b, 4-5 pine_a, 6-7 pine_b,
    // 8-9 oak_a, 10-11 oak_b, 12-13 birch, 14-15 bush, 16 rock_a, 17 rock_b
    #[derive(Clone, Copy)]
    struct ModelDef {
        parts: &'static [(usize, usize)], // (geometry_idx, material_idx) pairs
    }
    const SPRUCE_A: ModelDef = ModelDef {
        parts: &[(0, 0), (1, 1)],
    };
    const SPRUCE_B: ModelDef = ModelDef {
        parts: &[(2, 0), (3, 1)],
    };
    const PINE_A: ModelDef = ModelDef {
        parts: &[(4, 2), (5, 3)],
    };
    const PINE_B: ModelDef = ModelDef {
        parts: &[(6, 2), (7, 3)],
    };
    const OAK_A: ModelDef = ModelDef {
        parts: &[(8, 4), (9, 5)],
    };
    const OAK_B: ModelDef = ModelDef {
        parts: &[(10, 4), (11, 5)],
    };
    const BIRCH: ModelDef = ModelDef {
        parts: &[(12, 6), (13, 7)],
    };
    const BUSH: ModelDef = ModelDef {
        parts: &[(14, 4), (15, 5)],
    };
    const ROCK_A: ModelDef = ModelDef { parts: &[(16, 8)] };
    const ROCK_B: ModelDef = ModelDef { parts: &[(17, 8)] };

    // Chunk accumulation: (cx, cz) → per-material GeometryAccum
    let mut chunks: std::collections::HashMap<(i32, i32), Vec<GeometryAccum>> =
        std::collections::HashMap::new();

    let mut add_instance = |model: &ModelDef, p: Vec2, y: f32, yaw: f32, scale: Vec3| {
        let cx = (p.x / TREE_CHUNK_SIZE).floor() as i32;
        let cz = (p.y / TREE_CHUNK_SIZE).floor() as i32;
        let chunk = chunks
            .entry((cx, cz))
            .or_insert_with(|| (0..NUM_MATS).map(|_| GeometryAccum::default()).collect());
        let mat = Mat4::from_rotation_translation(
            Quat::from_rotation_y(yaw),
            Vec3::new(p.x, y - CITY_ELEV, p.y),
        )
        .mul_mat4(&Mat4::from_scale(scale));
        for &(geom_idx, mat_idx) in model.parts {
            if let Some(Some(geom)) = geometries.get(geom_idx) {
                chunk[mat_idx].append_transformed(geom, mat);
            }
        }
    };

    let forest = Perlin::new(42);

    // Jittered grid scatter, density driven by a forest noise mask.
    let spacing = 9.5;
    let n = (HALF * 2.0 / spacing) as u32;
    let mut count = 0;
    for gz in 0..n {
        for gx in 0..n {
            let jx = hash2(gx, gz * 3 + 1);
            let jz = hash2(gx * 7 + 3, gz);
            let p = Vec2::new(
                -HALF + (gx as f32 + jx) * spacing,
                -HALF + (gz as f32 + jz) * spacing,
            );
            if !Heightmap::in_bounds(p, 8.0) || is_built_up(p) {
                continue;
            }
            let h = heightmap.height_at(p);
            if h < 1.2 {
                continue;
            }
            // Keep a strip of open bank along the river and the sea.
            if [
                Vec2::ZERO,
                Vec2::X * 7.0,
                -Vec2::X * 7.0,
                Vec2::Y * 7.0,
                -Vec2::Y * 7.0,
            ]
            .iter()
            .any(|o| water.depth_at(p + *o) > 0.05)
            {
                continue;
            }
            let dx =
                heightmap.height_at(p + Vec2::X * 2.0) - heightmap.height_at(p - Vec2::X * 2.0);
            let dz =
                heightmap.height_at(p + Vec2::Y * 2.0) - heightmap.height_at(p - Vec2::Y * 2.0);
            let slope = (dx * dx + dz * dz).sqrt() / 4.0;
            let yaw = hash2(gx + 3, gz + 5) * std::f32::consts::TAU;
            let pick = hash2(gx + 101, gz + 37);
            let size = hash2(gx + 7, gz + 77);

            // Bare rock: steep faces and high mountains get boulders instead of trees.
            if slope > 0.55 || h > 52.0 {
                if hash2(gx * 5 + 2, gz * 3 + 9) < 0.12 {
                    let rock = if pick < 0.5 { &ROCK_A } else { &ROCK_B };
                    let s = 0.8 + size * 1.4;
                    add_instance(
                        rock,
                        p,
                        h - 0.3 * s,
                        yaw,
                        Vec3::new(s, s * (0.7 + pick * 0.5), s),
                    );
                    count += 1;
                }
                continue;
            }

            let mask = forest.get([p.x as f64 * 0.006, p.y as f64 * 0.006]) as f32;
            let density = smoothstep(0.05, 0.45, mask) * 0.9 + 0.025;
            let roll = hash2(gx * 13 + 5, gz * 17 + 11);
            if roll > density {
                // Open meadow: an occasional bush or stone, more of them at forest edges.
                let edge = smoothstep(-0.15, 0.1, mask) * 0.12 + 0.02;
                if roll - density < edge {
                    if pick < 0.8 {
                        let s = 0.7 + size * 0.8;
                        add_instance(&BUSH, p, h - 0.1, yaw, Vec3::splat(s));
                    } else {
                        let s = 0.5 + size * 0.7;
                        add_instance(&ROCK_A, p, h - 0.25 * s, yaw, Vec3::splat(s));
                    }
                    count += 1;
                }
                continue;
            }

            // Spruce takes over with altitude; the valley has oak, birch and pine.
            let high = smoothstep(8.0, 26.0, h - CITY_ELEV);
            let model = if pick < 0.2 + high * 0.75 {
                if size < 0.5 { &SPRUCE_A } else { &SPRUCE_B }
            } else {
                let q = hash2(gx + 59, gz + 23);
                if q < 0.4 {
                    if size < 0.5 { &OAK_A } else { &OAK_B }
                } else if q < 0.7 {
                    &BIRCH
                } else if size < 0.5 {
                    &PINE_A
                } else {
                    &PINE_B
                }
            };
            let s = 0.75 + size * 0.5;
            add_instance(model, p, h - 0.2, yaw, Vec3::splat(s));
            count += 1;
        }
    }

    // Spawn one entity per (chunk, material) with merged geometry.
    let mut spawned_meshes = 0;
    for ((cx, cz), accumulators) in chunks {
        for (mat_idx, accum) in accumulators.into_iter().enumerate() {
            if accum.is_empty() {
                continue;
            }
            let mesh = accum.build();
            commands.spawn((
                Name::new(format!("VegChunk_{cx}_{cz}_M{mat_idx}")),
                Mesh3d(meshes.add(mesh)),
                MeshMaterial3d(material_handles[mat_idx].clone()),
                Transform::IDENTITY,
                Visibility::default(),
                // Distance culling: hide chunks beyond 450m from camera.
                // The island is 1024m across; typical gameplay stays within
                // the city center, so far chunks are culled automatically.
                // Fade out smoothly from 450m to 500m.
                VisibilityRange {
                    start_margin: 0.0..0.0,
                    end_margin: 450.0..500.0,
                    use_aabb: true,
                },
            ));
            spawned_meshes += 1;
        }
    }
    info!("vegetation: {count} instances batched into {spawned_meshes} chunk meshes");
    commands.insert_resource(VegetationSpawned);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_tree_chunk_size_reasonable() {
        // Island is 1024x1024m (HALF=512). Chunk size should give
        // a manageable number of chunks for draw call batching.
        let chunks_per_axis = (HALF * 2.0 / TREE_CHUNK_SIZE).ceil() as i32;
        let total_chunks = chunks_per_axis * chunks_per_axis;
        assert!(
            (16..=100).contains(&total_chunks),
            "tree chunk count {total_chunks} outside reasonable range 16..=100"
        );
    }

    #[test]
    fn test_geometry_accum_append_preserves_count() {
        let mut accum = GeometryAccum::default();
        let geom = TreeGeometry {
            positions: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
            normals: vec![[0.0, 1.0, 0.0]; 3],
            uvs: vec![[0.0, 0.0]; 3],
            indices: vec![0, 1, 2],
        };
        let mat = Mat4::from_translation(Vec3::new(5.0, 0.0, 0.0));
        accum.append_transformed(&geom, mat);
        assert_eq!(accum.positions.len(), 3);
        assert_eq!(accum.indices.len(), 3);
        assert!(!accum.is_empty());
    }

    #[test]
    fn test_extract_geometry_from_simple_mesh() {
        use bevy::asset::RenderAssetUsages;
        use bevy::mesh::Indices;
        use bevy::render::render_resource::PrimitiveTopology;

        let mut mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        );
        mesh.insert_attribute(
            Mesh::ATTRIBUTE_POSITION,
            vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
        );
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 1.0, 0.0]; 3]);
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0, 0.0]; 3]);
        mesh.insert_indices(Indices::U32(vec![0, 1, 2]));

        let geom = extract_geometry(&mesh).expect("geometry extraction should succeed");
        assert_eq!(geom.positions.len(), 3);
        assert_eq!(geom.indices.len(), 3);
    }
}

#[cfg(test)]
mod texture_perf_tests {
    #[test]
    fn test_vegetation_texture_sizes_within_budget() {
        // Perf-guard: vegetation texture sizes must stay within budget for
        // the GTX 1060 6GB target. Check the source contains the reduced
        // sizes (diff 1024, nor_gl/arm 512).
        let source = include_str!("environment.rs");
        assert!(
            source.contains("map(\"diff\"), 1024"),
            "vegetation diffuse size increased beyond 1024 (VRAM regression)"
        );
        assert!(
            source.contains("map(\"nor_gl\"), 512"),
            "vegetation normal size increased beyond 512 (VRAM regression)"
        );
    }
}
