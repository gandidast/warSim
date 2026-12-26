use crate::textures::{
    clamp_u8, height_to_normal_rgba, tile_fbm, tile_value_noise, tile_voronoi, PbrTexture,
};
use rayon::prelude::*;

const TEX_SIZE: u32 = 512;
const TEX_SIZE_USIZE: usize = TEX_SIZE as usize;

#[inline]
fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

#[inline]
fn lerp3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [lerp(a[0], b[0], t), lerp(a[1], b[1], t), lerp(a[2], b[2], t)]
}

#[inline]
fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let denom = edge1 - edge0;
    if denom.abs() < 1e-6 {
        return if x >= edge1 { 1.0 } else { 0.0 };
    }
    let t = ((x - edge0) / denom).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn gaussian(x: f32, center: f32, sigma: f32) -> f32 {
    let d = (x - center) / sigma;
    (-d * d).exp()
}

#[inline]
fn hash_frac(x: f32) -> f32 {
    (x * 17.317 + 0.137).fract()
}

/// Generates 2 seamless 512x512 RGBA8 PBR road textures:
/// 0. Asphalt Landstraße / Bundesstraße (gravel shoulders, tire wear, cracks, StVO markings)
/// 1. Dirt / Gravel Farm Track (feathered grassy edges, twin ochre wheel ruts, pebbles, raised crown)
pub fn generate_road_textures() -> Vec<PbrTexture> {
    vec![generate_asphalt_road(), generate_dirt_farm_track()]
}

