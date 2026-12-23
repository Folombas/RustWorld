//! Shared materials and procedurally generated textures.
//!
//! Everything in the city is built from code: no image files are loaded.
//! The grass and water normal map are generated once at startup from tileable
//! noise functions and stored in `Assets<Image>`.

use bevy::asset::RenderAssetUsages;
use bevy::image::{Image, ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

use crate::util::color::hex;

/// Night-time neon palette (sRGB). Indices are shared with the building builder.
pub const NEON_COLORS: [u32; 6] = [0x00E5FF, 0xFF2D95, 0x9D4DFF, 0xFFB000, 0x39FF6A, 0xFF5A36];

/// Emissive multipliers (at full night) for each neon colour.
pub const NEON_GAIN: f32 = 16.0;

#[derive(Resource, Clone)]
pub struct CityMaterials {
    /// Vertex-coloured generic material for buildings, roads, props, trees…
    pub matte: Handle<StandardMaterial>,
    /// Grass ground (procedural texture).
    pub grass: Handle<StandardMaterial>,
    /// River water (procedural normal map, animated UVs).
    pub water: Handle<StandardMaterial>,
    /// Fountain basin water.
    pub pool_water: Handle<StandardMaterial>,
    /// Fountain jets.
    pub jet: Handle<StandardMaterial>,
    /// Lamp glass caps (warm classical lanterns).
    pub lamp_glow: Handle<StandardMaterial>,
    /// Lamp glass caps (cool white modern fixtures in the business district).
    pub lamp_cool: Handle<StandardMaterial>,
    pub window_warm: Handle<StandardMaterial>,
    pub window_cool: Handle<StandardMaterial>,
    pub window_dark: Handle<StandardMaterial>,
    /// Neon materials, one per entry of `NEON_COLORS`.
    pub neon: Vec<Handle<StandardMaterial>>,
}

impl CityMaterials {
    pub fn neon_handle(&self, idx: usize) -> Handle<StandardMaterial> {
        self.neon[idx % self.neon.len()].clone()
    }
}

/// Linear colour scaled by `gain` — used for emissive channels.
#[inline]
pub fn emissive_rgb(c: Color, gain: f32) -> LinearRgba {
    let l = c.to_linear();
    LinearRgba::rgb(l.red * gain, l.green * gain, l.blue * gain)
}

// ---------------------------------------------------------------------------
// Procedural textures
// ---------------------------------------------------------------------------

#[inline]
fn hash2(ix: i32, iy: i32, seed: u32) -> f32 {
    let mut h = (ix as u32).wrapping_mul(0x3A5B_2F1D)
        ^ (iy as u32).wrapping_mul(0x6C8E_9CF5)
        ^ seed.wrapping_mul(0x27D4_EB2D);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297A_2D39);
    h ^= h >> 15;
    (h & 0x00FF_FFFF) as f32 / 16_777_215.0
}

/// Tileable bilinear value noise with smoothstep interpolation.
fn value_noise(x: f32, y: f32, period: i32, seed: u32) -> f32 {
    let x0 = x.floor() as i32;
    let y0 = y.floor() as i32;
    let fx = x - x0 as f32;
    let fy = y - y0 as f32;
    let sx = fx * fx * (3.0 - 2.0 * fx);
    let sy = fy * fy * (3.0 - 2.0 * fy);
    let w = |ix: i32, iy: i32| hash2(ix.rem_euclid(period), iy.rem_euclid(period), seed);
    let a = w(x0, y0);
    let b = w(x0 + 1, y0);
    let c = w(x0, y0 + 1);
    let d = w(x0 + 1, y0 + 1);
    let top = a + (b - a) * sx;
    let bottom = c + (d - c) * sx;
    top + (bottom - top) * sy
}

/// Tileable fractal noise, `u`/`v` in `[0, 1)`.
fn fbm(mut u: f32, mut v: f32, base_period: i32, octaves: u32, seed: u32) -> f32 {
    u = u.rem_euclid(1.0);
    v = v.rem_euclid(1.0);
    let mut sum = 0.0;
    let mut amp = 0.5;
    let mut norm = 0.0;
    let mut period = base_period;
    for o in 0..octaves {
        sum += amp * value_noise(u * period as f32, v * period as f32, period, seed + o * 7919);
        norm += amp;
        amp *= 0.5;
        period *= 2;
    }
    sum / norm
}

