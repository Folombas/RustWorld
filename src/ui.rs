//! HUD (`GameState::Playing`): clock, time-of-day phase, speed and control hints.
//!
//! The HUD is plain Bevy UI (no external UI framework) with the bundled
//! DejaVu Sans fonts for Cyrillic support. Press `H` to hide/show it and `Esc`
//! to return to the main menu. While in `GameState::Menu` the HUD is hidden
//! automatically.

use bevy::prelude::*;
use bevy::text::FontSize;

use crate::config::{HOURS_PER_SECOND_DEFAULT, SetupSet};
use crate::env::lighting::DayCycle;
use crate::state::GameState;

#[derive(Component)]
struct HudRoot;

#[derive(Component)]
struct ClockText;

#[derive(Component)]
struct PhaseText;

#[derive(Component)]
struct SpeedText;

#[derive(Component)]
struct FpsText;

/// User preference: the `H` key toggles it, `--hide-hud` sets it at startup.
/// Actual visibility is derived from this preference and the current state.
#[derive(Resource, Default)]
pub struct HudPrefs {
    pub hidden: bool,
}

pub struct UiPlugin;

impl Plugin for UiPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<HudPrefs>()
            .add_systems(Startup, setup_hud.in_set(SetupSet::Hud))
            .add_systems(Update, sync_hud_visibility)
            .add_systems(
                Update,
                (hotkeys, update_hud).run_if(in_state(GameState::Playing)),
            );
    }
}

const PANEL_BG: Color = Color::srgba(0.035, 0.055, 0.09, 0.62);
const TEXT_MAIN: Color = Color::srgb(0.98, 0.95, 0.88);
const TEXT_SOFT: Color = Color::srgb(0.82, 0.86, 0.92);
const TEXT_ACCENT: Color = Color::srgb(0.98, 0.82, 0.52);

type ClockQuery<'w, 's> =
    Query<'w, 's, &'static mut Text, (With<ClockText>, Without<PhaseText>, Without<SpeedText>)>;
type PhaseQuery<'w, 's> =
    Query<'w, 's, &'static mut Text, (With<PhaseText>, Without<ClockText>, Without<SpeedText>)>;
type SpeedQuery<'w, 's> =
    Query<'w, 's, &'static mut Text, (With<SpeedText>, Without<ClockText>, Without<PhaseText>)>;
type FpsQuery<'w, 's> = Query<
    'w,
    's,
    &'static mut Text,
    (
        With<FpsText>,
        Without<ClockText>,
        Without<PhaseText>,
        Without<SpeedText>,
    ),
>;

fn setup_hud(mut commands: Commands, assets: Res<AssetServer>) {
    let font_regular = assets.load("fonts/DejaVuSans.ttf");
    let font_bold = assets.load("fonts/DejaVuSans-Bold.ttf");
    // Visibility is driven every frame by `sync_hud_visibility`; start hidden
    // so nothing flashes during the first startup frame.
    let vis = Visibility::Hidden;

    // ---- Top-left: clock panel -------------------------------------------------
    commands
        .spawn((
            Name::new("ClockPanel"),
            HudRoot,
            vis,
            Node {
                position_type: PositionType::Absolute,
                left: px(22.0),
                top: px(20.0),
                padding: UiRect::axes(px(20.0), px(12.0)),
                flex_direction: FlexDirection::Column,
                row_gap: px(2.0),
                border_radius: BorderRadius::all(px(16.0)),
                ..default()
            },
            BackgroundColor(PANEL_BG),
        ))
        .with_children(|p| {
            p.spawn((
                ClockText,
                Text::new("12:00"),
                TextFont {
                    font: font_bold.clone().into(),
                    font_size: FontSize::Px(42.0),
                    ..default()
                },
                TextColor(TEXT_MAIN),
                TextShadow::default(),
            ));
            p.spawn((
                PhaseText,
                Text::new("День"),
                TextFont {
                    font: font_regular.clone().into(),
                    font_size: FontSize::Px(18.0),
                    ..default()
                },
                TextColor(TEXT_ACCENT),
                TextShadow::default(),
            ));
            p.spawn((
                SpeedText,
                Text::new("Скорость ×1.0"),
                TextFont {
                    font: font_regular.clone().into(),
                    font_size: FontSize::Px(13.0),
                    ..default()
                },
                TextColor(TEXT_SOFT),
                TextShadow::default(),
            ));
        });

    // ---- Bottom-left: control hints --------------------------------------------
    commands.spawn((
        Name::new("HintsPanel"),
        HudRoot,
        vis,
        Node {
            position_type: PositionType::Absolute,
            left: px(22.0),
            bottom: px(20.0),
            padding: UiRect::axes(px(16.0), px(10.0)),
            border_radius: BorderRadius::all(px(12.0)),
            ..default()
        },
        BackgroundColor(Color::srgba(0.035, 0.055, 0.09, 0.5)),
        Text::new(
            "ПКМ + мышь — обзор   •   WASD — движение   •   Q/E — поворот   •   колесо — приближение\n\
             Пробел — автооблёт   •   T / Y — +1 / −1 час   •   [ ] — скорость   •   P — пауза   •   H — скрыть интерфейс   •   R — сброс   •   Esc — меню",
        ),
        TextFont {
            font: font_regular.clone().into(),
            font_size: FontSize::Px(14.0),
            ..default()
        },
        TextColor(TEXT_SOFT),
        TextShadow::default(),
    ));

    // ---- Top-right: FPS -----------------------------------------------------------
    commands.spawn((
        Name::new("FpsPanel"),
        HudRoot,
        vis,
        Node {
            position_type: PositionType::Absolute,
            right: px(22.0),
            top: px(20.0),
            padding: UiRect::axes(px(12.0), px(6.0)),
            border_radius: BorderRadius::all(px(10.0)),
            ..default()
        },
        BackgroundColor(PANEL_BG),
        Text::new("FPS —"),
        TextFont {
            font: font_regular.into(),
            font_size: FontSize::Px(14.0),
            ..default()
        },
        TextColor(TEXT_SOFT),
        TextShadow::default(),
        FpsText,
    ));

    // ---- Bottom-center: interaction hint «Press E» ------------------------------
    // Hidden by default; shown by gameplay::update_interaction_hud when a
    // nearby Interactable is in range. Static text — no per-frame allocations.
    commands.spawn((
        Name::new("InteractionHint"),
        HudRoot,
        Visibility::Hidden,
        crate::gameplay::InteractionHintText,
        Node {
            position_type: PositionType::Absolute,
            bottom: px(120.0),
            left: px(50.0),
            right: px(50.0),
            justify_content: JustifyContent::Center,
            ..default()
        },
        BackgroundColor(PANEL_BG),
        Text::new("Press E"),
        TextFont {
            font: font_bold.clone().into(),
            font_size: FontSize::Px(24.0),
            ..default()
        },
        TextColor(TEXT_ACCENT),
        TextShadow::default(),
    ));
}

