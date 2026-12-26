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

struct VsIn {
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec3<f32>,
    @location(3) uv: vec2<f32>,
    // x = material tag (0.72 matte armor, 0.90 rubber, 0.32 gunmetal, 0.14 optic, >=1.5 emissive)
    // y = tint role (0 fixed, 1 primary camo, 2 secondary camo)
    @location(4) wind_and_role: vec2<f32>,
    @location(5) mat_id: f32,
    // Per-unit instance: full 4x4 model matrix + tints/flags
    @location(6) m0: vec4<f32>,
    @location(7) m1: vec4<f32>,
    @location(8) m2: vec4<f32>,
    @location(9) m3: vec4<f32>,
    // rgb = primary camo tint (linear/sRGB converted), a = selection/hit rim (0..1)
    @location(10) tint_primary: vec4<f32>,
    // rgb = secondary camo tint, a = wreck factor (0 = alive, 1 = scorched wreck)
    @location(11) tint_secondary: vec4<f32>,
};

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) local_pos: vec3<f32>,
    @location(3) color: vec3<f32>,
    @location(4) mat_role: vec2<f32>,
    @location(5) flags: vec2<f32>, // x = selection rim, y = wreck factor
    @location(6) primary_tint: vec3<f32>,
    @location(7) secondary_tint: vec3<f32>,
};

@vertex
fn vs_unit(in: VsIn) -> VsOut {
    let model = mat4x4<f32>(in.m0, in.m1, in.m2, in.m3);
    let wp = (model * vec4<f32>(in.pos, 1.0)).xyz;
    let wn_raw = (model * vec4<f32>(in.normal, 0.0)).xyz;
    let wn = normalize(wn_raw);

    var out: VsOut;
    out.clip_pos = u_frame.view_proj * vec4<f32>(wp, 1.0);
    out.world_pos = wp;
    out.world_normal = wn;
    out.local_pos = in.pos;
    out.color = in.color;
    out.mat_role = in.wind_and_role;
    out.flags = vec2<f32>(in.tint_primary.a, in.tint_secondary.a);
    out.primary_tint = in.tint_primary.rgb;
    out.secondary_tint = in.tint_secondary.rgb;
    return out;
}

fn hash31(p: vec3<f32>) -> f32 {
    var q = fract(p * 0.1031);
    q += dot(q, q.zyx + 31.32);
    return fract((q.x + q.y) * q.z);
}

fn vnoise3(p: vec3<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let n000 = hash31(i + vec3<f32>(0.0, 0.0, 0.0));
    let n100 = hash31(i + vec3<f32>(1.0, 0.0, 0.0));
    let n010 = hash31(i + vec3<f32>(0.0, 1.0, 0.0));
    let n110 = hash31(i + vec3<f32>(1.0, 1.0, 0.0));
    let n001 = hash31(i + vec3<f32>(0.0, 0.0, 1.0));
    let n101 = hash31(i + vec3<f32>(1.0, 0.0, 1.0));
    let n011 = hash31(i + vec3<f32>(0.0, 1.0, 1.0));
    let n111 = hash31(i + vec3<f32>(1.0, 1.0, 1.0));
    let nx00 = mix(n000, n100, u.x);
    let nx10 = mix(n010, n110, u.x);
    let nx01 = mix(n001, n101, u.x);
    let nx11 = mix(n011, n111, u.x);
    let nxy0 = mix(nx00, nx10, u.y);
    let nxy1 = mix(nx01, nx11, u.y);
    return mix(nxy0, nxy1, u.z);
}