fn make_image(width: u32, height: u32, data: Vec<u8>, srgb: bool, repeat: bool) -> Image {
    let format = if srgb {
        TextureFormat::Rgba8UnormSrgb
    } else {
        TextureFormat::Rgba8Unorm
    };
    let mut image = Image::new(
        Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        format,
        RenderAssetUsages::default(),
    );
    if repeat {
        image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
            address_mode_u: ImageAddressMode::Repeat,
            address_mode_v: ImageAddressMode::Repeat,
            mag_filter: ImageFilterMode::Linear,
            min_filter: ImageFilterMode::Linear,
            mipmap_filter: ImageFilterMode::Linear,
            anisotropy_clamp: 4,
            ..default()
        });
    }
    image
}

/// Lush summer lawn: soft green blotches, tiny speckles, a few sun-dried
/// patches. Tiles seamlessly.
fn generate_grass_texture(size: u32) -> Image {
    let n = size as usize;
    let mut data = Vec::with_capacity(n * n * 4);
    let dark = hex(0x3F6B24).to_srgba();
    let mid = hex(0x5F9431).to_srgba();
    let light = hex(0x86B548).to_srgba();
    let dry = hex(0x9DA648).to_srgba();
    for y in 0..n {
        for x in 0..n {
            let u = x as f32 / size as f32;
            let v = y as f32 / size as f32;
            let big = fbm(u, v, 3, 4, 11);
            let medium = fbm(u, v, 12, 3, 47);
            let fine = fbm(u, v, 48, 2, 93);
            let speck = hash2(x as i32, y as i32, 7);
            // Blend dark -> mid -> light.
            let t = (big * 0.55 + medium * 0.3 + fine * 0.15).clamp(0.0, 1.0);
            let (c0, c1, tt) = if t < 0.5 {
                (dark, mid, t * 2.0)
            } else {
                (mid, light, (t - 0.5) * 2.0)
            };
            let mut r = c0.red + (c1.red - c0.red) * tt;
            let mut g = c0.green + (c1.green - c0.green) * tt;
            let mut b = c0.blue + (c1.blue - c0.blue) * tt;
            // Sun-dried patch.
            let dry_mask = ((fbm(u, v, 5, 3, 211) - 0.62) * 6.0).clamp(0.0, 1.0) * 0.45;
            r += (dry.red - r) * dry_mask;
            g += (dry.green - g) * dry_mask;
            b += (dry.blue - b) * dry_mask;
            // Fine speckle.
            let s = (speck - 0.5) * 0.12;
            r = (r + s).clamp(0.0, 1.0);
            g = (g + s).clamp(0.0, 1.0);
            b = (b + s * 0.6).clamp(0.0, 1.0);
            data.extend_from_slice(&[
                (r * 255.0) as u8,
                (g * 255.0) as u8,
                (b * 255.0) as u8,
                255,
            ]);
        }
    }
    make_image(size, size, data, true, true)
}

/// Tileable water normal map generated from a noise height field.
fn generate_water_normal_map(size: u32) -> Image {
    let n = size as usize;
    let mut heights = vec![0.0f32; n * n];
    for y in 0..n {
        for x in 0..n {
            let u = x as f32 / size as f32;
            let v = y as f32 / size as f32;
            let a = fbm(u, v, 4, 4, 301);
            let b = fbm(u + 0.137, v + 0.271, 9, 3, 733);
            let c = (u * std::f32::consts::TAU).sin() * 0.5 + 0.5;
            let d = (v * std::f32::consts::TAU * 2.0 + a * 3.0).sin() * 0.5 + 0.5;
            heights[y * n + x] = a * 0.55 + b * 0.3 + c * d * 0.15;
        }
    }
    let mut data = Vec::with_capacity(n * n * 4);
    let at = |x: i32, y: i32| heights[(y.rem_euclid(n as i32) as usize) * n + x.rem_euclid(n as i32) as usize];
    for y in 0..n {
        for x in 0..n {
            let xi = x as i32;
            let yi = y as i32;
            let dx = (at(xi + 1, yi) - at(xi - 1, yi)) * 5.5;
            let dy = (at(xi, yi + 1) - at(xi, yi - 1)) * 5.5;
            let normal = Vec3::new(-dx, -dy, 1.0).normalize();
            data.extend_from_slice(&[
                ((normal.x * 0.5 + 0.5) * 255.0) as u8,
                ((normal.y * 0.5 + 0.5) * 255.0) as u8,
                ((normal.z * 0.5 + 0.5) * 255.0) as u8,
                255,
            ]);
        }
    }
    make_image(size, size, data, false, true)
}

