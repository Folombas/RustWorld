//! Крысы в промзоне.
//!
//! Модель: `assets/models/rat.glb` (Gobkit Free Animal Pack, CC0).
//! Rigged model, 646 вершин, анимации: idle, walk, attack, dead.
//! Исходный размер ~5.8 units → масштаб 0.05 даёт крысу ~0.29 м.
//! Пересохранена через Blender 4.0.2 для совместимости с Bevy glTF parser.
//!
//! Поведение:
//! - 8 крыс в 4 группах (по 2) в промзоне (юго-восточная отмель острова).
//! - FSM: Idle / Walk / Run.
//! - Run: резко разбегаются от игрока (< 3 м).
//! - Детерминированный спавн (seed=43).

use std::f32::consts::TAU;
use std::time::Duration;

use bevy::gltf::Gltf;
use bevy::prelude::*;

use crate::config::SetupSet;
use crate::island::{IND_X0, IND_X1, IND_Z0, IND_Z1};
use crate::player::Player;

// ---------------------------------------------------------------------------
// Константы крыс
// ---------------------------------------------------------------------------

/// Число крыс (4 группы по 2).
const RAT_COUNT: usize = 8;
/// Число групп.
const RAT_GROUPS: usize = 4;
/// Масштаб модели: исходник ~5.8 units, крыса ~0.29 м.
const RAT_SCALE: f32 = 0.05;
/// Подъём модели над землёй (origin в центре тела).
const RAT_Y_OFFSET: f32 = 0.06;
/// Скорость ходьбы (м/с).
const RAT_WALK_SPEED: f32 = 0.4;
/// Скорость бега (м/с) — крысы шустро разбегаются.
const RAT_RUN_SPEED: f32 = 2.5;
/// Радиус реакции на игрока (м) — разбегаются.
const RAT_FLEE_RADIUS: f32 = 3.0;
/// Дистанция побега (м).
const RAT_FLEE_DIST: f32 = 6.0;

/// Случайная точка внутри прямоугольника промзоны (с отступом от края).
fn random_industrial_point(rng: &mut SimpleRng) -> Vec3 {
    let margin = 10.0;
    let x = rng.range(IND_X0 + margin, IND_X1 - margin);
    let z = rng.range(IND_Z0 + margin, IND_Z1 - margin);
    Vec3::new(x, 0.0, z)
}

pub struct RatsPlugin;

impl Plugin for RatsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup_rats.in_set(SetupSet::Environment))
            .add_systems(
                Update,
                (
                    spawn_rats_when_ready.run_if(not(resource_exists::<RatsSpawned>)),
                    setup_rat_animations.run_if(not(resource_exists::<RatsAnimationsSetup>)),
                    rat_behavior,
                ),
            );
    }
}

/// Маркер крысы.
#[derive(Component)]
pub struct Rat;

/// Состояние крысы.
#[derive(Component, Clone, Copy, PartialEq, Debug)]
enum RatState {
    Idle,
    Walk,
    Run,
}

/// Данные крысы.
#[derive(Component)]
struct RatData {
    state: RatState,
    /// Целевая точка.
    target: Vec3,
    /// Домашняя зона (центр группы).
    home: Vec3,
    /// Случайная фаза.
    phase: f32,
    /// Таймер до следующего решения.
    timer: f32,
}

/// Загружаемый GLTF крысы.
#[derive(Resource)]
struct RatGltf(Handle<Gltf>);

/// Граф анимаций крысы.
#[derive(Resource)]
struct RatAnimations {
    idle: AnimationNodeIndex,
    walk: AnimationNodeIndex,
    graph_handle: Handle<AnimationGraph>,
}

/// Маркер того, что крысы уже заспавнены.
#[derive(Resource)]
struct RatsSpawned;

/// Маркер того, что анимации крыс уже настроены.
#[derive(Resource)]
struct RatsAnimationsSetup;

fn setup_rats(mut commands: Commands, asset_server: Res<AssetServer>) {
    commands.insert_resource(RatGltf(asset_server.load("models/rat.glb")));
    info!("rats: loading rat.glb");
}

/// Детерминированный ГПСЧ (тот же, что у голубей/уток).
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

