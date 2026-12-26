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
    map_params: vec4<f32>,       // x = size_m, y = water_level, z = contour_on, w = passability_on
    los_params: vec4<f32>,       // xy = origin_xz, z = radius_m, w = active
    screen_params: vec4<f32>,    // x = width, y = height, z = shadow_inv_res, w = cloud_amount
};

@group(0) @binding(0)
var<uniform> u_frame: FrameUniforms;

@group(1) @binding(0)
var t_shadow: texture_depth_2d;
@group(1) @binding(1)
var s_shadow: sampler_comparison;

@group(2) @binding(0)
var t_splat: texture_2d<f32>;         // R=forest, G=farmland, B=cobble_plaza, A=river_bank
@group(2) @binding(1)
var t_tac: texture_2d<f32>;           // R=passability, G=cover, B=road_mask, A=seed_hash
@group(2) @binding(2)
var t_los: texture_2d<f32>;           // R=smoothed los visibility mask
@group(2) @binding(3)
var t_alb_arr: texture_2d_array<f32>; // 0=grass,1=crop,2=plowed,3=forest,4=rock,5=cobble,6=gravel
@group(2) @binding(4)
var t_nrm_arr: texture_2d_array<f32>; // rgb=tangent normal, a=scalar height for height-blending
@group(2) @binding(5)
var s_linear: sampler;
@group(2) @binding(6)
var s_aniso: sampler;

struct VsIn {
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
};

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
};

