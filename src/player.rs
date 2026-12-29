//! Главный герой — ходящий человек, которым управляет игрок.
//!
//! Модель: `assets/models/hero.glb` (low-poly-soldier, CC0, mintdotgg/free-animated-3d-characters).
//! Скелет: 17 костей, анимации: idle-a, walk, jog, jump-2 и др.

use std::time::Duration;

use bevy::gltf::Gltf;
use bevy::prelude::*;
use bevy::world_serialization::WorldInstanceReady;

use crate::config::SetupSet;
use crate::island::{CITY_X, CITY_Z};
use crate::state::GameState;

pub struct PlayerPlugin;

impl Plugin for PlayerPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup_player.in_set(SetupSet::Environment))
            .add_systems(
                Update,
                (
                    spawn_player_when_ready.run_if(not(resource_exists::<PlayerAnimations>)),
                    player_movement,
                    player_animation,
                ),
            );
    }
}

/// Маркер главного героя.
#[derive(Component)]
pub struct Player;

/// Загружаемый GLTF героя.
#[derive(Resource)]
struct PlayerGltf(Handle<Gltf>);

/// Индексы анимаций и handle графа анимаций.
#[derive(Resource)]
struct PlayerAnimations {
    idle: AnimationNodeIndex,
    walk: AnimationNodeIndex,
    jog: AnimationNodeIndex,
    graph_handle: Handle<AnimationGraph>,
}

/// Entity of the player's AnimationPlayer, cached after first discovery
/// to avoid iterating descendants every frame in `player_animation`.
#[derive(Resource)]
struct PlayerAnimPlayer(Entity);

/// Текущее состояние движения игрока.
#[derive(Component, Default)]
struct PlayerMovement {
    speed: f32,
}

fn setup_player(mut commands: Commands, asset_server: Res<AssetServer>) {
    commands.insert_resource(PlayerGltf(asset_server.load("models/hero.glb")));
    info!("player: loading hero.glb");
}

fn spawn_player_when_ready(
    mut commands: Commands,
    gltf_handle: Res<PlayerGltf>,
    asset_server: Res<AssetServer>,
    gltfs: Res<Assets<Gltf>>,
    mut graphs: ResMut<Assets<AnimationGraph>>,
) {
    if !asset_server.is_loaded_with_dependencies(&gltf_handle.0) {
        return;
    }

    let gltf = gltfs.get(&gltf_handle.0).expect("loaded gltf should exist");

    // Имена анимаций из README модели: idle-a, walk, jog, jump-2, ...
    let idle_clip = gltf.named_animations.get("idle-a").cloned();
    let walk_clip = gltf.named_animations.get("walk").cloned();
    let jog_clip = gltf.named_animations.get("jog").cloned();

    let (clips, names) = match (idle_clip, walk_clip, jog_clip) {
        (Some(i), Some(w), Some(j)) => (vec![i, w, j], ["idle", "walk", "jog"]),
        _ => {
            error!(
                "player: missing animations in hero.glb; found: {:?}",
                gltf.named_animations.keys().collect::<Vec<_>>()
            );
            return;
        }
    };

    let (graph, node_indices) = AnimationGraph::from_clips(clips);
    let graph_handle = graphs.add(graph);

    commands.insert_resource(PlayerAnimations {
        idle: node_indices[0],
        walk: node_indices[1],
        jog: node_indices[2],
        graph_handle,
    });

    let scene = gltf
        .default_scene
        .clone()
        .expect("hero.glb should have a default scene");

    // Спавним героя в центре города (площадь перед ратушей).
    commands
        .spawn((
            Name::new("Player"),
            Player,
            PlayerMovement::default(),
            WorldAssetRoot(scene),
            Transform::from_xyz(CITY_X, 0.0, CITY_Z + 20.0),
        ))
        .observe(setup_player_scene);

    info!(
        "player: spawned hero at ({}, {}, {})",
        CITY_X,
        0.0,
        CITY_Z + 20.0
    );
    let _ = names;
}

