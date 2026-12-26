struct FrameUniforms {
    view_proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    light_view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>,
    sun_dir: vec4<f32>,
    sun_color: vec4<f32>,
    sky_zenith: vec4<f32>,
    sky_horizon: vec4<f32>,
    ground_ambient: vec4<f32>,
    map_params: vec4<f32>,
    los_params: vec4<f32>,
    screen_params: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> u_frame: FrameUniforms;

struct VsIn {
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
};

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) world_normal: vec3<f32>,
};

@vertex
fn vs_horizon(in: VsIn) -> VsOut {
    var out: VsOut;
    out.world_pos = in.pos;
    out.world_normal = in.normal;
    out.clip_pos = u_frame.view_proj * vec4<f32>(in.pos, 1.0);
    return out;
}

fn hash21(p: vec2<f32>) -> f32 {
    let q = fract(p * vec2<f32>(123.34, 456.21));
    let r = q + dot(q, q + 45.32);
    return fract(r.x * r.y);
}

fn vnoise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(
        mix(hash21(i), hash21(i + vec2<f32>(1.0, 0.0)), u.x),
        mix(hash21(i + vec2<f32>(0.0, 1.0)), hash21(i + vec2<f32>(1.0, 1.0)), u.x),
        u.y,
    );
}

fn fbm_h(p: vec2<f32>) -> f32 {
    let q = vec2<f32>(p.x * 0.80 - p.y * 0.60, p.x * 0.60 + p.y * 0.80);
    return vnoise(p) * 0.55 + vnoise(q * 2.13 + vec2<f32>(7.1, 3.3)) * 0.30 + vnoise(p * 4.47 - vec2<f32>(2.7, 5.1)) * 0.15;
}

fn aces_tonemap(x: vec3<f32>) -> vec3<f32> {
    return clamp((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14), vec3<f32>(0.0), vec3<f32>(1.0));
}

fn linear_to_srgb(c: vec3<f32>) -> vec3<f32> {
    return pow(max(c, vec3<f32>(0.0)), vec3<f32>(1.0 / 2.2));
}

@fragment
fn fs_horizon(in: VsOut) -> @location(0) vec4<f32> {
    let wp = in.world_pos;
    let N = normalize(in.world_normal);
    let sun_dir = normalize(u_frame.sun_dir.xyz);
    let view_dir = normalize(u_frame.camera_pos.xyz - wp);
    let cam_dist = distance(u_frame.camera_pos.xyz, wp);

    // Muted distant European rolling countryside patches (forests + fields, zero squares!).
    let n1 = fbm_h(wp.xz * 0.0011);
    let n2 = fbm_h(wp.xz * 0.0028 + vec2<f32>(13.7, 29.1));
    let field_col = mix(vec3<f32>(0.058, 0.095, 0.032), vec3<f32>(0.118, 0.110, 0.044), n2);
    let forest_col = vec3<f32>(0.026, 0.048, 0.020);
    let albedo = mix(field_col, forest_col, smoothstep(0.38, 0.68, n1));

    let ndl = max(dot(N, sun_dir), 0.0);
    let hemi_t = clamp(N.y * 0.5 + 0.5, 0.0, 1.0);
    let ambient = mix(u_frame.ground_ambient.xyz, u_frame.sky_zenith.xyz * 0.55 + u_frame.sky_horizon.xyz * 0.45, hemi_t);
    var color = albedo * (ambient + u_frame.sun_color.xyz * u_frame.sun_color.w * ndl);

    // Blend smoothly all the way into the sky horizon so map never ends in a hard square edge!
    let fog_density = u_frame.sky_zenith.w;
    let fog_dist = max(cam_dist - 350.0, 0.0);
    let base_fog = 1.0 - exp(-pow(fog_dist * fog_density, 1.35));
    let map_sz = u_frame.map_params.x;
    let edge_dx = max(max(-wp.x, wp.x - map_sz), 0.0);
    let edge_dz = max(max(-wp.z, wp.z - map_sz), 0.0);
    let out_dist = sqrt(edge_dx * edge_dx + edge_dz * edge_dz);
    let outer_fade = smoothstep(200.0, 3200.0, out_dist);
    let fog_amount = clamp(max(base_fog, outer_fade), 0.0, 1.0);

    let sun_glow = pow(max(dot(-view_dir, sun_dir), 0.0), 6.0) * 0.18;
    let fog_color = u_frame.sky_horizon.xyz + u_frame.sun_color.xyz * sun_glow;
    color = mix(color, fog_color, fog_amount);

    let final_col = linear_to_srgb(aces_tonemap(color * u_frame.ground_ambient.w));
    return vec4<f32>(final_col, 1.0);
}
