//! Дикая фауна города: голуби, утки, крысы, собаки, кошки.
//!
//! Каждый вид — отдельный плагин с детерминированным спавном,
//! конечным автоматом поведения и LOD для производительности.

pub mod ducks;
pub mod pigeons;

use bevy::prelude::*;

pub struct WildlifePlugin;

impl Plugin for WildlifePlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(pigeons::PigeonsPlugin);
        app.add_plugins(ducks::DucksPlugin);
    }
}
