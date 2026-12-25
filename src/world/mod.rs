//! The physical world: river, terrain and civil infrastructure (roads, plazas,
//! bridges).

pub mod infrastructure;
pub mod river;
pub mod terrain;

use bevy::prelude::*;

pub struct WorldPlugin;

impl Plugin for WorldPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Startup,
            terrain::spawn_terrain.in_set(crate::config::SetupSet::Terrain),
        )
        .add_systems(
            Startup,
            river::spawn_river.in_set(crate::config::SetupSet::Terrain),
        )
        .add_systems(
            Startup,
            infrastructure::spawn_infrastructure.in_set(crate::config::SetupSet::Infrastructure),
        );
    }
}
