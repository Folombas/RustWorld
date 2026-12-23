//! Environment: sky dome material and the day–night lighting system.

pub mod lighting;
pub mod sky;

use bevy::prelude::*;

use crate::config::SetupSet;

pub struct EnvPlugin;

impl Plugin for EnvPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(MaterialPlugin::<sky::SkyMaterial>::default())
            .init_resource::<lighting::DayCycle>()
            .insert_resource(GlobalAmbientLight::default())
            .add_systems(
                Startup,
                (sky::setup_sky, lighting::setup_lights).in_set(SetupSet::Environment),
            )
            .add_systems(Update, lighting::update_environment);
    }
}
