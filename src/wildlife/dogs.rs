//! Бродячие собаки (корги) в спальном районе «муравейники».
//!
//! Модель: `assets/models/dog.glb` (Gobkit Corgi, CC0).
//! Rigged model, 527 вершин, анимации: idle, walk, attack, dead.
//! Исходный размер ~441 units → масштаб 0.0015 даёт корги ~0.66 м.
//! Пересохранена через Blender 4.0.2 для совместимости с Bevy glTF parser.
//!
//! Поведение (по решению пользователя — нейтрально):
//! - 3 собаки во дворах спального района.
//! - FSM: Idle / Walk. Игнорируют игрока, просто бродят.
//! - Детерминированный спавн (seed=44).

use std::f32::consts::TAU;
use std::time::Duration;

use bevy::gltf::Gltf;
use bevy::prelude::*;

use crate::config::SetupSet;
use crate::island::{CITY_SCALE, CITY_X, CITY_Z};

// ---------------------------------------------------------------------------
// Зона спального района (плановые координаты → мир)
// ---------------------------------------------------------------------------

/// Центр спального района в плановых координатах.
const SLUM_PLAN_X: f32 = -25.0;
const SLUM_PLAN_Z: f32 = 194.0;
/// Радиус зоны спавна собак (в плановых единицах).
const SLUM_SPAWN_RADIUS_PLAN: f32 = 50.0;

/// Центр спального района в мировых координатах.
fn slum_center_world() -> Vec3 {
    Vec3::new(
        CITY_X + CITY_SCALE * SLUM_PLAN_X,
        0.0,
        CITY_Z + CITY_SCALE * SLUM_PLAN_Z,
    )
}

/// Радиус зоны спавна в мировых координатах.
fn slum_spawn_radius_world() -> f32 {
    SLUM_SPAWN_RADIUS_PLAN * CITY_SCALE
}

// ---------------------------------------------------------------------------
// Константы собак
// ---------------------------------------------------------------------------

/// Число собак.
const DOG_COUNT: usize = 3;
/// Масштаб модели: исходник ~441 units, корги ~0.66 м.
const DOG_SCALE: f32 = 0.0015;
/// Подъём модели над землёй.
const DOG_Y_OFFSET: f32 = 0.15;
/// Скорость ходьбы (м/с) — собаки не спешат.
const DOG_WALK_SPEED: f32 = 0.6;

pub struct DogsPlugin;

impl Plugin for DogsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup_dogs.in_set(SetupSet::Environment))
            .add_systems(
                Update,
                (
                    spawn_dogs_when_ready.run_if(not(resource_exists::<DogsSpawned>)),
                    setup_dog_animations.run_if(not(resource_exists::<DogsAnimationsSetup>)),
                    dog_behavior,
                ),
            );
    }
}

/// Маркер собаки.
#[derive(Component)]
pub struct Dog;

/// Состояние собаки.
#[derive(Component, Clone, Copy, PartialEq, Debug)]
enum DogState {
    Idle,
    Walk,
}

/// Данные собаки.
#[derive(Component)]
struct DogData {
    state: DogState,
    /// Целевая точка.
    target: Vec3,
    /// Домашняя зона (двор).
    home: Vec3,
    /// Случайная фаза.
    phase: f32,
    /// Таймер до следующего решения.
    timer: f32,
}

/// Загружаемый GLTF собаки.
#[derive(Resource)]
struct DogGltf(Handle<Gltf>);

/// Граф анимаций собаки.
#[derive(Resource)]
struct DogAnimations {
    idle: AnimationNodeIndex,
    walk: AnimationNodeIndex,
    graph_handle: Handle<AnimationGraph>,
}

/// Маркер того, что собаки уже заспавнены.
#[derive(Resource)]
struct DogsSpawned;

/// Маркер того, что анимации собак уже настроены.
#[derive(Resource)]
struct DogsAnimationsSetup;

fn setup_dogs(mut commands: Commands, asset_server: Res<AssetServer>) {
    commands.insert_resource(DogGltf(asset_server.load("models/dog.glb")));
    info!("dogs: loading dog.glb");
}

/// Детерминированный ГПСЧ.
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

