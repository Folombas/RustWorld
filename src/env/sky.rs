//! Custom sky dome material: a raw WGSL fragment shader with a single uniform
//! block (colours, sun/moon directions, animation parameters, camera position).

use bevy::asset::RenderAssetUsages;
use bevy::mesh::Indices;
use bevy::prelude::*;
use bevy::reflect::TypePath;
use bevy::render::render_resource::{AsBindGroup, PrimitiveTopology, ShaderType};
use bevy::shader::ShaderRef;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

/// Keep in sync with `SkyUniform` in `assets/shaders/sky.wgsl` (10 × vec4).
#[derive(Clone, Copy, Debug, ShaderType)]
pub struct SkyUniform {
    pub zenith: Vec4,
    pub horizon: Vec4,
    pub ground: Vec4,
    pub sun_color: Vec4,
    pub cloud_lit: Vec4,
    pub cloud_shadow: Vec4,
    pub sun_dir: Vec4,
    pub moon_dir: Vec4,
    pub params: Vec4,
    pub camera_pos: Vec4,
}

impl Default for SkyUniform {
    fn default() -> Self {
        Self {
            zenith: Vec4::new(0.13, 0.34, 0.75, 1.0),
            horizon: Vec4::new(0.68, 0.82, 0.95, 1.0),
            ground: Vec4::new(0.55, 0.66, 0.75, 1.0),
            sun_color: Vec4::new(1.0, 0.95, 0.85, 1.0),
            cloud_lit: Vec4::new(1.0, 0.99, 0.96, 1.0),
            cloud_shadow: Vec4::new(0.62, 0.69, 0.8, 1.0),
            sun_dir: Vec4::new(0.0, 1.0, 0.0, 1.0),
            moon_dir: Vec4::new(0.0, -1.0, 0.0, 0.0),
            params: Vec4::new(0.0, 0.0, 1.0, 0.0),
            camera_pos: Vec4::new(0.0, 50.0, 0.0, 1.0),
        }
    }
}

#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
pub struct SkyMaterial {
    #[uniform(0)]
    pub params: SkyUniform,
}

impl Material for SkyMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/sky.wgsl".into()
    }
}

/// Handle to the single sky material instance updated every frame.
#[derive(Resource, Clone)]
pub struct SkyHandle(pub Handle<SkyMaterial>);

pub fn setup_sky(mut commands: Commands, mut materials: ResMut<Assets<SkyMaterial>>) {
    let handle = materials.add(SkyMaterial {
        params: SkyUniform::default(),
    });
    commands.insert_resource(SkyHandle(handle));
}

/// Inside-out UV sphere (we look at it from the inside, while the PBR pipeline
/// culls back faces). Slightly denser near the horizon is unnecessary here.
pub fn build_sky_sphere(radius: f32) -> Mesh {
    let lat = 28u32;
    let lon = 56u32;
    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut normals: Vec<[f32; 3]> = Vec::new();
    let mut uvs: Vec<[f32; 2]> = Vec::new();
    for i in 0..=lat {
        let phi = -FRAC_PI_2 + PI * i as f32 / lat as f32;
        let (sp, cp) = phi.sin_cos();
        for j in 0..=lon {
            let th = TAU * j as f32 / lon as f32;
            let (st, ct) = th.sin_cos();
            let dir = Vec3::new(cp * ct, sp, cp * st);
            positions.push([dir.x * radius, dir.y * radius, dir.z * radius]);
            normals.push([-dir.x, -dir.y, -dir.z]);
            uvs.push([j as f32 / lon as f32, i as f32 / lat as f32]);
        }
    }
    let stride = lon + 1;
    let mut indices: Vec<u32> = Vec::with_capacity((lat * lon * 6) as usize);
    for i in 0..lat {
        for j in 0..lon {
            let a = i * stride + j;
            let b = (i + 1) * stride + j;
            let c = (i + 1) * stride + j + 1;
            let d = i * stride + j + 1;
            // Inverted winding compared to an outward-facing sphere.
            indices.extend_from_slice(&[a, c, b, a, d, c]);
        }
    }
    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    mesh.insert_indices(Indices::U32(indices));
    mesh
}