/// Show the HUD only in `GameState::Playing` and when not hidden by the user.
fn sync_hud_visibility(
    state: Res<State<GameState>>,
    prefs: Res<HudPrefs>,
    mut hud_q: Query<&mut Visibility, With<HudRoot>>,
) {
    let want = if *state.get() == GameState::Playing && !prefs.hidden {
        Visibility::Visible
    } else {
        Visibility::Hidden
    };
    for mut vis in &mut hud_q {
        if *vis != want {
            *vis = want;
        }
    }
}

fn hotkeys(
    keys: Res<ButtonInput<KeyCode>>,
    mut cycle: ResMut<DayCycle>,
    mut prefs: ResMut<HudPrefs>,
    mut next: ResMut<NextState<GameState>>,
) {
    if keys.just_pressed(KeyCode::Escape) {
        next.set(GameState::Menu);
    }
    if keys.just_pressed(KeyCode::KeyH) {
        prefs.hidden = !prefs.hidden;
    }
    if keys.just_pressed(KeyCode::KeyT) {
        cycle.hour = (cycle.hour + 1.0).rem_euclid(24.0);
    }
    if keys.just_pressed(KeyCode::KeyY) {
        cycle.hour = (cycle.hour - 1.0).rem_euclid(24.0);
    }
    if keys.just_pressed(KeyCode::KeyP) {
        cycle.paused = !cycle.paused;
    }
    if keys.just_pressed(KeyCode::BracketLeft) {
        cycle.speed = (cycle.speed * 0.5).max(0.002);
    }
    if keys.just_pressed(KeyCode::BracketRight) {
        cycle.speed = (cycle.speed * 2.0).min(4.0);
    }
}

/// Last displayed HUD values, to avoid per-frame string allocations.
#[derive(Default)]
struct HudLast {
    clock_h: i32,
    clock_m: i32,
    phase: &'static str,
    speed_mult: f32,
    paused: bool,
}

#[allow(clippy::too_many_arguments)]
fn update_hud(
    time: Res<Time>,
    cycle: Res<DayCycle>,
    mut clock_q: ClockQuery,
    mut phase_q: PhaseQuery,
    mut speed_q: SpeedQuery,
    mut fps_q: FpsQuery,
    mut acc: Local<(f32, u32)>,
    mut last: Local<HudLast>,
) {
    let hour = cycle.hour;
    let h = hour.floor() as i32 % 24;
    let m = ((hour - hour.floor()) * 60.0) as i32 % 60;

    // Update text only when the displayed value actually changes.
    // Avoids per-frame string allocations (format!/to_string).
    if (h, m) != (last.clock_h, last.clock_m) {
        if let Ok(mut t) = clock_q.single_mut() {
            t.0 = format!("{h:02}:{m:02}");
        }
        last.clock_h = h;
        last.clock_m = m;
    }

    let phase = phase_name(hour);
    if phase != last.phase {
        if let Ok(mut t) = phase_q.single_mut() {
            t.0 = phase.to_string();
        }
        last.phase = phase;
    }

    let mult = cycle.speed / HOURS_PER_SECOND_DEFAULT;
    if (mult - last.speed_mult).abs() > 1e-3 || cycle.paused != last.paused {
        if let Ok(mut t) = speed_q.single_mut() {
            let state = if cycle.paused { "пауза" } else { "ход" };
            t.0 = format!("Скорость ×{mult:.1} · {state}");
        }
        last.speed_mult = mult;
        last.paused = cycle.paused;
    }

    let dt = time.delta_secs();
    acc.0 += dt;
    acc.1 += 1;
    if acc.0 >= 0.4 {
        let fps = acc.1 as f32 / acc.0;
        acc.0 = 0.0;
        acc.1 = 0;
        if let Ok(mut t) = fps_q.single_mut() {
            t.0 = format!("FPS {fps:.0}");
        }
    }
}

fn phase_name(hour: f32) -> &'static str {
    if (5.0..7.0).contains(&hour) {
        "Рассвет"
    } else if (7.0..12.0).contains(&hour) {
        "Утро"
    } else if (12.0..17.0).contains(&hour) {
        "День"
    } else if (17.0..20.0).contains(&hour) {
        "Вечер"
    } else if (20.0..21.6).contains(&hour) {
        "Закат"
    } else if (21.6..24.0).contains(&hour) || hour < 4.4 {
        "Ночь"
    } else {
        "Предрассветные сумерки"
    }
}
