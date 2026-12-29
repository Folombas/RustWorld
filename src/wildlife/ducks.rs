//! Утки на пруду Усадьбы Мэра.
//!
//! Модель: `assets/models/duck.glb` (Gobkit Free Animal Pack, CC0).
//! Rigged model с анимациями: idle, walk, attack, dead.
//! Исходный размер ~467 units → масштаб 0.001 даёт утку ~0.47 м.
//!
//! Поведение:
//! - Утки плавают на воде пруда (Swim/Idle FSM), выхода на берег нет
//!   (пруд огорожен перилами).
//! - Проигрывается анимация `idle`, поверх неё процедурное покачивание
//!   на воде (синусоида по Y).
//! - Детерминированный спавн (seed=42), 8 уток внутри радиуса воды.
//! - Синхронизация с уровнем воды пруда (world_y = CITY_SCALE * 0.35).

use std::f32::consts::TAU;
use std::time::Duration;

use bevy::gltf::Gltf;
use bevy::prelude::*;

use crate::config::SetupSet;
use crate::island::{CITY_SCALE, CITY_X, CITY_Z};

// ---------------------------------------------------------------------------
// Координаты пруда (из plan/layout.rs, phase_manor_garden)
// ---------------------------------------------------------------------------

/// Центр пруда в плановых координатах.
const POND_PLAN_X: f32 = -33.0;
const POND_PLAN_Z: f32 = -189.5;
/// Радиус пруда в плановых координатах.
const POND_PLAN_RADIUS: f32 = 4.5;
/// Уровень воды в плановых координатах.
const POND_PLAN_WATER_Y: f32 = 0.35;

/// Центр пруда в мировых координатах (уровень воды по Y).
fn pond_center_world() -> Vec3 {
    Vec3::new(
        CITY_X + CITY_SCALE * POND_PLAN_X,
        CITY_SCALE * POND_PLAN_WATER_Y,
        CITY_Z + CITY_SCALE * POND_PLAN_Z,
    )
}

/// Радиус водной поверхности в мировых координатах.
/// (-0.15 как в city/props.rs при спавне водной поверхности).
fn pond_water_radius_world() -> f32 {
    (POND_PLAN_RADIUS - 0.15) * CITY_SCALE
}

// ---------------------------------------------------------------------------
// Константы уток
// ---------------------------------------------------------------------------

/// Число уток на пруду.
const DUCK_COUNT: usize = 8;
/// Масштаб модели: исходник ~467 units, утка ~0.47 м.
const DUCK_SCALE: f32 = 0.001;
/// Подъём модели над уровнем воды (origin в низу тела).
const DUCK_Y_OFFSET: f32 = 0.08;
/// Скорость плавания (м/с) — утки медленные.
const SWIM_SPEED: f32 = 0.25;
/// Амплитуда покачивания на воде (м).
const BOB_AMPLITUDE: f32 = 0.012;
/// Частота покачивания (рад/с).
const BOB_FREQUENCY: f32 = 1.8;
/// Минимальный отступ от края воды при спавне/цели (м).
const EDGE_MARGIN: f32 = 0.4;
/// Минимальная пауза между переключениями цели (сек).
const IDLE_MIN_TIME: f32 = 2.0;
/// Максимальная пауза между переключениями цели (сек).
const IDLE_MAX_TIME: f32 = 6.0;

pub struct DucksPlugin;

impl Plugin for DucksPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup_ducks.in_set(SetupSet::Environment))
            .add_systems(
                Update,
                (
                    spawn_ducks_when_ready.run_if(not(resource_exists::<DucksSpawned>)),
                    setup_duck_animations.run_if(not(resource_exists::<DucksAnimationsSetup>)),
                    duck_behavior,
                ),
            );
    }
}

/// Маркер утки.
#[derive(Component)]
pub struct Duck;

/// Состояние утки.
#[derive(Component, Clone, Copy, PartialEq, Debug)]
enum DuckState {
    /// Плавает на месте, покачивается.
    Idle,
    /// Плывёт к цели внутри пруда.
    Swim,
}

/// Данные утки.
#[derive(Component)]
struct DuckData {
    state: DuckState,
    /// Целевая точка на воде.
    target: Vec3,
    /// Случайная фаза для покачивания.
    phase: f32,
    /// Таймер до следующего решения ( Idle → выбрать новую цель ).
    timer: f32,
}

/// Загружаемый GLTF утки.
#[derive(Resource)]
struct DuckGltf(Handle<Gltf>);