/// Случайная точка в круге (равномерно по площади).
fn random_point_in_circle(rng: &mut SimpleRng, center: Vec3, radius: f32) -> Vec3 {
    let r = radius * rng.next().sqrt();
    let theta = rng.range(0.0, TAU);
    Vec3::new(
        center.x + r * theta.cos(),
        center.y,
        center.z + r * theta.sin(),
    )
}

fn spawn_dogs_when_ready(
    mut commands: Commands,
    gltf_handle: Res<DogGltf>,
    asset_server: Res<AssetServer>,
    gltfs: Res<Assets<Gltf>>,
    mut graphs: ResMut<Assets<AnimationGraph>>,
) {
    if !asset_server.is_loaded_with_dependencies(&gltf_handle.0) {
        return;
    }

    let gltf = gltfs.get(&gltf_handle.0).expect("loaded gltf should exist");

    let idle_clip = gltf.named_animations.get("idle").cloned();
    let walk_clip = gltf.named_animations.get("walk").cloned();

    let (graph, node_indices) = match (idle_clip, walk_clip) {
        (Some(i), Some(w)) => AnimationGraph::from_clips(vec![i, w]),
        _ => {
            error!(
                "dogs: missing idle/walk animations in dog.glb; found: {:?}",
                gltf.named_animations.keys().collect::<Vec<_>>()
            );
            return;
        }
    };
    let graph_handle = graphs.add(graph);

    commands.insert_resource(DogAnimations {
        idle: node_indices[0],
        walk: node_indices[1],
        graph_handle,
    });

    let scene = gltf
        .default_scene
        .clone()
        .expect("dog.glb should have a default scene");

    let center = slum_center_world();
    let radius = slum_spawn_radius_world();
    let mut rng = SimpleRng(44); // fixed seed

    for i in 0..DOG_COUNT {
        // Каждая собака — в своём «дворе» внутри спального района.
        let home = random_point_in_circle(&mut rng, center, radius);
        let pos = home + Vec3::new(rng.range(-2.0, 2.0), 0.0, rng.range(-2.0, 2.0));
        let target = random_point_in_circle(&mut rng, home, 5.0);

        commands.spawn((
            Name::new(format!("Dog_{}", i)),
            Dog,
            DogData {
                state: DogState::Idle,
                target,
                home,
                phase: rng.range(0.0, TAU),
                timer: rng.range(2.0, 5.0),
            },
            WorldAssetRoot(scene.clone()),
            Transform {
                translation: Vec3::new(pos.x, DOG_Y_OFFSET, pos.z),
                rotation: Quat::from_rotation_y(rng.range(0.0, TAU)),
                scale: Vec3::splat(DOG_SCALE),
            },
        ));
    }

    commands.insert_resource(DogsSpawned);
    info!(
        "dogs: spawned {} dogs in slum district at {:?}",
        DOG_COUNT, center
    );
}

/// Прицепляем graph анимаций к AnimationPlayer каждой собаки.
fn setup_dog_animations(
    mut commands: Commands,
    animations: Option<Res<DogAnimations>>,
    dog_q: Query<Entity, With<Dog>>,
    mut player_q: Query<(Entity, &mut AnimationPlayer), Without<AnimationGraphHandle>>,
    children_q: Query<&Children>,
) {
    let Some(animations) = animations else {
        return;
    };

    for dog_entity in dog_q.iter() {
        for child in children_q.iter_descendants(dog_entity) {
            let Ok((player_entity, mut player)) = player_q.get_mut(child) else {
                continue;
            };

            let mut transitions = AnimationTransitions::new();
            transitions
                .play(&mut player, animations.idle, Duration::ZERO)
                .repeat();

            commands
                .entity(player_entity)
                .insert(AnimationGraphHandle(animations.graph_handle.clone()))
                .insert(transitions);

            info!("dogs: animation graph attached to dog {:?}", dog_entity);
            break;
        }
    }
    // All dogs processed — mark as done so this system stops running every frame.
    commands.insert_resource(DogsAnimationsSetup);
}

/// Query для собак (исключаем игрока для избежания B0001).
type DogQuery<'w, 's> = Query<
    'w,
    's,
    (&'static mut Transform, &'static mut DogData, Entity),
    (With<Dog>, Without<crate::player::Player>),