fn spawn_rats_when_ready(
    mut commands: Commands,
    gltf_handle: Res<RatGltf>,
    asset_server: Res<AssetServer>,
    gltfs: Res<Assets<Gltf>>,
    mut graphs: ResMut<Assets<AnimationGraph>>,
) {
    if !asset_server.is_loaded_with_dependencies(&gltf_handle.0) {
        return;
    }

    let gltf = gltfs.get(&gltf_handle.0).expect("loaded gltf should exist");

    // Ищем анимации idle и walk.
    let idle_clip = gltf.named_animations.get("idle").cloned();
    let walk_clip = gltf.named_animations.get("walk").cloned();

    let (graph, node_indices) = match (idle_clip, walk_clip) {
        (Some(i), Some(w)) => AnimationGraph::from_clips(vec![i, w]),
        _ => {
            error!(
                "rats: missing idle/walk animations in rat.glb; found: {:?}",
                gltf.named_animations.keys().collect::<Vec<_>>()
            );
            return;
        }
    };
    let graph_handle = graphs.add(graph);

    commands.insert_resource(RatAnimations {
        idle: node_indices[0],
        walk: node_indices[1],
        graph_handle,
    });

    let scene = gltf
        .default_scene
        .clone()
        .expect("rat.glb should have a default scene");

    let mut rng = SimpleRng(43); // fixed seed для детерминизма
    let per_group = RAT_COUNT / RAT_GROUPS;

    for group in 0..RAT_GROUPS {
        // Центр группы — случайная точка в промзоне.
        let group_center = random_industrial_point(&mut rng);

        for i in 0..per_group {
            let offset = Vec3::new(rng.range(-2.0, 2.0), 0.0, rng.range(-2.0, 2.0));
            let pos = group_center + offset;
            let target = group_center + Vec3::new(rng.range(-3.0, 3.0), 0.0, rng.range(-3.0, 3.0));

            commands.spawn((
                Name::new(format!("Rat_{}_{}", group, i)),
                Rat,
                RatData {
                    state: RatState::Idle,
                    target,
                    home: group_center,
                    phase: rng.range(0.0, TAU),
                    timer: rng.range(1.0, 4.0),
                },
                WorldAssetRoot(scene.clone()),
                Transform {
                    translation: Vec3::new(pos.x, RAT_Y_OFFSET, pos.z),
                    rotation: Quat::from_rotation_y(rng.range(0.0, TAU)),
                    scale: Vec3::splat(RAT_SCALE),
                },
            ));
        }
    }

    commands.insert_resource(RatsSpawned);
    info!(
        "rats: spawned {} rats in {} groups in industrial zone",
        RAT_COUNT, RAT_GROUPS
    );
}

/// Прицепляем graph анимаций к AnimationPlayer каждой крысы.
fn setup_rat_animations(
    mut commands: Commands,
    animations: Option<Res<RatAnimations>>,
    rat_q: Query<Entity, With<Rat>>,
    mut player_q: Query<(Entity, &mut AnimationPlayer), Without<AnimationGraphHandle>>,
    children_q: Query<&Children>,
) {
    let Some(animations) = animations else {
        return;
    };

    for rat_entity in rat_q.iter() {
        for child in children_q.iter_descendants(rat_entity) {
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

            info!("rats: animation graph attached to rat {:?}", rat_entity);
            break; // у каждой крысы ровно один AnimationPlayer
        }
    }
    // All rats processed — mark as done so this system stops running every frame.
    commands.insert_resource(RatsAnimationsSetup);
}

/// Query для игрока (исключаем крыс для избежания B0001).
type PlayerQuery<'w, 's> = Query<'w, 's, &'static Transform, (With<Player>, Without<Rat>)>;
/// Query для крыс (исключаем игрока для избежания B0001).
type RatQuery<'w, 's> = Query<
    'w,
    's,
    (&'static mut Transform, &'static mut RatData, Entity),
    (With<Rat>, Without<Player>),
>;
/// Query для AnimationPlayer крыс.
type RatAnimQuery<'w, 's> = Query<
    'w,
    's,
    (
        &'static mut AnimationPlayer,
        &'static mut AnimationTransitions,
    ),
    Without<Player>,
>;

