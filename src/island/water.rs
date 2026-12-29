//! Water: a shallow-water simulation on the terrain grid and its rendering.
//!
//! Uses the "virtual pipes" model: every grid point holds a water column, neighbors exchange
//! water through pipes driven by the difference in water surface height. Water therefore flows
//! downhill, fills hollows, backs up behind obstacles and reacts to any change of the ground
//! (roads today, a terraforming tool later), because each step reads the current terrain.
//!
//! The sea around the island is a fixed-level reservoir (the border cells); springs add water.
//! The water surface is a mesh rebuilt from the simulation; `assets/shaders/water.wesl` draws
//! ripples that drift with the simulated flow, foam on fast or shallow water and depth tinting.

use bevy::{
    asset::RenderAssetUsages,
    camera::visibility::NoFrustumCulling,
    light::NotShadowCaster,
    mesh::{Indices, PrimitiveTopology, VertexAttributeValues},
    pbr::{ExtendedMaterial, MaterialExtension},
    prelude::*,
    render::render_resource::AsBindGroup,
    shader::ShaderRef,
};

use crate::env::lighting::{DayCycle, sun_elevation_deg};
use crate::island::terrain::{CELL, HALF, Heightmap, WATER_LEVEL, assets_dir, to_grid, vertex_pos};
use crate::island::{CITY_ELEV, CITY_SCALE, CITY_X, CITY_Z, smoothstep};
use crate::plan::river_center_z;

const SIDE: usize = Heightmap::SIDE;
const GRAVITY: f32 = 9.81;
/// Simulation step. Small enough to stay stable for the deepest lake cells.
const STEP: f32 = 1.0 / 30.0;
/// Most steps run in one frame, so a hitch doesn't snowball.
const MAX_STEPS_PER_FRAME: u32 = 4;
/// Steps simulated at startup so the river is already flowing when the game opens.
const WARMUP_STEPS: u32 = 1400;
const WARMUP_STEP: f32 = 0.15;
/// Manning roughness of the river bed (natural channel).
const MANNING_N: f32 = 0.035;

pub type WaterMaterial = ExtendedMaterial<StandardMaterial, WaterExtension>;

#[derive(Clone, Copy, Debug)]
pub struct Spring {
    pub pos: Vec2,
    /// Flow in cubic meters per second.
    pub flow: f32,
}

#[derive(Resource)]
pub struct WaterSim {
    pub depth: Vec<f32>,
    /// Outflow through the pipes to the -x, +x, -z, +z neighbors (m^3/s).
    flux: Vec<[f32; 4]>,
    /// Depth-averaged velocity (m/s), x and z.
    pub velocity: Vec<Vec2>,
    pub springs: Vec<Spring>,
    accumulator: f32,
    /// Set when the depth changed and the mesh needs a refresh.
    changed: bool,
}

impl WaterSim {
    pub fn load_and_warm(hm: &Heightmap) -> Self {
        let path = assets_dir().join("terrain").join("springs.txt");
        let mut springs = std::fs::read_to_string(&path)
            .map(|text| parse_springs(&text))
            .unwrap_or_else(|e| {
                warn!("{}: {e}, the river will have no source", path.display());
                Vec::new()
            });
        // City river source: two springs at the closed west end of the carved channel.
        for lx in [-268.0f32, -242.0] {
            let pos = Vec2::new(
                CITY_X + CITY_SCALE * lx,
                CITY_Z + CITY_SCALE * river_center_z(lx),
            );
            springs.push(Spring { pos, flow: 24.0 });
        }
        let mut sim = Self {
            depth: hm.initial_water.clone(),
            flux: vec![[0.0; 4]; SIDE * SIDE],
            velocity: vec![Vec2::ZERO; SIDE * SIDE],
            springs,
            accumulator: 0.0,
            changed: true,
        };
        let t = std::time::Instant::now();
        for _ in 0..WARMUP_STEPS {
            sim.step(WARMUP_STEP, &hm.height);
        }
        info!(
            "island water warm-up: {:.0} ms ({WARMUP_STEPS} steps)",
            t.elapsed().as_secs_f32() * 1000.0
        );
        sim
    }

    /// Water depth at a world position (bilinear).
    pub fn depth_at(&self, p: Vec2) -> f32 {
        let g = to_grid(p).clamp(Vec2::ZERO, Vec2::splat((SIDE - 1) as f32 - 0.001));
        let (i, j) = (g.x as usize, g.y as usize);
        let (fx, fz) = (g.x - i as f32, g.y - j as f32);
        let d = |a: usize, b: usize| self.depth[b * SIDE + a];
        let top = d(i, j) * (1.0 - fx) + d(i + 1, j) * fx;
        let bottom = d(i, j + 1) * (1.0 - fx) + d(i + 1, j + 1) * fx;
        top * (1.0 - fz) + bottom * fz
    }

