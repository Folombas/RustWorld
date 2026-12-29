//! Голуби на центральной площади.
//!
//! Модель: `assets/models/pigeon.glb` (city pigeon, CC0, mint.gg).
//! Пересохранена через Blender для совместимости с Bevy glTF parser.
//! Статичная модель (без скина/анимаций) — поведение через трансформы.
//!
//! Поведение:
//! -idle: стоят/клюют на земле, лёгкое блуждание
//! -fly: при приближении игрока (< 5м) вспархивают и отлетают
//! -return: после полёта садятся в новой точке

use std::f32::consts::TAU;

use bevy::gltf::Gltf;
use bevy::prelude::*;
use bevy::world_serialization::WorldInstanceReady;

use crate::config::SetupSet;
use crate::island::{CITY_X, CITY_Z};
use crate::player::Player;

/// Масштаб модели: исходник ~1.9м, голубь должен быть ~0.3м.
const PIGEON_SCALE: f32 = 0.16;
/// Высота подъёма модели (origin по Y в центре, нужно поднять на половину высоты).
const PIGEON_Y_OFFSET: f32 = 0.14;
/// Радиус reactions на игрока (метры).
const FLEE_RADIUS: f32 = 5.0;
/// Скорость полёта (м/с).
const FLY_SPEED: f32 = 8.0;
/// Скорость ходьбы (м/с).
const WALK_SPEED: f32 = 0.5;
/// Максимальное число голубей.
const MAX_PIGEONS: usize = 24;
/// Число стай.
const FLOCKS: usize = 4;

pub struct PigeonsPlugin;

impl Plugin for PigeonsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup_pigeons.in_set(SetupSet::Environment))
            .add_systems(
                Update,
                (
                    spawn_pigeons_when_ready.run_if(not(resource_exists::<PigeonsSpawned>)),
                    pigeon_behavior,
                ),
            );
    }
}

/// Маркер голубя.
#[derive(Component)]
pub struct Pigeon;

/// Состояние голубя.
#[derive(Component, Clone, Copy, PartialEq)]
enum PigeonState {
    Idle,
    Walk,
    Fly,
}

/// Данные голубя.
#[derive(Component)]
struct PigeonData {
    state: PigeonState,
    /// Целевая точка (для ходьбы/полёта).
    target: Vec3,
    /// Домашняя зона (центр стаи).
    home: Vec3,
    /// Случайный фаз для покачивания.
    phase: f32,
}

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

/// Детерминированный ГПСЧ для расстановки.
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
    let scene = gltf
        .default_scene
        .clone()
        .expect("pigeon.glb should have a default scene");

    // Центральная площадь: план (0, -100) → мир
    let square_center = Vec3::new(CITY_X, 0.0, CITY_Z - 100.0 * 0.68);

    let mut rng = SimpleRng(42); // fixed seed для детерминизма
    let per_flock = MAX_PIGEONS / FLOCKS;

    for flock in 0..FLOCKS {
        // Центр стаи: распределяем вокруг площади
        let angle = (flock as f32 / FLOCKS as f32) * TAU;
        let flock_center = square_center + Vec3::new(angle.cos() * 8.0, 0.0, angle.sin() * 8.0);

        for i in 0..per_flock {
            let offset = Vec3::new(rng.range(-3.0, 3.0), 0.0, rng.range(-3.0, 3.0));
            let pos = flock_center + offset;
            let home = flock_center;

            commands
                .spawn((
                    Name::new(format!("Pigeon_{}_{}", flock, i)),
                    Pigeon,
                    PigeonData {
                        state: PigeonState::Idle,
                        target: pos,
                        home,
                        phase: rng.range(0.0, TAU),
                    },
                    WorldAssetRoot(scene.clone()),
                    Transform {
                        translation: pos + Vec3::Y * PIGEON_Y_OFFSET,
                        rotation: Quat::from_rotation_y(rng.range(0.0, TAU)),
                        scale: Vec3::splat(PIGEON_SCALE),
                    },
                ))
                .observe(setup_pigeon_scene);
        }
    }

    commands.insert_resource(PigeonsSpawned);
    info!(
        "pigeons: spawned {} pigeons in {} flocks at {:?}",
        MAX_PIGEONS, FLOCKS, square_center
    );
}

fn setup_pigeon_scene(_ready: On<WorldInstanceReady>, q: Query<Entity, With<Pigeon>>) {
    for entity in q.iter() {
        // WorldInstanceReady — сцена инстансирована, можно логировать при необходимости
        let _ = entity;
    }
}