@vertex
fn vs_terrain(in: VsIn) -> VsOut {
    var out: VsOut;
    out.world_pos = in.pos;
    out.world_normal = in.normal;
    out.uv = in.uv;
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

fn fbm2(p: vec2<f32>) -> f32 {
    return vnoise(p) * 0.66 + vnoise(p * 2.13 + vec2<f32>(7.1, 3.3)) * 0.34;
}

fn fbm3(p: vec2<f32>) -> f32 {
    return vnoise(p) * 0.56 + vnoise(p * 2.13 + vec2<f32>(7.1, 3.3)) * 0.29 + vnoise(p * 4.47 - vec2<f32>(2.7, 5.1)) * 0.15;
}

// AAA Height-based blend factor: lets higher pebbles/cobbles/grass tufts poke naturally through borders!
fn height_blend_factor(h_base: f32, h_top: f32, weight: f32) -> f32 {
    let depth = 0.26;
    let b = h_base * (1.0 - weight);
    let t = h_top * weight;
    let ma = max(b, t) - depth;
    let wb = max(b - ma, 0.0);
    let wt = max(t - ma, 0.0);
    return wt / max(wb + wt, 1e-4);
}

struct ParcelInfo {
    cell_hash: f32,
    edge_m: f32,
    angle: f32,
};

fn sample_parcel_analytical(xz: vec2<f32>, seed_off: f32) -> ParcelInfo {
    let macro_n = vnoise(xz * 0.0006 + vec2<f32>(seed_off * 1.3, seed_off * 0.7));
    var angle = 0.22;
    if (macro_n >= 0.33 && macro_n < 0.66) {
        angle = -0.38;
    } else if (macro_n >= 0.66) {
        angle = 0.65;
    }

    let wx = xz.x + (vnoise(xz * 0.0018 + vec2<f32>(11.3, seed_off)) - 0.5) * 42.0;
    let wz = xz.y + (vnoise(xz * 0.0018 + vec2<f32>(seed_off, 23.7)) - 0.5) * 42.0;
    let ca = cos(angle);
    let sa = sin(angle);
    let rx = wx * ca - wz * sa;
    let rz = wx * sa + wz * ca;

    let cell_w = 220.0;
    let cell_h = 135.0;
    let row_i = floor(rz / cell_h);
    let row_shift = hash21(vec2<f32>(row_i, seed_off + 17.0)) * cell_w;
    let gx = (rx + row_shift) / cell_w;
    let gz = rz / cell_h;

    let ix = floor(gx);
    let iz = floor(gz);
    let fx = gx - ix;
    let fz = gz - iz;

    let dx_m = min(fx, 1.0 - fx) * cell_w;
    let dz_m = min(fz, 1.0 - fz) * cell_h;
    let edge_m = min(dx_m, dz_m);
    let ch = hash21(vec2<f32>(ix + seed_off * 3.1, iz - seed_off * 1.9));

    var info: ParcelInfo;
    info.cell_hash = ch;
    info.edge_m = edge_m;
    info.angle = angle;
    return info;
}

fn sample_shadow_pcf(world_pos: vec3<f32>, normal: vec3<f32>) -> f32 {
    let sun_dir = normalize(u_frame.sun_dir.xyz);
    let ndl = max(dot(normal, sun_dir), 0.0);
    let offset_pos = world_pos + normal * (1.2 + (1.0 - ndl) * 2.2);
    let ls = u_frame.light_view_proj * vec4<f32>(offset_pos, 1.0);
    let proj = ls.xyz / ls.w;
    let uv = vec2<f32>(proj.x * 0.5 + 0.5, 0.5 - proj.y * 0.5);
    if (uv.x < 0.002 || uv.x > 0.998 || uv.y < 0.002 || uv.y > 0.998 || proj.z < 0.0 || proj.z > 1.0) {
        return 1.0;
    }
    let texel = u_frame.screen_params.z;
    let bias = u_frame.sun_dir.w;
    let depth = proj.z - bias;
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

fn sample_layer_alb(uv: vec2<f32>, layer: i32) -> vec4<f32> {
    let s = textureSample(t_alb_arr, s_aniso, uv, layer);
    return vec4<f32>(pow(max(s.rgb, vec3<f32>(0.0)), vec3<f32>(2.2)), s.a);
}

// Returns xyz = tangent normal, w = scalar height [0..1] for height-blending.
fn sample_layer_nrm_h(uv: vec2<f32>, layer: i32) -> vec4<f32> {
    let s = textureSample(t_nrm_arr, s_aniso, uv, layer);
    return vec4<f32>(s.xyz * 2.0 - 1.0, s.a);
}

@fragment
fn fs_terrain(in: VsOut) -> @location(0) vec4<f32> {
    let N = normalize(in.world_normal);
    let wp = in.world_pos;
    let cam_dist = distance(u_frame.camera_pos.xyz, wp);

    // Dual-scale organic UV warp eliminates visible pixel boundaries & biome seams.
    let warp_x = (fbm2(wp.xz * 0.018) - 0.5) * 14.0;
    let warp_z = (fbm2(wp.xz * 0.018 + vec2<f32>(19.3, 7.1)) - 0.5) * 14.0;
    let splat_uv = clamp(in.uv + vec2<f32>(warp_x, warp_z) / u_frame.map_params.x, vec2<f32>(0.0), vec2<f32>(1.0));
    let splat = textureSample(t_splat, s_linear, splat_uv);
    let tac = textureSample(t_tac, s_linear, in.uv);

    // Crisp unwarped cobble/plaza mask so urban rectangles stay tidy while edges still height-blend.
    let raw_splat = textureSample(t_splat, s_linear, in.uv);
    let w_forest = smoothstep(0.12, 0.78, splat.r);
    let w_farm = smoothstep(0.14, 0.68, splat.g);
    let w_cobble = smoothstep(0.28, 0.76, raw_splat.b);
    let w_bank = smoothstep(0.14, 0.76, splat.a);
    let w_rock = smoothstep(0.85, 0.64, N.y);

    let passability = tac.r;
    let cover = tac.g;
    let road_mask = tac.b;
    let seed_hash = tac.a * 41.7;

    // Dual-scale anti-tiling UVs (rotated far layer completely breaks repetition!).
    let uv_near = wp.xz * 0.052;
    let uv_rot = vec2<f32>(wp.x * 0.80 - wp.z * 0.60, wp.x * 0.60 + wp.z * 0.80) * 0.017;
    let n_macro_a = fbm3(wp.xz * 0.0042);
    let n_macro_b = fbm3(wp.xz * 0.011 + vec2<f32>(43.1, 17.9));
    let moisture = mix(0.82, 1.14, n_macro_a * 0.65 + n_macro_b * 0.35);

    // Base harmonized Meadow Grass (layer 0) — muted lush European summer tone.
    let grass_a = sample_layer_alb(uv_near, 0);
    let grass_b = sample_layer_alb(uv_rot + vec2<f32>(0.37, 0.61), 0);
    let grass_nh = sample_layer_nrm_h(uv_near, 0);
    var albedo = mix(grass_a.rgb, grass_b.rgb, 0.42) * moisture * vec3<f32>(0.84, 0.86, 0.78);
    var rough = grass_a.a;
    var t_nrm = grass_nh.xyz;
    var cur_h = grass_nh.w;

    // Analytical Central European Farmland Parcels (muted realistic palette, zero neon!).
    if (w_farm > 0.01) {
        let parcel = sample_parcel_analytical(wp.xz, seed_hash);
        let ca = cos(parcel.angle);
        let sa = sin(parcel.angle);
        let ruv = vec2<f32>(wp.x * ca - wp.z * sa, wp.x * sa + wp.z * ca) * 0.050;

        let crop_tex = sample_layer_alb(ruv, 1);
        let crop_nh = sample_layer_nrm_h(ruv, 1);
        let plow_tex = sample_layer_alb(ruv * 0.82, 2);
        let plow_nh = sample_layer_nrm_h(ruv * 0.82, 2);

        // Harmonized late-summer European crop tints (multiplied on warm straw base).
        let crop_a = vec3<f32>(0.96, 0.78, 0.36);    // Harvest wheat
        let crop_b = vec3<f32>(0.48, 0.68, 0.30);    // Winter barley
        let crop_c = vec3<f32>(0.76, 0.64, 0.36);    // Ripening rye / oat
        let crop_d = vec3<f32>(0.56, 0.72, 0.34);    // Clover / alfalfa
        let crop_e = vec3<f32>(1.04, 0.88, 0.32);    // Muted late rapeseed
        var c_tint = mix(crop_a, crop_b, smoothstep(0.0, 0.35, parcel.cell_hash));
        c_tint = mix(c_tint, crop_c, smoothstep(0.28, 0.62, parcel.cell_hash));
        c_tint = mix(c_tint, crop_d, smoothstep(0.55, 0.84, parcel.cell_hash));
        c_tint = mix(c_tint, crop_e, smoothstep(0.84, 1.0, parcel.cell_hash));

        var farm_alb = grass_a.rgb * mix(0.82, 1.14, parcel.cell_hash) * moisture;
        var farm_nh = grass_nh;
        var farm_r = grass_a.a;
        if (parcel.cell_hash > 0.30 && parcel.cell_hash <= 0.80) {
            farm_alb = crop_tex.rgb * c_tint * moisture;
            // Soften crop row normal strength so fields look like wind-swept grain, not corduroy!
            farm_nh = vec4<f32>(crop_nh.xyz * vec3<f32>(0.42, 0.42, 1.0), crop_nh.w);
            farm_r = crop_tex.a;
        } else if (parcel.cell_hash > 0.80) {
            farm_alb = plow_tex.rgb * mix(0.86, 1.12, n_macro_b);
            farm_nh = plow_nh;
            farm_r = plow_tex.a;
        }

        // Subtle organic grassy field boundary strip (softened, never harsh straight black lines).
        let edge_f = 1.0 - smoothstep(1.0, 6.0, parcel.edge_m + (n_macro_b - 0.5) * 2.2);
        farm_alb = mix(farm_alb, grass_b.rgb * vec3<f32>(0.72, 0.82, 0.66), edge_f * 0.72);

        let hb = height_blend_factor(cur_h, farm_nh.w, w_farm);
        albedo = mix(albedo, farm_alb, hb);
        t_nrm = mix(t_nrm, farm_nh.xyz, hb);
        rough = mix(rough, farm_r, hb);
        cur_h = mix(cur_h, farm_nh.w, hb);
    }

    // Forest floor (layer 3) — height-blended so moss/humus naturally feathers into meadow!
    if (w_forest > 0.01) {
        let f_alb = sample_layer_alb(uv_near * 1.08, 3);
        let f_nh = sample_layer_nrm_h(uv_near * 1.08, 3);
        let hb = height_blend_factor(cur_h, f_nh.w, w_forest);
        albedo = mix(albedo, f_alb.rgb * mix(0.86, 1.12, n_macro_a), hb);
        t_nrm = mix(t_nrm, f_nh.xyz, hb);
        rough = mix(rough, f_alb.a, hb);
        cur_h = mix(cur_h, f_nh.w, hb);
    }

    // Riverbank wet gravel & sand (layer 6) — height-blended shoreline pebbles!
    if (w_bank > 0.01) {
        let g_alb = sample_layer_alb(uv_near * 1.65, 6);
        let g_nh = sample_layer_nrm_h(uv_near * 1.65, 6);
        let hb = height_blend_factor(cur_h, g_nh.w, w_bank);
        albedo = mix(albedo, g_alb.rgb, hb);
        t_nrm = mix(t_nrm, g_nh.xyz, hb);
        rough = mix(rough, g_alb.a, hb);
        cur_h = mix(cur_h, g_nh.w, hb);
    }

    // European cobblestone plazas / town courtyards (layer 5) — grass/moss peeks into low mortar joints!
    if (w_cobble > 0.01) {
        let c_alb = sample_layer_alb(wp.xz * 0.145, 5);
        let c_nh = sample_layer_nrm_h(wp.xz * 0.145, 5);
        let hb = height_blend_factor(cur_h, c_nh.w, w_cobble);
        albedo = mix(albedo, c_alb.rgb, hb);
        t_nrm = mix(t_nrm, c_nh.xyz, hb);
        rough = mix(rough, c_alb.a, hb);
        cur_h = mix(cur_h, c_nh.w, hb);
    }

    // Steep rock / cliff strata (layer 4).
    if (w_rock > 0.01) {
        let r_alb = sample_layer_alb(wp.xz * 0.045, 4);
        let r_nh = sample_layer_nrm_h(wp.xz * 0.045, 4);
        let hb = height_blend_factor(cur_h, r_nh.w, w_rock);
        albedo = mix(albedo, r_alb.rgb, hb);
        t_nrm = mix(t_nrm, r_nh.xyz, hb);
        rough = mix(rough, r_alb.a, hb);
    }

    // Wet shoreline darkening near water level.
    let water_y = u_frame.map_params.y;
    if (water_y > -50.0) {
        let wet = 1.0 - smoothstep(water_y - 0.5, water_y + 1.8, wp.y);
        albedo *= mix(1.0, 0.52, wet);
        rough = mix(rough, 0.28, wet);
    }

    // World-space tangent normal perturbation.
    let up_ref = select(vec3<f32>(1.0, 0.0, 0.0), vec3<f32>(0.0, 0.0, 1.0), abs(N.x) > 0.9);
    let T = normalize(cross(up_ref, N));
    let B = normalize(cross(N, T));
    let n_detail_fade = clamp(1.0 - cam_dist / 2200.0, 0.15, 1.0);
    let n = normalize(mix(N, normalize(T * t_nrm.x + B * t_nrm.y + N * t_nrm.z), 0.78 * n_detail_fade));

    // Lighting: Sun diffuse + hemisphere ambient + subtle specular + 3x3 PCF shadow.
    let sun_dir = normalize(u_frame.sun_dir.xyz);
    let view_dir = normalize(u_frame.camera_pos.xyz - wp);
    let ndl = max(dot(n, sun_dir), 0.0);
    let shadow = sample_shadow_pcf(wp, N);

    let hemi_t = clamp(n.y * 0.5 + 0.5, 0.0, 1.0);
    let ambient = mix(u_frame.ground_ambient.xyz, u_frame.sky_zenith.xyz * 0.55 + u_frame.sky_horizon.xyz * 0.45, hemi_t);

    let half_v = normalize(sun_dir + view_dir);
    let spec_pow = mix(14.0, 56.0, 1.0 - rough);
    let spec = pow(max(dot(n, half_v), 0.0), spec_pow) * (1.0 - rough) * 0.16 * ndl * shadow;

    var color = albedo * (ambient + u_frame.sun_color.xyz * u_frame.sun_color.w * ndl * shadow)
        + u_frame.sun_color.xyz * spec;

    // Tactical Overlay 1: Topographic Contour Lines (`T`).
    if (u_frame.map_params.z > 0.5) {
        let h = wp.y;
        let minor_step = 10.0;
        let major_step = 50.0;
        let fw = max(fwidth(h), 0.001);
        let d_minor = abs(fract(h / minor_step + 0.5) - 0.5) * minor_step;
        let d_major = abs(fract(h / major_step + 0.5) - 0.5) * major_step;
        let minor_line = 1.0 - smoothstep(fw * 0.4, fw * 1.45, d_minor);
        let major_line = 1.0 - smoothstep(fw * 0.5, fw * 2.1, d_major);
        let fade = clamp(1.0 - cam_dist / 3600.0, 0.30, 1.0);
        color = mix(color, vec3<f32>(0.04, 0.032, 0.018), minor_line * 0.42 * fade);
        color = mix(color, vec3<f32>(0.96, 0.72, 0.18), major_line * 0.68 * fade);
    }

    // Tactical Overlay 2: Passability & Cover (`V`).
    if (u_frame.map_params.w > 0.5) {
        var tac_col = vec3<f32>(0.15, 0.65, 0.25);
        if (passability < 0.08) {
            tac_col = vec3<f32>(0.85, 0.14, 0.10);
        } else if (road_mask > 0.45) {
            tac_col = vec3<f32>(0.35, 0.85, 0.98);
        } else if (cover > 0.38) {
            tac_col = vec3<f32>(0.12, 0.72, 0.26);
        } else if (passability < 0.52) {
            tac_col = vec3<f32>(0.86, 0.58, 0.14);
        } else {
            tac_col = vec3<f32>(0.68, 0.76, 0.22);
        }
        color = mix(color, tac_col, 0.38);
    }

    // Tactical Overlay 3: Smooth Anti-Pixelated 3D Line of Sight (`C`).
    if (u_frame.los_params.w > 0.5) {
        let origin = u_frame.los_params.xy;
        let radius = u_frame.los_params.z;
        let delta = wp.xz - origin;
        let dist = length(delta);
        if (dist <= radius + 14.0) {
            let luv = (delta / (radius * 2.0)) + vec2<f32>(0.5);
            let lv = textureSample(t_los, s_linear, clamp(luv, vec2<f32>(0.0), vec2<f32>(1.0))).r;
            if (dist <= radius && lv > 0.02) {
                let c_blocked = vec3<f32>(0.82, 0.14, 0.12);
                let c_partial = vec3<f32>(0.98, 0.70, 0.12);
                let c_clear = vec3<f32>(0.08, 0.92, 0.38);
                let t1 = smoothstep(0.18, 0.56, lv);
                let t2 = smoothstep(0.72, 0.94, lv);
                let los_col = mix(mix(c_blocked, c_partial, t1), c_clear, t2);
                let los_alpha = mix(mix(0.22, 0.36, t1), 0.38, t2);
                color = mix(color, los_col, los_alpha);
            }
            let ring = 1.0 - smoothstep(1.2, 5.2, abs(dist - radius));
            let center_ring = 1.0 - smoothstep(3.0, 9.0, abs(dist - 12.0));
            let center_dot = 1.0 - smoothstep(2.0, 4.5, dist);
            color = mix(color, vec3<f32>(0.95, 0.98, 1.0), max(ring * 0.72, center_ring * 0.85));
            color = mix(color, vec3<f32>(1.0, 0.92, 0.15), center_dot);
        }
    }

    // Height-aware exponential atmospheric distance fog.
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
