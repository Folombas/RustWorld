//! Дикая фауна города: голуби, утки, крысы, собаки, кошки.
//!
//! Каждый вид — отдельный плагин с детерминированным спавном,
//! конечным автоматом поведения и LOD для производительности.

pub mod cats;
pub mod dogs;
pub mod ducks;
pub mod pigeons;
pub mod rats;

use bevy::prelude::*;

pub struct WildlifePlugin;

impl Plugin for WildlifePlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(pigeons::PigeonsPlugin);
        app.add_plugins(ducks::DucksPlugin);
        app.add_plugins(rats::RatsPlugin);
        app.add_plugins(dogs::DogsPlugin);
        app.add_plugins(cats::CatsPlugin);
    }
}
