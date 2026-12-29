//! Physical sky and day–night cycle: atmosphere scattering, sun in lux, moon,
//! lamps and emissive materials.
//!
//! Time is measured in *game hours* `[0, 24)`. The sun rises at 05:00, reaches
//! its maximum elevation at 13:00 (solar noon) and sets at 21:00. The moon
//! follows an analogous arc during the night (21:00 → 05:00).

use bevy::light::{
    Atmosphere, CascadeShadowConfigBuilder, SunDisk, atmosphere::ScatteringMedium, light_consts,
};
use bevy::prelude::*;
use std::f32::consts::PI;

use crate::city::materials::{CityMaterials, NEON_COLORS, NEON_GAIN, emissive_rgb};
use crate::city::props::LampLight;
use crate::config::*;
use crate::util::color::hex;

// Physical exposure (EV100 = 15 for sunlight) means emissive materials and lamp
// intensities from the old non-physical setup have to be scaled up dramatically.
const EMISSIVE_GAIN: f32 = 500.0;
const LAMP_GAIN: f32 = 40.0;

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
}

impl Default for DayCycle {
    fn default() -> Self {
        Self {
            hour: 10.5,
            speed: HOURS_PER_SECOND_DEFAULT,
            paused: false,
        }
    }
}

/// Конфиг для уличного освещения: лимит активных динамических PointLight.
///
/// Bevy обрабатывает все PointLight в каждом фрагменте, поэтому слишком много
/// источников света дорого стоит на GPU. Мы показываем только ближайшие
/// `max_active_lights` фонарей с реальным светом; остальные полагаются на
/// emissive-свечение материала (fake glow).
#[derive(Resource, Debug, Clone)]
pub struct StreetLightConfig {
    /// Максимальное число активных PointLight в кадре.
    pub max_active_lights: usize,
    /// Дистанция, на которой PointLight считается «ближним» (м).
    /// Фонари дальше этого расстояния получают только emissive.
    pub light_range: f32,
}

impl Default for StreetLightConfig {
    fn default() -> Self {
        Self {
            max_active_lights: 20,
            light_range: 60.0,
        }
    }
}

// ---------------------------------------------------------------------------
// Time of day phases (for music / lighting logic)
// ---------------------------------------------------------------------------

/// Фаза суток для логики музыки и освещения.
///
/// Фазы фиксированные по 6 игровых часов (по решению пользователя 2026-12-29):
/// - `Night`:   0:00 – 6:00
/// - `Morning`: 6:00 – 12:00
/// - `Day`:     12:00 – 18:00
/// - `Evening`: 18:00 – 24:00
///
///-note: фазы не идеально совпадают с реальным закатом (SUNSET_HOUR=21),
/// но дают равные 6-часовые интервалы для кроссфейда музыки.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum TimeOfDayPhase {
    Night,
    Morning,
    Day,
    Evening,
}

impl TimeOfDayPhase {
    /// Определяет фазу по часу суток [0, 24).
    pub fn from_hour(hour: f32) -> Self {
        let h = hour.rem_euclid(24.0);
        if h < 6.0 {
            TimeOfDayPhase::Night
        } else if h < 12.0 {
            TimeOfDayPhase::Morning
        } else if h < 18.0 {
            TimeOfDayPhase::Day
        } else {
            TimeOfDayPhase::Evening
        }
    }

    /// Путь к будущему аудиофайлу Suno для этой фазы.
    /// Файлы пока не exist — это задел для последующего подключения.
    pub fn music_asset_path(self) -> &'static str {
        match self {
            TimeOfDayPhase::Night => "audio/suno/night.ogg",
            TimeOfDayPhase::Morning => "audio/suno/morning.ogg",
            TimeOfDayPhase::Day => "audio/suno/day.ogg",
            TimeOfDayPhase::Evening => "audio/suno/evening.ogg",
        }
    }
}

impl DayCycle {
    /// Текущая фаза суток на основе `hour`.
    pub fn phase(&self) -> TimeOfDayPhase {
        TimeOfDayPhase::from_hour(self.hour)
    }
}

