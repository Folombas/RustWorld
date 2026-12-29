//! Бродячие коты в спальном районе «муравейники».
//!
//! Модель: `assets/models/cat.glb` (Vuena free-low-poly-animals-cc0, CC0).
//! Rigged model, 5823 вершины, 12 анимаций: idle, idle_alt, walk, run, jump,
//! eat, sit, sleep, attack, call, hit, death.
//! Модель уже в метрах (~0.6 м) → масштаб 1.0.
//! Генератор: Khronos glTF Blender I/O (уже совместима с Bevy).
//!
//! Поведение (по решению пользователя — отбегают):
//! - 3 кота во дворах спального района.
//! - FSM: Idle / Walk / Sit / Eat / Run.
//! - Run: отбегают от игрока (< 3 м), держат дистанцию.
//! - Детерминированный спавн (seed=45).

use std::f32::consts::TAU;
use std::time::Duration;

use bevy::gltf::Gltf;
use bevy::prelude::*;

use crate::config::SetupSet;
use crate::island::{CITY_SCALE, CITY_X, CITY_Z};
use crate::player::Player;

// ---------------------------------------------------------------------------
// Зона спального района (та же, что у собак)
// ---------------------------------------------------------------------------

/// Центр спального района в плановых координатах.
const SLUM_PLAN_X: f32 = -25.0;
const SLUM_PLAN_Z: f32 = 194.0;
/// Радиус зоны спавна котов (в плановых единицах).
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
// Константы котов
// ---------------------------------------------------------------------------

/// Число котов.
const CAT_COUNT: usize = 3;
/// Масштаб модели: уже в метрах (~0.6 м).
const CAT_SCALE: f32 = 1.0;
/// Подъём модели над землёй.
const CAT_Y_OFFSET: f32 = 0.12;
/// Скорость ходьбы (м/с).
const CAT_WALK_SPEED: f32 = 0.5;
/// Скорость бега (м/с) — коты отбегают.
const CAT_RUN_SPEED: f32 = 3.0;
/// Радиус реакции на игрока (м) — отбегают.
const CAT_FLEE_RADIUS: f32 = 3.0;
/// Дистанция побега (м).
const CAT_FLEE_DIST: f32 = 5.0;

pub struct CatsPlugin;

impl Plugin for CatsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup_cats.in_set(SetupSet::Environment))
            .add_systems(
                Update,
                (
                    spawn_cats_when_ready.run_if(not(resource_exists::<CatsSpawned>)),
                    setup_cat_animations.run_if(not(resource_exists::<CatsAnimationsSetup>)),
                    cat_behavior,
                ),
            );
    }
}

/// Маркер кота.
#[derive(Component)]
pub struct Cat;

/// Состояние кота.
#[derive(Component, Clone, Copy, PartialEq, Debug)]
enum CatState {
    Idle,
    Walk,
    Sit,
    Eat,
    Run,
}

/// Данные кота.
#[derive(Component)]
struct CatData {
    state: CatState,
    /// Целевая точка.
    target: Vec3,
    /// Домашняя зона (двор).
    home: Vec3,
    /// Случайная фаза.
    phase: f32,
    /// Таймер до следующего решения.
    timer: f32,
}

/// Загружаемый GLTF кота.
#[derive(Resource)]
struct CatGltf(Handle<Gltf>);

/// Граф анимаций кота.
#[derive(Resource)]
struct CatAnimations {
    idle: AnimationNodeIndex,
    walk: AnimationNodeIndex,
    run: AnimationNodeIndex,
    sit: AnimationNodeIndex,
    eat: AnimationNodeIndex,
    graph_handle: Handle<AnimationGraph>,
}

/// Маркер того, что коты уже заспавнены.
#[derive(Resource)]
struct CatsSpawned;

/// Маркер того, что анимации котов уже настроены.
#[derive(Resource)]
struct CatsAnimationsSetup;