fn generate_asphalt_road() -> PbrTexture {
    let w = TEX_SIZE_USIZE;
    let h = TEX_SIZE_USIZE;
    let inv = 1.0 / TEX_SIZE as f32;

    let mut albedo = vec![0u8; w * h * 4];
    let mut heights = vec![0.0f32; w * h];

    albedo
        .par_chunks_mut(w * 4)
        .zip(heights.par_chunks_mut(w))
        .enumerate()
        .for_each(|(y, (row_albedo, row_height))| {
            let v = y as f32 * inv;
            let v2 = (v * 2.0).rem_euclid(1.0);

            for x in 0..w {
                let u = x as f32 * inv;
                let edge_dist = u.min(1.0 - u);

                // --- Organic shoulder & alpha feathering ---
                let alpha_noise = (tile_fbm(u, v, 8, 3, 101) - 0.5) * 0.032
                    + (tile_value_noise(u, v2, 24, 103) - 0.5) * 0.012;
                let alpha_coord = edge_dist + alpha_noise;
                // Strict 0 at u=0 and u=1 edges even under max positive perturbation.
                let alpha = smoothstep(0.026, 0.092, alpha_coord);

                // Asphalt edge boundary around u=0.11 / 0.89 with gentle organic chipping.
                let edge_chip = (tile_fbm(u, v2, 10, 3, 107) - 0.5) * 0.016
                    + (tile_value_noise(u, v2, 48, 109) - 0.5) * 0.008;
                let asphalt_mask = smoothstep(0.104, 0.120, edge_dist + edge_chip);

                // --- Macro weathering & dust ---
                let macro_var = tile_fbm(u, v, 6, 4, 113);
                let med_var = tile_fbm(u, v2, 16, 3, 127);
                let lane_streak = tile_value_noise(u, v, 24, 131) * 0.65
                    + tile_value_noise(u, v, 48, 137) * 0.35;

                // --- Asphalt mineral aggregate ---
                let (agg_d1, agg_edge, agg_hash) = tile_voronoi(u, v2, 56, 149);
                let fine_grain = tile_value_noise(u, v2, 128, 151) * 0.55
                    + tile_value_noise(u, v, 256, 157) * 0.45;
                let micro_speck = tile_value_noise(u, v2, 192, 163);
                let agg_chip = smoothstep(0.0, 0.12, agg_edge) * smoothstep(0.42, 0.08, agg_d1);

                // Base weathered Central European asphalt (sRGB charcoal-grey, never pitch black).
                let mut asphalt_col = lerp3([0.245, 0.250, 0.260], [0.305, 0.308, 0.314], macro_var);
                // Mineral aggregate flecks: dark basalt + occasional pale quartz grit.
                let basalt = smoothstep(0.28, 0.05, micro_speck);
                let quartz = smoothstep(0.76, 0.96, agg_hash) * agg_chip;
                asphalt_col = lerp3(asphalt_col, [0.185, 0.188, 0.196], basalt * 0.45);
                asphalt_col = lerp3(asphalt_col, [0.41, 0.40, 0.385], quartz * 0.55);
                let fine_tint = (fine_grain - 0.5) * 0.075;
                asphalt_col = [
                    asphalt_col[0] + fine_tint,
                    asphalt_col[1] + fine_tint,
                    asphalt_col[2] + fine_tint * 0.95,
                ];

                // Subtle dust wash creeping in from the gravel shoulders and faint center buildup.
                let shoulder_dust =
                    (1.0 - smoothstep(0.11, 0.23, edge_dist + edge_chip * 0.5)) * (0.45 + 0.55 * med_var);
                let center_dust = gaussian(u, 0.50, 0.075) * (0.22 + 0.35 * med_var);
                asphalt_col = lerp3(
                    asphalt_col,
                    [0.37, 0.345, 0.305],
                    (shoulder_dust * 0.42 + center_dust * 0.18).clamp(0.0, 0.55),
                );

                // --- Twin tire wear tracks around u ≈ 0.31 and u ≈ 0.69 ---
                let track_l = gaussian(u, 0.31, 0.058);
                let track_r = gaussian(u, 0.69, 0.058);
                let tire_wear = (track_l + track_r).clamp(0.0, 1.0);
                let tire_polish = tire_wear * (0.70 + 0.30 * lane_streak);
                asphalt_col = lerp3(asphalt_col, [0.190, 0.192, 0.198], tire_polish * 0.38);

                // --- Domain-warped tar micro-cracks (Voronoi edge_dist) ---
                let warp_u = (tile_fbm(u, v2, 8, 3, 173) - 0.5) * 0.085;
                let warp_v = (tile_fbm(u, v2, 8, 3, 179) - 0.5) * 0.085;
                let wu = (u + warp_u).rem_euclid(1.0);
                let wv = (v2 + warp_v).rem_euclid(1.0);

                let (_, crack_e1, _) = tile_voronoi(wu, wv, 5, 181);
                let (_, crack_e2, _) = tile_voronoi(wu, wv, 13, 191);
                let distress_zone = smoothstep(0.42, 0.72, tile_fbm(u, v, 4, 3, 193))
                    * (0.55 + 0.45 * (1.0 - smoothstep(0.11, 0.32, edge_dist)));
                let primary_crack = (1.0 - smoothstep(0.008, 0.024, crack_e1)) * (0.45 + 0.55 * distress_zone);
                let micro_crack = (1.0 - smoothstep(0.008, 0.030, crack_e2)) * distress_zone * 0.75;
                let crack_mask = (primary_crack.max(micro_crack) * asphalt_mask).clamp(0.0, 1.0);
                // Tar cracks slightly wider/darker bitumen seam.
                asphalt_col = lerp3(asphalt_col, [0.125, 0.125, 0.130], crack_mask * 0.85);

                // Subtle asphalt height: crown + slight tire rut + fine aggregate (smoother in tire tracks) - cracks.
                let crown_h = 0.035 * (1.0 - ((u - 0.5) / 0.39).powi(2)).max(0.0);
                let agg_amp = lerp(1.0, 0.52, tire_wear);
                let mut asphalt_h = 0.50 + crown_h - tire_wear * 0.020;
                asphalt_h += ((fine_grain - 0.5) * 0.034 + (agg_chip - 0.3) * 0.020) * agg_amp;
                asphalt_h -= crack_mask * 0.068;

                // --- German StVO white road markings ---
                // Solid edge lines around u ≈ 0.145 & 0.855 (width ~0.018).
                let edge_line_d = (u - 0.145).abs().min((u - 0.855).abs());
                let edge_line = 1.0 - smoothstep(0.0075, 0.0102, edge_line_d);

                // Dashed white center lane line at u ≈ 0.50 (width ~0.016, 2 dashes per v tile).
                let center_u_mask = 1.0 - smoothstep(0.0068, 0.0094, (u - 0.50).abs());
                let v_half = (v * 2.0).rem_euclid(1.0);
                let dash_dist = (v_half - 0.5).abs();
                // ~42% duty cycle (~2.95m dash, ~4.05m gap on a 14m tile), crisp softly worn ends.
                let dash_v_mask = 1.0 - smoothstep(0.196, 0.214, dash_dist);
                let center_line = center_u_mask * dash_v_mask;

                let raw_paint = edge_line.max(center_line) * asphalt_mask;
                if raw_paint > 0.001 {
                    let paint_wear_n = tile_fbm(u, v2, 16, 3, 211);
                    let paint_chip_n = tile_value_noise(u, v2, 160, 223);
                    // Slightly chipped edges and aggregate poking through.
                    let wear_cut = smoothstep(0.24, 0.52, paint_wear_n * 0.45 + paint_chip_n * 0.55);
                    let edge_fade = smoothstep(0.1, 0.75, raw_paint);
                    let paint_mask = (raw_paint * lerp(0.76, 1.0, wear_cut) * (0.85 + 0.15 * edge_fade))
                        .clamp(0.0, 1.0);
                    let paint_col = lerp3([0.74, 0.73, 0.69], [0.84, 0.83, 0.79], med_var * 0.6 + fine_grain * 0.4);
                    // Subtle dirt scuffing over outer edge lines.
                    let paint_dirty = lerp3(paint_col, [0.58, 0.55, 0.49], shoulder_dust * 0.28);
                    asphalt_col = lerp3(asphalt_col, paint_dirty, paint_mask);
                    asphalt_h += paint_mask * 0.022;
                }

                // --- Weathered gravel/dirt shoulders (outer 0.0..0.11 & 0.89..1.0) ---
                let sh_soil = tile_fbm(u, v2, 12, 4, 227);
                let sh_grit = tile_value_noise(u, v2, 96, 229);
                let (p_d1, p_edge, p_hash) = tile_voronoi(u, v2, 34, 233);
                let (s_d1, s_edge, s_hash) = tile_voronoi(u, v2, 68, 239);

                let p_rad = 0.22 + 0.14 * hash_frac(p_hash * 3.7);
                let pebble = smoothstep(p_rad, p_rad * 0.28, p_d1)
                    * smoothstep(0.0, 0.065, p_edge)
                    * smoothstep(0.32, 0.45, p_hash);
                let s_rad = 0.24 + 0.12 * hash_frac(s_hash * 5.3);
                let grit_stone = smoothstep(s_rad, s_rad * 0.25, s_d1)
                    * smoothstep(0.0, 0.07, s_edge)
                    * smoothstep(0.38, 0.55, s_hash);

                let mut sh_col = lerp3([0.255, 0.225, 0.182], [0.395, 0.352, 0.288], sh_soil);
                sh_col = lerp3(sh_col, [0.32, 0.285, 0.23], (sh_grit - 0.5) * 0.35 + 0.25);

                // Subtle olive-brown verge grass hints near the outermost feathered border.
                let grass_hint = (1.0 - smoothstep(0.025, 0.078, edge_dist + edge_chip))
                    * smoothstep(0.38, 0.78, tile_fbm(u, v2, 10, 3, 241));
                sh_col = lerp3(sh_col, [0.285, 0.315, 0.195], grass_hint * 0.58);

                let p_col = lerp3([0.45, 0.415, 0.36], [0.58, 0.55, 0.485], hash_frac(p_hash * 9.1));
                let s_col = lerp3([0.42, 0.385, 0.33], [0.54, 0.505, 0.445], hash_frac(s_hash * 6.7));
                // Subtle contact darkening around larger pebbles.
                let p_ao = smoothstep(p_rad + 0.09, p_rad * 0.75, p_d1) * (1.0 - pebble) * 0.24;
                sh_col = [sh_col[0] * (1.0 - p_ao), sh_col[1] * (1.0 - p_ao), sh_col[2] * (1.0 - p_ao)];
                sh_col = lerp3(sh_col, s_col, grit_stone * 0.75);
                sh_col = lerp3(sh_col, p_col, pebble * 0.90);

                // Shoulder drops slightly below asphalt deck with coarse pebble relief.
                let shoulder_slope = smoothstep(0.0, 0.11, edge_dist) * 0.055;
                let sh_h = 0.375
                    + shoulder_slope
                    + (sh_soil - 0.5) * 0.048
                    + (sh_grit - 0.5) * 0.036
                    + grit_stone * 0.034
                    + pebble * 0.078
                    + grass_hint * 0.025;

                // Darken crevice right at the asphalt lip where deck meets gravel.
                let lip_ao = gaussian(edge_dist + edge_chip, 0.106, 0.008) * 0.18;
                let mut col = lerp3(sh_col, asphalt_col, asphalt_mask);
                col = [col[0] * (1.0 - lip_ao), col[1] * (1.0 - lip_ao), col[2] * (1.0 - lip_ao)];
                let height_val = lerp(sh_h, asphalt_h, asphalt_mask);

                let idx = x * 4;
                row_albedo[idx] = clamp_u8(col[0]);
                row_albedo[idx + 1] = clamp_u8(col[1]);
                row_albedo[idx + 2] = clamp_u8(col[2]);
                row_albedo[idx + 3] = clamp_u8(alpha);
                row_height[x] = height_val;
            }
        });

    let normal = height_to_normal_rgba(&heights, TEX_SIZE, TEX_SIZE, 3.8);
    PbrTexture {
        width: TEX_SIZE,
        height: TEX_SIZE,
        albedo,
        normal,
    }
}

