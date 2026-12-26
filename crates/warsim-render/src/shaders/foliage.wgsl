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
var t_fol_albedo: texture_2d_array<f32>; // 0=oak,1=beech/birch,2=pine,3=shrub,4=grass,5=reed,6=bark,7=birch_bark
@group(2) @binding(1)
var t_fol_normal: texture_2d_array<f32>;
@group(2) @binding(2)
var s_aniso: sampler;

struct VsIn {
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec3<f32>,
    @location(3) uv: vec2<f32>,
    @location(4) wind_and_role: vec2<f32>, // x = wind_weight, y = 0 bark / 1 tintable leaf
    @location(5) mat_id: f32,
    @location(6) inst_pos_scale: vec4<f32>, // w = fade_end_dist (0 = no fade)
    @location(7) inst_rot_extra: vec4<f32>, // x = yaw, yzw = scale_xyz
    @location(8) inst_tint_a: vec4<f32>,
    @location(9) inst_tint_b: vec4<f32>,
};

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) color: vec3<f32>,
    @location(3) uv: vec2<f32>,
    @location(4) mat_id: f32,
    @location(5) is_leaf: f32,
    @location(6) dist_fade: f32,
};

@vertex
fn vs_foliage(in: VsIn) -> VsOut {
    let yaw = in.inst_rot_extra.x;
    let s = vec3<f32>(in.inst_rot_extra.y, in.inst_rot_extra.z, in.inst_rot_extra.w);
    let cy = cos(yaw);
    let sy = sin(yaw);

    var local = in.pos * s;

    // Gentle organic wind sway on upper foliage cards & grass tips.
    let wind_w = in.wind_and_role.x;
    if (wind_w > 0.001) {
        let t = u_frame.camera_pos.w;
        let phase = in.inst_pos_scale.x * 0.17 + in.inst_pos_scale.z * 0.13;
        let gust = sin(t * 1.45 + phase) * 0.32 + sin(t * 3.1 + phase * 1.9) * 0.11;
        local.x += gust * wind_w;
        local.z += cos(t * 1.25 + phase * 0.9) * 0.24 * wind_w;
    }

    let rx = local.x * cy + local.z * sy;
    let rz = -local.x * sy + local.z * cy;
    let world_pos = in.inst_pos_scale.xyz + vec3<f32>(rx, local.y, rz);

    // Distance fade for small ground props (grass tufts, river reeds) while keeping trees always visible.
    let fade_end = in.inst_pos_scale.w;
    var dist_fade = 1.0;
    if (fade_end > 1.0) {
        let d = distance(u_frame.camera_pos.xyz, world_pos);
        dist_fade = 1.0 - smoothstep(fade_end * 0.55, fade_end, d);
    }

    var out: VsOut;
    if (dist_fade < 0.02) {
        // Clip faded grass/reeds cleanly in vertex stage before rasterization!
        out.clip_pos = vec4<f32>(2.0, 2.0, 2.0, 1.0);
        out.world_pos = world_pos;
        out.world_normal = vec3<f32>(0.0, 1.0, 0.0);
        out.color = vec3<f32>(0.0);
        out.uv = in.uv;
        out.mat_id = in.mat_id;
        out.is_leaf = 0.0;
        out.dist_fade = 0.0;
        return out;
    }

    let inv_s = vec3<f32>(1.0 / max(s.x, 0.01), 1.0 / max(s.y, 0.01), 1.0 / max(s.z, 0.01));
    let sn = in.normal * inv_s;
    let nrx = sn.x * cy + sn.z * sy;
    let nrz = -sn.x * sy + sn.z * cy;
    let world_n = normalize(vec3<f32>(nrx, sn.y, nrz));

    var col = in.color;
    if (in.wind_and_role.y > 0.5) {
        col *= in.inst_tint_a.rgb;
    }

    out.world_pos = world_pos;
    out.world_normal = world_n;
    out.color = col;
    out.uv = in.uv;
    out.mat_id = in.mat_id;
    out.is_leaf = select(0.0, 1.0, in.mat_id < 5.5 && in.mat_id >= -0.1);
    out.dist_fade = dist_fade;
    out.clip_pos = u_frame.view_proj * vec4<f32>(world_pos, 1.0);
    return out;
}

