//! Global tunables and constants for RustWorld.
//!
//! Everything that defines the "feel" and scale of the world lives here so
//! gameplay/visual systems can share a single source of truth.

use bevy::prelude::*;

pub const WINDOW_TITLE: &str = "RustWorld — Summer City";
pub const WINDOW_WIDTH: u32 = 1600;
pub const WINDOW_HEIGHT: u32 = 900;

/// Fixed seed: the city is identical on every launch until we add save games.
pub const DEFAULT_SEED: u64 = 0x5257_5553_5457_4F52; // "RWUSTWOR"

// ---------------------------------------------------------------------------
// World dimensions (1 unit = 1 metre, +X = east, +Z = south, +Y = up)
// ---------------------------------------------------------------------------

pub const RIVER_HALF_WIDTH: f32 = 12.5;
pub const RIVER_WATER_Y: f32 = -0.55;
#[allow(dead_code)]
pub const RIVER_BED_Y: f32 = -3.0;
/// How far the river / banks are drawn along X (matches the ground extent).
pub const RIVER_RENDER_X: f32 = 1500.0;

pub const PROMENADE_GAP: f32 = 2.0;
pub const PROMENADE_WIDTH: f32 = 6.5;

// Sky & camera
pub const CAMERA_NEAR: f32 = 0.3;

// ---------------------------------------------------------------------------
// Time of day
// ---------------------------------------------------------------------------
/// Game hours per real second at 1x speed (a full day lasts 8 minutes).
pub const HOURS_PER_SECOND_DEFAULT: f32 = 0.05;
/// Game hours per real second for the 24-minute day/night cycle:
/// 24 game hours / 1440 real seconds = 1/60 hour per second
/// (1 real second = 1 game minute, full day = 24 minutes).
/// See `TimeOfDayPhase` in `env/lighting.rs` for the 4 phases.
/// Not yet wired to DayCycle — groundwork for future use.
#[allow(dead_code)]
pub const HOURS_PER_SECOND_24MIN: f32 = 1.0 / 60.0;
pub const SUNRISE_HOUR: f32 = 5.0;
pub const SUNSET_HOUR: f32 = 21.0;
/// Maximum sun elevation at solar noon (summer).
pub const MAX_SUN_ELEVATION_DEG: f32 = 62.0;
/// Maximum moon elevation at midnight.
pub const MAX_MOON_ELEVATION_DEG: f32 = 46.0;

// ---------------------------------------------------------------------------
// Startup ordering
// ---------------------------------------------------------------------------
/// Startup phases, executed in this order (see `main.rs`).
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SetupSet {
    /// Shared materials, generated textures & meshes.
    Materials,
    /// Pure-data generation of `CityPlan` (no rendering).
    Plan,
    /// Ground, river, embankments.
    Terrain,
    /// Roads, sidewalks, plazas, paths, bridges.
    Infrastructure,
    /// Buildings and neon signs.
    Buildings,
    /// Lamps, benches, fountains, fences, hedges, rotundas, flower beds.
    Props,
    /// Trees and bushes.
    Vegetation,
    /// Sun, ambient light, sky sphere, fog settings.
    Environment,
    /// Main camera.
    Camera,
    /// HUD.
    Hud,
}