fn setup_cats(mut commands: Commands, asset_server: Res<AssetServer>) {
    commands.insert_resource(CatGltf(asset_server.load("models/cat.glb")));
    info!("cats: loading cat.glb");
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

fn spawn_cats_when_ready(
    mut commands: Commands,
    gltf_handle: Res<CatGltf>,
    asset_server: Res<AssetServer>,
    gltfs: Res<Assets<Gltf>>,
    mut graphs: ResMut<Assets<AnimationGraph>>,
) {
    if !asset_server.is_loaded_with_dependencies(&gltf_handle.0) {
        return;
    }

    let gltf = gltfs.get(&gltf_handle.0).expect("loaded gltf should exist");

    // Ищем нужные анимации кота.
    let get = |name: &str| gltf.named_animations.get(name).cloned();
    let (idle, walk, run, sit, eat) =
        (get("idle"), get("walk"), get("run"), get("sit"), get("eat"));

    let (clips, names) = match (idle, walk, run, sit, eat) {
        (Some(i), Some(w), Some(r), Some(s), Some(e)) => {
            (vec![i, w, r, s, e], ["idle", "walk", "run", "sit", "eat"])
        }
        _ => {
            error!(
                "cats: missing animations in cat.glb; found: {:?}",
                gltf.named_animations.keys().collect::<Vec<_>>()
            );
            return;
        }
    };
    let _ = names;

    let (graph, node_indices) = AnimationGraph::from_clips(clips);
    let graph_handle = graphs.add(graph);

    commands.insert_resource(CatAnimations {
        idle: node_indices[0],
        walk: node_indices[1],
        run: node_indices[2],
        sit: node_indices[3],
        eat: node_indices[4],
        graph_handle,
    });

    let scene = gltf
        .default_scene
        .clone()
        .expect("cat.glb should have a default scene");

    let center = slum_center_world();
    let radius = slum_spawn_radius_world();
    let mut rng = SimpleRng(45); // fixed seed

    for i in 0..CAT_COUNT {
        // Каждый кот — в своём «дворе».
        let home = random_point_in_circle(&mut rng, center, radius);
        let pos = home + Vec3::new(rng.range(-1.5, 1.5), 0.0, rng.range(-1.5, 1.5));
        let target = random_point_in_circle(&mut rng, home, 4.0);

        commands.spawn((
            Name::new(format!("Cat_{}", i)),
            Cat,
            CatData {
                state: CatState::Idle,
                target,
                home,
                phase: rng.range(0.0, TAU),
                timer: rng.range(2.0, 5.0),
            },
            WorldAssetRoot(scene.clone()),
            Transform {
                translation: Vec3::new(pos.x, CAT_Y_OFFSET, pos.z),
                rotation: Quat::from_rotation_y(rng.range(0.0, TAU)),
                scale: Vec3::splat(CAT_SCALE),
            },
        ));
    }

    commands.insert_resource(CatsSpawned);
    info!(
        "cats: spawned {} cats in slum district at {:?}",
        CAT_COUNT, center
    );
}

/// Прицепляем graph анимаций к AnimationPlayer каждого кота.
fn setup_cat_animations(
    mut commands: Commands,
    animations: Option<Res<CatAnimations>>,
    cat_q: Query<Entity, With<Cat>>,
    mut player_q: Query<(Entity, &mut AnimationPlayer), Without<AnimationGraphHandle>>,
    children_q: Query<&Children>,
) {
    let Some(animations) = animations else {
        return;
    };

    for cat_entity in cat_q.iter() {
        for child in children_q.iter_descendants(cat_entity) {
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

            info!("cats: animation graph attached to cat {:?}", cat_entity);
            break;
        }
    }
    // All cats processed — mark as done so this system stops running every frame.
    commands.insert_resource(CatsAnimationsSetup);
}

/// Query для игрока (исключаем котов для избежания B0001).
type PlayerQuery<'w, 's> = Query<'w, 's, &'static Transform, (With<Player>, Without<Cat>)>;
/// Query для котов (исключаем игрока для избежания B0001).
type CatQuery<'w, 's> = Query<
    'w,
    's,
    (&'static mut Transform, &'static mut CatData, Entity),
    (With<Cat>, Without<Player>),
>;
/// Query для AnimationPlayer котов.
type CatAnimQuery<'w, 's> = Query<
    'w,
    's,
    (
        &'static mut AnimationPlayer,
        &'static mut AnimationTransitions,
    ),
    Without<Player>,
>;

/// Поведение котов: Idle/Walk/Sit/Eat/Run, отбегают от игрока.
fn cat_behavior(
    time: Res<Time>,
    player_q: PlayerQuery,
    mut cat_q: CatQuery,
    mut anim_q: CatAnimQuery,
    children_q: Query<&Children>,
    animations: Option<Res<CatAnimations>>,
) {
    let Some(animations) = animations else {
        return;
    };
    let Ok(player_transform) = player_q.single() else {
        return;
    };
    let player_pos = player_transform.translation;
    let dt = time.delta_secs();

    for (mut transform, mut data, cat_entity) in cat_q.iter_mut() {
        let pos = transform.translation;
        let dist_to_player = (pos - player_pos).length();

        // --- Реакция на игрока: отбегают ---
        if dist_to_player < CAT_FLEE_RADIUS && data.state != CatState::Run {
            data.state = CatState::Run;
            let away = (pos - player_pos).normalize_or_zero();
            let side_angle = data.phase + time.elapsed_secs() * 2.0;
            let side = Vec3::new(side_angle.cos(), 0.0, side_angle.sin()) * 1.5;
            data.target = pos + away * CAT_FLEE_DIST + side;
            switch_cat_animation(&mut anim_q, &children_q, cat_entity, animations.run);
        }

        match data.state {
            CatState::Idle | CatState::Sit | CatState::Eat => {
                data.timer -= dt;
                if data.timer <= 0.0 {
                    // Выбираем следующее состояние случайно
                    let roll = (data.phase * 7.0 + time.elapsed_secs() * 0.3).fract();
                    if roll < 0.4 {
                        // Идём гулять
                        let angle = data.phase + time.elapsed_secs() * 0.5;
                        data.target =
                            data.home + Vec3::new(angle.cos() * 3.0, 0.0, angle.sin() * 3.0);
                        data.state = CatState::Walk;
                        data.timer = 3.0 + data.phase.fract() * 3.0;
                        switch_cat_animation(&mut anim_q, &children_q, cat_entity, animations.walk);
                    } else if roll < 0.7 {
                        // Садимся
                        data.state = CatState::Sit;
                        data.timer = 3.0 + data.phase.fract() * 4.0;
                        switch_cat_animation(&mut anim_q, &children_q, cat_entity, animations.sit);
                    } else {
                        // Едим
                        data.state = CatState::Eat;
                        data.timer = 2.0 + data.phase.fract() * 3.0;
                        switch_cat_animation(&mut anim_q, &children_q, cat_entity, animations.eat);
                    }
                }
            }
            CatState::Walk => {
                let to_target = Vec3::new(data.target.x - pos.x, 0.0, data.target.z - pos.z);
                let dist = to_target.length();
                if dist < 0.25 || data.timer <= 0.0 {
                    data.state = CatState::Idle;
                    data.timer = 2.0 + data.phase.fract() * 3.0;
                    switch_cat_animation(&mut anim_q, &children_q, cat_entity, animations.idle);
                } else {
                    data.timer -= dt;
                    let dir = to_target / dist;
                    let new_pos = pos + dir * CAT_WALK_SPEED * dt;
                    transform.translation = Vec3::new(new_pos.x, CAT_Y_OFFSET, new_pos.z);
                    if dir.length_squared() > 0.001 {
                        let yaw = dir.x.atan2(dir.z);
                        transform.rotation = Quat::from_rotation_y(yaw);
                    }
                }
            }
            CatState::Run => {
                let to_target = Vec3::new(data.target.x - pos.x, 0.0, data.target.z - pos.z);
                let dist = to_target.length();
                if dist < 0.4 {
                    // Dopbegali — успокоились
                    data.state = CatState::Idle;
                    data.timer = 2.0 + data.phase.fract() * 3.0;
                    data.home = transform.translation;
                    switch_cat_animation(&mut anim_q, &children_q, cat_entity, animations.idle);
                } else {
                    let dir = to_target / dist;
                    let new_pos = pos + dir * CAT_RUN_SPEED * dt;
                    transform.translation = Vec3::new(new_pos.x, CAT_Y_OFFSET, new_pos.z);
                    if dir.length_squared() > 0.001 {
                        let yaw = dir.x.atan2(dir.z);
                        transform.rotation = Quat::from_rotation_y(yaw);
                    }
                }
            }
        }
    }
}

/// Переключает анимацию кота.
fn switch_cat_animation(
    anim_q: &mut CatAnimQuery,
    children_q: &Query<&Children>,
    cat_entity: Entity,
    target: AnimationNodeIndex,
) {
    for child in children_q.iter_descendants(cat_entity) {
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
        let mut rng1 = SimpleRng(45);
        let mut rng2 = SimpleRng(45);
        for _ in 0..10 {
            assert_eq!(rng1.next(), rng2.next());
        }
    }

    #[test]
    fn test_cat_scale_is_meters() {
        // Кот уже в метрах (~0.6 м), масштаб 1.0
        const _: () = assert!(
            CAT_SCALE == 1.0,
            "cat should use scale 1.0 (already in meters)"
        );
    }

    #[test]
    fn test_cat_count() {
        assert_eq!(CAT_COUNT, 3);
    }

    #[test]
    fn test_slum_center_world() {
        let c = slum_center_world();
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