fn setup_player_scene(
    _ready: On<WorldInstanceReady>,
    mut commands: Commands,
    animations: Res<PlayerAnimations>,
    player_q: Query<Entity, With<Player>>,
    mut players: Query<(Entity, &mut AnimationPlayer), Without<Player>>,
    children_q: Query<&Children>,
) {
    // AnimationPlayer добавляется Bevy к корню анимации внутри сцены.
    // Ищем его только среди потомков сущности игрока (чтобы не трогать
    // AnimationPlayer других анимированных сцен, например уток).
    for player_entity in player_q.iter() {
        for child in children_q.iter_descendants(player_entity) {
            let Ok((entity, mut player)) = players.get_mut(child) else {
                continue;
            };

            let mut transitions = AnimationTransitions::new();
            transitions
                .play(&mut player, animations.idle, Duration::ZERO)
                .repeat();

            commands
                .entity(entity)
                .insert(AnimationGraphHandle(animations.graph_handle.clone()))
                .insert(transitions);

            // Cache the AnimationPlayer entity to avoid descendant iteration
            // every frame in `player_animation`.
            commands.insert_resource(PlayerAnimPlayer(entity));

            info!(
                "player: animation graph attached to entity {:?}, playing idle",
                entity
            );
            break; // у игрока ровно один AnimationPlayer
        }
    }
}

/// Движение игрока: WASD относительно камеры.
fn player_movement(
    keys: Res<ButtonInput<KeyCode>>,
    time: Res<Time>,
    state: Res<State<GameState>>,
    mut player_q: Query<(&mut Transform, &mut PlayerMovement), With<Player>>,
    camera_q: Query<&Transform, (With<Camera3d>, Without<Player>)>,
) {
    if *state.get() != GameState::Playing {
        return;
    }

    let Ok((mut transform, mut movement)) = player_q.single_mut() else {
        return;
    };

    // Направление движения от WASD.
    let mut dir = Vec2::ZERO;
    if keys.pressed(KeyCode::KeyW) || keys.pressed(KeyCode::ArrowUp) {
        dir.y -= 1.0;
    }
    if keys.pressed(KeyCode::KeyS) || keys.pressed(KeyCode::ArrowDown) {
        dir.y += 1.0;
    }
    if keys.pressed(KeyCode::KeyA) || keys.pressed(KeyCode::ArrowLeft) {
        dir.x -= 1.0;
    }
    if keys.pressed(KeyCode::KeyD) || keys.pressed(KeyCode::ArrowRight) {
        dir.x += 1.0;
    }

    let running = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
    let base_speed = if running { 6.0 } else { 2.5 }; // м/с: jog / walk

    if dir != Vec2::ZERO {
        dir = dir.normalize();
        // Направление относительно камеры (проекция на землю).
        if let Ok(cam_tf) = camera_q.single() {
            let cam_forward = cam_tf.forward();
            let fwd = Vec3::new(cam_forward.x, 0.0, cam_forward.z).normalize_or_zero();
            let right = fwd.cross(Vec3::Y).normalize_or_zero();
            let move_dir = (fwd * -dir.y + right * dir.x).normalize_or_zero();

            transform.translation += move_dir * base_speed * time.delta_secs();
            movement.speed = base_speed;

            // Поворот модели по направлению движения.
            if move_dir.length_squared() > 0.001 {
                let yaw = move_dir.x.atan2(move_dir.z);
                transform.rotation = Quat::from_rotation_y(yaw);
            }
        }
    } else {
        movement.speed = 0.0;
    }

    // Ограничение вbounds острова.
    transform.translation.x = transform.translation.x.clamp(-430.0, 430.0);
    transform.translation.z = transform.translation.z.clamp(-400.0, 440.0);
    // Держим на уровне земли (плато города y=0).
    transform.translation.y = 0.0;
}

/// Переключение анимаций: idle / walk / jog в зависимости от скорости.
/// Uses the cached AnimationPlayer entity (PlayerAnimPlayer resource) to avoid
/// iterating descendants every frame.
fn player_animation(
    player_q: Query<&PlayerMovement, With<Player>>,
    anim_player: Option<Res<PlayerAnimPlayer>>,
    mut anim_q: Query<(&mut AnimationPlayer, &mut AnimationTransitions)>,
    animations: Option<Res<PlayerAnimations>>,
) {
    let (Some(animations), Some(anim_player)) = (animations, anim_player) else {
        return;
    };
    let Ok(movement) = player_q.single() else {
        return;
    };
    let Ok((mut player, mut transitions)) = anim_q.get_mut(anim_player.0) else {
        return;
    };

    let target = if movement.speed < 0.1 {
        animations.idle
    } else if movement.speed < 4.0 {
        animations.walk
    } else {
        animations.jog
    };

    // Переключаем только если отличается от текущей.
    let current = player.playing_animations().next().map(|(idx, _)| *idx);
    if current != Some(target) {
        transitions
            .play(&mut player, target, Duration::from_millis(200))
            .repeat();
    }
}
