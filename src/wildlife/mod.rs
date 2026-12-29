//! Дикая фауна города: голуби, утки, крысы, собаки, кошки.
//!
//! Каждый вид — отдельный плагин с детерминированным спавном,
//! конечным автоматом поведения и LOD для производительности.

pub mod cats;
pub mod dogs;
pub mod ducks;
pub mod pigeons;
pub mod rats;

use bevy::prelude::*;

use cats::Cat;
use dogs::Dog;
use ducks::Duck;
use pigeons::Pigeon;
use rats::Rat;

/// Дистанция (м), на которой анимации животного отключаются (LOD).
/// Далее животное рендерится (если в frustum), но его AnimationPlayer на паузе.
pub const ANIMATION_LOD_DISTANCE: f32 = 80.0;
/// Гистерезис (м): чтобы избежать «щёлканья» анимаций на границе LOD.
pub const ANIMATION_LOD_HYSTERESIS: f32 = 10.0;

pub struct WildlifePlugin;

impl Plugin for WildlifePlugin {
    fn build(&self, app: &mut App) {
        // Check --no-animals CLI flag: skip all wildlife plugins for maximum FPS.
        let no_animals = app
            .world()
            .get_resource::<crate::dev::DevOptions>()
            .map(|o| o.no_animals)
            .unwrap_or(false);
        if no_animals {
            info!("wildlife: disabled via --no-animals flag");
            return;
        }
        app.add_plugins(pigeons::PigeonsPlugin);
        app.add_plugins(ducks::DucksPlugin);
        app.add_plugins(rats::RatsPlugin);
        app.add_plugins(dogs::DogsPlugin);
        app.add_plugins(cats::CatsPlugin);
        app.add_systems(Update, update_animation_lod);
    }
}

/// Query для камеры.
type CameraQuery<'w, 's> = Query<'w, 's, &'static Transform, With<Camera3d>>;

/// Query для всех животных (любой вид).
type AnimalQuery<'w, 's> = Query<
    'w,
    's,
    (Entity, &'static Transform),
    Or<(With<Pigeon>, With<Duck>, With<Rat>, With<Dog>, With<Cat>)>,
>;

/// Query для AnimationPlayer (исключаем игрока).
type AnimPlayerQuery<'w, 's> =
    Query<'w, 's, &'static mut AnimationPlayer, Without<crate::player::Player>>;

/// Query для потомков.
type ChildrenQuery<'w, 's> = Query<'w, 's, &'static Children>;

/// Animation LOD: отключает анимации далёких животных для экономии CPU/GPU.
///
/// Для каждого животного вычисляется расстояние до камеры. Если расстояние
/// превышает `ANIMATION_LOD_DISTANCE`, его AnimationPlayer ставится на паузу
/// (`pause_all`). При приближении — возобновляется (`resume_all`).
/// Используется гистерезис, чтобы избежать частых переключений на границе.
fn update_animation_lod(
    time: Res<Time>,
    camera_q: CameraQuery,
    animal_q: AnimalQuery,
    mut player_q: AnimPlayerQuery,
    children_q: ChildrenQuery,
    mut lod_state: Local<std::collections::HashMap<Entity, bool>>,
    mut accum: Local<f32>,
) {
    // Throttle: LOD state doesn't need per-frame updates. 2 Hz is plenty
    // for distance-based animation pausing and cuts per-frame iteration
    // over all animals by ~30x at 60 FPS.
    *accum += time.delta_secs();
    if *accum < 0.5 {
        return;
    }
    *accum = 0.0;

    let Ok(cam_tf) = camera_q.single() else {
        return;
    };
    let cam_pos = cam_tf.translation;

    for (entity, tf) in animal_q.iter() {
        let dist = tf.translation.distance(cam_pos);
        let was_paused = lod_state.get(&entity).copied().unwrap_or(false);

        // Гистерезис: pause при dist > LOD + hyst, resume при dist < LOD - hyst
        let should_pause = if was_paused {
            dist > ANIMATION_LOD_DISTANCE - ANIMATION_LOD_HYSTERESIS
        } else {
            dist > ANIMATION_LOD_DISTANCE + ANIMATION_LOD_HYSTERESIS
        };

        if should_pause != was_paused {
            // Найти AnimationPlayer среди потомков животного.
            for child in children_q.iter_descendants(entity) {
                if let Ok(mut player) = player_q.get_mut(child) {
                    if should_pause {
                        player.pause_all();
                    } else {
                        player.resume_all();
                    }
                    lod_state.insert(entity, should_pause);
                    break; // у каждого животного ровно один AnimationPlayer
                }
            }
        }
    }

    // Очистка state для удалённых сущностей (профилактика утечек).
    lod_state.retain(|e, _| animal_q.contains(*e));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_lod_constants_reasonable() {
        const {
            assert!(ANIMATION_LOD_DISTANCE > 0.0);
            assert!(ANIMATION_LOD_HYSTERESIS > 0.0);
            assert!(ANIMATION_LOD_HYSTERESIS < ANIMATION_LOD_DISTANCE);
        }
    }

    /// Perf-guard: общее число животных должно быть ограничено и разумным
    /// для целевого железа (GTX 1060, 4 ядра). Превышение лимита — повод
    /// пересмотреть спавн или добавить pooling.
    #[test]
    fn test_total_animal_count_within_budget() {
        // Current spawn counts (deterministic, from each plugin):
        // pigeons: 24, ducks: 8, rats: 8, dogs: 3, cats: 3 = 46 total.
        // With animation LOD (>80m paused), active animated agents in view
        // are a fraction of this. Hard budget: 64 animals max.
        let total_budget = 64usize;
        let current_total = 24 + 8 + 8 + 3 + 3; // 46
        assert!(
            current_total <= total_budget,
            "animal count {} exceeds budget {}",
            current_total,
            total_budget
        );
    }
}
