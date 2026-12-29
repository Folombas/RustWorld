// Terrain surface for «Долина»: photographic texture layers blended per pixel.
//
// Layers in the texture arrays: 0 grass, 1 earth, 2 rock, 3 sand, 4 snow (see src/terrain_material.rs).
// Vertex color: r = beach sand, g = earthworks (ground reshaped by roads), b = river/sea bed.
// Rock and snow are chosen here from slope and altitude.

import bevy_pbr::render::{
    pbr_fragment::pbr_input_from_standard_material,
    forward_io::{VertexOutput, FragmentOutput},
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
};

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var albedo_tex: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var albedo_smp: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var normal_tex: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(103) var normal_smp: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(104) var arm_tex: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(105) var arm_smp: sampler;

const GRASS: i32 = 0;
const EARTH: i32 = 1;
const ROCK: i32 = 2;
const SAND: i32 = 3;
const SNOW: i32 = 4;

struct Surface {
    albedo: vec3<f32>,
    // Normal in "ground tangent space": x along +X, y along -Z, z up the surface normal.
    normal: vec3<f32>,
    ao: f32,
    roughness: f32,
}

fn hash(p: vec2<f32>) -> f32 {
    let q = fract(p * vec2<f32>(123.34, 456.21));
    let r = q + dot(q, q + 45.32);
    return fract(r.x * r.y);
}

fn value_noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let a = hash(i);
    let b = hash(i + vec2<f32>(1.0, 0.0));
    let c = hash(i + vec2<f32>(0.0, 1.0));
    let d = hash(i + vec2<f32>(1.0, 1.0));
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

fn fbm(p: vec2<f32>) -> f32 {
    // 2 octaves (was 3): reduces fragment cost by ~33% with minimal
    // visual impact on the GTX 1060 target hardware.
    return value_noise(p) * 0.65 + value_noise(p * 2.13 + 17.0) * 0.35;
}

fn unpack_normal(c: vec3<f32>) -> vec3<f32> {
    return normalize(c * 2.0 - 1.0);
}

// A layer projected from above. Two samples at different scales and angles hide the repetition:
// the fine one gives detail, the coarse one breaks up the pattern.
fn planar(layer: i32, xz: vec2<f32>, tile: f32, dx: vec2<f32>, dy: vec2<f32>) -> Surface {
    let uv1 = xz / tile;
    let rot = mat2x2<f32>(0.8, 0.6, -0.6, 0.8);
    let k = 1.0 / (tile * 3.7);
    let uv2 = rot * xz * k + vec2<f32>(0.31, 0.77);
    // Albedo is sampled at both scales to break up repetition; normals and
    // AO/roughness only at the fine scale (saves 2 texture fetches per layer).
    let a1 = textureSampleGrad(albedo_tex, albedo_smp, uv1, layer, dx / tile, dy / tile).rgb;
    let a2 = textureSampleGrad(albedo_tex, albedo_smp, uv2, layer, rot * dx * k, rot * dy * k).rgb;
    let n1 = unpack_normal(textureSampleGrad(normal_tex, normal_smp, uv1, layer, dx / tile, dy / tile).rgb);
    let r1 = textureSampleGrad(arm_tex, arm_smp, uv1, layer, dx / tile, dy / tile).rgb;
    var s: Surface;
    s.albedo = mix(a1, a2, 0.4);
    s.normal = n1;
    s.ao = r1.r;
    s.roughness = r1.g;
    return s;
}

fn mix_surface(a: Surface, b: Surface, t: f32) -> Surface {
    var s: Surface;
    s.albedo = mix(a.albedo, b.albedo, t);
    s.normal = mix(a.normal, b.normal, t);
    s.ao = mix(a.ao, b.ao, t);
    s.roughness = mix(a.roughness, b.roughness, t);
    return s;
}

