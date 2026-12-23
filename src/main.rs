//! RustWorld — a procedurally generated 3D summer city built with Bevy.
//!
//! Module architecture (see README.md for the full picture):
//!   * `config`  — tunables & startup phase ordering
//!   * `util`    — deterministic RNG, colour helpers
//!   * `plan`    — pure-data city plan (river geometry, roads, buildings, props)
//!   * `world`   — terrain, river and civil infrastructure meshes
//!   * `city`    — materials, buildings, props, vegetation
//!   * `env`     — sky shader and day–night lighting
//!   * `camera`  — orbit camera & controls
//!   * `ui`      — HUD
//!   * `dev`     — CLI flags for screenshots, benchmarking, time control

mod camera;
mod city;
mod config;
mod dev;
mod env;
mod plan;
mod ui;
mod util;
mod world;

use bevy::prelude::*;
use bevy::window::WindowResolution;

use city::CityPlugin;
use config::{SetupSet, WINDOW_HEIGHT, WINDOW_TITLE, WINDOW_WIDTH};
use ui::UiPlugin;
use world::WorldPlugin;

fn main() {
    // Parse CLI options before building the app so window/startup systems can
    // react to them (DevPlugin inserts the parsed resource).
    let mut app = App::new();
    app.add_plugins(DefaultPlugins.set(WindowPlugin {
        primary_window: Some(Window {
            title: WINDOW_TITLE.to_string(),
            resolution: WindowResolution::new(WINDOW_WIDTH, WINDOW_HEIGHT),
            ..default()
        }),
        ..default()
    }))
    .configure_sets(
        Startup,
        (
            SetupSet::Materials,
            SetupSet::Plan,
            SetupSet::Terrain,
            SetupSet::Infrastructure,
            SetupSet::Buildings,
            SetupSet::Props,
            SetupSet::Vegetation,
            SetupSet::Environment,
            SetupSet::Camera,
            SetupSet::Hud,
        )
            .chain(),
    )
    .add_plugins((
        env::EnvPlugin,
        WorldPlugin,
        CityPlugin,
        camera::CameraPlugin,
        UiPlugin,
        dev::DevPlugin,
    ));
    app.run();
}
