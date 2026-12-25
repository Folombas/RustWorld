//! Environment: the physical day–night lighting system and water animation.

pub mod lighting;
pub mod water;

use bevy::prelude::*;

use crate::config::SetupSet;

pub struct EnvPlugin;

impl Plugin for EnvPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<lighting::DayCycle>()
            // Ambient light now comes from the physical sky (AtmosphereEnvironmentMapLight).
            .insert_resource(GlobalAmbientLight::NONE)
            .add_systems(
                Startup,
                lighting::setup_lights.in_set(SetupSet::Environment),
            )
            .add_systems(
                Update,
                (
                    lighting::advance_clock,
                    lighting::update_environment.after(lighting::advance_clock),
                    water::animate_water.after(lighting::update_environment),
                ),
            );
    }
}
