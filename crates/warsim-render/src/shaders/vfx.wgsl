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
    @location(2) color: vec3<f32>,
    @location(3) uv: vec2<f32>,
    @location(4) wind_and_role: vec2<f32>,
    @location(5) mat_id: f32,
    @location(6) m0: vec4<f32>,
    @location(7) m1: vec4<f32>,
    @location(8) m2: vec4<f32>,
    @location(9) m3: vec4<f32>,
    @location(10) color_alpha: vec4<f32>, // rgb can be HDR (>1.0) for glowing tracers/explosions
};

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) color_alpha: vec4<f32>,
};

@vertex
fn vs_vfx(in: VsIn) -> VsOut {
    let model = mat4x4<f32>(in.m0, in.m1, in.m2, in.m3);
    let wp = (model * vec4<f32>(in.pos, 1.0)).xyz;
    let wn = normalize((model * vec4<f32>(in.normal, 0.0)).xyz);

    var out: VsOut;
    out.clip_pos = u_frame.view_proj * vec4<f32>(wp, 1.0);
    out.world_pos = wp;
    out.world_normal = wn;
    out.color_alpha = in.color_alpha;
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

fn aces_tonemap(x: vec3<f32>) -> vec3<f32> {
    return clamp((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14), vec3<f32>(0.0), vec3<f32>(1.0));
}

fn linear_to_srgb(c: vec3<f32>) -> vec3<f32> {
    return pow(max(c, vec3<f32>(0.0)), vec3<f32>(1.0 / 2.2));
}

@fragment
fn fs_vfx_alpha(in: VsOut) -> @location(0) vec4<f32> {
    let n = normalize(in.world_normal);
    let view_dir = normalize(u_frame.camera_pos.xyz - in.world_pos);
    let ndv = clamp(abs(dot(n, view_dir)), 0.0, 1.0);
    let is_flat_ring = abs(n.y) > 0.985 && in.color_alpha.a > 0.42;

    if (is_flat_ring) {
        let col = in.color_alpha.rgb * 1.25;
        let out_rgb = linear_to_srgb(aces_tonemap(col));
        return vec4<f32>(out_rgb, clamp(in.color_alpha.a, 0.0, 1.0));
    }

    // Soft billowing volumetric smoke & dust with Fresnel fade + animated 3D turbulence.
    let t = u_frame.camera_pos.w;
    let n3 = vnoise3(in.world_pos * 0.22 + vec3<f32>(t * 0.25, -t * 0.18, 0.0));
    let n3_hi = vnoise3(in.world_pos * 0.52 + vec3<f32>(-t * 0.14, -t * 0.30, t * 0.08));
    let turb = n3 * 0.65 + n3_hi * 0.35;

    let sun_dir = normalize(u_frame.sun_dir.xyz);
    let ndl = max(dot(n, sun_dir) * 0.50 + 0.50, 0.0);
    let hemi_t = clamp(n.y * 0.5 + 0.5, 0.0, 1.0);
    let ambient = mix(u_frame.ground_ambient.xyz * 0.95, u_frame.sky_horizon.xyz * 0.95, hemi_t);
    let shade = mix(0.76, 1.18, turb);
    let lit = in.color_alpha.rgb * shade * (ambient * 0.85 + u_frame.sun_color.xyz * u_frame.sun_color.w * ndl * 0.68);

    let edge_soft = pow(ndv, 1.65);
    let alpha = clamp(in.color_alpha.a * edge_soft * (0.68 + 0.55 * turb), 0.0, 0.92);
    let out_rgb = linear_to_srgb(aces_tonemap(lit));
    return vec4<f32>(out_rgb, alpha);
}

@fragment
fn fs_vfx_additive(in: VsOut) -> @location(0) vec4<f32> {
    let n = normalize(in.world_normal);
    let view_dir = normalize(u_frame.camera_pos.xyz - in.world_pos);
    let ndv = clamp(abs(dot(n, view_dir)), 0.0, 1.0);
    let t = u_frame.camera_pos.w;
    let n3 = vnoise3(in.world_pos * 0.55 + vec3<f32>(0.0, -t * 1.4, 0.0));

    // Fiery explosion/muzzle falloff: rich orange-red outer edge -> blazing golden-white core.
    let soft = pow(ndv, 1.15);
    let core = pow(ndv, 2.8);
    let outer_col = in.color_alpha.rgb * vec3<f32>(1.05, 0.52, 0.18) * (0.72 + 0.56 * n3);
    let core_col = max(in.color_alpha.rgb, vec3<f32>(0.0)) * vec3<f32>(1.35, 1.25, 1.08);
    let col = mix(outer_col, core_col, core) * (0.45 + 0.75 * soft);
    let alpha = clamp(in.color_alpha.a * (0.42 + 0.58 * soft), 0.0, 1.0);
    let out_rgb = linear_to_srgb(aces_tonemap(col * alpha));
    return vec4<f32>(out_rgb, alpha);
}