    /// Advances the simulation by `dt` seconds over the terrain `ground`.
    pub fn step(&mut self, dt: f32, ground: &[f32]) {
        let n = SIDE;
        let area = CELL * CELL;
        // Each pipe has length CELL and a cross-section CELL wide and as deep as the water
        // it drains (upwind), so flux += dt * (CELL * d) * g * dh / CELL = dt * g * d * dh.
        // A fixed CELL^2 cross-section would accelerate shallow water as if it were 4 m deep.
        let damping = 0.999;
        let manning = GRAVITY * MANNING_N * MANNING_N;

        // 1. Update outflow through each pipe.
        for j in 0..n {
            for i in 0..n {
                let idx = j * n + i;
                // Flush ultra-thin films to exact zero: long runs of tiny residuals
                // turn into denormal floats, which make every later step 6-8x slower.
                let d = if self.depth[idx] < 1e-5 {
                    0.0
                } else {
                    self.depth[idx]
                };
                self.depth[idx] = d;
                let h = ground[idx] + d;
                let surface = |o: usize| ground[o] + self.depth[o];
                let k = dt * GRAVITY * d;
                let mut f = self.flux[idx];
                // Bed friction (Manning): shallow fast water is slowed the most, which keeps
                // streams from racing downhill as a thin film.
                let speed = self.velocity[idx].length();
                if speed > 0.0 {
                    let dm = d.max(0.05);
                    let friction = 1.0 / (1.0 + dt * manning * speed / (dm * dm.cbrt()));
                    for v in &mut f {
                        *v *= friction;
                    }
                }
                f[0] = if i > 0 {
                    (f[0] * damping + k * (h - surface(idx - 1))).max(0.0)
                } else {
                    0.0
                };
                f[1] = if i + 1 < n {
                    (f[1] * damping + k * (h - surface(idx + 1))).max(0.0)
                } else {
                    0.0
                };
                f[2] = if j > 0 {
                    (f[2] * damping + k * (h - surface(idx - n))).max(0.0)
                } else {
                    0.0
                };
                f[3] = if j + 1 < n {
                    (f[3] * damping + k * (h - surface(idx + n))).max(0.0)
                } else {
                    0.0
                };
                // Never send away more water than the column holds.
                let out = (f[0] + f[1] + f[2] + f[3]) * dt;
                let volume = d * area;
                if out > volume {
                    let s = if out > 0.0 { volume / out } else { 0.0 };
                    for v in &mut f {
                        *v *= s;
                    }
                }
                for v in &mut f {
                    if *v < 1e-7 {
                        *v = 0.0;
                    }
                }
                self.flux[idx] = f;
            }
        }

        // 2. Move water and derive velocities.
        for j in 0..n {
            for i in 0..n {
                let idx = j * n + i;
                let f = self.flux[idx];
                let from_left = if i > 0 { self.flux[idx - 1][1] } else { 0.0 };
                let from_right = if i + 1 < n {
                    self.flux[idx + 1][0]
                } else {
                    0.0
                };
                let from_top = if j > 0 { self.flux[idx - n][3] } else { 0.0 };
                let from_bottom = if j + 1 < n {
                    self.flux[idx + n][2]
                } else {
                    0.0
                };
                let inflow = from_left + from_right + from_top + from_bottom;
                let outflow = f[0] + f[1] + f[2] + f[3];
                let old = self.depth[idx];
                let mut new = (old + dt * (inflow - outflow) / area).max(0.0);
                if new < 1e-5 {
                    new = 0.0;
                }
                self.depth[idx] = new;

                let mean = 0.5 * (old + new);
                self.velocity[idx] = if mean > 0.02 {
                    let wx = 0.5 * (from_left - f[0] + f[1] - from_right);
                    let wz = 0.5 * (from_top - f[2] + f[3] - from_bottom);
                    (Vec2::new(wx, wz) / (CELL * mean)).clamp_length_max(6.0)
                } else {
                    Vec2::ZERO
                };
            }
        }

        // 3. Springs feed the river.
        for s in &self.springs {
            let g = to_grid(s.pos).round();
            let (ci, cj) = (g.x as i32, g.y as i32);
            // Spread over 3x3 points so the source doesn't spike.
            let per = s.flow * dt / (9.0 * area);
            for dj in -1..=1 {
                for di in -1..=1 {
                    let (a, b) = (ci + di, cj + dj);
                    if a >= 0 && b >= 0 && (a as usize) < n && (b as usize) < n {
                        self.depth[b as usize * n + a as usize] += per;
                    }
                }
            }
        }

        // 4. The lake at the border holds a fixed level and absorbs whatever flows in.
        for t in 0..n {
            for idx in [t, (n - 1) * n + t, t * n, t * n + n - 1] {
                self.depth[idx] = (WATER_LEVEL - ground[idx]).max(0.0);
            }
        }
        self.changed = true;
    }
}

