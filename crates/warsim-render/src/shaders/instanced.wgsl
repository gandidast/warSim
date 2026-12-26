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
var t_bld_albedo: texture_2d_array<f32>;
@group(2) @binding(1)
var t_bld_normal: texture_2d_array<f32>;
@group(2) @binding(2)
var s_aniso: sampler;

struct VsIn {
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec3<f32>,
    @location(3) uv: vec2<f32>,
    @location(4) wind_and_role: vec2<f32>, // x = wind_weight, y = 0 base / 1 wall / 2 roof
    @location(5) mat_id: f32,
    // Per-instance attributes:
    @location(6) inst_pos_scale: vec4<f32>,
    @location(7) inst_rot_extra: vec4<f32>,
    @location(8) inst_tint_a: vec4<f32>,
    @location(9) inst_tint_b: vec4<f32>,
};

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) color: vec3<f32>,
    @location(3) uv: vec2<f32>,
    @location(4) is_foliage: f32,
    @location(5) mat_id: f32,
};

@vertex
fn vs_instanced(in: VsIn) -> VsOut {
    let yaw = in.inst_rot_extra.x;
    let s = vec3<f32>(in.inst_rot_extra.y, in.inst_rot_extra.z, in.inst_rot_extra.w);
    let cy = cos(yaw);
    let sy = sin(yaw);

    var local = in.pos * s;

    let wind_w = in.wind_and_role.x;
    if (wind_w > 0.001) {
        let t = u_frame.camera_pos.w;
        let phase = in.inst_pos_scale.x * 0.13 + in.inst_pos_scale.z * 0.11;
        let gust = sin(t * 1.35 + phase) * 0.30 + sin(t * 2.8 + phase * 1.7) * 0.10;
        local.x += gust * wind_w;
        local.z += cos(t * 1.15 + phase * 0.8) * 0.22 * wind_w;
    }

    let rx = local.x * cy + local.z * sy;
    let rz = -local.x * sy + local.z * cy;
    let world_pos = in.inst_pos_scale.xyz + vec3<f32>(rx, local.y, rz);

    let inv_s = vec3<f32>(1.0 / max(s.x, 0.01), 1.0 / max(s.y, 0.01), 1.0 / max(s.z, 0.01));
    let sn = in.normal * inv_s;
    let nrx = sn.x * cy + sn.z * sy;
    let nrz = -sn.x * sy + sn.z * cy;
    let world_n = normalize(vec3<f32>(nrx, sn.y, nrz));

    var col = in.color;
    let role = in.wind_and_role.y;
    if (role > 0.5 && role < 1.5) {
        col *= in.inst_tint_a.rgb;
    } else if (role >= 1.5) {
        col *= in.inst_tint_b.rgb;
    }

    var out: VsOut;
    out.world_pos = world_pos;
    out.world_normal = world_n;
    out.color = col;
    out.uv = in.uv;
    out.is_foliage = select(0.0, 1.0, wind_w > 0.01);
    out.mat_id = in.mat_id;
    out.clip_pos = u_frame.view_proj * vec4<f32>(world_pos, 1.0);
    return out;
}

fn sample_shadow_pcf(world_pos: vec3<f32>, normal: vec3<f32>) -> f32 {
    let sun_dir = normalize(u_frame.sun_dir.xyz);
    let ndl = max(dot(normal, sun_dir), 0.0);
    let offset_pos = world_pos + normal * (0.9 + (1.0 - ndl) * 1.6);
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
fn fs_instanced(in: VsOut) -> @location(0) vec4<f32> {
    let N = normalize(in.world_normal);
    var n = N;
    var albedo = in.color;
    var rough = 0.85;

    // Sample mipmapped PBR Building Texture2DArray for UV-mapped architectural faces.
    if (in.mat_id >= -0.1) {
        let layer = i32(round(in.mat_id));
        let tex_a = textureSample(t_bld_albedo, s_aniso, in.uv, layer);
        let tex_n = textureSample(t_bld_normal, s_aniso, in.uv, layer).xyz * 2.0 - 1.0;
        let tex_lin = pow(max(tex_a.rgb, vec3<f32>(0.0)), vec3<f32>(2.2));
        albedo *= tex_lin;
        rough = tex_a.a;

        let up_ref = select(vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(0.0, 0.0, 1.0), abs(N.y) > 0.85);
        let T = normalize(cross(up_ref, N));
        let B = normalize(cross(N, T));
        n = normalize(T * tex_n.x + B * tex_n.y + N * tex_n.z);
    }

    let wp = in.world_pos;
    let sun_dir = normalize(u_frame.sun_dir.xyz);
    let view_dir = normalize(u_frame.camera_pos.xyz - wp);
    let cam_dist = distance(u_frame.camera_pos.xyz, wp);

    var ndl = max(dot(n, sun_dir), 0.0);
    if (in.is_foliage > 0.5) {
        ndl = max(dot(n, sun_dir) * 0.65 + 0.35, 0.0);
    }

    let shadow = sample_shadow_pcf(wp, N);
    let hemi_t = clamp(n.y * 0.5 + 0.5, 0.0, 1.0);
    let ambient = mix(
        u_frame.ground_ambient.xyz,
        u_frame.sky_zenith.xyz * 0.55 + u_frame.sky_horizon.xyz * 0.45,
        hemi_t,
    );

    // Crisp sun specular highlight on reflective window panes (`rough < 0.35`).
    let half_v = normalize(sun_dir + view_dir);
    let spec_pow = mix(16.0, 96.0, 1.0 - rough);
    let spec_str = select(0.06, 0.52, rough < 0.35);
    let spec = pow(max(dot(n, half_v), 0.0), spec_pow) * spec_str * (1.0 - rough) * ndl * shadow;

    let backlight = select(0.0, pow(max(dot(-view_dir, sun_dir), 0.0), 3.0) * 0.22, in.is_foliage > 0.5);
    var color = albedo * (ambient + u_frame.sun_color.xyz * u_frame.sun_color.w * (ndl * shadow + backlight))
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
    return vec4<f32>(final_col, 1.0);
}