/// Query для игрока (исключаем голубей для избежания B0001).
type PlayerQuery<'w, 's> = Query<'w, 's, &'static Transform, (With<Player>, Without<Pigeon>)>;
/// Query для голубей (исключаем игрока для избежания B0001).
type PigeonQuery<'w, 's> = Query<
    'w,
    's,
    (&'static mut Transform, &'static mut PigeonData),
    (With<Pigeon>, Without<Player>),
>;

/// Поведение голубей: idle/walk/fly, реакция на игрока.
fn pigeon_behavior(time: Res<Time>, player_q: PlayerQuery, mut pigeon_q: PigeonQuery) {
    let Ok(player_transform) = player_q.single() else {
        return;
    };
    let player_pos = player_transform.translation;

    let dt = time.delta_secs();

    for (mut transform, mut data) in pigeon_q.iter_mut() {
        let pos = transform.translation;
        let dist_to_player = (pos - player_pos).length();

        match data.state {
            PigeonState::Idle | PigeonState::Walk => {
                // Реакция на игрока: вспархиваем
                if dist_to_player < FLEE_RADIUS {
                    data.state = PigeonState::Fly;
                    // Цель полёта: от игрока, плюс случайное смещение
                    let away = (pos - player_pos).normalize_or_zero();
                    let angle = data.phase + time.elapsed_secs() * 2.0;
                    let side = Vec3::new(angle.cos(), 0.0, angle.sin()) * 3.0;
                    data.target = pos + away * 10.0 + side + Vec3::Y * 3.0;
                    continue;
                }

                // Лёгкое блуждание
                let dist_to_target = (data.target - pos).length();
                if dist_to_target < 0.3 {
                    // Достигли цели — новая случайная цель рядом с домом
                    let angle = data.phase + time.elapsed_secs();
                    data.target = data.home + Vec3::new(angle.cos() * 2.0, 0.0, angle.sin() * 2.0);
                    data.state = PigeonState::Idle;
                } else {
                    data.state = PigeonState::Walk;
                    let dir = (data.target - pos).normalize_or_zero();
                    let new_pos = pos + dir * WALK_SPEED * dt;
                    // Держим на земле
                    transform.translation = Vec3::new(new_pos.x, PIGEON_Y_OFFSET, new_pos.z);
                    // Поворот по направлению
                    if dir.length_squared() > 0.001 {
                        let yaw = dir.x.atan2(dir.z);
                        transform.rotation = Quat::from_rotation_y(yaw);
                    }
                }
            }
            PigeonState::Fly => {
                let dist_to_target = (data.target - pos).length();
                if dist_to_target < 0.5 {
                    // Приземлились
                    data.state = PigeonState::Idle;
                    data.target = data.home
                        + Vec3::new(
                            (data.phase * 3.0).cos() * 2.0,
                            0.0,
                            (data.phase * 3.0).sin() * 2.0,
                        );
                    transform.translation.y = PIGEON_Y_OFFSET;
                } else {
                    let dir = (data.target - pos).normalize_or_zero();
                    let new_pos = pos + dir * FLY_SPEED * dt;
                    // Покачивание крыльями (синусоида по Y)
                    let bob = (time.elapsed_secs() * 10.0 + data.phase).sin() * 0.1;
                    transform.translation = Vec3::new(new_pos.x, new_pos.y + bob, new_pos.z);
                    // Поворот по направлению полёта
                    if dir.length_squared() > 0.001 {
                        let yaw = dir.x.atan2(dir.z);
                        transform.rotation = Quat::from_rotation_y(yaw);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_simple_rng_deterministic() {
        let mut rng1 = SimpleRng(42);
        let mut rng2 = SimpleRng(42);
        for _ in 0..10 {
            assert_eq!(rng1.next(), rng2.next());
        }
    }

    #[test]
    fn test_pigeon_scale_reasonable() {
        // Голубь должен быть меньше метра (проверка констант на этапе компиляции)
        const _: () = assert!(PIGEON_SCALE * 1.9 < 0.5, "pigeon too large");
        const _: () = assert!(PIGEON_SCALE * 1.9 > 0.1, "pigeon too small");
    }

    #[test]
    fn test_flock_count() {
        assert_eq!(MAX_PIGEONS / FLOCKS * FLOCKS, MAX_PIGEONS);
    }
}
