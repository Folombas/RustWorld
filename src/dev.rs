//! Developer / automation CLI: headless-style screenshots, time control,
//! fixed cameras, profiling and timed exit. All flags are optional; with no
//! flags the app runs interactively.
//!
//! ```text
//! cargo run -- --time 13 --screenshot /tmp/shot.png
//! cargo run -- --time 21.2 --speed 0 --cam 60,35,120 --look 0,5,-80 --screenshot night.png
//! cargo run -- --bench --exit-after 20
//! ```
//!
//! Flags:
//!   `--time <hours>`          initial time of day (0..24)
//!   `--speed <hours/sec>`     time speed; defaults to 0 when --time is given
//!   `--paused`                start with the clock paused
//!   `--cam x,y,z`             fixed camera position (locks the rig)
//!   `--look x,y,z`            camera focus point
//!   `--fov <deg>`             camera field of view
//!   `--screenshot <path>`     save a PNG via the Bevy screenshot API
//!   `--frames <n>`            frames to render before the screenshot (default 300)
//!   `--exit-after <sec>`      quit after N seconds
//!   `--bench`                 print average FPS every 2 s
//!   `--hide-hud`              start with the HUD hidden
//!   `--menu`                  start in the main menu even when other flags are given
//!   `--auto-orbit`            keep the automatic camera orbit enabled

use bevy::prelude::*;
use bevy::render::view::screenshot::{Capturing, Screenshot, save_to_disk};

use crate::env::lighting::DayCycle;
use crate::ui::HudPrefs;

#[derive(Resource, Debug, Clone)]
pub struct DevOptions {
    pub screenshot: Option<String>,
    pub time: Option<f32>,
    pub speed: Option<f32>,
    pub paused: bool,
    pub cam: Option<Vec3>,
    pub look: Option<Vec3>,
    pub fov: Option<f32>,
    pub frames: u32,
    pub exit_after: Option<f32>,
    pub bench: bool,
    pub hide_hud: bool,
    pub auto_orbit: bool,
    /// Any gameplay/automation flag was passed: start directly in `Playing`.
    pub auto_start: bool,
    /// `--menu`: force the `Menu` start state (wins over `auto_start`).
    pub menu: bool,
}

impl DevOptions {
    /// Should the app boot straight into `GameState::Playing`?
    ///
    /// Plain `cargo run` starts in the main menu; any CLI flag (screenshots,
    /// benchmarks, fixed camera/time, ...) skips the menu unless `--menu` was
    /// passed explicitly.
    pub fn starts_in_playing(&self) -> bool {
        self.auto_start && !self.menu
    }
}

impl Default for DevOptions {
    fn default() -> Self {
        Self {
            screenshot: None,
            time: None,
            speed: None,
            paused: false,
            cam: None,
            look: None,
            fov: None,
            frames: 300,
            exit_after: None,
            bench: false,
            hide_hud: false,
            auto_orbit: false,
            auto_start: false,
            menu: false,
        }
    }
}

fn parse_vec3(s: &str) -> Option<Vec3> {
    let mut it = s.split(',').map(|p| p.trim().parse::<f32>().ok());
    let x = it.next()??;
    let y = it.next()??;
    let z = it.next()??;
    Some(Vec3::new(x, y, z))
}

pub fn parse_args() -> DevOptions {
    let mut o = DevOptions::default();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        let next_val = |i: &mut usize| -> Option<String> {
            if *i + 1 < args.len() {
                *i += 1;
                Some(args[*i].clone())
            } else {
                eprintln!("rustworld: missing value for {a}");
                None
            }
        };
        match a {
            "--screenshot" => o.screenshot = next_val(&mut i),
            "--time" => o.time = next_val(&mut i).and_then(|v| v.parse().ok()),
            "--speed" => o.speed = next_val(&mut i).and_then(|v| v.parse().ok()),
            "--paused" => o.paused = true,
            "--cam" => o.cam = next_val(&mut i).and_then(|v| parse_vec3(&v)),
            "--look" => o.look = next_val(&mut i).and_then(|v| parse_vec3(&v)),
            "--fov" => o.fov = next_val(&mut i).and_then(|v| v.parse().ok()),
            "--frames" => o.frames = next_val(&mut i).and_then(|v| v.parse().ok()).unwrap_or(300),
            "--exit-after" => o.exit_after = next_val(&mut i).and_then(|v| v.parse().ok()),
            "--bench" => o.bench = true,
            "--hide-hud" => o.hide_hud = true,
            "--auto-orbit" => o.auto_orbit = true,
            "--menu" => {
                // Only selects the start state; on its own it is the default.
                o.menu = true;
                i += 1;
                continue;
            }
            "--help" | "-h" => {
                println!(
                    "RustWorld flags: --time <h> --speed <h/s> --paused --cam x,y,z --look x,y,z --fov <deg>\n\
                     --screenshot <path> --frames <n> --exit-after <s> --bench --hide-hud --auto-orbit --menu"
                );
                std::process::exit(0);
            }
            other => {
                eprintln!("rustworld: unknown argument {other}");
                i += 1;
                continue;
            }
        }
        // Every other recognised flag means "show me this scene right away",
        // so the app boots into `Playing` instead of the main menu.
        o.auto_start = true;
        i += 1;
    }
    // A fixed time usually means a reproducible capture: freeze the clock
    // unless the user explicitly asked for a speed.
    if o.time.is_some() && o.speed.is_none() {
        o.speed = Some(0.0);
    }
    o
}

