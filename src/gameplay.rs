//! Interaction skeleton: `Interactable` component + «Press E» HUD hint.
//!
//! Задел под будущие RPG/Action/Simulator/Sims-механики:
//! двери, NPC, предметы, скамейки, интерактивные объекты.
//!
//! Реализация:
//! - `Interactable` component: радиус + статический текст подсказки.
//! - Система `find_interaction_target`: находит ближайший Interactable к игроку
//!   в радиусе (с throttle — не каждый кадр).
//! - HUD «Press E»: единая UI-сущность, обновляется только при смене цели
//!   (без перкадровых аллокаций строк).
//! - Нажатие `E`: посылает `InteractionEvent` (MessageWriter).
//!
//! Демо: интерактивные скамейки на центральной площади и набережной.

use bevy::prelude::*;

use crate::player::Player;

/// Компонент интерактивного объекта.
#[derive(Component, Debug, Clone)]
pub struct Interactable {
    /// Радиус взаимодействия в метрах.
    pub radius: f32,
    /// Статический текст подсказки (без аллокаций в hot loop).
    pub prompt: &'static str,
}

impl Interactable {
    pub fn new(radius: f32, prompt: &'static str) -> Self {
        Self { radius, prompt }
    }
}

/// Текущая цель взаимодействия (ближайший Interactable в радиусе).
#[derive(Resource, Debug, Default)]
pub struct InteractionTarget {
    pub entity: Option<Entity>,
    pub prompt: Option<&'static str>,
}

/// Событие взаимодействия (при нажатии E).
/// Пока никто не читает это событие — это задел для будущих механик.
#[allow(dead_code)]
#[derive(Message, Debug, Clone)]
pub struct InteractionEvent {
    pub target: Entity,
    pub prompt: &'static str,
}

/// Маркер HUD текста подсказки.
#[derive(Component)]
pub struct InteractionHintText;

pub struct GameplayPlugin;

impl Plugin for GameplayPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<InteractionTarget>()
            .add_message::<InteractionEvent>()
            .add_systems(
                Startup,
                setup_demo_interactables.in_set(crate::config::SetupSet::Props),
            )
            .add_systems(
                Update,
                (
                    find_interaction_target,
                    update_interaction_hud,
                    handle_interaction_key,
                )
                    .chain(),
            );
    }
}

/// Демо: спавним интерактивные скамейки в ключевых зонах.
/// (Процедурные скамейки в merged mesh остаются как декорации.)
fn setup_demo_interactables(mut commands: Commands) {
    use crate::island::{CITY_SCALE, CITY_X, CITY_Z};

    fn plan_to_world(px: f32, pz: f32) -> Vec3 {
        Vec3::new(CITY_X + CITY_SCALE * px, 0.0, CITY_Z + CITY_SCALE * pz)
    }

    // Central plaza benches (plan coords around (0, -100)).
    let plaza = plan_to_world(0.0, -100.0);
    for i in 0..2 {
        let angle = i as f32 * std::f32::consts::PI;
        let pos = plaza + Vec3::new(angle.cos() * 6.0, 0.0, angle.sin() * 6.0);
        commands.spawn((
            Name::new(format!("DemoBench_Plaza_{}", i)),
            Interactable::new(2.0, "Press E"),
            Transform::from_translation(pos),
            // Визуал: простая коробка как заглушка скамейки.
            // (Настоящие скамейки — в merged mesh, это демо-маркеры.)
        ));
    }

    // Waterfront benches near the pond (plan coords around (-33, -189.5)).
    let pond = plan_to_world(-33.0, -189.5);
    for i in 0..2 {
        let angle = i as f32 * std::f32::consts::PI + 0.5;
        let pos = pond + Vec3::new(angle.cos() * 5.0, 0.0, angle.sin() * 5.0);
        commands.spawn((
            Name::new(format!("DemoBench_Pond_{}", i)),
            Interactable::new(2.0, "Press E"),
            Transform::from_translation(pos),
        ));
    }

    info!("gameplay: spawned 4 demo interactable benches");
}

/// Throttle: обновляем цель не каждый кадр, а раз в N секунд.
const TARGET_UPDATE_INTERVAL: f32 = 0.2;

/// Система поиска ближайшего Interactable к игроку.
fn find_interaction_target(
    time: Res<Time>,
    player_q: Query<&Transform, (With<Player>, Without<Interactable>)>,
    interactable_q: Query<(Entity, &Transform, &Interactable), Without<Player>>,
    mut target: ResMut<InteractionTarget>,
    mut last_update: Local<f32>,
) {
    // Throttle: обновляем цель раз в TARGET_UPDATE_INTERVAL секунд.
    *last_update += time.delta_secs();
    if *last_update < TARGET_UPDATE_INTERVAL {
        return;
    }
    *last_update = 0.0;

    let Ok(player_tf) = player_q.single() else {
        target.entity = None;
        target.prompt = None;
        return;
    };
    let player_pos = player_tf.translation;

    let mut best: Option<(Entity, f32, &'static str)> = None;
    for (entity, tf, inter) in interactable_q.iter() {
        let dist = tf.translation.distance(player_pos);
        if dist <= inter.radius && best.map(|(_, d, _)| dist < d).unwrap_or(true) {
            best = Some((entity, dist, inter.prompt));
        }
    }

    match best {
        Some((entity, _dist, prompt)) => {
            if target.entity != Some(entity) {
                target.entity = Some(entity);
                target.prompt = Some(prompt);
            }
        }
        None => {
            target.entity = None;
            target.prompt = None;
        }
    }
}

/// Обновляет HUD подсказку «Press E» при смене цели.
/// Без перкадровых аллокаций: текст статический, меняем только видимость.
fn update_interaction_hud(
    target: Res<InteractionTarget>,
    mut hint_q: Query<(&mut Text, &mut Visibility), With<InteractionHintText>>,
) {
    let Ok((mut text, mut visibility)) = hint_q.single_mut() else {
        return;
    };

    match target.prompt {
        Some(prompt) => {
            // Обновляем текст только если изменился (без лишних аллокаций).
            if text.0.as_str() != prompt {
                text.0.clear();
                text.0.push_str(prompt);
            }
            if *visibility != Visibility::Visible {
                *visibility = Visibility::Visible;
            }
        }
        None => {
            if *visibility != Visibility::Hidden {
                *visibility = Visibility::Hidden;
            }
        }
    }
}

/// Обработка нажатия E: посылает InteractionEvent.
fn handle_interaction_key(
    keys: Res<ButtonInput<KeyCode>>,
    target: Res<InteractionTarget>,
    mut events: MessageWriter<InteractionEvent>,
) {
    if !keys.just_pressed(KeyCode::KeyE) {
        return;
    }
    if let Some(entity) = target.entity
        && let Some(prompt) = target.prompt
    {
        events.write(InteractionEvent {
            target: entity,
            prompt,
        });
        info!("gameplay: interaction event for {:?} ({})", entity, prompt);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_interactable_new() {
        let i = Interactable::new(2.0, "Press E");
        assert!((i.radius - 2.0).abs() < 1e-6);
        assert_eq!(i.prompt, "Press E");
    }

    #[test]
    fn test_interaction_target_default() {
        let t = InteractionTarget::default();
        assert!(t.entity.is_none());
        assert!(t.prompt.is_none());
    }

    #[test]
    fn test_interaction_event() {
        // Event creation should not panic.
        let entity = Entity::PLACEHOLDER;
        let ev = InteractionEvent {
            target: entity,
            prompt: "Press E",
        };
        assert_eq!(ev.target, entity);
        assert_eq!(ev.prompt, "Press E");
    }
}
