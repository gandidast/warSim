struct FrameUniforms {
    view_proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    light_view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>,       // xyz = pos, w = time_sec
    sun_dir: vec4<f32>,          // xyz = normalized direction TOWARD sun, w = shadow_bias
    sun_color: vec4<f32>,        // xyz = linear color, w = intensity
    sky_zenith: vec4<f32>,       // xyz = linear color, w = fog_density
    sky_horizon: vec4<f32>,      // xyz = linear color, w = fog_height_falloff
    ground_ambient: vec4<f32>,   // xyz = linear color, w = exposure
    map_params: vec4<f32>,       // x = size_m, y = water_level, z = contour_on, w = passability_on
    los_params: vec4<f32>,       // xy = origin_xz, z = radius_m, w = active (>0.5)
    screen_params: vec4<f32>,    // x = width, y = height, z = shadow_inv_res, w = cloud_amount
};

@group(0) @binding(0)
var<uniform> u_frame: FrameUniforms;

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) ndc: vec2<f32>,
};

@vertex
fn vs_sky(@builtin(vertex_index) vid: u32) -> VsOut {
    var positions = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(3.0, -1.0),
        vec2<f32>(-1.0, 3.0),
    );
    let p = positions[vid];
    var out: VsOut;
    out.clip_pos = vec4<f32>(p, 0.9999, 1.0);
    out.ndc = p;
    return out;
}

fn hash21(p: vec2<f32>) -> f32 {
    let h = dot(p, vec2<f32>(127.1, 311.7));
    return fract(sin(h) * 43758.5453123);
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

fn fbm_clouds(p: vec2<f32>) -> f32 {
    var v = 0.0;
    var a = 0.5;
    var q = p;
    for (var i = 0; i < 4; i++) {
        v += a * vnoise(q);
        q = q * 2.07 + vec2<f32>(17.3, -9.1);
        a *= 0.5;
    }
    return v;
}

fn aces_tonemap(x: vec3<f32>) -> vec3<f32> {
    let a = 2.51;
    let b = 0.03;
    let c = 2.43;
    let d = 0.59;
    let e = 0.14;
    return clamp((x * (a * x + b)) / (x * (c * x + d) + e), vec3<f32>(0.0), vec3<f32>(1.0));
}

fn linear_to_srgb(c: vec3<f32>) -> vec3<f32> {
    return pow(max(c, vec3<f32>(0.0)), vec3<f32>(1.0 / 2.2));
}

@fragment
fn fs_sky(in: VsOut) -> @location(0) vec4<f32> {
    let world_far = u_frame.inv_view_proj * vec4<f32>(in.ndc, 1.0, 1.0);
    let world_dir = normalize(world_far.xyz / world_far.w - u_frame.camera_pos.xyz);

    let sun_dir = normalize(u_frame.sun_dir.xyz);
    let elev = clamp(world_dir.y, -0.1, 1.0);
    let horizon_t = pow(1.0 - max(elev, 0.0), 3.4);

    var sky = mix(u_frame.sky_zenith.xyz, u_frame.sky_horizon.xyz, horizon_t);

    // Subtle procedural high-altitude cloud wisps.
    let cloud_amt = u_frame.screen_params.w;
    if (world_dir.y > 0.02) {
        let uv = world_dir.xz / (world_dir.y + 0.16) * 1.4 + vec2<f32>(u_frame.camera_pos.w * 0.004, 0.0);
        let c = fbm_clouds(uv);
        let cloud_mask = smoothstep(0.56 - cloud_amt * 0.25, 0.84 - cloud_amt * 0.12, c)
            * smoothstep(0.02, 0.18, world_dir.y);
        let cloud_lit = mix(u_frame.sky_horizon.xyz * 1.06, u_frame.sun_color.xyz * 0.95 + vec3<f32>(0.35), 0.35);
        sky = mix(sky, cloud_lit, cloud_mask * (0.35 + cloud_amt * 0.45));
    }

    // Mie forward scatter glow + crisp sun disc.
    let sun_dot = max(dot(world_dir, sun_dir), 0.0);
    let mie = pow(sun_dot, 8.0) * 0.28 + pow(sun_dot, 96.0) * 0.55;
    let sun_disc = smoothstep(0.99935, 0.99985, sun_dot) * 4.2;
    sky += u_frame.sun_color.xyz * (mie + sun_disc) * (1.0 - cloud_amt * 0.65);

    let mapped = linear_to_srgb(aces_tonemap(sky * u_frame.ground_ambient.w));
    return vec4<f32>(mapped, 1.0);
}
