//! The island: terrain from SlavaDobro/Game (`height.bin`), shallow-water simulation
//! (`water.wesl`), photorealistic ground material (`terrain.wesl`), physical sky,
//! glTF vegetation/cars and the industrial outskirts of the city.
//!
//! Coordinate systems
//! ------------------
//! * Donor grid space: 257×257 vertices, 4 m cells, map `[-512, 512]`, sea level `0`.
//! * Render space: donor heights minus [`CITY_ELEV`], so the flattened city plateau
//!   (donor height [`CITY_ELEV`]) lies at `y = 0` and the sea at `y = -CITY_ELEV`.
//!   All existing procedural city meshes are built at `y = 0` and parented under
//!   [`CityRoot`], which places and scales the city on the plateau.
//! * Industrial pad: a second flattened plateau south-east of the city, at the same
//!   render height `y = 0`.

pub mod environment;
pub mod industry;
pub mod terrain;
pub mod terrain_material;
pub mod vehicles;
pub mod water;

use bevy::prelude::*;

use crate::config::SetupSet;

// ---------------------------------------------------------------------------
// Placement of the city and the industrial outskirts (render/world space)
// ---------------------------------------------------------------------------

/// Horizontal scale applied to the procedural city so it fits the island's eastern valley.
pub const CITY_SCALE: f32 = 0.68;
/// World-space X/Z of the city plan origin (river centre at x = 0).
pub const CITY_X: f32 = 190.0;
pub const CITY_Z: f32 = 80.0;
/// Donor height of the flattened city plateau == render y 0.
pub const CITY_ELEV: f32 = 14.0;

/// Industrial pad (render/world space, flat at y = 0), south-east of the city.
pub const IND_X0: f32 = 160.0;
pub const IND_X1: f32 = 368.0;
pub const IND_Z0: f32 = 266.0;
pub const IND_Z1: f32 = 388.0;

/// The parent entity of every procedural city mesh (translation + uniform scale).
#[derive(Resource, Clone, Copy, Debug)]
pub struct CityRoot(pub Entity);

pub struct IslandPlugin;

impl Plugin for IslandPlugin {
    fn build(&self, app: &mut App) {
        // City parent: every procedural city mesh is authored in the old plan coordinates
        // (plateau at y = 0) and placed/scaled onto the island plateau through this entity.
        let root = app
            .world_mut()
            .spawn((
                Name::new("CityRoot"),
                Transform::from_xyz(CITY_X, 0.0, CITY_Z).with_scale(Vec3::splat(CITY_SCALE)),
                GlobalTransform::default(),
                Visibility::default(),
            ))
            .id();
        let heightmap = terrain::Heightmap::load();
        let water = water::WaterSim::load_and_warm(&heightmap);
        app.insert_resource(CityRoot(root))
            .insert_resource(heightmap)
            .insert_resource(water)
            .add_plugins((
                MaterialPlugin::<terrain_material::TerrainMaterial>::default(),
                MaterialPlugin::<water::WaterMaterial>::default(),
            ))
            .add_systems(
                Startup,
                (terrain::spawn_terrain, water::spawn_water).in_set(SetupSet::Terrain),
            )
            .add_systems(
                Update,
                (
                    water::simulate,
                    water::update_water_mesh,
                    water::update_water_lighting,
                )
                    .chain(),
            )
            .add_plugins((
                environment::IslandEnvPlugin,
                industry::IndustryPlugin,
                vehicles::VehiclesPlugin,
            ));
    }
}

// ---------------------------------------------------------------------------
// Plateau shaping helpers (donor grid space)
// ---------------------------------------------------------------------------

#[inline]
pub fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Signed distance to a rounded rectangle (negative inside).
fn rounded_rect_sdf(p: Vec2, center: Vec2, half: Vec2, radius: f32) -> f32 {
    let q = (p - center).abs() - half + Vec2::splat(radius);
    q.max(Vec2::ZERO).length() + q.x.max(q.y).min(0.0) - radius
}

/// 1 inside the flattened city/industrial plateau, fading to 0 over `falloff` metres.
pub fn plateau_mask(p: Vec2) -> f32 {
    // City footprint: plan spans roughly local x ±265, z ±230 around the origin;
    // add a little margin so all streets and parks sit on flat ground.
    let city = rounded_rect_sdf(
        p,
        Vec2::new(CITY_X, CITY_Z),
        Vec2::new(268.0 * CITY_SCALE + 12.0, 232.0 * CITY_SCALE + 12.0),
        36.0,
    );
    let ind = rounded_rect_sdf(
        p,
        Vec2::new((IND_X0 + IND_X1) * 0.5, (IND_Z0 + IND_Z1) * 0.5),
        Vec2::new((IND_X1 - IND_X0) * 0.5 + 6.0, (IND_Z1 - IND_Z0) * 0.5 + 6.0),
        16.0,
    );
    // A connecting corridor along the access road keeps the slope gentle.
    let corridor = rounded_rect_sdf(p, Vec2::new(277.0, 250.0), Vec2::new(18.0, 40.0), 8.0);
    let d = city.min(ind).min(corridor);
    1.0 - smoothstep(0.0, 58.0, d)
}

/// True if `p` (world XZ) is inside the city streets/buildings area (used to keep
/// donor trees from growing through the city and the industrial pad).
pub fn is_built_up(p: Vec2) -> bool {
    let city = rounded_rect_sdf(
        p,
        Vec2::new(CITY_X, CITY_Z),
        Vec2::new(268.0 * CITY_SCALE + 6.0, 232.0 * CITY_SCALE + 6.0),
        36.0,
    );
    let ind = rounded_rect_sdf(
        p,
        Vec2::new((IND_X0 + IND_X1) * 0.5, (IND_Z0 + IND_Z1) * 0.5),
        Vec2::new(
            (IND_X1 - IND_X0) * 0.5 + 10.0,
            (IND_Z1 - IND_Z0) * 0.5 + 10.0,
        ),
        16.0,
    );
    city.min(ind) < 0.0 || (p.x - 277.0).abs() < 10.0 && p.y > 205.0 && p.y < 275.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plateaus_are_built_up_and_sea_is_not() {
        assert!(is_built_up(Vec2::new(CITY_X, CITY_Z)));
        assert!(is_built_up(Vec2::new(
            (IND_X0 + IND_X1) * 0.5,
            (IND_Z0 + IND_Z1) * 0.5
        )));
        assert!(!is_built_up(Vec2::new(-400.0, -400.0)));
        assert!(!is_built_up(Vec2::new(900.0, 900.0)));
    }

    #[test]
    fn plateau_mask_is_one_inside_and_fades_outside() {
        assert_eq!(plateau_mask(Vec2::new(CITY_X, CITY_Z)), 1.0);
        assert_eq!(plateau_mask(Vec2::new(-450.0, -450.0)), 0.0);
    }

    #[test]
    fn smoothstep_has_expected_endpoints() {
        assert_eq!(smoothstep(2.0, 4.0, 1.0), 0.0);
        assert_eq!(smoothstep(2.0, 4.0, 3.0), 0.5);
        assert_eq!(smoothstep(2.0, 4.0, 5.0), 1.0);
    }
}