/// Поведение крыс: Idle/Walk/Run, реакция на игрока (разбегаются).
fn rat_behavior(
    time: Res<Time>,
    player_q: PlayerQuery,
    mut rat_q: RatQuery,
    mut anim_q: RatAnimQuery,
    children_q: Query<&Children>,
    animations: Option<Res<RatAnimations>>,
) {
    let Some(animations) = animations else {
        return;
    };
    let Ok(player_transform) = player_q.single() else {
        return;
    };
    let player_pos = player_transform.translation;
    let dt = time.delta_secs();

    for (mut transform, mut data, rat_entity) in rat_q.iter_mut() {
        let pos = transform.translation;
        let dist_to_player = (pos - player_pos).length();

        // --- Реакция на игрока: разбегаются ---
        if dist_to_player < RAT_FLEE_RADIUS && data.state != RatState::Run {
            data.state = RatState::Run;
            let away = (pos - player_pos).normalize_or_zero();
            let side_angle = data.phase + time.elapsed_secs() * 3.0;
            let side = Vec3::new(side_angle.cos(), 0.0, side_angle.sin()) * 2.0;
            data.target = pos + away * RAT_FLEE_DIST + side;
            // Запускаем walk анимацию (быстрое передвижение)
            switch_rat_animation(
                &mut anim_q,
                &children_q,
                rat_entity,
                animations.walk,
                &animations,
            );
        }

        match data.state {
            RatState::Idle => {
                data.timer -= dt;
                if data.timer <= 0.0 {
                    // Выбираем новую цель рядом с домом
                    let angle = data.phase + time.elapsed_secs();
                    data.target = data.home + Vec3::new(angle.cos() * 2.0, 0.0, angle.sin() * 2.0);
                    data.state = RatState::Walk;
                    data.timer = 2.0 + data.phase.fract() * 3.0;
                    switch_rat_animation(
                        &mut anim_q,
                        &children_q,
                        rat_entity,
                        animations.walk,
                        &animations,
                    );
                }
            }
            RatState::Walk => {
                let to_target = Vec3::new(data.target.x - pos.x, 0.0, data.target.z - pos.z);
                let dist = to_target.length();
                if dist < 0.2 || data.timer <= 0.0 {
                    data.state = RatState::Idle;
                    data.timer = 1.0 + data.phase.fract() * 3.0;
                    switch_rat_animation(
                        &mut anim_q,
                        &children_q,
                        rat_entity,
                        animations.idle,
                        &animations,
                    );
                } else {
                    data.timer -= dt;
                    let dir = to_target / dist;
                    let new_pos = pos + dir * RAT_WALK_SPEED * dt;
                    transform.translation = Vec3::new(new_pos.x, RAT_Y_OFFSET, new_pos.z);
                    if dir.length_squared() > 0.001 {
                        let yaw = dir.x.atan2(dir.z);
                        transform.rotation = Quat::from_rotation_y(yaw);
                    }
                }
            }
            RatState::Run => {
                let to_target = Vec3::new(data.target.x - pos.x, 0.0, data.target.z - pos.z);
                let dist = to_target.length();
                if dist < 0.5 {
                    // Dopbegali — успокоились
                    data.state = RatState::Idle;
                    data.timer = 2.0 + data.phase.fract() * 3.0;
                    data.home = transform.translation;
                    switch_rat_animation(
                        &mut anim_q,
                        &children_q,
                        rat_entity,
                        animations.idle,
                        &animations,
                    );
                } else {
                    let dir = to_target / dist;
                    let new_pos = pos + dir * RAT_RUN_SPEED * dt;
                    transform.translation = Vec3::new(new_pos.x, RAT_Y_OFFSET, new_pos.z);
                    if dir.length_squared() > 0.001 {
                        let yaw = dir.x.atan2(dir.z);
                        transform.rotation = Quat::from_rotation_y(yaw);
                    }
                }
            }
        }
    }
}

/// Переключает анимацию крысы (если отличается от текущей).
fn switch_rat_animation(
    anim_q: &mut RatAnimQuery,
    children_q: &Query<&Children>,
    rat_entity: Entity,
    target: AnimationNodeIndex,
    animations: &RatAnimations,
) {
    for child in children_q.iter_descendants(rat_entity) {
        let Ok((mut player, mut transitions)) = anim_q.get_mut(child) else {
            continue;
        };
        let current = player.playing_animations().next().map(|(idx, _)| *idx);
        if current != Some(target) {
            transitions
                .play(&mut player, target, Duration::from_millis(150))
                .repeat();
        }
        break;
    }
    let _ = animations; // graph уже прикреплён
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_simple_rng_deterministic() {
        let mut rng1 = SimpleRng(43);
        let mut rng2 = SimpleRng(43);
        for _ in 0..10 {
            assert_eq!(rng1.next(), rng2.next());
        }
    }

    #[test]
    fn test_rat_scale_reasonable() {
        // Крыса ~0.29м (исходник ~5.8 units)
        const _: () = assert!(RAT_SCALE * 5.8 < 0.4, "rat too large");
        const _: () = assert!(RAT_SCALE * 5.8 > 0.15, "rat too small");
    }

    #[test]
    fn test_rat_count_divisible_by_groups() {
        assert_eq!(RAT_COUNT % RAT_GROUPS, 0);
        assert_eq!(RAT_COUNT, 8);
    }
}
