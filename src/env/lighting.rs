//! Day–night cycle: sun & moon, ambient light, fog, sky colours, lamp lights
//! and emissive materials.
//!
//! Time is measured in *game hours* `[0, 24)`. The sun rises at 05:00, reaches
//! its maximum elevation at 13:00 (solar noon) and sets at 21:00. The moon
//! follows an analogous arc during the night (21:00 → 05:00).

use bevy::post_process::bloom::Bloom;
use bevy::light::CascadeShadowConfigBuilder;
use bevy::pbr::FogFalloff;
use bevy::prelude::*;
use std::f32::consts::PI;

use crate::city::materials::{emissive_rgb, CityMaterials, NEON_COLORS, NEON_GAIN};
use crate::city::props::LampLight;
use crate::config::*;
use crate::env::sky::{SkyHandle, SkyMaterial};
use crate::util::color::hex;

// ---------------------------------------------------------------------------
// Resources & components
// ---------------------------------------------------------------------------

#[derive(Resource)]
pub struct DayCycle {
    /// Current time of day in hours `[0, 24)`.
    pub hour: f32,
    /// Game hours per real second.
    pub speed: f32,
    pub paused: bool,
    /// Real seconds elapsed since launch — drives cloud drift & star twinkle.
    pub cloud_time: f32,
}

impl Default for DayCycle {
    fn default() -> Self {
        Self {
            hour: 10.5,
            speed: HOURS_PER_SECOND_DEFAULT,
            paused: false,
            cloud_time: 0.0,
        }
    }
}

#[derive(Component)]
pub struct SunLight;

#[derive(Component)]
pub struct MoonLight;

// ---------------------------------------------------------------------------
// Palettes
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct Pal {
    zenith: Vec3,
    horizon: Vec3,
    ground: Vec3,
    sun: Vec3,
    cloud_lit: Vec3,
    cloud_shadow: Vec3,
    ambient: Vec3,
    fog: Vec3,
}

fn lin(v: u32) -> Vec3 {
    let l = hex(v).to_linear();
    Vec3::new(l.red, l.green, l.blue)
}

fn lerp3(a: Vec3, b: Vec3, t: f32) -> Vec3 {
    a + (b - a) * t
}

impl Pal {
    fn mix3(a: Self, b: Self, c: Self, wa: f32, wb: f32, wc: f32) -> Self {
        let mix = |x: Vec3, y: Vec3, z: Vec3| x * wa + y * wb + z * wc;
        Self {
            zenith: mix(a.zenith, b.zenith, c.zenith),
            horizon: mix(a.horizon, b.horizon, c.horizon),
            ground: mix(a.ground, b.ground, c.ground),
            sun: mix(a.sun, b.sun, c.sun),
            cloud_lit: mix(a.cloud_lit, b.cloud_lit, c.cloud_lit),
            cloud_shadow: mix(a.cloud_shadow, b.cloud_shadow, c.cloud_shadow),
            ambient: mix(a.ambient, b.ambient, c.ambient),
            fog: mix(a.fog, b.fog, c.fog),
        }
    }
}

fn day_palette() -> Pal {
    Pal {
        zenith: lin(0x1d63dc),
        horizon: lin(0x8dcbff),
        ground: lin(0x94b2c6),
        sun: lin(0xfff4e0),
        cloud_lit: lin(0xffffff),
        cloud_shadow: lin(0x93aacb),
        ambient: lin(0x9fc2ff),
        fog: lin(0xb4d3ef),
    }
}

fn sunset_palette() -> Pal {
    Pal {
        zenith: lin(0x2b3c92),
        horizon: lin(0xff7a2e),
        ground: lin(0x6e5060),
        sun: lin(0xff8a3a),
        cloud_lit: lin(0xffb070),
        cloud_shadow: lin(0x5c4678),
        ambient: lin(0xbf93a2),
        fog: lin(0xe29a74),
    }
}

fn night_palette() -> Pal {
    Pal {
        zenith: lin(0x050b22),
        horizon: lin(0x15254f),
        ground: lin(0x070c1a),
        sun: lin(0xff7a4a),
        cloud_lit: lin(0x34426e),
        cloud_shadow: lin(0x0c1428),
        ambient: lin(0x5a74c0),
        fog: lin(0x0e1830),
    }
}

#[inline]
fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn lin_to_color(v: Vec3) -> Color {
    LinearRgba::rgb(v.x, v.y, v.z).into()
}

// ---------------------------------------------------------------------------
// Startup
// ---------------------------------------------------------------------------