// Sharper, more natural transitions: the layer with the stronger texture "height" (brightness
// as a proxy) wins first, so sand fills the gaps between grass blades instead of fading.
fn height_blend(base: Surface, top: Surface, w: f32) -> f32 {
    let hb = dot(base.albedo, vec3<f32>(0.33));
    let ht = dot(top.albedo, vec3<f32>(0.33));
    return clamp((w - 0.5) * 2.5 + 0.5 + (ht - hb) * 1.2 * w * (1.0 - w) * 4.0, 0.0, 1.0);
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var pbr_input = pbr_input_from_standard_material(in, is_front);

    let world = in.world_position.xyz;
    let xz = world.xz;
    let dx = dpdx(xz);
    let dy = dpdy(xz);
    // Derivatives must be taken in uniform control flow, before any branch.
    let dworld_x = dpdx(world);
    let dworld_y = dpdy(world);
    let geo_n = normalize(in.world_normal);
    let slope = 1.0 - geo_n.y;
    let weights = in.color;

    // Deep underwater bed: seen through nearly opaque sea, so skip the full land
    // stack (grass/earth/sand/rock/snow) and shade one cheap albedo sample.
    if weights.b > 0.9 {
        let mud = textureSampleGrad(albedo_tex, albedo_smp, xz / 9.0, SAND, dx / 9.0, dy / 9.0).rgb;
        pbr_input.material.base_color = vec4<f32>(mud * vec3<f32>(0.22, 0.20, 0.17), 1.0);
        pbr_input.material.perceptual_roughness = 0.55;
        pbr_input.N = geo_n;
        var bed_out: FragmentOutput;
        bed_out.color = apply_pbr_lighting(pbr_input);
        bed_out.color = main_pass_post_lighting_processing(pbr_input, bed_out.color);
        return bed_out;
    }

    let n_low = fbm(xz * 0.012);
    let n_mid = fbm(xz * 0.06 + 31.0);

    // Base: meadow grass, darker and drier with altitude, with large patches of colour variation.
    var s = planar(GRASS, xz, 3.0, dx, dy);
    // The grass photo is a leaf-strewn lawn; keep its detail (brightness and relief) and give it
    // a living colour: lush green in the lowlands, drier olive patches, darker up the slopes.
    let detail = dot(s.albedo, vec3<f32>(0.299, 0.587, 0.114)) / 0.24;
    let lush = vec3<f32>(0.085, 0.16, 0.035);
    let dry = vec3<f32>(0.17, 0.19, 0.07);
    var green = mix(lush, dry, smoothstep(0.35, 0.8, n_low));
    green = mix(green, vec3<f32>(0.07, 0.11, 0.04), smoothstep(1.0, 31.0, world.y));
    s.albedo = mix(s.albedo * 0.5, green * detail, 0.85);
    // Mid-scale clumps (a few meters) are what reads as "grass" from city-builder height:
    // the photo's own detail averages out at that distance.
    let clumps = fbm(xz * 0.35 + 5.0) * 0.6 + fbm(xz * 0.11 - 3.0) * 0.4;
    s.albedo *= mix(0.72, 1.22, clumps);

    // Earthworks along roads, plus bare patches where the meadow thins out.
    let bare = smoothstep(0.80, 0.96, n_mid) * 0.5;
    let w_earth = max(weights.g, bare);
    if w_earth > 0.001 {
        let earth = planar(EARTH, xz, 3.5, dx, dy);
        s = mix_surface(s, earth, height_blend(s, earth, w_earth));
    }

    // Beaches, banks and the shallow river/sea bed. Explicit gradients make the
    // texture samples valid inside these branches.
    if weights.r > 0.001 || weights.b > 0.001 {
        let sand = planar(SAND, xz, 9.0, dx, dy);
        if weights.r > 0.001 {
            s = mix_surface(s, sand, height_blend(s, sand, weights.r));
        }
        if weights.b > 0.001 {
            // Dark wet mud: cheap approximation of sand/earth mix under water.
            var bed = sand;
            bed.albedo *= vec3<f32>(0.31, 0.27, 0.24);
            bed.roughness = 0.35;
            s = mix_surface(s, bed, weights.b);
        }
    }

    // Rock on steep ground and high in the mountains, projected from three sides.
    let w_rock = max(
        smoothstep(0.2, 0.36, slope + (n_mid - 0.5) * 0.14),
        smoothstep(28.0, 44.0, world.y + (n_low - 0.5) * 16.0),
    );
    var rock_albedo = vec3<f32>(0.0);
    var rock_n = geo_n;
    var rock_ao = 1.0;
    var rock_rough = 0.8;
    if w_rock > 0.001 {
        var w = pow(abs(geo_n), vec3<f32>(4.0));
        w = w / (w.x + w.y + w.z);
        let tile = 26.0;
        let wp = world / tile;
        let dpx = dworld_x / tile;
        let dpy = dworld_y / tile;
        let ax = textureSampleGrad(albedo_tex, albedo_smp, wp.zy, ROCK, dpx.zy, dpy.zy).rgb;
        let ay = textureSampleGrad(albedo_tex, albedo_smp, wp.xz, ROCK, dpx.xz, dpy.xz).rgb;
        let az = textureSampleGrad(albedo_tex, albedo_smp, wp.xy, ROCK, dpx.xy, dpy.xy).rgb;
        rock_albedo = ax * w.x + ay * w.y + az * w.z;
        var tx = unpack_normal(textureSampleGrad(normal_tex, normal_smp, wp.zy, ROCK, dpx.zy, dpy.zy).rgb);
        var ty = unpack_normal(textureSampleGrad(normal_tex, normal_smp, wp.xz, ROCK, dpx.xz, dpy.xz).rgb);
        var tz = unpack_normal(textureSampleGrad(normal_tex, normal_smp, wp.xy, ROCK, dpx.xy, dpy.xy).rgb);
        // Whiteout blend: each projection's normal is reoriented onto the surface normal.
        tx = vec3<f32>(tx.xy + geo_n.zy, abs(tx.z) * geo_n.x);
        ty = vec3<f32>(ty.xy + geo_n.xz, abs(ty.z) * geo_n.y);
        tz = vec3<f32>(tz.xy + geo_n.xy, abs(tz.z) * geo_n.z);
        rock_n = normalize(tx.zyx * w.x + ty.xzy * w.y + tz.xyz * w.z);
        let rx = textureSampleGrad(arm_tex, arm_smp, wp.zy, ROCK, dpx.zy, dpy.zy).rgb;
        let ry = textureSampleGrad(arm_tex, arm_smp, wp.xz, ROCK, dpx.xz, dpy.xz).rgb;
        let rz = textureSampleGrad(arm_tex, arm_smp, wp.xy, ROCK, dpx.xy, dpy.xy).rgb;
        let r = rx * w.x + ry * w.y + rz * w.z;
        rock_ao = r.r;
        rock_rough = r.g;
    }

    // Ground-space normal of the planar layers to world space.
    let t = normalize(vec3<f32>(1.0, 0.0, 0.0) - geo_n * geo_n.x);
    let b = cross(geo_n, t);
    let planar_n = normalize(t * s.normal.x + b * s.normal.y + geo_n * s.normal.z);

    var albedo = mix(s.albedo, rock_albedo, w_rock);
    var n = normalize(mix(planar_n, rock_n, w_rock));
    var ao = mix(s.ao, rock_ao, w_rock);
    var roughness = mix(s.roughness, rock_rough, w_rock);

    // Snow settles on the high, gentler ground.
    let w_snow = smoothstep(54.0, 66.0, world.y + (n_mid - 0.5) * 10.0) * (1.0 - smoothstep(0.4, 0.65, slope));
    if w_snow > 0.001 {
        let snow = planar(SNOW, xz, 4.0, dx, dy);
        let snow_n = normalize(t * snow.normal.x + b * snow.normal.y + geo_n * snow.normal.z);
        albedo = mix(albedo, snow.albedo, w_snow);
        n = normalize(mix(n, snow_n, w_snow));
        ao = mix(ao, snow.ao, w_snow);
        roughness = mix(roughness, snow.roughness, w_snow);
    }

    pbr_input.material.base_color = vec4<f32>(albedo, 1.0);
    pbr_input.material.perceptual_roughness = roughness;
    pbr_input.diffuse_occlusion *= vec3<f32>(ao);
    pbr_input.N = n;

    var out: FragmentOutput;
    out.color = apply_pbr_lighting(pbr_input);
    out.color = main_pass_post_lighting_processing(pbr_input, out.color);
    return out;
}