/// Граф анимаций утки (idle clip) и handle.
#[derive(Resource)]
struct DuckAnimations {
    idle: AnimationNodeIndex,
    graph_handle: Handle<AnimationGraph>,
}

/// Маркер того, что утки уже заспавнены.
#[derive(Resource)]
struct DucksSpawned;

/// Маркер того, что анимации уток уже настроены.
#[derive(Resource)]
struct DucksAnimationsSetup;

fn setup_ducks(mut commands: Commands, asset_server: Res<AssetServer>) {
    commands.insert_resource(DuckGltf(asset_server.load("models/duck.glb")));
    info!("ducks: loading duck.glb");
}

/// Детерминированный ГПСЧ для расстановки (тот же, что у голубей).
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

/// Случайная точка внутри круга (равномерно по площади).
fn random_point_in_circle(rng: &mut SimpleRng, center: Vec3, radius: f32) -> Vec3 {
    let r = radius * rng.next().sqrt();
    let theta = rng.range(0.0, TAU);
    Vec3::new(
        center.x + r * theta.cos(),
        center.y,
        center.z + r * theta.sin(),
    )
}

fn spawn_ducks_when_ready(
    mut commands: Commands,
    gltf_handle: Res<DuckGltf>,
    asset_server: Res<AssetServer>,
    gltfs: Res<Assets<Gltf>>,
    mut graphs: ResMut<Assets<AnimationGraph>>,
) {
    if !asset_server.is_loaded_with_dependencies(&gltf_handle.0) {
        return;
    }

    let gltf = gltfs.get(&gltf_handle.0).expect("loaded gltf should exist");

    // Ищем анимацию idle.
    let idle_clip = gltf.named_animations.get("idle").cloned();
    let (graph, node_indices) = match idle_clip {
        Some(clip) => {
            let (graph, indices) = AnimationGraph::from_clips(vec![clip]);
            (graph, indices)
        }
        None => {
            error!(
                "ducks: missing 'idle' animation in duck.glb; found: {:?}",
                gltf.named_animations.keys().collect::<Vec<_>>()
            );
            return;
        }
    };
    let graph_handle = graphs.add(graph);

    commands.insert_resource(DuckAnimations {
        idle: node_indices[0],
        graph_handle,
    });

    let scene = gltf
        .default_scene
        .clone()
        .expect("duck.glb should have a default scene");

    let center = pond_center_world();
    let swim_radius = pond_water_radius_world() - EDGE_MARGIN;

    let mut rng = SimpleRng(42); // fixed seed для детерминизма

    for i in 0..DUCK_COUNT {
        let pos = random_point_in_circle(&mut rng, center, swim_radius);
        let target = random_point_in_circle(&mut rng, center, swim_radius);

        commands.spawn((
            Name::new(format!("Duck_{}", i)),
            Duck,
            DuckData {
                state: DuckState::Idle,
                target,
                phase: rng.range(0.0, TAU),
                timer: rng.range(IDLE_MIN_TIME, IDLE_MAX_TIME),
            },
            WorldAssetRoot(scene.clone()),
            Transform {
                translation: Vec3::new(pos.x, center.y + DUCK_Y_OFFSET, pos.z),
                rotation: Quat::from_rotation_y(rng.range(0.0, TAU)),
                scale: Vec3::splat(DUCK_SCALE),
            },
        ));
    }

    commands.insert_resource(DucksSpawned);
    info!(
        "ducks: spawned {} ducks on pond at {:?} (water radius {:.2}m)",
        DUCK_COUNT,
        center,
        pond_water_radius_world()
    );
}

/// Прицепляем graph анимаций к AnimationPlayer каждой утки.
/// Запускаем каждый кадр: как только сцена инстансировалась и появился
/// AnimationPlayer без графа — прикрепляем и запускаем idle.
fn setup_duck_animations(
    mut commands: Commands,
    animations: Option<Res<DuckAnimations>>,
    duck_q: Query<Entity, With<Duck>>,
    mut player_q: Query<(Entity, &mut AnimationPlayer), Without<AnimationGraphHandle>>,
    children_q: Query<&Children>,
) {
    let Some(animations) = animations else {
        return;
    };

    for duck_entity in duck_q.iter() {
        for child in children_q.iter_descendants(duck_entity) {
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

            info!("ducks: animation graph attached to duck {:?}", duck_entity);
            break; // у каждой утки ровно один AnimationPlayer
        }
    }
    // All ducks processed — mark as done so this system stops running every frame.
    commands.insert_resource(DucksAnimationsSetup);
}