fn parse_springs(text: &str) -> Vec<Spring> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter_map(|l| {
            let v: Vec<f32> = l
                .split_whitespace()
                .filter_map(|t| t.parse().ok())
                .collect();
            (v.len() >= 3).then(|| Spring {
                pos: Vec2::new(v[0], v[1]),
                flow: v[2],
            })
        })
        .collect()
}

pub fn simulate(mut sim: ResMut<WaterSim>, hm: Res<Heightmap>, time: Res<Time>) {
    sim.accumulator += time.delta_secs();
    let mut steps = 0;
    while sim.accumulator >= STEP && steps < MAX_STEPS_PER_FRAME {
        sim.step(STEP, &hm.height);
        sim.accumulator -= STEP;
        steps += 1;
    }
    if steps == MAX_STEPS_PER_FRAME {
        sim.accumulator = 0.0;
    }
}

// ---------------------------------------------------------------------------------------------
// Rendering
// ---------------------------------------------------------------------------------------------

#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
pub struct WaterExtension {
    /// rgb: shallow water tint.
    #[uniform(100)]
    pub shallow: LinearRgba,
    /// rgb: deep water tint.
    #[uniform(100)]
    pub deep: LinearRgba,
    /// x: ripple scale, y: ripple strength, z: foam amount, w: unused.
    #[uniform(100)]
    pub params: Vec4,
    /// rgb: sky reflection tint (blue by day, warm at sunrise/sunset, dark at night).
    /// Computed on the CPU from the sun elevation so the shader stays cheap.
    #[uniform(100)]
    pub sky_tint: LinearRgba,
}

impl MaterialExtension for WaterExtension {
    fn fragment_shader() -> ShaderRef {
        "shaders/water.wesl".into()
    }
}

#[derive(Component)]
pub struct WaterSurface;

/// Grid vertices first, then the lake ring around the map.
const RING_VERTS: usize = 8;

pub fn spawn_water(
    mut commands: Commands,
    sim: Res<WaterSim>,
    hm: Res<Heightmap>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<WaterMaterial>>,
) {
    let n = SIDE;
    let mut indices: Vec<u32> = Vec::with_capacity((n - 1) * (n - 1) * 6 + 24);
    for j in 0..n - 1 {
        for i in 0..n - 1 {
            let a = (j * n + i) as u32;
            let (b, c, d) = (a + 1, a + n as u32, a + n as u32 + 1);
            // Same diagonal as the terrain, wound counter-clockwise seen from above.
            indices.extend_from_slice(&[a, c, d, a, d, b]);
        }
    }
    // Lake ring: an inner square on the map border and an outer square far away.
    let base = (n * n) as u32;
    let (inner, outer) = (base, base + 4);
    for k in 0..4u32 {
        let (i0, i1, o0, o1) = (
            inner + k,
            inner + (k + 1) % 4,
            outer + k,
            outer + (k + 1) % 4,
        );
        indices.extend_from_slice(&[i0, o0, o1, i0, o1, i1]);
    }

    let vertex_count = n * n + RING_VERTS;
    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vec![[0.0f32; 3]; vertex_count])
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_NORMAL,
        vec![[0.0f32, 1.0, 0.0]; vertex_count],
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0f32; 2]; vertex_count])
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_1, vec![[0.0f32; 2]; vertex_count])
    .with_inserted_indices(Indices::U32(indices));
    let mut scratch = Vec::new();
    write_surface(&mut mesh, &sim, &hm, &mut scratch);
    fix_ring_winding(&mut mesh);

    commands.spawn((
        Name::new("Water"),
        WaterSurface,
        Mesh3d(meshes.add(mesh)),
        MeshMaterial3d(materials.add(WaterMaterial {
            base: StandardMaterial {
                base_color: Color::WHITE,
                alpha_mode: AlphaMode::Blend,
                perceptual_roughness: 0.16,
                reflectance: 0.5,
                double_sided: true,
                cull_mode: None,
                ..default()
            },
            extension: WaterExtension {
                shallow: LinearRgba::from(Color::srgb(0.25, 0.52, 0.55)),
                deep: LinearRgba::from(Color::srgb(0.05, 0.19, 0.30)),
                params: Vec4::new(0.2, 0.55, 0.8, 1.0),
                sky_tint: LinearRgba::rgb(0.62, 0.76, 0.90),
            },
        })),
        Transform::default(),
        NoFrustumCulling,
        NotShadowCaster,
    ));
}

