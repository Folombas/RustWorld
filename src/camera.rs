//! Camera: orbit (обзор города) и third-person (за игроком).
//!
//! Режимы переключаются клавишей V:
//!   * Orbit — классическая орбитальная камера вокруг точки фокуса
//!   * ThirdPerson — камера следует за главным героем
//!
//! Orbit-управление:
//!   * RMB drag — орбита (yaw / pitch)
//!   * mouse wheel — зум
//!   * Q / E — поворот вокруг фокуса
//!   * Space — автооблёт
//!   * R — сброс
//!
//! Third-person управление:
//!   * WASD — движение героя (относительно камеры)
//!   * мышь (свободное движение) — вращение камеры вокруг героя
//!   * колесо — расстояние до камеры
//!   * Shift — бег

use bevy::{
    anti_alias::taa::TemporalAntiAliasing,
    camera::Exposure,
    core_pipeline::tonemapping::Tonemapping,
    input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll},
    light::AtmosphereEnvironmentMapLight,
    pbr::{
        AtmosphereSettings, ScreenSpaceAmbientOcclusion, ScreenSpaceAmbientOcclusionQualityLevel,
    },
    post_process::bloom::Bloom,
    prelude::*,
};

use crate::config::*;
use crate::dev::DevOptions;
use crate::island::{CITY_X, CITY_Z};
use crate::player::Player;
use crate::state::GameState;

/// Режим камеры.
#[derive(Resource, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum CameraMode {
    /// Орбитальный обзор города (по умолчанию в меню).
    #[default]
    Orbit,
    /// Камера от третьего лица за главным героем.
    ThirdPerson,
}

/// Орбитальный rig (используется в режиме Orbit).
#[derive(Resource, Clone, Debug)]
pub struct CameraRig {
    pub focus: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
    pub auto_orbit: bool,
    /// When true the camera ignores user input (used by CLI screenshots).
    pub locked: bool,
    pub fov_deg: f32,
}

impl Default for CameraRig {
    fn default() -> Self {
        Self {
            focus: Vec3::new(CITY_X, 4.0, CITY_Z + 10.0),
            yaw: 3.55,
            pitch: 0.48,
            distance: 330.0,
            auto_orbit: false,
            locked: false,
            fov_deg: 55.0,
        }
    }
}

impl CameraRig {
    pub fn eye(&self) -> Vec3 {
        let cp = self.pitch.cos();
        let offset =
            Vec3::new(cp * self.yaw.sin(), self.pitch.sin(), cp * self.yaw.cos()) * self.distance;
        self.focus + offset
    }
}

/// Third-person камера: следует за игроком.
#[derive(Resource, Clone, Debug)]
pub struct ThirdPersonRig {
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
    pub height: f32,
    pub fov_deg: f32,
}

impl Default for ThirdPersonRig {
    fn default() -> Self {
        Self {
            yaw: 0.0,
            pitch: 0.25,
            distance: 5.0,
            height: 1.6,
            fov_deg: 60.0,
        }
    }
}

pub struct CameraPlugin;

impl Plugin for CameraPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CameraMode>()
            .init_resource::<ThirdPersonRig>()
            .add_systems(Startup, setup_camera.in_set(SetupSet::Camera))
            .add_systems(Update, (camera_input, apply_camera).chain());
    }
}

fn setup_camera(mut commands: Commands, opts: Res<DevOptions>, state: Res<State<GameState>>) {
    let mut rig = CameraRig::default();
    if let Some(look) = opts.look {
        rig.focus = look;
    }
    if let Some(cam) = opts.cam {
        let offset = cam - rig.focus;
        let dist = offset.length().max(1.0);
        rig.distance = dist;
        rig.yaw = offset.x.atan2(offset.z);
        rig.pitch = (offset.y / dist).clamp(-1.45, 1.45).asin();
        rig.locked = true;
        rig.auto_orbit = false;
    } else if opts.look.is_some() {
        rig.locked = true;
    }
    if let Some(fov) = opts.fov {
        rig.fov_deg = fov.clamp(15.0, 110.0);
    }
    if opts.time.is_some() || opts.cam.is_some() {
        // Freeze the auto-orbit for reproducible captures unless asked otherwise.
        rig.auto_orbit = false;
    }
    if opts.auto_orbit && !rig.locked {
        rig.auto_orbit = true;
    }
    // The initial OnEnter(Menu) transition happens before Startup, so the
    // "attract mode" orbit for a menu start is enabled here.
    if *state.get() == GameState::Menu && !rig.locked {
        rig.auto_orbit = true;
    }
    let eye = rig.eye();
    let tf = Transform::from_translation(eye).looking_at(rig.focus, Vec3::Y);
    let fov = rig.fov_deg.to_radians();

    commands.spawn((
        Name::new("MainCamera"),
        Camera3d::default(),
        Camera {
            clear_color: ClearColorConfig::Custom(Color::srgb(0.02, 0.03, 0.05)),
            ..default()
        },
        Projection::Perspective(PerspectiveProjection {
            fov,
            near: CAMERA_NEAR,
            far: 20_000.0,
            ..default()
        }),
        // Physical atmosphere, sunlight in lux and filmic tone mapping (same look as
        // the donor project): real sky gradient, aerial haze, sun disk and IBL.
        AtmosphereSettings::default(),
        AtmosphereEnvironmentMapLight::default(),
        Exposure::SUNLIGHT,
        Tonemapping::AgX,
        Bloom::NATURAL,
        ScreenSpaceAmbientOcclusion {
            radius: 1.6,
            // Medium (8 samples) is enough with TAA and saves GPU time.
            quality_level: ScreenSpaceAmbientOcclusionQualityLevel::Medium,
            ..default()
        },
        Msaa::Off,
        TemporalAntiAliasing::default(),
        tf,
    ));

    commands.insert_resource(rig);
}

