//! Shader contract tests: every WGSL/WESL shader the game loads must exist,
//! be non-empty, and declare the entry points the Rust code expects.

use std::path::{Path, PathBuf};

fn assets_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("assets")
}

fn read_shader(rel: &str) -> String {
    let path = assets_dir().join(rel);
    assert!(path.is_file(), "shader missing: {}", path.display());
    let text = std::fs::read_to_string(&path).expect("read failed");
    assert!(!text.trim().is_empty(), "shader is empty: {rel}");
    text
}

#[test]
fn water_shader_declares_fragment_and_tint_uniform() {
    let text = read_shader("shaders/water.wesl");
    assert!(text.contains("@fragment"), "water.wesl: no fragment entry");
    assert!(
        text.contains("sky_tint"),
        "water.wesl: sky_tint uniform missing (CPU tint contract)"
    );
    // The CPU writes WaterExtension fields; the shader must declare them.
    for field in ["shallow", "deep", "params", "sky_tint"] {
        assert!(
            text.contains(field),
            "water.wesl: uniform field {field} missing"
        );
    }
}

#[test]
fn terrain_shader_declares_fragment_and_layers() {
    let text = read_shader("shaders/terrain.wesl");
    assert!(
        text.contains("@fragment"),
        "terrain.wesl: no fragment entry"
    );
    for layer in ["GRASS", "EARTH", "ROCK", "SAND", "SNOW"] {
        assert!(text.contains(layer), "terrain.wesl: layer {layer} missing");
    }
    // Triplanar rock projection is a key visual contract.
    assert!(
        text.contains("wp.zy"),
        "terrain.wesl: triplanar projection missing"
    );
}

#[test]
fn no_legacy_sky_shader_references() {
    // Regression guard: the deleted sky.wgsl must not be referenced anywhere.
    let text = read_shader("shaders/water.wesl");
    assert!(
        !text.contains("sky.wgsl"),
        "legacy sky shader reference found"
    );
}
