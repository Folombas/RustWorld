//! City content: materials, the generated plan, buildings, props and greenery.

pub mod building;
pub mod glb_lamps;
pub mod materials;
pub mod mesh_builder;
pub mod props;
pub mod vegetation;

use bevy::prelude::*;

use crate::config::SetupSet;

use crate::plan::layout::build_city_plan;

pub struct CityPlugin;

impl Plugin for CityPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(glb_lamps::GlbLampsPlugin)
            .add_systems(
                Startup,
                materials::setup_materials.in_set(SetupSet::Materials),
            )
            .add_systems(Startup, build_plan.in_set(SetupSet::Plan))
            .add_systems(
                Startup,
                building::spawn_buildings.in_set(SetupSet::Buildings),
            )
            .add_systems(Startup, props::spawn_props.in_set(SetupSet::Props))
            .add_systems(
                Startup,
                vegetation::spawn_vegetation.in_set(SetupSet::Vegetation),
            );
    }
}

/// Pure-data phase: generate the deterministic city plan and publish it as a
/// resource for all later startup sets.
fn build_plan(mut commands: Commands) {
    let t0 = std::time::Instant::now();
    let plan = build_city_plan();
    info!(
        "City plan generated in {:.1} ms: {}",
        t0.elapsed().as_secs_f32() * 1000.0,
        plan.stats.report()
    );
    commands.insert_resource(plan);
}
