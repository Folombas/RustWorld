//! Orbit / fly-by camera and its input handling.
//!
//! The rig is a classic orbit camera around a focus point on the ground:
//!   * RMB drag — orbit (yaw / pitch)
//!   * mouse wheel — dolly in / out
//!   * W A S D / arrows — pan the focus across the ground
//!   * Q / E — rotate around the focus
//!   * Shift — move faster
//!   * Space — toggle slow automatic orbit ("attract mode")
//!   * R — reset to the default view
//!
//! The sky dome is a child of the camera so it always surrounds the viewer.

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
use crate::state::GameState;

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

pub struct CameraPlugin;

impl Plugin for CameraPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup_camera.in_set(SetupSet::Camera))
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

fn camera_input(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    buttons: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    scroll: Res<AccumulatedMouseScroll>,
    state: Res<State<GameState>>,
    mut rig: ResMut<CameraRig>,
) {
    if rig.locked {
        return;
    }
    let dt = time.delta_secs().min(0.1);

    // Manual control is only available while playing; in the menu the camera
    // just keeps its slow automatic orbit.
    if *state.get() == GameState::Playing {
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

        // Rotation with Q / E (and Left / Right arrows).
        let rot_speed = 1.1;
        if keys.pressed(KeyCode::KeyQ) || keys.pressed(KeyCode::ArrowLeft) {
            rig.yaw += rot_speed * dt;
        }
        if keys.pressed(KeyCode::KeyE) || keys.pressed(KeyCode::ArrowRight) {
            rig.yaw -= rot_speed * dt;
        }

        // Pan across the ground with WASD / arrow keys.
        let mut move_dir = Vec2::ZERO;
        if keys.pressed(KeyCode::KeyW) || keys.pressed(KeyCode::ArrowUp) {
            move_dir.y -= 1.0; // "forward" is negative local Z rotated by yaw
        }
        if keys.pressed(KeyCode::KeyS) || keys.pressed(KeyCode::ArrowDown) {
            move_dir.y += 1.0;
        }
        if keys.pressed(KeyCode::KeyA) {
            move_dir.x -= 1.0;
        }
        if keys.pressed(KeyCode::KeyD) {
            move_dir.x += 1.0;
        }
        if move_dir != Vec2::ZERO {
            let dir = move_dir.normalize();
            // Camera forward projected on the ground.
            let fwd = Vec3::new(-rig.yaw.sin(), 0.0, -rig.yaw.cos());
            let right = Vec3::new(rig.yaw.cos(), 0.0, -rig.yaw.sin());
            let speed = rig.distance
                * 0.5
                * if keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight) {
                    2.6
                } else {
                    1.0
                };
            rig.focus += (fwd * -dir.y + right * dir.x) * speed * dt;
            // Keep the focus inside the city bounds.
            rig.focus.x = rig.focus.x.clamp(-430.0, 430.0);
            rig.focus.z = rig.focus.z.clamp(-400.0, 440.0);
            rig.focus.y = rig.focus.y.clamp(-8.0, 90.0);
        }

        if keys.just_pressed(KeyCode::KeyR) {
            let preserve_lock = rig.locked;
            *rig = CameraRig::default();
            rig.locked = preserve_lock;
        }

        if keys.just_pressed(KeyCode::Space) {
            rig.auto_orbit = !rig.auto_orbit;
        }
    }

    if rig.auto_orbit {
        rig.yaw += 0.055 * dt;
    }
}

#[allow(clippy::too_many_arguments)]
fn apply_camera(
    rig: Res<CameraRig>,
    mut cam_q: Query<(&mut Transform, &mut Projection), With<Camera3d>>,
) {
    let Ok((mut tf, mut proj)) = cam_q.single_mut() else {
        return;
    };
    let eye = rig.eye();
    *tf = Transform::from_translation(eye).looking_at(rig.focus, Vec3::Y);
    if let Projection::Perspective(p) = &mut *proj {
        let want = rig.fov_deg.to_radians();
        if (p.fov - want).abs() > 1e-4 {
            p.fov = want;
        }
    }
}
