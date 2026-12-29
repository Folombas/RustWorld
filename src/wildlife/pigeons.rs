//! Голуби на центральной площади.
//!
//! Модель: `assets/models/pigeon.glb` (city pigeon, CC0, mint.gg).
//! Пересохранена через Blender для совместимости с Bevy glTF parser.
//! Статичная модель (без скина/анимаций) — поведение через трансформы.

use bevy::gltf::Gltf;
use bevy::prelude::*;
use bevy::world_serialization::WorldInstanceReady;

use crate::config::SetupSet;
use crate::island::{CITY_X, CITY_Z};

pub struct PigeonsPlugin;

impl Plugin for PigeonsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup_pigeons.in_set(SetupSet::Environment))
            .add_systems(
                Update,
                spawn_pigeons_when_ready.run_if(not(resource_exists::<PigeonsSpawned>)),
            );
    }
}

/// Маркер голубя.
#[derive(Component)]
pub struct Pigeon;

/// Загружаемый GLTF голубя.
#[derive(Resource)]
struct PigeonGltf(Handle<Gltf>);

/// Маркер того, что голуби уже заспавнены.
#[derive(Resource)]
struct PigeonsSpawned;

fn setup_pigeons(mut commands: Commands, asset_server: Res<AssetServer>) {
    commands.insert_resource(PigeonGltf(asset_server.load("models/pigeon.glb")));
    info!("pigeons: loading pigeon.glb");
}

fn spawn_pigeons_when_ready(
    mut commands: Commands,
    gltf_handle: Res<PigeonGltf>,
    asset_server: Res<AssetServer>,
    gltfs: Res<Assets<Gltf>>,
) {
    if !asset_server.is_loaded_with_dependencies(&gltf_handle.0) {
        return;
    }

    let gltf = gltfs.get(&gltf_handle.0).expect("loaded gltf should exist");

    info!(
        "pigeons: gltf scenes={}, default_scene={}",
        gltf.scenes.len(),
        gltf.default_scene.is_some()
    );

    let scene = gltf
        .default_scene
        .clone()
        .expect("pigeon.glb should have a default scene");

    // Центральная площадь: план (0, -100) → мир
    let square_center = Vec3::new(CITY_X, 0.0, CITY_Z - 100.0 * 0.68);

    // Спавним ОДНОГО голубя точно так же, как hero.glb
    commands
        .spawn((
            Name::new("Pigeon_0"),
            Pigeon,
            WorldAssetRoot(scene),
            Transform::from_translation(square_center),
        ))
        .observe(setup_pigeon_scene);

    commands.insert_resource(PigeonsSpawned);
    info!("pigeons: spawned 1 test pigeon at {:?}", square_center);
}

fn setup_pigeon_scene(
    _ready: On<WorldInstanceReady>,
    q: Query<(Entity, &Transform), With<Pigeon>>,
) {
    for (entity, transform) in q.iter() {
        info!(
            "pigeons: WorldInstanceReady fired for pigeon {:?}, pos={:?}",
            entity, transform.translation
        );
    }
}