/// Makes the lake ring triangles face up regardless of corner order.
fn fix_ring_winding(mesh: &mut Mesh) {
    let positions: Vec<[f32; 3]> = match mesh.attribute(Mesh::ATTRIBUTE_POSITION) {
        Some(VertexAttributeValues::Float32x3(p)) => p.clone(),
        _ => return,
    };
    if let Some(Indices::U32(idx)) = mesh.indices_mut() {
        let start = idx.len() - 24;
        for tri in idx[start..].as_chunks_mut::<3>().0 {
            let p = |k: u32| Vec3::from(positions[k as usize]);
            let n = (p(tri[1]) - p(tri[0])).cross(p(tri[2]) - p(tri[0]));
            if n.y < 0.0 {
                tri.swap(1, 2);
            }
        }
    }
}

pub fn update_water_mesh(
    mut sim: ResMut<WaterSim>,
    hm: Res<Heightmap>,
    time: Res<Time>,
    surface: Query<&Mesh3d, With<WaterSurface>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut accum: Local<f32>,
    mut surface_scratch: Local<Vec<f32>>,
) {
    if !sim.changed {
        return;
    }
    // The simulation runs at 30 Hz; rewriting all ~66k surface vertices is
    // expensive, so push mesh updates at 15 Hz. `changed` stays set so the
    // next frame retries until the accumulator allows a write.
    *accum += time.delta_secs();
    if *accum < 1.0 / 15.0 {
        return;
    }
    *accum = 0.0;
    sim.changed = false;
    let Ok(handle) = surface.single() else {
        return;
    };
    if let Some(mut mesh) = meshes.get_mut(&handle.0) {
        write_surface(&mut mesh, &sim, &hm, &mut surface_scratch);
    }
}

/// Writes water surface heights, normals, depth (uv0.x) and flow velocity (uv1) into the mesh.
/// `scratch` is a reusable buffer for precomputed surface heights (avoids recomputing
/// the surface closure 5x per vertex: once for position, 4x for normal).
fn write_surface(mesh: &mut Mesh, sim: &WaterSim, hm: &Heightmap, scratch: &mut Vec<f32>) {
    let n = SIDE;
    let total = n * n;

    // Precompute all surface heights once into the scratch buffer.
    scratch.clear();
    scratch.reserve(total);
    for idx in 0..total {
        let d = sim.depth[idx];
        let h = if d > 0.01 {
            hm.height[idx] + d - CITY_ELEV
        } else {
            hm.height[idx] - 0.4 - CITY_ELEV
        };
        scratch.push(h);
    }
    let surface = |i: usize, j: usize| scratch[j * n + i];

    if let Some(VertexAttributeValues::Float32x3(pos)) =
        mesh.attribute_mut(Mesh::ATTRIBUTE_POSITION)
    {
        for j in 0..n {
            for i in 0..n {
                let p = vertex_pos(i, j);
                pos[j * n + i] = [p.x, surface(i, j), p.y];
            }
        }
        // The sea reaches the horizon (the camera sees up to 20 km).
        let far = 20_000.0;
        let ring = [
            [-HALF, -HALF],
            [HALF, -HALF],
            [HALF, HALF],
            [-HALF, HALF],
            [-far, -far],
            [far, -far],
            [far, far],
            [-far, far],
        ];
        for (k, c) in ring.iter().enumerate() {
            pos[n * n + k] = [c[0], WATER_LEVEL - CITY_ELEV, c[1]];
        }
    }
    if let Some(VertexAttributeValues::Float32x3(nrm)) = mesh.attribute_mut(Mesh::ATTRIBUTE_NORMAL)
    {
        for j in 0..n {
            for i in 0..n {
                let (l, r) = (
                    surface(i.saturating_sub(1), j),
                    surface((i + 1).min(n - 1), j),
                );
                let (t, b) = (
                    surface(i, j.saturating_sub(1)),
                    surface(i, (j + 1).min(n - 1)),
                );
                let v = Vec3::new(l - r, 2.0 * CELL, t - b).normalize();
                nrm[j * n + i] = v.to_array();
            }
        }
    }
    if let Some(VertexAttributeValues::Float32x2(uv)) = mesh.attribute_mut(Mesh::ATTRIBUTE_UV_0) {
        for (k, d) in sim.depth.iter().enumerate() {
            uv[k] = [*d, 0.0];
        }
        for k in 0..RING_VERTS {
            uv[n * n + k] = [8.0, 0.0];
        }
    }
    if let Some(VertexAttributeValues::Float32x2(uv)) = mesh.attribute_mut(Mesh::ATTRIBUTE_UV_1) {
        for (k, v) in sim.velocity.iter().enumerate() {
            uv[k] = [v.x, v.y];
        }
    }
}