>;
/// Query для AnimationPlayer собак.
type DogAnimQuery<'w, 's> = Query<
    'w,
    's,
    (
        &'static mut AnimationPlayer,
        &'static mut AnimationTransitions,
    ),
    Without<crate::player::Player>,
>;

/// Поведение собак: Idle/Walk, нейтральны к игроку (по решению пользователя).
fn dog_behavior(
    time: Res<Time>,
    mut dog_q: DogQuery,
    mut anim_q: DogAnimQuery,
    children_q: Query<&Children>,
    animations: Option<Res<DogAnimations>>,
) {
    let Some(animations) = animations else {
        return;
    };
    let dt = time.delta_secs();

    for (mut transform, mut data, dog_entity) in dog_q.iter_mut() {
        let pos = transform.translation;

        match data.state {
            DogState::Idle => {
                data.timer -= dt;
                if data.timer <= 0.0 {
                    // Выбираем новую цель рядом с домом
                    let angle = data.phase + time.elapsed_secs() * 0.5;
                    data.target = data.home + Vec3::new(angle.cos() * 4.0, 0.0, angle.sin() * 4.0);
                    data.state = DogState::Walk;
                    data.timer = 3.0 + data.phase.fract() * 4.0;
                    switch_dog_animation(&mut anim_q, &children_q, dog_entity, animations.walk);
                }
            }
            DogState::Walk => {
                let to_target = Vec3::new(data.target.x - pos.x, 0.0, data.target.z - pos.z);
                let dist = to_target.length();
                if dist < 0.3 || data.timer <= 0.0 {
                    data.state = DogState::Idle;
                    data.timer = 2.0 + data.phase.fract() * 4.0;
                    switch_dog_animation(&mut anim_q, &children_q, dog_entity, animations.idle);
                } else {
                    data.timer -= dt;
                    let dir = to_target / dist;
                    let new_pos = pos + dir * DOG_WALK_SPEED * dt;
                    transform.translation = Vec3::new(new_pos.x, DOG_Y_OFFSET, new_pos.z);
                    if dir.length_squared() > 0.001 {
                        let yaw = dir.x.atan2(dir.z);
                        transform.rotation = Quat::from_rotation_y(yaw);
                    }
                }
            }
        }
    }
}

/// Переключает анимацию собаки.
fn switch_dog_animation(
    anim_q: &mut DogAnimQuery,
    children_q: &Query<&Children>,
    dog_entity: Entity,
    target: AnimationNodeIndex,
) {
    for child in children_q.iter_descendants(dog_entity) {
        let Ok((mut player, mut transitions)) = anim_q.get_mut(child) else {
            continue;
        };
        let current = player.playing_animations().next().map(|(idx, _)| *idx);
        if current != Some(target) {
            transitions
                .play(&mut player, target, Duration::from_millis(200))
                .repeat();
        }
        break;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_simple_rng_deterministic() {
        let mut rng1 = SimpleRng(44);
        let mut rng2 = SimpleRng(44);
        for _ in 0..10 {
            assert_eq!(rng1.next(), rng2.next());
        }
    }

    #[test]
    fn test_dog_scale_reasonable() {
        // Корги ~0.66м (исходник ~441 units)
        const _: () = assert!(DOG_SCALE * 441.0 < 0.9, "dog too large");
        const _: () = assert!(DOG_SCALE * 441.0 > 0.4, "dog too small");
    }

    #[test]
    fn test_dog_count() {
        assert_eq!(DOG_COUNT, 3);
    }

    #[test]
    fn test_slum_center_world() {
        let c = slum_center_world();
        // План (-25, 194) → мир: x = 190 + 0.68*(-25) = 173, z = 80 + 0.68*194 = 211.92
        assert!((c.x - 173.0).abs() < 0.5, "slum center x wrong: {}", c.x);
        assert!((c.z - 211.92).abs() < 0.5, "slum center z wrong: {}", c.z);
    }

    #[test]
    fn test_random_point_in_circle() {
        let mut rng = SimpleRng(123);
        let center = Vec3::ZERO;
        let radius = 10.0;
        for _ in 0..100 {
            let p = random_point_in_circle(&mut rng, center, radius);
            let dist = (p - center).length();
            assert!(dist <= radius + 1e-4, "point outside circle: {}", dist);
        }
    }
}