#[allow(clippy::too_many_arguments)]
fn camera_input(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    buttons: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    scroll: Res<AccumulatedMouseScroll>,
    state: Res<State<GameState>>,
    mut mode: ResMut<CameraMode>,
    mut rig: ResMut<CameraRig>,
    mut tp: ResMut<ThirdPersonRig>,
) {
    if rig.locked {
        return;
    }
    let dt = time.delta_secs().min(0.1);

    if *state.get() != GameState::Playing {
        // В меню только автооблёт.
        if rig.auto_orbit {
            rig.yaw += 0.055 * dt;
        }
        return;
    }

    // Переключение режима камеры: V.
    if keys.just_pressed(KeyCode::KeyV) {
        *mode = match *mode {
            CameraMode::Orbit => CameraMode::ThirdPerson,
            CameraMode::ThirdPerson => CameraMode::Orbit,
        };
        info!("camera: switched to {:?}", *mode);
    }

    match *mode {
        CameraMode::Orbit => {
            // Right mouse drag orbits around the focus.
            if buttons.pressed(MouseButton::Right) {
                let d = motion.delta;
                rig.yaw -= d.x * 0.0032;
                rig.pitch = (rig.pitch - d.y * 0.0032).clamp(0.05, 1.5);
            }

            // Wheel zoom.
            if scroll.delta.y.abs() > 0.001 {
                rig.distance = (rig.distance * (1.0 - scroll.delta.y * 0.0013)).clamp(10.0, 1100.0);
            }

            // Rotation with Q / E.
            let rot_speed = 1.1;
            if keys.pressed(KeyCode::KeyQ) {
                rig.yaw += rot_speed * dt;
            }
            if keys.pressed(KeyCode::KeyE) {
                rig.yaw -= rot_speed * dt;
            }

            if keys.just_pressed(KeyCode::KeyR) {
                let preserve_lock = rig.locked;
                *rig = CameraRig::default();
                rig.locked = preserve_lock;
            }

            if keys.just_pressed(KeyCode::Space) {
                rig.auto_orbit = !rig.auto_orbit;
            }

            if rig.auto_orbit {
                rig.yaw += 0.055 * dt;
            }
        }
        CameraMode::ThirdPerson => {
            // Свободное движение мыши вращает камеру вокруг героя.
            let d = motion.delta;
            if d != Vec2::ZERO {
                tp.yaw -= d.x * 0.005;
                tp.pitch = (tp.pitch + d.y * 0.005).clamp(-0.3, 1.2);
            }

            // Колесо — расстояние.
            if scroll.delta.y.abs() > 0.001 {
                tp.distance = (tp.distance * (1.0 - scroll.delta.y * 0.0013)).clamp(1.5, 15.0);
            }
        }
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn apply_camera(
    mode: Res<CameraMode>,
    rig: Res<CameraRig>,
    tp: Res<ThirdPersonRig>,
    player_q: Query<&Transform, (With<Player>, Without<Camera3d>)>,
    mut cam_q: Query<(&mut Transform, &mut Projection), (With<Camera3d>, Without<Player>)>,
) {
    let Ok((mut tf, mut proj)) = cam_q.single_mut() else {
        return;
    };

    match *mode {
        CameraMode::Orbit => {
            let eye = rig.eye();
            *tf = Transform::from_translation(eye).looking_at(rig.focus, Vec3::Y);
            if let Projection::Perspective(p) = &mut *proj {
                let want = rig.fov_deg.to_radians();
                if (p.fov - want).abs() > 1e-4 {
                    p.fov = want;
                }
            }
        }
        CameraMode::ThirdPerson => {
            if let Ok(player_tf) = player_q.single() {
                let player_pos = player_tf.translation;
                let cp = tp.pitch.cos();
                let offset =
                    Vec3::new(cp * tp.yaw.sin(), tp.pitch.sin(), cp * tp.yaw.cos()) * tp.distance;
                let eye = player_pos + Vec3::Y * tp.height + offset;
                let look_at = player_pos + Vec3::Y * (tp.height * 0.7);
                *tf = Transform::from_translation(eye).looking_at(look_at, Vec3::Y);
                if let Projection::Perspective(p) = &mut *proj {
                    let want = tp.fov_deg.to_radians();
                    if (p.fov - want).abs() > 1e-4 {
                        p.fov = want;
                    }
                }
            }
        }
    }
}
