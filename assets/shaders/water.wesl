// Water surface for «Долина».
//
// Inputs from the simulation (see src/water.rs):
//   uv.x  — water depth in meters
//   uv_b  — flow velocity in m/s (world x, z)
// Ripples are procedural noise advected along the flow with the two-phase flow-map technique,
// so fast water visibly streams downhill and still water only shimmers.

import bevy_pbr::render::{
    pbr_fragment::pbr_input_from_standard_material,
    forward_io::{VertexOutput, FragmentOutput},
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
    mesh_view_bindings::globals,
};

struct WaterParams {
    shallow: vec4<f32>,
    deep: vec4<f32>,
    // x: ripple scale, y: ripple strength, z: foam amount, w: unused.
    params: vec4<f32>,
    // rgb: sky reflection tint from the CPU (day blue / sunset orange / night dark).
    sky_tint: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> water: WaterParams;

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

// Value noise with its analytic gradient: (value, d/dx, d/dy). One evaluation
// replaces three finite-difference samples of `waves`.
fn value_noise_grad(p: vec2<f32>) -> vec3<f32> {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let du = 6.0 * f * (1.0 - f);
    let a = hash(i);
    let b = hash(i + vec2<f32>(1.0, 0.0));
    let c = hash(i + vec2<f32>(0.0, 1.0));
    let d = hash(i + vec2<f32>(1.0, 1.0));
    let k1 = b - a;
    let k2 = c - a;
    let k3 = a - b - c + d;
    let v = a + k1 * u.x + k2 * u.y + k3 * u.x * u.y;
    let gx = (k1 + k3 * u.y) * du.x;
    let gy = (k2 + k3 * u.x) * du.y;
    return vec3<f32>(v, gx, gy);
}

// Analytic gradient of the same rotated-octave wave field as `waves`.
fn wave_slope(p: vec2<f32>, t: f32) -> vec2<f32> {
    var sum = vec2<f32>(0.0);
    var amp = 0.5;
    var q = p;
    // 3 octaves (was 4): reduces fragment cost by 25% with minimal
    // visual impact on the GTX 1060 target hardware.
    for (var k = 0; k < 3; k++) {
        let n = value_noise_grad(q + vec2<f32>(t * 0.35, -t * 0.27) * f32(k + 1));
        // Gradient in the unrotated domain: transpose of the rotation matrix.
        let g = vec2<f32>(1.6 * n.y + 1.2 * n.z, -1.2 * n.y + 1.6 * n.z);
        sum += amp * g;
        q = vec2<f32>(q.x * 1.6 - q.y * 1.2, q.x * 1.2 + q.y * 1.6);
        amp *= 0.5;
    }
    return sum;
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var pbr_input = pbr_input_from_standard_material(in, is_front);

    let t = globals.time;
    let depth = max(in.uv.x, 0.0);
    let flow = in.uv_b;
    let speed = length(flow);
    let world = in.world_position.xz;
    let scale = water.params.x;

    // Two-phase flow map: two copies of the ripples slide along the flow, each fading out
    // before it stretches too far, offset by half a cycle so the sum never pops.
    let cycle = 1.6;
    let phase0 = fract(t / cycle);
    let phase1 = fract(t / cycle + 0.5);
    let w0 = 1.0 - abs(1.0 - 2.0 * phase0);
    let w1 = 1.0 - w0;
    let p = world * scale;
    let slope0 = wave_slope(p - flow * scale * phase0 * cycle, t);
    let slope1 = wave_slope(p - flow * scale * phase1 * cycle + vec2<f32>(0.37, 0.71), t);
    // Faster water is choppier.
    let strength = water.params.y * (0.4 + min(speed, 3.0) * 0.3);
    let slope = (slope0 * w0 + slope1 * w1) * strength;

    let n = normalize(in.world_normal + vec3<f32>(-slope.x, 0.0, -slope.y) * 0.22);
    pbr_input.N = n;
    pbr_input.world_normal = n;

    // Depth tint and transparency: shallow water shows the bed, deep water turns blue.
    let deep_mix = 1.0 - exp(-depth * 0.45);
    var color = mix(water.shallow.rgb, water.deep.rgb, deep_mix);
    var alpha = mix(0.45, 0.93, 1.0 - exp(-depth * 0.8));
    // Fade out right at the shoreline.
    alpha *= smoothstep(0.02, 0.25, depth);

    // Foam: where the river runs fast, and a thin line along the shore.
    let foam_noise = value_noise(p * 3.0 - flow * t * scale * 2.0);
    let rapid = smoothstep(2.2, 4.0, speed);
    let shore = (1.0 - smoothstep(0.05, 0.45, depth)) * step(0.02, depth);
    let foam = clamp((rapid * 0.8 + shore * 0.35) * smoothstep(0.45, 0.85, foam_noise), 0.0, 1.0)
        * water.params.z;
    color = mix(color, vec3<f32>(0.92, 0.95, 0.97), foam);
    alpha = max(alpha, foam * smoothstep(0.02, 0.1, depth));

    pbr_input.material.base_color = vec4<f32>(color, alpha);
    pbr_input.material.perceptual_roughness = mix(0.16, 0.6, foam);

    var out: FragmentOutput;
    out.color = apply_pbr_lighting(pbr_input);

    // Sky reflection grows at grazing angles (Fresnel). The tint comes from the
    // CPU: blue by day, warm at sunrise/sunset, dark at night.
    let fresnel = pow(1.0 - clamp(dot(pbr_input.N, pbr_input.V), 0.0, 1.0), 4.0);
    let sky = water.sky_tint.rgb;
    out.color = vec4<f32>(mix(out.color.rgb, sky, fresnel * 0.6 * (1.0 - foam)), alpha);

    out.color = main_pass_post_lighting_processing(pbr_input, out.color);
    return out;
}
