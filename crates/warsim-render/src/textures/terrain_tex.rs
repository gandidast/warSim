use std::f32::consts::TAU;

use rayon::prelude::*;

use crate::textures::{
    PbrTexture, clamp_u8, height_to_normal_with_height_rgba, tile_fbm, tile_value_noise,
    tile_voronoi,
};

const TEX_SIZE: usize = 512;
const TEX_U32: u32 = TEX_SIZE as u32;
const INV_TEX: f32 = 1.0 / TEX_SIZE as f32;

#[inline]
fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

#[inline]
fn lerp3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [lerp(a[0], b[0], t), lerp(a[1], b[1], t), lerp(a[2], b[2], t)]
}

#[inline]
fn mul3(a: [f32; 3], s: f32) -> [f32; 3] {
    [a[0] * s, a[1] * s, a[2] * s]
}

#[inline]
fn fade(t: f32) -> f32 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

#[inline]
fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Deterministic integer hash wrapped independently modulo `px` and `py`.
#[inline]
fn tile_hash_xy(x: i32, y: i32, px: i32, py: i32, seed: u64) -> f32 {
    let wx = x.rem_euclid(px.max(1));
    let wy = y.rem_euclid(py.max(1));
    let mut h = (wx as i64 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (wy as i64 as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9)
        ^ seed.wrapping_mul(0x94D0_49BB_1331_11EB);
    h = (h ^ (h >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h = (h ^ (h >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    h ^= h >> 31;
    ((h >> 40) as f32) * (1.0 / (1u64 << 24) as f32)
}

/// Seamless anisotropic value noise on UV domain `[0, 1)`.
#[inline]
fn tile_noise_xy(u: f32, v: f32, px: i32, py: i32, seed: u64) -> f32 {
    let mx = px.max(1);
    let my = py.max(1);
    let x = u.rem_euclid(1.0) * mx as f32;
    let y = v.rem_euclid(1.0) * my as f32;
    let ix = x.floor() as i32;
    let iy = y.floor() as i32;
    let fx = fade(x - ix as f32);
    let fy = fade(y - iy as f32);

    let v00 = tile_hash_xy(ix, iy, mx, my, seed);
    let v10 = tile_hash_xy(ix + 1, iy, mx, my, seed);
    let v01 = tile_hash_xy(ix, iy + 1, mx, my, seed);
    let v11 = tile_hash_xy(ix + 1, iy + 1, mx, my, seed);
    lerp(lerp(v00, v10, fx), lerp(v01, v11, fx), fy)
}

/// Seamless anisotropic multi-octave fBm on UV domain `[0, 1)`.
fn tile_fbm_xy(u: f32, v: f32, base_px: i32, base_py: i32, octaves: u32, seed: u64) -> f32 {
    let mut sum = 0.0f32;
    let mut amp = 0.5f32;
    let mut norm = 0.0f32;
    let mut px = base_px.max(1);
    let mut py = base_py.max(1);
    for i in 0..octaves {
        sum += amp * tile_noise_xy(u, v, px, py, seed.wrapping_add(i as u64 * 7919));
        norm += amp;
        amp *= 0.5;
        px = (px * 2).min(TEX_SIZE as i32);
        py = (py * 2).min(TEX_SIZE as i32);
    }
    if norm > 0.0 { sum / norm } else { 0.0 }
}

fn build_layer(
    normal_strength: f32,
    eval: impl Fn(f32, f32) -> ([f32; 3], f32, f32) + Sync,
) -> PbrTexture {
    let mut albedo = vec![0u8; TEX_SIZE * TEX_SIZE * 4];
    let mut heights = vec![0.0f32; TEX_SIZE * TEX_SIZE];

    albedo
        .par_chunks_mut(TEX_SIZE * 4)
        .zip(heights.par_chunks_mut(TEX_SIZE))
        .enumerate()
        .for_each(|(y, (a_row, h_row))| {
            let v = y as f32 * INV_TEX;
            for x in 0..TEX_SIZE {
                let u = x as f32 * INV_TEX;
                let (rgb, rough, h) = eval(u, v);
                let i = x * 4;
                a_row[i] = clamp_u8(rgb[0]);
                a_row[i + 1] = clamp_u8(rgb[1]);
                a_row[i + 2] = clamp_u8(rgb[2]);
                a_row[i + 3] = clamp_u8(rough);
                h_row[x] = h.clamp(0.0, 1.0);
            }
        });

    let normal = height_to_normal_with_height_rgba(&heights, TEX_U32, TEX_U32, normal_strength);
    PbrTexture {
        width: TEX_U32,
        height: TEX_U32,
        albedo,
        normal,
    }
}

/// Layer 0: Meadow Grass — muted Central European late-summer meadow (`#4D6333`..`#62763F`),
/// fine directional blades and tufts, subtle clover patches, and faint loam peek-through.
fn sample_meadow_grass(u: f32, v: f32) -> ([f32; 3], f32, f32) {
    let macro_n = tile_fbm(u, v, 4, 4, 101);
    let mid_n = tile_fbm(u, v, 10, 3, 107);
    let dry_patch = smoothstep(0.55, 0.86, tile_fbm(u, v, 6, 3, 113));

    // Gentle periodic wind sway so blade streaks curve organically without seams.
    let sway_u = (v * TAU * 3.0).sin() * 0.020 + (tile_fbm(u, v, 8, 2, 127) - 0.5) * 0.044;
    let sway_v = (u * TAU * 2.0).cos() * 0.016 + (tile_fbm(u, v, 8, 2, 131) - 0.5) * 0.036;

    let blade_a = tile_fbm_xy(u + sway_u, v + sway_v * 0.4, 156, 26, 2, 137);
    let blade_b = tile_fbm_xy(u - sway_u * 0.85, v + sway_v, 118, 32, 2, 149);
    let blade_fine = tile_noise_xy(u + sway_u * 1.15, v, 248, 56, 151);

    let (clump_d, clump_edge, clump_id) = tile_voronoi(u, v, 20, 157);
    let clump = (1.0 - smoothstep(0.0, 0.72, clump_d)) * 0.7 + clump_id * 0.3;

    // Subtle clover pockets blended into sheltered hollows.
    let (clover_d, _, clover_id) = tile_voronoi(u, v, 32, 163);
    let clover_zone = smoothstep(0.54, 0.78, mid_n) * smoothstep(0.24, 0.62, clump_edge);
    let clover_leaf =
        clover_zone * smoothstep(0.32, 0.14, clover_d) * smoothstep(0.30, 0.70, clover_id);

    // Muted Central European late-summer meadow sRGB palette (`#4D6333`..`#62763F`).
    let grass_shadow = [0.215, 0.275, 0.145];
    let grass_deep = [0.302, 0.388, 0.200]; // #4D6333
    let grass_mid = [0.345, 0.427, 0.224];
    let grass_lush = [0.384, 0.463, 0.247]; // #62763F
    let grass_tip = [0.435, 0.494, 0.275];
    let dry_straw = [0.478, 0.455, 0.302];
    let damp_soil = [0.290, 0.247, 0.188];
    let clover_col = [0.275, 0.373, 0.212];

    let blades = (blade_a * 0.46 + blade_b * 0.34 + blade_fine * 0.20).clamp(0.0, 1.0);
    let patch = (macro_n * 0.62 + clump * 0.38).clamp(0.0, 1.0);
    let mut rgb = lerp3(grass_deep, grass_mid, smoothstep(0.20, 0.60, patch));
    rgb = lerp3(rgb, grass_lush, smoothstep(0.48, 0.88, patch));
    rgb = lerp3(grass_shadow, rgb, smoothstep(0.14, 0.56, blades));
    rgb = lerp3(rgb, grass_tip, smoothstep(0.62, 0.94, blades) * 0.55);
    rgb = lerp3(rgb, dry_straw, dry_patch * smoothstep(0.50, 0.88, blades) * 0.42);

    // Subtle soil peek-through in deepest turf hollows.
    let soil_mask = (1.0 - smoothstep(0.12, 0.34, blades)) * (1.0 - macro_n) * 0.45;
    rgb = lerp3(rgb, damp_soil, soil_mask);

    // Muted clover leaf clusters.
    rgb = lerp3(rgb, clover_col, clover_leaf * 0.62);

    // Height stays above recessed cobblestone mortar so grass peeks cleanly through joints.
    let height = (0.10
        + macro_n * 0.14
        + clump * 0.20
        + blade_a * 0.24
        + blade_b * 0.18
        + blade_fine * 0.08
        + clover_leaf * 0.05)
        .clamp(0.0, 1.0);
    let rough = lerp(0.95, 0.84, blades * 0.65 + clover_leaf * 0.35);
    (rgb, rough, height)
}

/// Layer 1: Crop Field — bright-neutral warm wheat/barley stalks in crisp rows running along `v`,
/// moderately desaturated so shader crop tints look natural.
fn sample_crop_field(u: f32, v: f32) -> ([f32; 3], f32, f32) {
    let macro_n = tile_fbm(u, v, 4, 3, 211);
    let row_warp = (tile_fbm(u, v, 4, 3, 223) - 0.5) * 0.012 + (v * TAU * 2.0).sin() * 0.003;

    // 20 crisp parallel crop rows spaced along u, running along v.
    let row_phase = (u + row_warp) * TAU * 20.0;
    let row_wave = 0.5 + 0.5 * row_phase.cos();
    let row_profile = row_wave.powf(0.70);
    let row_var = lerp(0.90, 1.07, tile_noise_xy(u + row_warp, v, 20, 4, 227));

    // Gentle diagonal wind ripples across the canopy (integer frequencies -> seamless).
    let wind_phase = u * TAU * 2.0 + v * TAU * 3.0 + tile_fbm(u, v, 3, 3, 229) * 2.4;
    let wind_wave = wind_phase.sin() * 0.5 + 0.5;
    let wind_bend = wind_phase.cos() * 0.005;

    // Crisp grain stalks aligned along v and dappled grain ears.
    let stalk_a = tile_fbm_xy(u + wind_bend, v, 196, 22, 2, 233);
    let stalk_b = tile_noise_xy(u + row_warp * 0.5 - wind_bend * 0.5, v, 256, 44, 239);
    let (head_d, _, head_id) = tile_voronoi(u + wind_bend, v, 52, 241);
    let grain_head = smoothstep(0.40, 0.08, head_d) * lerp(0.45, 1.0, head_id);
    let chaff = tile_value_noise(u, v, 256, 251);

    // Moderately desaturated warm wheat/barley base for natural shader tint multiplication.
    let stubble_shadow = [0.38, 0.34, 0.26];
    let trough_col = [0.44, 0.41, 0.32];
    let mid_col = [0.66, 0.63, 0.51];
    let ear_col = [0.75, 0.70, 0.56];
    let crest_col = [0.81, 0.78, 0.65];

    let canopy = (row_profile * 0.56 + stalk_a * 0.28 + stalk_b * 0.16).clamp(0.0, 1.0);
    let mut rgb = lerp3(stubble_shadow, trough_col, smoothstep(0.0, 0.26, row_profile));
    rgb = lerp3(rgb, mid_col, smoothstep(0.16, 0.58, canopy));
    rgb = lerp3(rgb, ear_col, grain_head * row_profile * 0.36);
    rgb = lerp3(rgb, crest_col, smoothstep(0.56, 0.96, canopy) * 0.58);

    let mod_light = row_var * lerp(0.93, 1.05, macro_n) * lerp(0.95, 1.05, wind_wave);
    rgb = mul3(rgb, mod_light);

    let height = (0.12
        + row_profile * 0.42
        + stalk_a * 0.24
        + stalk_b * 0.09
        + grain_head * 0.10
        + wind_wave * 0.04
        + chaff * 0.02)
        .clamp(0.0, 1.0);
    let rough = lerp(0.94, 0.82, row_profile * 0.60 + grain_head * 0.40);
    (rgb, rough, height)
}

/// Layer 2: Plowed Farmland Soil — deep earthy brown-gray loam (`#594839`..`#705C49`)
/// with 14 warped furrows, turned soil clods, and tiny pale limestone pebbles.
fn sample_plowed_soil(u: f32, v: f32) -> ([f32; 3], f32, f32) {
    let macro_n = tile_fbm(u, v, 5, 3, 307);
    let silt_n = tile_fbm(u, v, 14, 3, 311);

    // Subtle organic wander so worked furrows feel naturally tilled.
    let warp_v = (tile_fbm_xy(u, v, 4, 8, 3, 313) - 0.5) * 0.019
        + (tile_value_noise(u, v, 18, 317) - 0.5) * 0.006;

    // 14 parallel furrow ridges extending along u (varying across v).
    let phase = (v + warp_v) * TAU * 14.0;
    let raw_wave = (phase.sin() + 0.16 * (2.0 * phase).sin()) * 0.87;
    let furrow = (raw_wave * 0.5 + 0.5).clamp(0.0, 1.0);
    let furrow_var = lerp(0.86, 1.10, tile_noise_xy(u, v + warp_v, 4, 14, 331));

    // Horizontal drag striations along u.
    let drag = tile_fbm_xy(u, v + warp_v, 18, 96, 2, 337);

    // Medium turned clods + fine granular soil crumbs.
    let cu = u + (silt_n - 0.5) * 0.025;
    let cv = v + (macro_n - 0.5) * 0.025;
    let (clod_d, clod_edge, clod_id) = tile_voronoi(cu, cv, 28, 347);
    let clod_shape =
        (1.0 - smoothstep(0.08, 0.72, clod_d)).powf(1.25) * smoothstep(0.01, 0.20, clod_edge);
    let clod_weight = lerp(0.55, 1.0, furrow) * lerp(0.75, 1.05, clod_id);

    let (crumb_d, crumb_edge, crumb_id) = tile_voronoi(u, v, 64, 349);
    let crumb = (1.0 - smoothstep(0.05, 0.65, crumb_d)) * smoothstep(0.0, 0.16, crumb_edge);
    let micro = tile_fbm(u, v, 48, 3, 353);

    // Deep earthy brown-gray loam palette (`#594839`..`#705C49`).
    let moist_trough = [0.245, 0.205, 0.172];
    let loam_dark = [0.349, 0.282, 0.224]; // #594839
    let loam_light = [0.439, 0.361, 0.286]; // #705C49
    let dry_crest = [0.505, 0.430, 0.355];
    let silt_gray = [0.388, 0.350, 0.305];

    let shade_h = (furrow * 0.64 + clod_shape * 0.22 + micro * 0.14).clamp(0.0, 1.0);
    let mut rgb = lerp3(moist_trough, loam_dark, smoothstep(0.06, 0.38, shade_h));
    rgb = lerp3(rgb, loam_light, smoothstep(0.36, 0.72, shade_h));
    rgb = lerp3(rgb, dry_crest, smoothstep(0.68, 0.96, shade_h) * 0.60);
    rgb = lerp3(rgb, silt_gray, smoothstep(0.54, 0.86, silt_n) * 0.28);

    // Darken crevices between turned dirt clods.
    let clod_ao = lerp(0.68, 1.0, smoothstep(0.0, 0.16, clod_edge));
    let crumb_ao = lerp(0.84, 1.0, smoothstep(0.0, 0.14, crumb_edge));
    rgb = mul3(rgb, furrow_var * clod_ao * crumb_ao * lerp(0.89, 1.07, crumb_id));

    // Tiny scattered pale limestone pebbles.
    let (peb_d, _, peb_id) = tile_voronoi(u, v, 56, 359);
    let mut pebble_bump = 0.0f32;
    if peb_id > 0.865 {
        let radius = lerp(0.09, 0.17, (peb_id - 0.865) / 0.135);
        let pebble = smoothstep(radius, radius * 0.40, peb_d);
        if pebble > 0.01 {
            let p_base = lerp3([0.56, 0.54, 0.49], [0.68, 0.65, 0.59], crumb_id);
            let p_col = mul3(p_base, lerp(0.76, 1.02, furrow));
            rgb = lerp3(rgb, p_col, pebble * 0.88);
            pebble_bump = pebble * 0.11;
        }
    }

    let height = (0.06
        + furrow * 0.48
        + drag * 0.06
        + clod_shape * clod_weight * 0.21
        + crumb * 0.08
        + micro * 0.05
        + pebble_bump)
        .clamp(0.0, 1.0);
    // Damp furrow troughs are slightly less rough than dry dusty ridge crests.
    let rough = lerp(0.80, 0.95, smoothstep(0.10, 0.72, furrow) * 0.75 + micro * 0.25);
    (rgb, rough, height)
}

/// Layer 3: European Forest Floor — dark damp mossy humus (`#2E3622`..`#453E2A`),
/// plush green moss cushions, muted weathered brown-olive fallen leaves & pine needles, and twigs.
fn sample_forest_floor(u: f32, v: f32) -> ([f32; 3], f32, f32) {
    let macro_n = tile_fbm(u, v, 6, 4, 401);
    let crumb_n = tile_fbm(u, v, 32, 3, 409);

    // Rich plush moss cushions harmonizing with late-summer meadow grass.
    let moss_zone = smoothstep(0.42, 0.74, tile_fbm(u, v, 5, 4, 419));
    let (moss_d, moss_edge, moss_id) = tile_voronoi(u, v, 14, 421);
    let moss_detail = tile_fbm(u, v, 48, 3, 423);
    let moss_cushion = (1.0 - smoothstep(0.06, 0.74, moss_d)).powf(0.85)
        * smoothstep(0.02, 0.24, moss_edge)
        * lerp(0.75, 1.0, moss_id);
    let moss_mask = (moss_zone * (0.45 + moss_cushion * 0.65)).clamp(0.0, 1.0);

    // Dark damp mossy humus palette (`#2E3622`..`#453E2A`).
    let humus_dark = [0.155, 0.160, 0.115];
    let humus_moss = [0.180, 0.212, 0.133]; // #2E3622
    let humus_warm = [0.271, 0.243, 0.165]; // #453E2A
    let moss_deep = [0.220, 0.286, 0.149];
    let moss_mid = [0.290, 0.369, 0.188];
    let moss_tip = [0.355, 0.425, 0.225];

    let mut rgb = lerp3(humus_dark, humus_moss, smoothstep(0.18, 0.58, macro_n));
    rgb = lerp3(rgb, humus_warm, smoothstep(0.44, 0.88, macro_n * 0.55 + crumb_n * 0.45));

    let mut moss_col = lerp3(moss_deep, moss_mid, moss_cushion * 0.55 + moss_detail * 0.45);
    moss_col = lerp3(moss_col, moss_tip, smoothstep(0.58, 0.94, moss_detail) * 0.55);
    rgb = lerp3(rgb, moss_col, moss_mask * 0.88);

    let mut height = 0.08
        + macro_n * 0.12
        + crumb_n * 0.12
        + moss_mask * (0.14 + moss_cushion * 0.14 + moss_detail * 0.06);
    let mut rough = lerp(0.96, 0.90, moss_mask * (0.45 + moss_detail * 0.55));

    // Fine crisscrossing weathered pine needles (integer shear -> strictly seamless).
    let needle_patch = smoothstep(0.30, 0.72, tile_fbm(u, v, 9, 2, 431));
    let n_break = tile_value_noise(u, v, 36, 433);
    let needle_a = smoothstep(0.68, 0.90, tile_fbm_xy(u + v, v, 210, 28, 2, 439));
    let needle_b = smoothstep(0.70, 0.92, tile_fbm_xy(u, u - v, 30, 196, 2, 443));
    let needle_mask = needle_a.max(needle_b) * needle_patch * smoothstep(0.28, 0.75, n_break);
    if needle_mask > 0.01 {
        let n_col = lerp3([0.275, 0.240, 0.175], [0.345, 0.300, 0.215], needle_a);
        rgb = lerp3(rgb, n_col, needle_mask * 0.76);
        height += needle_mask * 0.05;
        rough = lerp(rough, 0.89, needle_mask * 0.55);
    }

    // Three staggered Voronoi layers of muted weathered brown-olive fallen leaves (no orange).
    let curl = (tile_fbm(u, v, 18, 2, 449) - 0.5) * 0.036;
    let leaf_layers: [(f32, f32, i32, u64, f32, f32, [f32; 3], [f32; 3]); 3] = [
        (0.00, 0.00, 28, 457, 0.38, 0.22, [0.225, 0.205, 0.145], [0.285, 0.255, 0.180]),
        (0.37, 0.61, 22, 461, 0.48, 0.30, [0.275, 0.260, 0.175], [0.345, 0.310, 0.215]),
        (0.73, 0.19, 18, 463, 0.60, 0.36, [0.335, 0.305, 0.215], [0.400, 0.365, 0.255]),
    ];

    for (ou, ov, cells, seed, thresh, elev, col_a, col_b) in leaf_layers {
        let (ld, ledge, lid) = tile_voronoi(u + ou + curl, v + ov - curl * 0.8, cells, seed);
        if lid > thresh {
            let lobe = (tile_noise_xy(u + ou, v + ov, cells * 3, cells * 3, seed ^ 0x55) - 0.5) * 0.14;
            let body = smoothstep(0.44, 0.28, ld + lobe) * smoothstep(0.015, 0.095, ledge);
            if body > 0.01 {
                // Soft contact darkening right beneath each fallen leaf.
                rgb = mul3(rgb, lerp(1.0, 0.74, body * 0.52));
                let tint = ((lid - thresh) / (1.0 - thresh)).clamp(0.0, 1.0);
                let base_leaf = lerp3(col_a, col_b, tint);
                let vein = 1.0
                    + (tile_noise_xy(u + ou, v + ov, cells * 5, cells * 5, seed ^ 0xAA) - 0.5)
                        * 0.15;
                let edge_shade = lerp(0.78, 1.05, smoothstep(0.02, 0.18, ledge));
                rgb = lerp3(rgb, mul3(base_leaf, vein * edge_shade), body * 0.90);
                height = lerp(
                    height,
                    height * 0.55 + elev + smoothstep(0.02, 0.18, ledge) * 0.07,
                    body,
                );
                rough = lerp(rough, lerp(0.91, 0.84, tint), body);
            }
        }
    }

    // Subtle weathered twigs from narrow zero-crossings of warped fBm.
    let twig_field = (tile_fbm(u, v, 12, 3, 467) - 0.5).abs();
    let twig_zone = smoothstep(0.56, 0.76, tile_fbm(u, v, 7, 2, 479));
    let twig = (1.0 - smoothstep(0.004, 0.014, twig_field)) * twig_zone;
    if twig > 0.01 {
        let bark = lerp3([0.235, 0.210, 0.175], [0.315, 0.280, 0.230], crumb_n);
        rgb = lerp3(rgb, bark, twig * 0.86);
        height += twig * 0.14;
        rough = lerp(rough, 0.92, twig);
    }

    (rgb, rough, height.clamp(0.0, 1.0))
}

/// Layer 4: European Limestone / Granite Rock — fractured layered gray-brown cliff strata,
/// sharp Voronoi cracks, dusty crevices, and subtle olive moss/lichen.
fn sample_rock_cliff(u: f32, v: f32) -> ([f32; 3], f32, f32) {
    let warp_a = tile_fbm(u, v, 3, 4, 503) - 0.5;
    let warp_b = tile_fbm(u, v, 3, 4, 509) - 0.5;
    let wu = u + warp_a * 0.11;
    let wv = v + warp_b * 0.15;

    // Sedimentary/metamorphic strata bands tilted subtly with seamless periodic undulation.
    let bed_coord = wv + (wu * TAU).sin() * 0.032 + warp_a * 0.06;
    let strata_wave = (bed_coord * TAU * 7.0).sin() * 0.5 + 0.5;
    let strata_step = tile_noise_xy(wu, bed_coord, 4, 18, 521);
    let lamination = tile_fbm_xy(wu, bed_coord, 10, 48, 3, 523);
    let strata = strata_wave * 0.38 + strata_step * 0.42 + lamination * 0.20;

    // Jagged domain warp for rock fracture networks.
    let jag_u = wu + (tile_fbm(u, v, 14, 3, 541) - 0.5) * 0.032;
    let jag_v = wv + (tile_fbm(u, v, 14, 3, 547) - 0.5) * 0.032;
    let (vd1, ve1, vc1) = tile_voronoi(jag_u, jag_v, 7, 557);
    let (_, ve2, vc2) = tile_voronoi(jag_u, jag_v, 18, 563);

    let crack1 = 1.0 - smoothstep(0.010, 0.068, ve1);
    let crack2 = 1.0 - smoothstep(0.008, 0.044, ve2);
    let crack_rim = smoothstep(0.03, 0.14, ve1) * (1.0 - smoothstep(0.14, 0.28, ve1));

    // Granite/limestone micro-pitting and mineral grain.
    let rock_fbm = tile_fbm(u, v, 32, 4, 569);
    let grain = tile_value_noise(u, v, 192, 571);

    let dark_slate = [0.295, 0.285, 0.265];
    let granite_mid = [0.435, 0.415, 0.380];
    let limestone_warm = [0.565, 0.535, 0.478];
    let crevice_dark = [0.155, 0.145, 0.130];
    let dusty_silt = [0.380, 0.340, 0.285];

    let mut rgb = lerp3(dark_slate, granite_mid, smoothstep(0.18, 0.58, strata));
    rgb = lerp3(rgb, limestone_warm, smoothstep(0.56, 0.90, strata * 0.65 + vc1 * 0.35));
    rgb = mul3(rgb, lerp(0.84, 1.12, rock_fbm * 0.65 + grain * 0.35));
    // Subtle weathered bevel highlight near slab edges.
    rgb = lerp3(rgb, mul3(limestone_warm, 1.04), crack_rim * 0.18);
    // Slight angular plate tone shift.
    rgb = mul3(rgb, lerp(0.90, 1.08, vc2));

    // Crevice dust & deep occlusion.
    rgb = lerp3(rgb, dusty_silt, crack2 * 0.42 + (1.0 - smoothstep(0.04, 0.12, ve1)) * 0.32);
    rgb = lerp3(rgb, crevice_dark, (crack1 * 0.88 + crack2 * 0.30).clamp(0.0, 0.94));

    // Subtle olive moss/lichen clinging to flatter exposed rock faces.
    let lichen_zone = smoothstep(0.58, 0.78, tile_fbm(u, v, 5, 3, 577));
    let (lic_d, _, lic_id) = tile_voronoi(u, v, 34, 587);
    let lichen = lichen_zone
        * smoothstep(0.38, 0.15, lic_d + (rock_fbm - 0.5) * 0.12)
        * (1.0 - crack1)
        * (1.0 - crack2 * 0.6)
        * smoothstep(0.25, 0.60, lic_id);
    if lichen > 0.01 {
        let lic_col = lerp3([0.310, 0.365, 0.215], [0.395, 0.430, 0.265], rock_fbm);
        rgb = lerp3(rgb, lic_col, lichen * 0.66);
    }

    let facet_bevel = smoothstep(0.0, 0.16, ve1) * (1.0 - vd1 * 0.18);
    let height = (0.40
        + strata * 0.24
        + lamination * 0.08
        + vc1 * 0.16
        + facet_bevel * 0.10
        + rock_fbm * 0.10
        + grain * 0.03
        - crack1 * 0.44
        - crack2 * 0.15
        + lichen * 0.025)
        .clamp(0.0, 1.0);
    let rough = lerp(
        0.79,
        0.96,
        (crack1 * 0.65 + crack2 * 0.25 + lichen * 0.45 + (1.0 - strata) * 0.20).clamp(0.0, 1.0),
    );
    (rgb, rough, height)
}

/// Layer 5: European Cobblestone Plaza — interlocking warm granite/basalt running-bond pavers
/// (`#6D6B67`..`#8A867E`) with deeply recessed sandy/mossy mortar joints for height-blending.
fn sample_cobblestone(u: f32, v: f32) -> ([f32; 3], f32, f32) {
    // Even row count (12) guarantees seamless running-bond interlocking across v=0..1.
    const COLS: i32 = 8;
    const ROWS: i32 = 12;
    const ASPECT: f32 = ROWS as f32 / COLS as f32; // 1.5x wider than tall -> classic European setts

    let wu = u + (tile_fbm(u, v, 8, 2, 601) - 0.5) * 0.0045;
    let wv = v + (tile_fbm(u, v, 8, 2, 607) - 0.5) * 0.0045;

    let vy = wv.rem_euclid(1.0) * ROWS as f32;
    let ry = vy.floor() as i32;
    let fv = vy - ry as f32;

    let row_jitter = (tile_hash_xy(0, ry, 1, ROWS, 613) - 0.5) * 0.10;
    let row_offset = if ry.rem_euclid(2) == 1 { 0.5 } else { 0.0 } + row_jitter;

    let ux = wu.rem_euclid(1.0) * COLS as f32 + row_offset;
    let cx = ux.floor() as i32;
    let fu = ux - cx as f32;

    let sx = cx.rem_euclid(COLS);
    let sy = ry.rem_euclid(ROWS);

    let sh_tone = tile_hash_xy(sx, sy, COLS, ROWS, 617);
    let sh_hue = tile_hash_xy(sx, sy, COLS, ROWS, 619);
    let sh_h = tile_hash_xy(sx, sy, COLS, ROWS, 631);
    let sh_tx = (tile_hash_xy(sx, sy, COLS, ROWS, 641) - 0.5) * 0.11;
    let sh_ty = (tile_hash_xy(sx, sy, COLS, ROWS, 643) - 0.5) * 0.11;

    // Rounded-box SDF in isotropic metric units (cell height = 1.0, cell width = ASPECT).
    let mortar_half = 0.068f32;
    let corner_r = 0.14f32;
    let hw = 0.5 * ASPECT - mortar_half;
    let hh = 0.5 - mortar_half;
    let qx = (fu - 0.5).abs() * ASPECT - (hw - corner_r);
    let qy = (fv - 0.5).abs() - (hh - corner_r);
    let outside = (qx.max(0.0) * qx.max(0.0) + qy.max(0.0) * qy.max(0.0)).sqrt();
    let inside = qx.max(qy).min(0.0);
    let edge_chip = (tile_fbm(u, v, 32, 3, 647) - 0.5) * 0.036;
    let sdf = outside + inside - corner_r + edge_chip;

    let stone_mask = 1.0 - smoothstep(-0.022, 0.022, sdf);
    let bevel = smoothstep(0.022, -0.150, sdf).powf(0.55);

    // Warm granite/basalt sett palette (`#6D6B67`..`#8A867E`).
    let basalt = [0.380, 0.376, 0.365];
    let granite_dark = [0.427, 0.420, 0.404]; // #6D6B67
    let granite_mid = [0.486, 0.475, 0.451];
    let granite_warm = [0.541, 0.525, 0.494]; // #8A867E
    let porphyry_warm = [0.495, 0.445, 0.408];

    let mut stone_base = if sh_hue > 0.88 {
        lerp3(granite_mid, porphyry_warm, 0.65)
    } else if sh_hue > 0.52 {
        lerp3(granite_mid, granite_warm, (sh_hue - 0.52) / 0.36)
    } else if sh_hue > 0.16 {
        lerp3(granite_dark, granite_mid, (sh_hue - 0.16) / 0.36)
    } else {
        lerp3(basalt, granite_dark, sh_hue / 0.16)
    };
    stone_base = mul3(stone_base, lerp(0.90, 1.08, sh_tone));

    let stone_grain = tile_fbm(u, v, 48, 3, 653);
    let speckle = tile_value_noise(u, v, 256, 659);
    let wear = smoothstep(-0.05, -0.22, sdf);
    let stone_col = mul3(
        stone_base,
        lerp(0.87, 1.06, stone_grain * 0.65 + speckle * 0.35) * lerp(0.90, 1.06, wear),
    );

    // Deeply recessed sandy mortar with muted damp moss creeping along stone edges.
    let sand_n = tile_fbm(u, v, 64, 3, 661) * 0.55 + tile_value_noise(u, v, 256, 665) * 0.45;
    let mortar_col = lerp3([0.245, 0.220, 0.180], [0.375, 0.335, 0.270], sand_n);
    let joint_ao = lerp(0.64, 1.0, smoothstep(-0.03, 0.048, sdf));
    let moss_patch = smoothstep(0.50, 0.78, tile_fbm(u, v, 6, 3, 673));
    let moss_creep = moss_patch * (1.0 - smoothstep(-0.01, 0.07, -sdf)) * lerp(0.50, 1.0, sand_n);
    let moss_col = lerp3([0.255, 0.340, 0.175], [0.335, 0.410, 0.220], stone_grain);

    let mut ground_col = mul3(mortar_col, joint_ao);
    ground_col = lerp3(ground_col, moss_col, moss_creep * 0.85);

    let rgb = lerp3(ground_col, stone_col, stone_mask);

    // Deep height separation: joints sit at 0.02..0.12 while pavers rise to 0.78..0.96.
    let stone_tilt = sh_tx * (fu - 0.5) + sh_ty * (fv - 0.5);
    let stone_h = (0.48 + bevel * lerp(0.30, 0.44, sh_h) + stone_tilt + stone_grain * 0.05)
        .clamp(0.36, 0.98);
    let mortar_h = (0.02 + sand_n * 0.05 + moss_creep * 0.05).clamp(0.0, 0.16);
    let height = lerp(mortar_h, stone_h, stone_mask);

    let stone_rough = lerp(0.84, 0.68, wear * 0.65 + (1.0 - stone_grain) * 0.35);
    let mortar_rough = lerp(0.95, 0.91, moss_creep);
    let rough = lerp(mortar_rough, stone_rough, stone_mask);
    (rgb, rough, height)
}

struct PebbleHit {
    mask: f32,
    height: f32,
    ao: f32,
    rgb: [f32; 3],
    rough: f32,
}

/// Evaluates a seamless layer of overlapping, water-worn elliptical river pebbles.
#[allow(clippy::too_many_arguments)]
fn sample_river_pebble_layer(
    u: f32,
    v: f32,
    cells: i32,
    seed: u64,
    density: f32,
    min_r: f32,
    max_r: f32,
    base_h: f32,
    elev_scale: f32,
    stone_grain: f32,
    rough_min: f32,
    rough_max: f32,
) -> PebbleHit {
    let c = cells.max(1);
    let cf = c as f32;
    let x = u.rem_euclid(1.0) * cf;
    let y = v.rem_euclid(1.0) * cf;
    let ix = x.floor() as i32;
    let iy = y.floor() as i32;
    let fx = x - ix as f32;
    let fy = y - iy as f32;

    let mut best_eff_h = 0.0f32;
    let mut best_h = 0.0f32;
    let mut best_mask = 0.0f32;
    let mut best_rgb = [0.0f32; 3];
    let mut best_rough = 0.5f32;
    let mut ao = 1.0f32;

    for dy in -1..=1 {
        for dx in -1..=1 {
            let cx = ix + dx;
            let cy = iy + dy;
            let spawn = tile_hash_xy(cx, cy, c, c, seed ^ 0x1111_2222);
            if spawn > density {
                continue;
            }
            let jx = tile_hash_xy(cx, cy, c, c, seed ^ 0x3333_4444);
            let jy = tile_hash_xy(cx, cy, c, c, seed ^ 0x5555_6666);
            let px = fx - (dx as f32 + jx * 0.72 + 0.14);
            let py = fy - (dy as f32 + jy * 0.72 + 0.14);

            let rad = lerp(min_r, max_r, tile_hash_xy(cx, cy, c, c, seed ^ 0x7777_8888));
            let aspect = lerp(1.0, 1.45, tile_hash_xy(cx, cy, c, c, seed ^ 0x9999_AAAA));
            let reach = rad * aspect * 1.41;
            let dist2 = px * px + py * py;
            if dist2 > reach * reach {
                continue;
            }

            let ang = tile_hash_xy(cx, cy, c, c, seed ^ 0xBBBB_CCCC) * TAU;
            let (sa, ca) = ang.sin_cos();
            let rx = px * ca + py * sa;
            let ry = -px * sa + py * ca;
            let ex = rx / (rad * aspect);
            let ey = ry / rad;
            let base_q = (ex * ex + ey * ey).sqrt();
            let phase = tile_hash_xy(cx, cy, c, c, seed ^ 0xDDDD_EEEE) * TAU;
            let theta = ey.atan2(ex);
            let wobble =
                1.0 + 0.08 * (2.0 * theta + phase).sin() + 0.05 * (3.0 * theta - phase * 0.7).cos();
            let q = base_q / wobble;

            // Soft contact AO around the stone skirt where it settles into damp silt.
            let halo = 1.0 - smoothstep(0.82, 1.24, q);
            ao = ao.min(lerp(1.0, 0.72, halo * 0.85));

            if q < 1.0 {
                let mask = 1.0 - smoothstep(0.80, 1.0, q);
                let dome = (1.0 - q * q).max(0.0).sqrt();
                let elev_j = tile_hash_xy(cx, cy, c, c, seed ^ 0xFEDC_BA98);
                let h = base_h * mask + dome * elev_scale * lerp(0.76, 1.08, elev_j);
                let eff_h = h * mask;
                if eff_h > best_eff_h {
                    let hue = tile_hash_xy(cx, cy, c, c, seed ^ 0x1357_9BDF);
                    let tone = tile_hash_xy(cx, cy, c, c, seed ^ 0x2468_1357);
                    let stone_base = if hue < 0.22 {
                        lerp3([0.285, 0.285, 0.275], [0.375, 0.370, 0.352], hue / 0.22)
                    } else if hue < 0.56 {
                        lerp3(
                            [0.415, 0.408, 0.386],
                            [0.495, 0.480, 0.445],
                            (hue - 0.22) / 0.34,
                        )
                    } else if hue < 0.80 {
                        lerp3(
                            [0.465, 0.418, 0.352],
                            [0.540, 0.490, 0.415],
                            (hue - 0.56) / 0.24,
                        )
                    } else if hue < 0.94 {
                        lerp3(
                            [0.545, 0.515, 0.450],
                            [0.605, 0.575, 0.505],
                            (hue - 0.80) / 0.14,
                        )
                    } else {
                        [0.655, 0.630, 0.575]
                    };

                    let wet_rim = lerp(0.80, 1.05, dome);
                    let mineral = lerp(0.88, 1.10, stone_grain * 0.65 + tone * 0.35);
                    best_eff_h = eff_h;
                    best_h = h;
                    best_mask = best_mask.max(mask);
                    best_rgb = mul3(stone_base, wet_rim * mineral);
                    best_rough = lerp(rough_min, rough_max, stone_grain * 0.55 + tone * 0.45);
                }
            }
        }
    }

    PebbleHit {
        mask: best_mask,
        height: best_h,
        ao,
        rgb: best_rgb,
        rough: best_rough,
    }
}

/// Layer 6: Riverbank Wet Gravel & Sand — muted river shoreline pebble/sand mix
/// with water-worn rounded river stones and damp silty sand ripples.
fn sample_riverbank_gravel(u: f32, v: f32) -> ([f32; 3], f32, f32) {
    let macro_n = tile_fbm(u, v, 5, 4, 701);
    let silt_n = tile_fbm(u, v, 14, 3, 709);
    let stone_grain = tile_fbm(u, v, 48, 3, 719);
    let sand_grit = tile_value_noise(u, v, 256, 727);
    let coarse_sand = tile_fbm(u, v, 96, 2, 733);

    // Subtle periodic current ripples across the damp silty shoreline sand.
    let ripple_warp = (tile_fbm(u, v, 4, 3, 739) - 0.5) * 0.08;
    let ripple_phase = (v + ripple_warp + (u * TAU).sin() * 0.015) * TAU * 8.0;
    let ripple = (ripple_phase.sin() * 0.5 + 0.5) * lerp(0.65, 1.0, macro_n);

    // Damp silty sand palette harmonized with limestone, loam, and granite pavers.
    let silt_wet = [0.285, 0.260, 0.220];
    let sand_damp = [0.420, 0.384, 0.322];
    let sand_crest = [0.510, 0.468, 0.396];

    let mut rgb = lerp3(silt_wet, sand_damp, smoothstep(0.14, 0.62, macro_n * 0.55 + ripple * 0.45));
    rgb = lerp3(rgb, sand_crest, smoothstep(0.58, 0.96, ripple * 0.65 + silt_n * 0.35) * 0.68);
    // Fine gritty sand speckles.
    rgb = mul3(rgb, lerp(0.86, 1.12, coarse_sand * 0.55 + sand_grit * 0.45));

    let mut height = 0.08 + ripple * 0.10 + macro_n * 0.05 + coarse_sand * 0.04 + sand_grit * 0.02;
    let mut rough = lerp(0.46, 0.72, ripple * 0.58 + coarse_sand * 0.27 + sand_grit * 0.15);

    // Three staggered layers of rounded water-worn river gravel and cobbles.
    let layers = [
        (34, 743u64, 0.88, 0.16, 0.31, 0.16, 0.24, 0.34, 0.52),
        (18, 751u64, 0.62, 0.22, 0.38, 0.22, 0.40, 0.36, 0.56),
        (10, 757u64, 0.34, 0.24, 0.40, 0.28, 0.56, 0.40, 0.60),
    ];
    for (cells, seed, density, min_r, max_r, base_h, elev_scale, rough_min, rough_max) in layers {
        let hit = sample_river_pebble_layer(
            u,
            v,
            cells,
            seed,
            density,
            min_r,
            max_r,
            base_h,
            elev_scale,
            stone_grain,
            rough_min,
            rough_max,
        );
        let vis = hit.mask * smoothstep(height - 0.10, height + 0.04, hit.height);
        let ao_weight = (1.0 - vis) * (1.0 - hit.mask);
        rgb = mul3(rgb, lerp(1.0, hit.ao, ao_weight));
        rgb = lerp3(rgb, hit.rgb, vis);
        height = lerp(height, height.max(hit.height), vis);
        rough = lerp(rough, hit.rough, vis);
    }

    (rgb, rough, height.clamp(0.0, 1.0))
}

/// Generates 7 seamless 512x512 RGBA8 PBR terrain textures in parallel:
/// 0: Meadow Grass, 1: Crop Field, 2: Plowed Farmland Soil,
/// 3: European Forest Floor, 4: European Limestone / Granite Rock,
/// 5: European Cobblestone Plaza, 6: Riverbank Wet Gravel & Sand.
///
/// Each texture stores sRGB albedo in `albedo.rgb`, roughness in `albedo.a`,
/// tangent-space normal in `normal.rgb`, and scalar height `0..255` in `normal.a`.
pub fn generate_terrain_textures() -> Vec<PbrTexture> {
    let specs: [(f32, fn(f32, f32) -> ([f32; 3], f32, f32)); 7] = [
        (3.2, sample_meadow_grass),
        (3.4, sample_crop_field),
        (6.2, sample_plowed_soil),
        (4.6, sample_forest_floor),
        (7.5, sample_rock_cliff),
        (7.0, sample_cobblestone),
        (5.0, sample_riverbank_gravel),
    ];

    specs
        .par_iter()
        .map(|&(strength, eval)| build_layer(strength, eval))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terrain_textures_dimensions_sizes_and_height_channel() {
        let textures = generate_terrain_textures();
        assert_eq!(textures.len(), 7);
        let expected_len = 512 * 512 * 4;
        for (layer_idx, tex) in textures.iter().enumerate() {
            assert_eq!(tex.width, 512, "layer {layer_idx} width");
            assert_eq!(tex.height, 512, "layer {layer_idx} height");
            assert_eq!(tex.albedo.len(), expected_len, "layer {layer_idx} albedo len");
            assert_eq!(tex.normal.len(), expected_len, "layer {layer_idx} normal len");

            let mut min_h = u8::MAX;
            let mut max_h = u8::MIN;
            for i in 0..(512 * 512) {
                let h = tex.normal[i * 4 + 3];
                min_h = min_h.min(h);
                max_h = max_h.max(h);
            }
            assert!(
                min_h < max_h,
                "layer {layer_idx} normal.a height must vary (min={min_h}, max={max_h})"
            );
        }
    }
}