// ---------------------------------------------------------------------------
// Material resource
// ---------------------------------------------------------------------------

pub fn setup_materials(
    mut commands: Commands,
    mut standard: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    let grass_tex = images.add(generate_grass_texture(256));
    let water_normal = images.add(generate_water_normal_map(128));

    let matte = standard.add(StandardMaterial {
        base_color: Color::WHITE,
        perceptual_roughness: 0.9,
        metallic: 0.0,
        reflectance: 0.35,
        ..default()
    });

    let grass = standard.add(StandardMaterial {
        base_color: Color::WHITE,
        base_color_texture: Some(grass_tex),
        perceptual_roughness: 0.96,
        metallic: 0.0,
        reflectance: 0.25,
        ..default()
    });

    let water = standard.add(StandardMaterial {
        base_color: Color::srgba(0.055, 0.21, 0.27, 0.93),
        normal_map_texture: Some(water_normal),
        perceptual_roughness: 0.07,
        metallic: 0.25,
        reflectance: 0.75,
        alpha_mode: AlphaMode::Blend,
        ..default()
    });

    let pool_water = standard.add(StandardMaterial {
        base_color: Color::srgb(0.12, 0.5, 0.62),
        emissive: LinearRgba::rgb(0.02, 0.08, 0.12),
        perceptual_roughness: 0.05,
        metallic: 0.15,
        reflectance: 0.8,
        ..default()
    });

    let jet = standard.add(StandardMaterial {
        base_color: Color::srgb(0.78, 0.9, 0.98),
        emissive: LinearRgba::rgb(0.35, 0.48, 0.58),
        perceptual_roughness: 0.25,
        metallic: 0.0,
        ..default()
    });

    let lamp_glow = standard.add(StandardMaterial {
        base_color: Color::srgb(0.9, 0.82, 0.62),
        emissive: LinearRgba::rgb(0.6, 0.4, 0.18),
        perceptual_roughness: 0.4,
        ..default()
    });
    let lamp_cool = standard.add(StandardMaterial {
        base_color: Color::srgb(0.82, 0.88, 0.94),
        emissive: LinearRgba::rgb(0.35, 0.45, 0.55),
        perceptual_roughness: 0.35,
        ..default()
    });

    // Windows: the base colour is dark glass for daytime; emission is driven
    // by the time-of-day system.
    let window_warm = standard.add(StandardMaterial {
        base_color: Color::srgb(0.13, 0.14, 0.16),
        emissive: LinearRgba::BLACK,
        perceptual_roughness: 0.12,
        metallic: 0.35,
        reflectance: 0.65,
        ..default()
    });
    let window_cool = standard.add(StandardMaterial {
        base_color: Color::srgb(0.10, 0.14, 0.19),
        emissive: LinearRgba::BLACK,
        perceptual_roughness: 0.08,
        metallic: 0.5,
        reflectance: 0.7,
        ..default()
    });
    let window_dark = standard.add(StandardMaterial {
        base_color: Color::srgb(0.045, 0.06, 0.08),
        emissive: LinearRgba::BLACK,
        perceptual_roughness: 0.06,
        metallic: 0.55,
        reflectance: 0.75,
        ..default()
    });

    let mut neon = Vec::new();
    for c in NEON_COLORS {
        neon.push(standard.add(StandardMaterial {
            base_color: Color::srgb(0.04, 0.04, 0.05),
            emissive: emissive_rgb(hex(c), 1.2),
            perceptual_roughness: 0.3,
            ..default()
        }));
    }

    commands.insert_resource(CityMaterials {
        matte,
        grass,
        water,
        pool_water,
        jet,
        lamp_glow,
        lamp_cool,
        window_warm,
        window_cool,
        window_dark,
        neon,
    });
}
