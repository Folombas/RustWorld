//! Main menu (`GameState::Menu`) — a Bevy UI overlay above the live 3D scene.
//!
//! The city keeps rendering and the day–night cycle keeps running behind the
//! menu while the camera slowly orbits, so the menu doubles as an "attract
//! mode". Pressing Enter / Space or clicking the button switches the state to
//! `Playing`; the overlay is automatically despawned by `DespawnOnExit`.

use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::ui::Pressed;
use bevy::ui_widgets::{Activate, Button};

use crate::state::GameState;

pub struct MenuPlugin;

impl Plugin for MenuPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(GameState::Menu), spawn_menu)
            .add_systems(
                Update,
                (menu_hotkeys, style_start_button).run_if(in_state(GameState::Menu)),
            );
    }
}

/// Marker for the start button so its hover/pressed colours can be styled.
#[derive(Component)]
struct StartButton;

const BUTTON_IDLE: Color = Color::srgb(0.98, 0.80, 0.42);
const BUTTON_HOVER: Color = Color::srgb(1.0, 0.89, 0.60);
const BUTTON_PRESSED: Color = Color::srgb(0.86, 0.66, 0.30);

const TEXT_MAIN: Color = Color::srgb(0.99, 0.95, 0.86);
const TEXT_SOFT: Color = Color::srgb(0.82, 0.87, 0.94);
const TEXT_ACCENT: Color = Color::srgb(0.98, 0.84, 0.56);

fn spawn_menu(mut commands: Commands, assets: Res<AssetServer>) {
    if std::env::var_os("RW_NO_MENU_UI").is_some() {
        return;
    }
    let font_regular = assets.load("fonts/DejaVuSans.ttf");
    let font_bold = assets.load("fonts/DejaVuSans-Bold.ttf");

    commands
        .spawn((
            Name::new("MainMenu"),
            DespawnOnExit(GameState::Menu),
            Node {
                position_type: PositionType::Absolute,
                left: px(0.0),
                top: px(0.0),
                width: percent(100.0),
                height: percent(100.0),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            },
            BackgroundColor(Color::srgba(0.02, 0.035, 0.07, 0.30)),
        ))
        .with_children(|root| {
            // ---- Central card ---------------------------------------------------
            root.spawn((
                Name::new("MenuCard"),
                Node {
                    width: px(680.0),
                    padding: UiRect::axes(px(44.0), px(36.0)),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: px(10.0),
                    border_radius: BorderRadius::all(px(26.0)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.035, 0.055, 0.09, 0.84)),
            ))
            .with_children(|card| {
                card.spawn((
                    Text::new("RustWorld"),
                    TextFont {
                        font: font_bold.clone().into(),
                        font_size: FontSize::Px(76.0),
                        ..default()
                    },
                    TextColor(TEXT_MAIN),
                    TextShadow {
                        offset: Vec2::new(0.0, 4.0),
                        color: Color::srgba(0.0, 0.0, 0.0, 0.55),
                    },
                ));

                card.spawn((
                    Text::new("Летний город на Rust и Bevy 0.20"),
                    TextFont {
                        font: font_regular.clone().into(),
                        font_size: FontSize::Px(22.0),
                        ..default()
                    },
                    TextColor(TEXT_ACCENT),
                    TextShadow::default(),
                ));

                card.spawn((
                    Text::new(
                        "Река и мосты  •  Усадьба Мэра  •  Деловой квартал  •  Парки и фонтаны",
                    ),
                    TextFont {
                        font: font_regular.clone().into(),
                        font_size: FontSize::Px(15.0),
                        ..default()
                    },
                    TextColor(TEXT_SOFT),
                    TextShadow::default(),
                ));

                // Small vertical spacer before the call-to-action button.
                card.spawn(Node {
                    height: px(10.0),
                    ..default()
                });

                // Bevy 0.20 widget button: `ButtonPlugin` (part of
                // `DefaultPlugins`) turns clicks / Enter / Space into the
                // entity event `Activate`, handled by the observer below.
                card.spawn((
                    Name::new("StartButton"),
                    Button,
                    StartButton,
                    Node {
                        padding: UiRect::axes(px(40.0), px(14.0)),
                        border_radius: BorderRadius::all(px(14.0)),
                        ..default()
                    },
                    BackgroundColor(BUTTON_IDLE),
                ))
                .observe(start_game_on_activate)
                .with_children(|button| {
                    button.spawn((
                        Text::new("Войти в город"),
                        TextFont {
                            font: font_bold.clone().into(),
                            font_size: FontSize::Px(26.0),
                            ..default()
                        },
                        TextColor(Color::srgb(0.05, 0.07, 0.11)),
                    ));
                });

                card.spawn((
                    Text::new("Enter или Пробел — начать игру  •  клик по кнопке"),
                    TextFont {
                        font: font_regular.clone().into(),
                        font_size: FontSize::Px(15.0),
                        ..default()
                    },
                    TextColor(TEXT_SOFT),
                    TextShadow::default(),
                ));

                card.spawn((
                    Text::new(
                        "В игре: ПКМ — обзор, WASD — движение, колесо — приближение,\n\
                         T / Y — время суток, [ ] — скорость, H — скрыть HUD, Esc — в меню",
                    ),
                    TextFont {
                        font: font_regular.clone().into(),
                        font_size: FontSize::Px(14.0),
                        ..default()
                    },
                    TextColor(Color::srgb(0.66, 0.73, 0.83)),
                    TextShadow::default(),
                ));
            });

            // ---- Footer note ----------------------------------------------------
            // (The text is a child so that `justify_content` can centre it.)
            root.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: px(0.0),
                    bottom: px(24.0),
                    width: percent(100.0),
                    justify_content: JustifyContent::Center,
                    ..default()
                },
                children![(
                    Text::new("Смена дня и ночи продолжается и в меню — город живёт своей жизнью"),
                    TextFont {
                        font: font_regular.into(),
                        font_size: FontSize::Px(14.0),
                        ..default()
                    },
                    TextColor(Color::srgba(0.96, 0.97, 0.99, 0.85)),
                    TextShadow::default(),
                )],
            ));
        });
}

/// Observer: the button (click, or Enter/Space while focused) was activated.
fn start_game_on_activate(_activate: On<Activate>, mut next: ResMut<NextState<GameState>>) {
    next.set(GameState::Playing);
}

/// Keyboard shortcut: Enter / NumpadEnter / Space starts the game from the menu.
fn menu_hotkeys(keys: Res<ButtonInput<KeyCode>>, mut next: ResMut<NextState<GameState>>) {
    let start = keys.just_pressed(KeyCode::Enter)
        || keys.just_pressed(KeyCode::NumpadEnter)
        || keys.just_pressed(KeyCode::Space);
    if start {
        next.set(GameState::Playing);
    }
}

type StartButtonQuery<'w, 's> = Query<
    'w,
    's,
    (
        &'static mut BackgroundColor,
        Option<&'static Hovered>,
        Option<&'static Pressed>,
    ),
    With<StartButton>,
>;

/// Simple hover / pressed feedback for the start button.
fn style_start_button(mut buttons: StartButtonQuery) {
    for (mut bg, hovered, pressed) in &mut buttons {
        let hovered = hovered.is_some_and(|h| h.0);
        bg.0 = if pressed.is_some() {
            BUTTON_PRESSED
        } else if hovered {
            BUTTON_HOVER
        } else {
            BUTTON_IDLE
        };
    }
}
