//! Water animation: the river's normal map drifts, the fountain basins get a
//! slowly rotating ripple and the fountain jets shimmer.
//!
//! Runs after `lighting::update_environment` so the jet emissive values
//! computed for the current time of day can be modulated here.

use bevy::math::Affine2;
use bevy::prelude::*;

use crate::city::materials::CityMaterials;

pub fn animate_water(
    time: Res<Time>,
    mut std_mats: ResMut<Assets<StandardMaterial>>,
    mats: Res<CityMaterials>,
    mut last_update: Local<f32>,
) {
    // Throttle material UV updates to 15 Hz — the visual difference is
    // imperceptible, and it saves per-frame material uploads.
    *last_update += time.delta_secs();
    if *last_update < 1.0 / 15.0 {
        return;
    }
    *last_update = 0.0;

    let t = time.elapsed_secs();

    // River: slide the tiling normal map so the surface appears to flow.
    if let Some(mut m) = std_mats.get_mut(&mats.water) {
        m.uv_transform = Affine2::from_translation(Vec2::new(t * 0.035, t * 0.012));
    }

    // Fountain basins: tile the ripple normal map twice, slowly rotating & drifting.
    if let Some(mut m) = std_mats.get_mut(&mats.pool_water) {
        m.uv_transform = Affine2::from_scale_angle_translation(
            Vec2::splat(2.0),
            t * 0.05,
            Vec2::new(t * 0.03, t * 0.02),
        );
    }

    // Pond: calm water, slow gentle drift (no rotation).
    if let Some(mut m) = std_mats.get_mut(&mats.pond_water) {
        m.uv_transform = Affine2::from_scale_angle_translation(
            Vec2::splat(1.5),
            0.0,
            Vec2::new(t * 0.008, t * 0.005),
        );
    }

    // Fountain jets: gentle brightness pulse ("boiling" water).
    let pulse = 0.84 + 0.16 * (t * 5.2).sin();
    if let Some(mut m) = std_mats.get_mut(&mats.jet) {
        let e = m.emissive;
        m.emissive = LinearRgba::rgb(e.red * pulse, e.green * pulse, e.blue * pulse);
    }
}