/// Query для уток (без игрока — избегаем B0001).
type DuckQuery<'w, 's> = Query<
    'w,
    's,
    (&'static mut Transform, &'static mut DuckData),
    (With<Duck>, Without<crate::player::Player>),
>;

/// Поведение уток: Idle/Swim на воде + покачивание.
fn duck_behavior(time: Res<Time>, mut duck_q: DuckQuery) {
    let dt = time.delta_secs();
    let center = pond_center_world();
    let swim_radius = pond_water_radius_world() - EDGE_MARGIN;

    for (mut transform, mut data) in duck_q.iter_mut() {
        // --- Покачивание на воде (синусоида по Y) ---
        let bob = (time.elapsed_secs() * BOB_FREQUENCY + data.phase).sin() * BOB_AMPLITUDE;
        let base_y = center.y + DUCK_Y_OFFSET + bob;

        match data.state {
            DuckState::Idle => {
                data.timer -= dt;
                if data.timer <= 0.0 {
                    // Выбираем новую цель внутри пруда
                    let mut rng = SimpleRng((data.phase * 1000.0) as u64 ^ 0x9E3779B9);
                    data.target = random_point_in_circle(&mut rng, center, swim_radius);
                    data.state = DuckState::Swim;
                }
                // Поворот медленно дрейфует ( лёгкое покачивание )
                let drift = (time.elapsed_secs() * 0.3 + data.phase).sin() * 0.1;
                transform.rotation = Quat::from_rotation_y(data.phase + drift);
            }
            DuckState::Swim => {
                let pos = transform.translation;
                let to_target = Vec3::new(data.target.x - pos.x, 0.0, data.target.z - pos.z);
                let dist = to_target.length();

                if dist < 0.15 {
                    // Достигли цели — переходим в Idle
                    data.state = DuckState::Idle;
                    data.timer =
                        IDLE_MIN_TIME + data.phase.fract() * (IDLE_MAX_TIME - IDLE_MIN_TIME);
                } else {
                    let dir = to_target / dist;
                    let step = SWIM_SPEED * dt;
                    let new_x = pos.x + dir.x * step;
                    let new_z = pos.z + dir.z * step;

                    // Держим внутри радиуса пруда
                    let offset = Vec2::new(new_x - center.x, new_z - center.z);
                    let offset_len = offset.length();
                    let (clamped_x, clamped_z) = if offset_len > swim_radius {
                        let scale = swim_radius / offset_len;
                        (center.x + offset.x * scale, center.z + offset.y * scale)
                    } else {
                        (new_x, new_z)
                    };

                    transform.translation = Vec3::new(clamped_x, base_y, clamped_z);

                    // Поворот по направлению движения
                    if dir.length_squared() > 0.001 {
                        let yaw = dir.x.atan2(dir.z);
                        transform.rotation = Quat::from_rotation_y(yaw);
                    }
                }
            }
        }

        // Обновляем Y с покачиванием (вне match, чтобы работало в обоих состояниях)
        if data.state == DuckState::Idle {
            transform.translation.y = base_y;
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
    fn test_duck_scale_reasonable() {
        // Утка ~0.47м в наибольшем измерении (исходник ~467 units)
        const _: () = assert!(DUCK_SCALE * 467.0 < 0.6, "duck too large");
        const _: () = assert!(DUCK_SCALE * 467.0 > 0.3, "duck too small");
    }

    #[test]
    fn test_duck_count() {
        assert_eq!(DUCK_COUNT, 8);
    }

    #[test]
    fn test_pond_world_coordinates() {
        let center = pond_center_world();
        // Центр пруда в мире: x ≈ 167.56, z ≈ -48.86, y ≈ 0.238
        assert!(
            (center.x - 167.56).abs() < 0.1,
            "pond center x wrong: {}",
            center.x
        );
        assert!(
            (center.z - (-48.86)).abs() < 0.1,
            "pond center z wrong: {}",
            center.z
        );
        assert!(
            (center.y - 0.238).abs() < 0.01,
            "water y wrong: {}",
            center.y
        );
    }

    #[test]
    fn test_pond_radius_positive() {
        let r = pond_water_radius_world();
        assert!(r > 2.0 && r < 4.0, "water radius out of range: {}", r);
    }

    #[test]
    fn test_random_point_in_circle_within_radius() {
        let mut rng = SimpleRng(123);
        let center = Vec3::new(0.0, 0.0, 0.0);
        let radius = 2.0;
        for _ in 0..100 {
            let p = random_point_in_circle(&mut rng, center, radius);
            let dist = (p - center).length();
            assert!(dist <= radius + 1e-4, "point outside circle: dist={}", dist);
        }
    }
}
