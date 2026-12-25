//! Game states (`Menu` / `Playing`) and the systems reacting to transitions.
//!
//! `GameState` is a Bevy `State`: camera input, hotkeys and the HUD live only
//! in `Playing`, while `Menu` shows the main-menu overlay over a slow camera
//! orbit ("attract mode") with the day–night cycle still running.
//!
//! Automated runs (`--screenshot`, `--bench`, `--time`, `--cam`, ...) start
//! directly in `Playing` so captures contain the in-game HUD. The `--menu`
//! flag forces the interactive start in `Menu` even when other flags are set.

use bevy::prelude::*;

use crate::camera::CameraRig;
use crate::dev::DevOptions;

#[derive(States, Default, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GameState {
    /// Main menu over the live city scene.
    #[default]
    Menu,
    /// Free exploration: camera controls, HUD and hotkeys are active.
    Playing,
}

pub struct GameStatePlugin;

impl Plugin for GameStatePlugin {
    fn build(&self, app: &mut App) {
        let start = if app.world().resource::<DevOptions>().starts_in_playing() {
            GameState::Playing
        } else {
            GameState::Menu
        };
        app.insert_state(start)
            .add_systems(OnEnter(GameState::Menu), enter_menu)
            .add_systems(OnEnter(GameState::Playing), enter_playing);
    }
}

/// Entering the menu: slowly orbit the camera around the city.
///
/// On the very first startup transition `CameraRig` does not exist yet, so
/// `setup_camera` checks the initial state itself and enables the orbit.
fn enter_menu(rig: Option<ResMut<CameraRig>>) {
    info!("Game state: Menu (Enter / Space / click — start, camera in attract-orbit mode)");
    if let Some(mut rig) = rig {
        rig.auto_orbit = !rig.locked;
    }
}

/// Entering the game: stop the menu orbit unless `--auto-orbit` was requested.
fn enter_playing(opts: Res<DevOptions>, rig: Option<ResMut<CameraRig>>) {
    info!("Game state: Playing (Esc — back to menu, H — hide HUD)");
    if let Some(mut rig) = rig {
        rig.auto_orbit = opts.auto_orbit && !rig.locked;
    }
}