#[derive(Component)]
pub struct SunLight;

#[derive(Component)]
pub struct MoonLight;

#[inline]
fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn lin(v: u32) -> Vec3 {
    let l = hex(v).to_linear();
    Vec3::new(l.red, l.green, l.blue)
}

fn lerp3(a: Vec3, b: Vec3, t: f32) -> Vec3 {
    a + (b - a) * t
}

#[inline]
fn lin_to_color(v: Vec3) -> Color {
    LinearRgba::rgb(v.x, v.y, v.z).into()
}

// ---------------------------------------------------------------------------
// Startup
// ---------------------------------------------------------------------------

pub fn setup_lights(
    mut commands: Commands,
    mut media: ResMut<Assets<ScatteringMedium>>,
    opts: Option<Res<crate::dev::DevOptions>>,
) {
    let no_shadows = opts.map(|o| o.no_shadows).unwrap_or(false);
    // Physical Earth atmosphere: draws the sky and provides image-based ambient light
    // and aerial perspective for the whole island.
    commands.spawn((
        Name::new("Atmosphere"),
        Atmosphere::earth(media.add(ScatteringMedium::default())),
    ));

    // Sun: raw sunlight is reddened and dimmed by the atmosphere near the horizon.
    commands.spawn((
        Name::new("Sun"),
        SunLight,
        DirectionalLight {
            illuminance: light_consts::lux::RAW_SUNLIGHT,
            color: Color::WHITE,
            shadow_maps_enabled: !no_shadows,
            ..default()
        },
        SunDisk::EARTH,
        CascadeShadowConfigBuilder {
            num_cascades: 1,
            first_cascade_far_bound: 120.0,
            maximum_distance: 400.0,
            ..default()
        }
        .build(),
        Transform::from_xyz(300.0, 330.0, 180.0).looking_at(Vec3::ZERO, Vec3::Y),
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

// ---------------------------------------------------------------------------
// Per-frame update
// ---------------------------------------------------------------------------

/// Advances the day clock. Kept as a separate system (before
/// `update_environment`) so it can run headless in tests with MinimalPlugins,
/// without lights, materials or a render device.
pub fn advance_clock(time: Res<Time>, mut cycle: ResMut<DayCycle>) {
    let dt = time.delta_secs().min(0.1);
    if !cycle.paused {
        cycle.hour = (cycle.hour + cycle.speed * dt).rem_euclid(24.0);
    }
}

#[allow(clippy::too_many_arguments)]
pub fn update_environment(
    time: Res<Time>,
    cycle: Res<DayCycle>,
    mut sun_q: Query<&mut DirectionalLight, (With<SunLight>, Without<MoonLight>)>,
    mut moon_q: Query<&mut DirectionalLight, (With<MoonLight>, Without<SunLight>)>,
    mut sun_tf: Query<&mut Transform, (With<SunLight>, Without<MoonLight>)>,
    mut moon_tf: Query<&mut Transform, (With<MoonLight>, Without<SunLight>)>,
    mut std_mats: ResMut<Assets<StandardMaterial>>,
    mats: Res<CityMaterials>,
    mut lamp_lights: Query<(&mut PointLight, &LampLight, &mut Visibility)>,
    mut last_hour: Local<f32>,
    mut last_phase: Local<Option<TimeOfDayPhase>>,
    mut emissive_accum: Local<f32>,
    opts: Option<Res<crate::dev::DevOptions>>,
) {
    let no_shadows = opts.map(|o| o.no_shadows).unwrap_or(false);
    let hour = cycle.hour;
    // Every output below is a pure function of `hour`. When the clock is paused
    // or speed is zero the hour does not move, so skip the whole update: this
    // avoids re-uploading lights and emissive materials every frame for free.
    if (hour - *last_hour).abs() < 1e-6 {
        return;
    }
    *last_hour = hour;

    // Log phase transitions (for music / lighting logic groundwork).
    let phase = cycle.phase();
    if *last_phase != Some(phase) {
        info!(
            "time: phase changed to {:?} at hour {:.2} (music: {})",
            phase,
            hour,
            phase.music_asset_path()
        );
        *last_phase = Some(phase);
    }

    // ---- Sun & moon geometry ---------------------------------------------------
    let s = (hour - SUNRISE_HOUR) / (SUNSET_HOUR - SUNRISE_HOUR);
    let sun_ang = PI * s;
    let sun_elev = sun_elevation_deg(hour);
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
    let sun_factor = smoothstep(-3.0, 2.0, sun_elev);
    let moon_factor = smoothstep(-1.0, 7.0, moon_elev) * (1.0 - smoothstep(-1.0, 9.0, sun_elev));
    let lamp = 1.0 - smoothstep(-2.0, 4.0, sun_elev);
    let win_factor = 1.0 - smoothstep(-5.0, 2.5, sun_elev);

    // ---- Sun light -------------------------------------------------------------
    let warm = smoothstep(0.0, 18.0, sun_elev);
    let sun_col = lerp3(lin(0xff8c4a), lin(0xfff6ea), warm);
    if let Ok(mut light) = sun_q.single_mut() {
        light.color = lin_to_color(sun_col);
        light.illuminance = light_consts::lux::RAW_SUNLIGHT * sun_factor;
        light.shadow_maps_enabled = !no_shadows && sun_factor > 0.01;
    }
    if let Ok(mut tf) = sun_tf.single_mut() {
        let dir = if sun_dir.length_squared() > 0.5 {
            sun_dir
        } else {
            Vec3::Y
        };
        *tf = Transform::from_translation(dir * 260.0).looking_to(-dir, Vec3::Y);
    }

    // ---- Moon light ------------------------------------------------------------
    if let Ok(mut light) = moon_q.single_mut() {
        light.illuminance = moon_factor * 220.0;
    }
    if let Ok(mut tf) = moon_tf.single_mut() {
        let dir = if moon_dir.length_squared() > 0.5 {
            moon_dir
        } else {
            Vec3::Y
        };
        *tf = Transform::from_translation(dir * 260.0).looking_to(-dir, Vec3::Y);
    }

    // ---- Lamps -----------------------------------------------------------------
    // Point lights are hidden completely while the lamps are off (daytime):
    // Bevy still loops over zero-intensity lights in every lit fragment, so
    // removing them from the render world saves real GPU time.
    let lamps_on = lamp > 0.02;
    for (mut light, lamp_comp, mut visibility) in &mut lamp_lights {
        light.intensity = lamp_comp.base_intensity * LAMP_GAIN * lamp;
        let target = if lamps_on {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
        if *visibility != target {
            *visibility = target;
        }
    }

    // ---- Emissive materials -----------------------------------------------------
    // Throttle emissive updates to 10 Hz — the values change very slowly
    // (over game hours), so per-frame updates are imperceptible and wasteful.
    // Sun/moon/lamp position updates above remain at full frame rate.
    *emissive_accum += time.delta_secs();
    if *emissive_accum < 0.1 {
        return;
    }
    *emissive_accum = 0.0;

    let set_emissive =
        |std_mats: &mut Assets<StandardMaterial>, h: &Handle<StandardMaterial>, e: LinearRgba| {
            if let Some(mut m) = std_mats.get_mut(h) {
                m.emissive = e;
            }
        };

    // Lamp glass: faint by day, warm and bright at night.
    set_emissive(
        &mut std_mats,
        &mats.lamp_glow,
        emissive_rgb(hex(0xffd49a), (0.25 + 5.0 * lamp) * EMISSIVE_GAIN),
    );
    set_emissive(
        &mut std_mats,
        &mats.lamp_cool,
        emissive_rgb(hex(0xcfe4ff), (0.2 + 4.5 * lamp) * EMISSIVE_GAIN),
    );

    // Lit windows glow once the sun gets low.
    set_emissive(
        &mut std_mats,
        &mats.window_warm,
        emissive_rgb(hex(0xffbf70), 2.0 * win_factor * EMISSIVE_GAIN),
    );
    set_emissive(
        &mut std_mats,
        &mats.window_cool,
        emissive_rgb(hex(0xa6ccff), 1.0 * win_factor * EMISSIVE_GAIN),
    );
    set_emissive(
        &mut std_mats,
        &mats.window_dark,
        emissive_rgb(hex(0x6f8fb8), 0.12 * win_factor * EMISSIVE_GAIN),
    );

    // Neon signs (mostly for the business district).
    let neon_gain = (0.6 + (NEON_GAIN - 0.6) * lamp) * EMISSIVE_GAIN;
    for (i, h) in mats.neon.iter().enumerate() {
        set_emissive(
            &mut std_mats,
            h,
            emissive_rgb(hex(NEON_COLORS[i % NEON_COLORS.len()]), neon_gain),
        );
    }

    // Fountain water gets a subtle evening glow.
    if let Some(mut m) = std_mats.get_mut(&mats.pool_water) {
        let g = 0.6 + 2.2 * lamp;
        m.emissive = LinearRgba::rgb(0.02 * g, 0.09 * g, 0.14 * g) * EMISSIVE_GAIN;
    }
    if let Some(mut m) = std_mats.get_mut(&mats.jet) {
        let g = 0.6 + 1.4 * lamp;
        m.emissive = LinearRgba::rgb(0.30 * g, 0.42 * g, 0.52 * g) * EMISSIVE_GAIN;
    }
}

/// Ограничивает число активных PointLight до `StreetLightConfig::max_active_lights`.
///
/// Запускается ПОСЛЕ `update_environment`: если фонари включены (вечер/ночь),
/// показываются только ближайшие к камере фонари с реальным светом;
/// остальные скрываются (их emissive-свечение остаётся). Днём все скрыты.
/// Cache for street light budget: last camera position + sorted light list.
type LightSortCache = (Vec3, Vec<(f32, Entity)>);

pub fn update_street_light_budget(
    cycle: Res<DayCycle>,
    config: Res<StreetLightConfig>,
    camera_q: Query<&Transform, (With<Camera3d>, Without<LampLight>)>,
    mut lamp_q: Query<(Entity, &Transform, &LampLight, &mut Visibility), With<PointLight>>,
    mut cache: Local<Option<LightSortCache>>,
    mut daytime_hidden: Local<bool>,
) {
    let Ok(cam_tf) = camera_q.single() else {
        return;
    };
    let cam_pos = cam_tf.translation;

    // Lamp factor: same formula as in update_environment.
    let sun_elev = sun_elevation_deg(cycle.hour);
    let lamp = 1.0 - smoothstep(-2.0, 4.0, sun_elev);
    let lamps_on = lamp > 0.02;

    if !lamps_on {
        // Daytime: hide all lamp lights. Only iterate once — after that,
        // all lights are already hidden, so skip the per-frame loop.
        if !*daytime_hidden {
            for (_entity, _tf, _lamp, mut vis) in lamp_q.iter_mut() {
                if *vis != Visibility::Hidden {
                    *vis = Visibility::Hidden;
                }
            }
            *daytime_hidden = true;
        }
        return;
    }
    *daytime_hidden = false;

    // Collect and sort lamp lights by distance to camera, with caching:
    // if the camera hasn't moved more than 2m, reuse the cached sort order.
    // This eliminates the O(n log n) sort in most frames.
    let needs_resort = match &*cache {
        Some((cached_pos, _)) => cached_pos.distance(cam_pos) > 2.0,
        None => true,
    };
    if needs_resort {
        let mut lights: Vec<(f32, Entity)> = lamp_q
            .iter()
            .map(|(entity, tf, _lamp, _vis)| {
                let dist = tf.translation.distance(cam_pos);
                (dist, entity)
            })
            .collect();
        lights.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        *cache = Some((cam_pos, lights));
    }
    let lights = &cache.as_ref().unwrap().1;

    let max_active = config.max_active_lights;
    let light_range = config.light_range;
    for (rank, (dist, entity)) in lights.iter().enumerate() {
        if let Ok((_entity, _tf, _lamp, mut vis)) = lamp_q.get_mut(*entity) {
            // Only show lights that are both in the top-N and within range.
            let target = if rank < max_active && *dist <= light_range {
                Visibility::Visible
            } else {
                Visibility::Hidden
            };
            if *vis != target {
                *vis = target;
            }
        }
    }
}

/// Solar elevation in degrees for a given time of day `[0, 24)`.
pub fn sun_elevation_deg(hour: f32) -> f32 {
    let s = (hour - SUNRISE_HOUR) / (SUNSET_HOUR - SUNRISE_HOUR);
    MAX_SUN_ELEVATION_DEG * (PI * s).sin()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sun_arc_rises_at_dawn_peaks_at_noon_and_sets_at_night() {
        assert!(sun_elevation_deg(SUNRISE_HOUR).abs() < 1e-4);
        assert!(sun_elevation_deg(SUNSET_HOUR).abs() < 1e-4);
        assert!((sun_elevation_deg(13.0) - MAX_SUN_ELEVATION_DEG).abs() < 1e-3);
        assert!(sun_elevation_deg(3.0) < 0.0);
        assert!(sun_elevation_deg(23.0) < 0.0);
    }

    #[test]
    fn smoothstep_is_clamped_and_monotonic() {
        assert_eq!(smoothstep(0.0, 1.0, -1.0), 0.0);
        assert_eq!(smoothstep(0.0, 1.0, 0.0), 0.0);
        assert_eq!(smoothstep(0.0, 1.0, 1.0), 1.0);
        assert_eq!(smoothstep(0.0, 1.0, 2.0), 1.0);
        assert!((smoothstep(0.0, 1.0, 0.5) - 0.5).abs() < 1e-6);
    }

    #[test]
    fn time_of_day_phase_boundaries() {
        // Night: [0, 6)
        assert_eq!(TimeOfDayPhase::from_hour(0.0), TimeOfDayPhase::Night);
        assert_eq!(TimeOfDayPhase::from_hour(5.999), TimeOfDayPhase::Night);
        // Morning: [6, 12)
        assert_eq!(TimeOfDayPhase::from_hour(6.0), TimeOfDayPhase::Morning);
        assert_eq!(TimeOfDayPhase::from_hour(11.999), TimeOfDayPhase::Morning);
        // Day: [12, 18)
        assert_eq!(TimeOfDayPhase::from_hour(12.0), TimeOfDayPhase::Day);
        assert_eq!(TimeOfDayPhase::from_hour(17.999), TimeOfDayPhase::Day);
        // Evening: [18, 24)
        assert_eq!(TimeOfDayPhase::from_hour(18.0), TimeOfDayPhase::Evening);
        assert_eq!(TimeOfDayPhase::from_hour(23.999), TimeOfDayPhase::Evening);
    }

    #[test]
    fn time_of_day_phase_handles_wraparound() {
        // Hours outside [0, 24) must wrap correctly via rem_euclid(24)
        assert_eq!(TimeOfDayPhase::from_hour(24.0), TimeOfDayPhase::Night); // 24 → 0
        assert_eq!(TimeOfDayPhase::from_hour(30.0), TimeOfDayPhase::Morning); // 30 → 6
        assert_eq!(TimeOfDayPhase::from_hour(-1.0), TimeOfDayPhase::Evening); // -1 → 23
        assert_eq!(TimeOfDayPhase::from_hour(-6.0), TimeOfDayPhase::Evening); // -6 → 18
        assert_eq!(TimeOfDayPhase::from_hour(-12.0), TimeOfDayPhase::Day); // -12 → 12
        assert_eq!(TimeOfDayPhase::from_hour(-18.0), TimeOfDayPhase::Morning); // -18 → 6
    }

    #[test]
    fn time_of_day_phase_no_nan_inf() {
        // Phase detection must not panic on any float input
        for h in [
            -100.0,
            -1.0,
            0.0,
            6.0,
            12.0,
            18.0,
            24.0,
            100.0,
            f32::NAN,
            f32::INFINITY,
        ] {
            let _ = TimeOfDayPhase::from_hour(h); // must not panic
        }
    }

    #[test]
    fn day_cycle_phase_method() {
        let cycle = DayCycle {
            hour: 14.0,
            ..default()
        };
        assert_eq!(cycle.phase(), TimeOfDayPhase::Day);

        let cycle = DayCycle {
            hour: 3.0,
            ..default()
        };
        assert_eq!(cycle.phase(), TimeOfDayPhase::Night);
    }

    #[test]
    fn music_asset_paths_are_defined() {
        assert_eq!(
            TimeOfDayPhase::Night.music_asset_path(),
            "audio/suno/night.ogg"
        );
        assert_eq!(
            TimeOfDayPhase::Morning.music_asset_path(),
            "audio/suno/morning.ogg"
        );
        assert_eq!(TimeOfDayPhase::Day.music_asset_path(), "audio/suno/day.ogg");
        assert_eq!(
            TimeOfDayPhase::Evening.music_asset_path(),
            "audio/suno/evening.ogg"
        );
    }

    #[test]
    fn hours_per_second_24min_is_correct() {
        // 24 game hours / 1440 real seconds = 1/60 hour per second
        assert!((HOURS_PER_SECOND_24MIN - 1.0 / 60.0).abs() < 1e-6);
        // Full day at this speed takes 24 * 60 = 1440 seconds = 24 minutes
        let seconds_per_day = 24.0 / HOURS_PER_SECOND_24MIN;
        assert!((seconds_per_day - 1440.0).abs() < 0.01);
    }

    #[test]
    fn street_light_config_defaults() {
        let config = StreetLightConfig::default();
        assert_eq!(config.max_active_lights, 20);
        assert!(config.light_range > 0.0);
    }

    #[test]
    fn street_light_config_custom() {
        let config = StreetLightConfig {
            max_active_lights: 10,
            light_range: 40.0,
        };
        assert_eq!(config.max_active_lights, 10);
        assert!((config.light_range - 40.0).abs() < 1e-6);
    }
}

#[cfg(test)]
mod robustness_tests {
    use super::*;

    /// The sun arc must stay finite and bounded across the whole day:
    /// no NaN/Inf, no elevation beyond the configured maximum.
    #[test]
    fn sun_elevation_is_finite_and_bounded_all_day() {
        let mut h = 0.0f32;
        while h < 24.0 {
            let e = sun_elevation_deg(h);
            assert!(e.is_finite(), "NaN/Inf at hour {h}");
            assert!(
                e.abs() <= MAX_SUN_ELEVATION_DEG + 1e-3,
                "elevation {e} out of bounds at hour {h}"
            );
            h += 0.01;
        }
    }

    /// Day/night factors must stay inside [0, 1] — they drive light intensities
    /// and emissive gains, so an out-of-range value would blow out the image.
    #[test]
    fn day_factors_stay_in_unit_range() {
        let mut h = 0.0f32;
        while h < 24.0 {
            let elev = sun_elevation_deg(h);
            let sun = smoothstep(-3.0, 2.0, elev);
            let lamp = 1.0 - smoothstep(-2.0, 4.0, elev);
            let win = 1.0 - smoothstep(-5.0, 2.5, elev);
            for (name, v) in [("sun", sun), ("lamp", lamp), ("window", win)] {
                assert!(
                    (0.0..=1.0).contains(&v),
                    "{name} factor {v} out of [0,1] at hour {h}"
                );
            }
            h += 0.05;
        }
    }
}

#[cfg(test)]
mod ecs_tests {
    //! Headless ECS integration tests: the real `advance_clock` system running
    //! inside a MinimalPlugins app (no window, no render device).
    use super::*;

    fn test_app(cycle: DayCycle) -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(cycle)
            .add_systems(Update, advance_clock);
        app
    }

    #[test]
    fn headless_clock_advances_and_stays_in_range() {
        let mut app = test_app(DayCycle::default());
        for _ in 0..600 {
            app.update();
        }
        let cycle = app.world().resource::<DayCycle>();
        assert!(cycle.hour.is_finite(), "hour must stay finite");
        assert!(
            (0.0..24.0).contains(&cycle.hour),
            "hour {} out of [0, 24)",
            cycle.hour
        );
        assert!(cycle.hour > 10.5, "clock must advance with default speed");
    }

    #[test]
    fn headless_paused_clock_does_not_move() {
        let mut app = test_app(DayCycle {
            paused: true,
            ..default()
        });
        for _ in 0..300 {
            app.update();
        }
        let cycle = app.world().resource::<DayCycle>();
        assert_eq!(cycle.hour, 10.5, "paused clock must not advance");
    }

    #[test]
    fn headless_clock_wraps_at_midnight() {
        let mut app = test_app(DayCycle {
            hour: 23.999,
            speed: 24.0, // a full day per second: crosses midnight within a second
            ..default()
        });
        for _ in 0..240 {
            app.update();
        }
        let cycle = app.world().resource::<DayCycle>();
        assert!(
            (0.0..24.0).contains(&cycle.hour),
            "hour must wrap into [0, 24), got {}",
            cycle.hour
        );
    }

    #[test]
    fn street_light_budget_limits_active_lights() {
        // Headless test: spawn a camera and 30 lamp lights at night,
        // verify that only max_active_lights remain visible.
        use bevy::prelude::*;

        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(DayCycle {
                hour: 23.0, // night: lamps should be on
                ..default()
            })
            .insert_resource(StreetLightConfig {
                max_active_lights: 5,
                light_range: 1000.0, // large range so distance doesn't filter
            })
            .add_systems(Update, update_street_light_budget);

        // Spawn a camera at origin.
        app.world_mut()
            .spawn((Camera3d::default(), Transform::from_xyz(0.0, 0.0, 0.0)));

        // Spawn 30 lamp lights in a row along +X, each 1m apart.
        for i in 0..30 {
            app.world_mut().spawn((
                PointLight {
                    intensity: 100.0,
                    ..default()
                },
                LampLight {
                    base_intensity: 100.0,
                },
                Transform::from_xyz(i as f32, 0.0, 0.0),
                Visibility::Visible,
            ));
        }

        app.update();

        // Count visible lamp lights.
        let mut visible_count = 0;
        let mut q = app
            .world_mut()
            .query_filtered::<&Visibility, With<LampLight>>();
        for vis in q.iter(app.world()) {
            if *vis == Visibility::Visible {
                visible_count += 1;
            }
        }

        assert_eq!(
            visible_count, 5,
            "expected 5 visible lights (max_active_lights), got {}",
            visible_count
        );
    }

    #[test]
    fn street_light_budget_hides_all_in_daytime() {
        // Daytime: all lamp lights should be hidden regardless of distance.
        use bevy::prelude::*;

        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(DayCycle {
                hour: 13.0, // day: lamps should be off
                ..default()
            })
            .insert_resource(StreetLightConfig::default())
            .add_systems(Update, update_street_light_budget);

        app.world_mut()
            .spawn((Camera3d::default(), Transform::from_xyz(0.0, 0.0, 0.0)));

        for i in 0..10 {
            app.world_mut().spawn((
                PointLight {
                    intensity: 100.0,
                    ..default()
                },
                LampLight {
                    base_intensity: 100.0,
                },
                Transform::from_xyz(i as f32, 0.0, 0.0),
                Visibility::Visible,
            ));
        }

        app.update();

        let mut visible_count = 0;
        let mut q = app
            .world_mut()
            .query_filtered::<&Visibility, With<LampLight>>();
        for vis in q.iter(app.world()) {
            if *vis == Visibility::Visible {
                visible_count += 1;
            }
        }

        assert_eq!(
            visible_count, 0,
            "expected 0 visible lights in daytime, got {}",
            visible_count
        );
    }
}