fn sample_shadow_pcf(world_pos: vec3<f32>, normal: vec3<f32>) -> f32 {
    let sun_dir = normalize(u_frame.sun_dir.xyz);
    let ndl = max(dot(normal, sun_dir), 0.0);
    let offset_pos = world_pos + normal * (0.8 + (1.0 - ndl) * 1.4);
    let ls = u_frame.light_view_proj * vec4<f32>(offset_pos, 1.0);
    let proj = ls.xyz / ls.w;
    let uv = vec2<f32>(proj.x * 0.5 + 0.5, 0.5 - proj.y * 0.5);
    if (uv.x < 0.002 || uv.x > 0.998 || uv.y < 0.002 || uv.y > 0.998 || proj.z < 0.0 || proj.z > 1.0) {
        return 1.0;
    }
    // 4-tap rotated hardware-PCF shadow filter (56% fewer fetches than 3x3, identical soft penumbra).
    let texel = u_frame.screen_params.z * 0.75;
    let depth = proj.z - u_frame.sun_dir.w;
    let sum = textureSampleCompare(t_shadow, s_shadow, uv + vec2<f32>(-texel, -texel), depth)
        + textureSampleCompare(t_shadow, s_shadow, uv + vec2<f32>(texel, -texel), depth)
        + textureSampleCompare(t_shadow, s_shadow, uv + vec2<f32>(-texel, texel), depth)
        + textureSampleCompare(t_shadow, s_shadow, uv + vec2<f32>(texel, texel), depth);
    return sum * 0.25;
}

fn aces_tonemap(x: vec3<f32>) -> vec3<f32> {
    return clamp((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14), vec3<f32>(0.0), vec3<f32>(1.0));
}

fn linear_to_srgb(c: vec3<f32>) -> vec3<f32> {
    return pow(max(c, vec3<f32>(0.0)), vec3<f32>(1.0 / 2.2));
}

@fragment
fn fs_foliage(in: VsOut) -> @location(0) vec4<f32> {
    if (in.dist_fade < 0.02) {
        discard;
    }
    let layer = i32(round(max(in.mat_id, 0.0)));
    let raw_a = textureSample(t_fol_albedo, s_aniso, in.uv, layer);
    let wp = in.world_pos;
    let cam_dist = distance(u_frame.camera_pos.xyz, wp);

    // Mip-preserving alpha coverage boost: prevents distant trees from thinning out to bare trunks!
    let cov_boost = 1.45 + clamp(cam_dist / 500.0, 0.0, 2.2);
    let leaf_alpha = clamp((raw_a.a * cov_boost - 0.14) / 0.34, 0.0, 1.0);
    let alpha = select(1.0, leaf_alpha * in.dist_fade, in.is_leaf > 0.5);

    if (in.is_leaf > 0.5 && alpha < 0.30) {
        discard;
    }

    let raw_n = textureSample(t_fol_normal, s_aniso, in.uv, layer).xyz * 2.0 - 1.0;
    let N = normalize(in.world_normal);
    let up_ref = select(vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(1.0, 0.0, 0.0), abs(N.y) > 0.9);
    let T = normalize(cross(up_ref, N));
    let B = normalize(cross(N, T));
    let n = normalize(mix(N, normalize(T * raw_n.x + B * raw_n.y + N * raw_n.z), 0.38));

    // Slightly deepen leaf albedo so sunlit canopies read rich dark Central European green.
    let base_mult = select(1.0, 0.62, in.is_leaf > 0.5);
    let albedo = pow(max(raw_a.rgb, vec3<f32>(0.0)), vec3<f32>(2.2)) * in.color * base_mult;
    let sun_dir = normalize(u_frame.sun_dir.xyz);
    let view_dir = normalize(u_frame.camera_pos.xyz - wp);

    var ndl = max(dot(n, sun_dir), 0.0);
    if (in.is_leaf > 0.5) {
        // Soft wrapped canopy lighting mimics scattered skylight through overlapping leaves.
        ndl = max(dot(N, sun_dir) * 0.62 + 0.38, 0.0) * 0.80 + ndl * 0.20;
    }

    let shadow = sample_shadow_pcf(wp, N);
    let hemi_t = clamp(N.y * 0.5 + 0.5, 0.0, 1.0);
    let ambient = mix(
        u_frame.ground_ambient.xyz,
        u_frame.sky_zenith.xyz * 0.50 + u_frame.sky_horizon.xyz * 0.35,
        hemi_t,
    );

    // Subtle warm sun translucency only when looking toward the sun.
    let sss = select(
        0.0,
        pow(max(dot(-view_dir, sun_dir), 0.0), 4.5) * 0.14,
        in.is_leaf > 0.5,
    );
    var color = albedo * (ambient + u_frame.sun_color.xyz * u_frame.sun_color.w * (ndl * shadow + sss));

    // Match atmospheric distance fog exactly.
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
    return vec4<f32>(final_col, select(1.0, alpha, in.is_leaf > 0.5));
}
