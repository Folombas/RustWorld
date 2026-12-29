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
//! Каждый GLB фонарь имеет:
//! - Дочерний PointLight с LampLight component — интегрирован в StreetLightConfig
//!   бюджет и day/night интенсивность (update_environment).
//! - Дочерний emissive mesh (sphere) с материалом `lamp_glow` — его emissive
//!   автоматически управляется day/night логикой (update_environment),
//!   так как использует тот же shared material, что и процедурные фонари.
//!
//! Процедурные фонари (add_lamp в props.rs) остаются в остальных зонах.

use bevy::gltf::Gltf;
use bevy::prelude::*;

use crate::city::materials::CityMaterials;
use crate::city::props::LampLight;
use crate::config::SetupSet;
use crate::gameplay::Interactable;
use crate::island::{CITY_SCALE, CITY_X, CITY_Z};

/// Масштаб city_street_lamp: исходник ~9.12м → ~5.5м в игре.
const CITY_LAMP_SCALE: f32 = 0.6;
/// Масштаб park_lantern: исходник ~25.66м → ~4м в игре.
const PARK_LANTERN_SCALE: f32 = 0.15;

/// Высота PointLight над землёй для каждого типа фонаря (в мировых метрах).
const CITY_LAMP_LIGHT_HEIGHT: f32 = 5.0;
const PARK_LANTERN_LIGHT_HEIGHT: f32 = 3.5;

/// Радиус emissive sphere (м) — маленькое свечение на высоте лампы.
const GLOW_SPHERE_RADIUS: f32 = 0.15;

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
        // Check --no-glb-lamps CLI flag: skip GLB lamp models for maximum FPS.
        let no_glb_lamps = app
            .world()
            .get_resource::<crate::dev::DevOptions>()
            .map(|o| o.no_glb_lamps)
            .unwrap_or(false);
        if no_glb_lamps {
            info!("glb_lamps: disabled via --no-glb-lamps flag");
            return;
        }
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

/// Параметры для спавна GLB фонаря.
struct GlbLampParams {
    scene: Handle<bevy::world_serialization::WorldAsset>,
    name: String,
    pos: Vec3,
    yaw: f32,
    scale: f32,
    light_height: f32,
    light_color: Color,
    light_intensity: f32,
}

/// Спавнит GLB фонарь с дочерним PointLight и emissive glow sphere.
/// `glow_mesh` — shared sphere mesh handle, created once and reused for all lamps.
fn spawn_glb_lamp(
    commands: &mut Commands,
    params: GlbLampParams,
    glow_mesh: &Handle<Mesh>,
    mats: &CityMaterials,
) -> Entity {
    let GlbLampParams {
        scene,
        name,
        pos,
        yaw,
        scale,
        light_height,
        light_color,
        light_intensity,
    } = params;

    let root = commands
        .spawn((
            Name::new(name.clone()),
            GlbLamp,
            // Interactable: player can press E near the lamp to inspect it.
            Interactable::new(2.5, "Press E"),
            WorldAssetRoot(scene),
            Transform {
                translation: pos,
                rotation: Quat::from_rotation_y(yaw),
                scale: Vec3::splat(scale),
            },
        ))
        .id();

    // Дочерний PointLight на высоте лампы.
    // LampLight component makes it participate in StreetLightConfig budget
    // and day/night intensity control (update_environment).
    commands.spawn((
        Name::new(format!("{}_Light", name)),
        PointLight {
            color: light_color,
            intensity: light_intensity,
            range: 15.0,
            radius: 0.2,
            shadow_maps_enabled: false,
            ..default()
        },
        Transform::from_translation(Vec3::new(pos.x, light_height, pos.z)),
        LampLight {
            base_intensity: light_intensity,
        },
        Visibility::Hidden, // начально скрыт (день); update_environment включит ночью
    ));

    // Дочерний emissive glow sphere с material lamp_glow.
    // Его emissive автоматически управляется day/night логикой,
    // так как использует тот же shared material (lamp_glow),
    // что и процедурные фонари (update_environment меняет его emissive).
    commands.spawn((
        Name::new(format!("{}_Glow", name)),
        Mesh3d(glow_mesh.clone()),
        MeshMaterial3d(mats.lamp_glow.clone()),
        Transform::from_translation(Vec3::new(pos.x, light_height, pos.z)),
    ));

    root
}

fn spawn_glb_lamps_when_ready(
    mut commands: Commands,
    assets: Res<GlbLampAssets>,
    asset_server: Res<AssetServer>,
    gltfs: Res<Assets<Gltf>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mats: Res<CityMaterials>,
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

    // Create the glow sphere mesh once and reuse it for all lamps.
    let glow_mesh = meshes.add(Sphere::new(GLOW_SPHERE_RADIUS));

    let mut rng = SimpleRng(46); // fixed seed

    // Тёплый свет для городского фонаря, холодный для паркового.
    let city_light_color = Color::srgb(1.0, 0.85, 0.6);
    let park_light_color = Color::srgb(0.9, 0.85, 0.7);

    // --- Центральная площадь: city_street_lamp ---
    let plaza_center = plan_to_world(PLAZA_PLAN_CENTER.0, PLAZA_PLAN_CENTER.1);
    for i in 0..4 {
        let angle = (i as f32 / 4.0) * std::f32::consts::TAU;
        let offset = Vec3::new(angle.cos() * 12.0, 0.0, angle.sin() * 12.0);
        let pos = plaza_center + offset;

        spawn_glb_lamp(
            &mut commands,
            GlbLampParams {
                scene: city_scene.clone(),
                name: format!("GlbCityLamp_{}", i),
                pos,
                yaw: rng.range(0.0, std::f32::consts::TAU),
                scale: CITY_LAMP_SCALE,
                light_height: CITY_LAMP_LIGHT_HEIGHT,
                light_color: city_light_color,
                light_intensity: 80.0,
            },
            &glow_mesh,
            &mats,
        );
    }

    // --- Набережная у пруда: park_lantern ---
    let pond_center = plan_to_world(POND_PLAN_CENTER.0, POND_PLAN_CENTER.1);
    for i in 0..4 {
        let angle = (i as f32 / 4.0) * std::f32::consts::TAU + 0.4;
        let offset = Vec3::new(angle.cos() * 8.0, 0.0, angle.sin() * 8.0);
        let pos = pond_center + offset;

        spawn_glb_lamp(
            &mut commands,
            GlbLampParams {
                scene: park_scene.clone(),
                name: format!("GlbParkLantern_{}", i),
                pos,
                yaw: rng.range(0.0, std::f32::consts::TAU),
                scale: PARK_LANTERN_SCALE,
                light_height: PARK_LANTERN_LIGHT_HEIGHT,
                light_color: park_light_color,
                light_intensity: 60.0,
            },
            &glow_mesh,
            &mats,
        );
    }

    commands.insert_resource(GlbLampsSpawned);
    info!("glb_lamps: spawned 4 city lamps + 4 park lanterns (with PointLight + glow)");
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
