//! GLB уличные фонари в ключевых зонах (гибрид с процедурными фонарями).
//!
//! Модели:
//! - `assets/models/lamps/city_street_lamp.glb` — современный городской фонарь
//!   (tevy.dev, CC0, Basis→PNG конвертирован). ~9м высотой → scale 0.6 (~5.5м).
//! - `assets/models/lamps/park_lantern.glb` — классический парковый фонарь
//!   (Khronos glTF-Sample-Assets, CC0). ~25м высотой → scale 0.15 (~4м).
//!
//! Размещение (детерминированное, seed=46):
//! - city_street_lamp: центральная площадь, деловой центр
//! - park_lantern: набережная у Усадьбы Мэра, парки
//!
//! Процедурные фонари (add_lamp в props.rs) остаются в остальных зонах.
//! PointLight budget (StreetLightConfig) и day/night логика не затрагиваются —
//! GLB фонари пока только визуал (emissive/light будет добавлен позже).

use bevy::gltf::Gltf;
use bevy::prelude::*;

use crate::config::SetupSet;
use crate::island::{CITY_SCALE, CITY_X, CITY_Z};

/// Масштаб city_street_lamp: исходник ~9.12м → ~5.5м в игре.
const CITY_LAMP_SCALE: f32 = 0.6;
/// Масштаб park_lantern: исходник ~25.66м → ~4м в игре.
const PARK_LANTERN_SCALE: f32 = 0.15;

/// Позиции GLB фонарей в плановых координатах (центральная площадь).
/// Площадь: план (0, -100) → мир (190, 12).
const PLAZA_PLAN_CENTER: (f32, f32) = (0.0, -100.0);
/// Позиции на набережной у пруда (план: (-33, -189.5)).
const POND_PLAN_CENTER: (f32, f32) = (-33.0, -189.5);

/// Маркер GLB фонаря.
#[derive(Component)]
pub struct GlbLamp;

pub struct GlbLampsPlugin;

impl Plugin for GlbLampsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup_glb_lamps.in_set(SetupSet::Props))
            .add_systems(
                Update,
                spawn_glb_lamps_when_ready.run_if(not(resource_exists::<GlbLampsSpawned>)),
            );
    }
}

/// Загружаемые GLTF модели.
#[derive(Resource)]
struct GlbLampAssets {
    city_lamp: Handle<Gltf>,
    park_lantern: Handle<Gltf>,
}

/// Маркер спавна.
#[derive(Resource)]
struct GlbLampsSpawned;

fn setup_glb_lamps(mut commands: Commands, asset_server: Res<AssetServer>) {
    commands.insert_resource(GlbLampAssets {
        city_lamp: asset_server.load("models/lamps/city_street_lamp.glb"),
        park_lantern: asset_server.load("models/lamps/park_lantern.glb"),
    });
    info!("glb_lamps: loading city_street_lamp.glb and park_lantern.glb");
}

/// Детерминированный ГПСЧ (SimpleRng как в wildlife).
struct SimpleRng(u64);

impl SimpleRng {
    fn next(&mut self) -> f32 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.0 >> 33) as f32 / (u32::MAX >> 1) as f32
    }

    fn range(&mut self, min: f32, max: f32) -> f32 {
        min + self.next() * (max - min)
    }
}

/// Плановые координаты → мировые.
fn plan_to_world(plan_x: f32, plan_z: f32) -> Vec3 {
    Vec3::new(
        CITY_X + CITY_SCALE * plan_x,
        0.0,
        CITY_Z + CITY_SCALE * plan_z,
    )
}

fn spawn_glb_lamps_when_ready(
    mut commands: Commands,
    assets: Res<GlbLampAssets>,
    asset_server: Res<AssetServer>,
    gltfs: Res<Assets<Gltf>>,
) {
    if !asset_server.is_loaded_with_dependencies(&assets.city_lamp)
        || !asset_server.is_loaded_with_dependencies(&assets.park_lantern)
    {
        return;
    }

    let city_gltf = gltfs
        .get(&assets.city_lamp)
        .expect("city lamp gltf should exist");
    let park_gltf = gltfs
        .get(&assets.park_lantern)
        .expect("park lantern gltf should exist");

    let city_scene = city_gltf
        .default_scene
        .clone()
        .expect("city_street_lamp.glb should have a default scene");
    let park_scene = park_gltf
        .default_scene
        .clone()
        .expect("park_lantern.glb should have a default scene");

    let mut rng = SimpleRng(46); // fixed seed

    // --- Центральная площадь: city_street_lamp ---
    let plaza_center = plan_to_world(PLAZA_PLAN_CENTER.0, PLAZA_PLAN_CENTER.1);
    for i in 0..4 {
        let angle = (i as f32 / 4.0) * std::f32::consts::TAU;
        let offset = Vec3::new(angle.cos() * 12.0, 0.0, angle.sin() * 12.0);
        let pos = plaza_center + offset;

        commands.spawn((
            Name::new(format!("GlbCityLamp_{}", i)),
            GlbLamp,
            WorldAssetRoot(city_scene.clone()),
            Transform {
                translation: pos,
                rotation: Quat::from_rotation_y(rng.range(0.0, std::f32::consts::TAU)),
                scale: Vec3::splat(CITY_LAMP_SCALE),
            },
        ));
    }

    // --- Набережная у пруда: park_lantern ---
    let pond_center = plan_to_world(POND_PLAN_CENTER.0, POND_PLAN_CENTER.1);
    for i in 0..4 {
        let angle = (i as f32 / 4.0) * std::f32::consts::TAU + 0.4;
        let offset = Vec3::new(angle.cos() * 8.0, 0.0, angle.sin() * 8.0);
        let pos = pond_center + offset;

        commands.spawn((
            Name::new(format!("GlbParkLantern_{}", i)),
            GlbLamp,
            WorldAssetRoot(park_scene.clone()),
            Transform {
                translation: pos,
                rotation: Quat::from_rotation_y(rng.range(0.0, std::f32::consts::TAU)),
                scale: Vec3::splat(PARK_LANTERN_SCALE),
            },
        ));
    }

    commands.insert_resource(GlbLampsSpawned);
    info!("glb_lamps: spawned 4 city lamps + 4 park lanterns");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_scales_reasonable() {
        // city lamp: 9.12 * 0.6 = 5.47m — reasonable street lamp height
        const _: () = assert!(CITY_LAMP_SCALE * 9.12 > 4.0 && CITY_LAMP_SCALE * 9.12 < 7.0);
        // park lantern: 25.66 * 0.15 = 3.85m — reasonable park lamp height
        const _: () = assert!(PARK_LANTERN_SCALE * 25.66 > 3.0 && PARK_LANTERN_SCALE * 25.66 < 5.0);
    }

    #[test]
    fn test_plan_to_world() {
        let w = plan_to_world(0.0, -100.0);
        // Plaza: plan (0, -100) → world (190, 80 + 0.68*(-100)) = (190, 12)
        assert!((w.x - 190.0).abs() < 0.1);
        assert!((w.z - 12.0).abs() < 0.1);
    }
}