fn sample_shadow_pcf(world_pos: vec3<f32>, normal: vec3<f32>) -> f32 {
    let sun_dir = normalize(u_frame.sun_dir.xyz);
    let ndl = max(dot(normal, sun_dir), 0.0);
    let offset_pos = world_pos + normal * (0.45 + (1.0 - ndl) * 0.85);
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
fn fs_unit(in: VsOut) -> @location(0) vec4<f32> {
    let mat_tag = in.mat_role.x;
    let role = in.mat_role.y;
    let is_selected = in.flags.x;
    let is_wreck = in.flags.y;

    let wp = in.world_pos;
    let n = normalize(in.world_normal);
    let sun_dir = normalize(u_frame.sun_dir.xyz);
    let view_dir = normalize(u_frame.camera_pos.xyz - wp);
    let cam_dist = distance(u_frame.camera_pos.xyz, wp);

    // Bright emissive parts (e.g. T-90A Shtora-1 crimson IR dazzler eyes, optics)
    if (mat_tag >= 1.5 && is_wreck < 0.5) {
        let em = pow(max(in.color, vec3<f32>(0.0)), vec3<f32>(2.2)) * 4.5;
        return vec4<f32>(linear_to_srgb(aces_tonemap(em)), 1.0);
    }

    var albedo = pow(max(in.color, vec3<f32>(0.0)), vec3<f32>(2.2));
    var rough = clamp(mat_tag, 0.12, 0.95);

    if (role > 0.5 && role < 1.5) {
        // Primary armor paint with subtle 3D NATO/modern camo breakup
        let p_lin = pow(max(in.primary_tint, vec3<f32>(0.0)), vec3<f32>(2.2));
        let s_lin = pow(max(in.secondary_tint, vec3<f32>(0.0)), vec3<f32>(2.2));
        let camo_n = vnoise3(in.local_pos * 1.15);
        let camo_n2 = vnoise3(in.local_pos * 2.4 + vec3<f32>(11.3, 4.7, 8.1));
        let patch_m = smoothstep(0.54, 0.62, camo_n * 0.72 + camo_n2 * 0.28);
        let dirt_m = smoothstep(0.55, 0.0, in.local_pos.y) * 0.28;
        let base_camo = mix(p_lin, s_lin, patch_m * 0.65);
        albedo *= mix(base_camo, vec3<f32>(0.09, 0.075, 0.055), dirt_m);
        // Subtle panel micro-variation
        let micro = 0.92 + 0.16 * vnoise3(in.local_pos * 6.5);
        albedo *= micro;
    } else if (role >= 1.5) {
        let s_lin = pow(max(in.secondary_tint, vec3<f32>(0.0)), vec3<f32>(2.2));
        albedo *= s_lin;
    }

    // Scorched destroyed wreck shading
    if (is_wreck > 0.5) {
        let scorch = 0.65 + 0.35 * vnoise3(in.local_pos * 3.1);
        albedo = mix(albedo * 0.22, vec3<f32>(0.032, 0.028, 0.025) * scorch, 0.78);
        rough = 0.92;
    }

    let ndl = max(dot(n, sun_dir), 0.0);
    let shadow = sample_shadow_pcf(wp, n);
    let hemi_t = clamp(n.y * 0.5 + 0.5, 0.0, 1.0);
    let ambient = mix(
        u_frame.ground_ambient.xyz * 0.95,
        u_frame.sky_zenith.xyz * 0.55 + u_frame.sky_horizon.xyz * 0.45,
        hemi_t,
    );

    // Subtle crisp metallic/optic specular highlight
    let half_v = normalize(sun_dir + view_dir);
    let spec_pow = mix(12.0, 110.0, 1.0 - rough);
    let spec_str = select(0.14, 0.65, rough < 0.36);
    let spec = pow(max(dot(n, half_v), 0.0), spec_pow) * spec_str * (1.0 - rough) * ndl * shadow;

    var color = albedo * (ambient + u_frame.sun_color.xyz * u_frame.sun_color.w * ndl * shadow)
        + u_frame.sun_color.xyz * spec;

    // Gentle Fresnel rim boost for readability and crisp selection feedback
    let fresnel = pow(1.0 - max(dot(n, view_dir), 0.0), 3.0);
    color += u_frame.sky_horizon.xyz * fresnel * 0.08 * (1.0 - is_wreck);
    if (is_selected > 0.05) {
        color += vec3<f32>(0.95, 0.80, 0.28) * fresnel * 0.42 * is_selected;
    }

    // Match terrain atmospheric fog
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
