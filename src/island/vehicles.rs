//! Cars from the donor (`assets/models/cars/*.glb`), parked along the city streets.
//!
//! The three Blender-made body styles (classic saloon, wedge, modern saloon) share one
//! palette texture; each instance gets a copied palette material with its paint row
//! filled in, exactly like the donor's traffic code. Parked cars are parented to the
//! city root so they scale and move with the procedural city.

use bevy::{
    asset::RenderAssetUsages,
    image::{ImageSampler, ImageSamplerDescriptor},
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
    world_serialization::{WorldAsset, WorldAssetRoot, WorldInstanceReady},
};

use crate::config::SetupSet;
use crate::island::CityRoot;
use crate::island::terrain::assets_dir;
use crate::plan::{CityPlan, RoadKind};
use crate::util::rng::Rng;

pub struct VehiclesPlugin;

impl Plugin for VehiclesPlugin {
    fn build(&self, app: &mut App) {
        // Check --no-cars CLI flag: skip parked cars for maximum FPS.
        let no_cars = app
            .world()
            .get_resource::<crate::dev::DevOptions>()
            .map(|o| o.no_cars)
            .unwrap_or(false);
        if no_cars {
            info!("vehicles: disabled via --no-cars flag");
            return;
        }
        app.add_systems(Startup, load_cars.in_set(SetupSet::Materials))
            .add_systems(Startup, spawn_parked_cars.in_set(SetupSet::Props));
    }
}

/// Body styles as exported by the donor's Blender script.
const KINDS: [&str; 3] = ["classic", "wedge", "modern"];
/// Paint columns of the palette's first row.
const PAINTS: [&str; 8] = [
    "white", "beige", "silver", "cherry", "blue", "green", "black", "sky",
];
const PAINT_WEIGHTS: [f32; 8] = [3.0, 1.5, 3.0, 1.2, 1.0, 1.0, 1.5, 0.6];

struct KindAssets {
    scene: Handle<WorldAsset>,
}

#[derive(Resource)]
struct CarAssets {
    kinds: Vec<KindAssets>,
    paints: Vec<Handle<StandardMaterial>>,
}

#[derive(Component)]
struct ParkedCar {
    paint: usize,
}

fn load_cars(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    let kinds = KINDS
        .iter()
        .map(|key| KindAssets {
            scene: asset_server
                .load(GltfAssetLabel::Scene(0).from_asset(format!("models/cars/{key}.glb"))),
        })
        .collect();
    let colour = image::open(assets_dir().join("textures/cars/palette.png"))
        .expect("car palette")
        .to_rgba8();
    let mr = image::open(assets_dir().join("textures/cars/palette_mr.png"))
        .expect("car palette_mr")
        .to_rgba8();
    let paints = (0..PAINTS.len() as u32)
        .map(|col| {
            materials.add(StandardMaterial {
                base_color_texture: Some(images.add(paint_image(
                    &colour,
                    col,
                    TextureFormat::Rgba8UnormSrgb,
                ))),
                metallic_roughness_texture: Some(images.add(paint_image(
                    &mr,
                    col,
                    TextureFormat::Rgba8Unorm,
                ))),
                metallic: 1.0,
                perceptual_roughness: 1.0,
                ..default()
            })
        })
        .collect();
    commands.insert_resource(CarAssets { kinds, paints });
}

fn paint_image(src: &image::RgbaImage, col: u32, format: TextureFormat) -> Image {
    let mut img = src.clone();
    let cell = img.width() / 8;
    let swatch = *src.get_pixel(col * cell + cell / 2, cell / 2);
    for y in 0..cell {
        for x in 0..img.width() {
            img.put_pixel(x, y, swatch);
        }
    }
    let mut image = Image::new(
        Extent3d {
            width: img.width(),
            height: img.height(),
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        img.into_raw(),
        format,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor::nearest());
    image
}

fn weighted(weights: &[f32], r: f32) -> usize {
    let mut x = r * weights.iter().sum::<f32>();
    for (i, w) in weights.iter().enumerate() {
        x -= w;
        if x <= 0.0 {
            return i;
        }
    }
    weights.len() - 1
}

fn spawn_parked_cars(
    mut commands: Commands,
    assets: Option<Res<CarAssets>>,
    plan: Res<CityPlan>,
    root: Option<Res<CityRoot>>,
) {
    let (Some(assets), Some(root)) = (assets, root) else {
        return;
    };
    let mut rng = Rng::new(0xC0FF_EE12_3456_789A);
    let mut count = 0usize;

    for road in &plan.roads {
        if road.kind == RoadKind::Dirt || road.width < 6.0 {
            continue;
        }
        let horiz = road.horizontal();
        let (s0, s1, perp) = if horiz {
            (road.a.x.min(road.b.x), road.a.x.max(road.b.x), road.a.y)
        } else {
            (road.a.y.min(road.b.y), road.a.y.max(road.b.y), road.a.x)
        };
        let mut s = s0 + 9.0 + rng.range(0.0, 8.0);
        while s + 8.0 < s1 - 6.0 && count < 46 {
            if rng.chance(0.42) {
                // Park on the right-hand side of the lane, facing along the road.
                let side = if rng.chance(0.5) { 1.0f32 } else { -1.0 };
                let lane = road.width * 0.5 - 2.0;
                let (x, z) = if horiz {
                    (s, perp + side * lane)
                } else {
                    (perp + side * lane, s)
                };
                let (dx, dz) = if horiz { (side, 0.0) } else { (0.0, side) };
                // Model faces +X; yaw so +X points along (dx, dz).
                let yaw = (-dz).atan2(dx);
                let kind = rng.range_i32(0, KINDS.len() as i32 - 1) as usize;
                let paint = weighted(&PAINT_WEIGHTS, rng.unit());
                commands
                    .spawn((
                        Name::new(format!("ParkedCar_{}", KINDS[kind])),
                        ParkedCar { paint },
                        WorldAssetRoot(assets.kinds[kind].scene.clone()),
                        Transform::from_xyz(x, 0.04, z).with_rotation(Quat::from_rotation_y(yaw)),
                        Visibility::default(),
                        ChildOf(root.0),
                    ))
                    .observe(on_car_ready);
                count += 1;
            }
            s += rng.range(20.0, 38.0);
        }
    }
    info!("parked cars: {count}");
}

fn on_car_ready(
    ready: On<WorldInstanceReady>,
    mut commands: Commands,
    assets: Res<CarAssets>,
    cars: Query<&ParkedCar>,
    children: Query<&Children>,
    meshes: Query<(), With<Mesh3d>>,
) {
    let Ok(car) = cars.get(ready.entity) else {
        return;
    };
    let material = assets.paints[car.paint].clone();
    for child in children.iter_descendants(ready.entity) {
        if meshes.contains(child) {
            commands
                .entity(child)
                .insert(MeshMaterial3d(material.clone()));
        }
    }
}