pub fn setup_lights(mut commands: Commands) {
    // Sun: strong warm-white key light with cascaded shadow maps.
    commands.spawn((
        Name::new("Sun"),
        SunLight,
        DirectionalLight {
            color: Color::WHITE,
            illuminance: 42_000.0,
            shadow_maps_enabled: true,
            ..default()
        },
        CascadeShadowConfigBuilder {
            num_cascades: 4,
            first_cascade_far_bound: 45.0,
            maximum_distance: 450.0,
            ..default()
        }
        .build(),
        Transform::from_xyz(100.0, 200.0, 100.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));

    // Moon: soft cool fill for the night, no shadows (cheap and subtle).
    commands.spawn((
        Name::new("Moon"),
        MoonLight,
        DirectionalLight {
            color: Color::srgb(0.62, 0.74, 1.0),
            illuminance: 0.0,
            shadow_maps_enabled: false,
            ..default()
        },
        Transform::from_xyz(-100.0, 200.0, -100.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));
}

// ---------------------------------------------------------------------------
// Per-frame update
// ---------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
pub fn update_environment(
    time: Res<Time>,
    mut cycle: ResMut<DayCycle>,
    mut sun_q: Query<&mut DirectionalLight, (With<SunLight>, Without<MoonLight>)>,
    mut moon_q: Query<&mut DirectionalLight, (With<MoonLight>, Without<SunLight>)>,
    mut sun_tf: Query<&mut Transform, (With<SunLight>, Without<MoonLight>)>,
    mut moon_tf: Query<&mut Transform, (With<MoonLight>, Without<SunLight>)>,
    mut ambient: ResMut<GlobalAmbientLight>,
    mut sky_mats: ResMut<Assets<SkyMaterial>>,
    sky_handle: Res<SkyHandle>,
    mut std_mats: ResMut<Assets<StandardMaterial>>,
    mats: Res<CityMaterials>,
    mut lamp_lights: Query<(&mut PointLight, &LampLight)>,
    mut fog_q: Query<&mut DistanceFog, With<Camera3d>>,
    cam_q: Query<&GlobalTransform, With<Camera3d>>,
) {
    // ---- Advance clock --------------------------------------------------------
    let dt = time.delta_secs().min(0.1);
    cycle.cloud_time += dt;
    if !cycle.paused {
        cycle.hour = (cycle.hour + cycle.speed * dt).rem_euclid(24.0);
    }
    let hour = cycle.hour;

    // ---- Sun & moon geometry ---------------------------------------------------
    let s = (hour - SUNRISE_HOUR) / (SUNSET_HOUR - SUNRISE_HOUR);
    let sun_ang = PI * s;
    let sun_elev = MAX_SUN_ELEVATION_DEG * sun_ang.sin();
    let sun_er = sun_elev.to_radians();
    let sun_dir = Vec3::new(
        sun_ang.cos() * sun_er.cos(),
        sun_er.sin(),
        sun_ang.sin() * sun_er.cos(),
    )
    .normalize_or_zero();

    let m = (hour - SUNSET_HOUR).rem_euclid(24.0) / (24.0 - (SUNSET_HOUR - SUNRISE_HOUR));
    let moon_ang = PI * m;
    let moon_elev = MAX_MOON_ELEVATION_DEG * moon_ang.sin();
    let moon_er = moon_elev.to_radians();
    let moon_dir = Vec3::new(
        moon_ang.cos() * moon_er.cos(),
        moon_er.sin(),
        moon_ang.sin() * moon_er.cos(),
    )
    .normalize_or_zero();

    // ---- Factors ---------------------------------------------------------------
    let day_t = smoothstep(2.0, 14.0, sun_elev);
    let night_t = 1.0 - smoothstep(-9.0, -1.5, sun_elev);
    let twilight = (1.0 - day_t - night_t).clamp(0.0, 1.0);
    let lamp = 1.0 - smoothstep(-2.0, 4.0, sun_elev);
    let sun_factor = smoothstep(-1.5, 10.0, sun_elev);
    let moon_factor = smoothstep(-1.0, 7.0, moon_elev) * (1.0 - smoothstep(-1.0, 9.0, sun_elev));
    let win_factor = 1.0 - smoothstep(-5.0, 2.5, sun_elev);

    // ---- Palette ---------------------------------------------------------------
    let pal = Pal::mix3(day_palette(), sunset_palette(), night_palette(), day_t, twilight, night_t);

    // ---- Sun light -------------------------------------------------------------
    let warm = smoothstep(0.0, 22.0, sun_elev);
    let sun_col = lerp3(lin(0xff9a4d), lin(0xfff3e0), warm);
    if let Ok(mut light) = sun_q.single_mut() {
        light.color = lin_to_color(sun_col);
        light.illuminance = sun_factor * 42_000.0;
        light.shadow_maps_enabled = sun_factor > 0.01;
    }
    if let Ok(mut tf) = sun_tf.single_mut() {
        let dir = if sun_dir.length_squared() > 0.5 { sun_dir } else { Vec3::Y };
        *tf = Transform::from_translation(dir * 260.0).looking_to(-dir, Vec3::Y);
    }

    // ---- Moon light ------------------------------------------------------------
    if let Ok(mut light) = moon_q.single_mut() {
        light.illuminance = moon_factor * 2_600.0;
    }
    if let Ok(mut tf) = moon_tf.single_mut() {
        let dir = if moon_dir.length_squared() > 0.5 { moon_dir } else { Vec3::Y };
        *tf = Transform::from_translation(dir * 260.0).looking_to(-dir, Vec3::Y);
    }

    // ---- Ambient ---------------------------------------------------------------
    ambient.color = lin_to_color(pal.ambient);
    ambient.brightness = 360.0 * day_t + 190.0 * twilight + 36.0 * night_t;

    // ---- Sky uniform -----------------------------------------------------------
    let cam_pos = cam_q.iter().next().map(|t| t.translation()).unwrap_or(Vec3::new(0.0, 40.0, 0.0));
    let sun_w = smoothstep(-3.0, 1.5, sun_elev);
    let moon_w = moon_factor * 1.0;
    if let Some(mut mat) = sky_mats.get_mut(&sky_handle.0) {
        mat.params = crate::env::sky::SkyUniform {
            zenith: pal.zenith.extend(1.0),
            horizon: pal.horizon.extend(1.0),
            ground: pal.ground.extend(1.0),
            sun_color: lerp3(pal.sun, lin(0xff7a3a), twilight * 0.6).extend(1.0),
            cloud_lit: pal.cloud_lit.extend(1.0),
            cloud_shadow: pal.cloud_shadow.extend(1.0),
            sun_dir: sun_dir.extend(sun_w),
            moon_dir: moon_dir.extend(moon_w),
            params: Vec4::new(cycle.cloud_time, night_t, (1.0 - day_t).clamp(0.0, 1.0), night_t),
            camera_pos: cam_pos.extend(1.0),
        };
    }

    // ---- Fog -------------------------------------------------------------------
    if let Ok(mut fog) = fog_q.single_mut() {
        fog.color = lin_to_color(pal.fog);
        fog.directional_light_color = lin_to_color(lerp3(pal.sun, pal.sun * 0.0, night_t));
        fog.directional_light_exponent = 10.0;
        fog.falloff = FogFalloff::ExponentialSquared {
            density: 0.00086 + 0.00032 * night_t + 0.00020 * twilight,
        };
    }

    // ---- Lamps -----------------------------------------------------------------
    for (mut light, lamp_comp) in &mut lamp_lights {
        light.intensity = lamp_comp.base_intensity * lamp;
    }

    // ---- Emissive materials -----------------------------------------------------
    let set_emissive = |std_mats: &mut Assets<StandardMaterial>, h: &Handle<StandardMaterial>, e: LinearRgba| {
        if let Some(mut m) = std_mats.get_mut(h) {
            m.emissive = e;
        }
    };

    // Lamp glass: faint by day, warm and bright at night.
    set_emissive(&mut std_mats, &mats.lamp_glow, emissive_rgb(hex(0xffd49a), 0.25 + 7.0 * lamp));
    set_emissive(&mut std_mats, &mats.lamp_cool, emissive_rgb(hex(0xcfe4ff), 0.2 + 6.0 * lamp));

    // Lit windows glow once the sun gets low.
    set_emissive(&mut std_mats, &mats.window_warm, emissive_rgb(hex(0xffbf70), 3.4 * win_factor));
    set_emissive(&mut std_mats, &mats.window_cool, emissive_rgb(hex(0xa6ccff), 2.6 * win_factor));
    set_emissive(&mut std_mats, &mats.window_dark, emissive_rgb(hex(0x6f8fb8), 0.22 * win_factor));

    // Neon signs (mostly for the business district).
    let neon_gain = 0.6 + (NEON_GAIN - 0.6) * lamp;
    for (i, h) in mats.neon.iter().enumerate() {
        set_emissive(&mut std_mats, h, emissive_rgb(hex(NEON_COLORS[i % NEON_COLORS.len()]), neon_gain));
    }

    // Fountain water gets a subtle evening glow.
    if let Some(mut m) = std_mats.get_mut(&mats.pool_water) {
        let g = 0.6 + 2.2 * lamp;
        m.emissive = LinearRgba::rgb(0.02 * g, 0.09 * g, 0.14 * g);
    }
    if let Some(mut m) = std_mats.get_mut(&mats.jet) {
        let g = 0.6 + 1.4 * lamp;
        m.emissive = LinearRgba::rgb(0.30 * g, 0.42 * g, 0.52 * g);
    }
}

/// Helper to build the camera's post-processing bundle (bloom + tonemapping).
pub fn camera_bloom() -> Bloom {
    Bloom {
        intensity: 0.14,
        ..Bloom::NATURAL
    }
}
