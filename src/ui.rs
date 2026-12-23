//! HUD: clock, time-of-day phase, speed and control hints.
//!
//! The HUD is plain Bevy UI (no external UI framework) with the bundled
//! DejaVu Sans fonts for Cyrillic support. Press `H` to hide it.

use bevy::prelude::*;
use bevy::text::FontSize;

use crate::config::{SetupSet, HOURS_PER_SECOND_DEFAULT};
use crate::dev::DevOptions;
use crate::env::lighting::DayCycle;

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

pub struct UiPlugin;

impl Plugin for UiPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup_hud.in_set(SetupSet::Hud))
            .add_systems(Update, (hotkeys, update_hud).chain());
    }
}

const PANEL_BG: Color = Color::srgba(0.035, 0.055, 0.09, 0.62);
const TEXT_MAIN: Color = Color::srgb(0.98, 0.95, 0.88);
const TEXT_SOFT: Color = Color::srgb(0.82, 0.86, 0.92);
const TEXT_ACCENT: Color = Color::srgb(0.98, 0.82, 0.52);

fn setup_hud(mut commands: Commands, assets: Res<AssetServer>, opts: Res<DevOptions>) {
    let font_regular = assets.load("fonts/DejaVuSans.ttf");
    let font_bold = assets.load("fonts/DejaVuSans-Bold.ttf");
    let vis = if opts.hide_hud { Visibility::Hidden } else { Visibility::Visible };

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
             Пробел — автооблёт   •   T / Y — +1 / −1 час   •   [ ] — скорость   •   P — пауза   •   H — скрыть интерфейс   •   R — сброс",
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
}

fn hotkeys(
    keys: Res<ButtonInput<KeyCode>>,
    mut cycle: ResMut<DayCycle>,
    mut hud_q: Query<&mut Visibility, With<HudRoot>>,
    mut hidden: Local<Option<bool>>,
) {
    if keys.just_pressed(KeyCode::KeyH) {
        let now_hidden = !hidden.unwrap_or(false);
        hidden.replace(now_hidden);
        let vis = if now_hidden { Visibility::Hidden } else { Visibility::Visible };
        for mut v in &mut hud_q {
            *v = vis;
        }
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

#[allow(clippy::too_many_arguments)]
fn update_hud(
    time: Res<Time>,
    cycle: Res<DayCycle>,
    mut clock_q: Query<&mut Text, (With<ClockText>, Without<PhaseText>, Without<SpeedText>)>,
    mut phase_q: Query<&mut Text, (With<PhaseText>, Without<ClockText>, Without<SpeedText>)>,
    mut speed_q: Query<&mut Text, (With<SpeedText>, Without<ClockText>, Without<PhaseText>)>,
    mut fps_q: Query<&mut Text, (With<FpsText>, Without<ClockText>, Without<PhaseText>, Without<SpeedText>)>,
    mut acc: Local<(f32, u32)>,
) {
    let hour = cycle.hour;
    let h = hour.floor() as i32 % 24;
    let m = ((hour - hour.floor()) * 60.0) as i32 % 60;

    if let Ok(mut t) = clock_q.single_mut() {
        t.0 = format!("{h:02}:{m:02}");
    }
    if let Ok(mut t) = phase_q.single_mut() {
        t.0 = phase_name(hour).to_string();
    }
    if let Ok(mut t) = speed_q.single_mut() {
        let mult = cycle.speed / HOURS_PER_SECOND_DEFAULT;
        let state = if cycle.paused { "пауза" } else { "ход" };
        t.0 = format!("Скорость ×{mult:.1} · {state}");
    }

    let dt = time.delta_secs();
    acc.0 += dt;
    acc.1 += 1;
    if acc.0 >= 0.4 {
        let fps = acc.1 as f32 / acc.0;
        acc.0 = 0.0;
        acc.1 = 0;
        if let Ok(mut t) = fps_q.single_mut() {
            t.0 = format!("FPS {:.0}", fps);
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
