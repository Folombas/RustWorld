// RustWorld zenith sky — self-contained raw WGSL.
//
// Bevy 0.20 renders this material with its standard forward vertex shader,
// whose only output we need is `@location(0) world_position`. The material
// uniform lives in bind group 3, binding 0.

struct SkyUniform {
    zenith: vec4<f32>,
    horizon: vec4<f32>,
    ground: vec4<f32>,
    sun_color: vec4<f32>,
    cloud_lit: vec4<f32>,
    cloud_shadow: vec4<f32>,
    // xyz = unit direction *towards* the sun, w = sun visibility (0..1)
    sun_dir: vec4<f32>,
    // xyz = unit direction *towards* the moon, w = moon visibility (0..1)
    moon_dir: vec4<f32>,
    // x = cloud time, y = star strength, z = sunset band weight, w = night factor
    params: vec4<f32>,
    camera_pos: vec4<f32>,
};

@group(3) @binding(0) var<uniform> sky: SkyUniform;

struct SkyIn {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) world_position: vec4<f32>,
};

fn hash21(p: vec2<f32>) -> f32 {
    var p3 = fract(vec3<f32>(p.x, p.y, p.x) * 0.1031);
    p3 += dot(p3, vec3<f32>(p3.y, p3.z, p3.x) + 33.33);
    return fract((p3.x + p3.y) * p3.z);
}

fn vnoise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let a = hash21(i);
    let b = hash21(i + vec2<f32>(1.0, 0.0));
    let c = hash21(i + vec2<f32>(0.0, 1.0));
    let d = hash21(i + vec2<f32>(1.0, 1.0));
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

fn fbm5(p_in: vec2<f32>) -> f32 {
    var p = p_in;
    var sum = 0.0;
    var amp = 0.5;
    for (var i = 0; i < 5; i = i + 1) {
        sum += amp * vnoise(p);
        p = p * 2.03 + vec2<f32>(17.3, 9.1);
        amp *= 0.5;
    }
    return sum;
}

fn stars(dir: vec3<f32>, time: f32) -> vec3<f32> {
    let az = atan2(dir.z, dir.x);
    let el = asin(clamp(dir.y, -1.0, 1.0));
    let g = vec2<f32>(az / 6.2831853 * 300.0, el / 3.14159265 * 110.0);
    let cell = floor(g);
    let f = fract(g) - vec2<f32>(0.5);
    let rnd = hash21(cell);
    let exist = step(0.955, rnd);
    if (exist < 0.5) {
        return vec3<f32>(0.0);
    }
    let jitter = vec2<f32>(hash21(cell + vec2<f32>(3.1, 7.7)), hash21(cell + vec2<f32>(11.3, 5.9))) - vec2<f32>(0.5);
    let d = length(f - jitter * 0.55);
    let size = mix(0.07, 0.2, hash21(cell + vec2<f32>(17.0, 23.0)));
    let core = smoothstep(size, 0.0, d);
    let bright = 0.35 + 0.65 * hash21(cell + vec2<f32>(29.0, 3.0));
    let twinkle = 0.72 + 0.28 * sin(time * 2.6 + rnd * 71.0);
    let tint = mix(vec3<f32>(0.78, 0.86, 1.0), vec3<f32>(1.0, 0.92, 0.8), hash21(cell + vec2<f32>(41.0, 2.0)));
    return tint * core * bright * twinkle * 2.4;
}

@fragment
fn fragment(in: SkyIn) -> @location(0) vec4<f32> {
    let dir = normalize(in.world_position.xyz - sky.camera_pos.xyz);
    let h = clamp(dir.y, 0.0, 1.0);
    let sun_dir = normalize(sky.sun_dir.xyz);
    let moon_dir = normalize(sky.moon_dir.xyz);
    let sun_w = sky.sun_dir.w;
    let moon_w = sky.moon_dir.w;

    // --- Base gradient --------------------------------------------------------
    var col = mix(sky.horizon.rgb, sky.zenith.rgb, pow(h, 0.48));

    // Warm band near the horizon on the sun's side (sunrise / sunset glow).
    let flat = vec2<f32>(dir.x, dir.z);
    let flat_s = vec2<f32>(sun_dir.x, sun_dir.z);
    let flat_len = max(length(flat), 0.0001);
    let sun_az = max(dot(flat / flat_len, normalize(flat_s + vec2<f32>(0.0001, 0.0001))), 0.0);
    let band = pow(1.0 - h, 5.0) * (0.25 + 0.75 * sun_az * sun_az) * sky.params.z;
    col += sky.sun_color.rgb * band * 0.85 * sun_w;

    // --- Sun --------------------------------------------------------------------
    let sd = dot(dir, sun_dir);
    let sdp = max(sd, 0.0);
    let sun_disc = smoothstep(0.99976, 0.99992, sd);
    let sun_glow = pow(sdp, 1800.0) * 1.2 + pow(sdp, 110.0) * 0.35 + pow(sdp, 9.0) * 0.1;
    let above = smoothstep(-0.02, 0.015, dir.y);
    col += sky.sun_color.rgb * (sun_disc * 16.0 + sun_glow * 2.2) * sun_w * above;

    // --- Moon -------------------------------------------------------------------
    let md = dot(dir, moon_dir);
    let mdp = max(md, 0.0);
    let moon_disc = smoothstep(0.99970, 0.99990, md);
    let moon_glow = pow(mdp, 900.0) * 0.35 + pow(mdp, 48.0) * 0.08;
    let moon_tex = 0.82 + 0.18 * vnoise(dir.xz * 1400.0 + dir.y * 400.0);
    col += vec3<f32>(0.82, 0.88, 1.0) * (moon_disc * 3.6 * moon_tex + moon_glow) * moon_w * above;

    // --- Clouds -----------------------------------------------------------------
    let t = sky.params.x;
    let denom = max(dir.y, 0.0) + 0.17;
    let cuv = vec2<f32>(dir.x, dir.z) / denom * 0.5;
    let q = cuv + vec2<f32>(t * 0.02, t * 0.007);
    let n1 = fbm5(q);
    let n2 = fbm5(q * 2.3 + vec2<f32>(5.2 - t * 0.03, 1.7 + t * 0.022));
    let shape = n1 * 0.76 + n2 * 0.34;
    let cover = smoothstep(0.45, 0.70, shape);
    let fade = smoothstep(0.015, 0.2, dir.y);
    let density = cover * fade;
    // Lighting: bright tops, darker flat bases, silver lining toward the sun.
    let lit_raw = clamp((shape - 0.40) * 2.4, 0.0, 1.0);
    let sun_face = pow(max(sd, 0.0), 5.0);
    let lit = clamp(lit_raw * (0.72 + 0.5 * sun_face) + sun_face * sun_w * 0.35, 0.0, 1.0);
    let cloud_col = mix(sky.cloud_shadow.rgb, sky.cloud_lit.rgb, lit)
        + sky.sun_color.rgb * sun_face * sun_w * 0.35 * (1.0 - cover * 0.5);
    col = mix(col, cloud_col, density * 0.92);

    // --- Stars --------------------------------------------------------------------
    let star_vis = sky.params.y * (1.0 - density * 0.95) * smoothstep(0.02, 0.25, dir.y);
    col += stars(dir, t) * star_vis;

    // --- Below the horizon: fade into the ground / haze colour ---------------------
    let below = smoothstep(0.0, 0.22, -dir.y);
    col = mix(col, sky.ground.rgb, below);

    return vec4<f32>(max(col, vec3<f32>(0.0)), 1.0);
}