/// Keeps the water's sky reflection in sync with the day–night cycle: blue by
/// day, warm orange around sunrise/sunset, nearly black at night. The tint is
/// computed on the CPU so the fragment shader stays cheap; the material is only
/// touched when the value actually moved.
pub fn update_water_lighting(
    cycle: Res<DayCycle>,
    surface: Query<&MeshMaterial3d<WaterMaterial>, With<WaterSurface>>,
    mut materials: ResMut<Assets<WaterMaterial>>,
) {
    let Ok(mat) = surface.single() else {
        return;
    };
    let Some(mut material) = materials.get_mut(&mat.0) else {
        return;
    };
    let elev = sun_elevation_deg(cycle.hour);
    // Day factor: 0 at/below the horizon, 1 high in the sky.
    let day_f = smoothstep(-2.0, 18.0, elev);
    // Dusk warmth: a bell around the horizon, only while the sun is up-ish.
    let dusk_f = (1.0 - (elev.abs() / 12.0).min(1.0)) * smoothstep(-10.0, -2.0, elev);
    let night = Vec3::new(0.02, 0.035, 0.07);
    let day_c = Vec3::new(0.62, 0.76, 0.90);
    let dusk_c = Vec3::new(1.0, 0.5, 0.22);
    let mut tint = night.lerp(day_c, day_f);
    tint = tint.lerp(dusk_c, dusk_f * 0.85);
    let old = material.extension.sky_tint;
    if (old.red - tint.x).abs() > 1e-4
        || (old.green - tint.y).abs() > 1e-4
        || (old.blue - tint.z).abs() > 1e-4
    {
        material.extension.sky_tint = LinearRgba::rgb(tint.x, tint.y, tint.z);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn springs_parser_skips_comments_and_malformed_lines() {
        let text = "# spring x z flow\n\n1.0 2.0 3.5\nbroken\n4.0 5.0\n7.0 8.0 9.0\n";
        let springs = parse_springs(text);
        assert_eq!(springs.len(), 2);
        assert_eq!(springs[0].pos, Vec2::new(1.0, 2.0));
        assert_eq!(springs[0].flow, 3.5);
        assert_eq!(springs[1].pos, Vec2::new(7.0, 8.0));
        assert_eq!(springs[1].flow, 9.0);
    }

    /// The simulation is a pure function of its state: identical inputs must
    /// produce bit-identical results, and the state must stay finite.
    #[test]
    fn simulation_is_deterministic_and_finite() {
        let n = SIDE * SIDE;
        let ground = vec![10.0f32; n]; // flat synthetic terrain
        let make = || WaterSim {
            depth: vec![0.0; n],
            flux: vec![[0.0; 4]; n],
            velocity: vec![Vec2::ZERO; n],
            springs: vec![Spring {
                pos: Vec2::new(0.0, 0.0),
                flow: 5.0,
            }],
            accumulator: 0.0,
            changed: false,
        };
        let (mut a, mut b) = (make(), make());
        for _ in 0..120 {
            a.step(STEP, &ground);
            b.step(STEP, &ground);
        }
        assert_eq!(
            a.depth, b.depth,
            "identical inputs must give identical depth"
        );
        assert_eq!(
            a.velocity, b.velocity,
            "identical inputs must give identical velocity"
        );
        assert!(
            a.depth.iter().all(|d| d.is_finite()),
            "depth must stay finite"
        );
        assert!(
            a.velocity.iter().all(|v| v.is_finite()),
            "velocity must stay finite"
        );
    }
}

#[cfg(test)]
mod perf_tests {
    #[test]
    fn test_water_mesh_update_rate_within_budget() {
        // Perf-guard: water mesh update should be throttled to at most
        // 15 Hz for the GTX 1060 target hardware. Check the source
        // contains the 15 Hz throttle constant.
        let source = include_str!("water.rs");
        assert!(
            source.contains("if *accum < 1.0 / 15.0 {"),
            "water mesh update rate increased beyond 15 Hz (perf regression)"
        );
    }
}
