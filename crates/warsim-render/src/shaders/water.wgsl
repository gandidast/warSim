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

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) depth_m: f32,
};

struct VsIn {
    @location(0) pos: vec3<f32>,
    @location(1) depth_m: f32,
};

@vertex
fn vs_water(in: VsIn) -> VsOut {
    var out: VsOut;
    out.world_pos = in.pos;
    out.depth_m = in.depth_m;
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

fn rot2(p: vec2<f32>, c: f32, s: f32) -> vec2<f32> {
    return vec2<f32>(p.x * c - p.y * s, p.x * s + p.y * c);
}

// 4-octave rotated animated flowing water heightfield (silky smooth, zero grid artifacts!).
fn water_height(xz: vec2<f32>, t: f32) -> f32 {
    let p1 = xz * 0.075 + vec2<f32>(t * 0.42, t * 0.12);
    let p2 = rot2(xz, 0.80, 0.60) * 0.165 + vec2<f32>(-t * 0.22, t * 0.28);
    let p3 = rot2(xz, 0.54, -0.84) * 0.36 + vec2<f32>(t * 0.55, -t * 0.18);
    let p4 = rot2(xz, 0.92, -0.39) * 0.78 + vec2<f32>(-t * 0.36, t * 0.44);
    return vnoise(p1) * 0.48 + vnoise(p2) * 0.28 + vnoise(p3) * 0.15 + vnoise(p4) * 0.09;
}

fn aces_tonemap(x: vec3<f32>) -> vec3<f32> {
    return clamp((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14), vec3<f32>(0.0), vec3<f32>(1.0));
}

fn linear_to_srgb(c: vec3<f32>) -> vec3<f32> {
    return pow(max(c, vec3<f32>(0.0)), vec3<f32>(1.0 / 2.2));
}

@fragment
fn fs_water(in: VsOut) -> @location(0) vec4<f32> {
    let wp = in.world_pos;
    let t = u_frame.camera_pos.w;
    let view_dir = normalize(u_frame.camera_pos.xyz - wp);
    let sun_dir = normalize(u_frame.sun_dir.xyz);
    let cam_dist = distance(u_frame.camera_pos.xyz, wp);

    let e = 0.28;
    let h_c = water_height(wp.xz, t);
    let hx = water_height(wp.xz + vec2<f32>(e, 0.0), t) - h_c;
    let hz = water_height(wp.xz + vec2<f32>(0.0, e), t) - h_c;
    let n = normalize(vec3<f32>(-hx * 1.45, 1.0, -hz * 1.45));

    // Depth-based natural European river color (shallow olive-green -> deep slate-teal).
    let depth_t = clamp(in.depth_m / 4.2, 0.0, 1.0);
    let shallow_col = vec3<f32>(0.068, 0.095, 0.068);
    let deep_col = vec3<f32>(0.020, 0.048, 0.072);
    let water_body = mix(shallow_col, deep_col, depth_t);

    // Subtle downstream current sheen.
    let streak = vnoise(vec2<f32>(wp.x * 0.04 - t * 0.35, wp.z * 0.16)) * 0.06;

    // Fresnel sky reflection.
    let ndv = max(dot(n, view_dir), 0.0);
    let fresnel = 0.05 + 0.95 * pow(1.0 - ndv, 4.0);
    let sky_refl = mix(
        u_frame.sky_horizon.xyz,
        u_frame.sky_zenith.xyz,
        clamp(reflect(-view_dir, n).y, 0.0, 1.0),
    );

    // Crisp sun specular sparkle.
    let half_v = normalize(sun_dir + view_dir);
    let spec = pow(max(dot(n, half_v), 0.0), 220.0) * 2.1 * u_frame.sun_color.w;

    let lit_body = (water_body + vec3<f32>(streak * 0.4, streak * 0.5, streak * 0.55))
        * (u_frame.sky_horizon.xyz * 0.65 + u_frame.sun_color.xyz * 0.42);
    var color = mix(lit_body, sky_refl, fresnel * 0.82) + u_frame.sun_color.xyz * spec;

    // Soft organic shoreline foam modulated by ripple height.
    let foam_n = smoothstep(0.45, 0.82, h_c);
    let foam = (1.0 - smoothstep(0.06, 0.85, in.depth_m)) * (0.14 + foam_n * 0.18);
    color = mix(color, u_frame.sky_horizon.xyz * 1.12, foam);

    // Match atmospheric distance fog.
    let fog_density = u_frame.sky_zenith.w;
    let fog_dist = max(cam_dist - 350.0, 0.0);
    let fog_amount = 1.0 - exp(-pow(fog_dist * fog_density, 1.35));
    let sun_glow = pow(max(dot(-view_dir, sun_dir), 0.0), 6.0) * 0.18;
    let fog_color = u_frame.sky_horizon.xyz + u_frame.sun_color.xyz * sun_glow;
    color = mix(color, fog_color, clamp(fog_amount, 0.0, 0.72));

    let alpha = clamp(0.36 + depth_t * 0.54 + fresnel * 0.25, 0.0, 0.94);
    let final_col = linear_to_srgb(aces_tonemap(color * u_frame.ground_ambient.w));
    return vec4<f32>(final_col, alpha);
}
