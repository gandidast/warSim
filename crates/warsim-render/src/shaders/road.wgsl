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

@group(1) @binding(0)
var t_shadow: texture_depth_2d;
@group(1) @binding(1)
var s_shadow: sampler_comparison;

@group(2) @binding(0)
var t_road_albedo: texture_2d_array<f32>;
@group(2) @binding(1)
var t_road_normal: texture_2d_array<f32>;
@group(2) @binding(2)
var s_aniso: sampler;

struct VsIn {
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) tangent: vec3<f32>,
    @location(3) uv: vec2<f32>,
    @location(4) layer: f32,
};

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) world_tangent: vec3<f32>,
    @location(3) uv: vec2<f32>,
    @location(4) layer: f32,
};

@vertex
fn vs_road(in: VsIn) -> VsOut {
    var out: VsOut;
    out.world_pos = in.pos;
    out.world_normal = in.normal;
    out.world_tangent = in.tangent;
    out.uv = in.uv;
    out.layer = in.layer;
    out.clip_pos = u_frame.view_proj * vec4<f32>(in.pos, 1.0);
    return out;
}

fn sample_shadow_pcf(world_pos: vec3<f32>, normal: vec3<f32>) -> f32 {
    let sun_dir = normalize(u_frame.sun_dir.xyz);
    let ndl = max(dot(normal, sun_dir), 0.0);
    let offset_pos = world_pos + normal * (1.0 + (1.0 - ndl) * 1.8);
    let ls = u_frame.light_view_proj * vec4<f32>(offset_pos, 1.0);
    let proj = ls.xyz / ls.w;
    let uv = vec2<f32>(proj.x * 0.5 + 0.5, 0.5 - proj.y * 0.5);
    if (uv.x < 0.002 || uv.x > 0.998 || uv.y < 0.002 || uv.y > 0.998 || proj.z < 0.0 || proj.z > 1.0) {
        return 1.0;
    }
    let texel = u_frame.screen_params.z;
    let depth = proj.z - u_frame.sun_dir.w;
    var sum = 0.0;
    for (var dy = -1; dy <= 1; dy++) {
        for (var dx = -1; dx <= 1; dx++) {
            sum += textureSampleCompare(
                t_shadow,
                s_shadow,
                uv + vec2<f32>(f32(dx), f32(dy)) * texel,
                depth,
            );
        }
    }
    return sum * (1.0 / 9.0);
}

fn aces_tonemap(x: vec3<f32>) -> vec3<f32> {
    return clamp((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14), vec3<f32>(0.0), vec3<f32>(1.0));
}

fn linear_to_srgb(c: vec3<f32>) -> vec3<f32> {
    return pow(max(c, vec3<f32>(0.0)), vec3<f32>(1.0 / 2.2));
}

@fragment
fn fs_road(in: VsOut) -> @location(0) vec4<f32> {
    let layer_idx = i32(round(in.layer));
    let raw_albedo = textureSample(t_road_albedo, s_aniso, in.uv, layer_idx);
    if (raw_albedo.a < 0.02) {
        discard;
    }
    let raw_n = textureSample(t_road_normal, s_aniso, in.uv, layer_idx).xyz * 2.0 - 1.0;

    let albedo = pow(max(raw_albedo.rgb, vec3<f32>(0.0)), vec3<f32>(2.2));
    let N = normalize(in.world_normal);
    let T = normalize(in.world_tangent - N * dot(N, in.world_tangent));
    let B = normalize(cross(N, T));
    let n = normalize(T * raw_n.x + B * raw_n.y + N * raw_n.z);

    let wp = in.world_pos;
    let sun_dir = normalize(u_frame.sun_dir.xyz);
    let view_dir = normalize(u_frame.camera_pos.xyz - wp);
    let cam_dist = distance(u_frame.camera_pos.xyz, wp);

    let ndl = max(dot(n, sun_dir), 0.0);
    let shadow = sample_shadow_pcf(wp, N);
    let hemi_t = clamp(n.y * 0.5 + 0.5, 0.0, 1.0);
    let ambient = mix(
        u_frame.ground_ambient.xyz,
        u_frame.sky_zenith.xyz * 0.55 + u_frame.sky_horizon.xyz * 0.45,
        hemi_t,
    );

    let half_v = normalize(sun_dir + view_dir);
    let spec = pow(max(dot(n, half_v), 0.0), 32.0) * 0.14 * ndl * shadow;
    var color = albedo * (ambient + u_frame.sun_color.xyz * u_frame.sun_color.w * ndl * shadow)
        + u_frame.sun_color.xyz * spec;

    // Match terrain atmospheric fog exactly.
    let water_y = u_frame.map_params.y;
    let fog_density = u_frame.sky_zenith.w;
    let height_falloff = u_frame.sky_horizon.w;
    let fog_dist = max(cam_dist - 350.0, 0.0);
    let h_factor = exp(-max(wp.y - water_y, 0.0) * height_falloff);
    let fog_amount = 1.0 - exp(-pow(fog_dist * fog_density * mix(0.55, 1.10, h_factor), 1.35));
    let sun_glow = pow(max(dot(-view_dir, sun_dir), 0.0), 6.0) * 0.18;
    let fog_color = u_frame.sky_horizon.xyz + u_frame.sun_color.xyz * sun_glow;
    color = mix(color, fog_color, clamp(fog_amount, 0.0, 0.72));

    let final_col = linear_to_srgb(aces_tonemap(color * u_frame.ground_ambient.w));
    return vec4<f32>(final_col, raw_albedo.a);
}
