//! Developer / automation CLI: time control, fixed cameras, profiling and
//! timed exit. All flags are optional; with no flags the app runs interactively.
//!
//! ```text
//! cargo run -- --time 13
//! cargo run -- --time 21.2 --speed 0 --cam 60,35,120 --look 0,5,-80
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
//!   `--exit-after <sec>`      quit after N seconds
//!   `--bench`                 print average FPS every 2 s
//!   `--hide-hud`              start with the HUD hidden
//!   `--menu`                  start in the main menu even when other flags are given
//!   `--auto-orbit`            keep the automatic camera orbit enabled
//!
//! Deprecated: `--screenshot <path>` / `--frames <n>` — the Bevy 0.20.1
//! screenshot readback hangs in this application (wgpu 30 `map_async`
//! callback never completes). The flag now fails fast with guidance to use
//! the X11 `xwd` capture instead. See README.md "Скриншоты".

use bevy::prelude::*;

use crate::env::lighting::DayCycle;
use crate::ui::HudPrefs;

#[derive(Resource, Debug, Clone, Default)]
pub struct DevOptions {
    pub time: Option<f32>,
    pub speed: Option<f32>,
    pub paused: bool,
    pub cam: Option<Vec3>,
    pub look: Option<Vec3>,
    pub fov: Option<f32>,
    pub exit_after: Option<f32>,
    pub bench: bool,
    pub hide_hud: bool,
    pub auto_orbit: bool,
    /// Any gameplay/automation flag was passed: start directly in `Playing`.
    pub auto_start: bool,
    /// `--menu`: force the `Menu` start state (wins over `auto_start`).
    pub menu: bool,
    /// `--render-scale <0.25..2.0>`: internal render resolution scale.
    /// Lower values improve FPS at the cost of visual sharpness.
    pub render_scale: Option<f32>,
    /// `--stats`: print entity/mesh/material counts when exiting.
    pub stats: bool,
    /// `--no-shadows`: disable sun shadow maps for maximum FPS.
    pub no_shadows: bool,
    /// `--low-quality`: preset combining reduced render scale + no shadows.
    pub low_quality: bool,
    /// `--no-animals`: skip spawning wildlife for maximum FPS.
    pub no_animals: bool,
    /// `--no-cars`: skip spawning parked cars for maximum FPS.
    pub no_cars: bool,
    /// `--no-glb-lamps`: skip GLB lamp models for maximum FPS.
    pub no_glb_lamps: bool,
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

fn parse_vec3(s: &str) -> Option<Vec3> {
    let mut it = s.split(',').map(|p| p.trim().parse::<f32>().ok());
    let x = it.next()??;
    let y = it.next()??;
    let z = it.next()??;
    Some(Vec3::new(x, y, z))
}

/// Result of CLI parsing, kept separate from process exit so it is testable.
pub enum ParseOutcome {
    /// Start the app with these options.
    Run(DevOptions),
    /// Print to stdout and exit 0 (`--help`).
    Help(String),
    /// Print to stderr and exit 2 (deprecated flags, bad usage).
    Error(String),
}

pub fn parse_args() -> DevOptions {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match parse_args_from(&args) {
        ParseOutcome::Run(o) => o,
        ParseOutcome::Help(text) => {
            println!("{text}");
            std::process::exit(0);
        }
        ParseOutcome::Error(msg) => {
            eprintln!("{msg}");
            std::process::exit(2);
        }
    }
}

pub fn parse_args_from(args: &[String]) -> ParseOutcome {
    let mut o = DevOptions::default();
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        let next_val = |i: &mut usize| -> Option<String> {
            if *i + 1 < args.len() {
                *i += 1;
                Some(args[*i].clone())
            } else {
                None
            }
        };
        match a {
            "--screenshot" => {
                // Deprecated: the Bevy 0.20.1 screenshot readback hangs in this
                // application, so fail fast instead of silently doing nothing.
                let _ = next_val(&mut i);
                return ParseOutcome::Error(
                    "rustworld: --screenshot is deprecated and does not work with Bevy 0.20.1\n\
                     (the screenshot readback hangs: wgpu 30 map_async callback never completes).\n\
                     Use the X11 capture instead:\n\
                     \x20 1. start the game in the background with your other flags\n\
                     \x20 2. xwd -id <window_id> -out shot.xwd   (window id: wmctrl -l)\n\
                     \x20 3. ffmpeg -i shot.xwd shot.png"
                        .to_string(),
                );
            }
            "--frames" => {
                // Accepted for CLI compatibility; only meant for --screenshot.
                let _ = next_val(&mut i);
            }
            "--time" => o.time = next_val(&mut i).and_then(|v| v.parse().ok()),
            "--speed" => o.speed = next_val(&mut i).and_then(|v| v.parse().ok()),
            "--paused" => o.paused = true,
            "--cam" => o.cam = next_val(&mut i).and_then(|v| parse_vec3(&v)),
            "--look" => o.look = next_val(&mut i).and_then(|v| parse_vec3(&v)),
            "--fov" => o.fov = next_val(&mut i).and_then(|v| v.parse().ok()),
            "--exit-after" => o.exit_after = next_val(&mut i).and_then(|v| v.parse().ok()),
            "--render-scale" => {
                o.render_scale = next_val(&mut i).and_then(|v| {
                    let s: f32 = v.parse().ok()?;
                    (0.25..=2.0).contains(&s).then_some(s)
                });
            }
            "--bench" => o.bench = true,
            "--stats" => o.stats = true,
            "--no-shadows" => o.no_shadows = true,
            "--low-quality" => {
                o.low_quality = true;
                o.no_shadows = true;
                if o.render_scale.is_none() {
                    o.render_scale = Some(0.5);
                }
            }
            "--no-animals" => o.no_animals = true,
            "--no-cars" => o.no_cars = true,
            "--no-glb-lamps" => o.no_glb_lamps = true,
            "--hide-hud" => o.hide_hud = true,
            "--auto-orbit" => o.auto_orbit = true,
            "--menu" => {
                // Only selects the start state; on its own it is the default.
                o.menu = true;
                i += 1;
                continue;
            }
            "--help" | "-h" => {
                return ParseOutcome::Help(
                    "RustWorld flags: --time <h> --speed <h/s> --paused --cam x,y,z --look x,y,z --fov <deg>\n\
                     --exit-after <s> --bench --hide-hud --auto-orbit --menu\n\
                     --render-scale <0.25..2.0> (internal resolution scale for FPS/quality tradeoff)\n\
                     --stats (print entity/mesh/material counts on exit)\n\
                     --no-shadows (disable sun shadow maps for maximum FPS)\n\
                     --low-quality (preset: --no-shadows + --render-scale 0.5)\n\
                     --no-animals (skip wildlife spawning for maximum FPS)\n\
                     --no-cars (skip parked cars for maximum FPS)\n\
                     --no-glb-lamps (skip GLB lamp models for maximum FPS)\n\
                     (--screenshot is deprecated: see README.md, section 'Скриншоты')"
                        .to_string(),
                );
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
    ParseOutcome::Run(o)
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
    exit_written: bool,
}

fn dev_driver(
    opts: Res<DevOptions>,
    time: Res<Time>,
    mut exit: MessageWriter<AppExit>,
    mut st: Local<DriverState>,
    entity_q: Query<Entity>,
    meshes: Res<Assets<Mesh>>,
    materials: Res<Assets<StandardMaterial>>,
) {
    if let Some(limit) = opts.exit_after
        && time.elapsed_secs() >= limit
        && !st.exit_written
    {
        if opts.stats {
            info!(
                "STATS entities={} meshes={} materials={}",
                entity_q.iter().count(),
                meshes.len(),
                materials.len()
            );
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn screenshot_flag_fails_fast_with_deprecation() {
        // Regression guard: --screenshot must never hang or silently no-op.
        let result = parse_args_from(&args(&["--screenshot", "/tmp/x.png"]));
        match result {
            ParseOutcome::Error(msg) => assert!(msg.contains("deprecated"), "unexpected: {msg}"),
            _ => panic!("--screenshot must return ParseOutcome::Error"),
        }
    }

    #[test]
    fn help_returns_help_outcome() {
        assert!(matches!(
            parse_args_from(&args(&["--help"])),
            ParseOutcome::Help(_)
        ));
    }

    #[test]
    fn time_flag_freezes_clock_unless_speed_given() {
        let ParseOutcome::Run(o) = parse_args_from(&args(&["--time", "13"])) else {
            panic!("expected Run");
        };
        assert_eq!(o.time, Some(13.0));
        assert_eq!(o.speed, Some(0.0), "--time alone must freeze the clock");
        assert!(o.auto_start, "any flag starts directly in Playing");
    }

    #[test]
    fn explicit_speed_overrides_freeze() {
        let ParseOutcome::Run(o) = parse_args_from(&args(&["--time", "20", "--speed", "0.5"]))
        else {
            panic!("expected Run");
        };
        assert_eq!(o.speed, Some(0.5));
    }

    #[test]
    fn camera_flags_parse_vec3() {
        let ParseOutcome::Run(o) = parse_args_from(&args(&["--cam", "1,2,3", "--look", "4,5,6"]))
        else {
            panic!("expected Run");
        };
        assert_eq!(o.cam, Some(Vec3::new(1.0, 2.0, 3.0)));
        assert_eq!(o.look, Some(Vec3::new(4.0, 5.0, 6.0)));
    }

    #[test]
    fn no_flags_means_interactive_menu() {
        let ParseOutcome::Run(o) = parse_args_from(&args(&[])) else {
            panic!("expected Run");
        };
        assert!(!o.auto_start, "no flags must keep the main menu");
        assert!(!o.starts_in_playing());
    }

    #[test]
    fn render_scale_parses_and_validates() {
        let ParseOutcome::Run(o) = parse_args_from(&args(&["--render-scale", "0.5"])) else {
            panic!("expected Run");
        };
        assert_eq!(o.render_scale, Some(0.5));

        // Out-of-range values are rejected (kept as None).
        let ParseOutcome::Run(o) = parse_args_from(&args(&["--render-scale", "5.0"])) else {
            panic!("expected Run");
        };
        assert_eq!(o.render_scale, None, "scale > 2.0 must be rejected");

        let ParseOutcome::Run(o) = parse_args_from(&args(&["--render-scale", "0.1"])) else {
            panic!("expected Run");
        };
        assert_eq!(o.render_scale, None, "scale < 0.25 must be rejected");
    }

    #[test]
    fn stats_flag_parses() {
        let ParseOutcome::Run(o) = parse_args_from(&args(&["--stats"])) else {
            panic!("expected Run");
        };
        assert!(o.stats, "--stats must set the stats flag");
    }

    #[test]
    fn no_shadows_flag_parses() {
        let ParseOutcome::Run(o) = parse_args_from(&args(&["--no-shadows"])) else {
            panic!("expected Run");
        };
        assert!(o.no_shadows, "--no-shadows must set the flag");
    }

    #[test]
    fn low_quality_preset_applies() {
        let ParseOutcome::Run(o) = parse_args_from(&args(&["--low-quality"])) else {
            panic!("expected Run");
        };
        assert!(o.low_quality, "--low-quality must set the flag");
        assert!(o.no_shadows, "--low-quality must imply --no-shadows");
        assert_eq!(
            o.render_scale,
            Some(0.5),
            "--low-quality must imply render-scale 0.5"
        );
    }

    #[test]
    fn no_animals_flag_parses() {
        let ParseOutcome::Run(o) = parse_args_from(&args(&["--no-animals"])) else {
            panic!("expected Run");
        };
        assert!(o.no_animals, "--no-animals must set the flag");
    }

    #[test]
    fn no_cars_flag_parses() {
        let ParseOutcome::Run(o) = parse_args_from(&args(&["--no-cars"])) else {
            panic!("expected Run");
        };
        assert!(o.no_cars, "--no-cars must set the flag");
    }

    #[test]
    fn no_glb_lamps_flag_parses() {
        let ParseOutcome::Run(o) = parse_args_from(&args(&["--no-glb-lamps"])) else {
            panic!("expected Run");
        };
        assert!(o.no_glb_lamps, "--no-glb-lamps must set the flag");
    }
}