pub struct DevPlugin;

impl Plugin for DevPlugin {
    fn build(&self, app: &mut App) {
        // `DevOptions` was parsed in `main` and inserted before the plugins so
        // that startup state, camera and UI could already react to it.
        let opts = app.world().resource::<DevOptions>().clone();
        // Apply time options immediately; the resources were created by EnvPlugin.
        {
            let mut cycle = app.world_mut().resource_mut::<DayCycle>();
            if let Some(t) = opts.time {
                cycle.hour = t.rem_euclid(24.0);
            }
            if let Some(s) = opts.speed {
                cycle.speed = s.max(0.0);
            }
            if opts.paused {
                cycle.paused = true;
            }
        }
        // The HUD preference resource is created by UiPlugin (added earlier).
        if let Some(mut prefs) = app.world_mut().get_resource_mut::<HudPrefs>() {
            prefs.hidden = opts.hide_hud;
        }
        app.add_systems(Update, (dev_driver, dev_bench));
    }
}

#[derive(Default)]
struct DriverState {
    frame: u32,
    shot_requested: bool,
    frames_after_shot: u32,
    exit_written: bool,
}

#[allow(clippy::too_many_arguments)]
fn dev_driver(
    opts: Res<DevOptions>,
    time: Res<Time>,
    mut commands: Commands,
    mut exit: MessageWriter<AppExit>,
    mut st: Local<DriverState>,
    capturing: Query<(), With<Capturing>>,
    windows: Query<(), With<Window>>,
) {
    st.frame += 1;
    if let Some(path) = &opts.screenshot {
        if !st.shot_requested && st.frame >= opts.frames.max(2) {
            st.shot_requested = true;
            if windows.iter().next().is_some() {
                commands
                    .spawn(Screenshot::primary_window())
                    .observe(save_to_disk(path.clone()));
                info!("Screenshot requested -> {path}");
            } else {
                warn!("Screenshot skipped: no window available");
                st.frames_after_shot = 100;
            }
        }
        if st.shot_requested {
            st.frames_after_shot += 1;
            let saved = st.frames_after_shot > 15 && capturing.iter().next().is_none();
            let timed_out = st.frames_after_shot > 240;
            if (saved || timed_out) && !st.exit_written && opts.exit_after.is_none() {
                info!(
                    "Screenshot saved ({} frames after request); exiting.",
                    st.frames_after_shot
                );
                exit.write(AppExit::Success);
                st.exit_written = true;
            }
        }
    }
    if let Some(limit) = opts.exit_after
        && time.elapsed_secs() >= limit
        && !st.exit_written
    {
        info!("--exit-after {limit}s reached; exiting.");
        exit.write(AppExit::Success);
        st.exit_written = true;
    }
}

fn dev_bench(time: Res<Time>, opts: Res<DevOptions>, mut acc: Local<(f32, u32, f32)>) {
    if !opts.bench {
        return;
    }
    let dt = time.delta_secs();
    acc.0 += dt;
    acc.1 += 1;
    acc.2 += dt;
    if acc.0 >= 2.0 {
        let elapsed = time.elapsed_secs();
        if elapsed > 3.0 {
            let fps = acc.1 as f32 / acc.0;
            let ms = 1000.0 / fps.max(0.001);
            info!("BENCH t={elapsed:.1}s fps={fps:.1} frame={ms:.2}ms");
        }
        acc.0 = 0.0;
        acc.1 = 0;
        let _ = acc.2;
    }
}