fn generate_dirt_farm_track() -> PbrTexture {
    let w = TEX_SIZE_USIZE;
    let h = TEX_SIZE_USIZE;
    let inv = 1.0 / TEX_SIZE as f32;

    let mut albedo = vec![0u8; w * h * 4];
    let mut heights = vec![0.0f32; w * h];

    albedo
        .par_chunks_mut(w * 4)
        .zip(heights.par_chunks_mut(w))
        .enumerate()
        .for_each(|(y, (row_albedo, row_height))| {
            let v = y as f32 * inv;
            let v2 = (v * 2.0).rem_euclid(1.0);

            // Subtle seamless longitudinal meander so ruts feel driven rather than ruler-straight.
            let meander_l = (tile_fbm(0.27, v, 2, 2, 307) - 0.5) * 0.022;
            let meander_r = (tile_fbm(0.73, v, 2, 2, 311) - 0.5) * 0.022;

            for x in 0..w {
                let u = x as f32 * inv;
                let edge_dist = u.min(1.0 - u);

                // --- Organic alpha-feathered dusty earth/grass outer edges ---
                let alpha_noise = (tile_fbm(u, v, 6, 4, 313) - 0.5) * 0.055
                    + (tile_value_noise(u, v2, 20, 317) - 0.5) * 0.020;
                // Strict 0 at u=0 and u=1 edges even with max positive perturbation (+0.0375).
                let alpha = smoothstep(0.040, 0.132, edge_dist + alpha_noise);

                // --- Multi-scale earth & grass noises ---
                let soil_macro = tile_fbm(u, v, 6, 4, 331);
                let soil_med = tile_fbm(u, v2, 16, 4, 337);
                let soil_fine = tile_value_noise(u, v2, 112, 347) * 0.6
                    + tile_value_noise(u, v, 224, 349) * 0.4;
                let tuft_noise = tile_fbm(u, v2, 14, 3, 353);
                let edge_wobble = (tile_fbm(u, v2, 8, 3, 359) - 0.5) * 0.058;

                // --- Twin wheel ruts around u ≈ 0.30 & u ≈ 0.70 ---
                let dl = (u - (0.30 + meander_l)).abs();
                let dr = (u - (0.70 + meander_r)).abs();
                let d_rut = dl.min(dr);

                let rut_core = 1.0 - smoothstep(0.038, 0.105, d_rut + edge_wobble * 0.35);
                let rut_deep = gaussian(dl, 0.0, 0.068).max(gaussian(dr, 0.0, 0.068));
                // Pushed-out compacted soil rims flanking each wheel rut.
                let rut_rim = gaussian(dl, 0.105, 0.032).max(gaussian(dr, 0.105, 0.032));

                // Subtle intermittent tractor tire-lug impressions inside the deepest ruts.
                let lug_wave = ((v * 38.0 + (dl - dr) * 6.0) * std::f32::consts::TAU).sin() * 0.5 + 0.5;
                let lug_patch = smoothstep(0.45, 0.80, tile_fbm(u, v, 6, 2, 367));
                let lug_mark = smoothstep(0.68, 0.92, lug_wave) * rut_deep * lug_patch;

                // --- Warm ochre-brown compacted dirt / gravel base ---
                let mut col = lerp3([0.335, 0.258, 0.180], [0.515, 0.415, 0.295], soil_macro);
                col = lerp3(col, [0.435, 0.352, 0.248], (soil_med - 0.5) * 0.45 + 0.25);
                // Darker damp compacted center inside the ruts.
                col = lerp3(col, [0.275, 0.205, 0.140], rut_deep * 0.44 + lug_mark * 0.18);
                // Slightly drier dusty ochre along rut flanks.
                col = lerp3(col, [0.545, 0.452, 0.332], rut_rim * (0.28 + 0.22 * soil_med));
                let grain_tint = (soil_fine - 0.5) * 0.085;
                col = [col[0] + grain_tint, col[1] + grain_tint * 0.92, col[2] + grain_tint * 0.78];

                // --- Grassy / earthy center crown (u ≈ 0.50) & outer verges ---
                let crown_base = 1.0 - smoothstep(0.055, 0.145, (u - 0.50).abs() + edge_wobble * 0.55);
                let verge_base = 1.0 - smoothstep(0.115, 0.205, edge_dist + edge_wobble * 0.65);
                // Grass grows thickest on crown center and outer edges, thinned where ruts cut in.
                let grass_presence = (crown_base.max(verge_base) * (1.0 - rut_core * 0.85)).clamp(0.0, 1.0);
                let grass_mask = (grass_presence * smoothstep(0.18, 0.68, tuft_noise * 0.75 + soil_med * 0.25))
                    .clamp(0.0, 1.0);

                // Muted olive-green / earthy dry grass (avoids artificial bright neon green).
                let grass_dark = [0.225, 0.268, 0.142];
                let grass_mid = [0.295, 0.332, 0.175];
                let grass_dry = [0.398, 0.382, 0.218];
                let mut grass_col = lerp3(grass_dark, grass_mid, tuft_noise);
                grass_col = lerp3(grass_col, grass_dry, smoothstep(0.55, 0.90, soil_macro) * 0.65);
                // Blend brown earth flecks between grass clumps.
                let grass_earth_mix = smoothstep(0.35, 0.85, tuft_noise);
                let crown_col = lerp3([0.275, 0.222, 0.155], grass_col, 0.45 + 0.55 * grass_earth_mix);
                col = lerp3(col, crown_col, grass_mask * 0.88);

                // --- Scattered pale small gravel stones ---
                let (m_d1, m_edge, m_hash) = tile_voronoi(u, v2, 26, 373);
                let (f_d1, f_edge, f_hash) = tile_voronoi(u, v2, 54, 379);

                // Stones concentrate inside ruts and exposed dirt margins, sparser on grassy crown.
                let stone_density = (0.35 + 0.65 * (1.0 - grass_mask * 0.78)).clamp(0.15, 1.0);
                let m_rad = 0.17 + 0.12 * hash_frac(m_hash * 4.7);
                let m_keep = smoothstep(0.64 - 0.18 * stone_density, 0.72 - 0.18 * stone_density, m_hash);
                let med_stone = smoothstep(m_rad, m_rad * 0.28, m_d1)
                    * smoothstep(0.0, 0.06, m_edge)
                    * m_keep;

                let f_rad = 0.21 + 0.11 * hash_frac(f_hash * 6.3);
                let f_keep = smoothstep(0.50 - 0.16 * stone_density, 0.60 - 0.16 * stone_density, f_hash);
                let small_stone = smoothstep(f_rad, f_rad * 0.25, f_d1)
                    * smoothstep(0.0, 0.065, f_edge)
                    * f_keep;

                let stone_ao = smoothstep(m_rad + 0.09, m_rad * 0.72, m_d1) * (1.0 - med_stone) * m_keep * 0.28;
                col = [col[0] * (1.0 - stone_ao), col[1] * (1.0 - stone_ao), col[2] * (1.0 - stone_ao)];

                let m_col = lerp3([0.52, 0.475, 0.405], [0.69, 0.645, 0.565], hash_frac(m_hash * 11.3));
                let f_col = lerp3([0.48, 0.425, 0.350], [0.63, 0.585, 0.505], hash_frac(f_hash * 8.9));
                col = lerp3(col, f_col, small_stone * 0.80);
                col = lerp3(col, m_col, med_stone * 0.92);

                // --- Heightfield: recessed ruts, raised rims, grassy crown, stones & clumps ---
                let mut h_val = 0.46;
                // Recessed compacted wheel tracks.
                h_val -= rut_deep * 0.125;
                // Pushed-out rim berms bordering the ruts.
                h_val += rut_rim * 0.032;
                // Raised grassy/earthy center crown and gentle outer verges.
                h_val += crown_base * 0.072 + verge_base * 0.048;
                // Organic grass clump relief on crown and verges.
                h_val += grass_mask * ((tuft_noise - 0.35) * 0.058 + (soil_fine - 0.5) * 0.022);
                // General earth bump & fine grit.
                h_val += (soil_med - 0.5) * 0.040 + (soil_fine - 0.5) * 0.026;
                // Subtle tractor lug ridges inside ruts.
                h_val -= lug_mark * 0.018;
                // Grounded gravel stones.
                h_val += small_stone * 0.030 + med_stone * 0.058;

                let idx = x * 4;
                row_albedo[idx] = clamp_u8(col[0]);
                row_albedo[idx + 1] = clamp_u8(col[1]);
                row_albedo[idx + 2] = clamp_u8(col[2]);
                row_albedo[idx + 3] = clamp_u8(alpha);
                row_height[x] = h_val;
            }
        });

    let normal = height_to_normal_rgba(&heights, TEX_SIZE, TEX_SIZE, 5.5);
    PbrTexture {
        width: TEX_SIZE,
        height: TEX_SIZE,
        albedo,
        normal,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn road_textures_dimensions_and_edge_alpha() {
        let textures = generate_road_textures();
        assert_eq!(textures.len(), 2);

        let expected_bytes = (TEX_SIZE * TEX_SIZE * 4) as usize;
        for (i, tex) in textures.iter().enumerate() {
            assert_eq!(tex.width, 512, "layer {i} width");
            assert_eq!(tex.height, 512, "layer {i} height");
            assert_eq!(tex.albedo.len(), expected_bytes, "layer {i} albedo len");
            assert_eq!(tex.normal.len(), expected_bytes, "layer {i} normal len");

            for y in 0..512usize {
                let left_idx = (y * 512) * 4 + 3;
                let right_idx = (y * 512 + 511) * 4 + 3;
                let center_idx = (y * 512 + 256) * 4 + 3;
                assert_eq!(tex.albedo[left_idx], 0, "layer {i} row {y} left edge alpha");
                assert_eq!(tex.albedo[right_idx], 0, "layer {i} row {y} right edge alpha");
                assert_eq!(tex.albedo[center_idx], 255, "layer {i} row {y} center alpha");
            }
        }
    }
}
