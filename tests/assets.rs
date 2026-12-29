//! Asset contract tests: every file the game needs must exist, be non-empty,
//! and (for binary grids) carry the expected magic and header.
//!
//! These tests guard against accidental deletion or corruption of assets,
//! which would otherwise surface as a panic at game startup.

use std::path::{Path, PathBuf};

/// Repository root (CARGO_MANIFEST_DIR) + assets folder.
fn assets_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("assets")
}

fn require_file(rel: &str) -> PathBuf {
    let path = assets_dir().join(rel);
    assert!(path.is_file(), "required asset missing: {}", path.display());
    let len = std::fs::metadata(&path)
        .unwrap_or_else(|e| panic!("cannot stat {}: {e}", path.display()))
        .len();
    assert!(len > 0, "required asset is empty: {}", path.display());
    path
}

#[test]
fn terrain_grids_exist_with_valid_headers() {
    for (rel, magic) in [
        ("terrain/height.bin", &b"DLHM"[..]),
        ("terrain/water.bin", &b"DLWD"[..]),
    ] {
        let path = require_file(rel);
        let bytes = std::fs::read(&path).expect("read failed");
        assert!(bytes.len() >= 12, "{rel}: truncated header");
        assert_eq!(&bytes[0..4], magic, "{rel}: wrong magic");
        let side = u32::from_le_bytes(bytes[4..8].try_into().unwrap());
        let cell = f32::from_le_bytes(bytes[8..12].try_into().unwrap());
        assert_eq!(side, 257, "{rel}: unexpected grid side {side}");
        assert!((cell - 4.0).abs() < 1e-3, "{rel}: unexpected cell {cell}");
        let expected = 12 + side as usize * side as usize * 4;
        assert_eq!(bytes.len(), expected, "{rel}: truncated grid data");
    }
}

#[test]
fn models_and_shaders_exist() {
    for rel in [
        "models/trees.glb",
        "models/hero.glb",
        "models/pigeon.glb",
        "models/duck.glb",
        "models/rat.glb",
        "models/dog.glb",
        "models/cat.glb",
        "models/lamps/city_street_lamp.glb",
        "models/lamps/park_lantern.glb",
        "models/cars/classic.glb",
        "models/cars/modern.glb",
        "models/cars/wedge.glb",
        "shaders/terrain.wesl",
        "shaders/water.wesl",
        "terrain/springs.txt",
    ] {
        require_file(rel);
    }
}

#[test]
fn glb_models_have_valid_magic() {
    for rel in [
        "models/hero.glb",
        "models/pigeon.glb",
        "models/duck.glb",
        "models/rat.glb",
        "models/dog.glb",
        "models/cat.glb",
        "models/lamps/city_street_lamp.glb",
        "models/lamps/park_lantern.glb",
    ] {
        let path = require_file(rel);
        let bytes = std::fs::read(&path).expect("read failed");
        assert!(bytes.len() >= 12, "{rel}: truncated GLB header");
        assert_eq!(&bytes[0..4], b"glTF", "{rel}: wrong magic (expected glTF)");
        let version = u32::from_le_bytes(bytes[4..8].try_into().unwrap());
        assert_eq!(version, 2, "{rel}: expected glTF version 2, got {version}");
    }
}

#[test]
fn audio_tracks_exist() {
    // Placeholder ambient loops for the 4 day phases (OGG Vorbis).
    for rel in [
        "audio/suno/morning.ogg",
        "audio/suno/day.ogg",
        "audio/suno/evening.ogg",
        "audio/suno/night.ogg",
    ] {
        let path = require_file(rel);
        let bytes = std::fs::read(&path).expect("read failed");
        // OGG Vorbis magic: "OggS"
        assert!(bytes.len() >= 4, "{rel}: truncated OGG header");
        assert_eq!(&bytes[0..4], b"OggS", "{rel}: wrong magic (expected OggS)");
    }
}

#[test]
fn photo_textures_exist() {
    // One diff/normal/ARM triple per material family used by the terrain shader.
    for family in [
        "aerial_rocks_02",
        "asphalt_02",
        "coast_sand_01",
        "dirt_floor",
        "leafy_grass",
        "snow_02",
    ] {
        for map in ["diff", "nor_gl", "arm"] {
            require_file(&format!("textures/{family}/{map}.jpg"));
        }
    }
}

#[test]
fn fonts_exist() {
    require_file("fonts/DejaVuSans.ttf");
    require_file("fonts/DejaVuSans-Bold.ttf");
}
