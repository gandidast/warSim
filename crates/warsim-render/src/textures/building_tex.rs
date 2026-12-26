use std::f32::consts::{PI, TAU};

use rayon::prelude::*;

use crate::textures::{
    PbrTexture, clamp_u8, height_to_normal_rgba, tile_fbm, tile_value_noise, tile_voronoi,
};

const TEX_SIZE: u32 = 512;
const TEX_SIZE_USIZE: usize = 512;
const TEX_SIZE_F: f32 = 512.0;
const PIXEL_COUNT: usize = TEX_SIZE_USIZE * TEX_SIZE_USIZE;

/// Generates 5 seamless 512x512 RGBA8 PBR building texture pairs:
/// 0. Classic European Plaster Facade (1 floor x 2 window bays)
/// 1. Traditional German Half-Timbered (Fachwerk) Facade (1 floor x 2 bays)
/// 2. European Roof Tiles (Ziegeldach / Schiefer)
/// 3. Modern Apartment / Plattenbau Facade (1 floor x 2 wide bays)
/// 4. Industrial Factory / Warehouse Cladding
pub fn generate_building_textures() -> Vec<PbrTexture> {
    vec![
        generate_classic_plaster(),
        generate_fachwerk(),
        generate_roof_tiles(),
        generate_plattenbau(),
        generate_industrial(),
    ]
}

fn build_texture(
    normal_strength: f32,
    pixel_fn: impl Fn(f32, f32) -> ([f32; 3], f32, f32) + Sync,
) -> PbrTexture {
    let mut albedo = vec![0u8; PIXEL_COUNT * 4];
    let mut heights = vec![0.0f32; PIXEL_COUNT];

    albedo
        .par_chunks_mut(TEX_SIZE_USIZE * 4)
        .zip(heights.par_chunks_mut(TEX_SIZE_USIZE))
        .enumerate()
        .for_each(|(y, (row_albedo, row_h))| {
            let v = (y as f32 + 0.5) / TEX_SIZE_F;
            for x in 0..TEX_SIZE_USIZE {
                let u = (x as f32 + 0.5) / TEX_SIZE_F;
                let (rgb, rough, h) = pixel_fn(u, v);
                let i = x * 4;
                row_albedo[i] = clamp_u8(rgb[0]);
                row_albedo[i + 1] = clamp_u8(rgb[1]);
                row_albedo[i + 2] = clamp_u8(rgb[2]);
                row_albedo[i + 3] = clamp_u8(rough);
                row_h[x] = h;
            }
        });

    let normal = height_to_normal_rgba(&heights, TEX_SIZE, TEX_SIZE, normal_strength);
    PbrTexture {
        width: TEX_SIZE,
        height: TEX_SIZE,
        albedo,
        normal,
    }
}

#[inline]
fn clamp01(x: f32) -> f32 {
    x.clamp(0.0, 1.0)
}

#[inline]
fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

#[inline]
fn mix_rgb(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let k = clamp01(t);
    [
        lerp(a[0], b[0], k),
        lerp(a[1], b[1], k),
        lerp(a[2], b[2], k),
    ]
}

#[inline]
fn scale_rgb(c: [f32; 3], s: f32) -> [f32; 3] {
    [c[0] * s, c[1] * s, c[2] * s]
}

#[inline]
fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = clamp01((x - edge0) / (edge1 - edge0));
    t * t * (3.0 - 2.0 * t)
}

/// Shortest Euclidean distance from point `(px, py)` to segment `(ax, ay)-(bx, by)`.
#[inline]
fn seg_dist(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let vx = bx - ax;
    let vy = by - ay;
    let wx = px - ax;
    let wy = py - ay;
    let len_sq = vx * vx + vy * vy;
    let t = if len_sq > 1e-8 {
        clamp01((wx * vx + wy * vy) / len_sq)
    } else {
        0.0
    };
    let dx = wx - vx * t;
    let dy = wy - vy * t;
    (dx * dx + dy * dy).sqrt()
}

/// Deterministic integer hash with independent periodic wraps along X and Y.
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

/// Seamless vertical rain streak field (periodic in `u`, constant in `v`).
#[inline]
fn vertical_streak(u: f32, freq_a: i32, freq_b: i32, seed: u64) -> f32 {
    let a = tile_value_noise(u, 0.17, freq_a, seed);
    let b = tile_value_noise(u, 0.63, freq_b, seed ^ 0x55AA_33CC);
    smoothstep(0.35, 0.85, a * 0.62 + b * 0.38)
}

/// Layer 0: Classic European Plaster Facade (1 floor x 2 bays, `v=0` bottom, `v=1` top).
fn generate_classic_plaster() -> PbrTexture {
    build_texture(5.8, |u, v| {
        let bay_u = (u * 2.0).fract();
        let bay_idx = if u < 0.5 { 0.0f32 } else { 1.0f32 };
        let du = bay_u - 0.5;
        let adu = du.abs();

        // Neutral bright stucco grain (0.88..0.97) for crisp per-instance facade tinting.
        let n_broad = tile_fbm(u, v, 4, 4, 101);
        let n_fine = tile_fbm(u, v, 24, 3, 102);
        let (vor_d1, _, _) = tile_voronoi(u, v, 48, 103);
        let grit = clamp01(1.0 - vor_d1 * 1.6);
        let streak = vertical_streak(u, 22, 46, 104);

        let plaster_luma = 0.905 + (n_broad - 0.5) * 0.055 + (n_fine - 0.5) * 0.042 + grit * 0.014;
        let mut rgb = [
            plaster_luma * 1.005,
            plaster_luma * 0.996,
            plaster_luma * 0.980,
        ];
        let mut rough = 0.87 + (n_fine - 0.5) * 0.07;
        let mut h = (n_fine - 0.5) * 0.075 + (n_broad - 0.5) * 0.025 + grit * 0.018;

        // Subtle weathering rain streaks beneath cornice and sill zone.
        let top_drip = smoothstep(0.70, 0.94, v) * (1.0 - smoothstep(0.94, 0.955, v));
        let bot_splash = 1.0 - smoothstep(0.0, 0.16, v);
        let grime = (top_drip * streak * 0.075 + bot_splash * (0.45 + 0.55 * streak) * 0.065)
            .clamp(0.0, 0.12);
        rgb = mix_rgb(rgb, [0.74, 0.72, 0.69], grime);
        rough = lerp(rough, 0.93, grime * 1.5);

        // Floor base stone plinth / subtle sill molding (v = 0.0..0.06).
        if v < 0.074 {
            let stone_n = tile_fbm(u, v, 20, 3, 105);
            let plinth_mask = 1.0 - smoothstep(0.052, 0.062, v);
            let bevel_shadow =
                smoothstep(0.052, 0.060, v) * (1.0 - smoothstep(0.060, 0.074, v));
            let stone_luma = 0.805 + (stone_n - 0.5) * 0.06;
            let stone_rgb = [stone_luma * 0.99, stone_luma * 0.98, stone_luma * 0.95];
            rgb = mix_rgb(rgb, stone_rgb, plinth_mask);
            rgb = scale_rgb(rgb, 1.0 - bevel_shadow * 0.09);
            h = lerp(h, 0.095 + (stone_n - 0.5) * 0.025, plinth_mask);
            rough = lerp(rough, 0.89, plinth_mask);
        }

        // Faint horizontal cornice molding near top (v = 0.94..1.0) with soft underside shadow.
        if v > 0.885 {
            let under_ao = smoothstep(0.885, 0.940, v) * (1.0 - smoothstep(0.940, 0.948, v));
            rgb = scale_rgb(rgb, 1.0 - under_ao * 0.16);

            let lower_lip = smoothstep(0.936, 0.945, v);
            let upper_band = smoothstep(0.960, 0.968, v);
            let top_seam = smoothstep(0.993, 1.0, v);
            let c_luma = 0.94 + (n_fine - 0.5) * 0.025;
            let cornice_rgb = mix_rgb(
                [c_luma, c_luma * 0.995, c_luma * 0.98],
                [0.80, 0.79, 0.77],
                top_seam * 0.75,
            );
            rgb = mix_rgb(rgb, cornice_rgb, lower_lip);
            let step_shadow =
                smoothstep(0.955, 0.962, v) * (1.0 - smoothstep(0.962, 0.968, v));
            rgb = scale_rgb(rgb, 1.0 - step_shadow * 0.09);
            h = lerp(h, 0.10 + upper_band * 0.065 - top_seam * 0.05, lower_lip);
            rough = lerp(rough, 0.85, lower_lip);
        }

        // Window layout (centered at bay_u = 0.5, v = 0.28..0.82).
        let win_hw = 0.165;
        let win_bot = 0.280;
        let win_top = 0.820;

        // Subtle weathering drip under windowsill.
        if v < win_bot && v > 0.11 && adu < win_hw + 0.055 {
            let under_sill = smoothstep(0.11, 0.232, v) * (1.0 - smoothstep(0.232, 0.28, v));
            let s_mask = under_sill * (0.35 + 0.65 * streak) * (1.0 - smoothstep(win_hw, win_hw + 0.055, adu));
            rgb = scale_rgb(rgb, 1.0 - s_mask * 0.14);
        }

        // Raised stucco outer surround casing + classical header lintel.
        let in_casing = adu < win_hw + 0.030 && v > win_bot && v < win_top + 0.022;
        if in_casing {
            let outer_edge = smoothstep(win_hw + 0.022, win_hw + 0.030, adu)
                .max(smoothstep(win_top + 0.014, win_top + 0.022, v));
            let trim_rgb = scale_rgb([0.96, 0.955, 0.94], 1.0 - outer_edge * 0.11);
            rgb = trim_rgb;
            h = lerp(0.085, 0.02, outer_edge);
            rough = 0.84;
        }

        // Projecting lintel header above window.
        if adu < win_hw + 0.052 && v > win_top + 0.008 && v < win_top + 0.056 {
            let l_ao = 1.0 - smoothstep(win_top + 0.008, win_top + 0.021, v);
            let l_body = smoothstep(win_top + 0.016, win_top + 0.024, v);
            rgb = scale_rgb(rgb, 1.0 - l_ao * 0.16);
            if l_body > 0.0 {
                let top_bevel = smoothstep(win_top + 0.048, win_top + 0.056, v);
                let l_rgb = [0.955, 0.95, 0.93];
                rgb = mix_rgb(rgb, scale_rgb(l_rgb, 1.0 - top_bevel * 0.08), l_body);
                h = lerp(h, 0.165 - top_bevel * 0.05, l_body);
                rough = lerp(rough, 0.83, l_body);
            }
        }

        // Wooden louvered shutters flanking both windows (bay_u: 0.175..0.320 and 0.680..0.825).
        let sh_in = win_hw + 0.015;
        let sh_out = win_hw + 0.160;
        let sh_bot = win_bot + 0.002;
        let sh_top = win_top - 0.002;
        // Soft drop shadow cast by shutter onto stucco plaster.
        if adu > sh_in - 0.008 && adu < sh_out + 0.018 && v > sh_bot - 0.012 && v < sh_top + 0.004 {
            let dx_sh = (adu - sh_out).max(0.0);
            let dy_sh = (sh_bot - v).max(0.0);
            let sh_ao = (1.0 - smoothstep(0.0, 0.018, dx_sh))
                * (1.0 - smoothstep(0.0, 0.012, dy_sh));
            rgb = scale_rgb(rgb, 1.0 - sh_ao * 0.18);
        }
        if adu >= sh_in && adu <= sh_out && v >= sh_bot && v <= sh_top {
            let sx = (adu - sh_in) / (sh_out - sh_in);
            let sy = (v - sh_bot) / (sh_top - sh_bot);
            let wood_n = tile_fbm(u, v, 32, 2, 108);
            // Dark painted charcoal-slate-green wood that pairs well with any facade tint.
            let base_sh = [0.195, 0.235, 0.220];
            let border = sx < 0.16 || sx > 0.84 || sy < 0.075 || sy > 0.925 || (sy > 0.46 && sy < 0.54);
            if border {
                let edge_bevel = sx.min(1.0 - sx).min(sy.min(1.0 - sy) * 0.5);
                let bev = smoothstep(0.0, 0.04, edge_bevel);
                rgb = scale_rgb(base_sh, 0.92 + 0.14 * bev + (wood_n - 0.5) * 0.09);
                h = 0.095 + bev * 0.03 + (wood_n - 0.5) * 0.012;
                rough = 0.60 + (wood_n - 0.5) * 0.08;
            } else {
                // Horizontal louvered slats.
                let slat_f = (sy * 26.0).fract();
                let slat_shade = 0.68 + 0.40 * slat_f;
                let slit_shadow = smoothstep(0.0, 0.18, slat_f);
                rgb = scale_rgb(base_sh, slat_shade * (0.72 + 0.28 * slit_shadow) + (wood_n - 0.5) * 0.05);
                h = 0.055 + slat_f * 0.048;
                rough = 0.66;
            }
            // Small dark iron hinges near inner window edge.
            if sx < 0.11 && ((sy > 0.17 && sy < 0.21) || (sy > 0.79 && sy < 0.83)) {
                rgb = [0.11, 0.11, 0.12];
                h = 0.14;
                rough = 0.44;
            }
        }

        // Bright projecting stone windowsill below window.
        let sill_bot = 0.232;
        let sill_top = win_bot + 0.002;
        let sill_hw = win_hw + 0.055;
        if adu < sill_hw && v > sill_bot - 0.028 && v <= sill_top {
            if v < sill_bot {
                let ao = smoothstep(sill_bot - 0.028, sill_bot, v);
                let side_fade = 1.0 - smoothstep(sill_hw - 0.02, sill_hw, adu);
                rgb = scale_rgb(rgb, 1.0 - ao * side_fade * 0.28);
            } else {
                let sv = (v - sill_bot) / (sill_top - sill_bot);
                let stone_n = tile_fbm(u, v, 28, 2, 106);
                let edge_x = 1.0 - smoothstep(sill_hw - 0.015, sill_hw, adu);
                let sill_top_lit = smoothstep(0.35, 0.78, sv);
                let s_luma = lerp(0.84, 0.96, sill_top_lit) + (stone_n - 0.5) * 0.04;
                let s_rgb = [s_luma * 1.00, s_luma * 0.99, s_luma * 0.96];
                rgb = mix_rgb(rgb, s_rgb, edge_x);
                h = lerp(h, 0.19 + sill_top_lit * 0.05 + (stone_n - 0.5) * 0.015, edge_x);
                rough = lerp(rough, 0.82, edge_x);
            }
        }

        // Recessed multi-pane window opening.
        if adu < win_hw && v > win_bot && v < win_top {
            let wx = (du + win_hw) / (2.0 * win_hw); // 0..1
            let wy = (v - win_bot) / (win_top - win_bot); // 0..1

            // Outer reveal shadow right inside wall opening.
            let reveal_x = adu > win_hw - 0.016;
            let reveal_y = v < win_bot + 0.012 || v > win_top - 0.015;

            let frame_bu = 0.030;
            let frame_v = 0.017;
            let in_outer_frame = adu > win_hw - frame_bu
                || v < win_bot + frame_v
                || v > win_top - frame_v;
            let in_center_mullion = adu < 0.014;
            let in_transom = (v - 0.635).abs() < 0.0085;
            let in_muntin = (v - 0.455).abs() < 0.0055;

            if reveal_x || reveal_y {
                let top_dark = if v > win_top - 0.015 { 0.62 } else { 0.78 };
                rgb = scale_rgb([0.84, 0.83, 0.81], top_dark);
                h = -0.16;
                rough = 0.64;
            } else if in_outer_frame || in_center_mullion || in_transom || in_muntin {
                // Crisp off-white window frame & cross mullions.
                let shade = if in_muntin { 0.96 } else { 1.0 }
                    * if v > win_top - frame_v * 1.4 { 0.88 } else { 1.0 };
                rgb = scale_rgb([0.90, 0.89, 0.86], shade);
                h = if in_outer_frame || in_center_mullion {
                    -0.19
                } else {
                    -0.21
                };
                rough = 0.46;
            } else {
                // Dark blue-gray interior glass with diagonal sky reflection & curtain depth.
                let diag = clamp01(wx * 0.55 + wy * 0.75 + bay_idx * 0.06);
                let glint_pos = (wx * 0.85 - wy * 0.52 + 0.14 + bay_idx * 0.10).abs();
                let glint = (1.0 - smoothstep(0.0, 0.17, glint_pos)) * 0.55
                    + (1.0 - smoothstep(0.0, 0.06, (glint_pos - 0.22).abs())) * 0.22;

                let base_glass = [0.095, 0.135, 0.195];
                let sky_refl = [0.27, 0.35, 0.44];
                rgb = mix_rgb(base_glass, sky_refl, diag * 0.48 + glint * 0.44);

                // Faint interior curtain folds on inner edges + top transom shadow.
                let curtain_edge = smoothstep(0.24, 0.02, wx.min(1.0 - wx));
                let curtain_wave = 0.5 + 0.5 * ((wx * 14.0 + bay_idx * 1.7 + wy * 0.6) * PI).sin();
                let curtain_amt = curtain_edge * (0.35 + 0.65 * curtain_wave) * (0.55 + 0.45 * wy);
                rgb = mix_rgb(rgb, [0.19, 0.20, 0.21], curtain_amt * 0.48);

                // Ambient depth darkening under mullions and top frame.
                let near_top = 1.0 - smoothstep(0.0, 0.09, 1.0 - wy);
                let near_trans = 1.0 - smoothstep(0.0, 0.025, (v - 0.620).abs());
                let ao = 1.0 - near_top * 0.34 - near_trans * 0.22;
                rgb = scale_rgb(rgb, ao);

                h = -0.28;
                rough = 0.195; // ~50 in 0..255
            }
        }

        (rgb, rough, h)
    })
}

/// Layer 1: Traditional German Half-Timbered (Fachwerk) Facade (1 floor x 2 bays).
fn generate_fachwerk() -> PbrTexture {
    build_texture(6.5, |u, v| {
        let bay_u = (u * 2.0).fract();
        let bay_idx = if u < 0.5 { 0.0f32 } else { 1.0f32 };
        let sym_bu = (bay_u - 0.5).abs(); // 0.0 = window center, 0.5 = main bay post
        // Uniform-scale coordinates within half-bay (for even diagonal beam thickness).
        let sx = sym_bu * 0.5; // 0.0..0.25 in full-image units

        // Neutral bright hand-troweled infill plaster (0.89..0.97).
        let n_broad = tile_fbm(u, v, 5, 4, 151);
        let n_fine = tile_fbm(u, v, 26, 3, 152);
        let (vor_d1, _, _) = tile_voronoi(u, v, 44, 153);
        let plaster_luma = 0.90 + (n_broad - 0.5) * 0.055 + (n_fine - 0.5) * 0.048
            + (1.0 - clamp01(vor_d1 * 1.5)) * 0.015;
        let mut rgb = [plaster_luma, plaster_luma * 0.992, plaster_luma * 0.972];
        let mut rough = 0.89 + (n_fine - 0.5) * 0.06;
        let mut h = (n_fine - 0.5) * 0.07 + (n_broad - 0.5) * 0.03;

        // Horizontal and vertical dark-oak beam layout.
        let sill_top = 0.068;
        let plate_bot = 0.932;
        let breast_bot = 0.258;
        let breast_top = 0.312;
        let lintel_bot = 0.770;
        let lintel_top = 0.824;

        let main_post_in = 0.452; // sym_bu >= 0.452 => main post at u = 0.0, 0.5, 1.0
        let jamb_in = 0.192;
        let jamb_out = 0.260;

        // Compute distance to structural timber frame (in uniform full-image units).
        let d_sill = (v - sill_top).max(0.0);
        let d_plate = (plate_bot - v).max(0.0);
        let d_main_post = ((main_post_in - sym_bu) * 0.5).max(0.0);
        let d_breast = if v >= breast_bot && v <= breast_top {
            0.0
        } else {
            (v - breast_top).abs().min((v - breast_bot).abs())
        };
        let d_lintel = if v >= lintel_bot && v <= lintel_top {
            0.0
        } else {
            (v - lintel_top).abs().min((v - lintel_bot).abs())
        };
        let d_jamb = if sym_bu >= jamb_in && sym_bu <= jamb_out {
            0.0
        } else {
            ((sym_bu - jamb_in).abs().min((sym_bu - jamb_out).abs())) * 0.5
        };

        // Diagonal knee-brace struts (Streben & Kopfbänder) in uniform (sx, v) space.
        let strut_half = 0.0155;
        let d_brace_main =
            seg_dist(sx, v, 0.226, breast_top - 0.004, 0.130, lintel_bot + 0.004) - strut_half;
        let d_brace_lower_side =
            seg_dist(sx, v, 0.226, sill_top - 0.004, 0.130, breast_bot + 0.004) - strut_half;
        let d_brace_upper_corner =
            seg_dist(sx, v, 0.226, lintel_top - 0.004, 0.160, plate_bot + 0.004) - strut_half * 0.85;
        let d_brace_apron_v =
            seg_dist(sx, v, 0.0, sill_top - 0.004, 0.095, breast_bot + 0.004) - strut_half * 0.88;
        let d_center_apron_stud = if v < breast_bot + 0.004 {
            (sx - 0.011).max(0.0)
        } else {
            1.0
        };
        let d_upper_center_stud = if v > lintel_top - 0.004 {
            (sx - 0.012).max(0.0)
        } else {
            1.0
        };

        let d_timber = d_sill
            .min(d_plate)
            .min(d_main_post)
            .min(d_breast)
            .min(d_lintel)
            .min(d_jamb)
            .min(d_brace_main.max(0.0))
            .min(d_brace_lower_side.max(0.0))
            .min(d_brace_upper_corner.max(0.0))
            .min(d_brace_apron_v.max(0.0))
            .min(d_center_apron_stud)
            .min(d_upper_center_stud);

        // Classify whether pixel belongs to horizontal beam for grain orientation.
        let is_horiz = d_sill < 0.0005 || d_plate < 0.0005 || d_breast < 0.0005 || d_lintel < 0.0005;
        let is_timber = d_timber <= 0.0001;

        // Soft AO contact shadow on plaster bordering protruding timber beams.
        if !is_timber {
            let ao = (1.0 - smoothstep(0.0, 0.022, d_timber)) * 0.22;
            rgb = scale_rgb(rgb, 1.0 - ao);
            // Very subtle weathering near sill/beam joints.
            let joint_grime = (1.0 - smoothstep(0.0, 0.032, d_timber)) * (0.35 + 0.65 * n_fine);
            rgb = mix_rgb(rgb, [0.76, 0.74, 0.69], joint_grime * 0.14);
        } else {
            // Recompute inward distance to nearest edge for beveled timber relief.
            let mut inner_edge = 0.020f32;
            if v < sill_top {
                inner_edge = inner_edge.min(sill_top - v);
            }
            if v > plate_bot {
                inner_edge = inner_edge.min(v - plate_bot);
            }
            if sym_bu > main_post_in {
                inner_edge = inner_edge.min((sym_bu - main_post_in) * 0.5);
            }
            if d_breast < 0.0005 {
                inner_edge = inner_edge.min((v - breast_bot).min(breast_top - v));
            }
            if d_lintel < 0.0005 {
                inner_edge = inner_edge.min((v - lintel_bot).min(lintel_top - v));
            }
            if d_jamb < 0.0005 {
                inner_edge = inner_edge.min((sym_bu - jamb_in).min(jamb_out - sym_bu) * 0.5);
            }
            if d_brace_main < 0.0 {
                inner_edge = inner_edge.min(-d_brace_main);
            }
            if d_brace_lower_side < 0.0 {
                inner_edge = inner_edge.min(-d_brace_lower_side);
            }
            if d_brace_upper_corner < 0.0 {
                inner_edge = inner_edge.min(-d_brace_upper_corner);
            }
            if d_brace_apron_v < 0.0 {
                inner_edge = inner_edge.min(-d_brace_apron_v);
            }
            if d_center_apron_stud < 0.0005 {
                inner_edge = inner_edge.min((0.011 - sx).max(0.0));
            }
            if d_upper_center_stud < 0.0005 {
                inner_edge = inner_edge.min((0.012 - sx).max(0.0));
            }
            let bevel = smoothstep(0.0, 0.0055, inner_edge);

            // Periodic wood grain noise oriented along beam length.
            let w_fbm = tile_fbm(u, v, 14, 3, 155);
            let grain_coord = if is_horiz {
                v * 72.0 + w_fbm * 2.2
            } else {
                u * 72.0 + w_fbm * 2.2
            };
            let grain = 0.5 + 0.5 * (grain_coord * TAU).sin();
            let fine_fiber = tile_value_noise(u, v, 64, 156);

            let base_oak = [0.20, 0.14, 0.095];
            let oak_mod = 0.80 + bevel * 0.24 + (grain - 0.5) * 0.26 + (fine_fiber - 0.5) * 0.14
                + (w_fbm - 0.5) * 0.16;
            rgb = scale_rgb(base_oak, oak_mod);

            // Subtle floor seam groove right at top/bottom stacking edge.
            let stack_groove = (1.0 - smoothstep(0.0, 0.006, v))
                .max(1.0 - smoothstep(0.994, 1.0, v));
            rgb = scale_rgb(rgb, 1.0 - stack_groove * 0.35);

            // Tiny wooden dowel pegs at major beam intersections.
            let peg_pos = [
                (0.113f32, 0.285f32),
                (0.113, 0.797),
                (0.236, 0.285),
                (0.236, 0.797),
            ];
            let mut peg_bump = 0.0f32;
            for &(px, py) in &peg_pos {
                let pd = ((sx - px).powi(2) + (v - py).powi(2)).sqrt();
                if pd < 0.0055 {
                    peg_bump = 1.0 - smoothstep(0.0025, 0.0055, pd);
                }
            }
            if peg_bump > 0.0 {
                rgb = mix_rgb(rgb, [0.11, 0.075, 0.05], peg_bump * 0.65);
            }

            h = 0.17 + bevel * 0.09 + (grain - 0.5) * 0.025 + peg_bump * 0.03 - stack_groove * 0.12;
            rough = 0.80 + (1.0 - grain) * 0.08;
        }

        // Recessed warm-wood mullioned cottage window inside jamb/rail frame.
        let win_in_bu = jamb_in; // sym_bu < 0.192
        let win_bot = breast_top;
        let win_top = lintel_bot;
        if sym_bu < win_in_bu && v > win_bot - 0.020 && v < win_top {
            if v < win_bot {
                // Warm projecting oak cottage windowsill.
                let sv = (v - (win_bot - 0.020)) / 0.020;
                let w_n = tile_fbm(u, v, 24, 2, 158);
                rgb = scale_rgb([0.30, 0.21, 0.135], 0.80 + sv * 0.30 + (w_n - 0.5) * 0.12);
                h = 0.27 + sv * 0.05;
                rough = 0.70;
            } else {
                let wx = (bay_u - (0.5 - win_in_bu)) / (2.0 * win_in_bu); // 0..1
                let wy = (v - win_bot) / (win_top - win_bot); // 0..1

                let reveal = sym_bu > win_in_bu - 0.016 || v < win_bot + 0.012 || v > win_top - 0.014;
                let frame_bu = 0.030;
                let frame_v = 0.017;
                let in_frame = sym_bu > win_in_bu - frame_bu
                    || v < win_bot + frame_v
                    || v > win_top - frame_v;
                // 2 panes wide x 3 panes tall classic cottage mullions.
                let in_vmul = sym_bu < 0.014;
                let in_hmul = (wy - 0.333).abs() < 0.020 || (wy - 0.667).abs() < 0.020;

                if reveal {
                    rgb = scale_rgb([0.24, 0.16, 0.10], 0.68);
                    h = -0.14;
                    rough = 0.76;
                } else if in_frame || in_vmul || in_hmul {
                    let w_n = tile_fbm(u, v, 36, 2, 159);
                    let wood_rgb = [0.36, 0.24, 0.14];
                    let shade = if in_frame { 0.96 } else { 1.04 } * (0.92 + (w_n - 0.5) * 0.14);
                    rgb = scale_rgb(wood_rgb, shade);
                    h = if in_frame || in_vmul { -0.17 } else { -0.19 };
                    rough = 0.58;
                } else {
                    // Moody dark cottage glass with wavy glint & subtle warm inner hint.
                    let wave = (tile_value_noise(u, v, 36, 160) - 0.5) * 0.08;
                    let diag = clamp01(wx * 0.5 + wy * 0.7 + wave + bay_idx * 0.05);
                    let glint_pos = (wx * 0.8 - wy * 0.55 + 0.15 + wave).abs();
                    let glint = (1.0 - smoothstep(0.0, 0.16, glint_pos)) * 0.52;
                    rgb = mix_rgb([0.09, 0.125, 0.165], [0.27, 0.33, 0.40], diag * 0.40 + glint * 0.48);

                    // Faint warm interior curtain/hearth depth in lower inner corner.
                    let warm_hint = (1.0 - smoothstep(0.0, 0.65, wy))
                        * (1.0 - smoothstep(0.0, 0.55, (wx - 0.32 - bay_idx * 0.36).abs()));
                    rgb = mix_rgb(rgb, [0.22, 0.17, 0.12], warm_hint * 0.26);

                    let top_ao = 1.0 - (1.0 - smoothstep(0.0, 0.08, 1.0 - wy)) * 0.30;
                    rgb = scale_rgb(rgb, top_ao);

                    h = -0.26 + wave * 0.08;
                    rough = 0.20; // ~51
                }
            }
        }

        (rgb, rough, h)
    })
}

/// Layer 2: European Roof Tiles (16 staggered scalloped barrel-tile rows x 12 columns).
fn generate_roof_tiles() -> PbrTexture {
    const ROWS: i32 = 16;
    const COLS: i32 = 12;
    const ROWS_F: f32 = ROWS as f32;
    const COLS_F: f32 = COLS as f32;
    const LIP_AMP: f32 = 0.22;

    let tile_info = |u: f32, row_idx: i32| -> (i32, f32, f32) {
        let r_wrap = row_idx.rem_euclid(ROWS);
        let stagger = if r_wrap % 2 == 1 { 0.5 } else { 0.0 };
        let us = u * COLS_F + stagger;
        let col = (us.floor() as i32).rem_euclid(COLS);
        let fu = us.fract();
        let lip = LIP_AMP * (fu * PI).sin().max(0.0).powf(0.85);
        (col, fu, lip)
    };

    build_texture(7.2, |u, v| {
        let row_f = v * ROWS_F;
        let row_i = row_f.floor() as i32;

        // Check whether the scalloped lower overhang of row_i + 1 overlaps this pixel.
        let (col_above, fu_above, lip_above) = tile_info(u, row_i + 1);
        let above_bot = (row_i + 1) as f32 - lip_above;

        let (win_row, win_col, win_fu, win_lv, dist_under_lip) = if row_f >= above_bot {
            let lv = (row_f - above_bot) / (1.0 + lip_above);
            (
                (row_i + 1).rem_euclid(ROWS),
                col_above,
                fu_above,
                clamp01(lv),
                1.0f32,
            )
        } else {
            let (col_cur, fu_cur, lip_cur) = tile_info(u, row_i);
            let cur_bot = row_i as f32 - lip_cur;
            let lv = (row_f - cur_bot) / (1.0 + lip_cur);
            (
                row_i.rem_euclid(ROWS),
                col_cur,
                fu_cur,
                clamp01(lv),
                above_bot - row_f,
            )
        };

        // Bold curved barrel-tile cross-section with crisp side interlocking troughs.
        let barrel = (win_fu * PI).sin().max(0.0).powf(0.68);
        let edge_d = win_fu.min(1.0 - win_fu);
        let trough_groove = 1.0 - smoothstep(0.0, 0.085, edge_d);
        let crest_hl = smoothstep(0.18, 0.50, edge_d);

        // Per-tile hash jitter (0.84..1.00) and slight height tilt for natural roof variation.
        let t_hash = tile_hash_xy(win_col, win_row, COLS, ROWS, 201);
        let t_warm = tile_hash_xy(win_col, win_row, COLS, ROWS, 202);
        let t_tilt = (tile_hash_xy(win_col, win_row, COLS, ROWS, 203) - 0.5) * 0.04;

        let grit = tile_fbm(u, v, 32, 3, 204);
        let patch = tile_fbm(u, v, 6, 4, 205);
        let (moss_d1, _, _) = tile_voronoi(u, v, 28, 206);

        // Overlapping course shadow cast beneath the scalloped upper lip.
        let overlap_shadow = 1.0 - smoothstep(0.0, 0.25, dist_under_lip);
        // Bottom lip bevel catch-light right at the protruding front edge.
        let lip_rim = (1.0 - smoothstep(0.0, 0.06, win_lv)) * (1.0 - trough_groove * 0.6);

        // Neutral bright base (0.84..1.00) so terracotta or slate tint stays rich and vivid.
        let tile_bright = lerp(0.845, 0.995, t_hash);
        let mut rgb = [
            tile_bright * (0.995 + (t_warm - 0.5) * 0.025),
            tile_bright * (0.985 + (t_warm - 0.5) * 0.012),
            tile_bright * (0.968 - (t_warm - 0.5) * 0.018),
        ];

        // Subtle clay/slate grain + crest-to-trough AO + bold course overlap shadows.
        let grain_mod = 1.0 + (grit - 0.5) * 0.08 + (patch - 0.5) * 0.05;
        let shade = grain_mod
            * (0.82 + 0.20 * crest_hl)
            * (1.0 - trough_groove * 0.26)
            * (1.0 - overlap_shadow * 0.56)
            + lip_rim * 0.055;
        rgb = scale_rgb(rgb, shade);

        // Faint weathering & moss hints collected strictly in damp crevices/under-lips.
        let moss_zone = clamp01(overlap_shadow * 0.72 + trough_groove * 0.58)
            * smoothstep(0.45, 0.78, patch)
            * (1.0 - smoothstep(0.15, 0.55, moss_d1));
        rgb = mix_rgb(rgb, [0.56, 0.60, 0.48], moss_zone * 0.28);

        // Strong 3D tile height: protruding lower lip slopes up under next course.
        let slope_h = lerp(0.44, 0.06, win_lv);
        let lip_bevel = smoothstep(0.0, 0.045, win_lv);
        let h = (slope_h * (0.58 + 0.42 * barrel) + t_tilt - trough_groove * 0.16)
            * (0.45 + 0.55 * lip_bevel)
            + (grit - 0.5) * 0.032;

        let rough = clamp01(0.84 + trough_groove * 0.08 + overlap_shadow * 0.07 - crest_hl * 0.04
            + moss_zone * 0.05 + (grit - 0.5) * 0.06);

        (rgb, rough, h)
    })
}

/// Layer 3: Modern Apartment / Plattenbau Facade (1 floor x 2 wide bays).
fn generate_plattenbau() -> PbrTexture {
    build_texture(6.0, |u, v| {
        let bay_idx = if u < 0.5 { 0.0f32 } else { 1.0f32 };

        // Neutral light-gray precast concrete surface.
        let n_broad = tile_fbm(u, v, 8, 4, 301);
        let n_grit = tile_fbm(u, v, 36, 3, 302);
        let (pit_d1, _, _) = tile_voronoi(u, v, 40, 303);
        let pit = 1.0 - smoothstep(0.0, 0.16, pit_d1);
        let streak = vertical_streak(u, 30, 56, 304);

        let panel_jitter = (bay_idx - 0.5) * 0.025;
        let conc_luma = 0.785 + panel_jitter + (n_broad - 0.5) * 0.075 + (n_grit - 0.5) * 0.055
            - pit * 0.035;
        let mut rgb = [conc_luma, conc_luma * 1.002, conc_luma * 0.992];
        let mut rough = 0.86 + (n_grit - 0.5) * 0.08 + pit * 0.04;
        let mut h = (n_grit - 0.5) * 0.055 + (n_broad - 0.5) * 0.025 - pit * 0.04;

        // Weathered vertical rain streaks below slab joint, left window sill, and balcony lip.
        let top_drip = smoothstep(0.68, 0.985, v);
        let mid_drip = if u < 0.5 {
            smoothstep(0.06, 0.32, v)
        } else {
            0.0
        };
        let grime = clamp01((top_drip * 0.55 + mid_drip * 0.42) * streak);
        rgb = mix_rgb(rgb, [0.54, 0.55, 0.54], grime * 0.38);
        rough = lerp(rough, 0.93, grime * 0.55);

        // Subtle recessed reveal groove on solid concrete parapet below left window.
        if u < 0.5 && (v - 0.17).abs() < 0.005 {
            rgb = scale_rgb(rgb, 0.80);
            h -= 0.05;
        }

        // Tiny precast form-tie holes near left bay solid panel corners.
        if u > 0.06 && u < 0.44 && v > 0.08 && v < 0.27 {
            for &tx in &[0.10f32, 0.40] {
                for &ty in &[0.11f32, 0.24] {
                    let td = ((u - tx).powi(2) + (v - ty).powi(2)).sqrt();
                    if td < 0.008 {
                        let k = 1.0 - smoothstep(0.003, 0.008, td);
                        rgb = scale_rgb(rgb, 1.0 - k * 0.42);
                        h -= k * 0.07;
                    }
                }
            }
        }

        // Crisp dark precast concrete panel expansion joints.
        let seam_u = u.min(1.0 - u).min((u - 0.5).abs());
        let seam_v = v.min(1.0 - v);
        let joint_u = 1.0 - smoothstep(0.006, 0.011, seam_u);
        let joint_v = 1.0 - smoothstep(0.008, 0.014, seam_v);
        let joint = joint_u.max(joint_v);
        let joint_ao = (1.0 - smoothstep(0.006, 0.022, seam_u))
            .max(1.0 - smoothstep(0.008, 0.024, seam_v));
        if joint_ao > 0.0 {
            rgb = scale_rgb(rgb, 1.0 - joint_ao * 0.14);
        }
        if joint > 0.0 {
            rgb = mix_rgb(rgb, [0.27, 0.275, 0.285], joint);
            h = lerp(h, -0.22, joint);
            rough = lerp(rough, 0.95, joint);
        }

        // Left bay: wide modern ribbon window (u = 0.055..0.445, v = 0.33..0.84).
        let wl = 0.055;
        let wr = 0.445;
        let wb = 0.330;
        let wt = 0.840;
        if u > wl - 0.008 && u < wr + 0.008 && v > 0.296 && v <= wb {
            // Extruded aluminum/concrete sill & drip flashing.
            let sv = (v - 0.296) / (wb - 0.296);
            if sv < 0.30 {
                rgb = scale_rgb(rgb, 0.72);
            } else {
                rgb = mix_rgb([0.58, 0.60, 0.62], [0.72, 0.74, 0.76], sv);
                h = 0.14 + sv * 0.03;
                rough = 0.56;
            }
        }
        if u > wl && u < wr && v > wb && v < wt {
            let wx = (u - wl) / (wr - wl);
            let wy = (v - wb) / (wt - wb);
            let reveal = u < wl + 0.011 || u > wr - 0.011 || v > wt - 0.014;
            let in_outer = u < wl + 0.024 || u > wr - 0.024 || v < wb + 0.016 || v > wt - 0.028;
            let in_mul = (u - 0.185).abs() < 0.008 || (u - 0.315).abs() < 0.008;
            let in_transom = u > 0.185 && u < 0.315 && (v - 0.680).abs() < 0.007;

            if reveal {
                rgb = [0.46, 0.47, 0.48];
                h = -0.17;
                rough = 0.82;
            } else if in_outer || in_mul || in_transom {
                rgb = [0.87, 0.88, 0.89];
                h = if in_transom { -0.20 } else { -0.185 };
                rough = 0.44;
            } else {
                let pane = if u < 0.185 {
                    0.0f32
                } else if u < 0.315 {
                    1.0
                } else {
                    2.0
                };
                let diag = clamp01(wx * 0.45 + wy * 0.72);
                let glint_pos = (wx * 0.9 - wy * 0.48 + 0.06).abs();
                let glint = (1.0 - smoothstep(0.0, 0.18, glint_pos)) * 0.52;
                rgb = mix_rgb([0.11, 0.15, 0.21], [0.33, 0.42, 0.50], diag * 0.46 + glint * 0.45);

                // Subtle venetian blind horizontal slats inside center pane.
                if (pane - 1.0).abs() < 0.1 && wy > 0.42 {
                    let blind = 0.5 + 0.5 * (wy * 54.0 * PI).sin();
                    rgb = mix_rgb(rgb, [0.46, 0.48, 0.50], 0.22 + 0.18 * blind);
                } else if (pane - 2.0).abs() < 0.1 {
                    let curt = smoothstep(0.76, 0.98, wx) * (0.4 + 0.6 * wy);
                    rgb = mix_rgb(rgb, [0.24, 0.25, 0.26], curt * 0.45);
                }

                let top_ao = 1.0 - (1.0 - smoothstep(0.0, 0.09, 1.0 - wy)) * 0.34;
                rgb = scale_rgb(rgb, top_ao);
                h = -0.26;
                rough = 0.185; // ~47
            }
        }

        // Right bay: recessed dark balcony alcove / loggia (u = 0.54..0.94, v = 0.06..0.90).
        let bl = 0.540;
        let br = 0.940;
        let bb = 0.060;
        let bt = 0.900;
        if u > bl && u < br && v > bb && v < bt {
            let bx = (u - bl) / (br - bl);
            let by = (v - bb) / (bt - bb);

            // Concrete balcony floor slab protruding along the bottom edge.
            if v < 0.125 {
                let sv = (v - bb) / (0.125 - bb);
                let drip_ao = smoothstep(0.0, 0.25, sv);
                let slab_c = mix_rgb([0.46, 0.47, 0.48], [0.76, 0.77, 0.77], drip_ao);
                rgb = scale_rgb(slab_c, 0.94 + (n_grit - 0.5) * 0.08);
                h = 0.15 + sv * 0.03;
                rough = 0.86;
            } else {
                // Deep shaded loggia side walls and ceiling soffit overhang.
                let side_w = 0.026;
                let soffit_h = 0.062;
                let in_left_wall = u < bl + side_w;
                let in_right_wall = u > br - side_w;
                let in_soffit = v > bt - soffit_h;

                if in_left_wall {
                    let t = (u - bl) / side_w;
                    rgb = scale_rgb([0.52, 0.53, 0.54], lerp(0.95, 0.34, t));
                    h = lerp(-0.04, -0.45, t);
                    rough = 0.90;
                } else if in_right_wall {
                    let t = (br - u) / side_w;
                    rgb = scale_rgb([0.48, 0.49, 0.50], lerp(0.92, 0.30, t));
                    h = lerp(-0.04, -0.45, t);
                    rough = 0.90;
                } else if in_soffit {
                    let t = (bt - v) / soffit_h;
                    rgb = scale_rgb([0.36, 0.37, 0.38], lerp(0.75, 0.24, t));
                    h = lerp(-0.06, -0.45, t);
                    rough = 0.92;
                } else {
                    // Deep interior rear wall of the loggia.
                    let depth_ao = clamp01(1.0 - by * 0.65) * 0.35 + (1.0 - smoothstep(0.0, 0.18, 1.0 - by)) * 0.45;
                    let floor_dark = 1.0 - smoothstep(0.125, 0.39, v);
                    rgb = scale_rgb([0.23, 0.24, 0.26], (1.0 - depth_ao * 0.52) * (1.0 - floor_dark * 0.42));
                    rgb = scale_rgb(rgb, 0.95 + (n_grit - 0.5) * 0.08);
                    h = -0.52;
                    rough = 0.92;

                    // Recessed balcony glass door + window inside loggia rear wall.
                    let in_door = u > 0.605 && u < 0.725 && v > 0.140 && v < 0.800;
                    let in_bwin = u > 0.745 && u < 0.885 && v > 0.430 && v < 0.800;
                    if in_door || in_bwin {
                        let (il, ir, ib, it) = if in_door {
                            (0.605, 0.725, 0.140, 0.800)
                        } else {
                            (0.745, 0.885, 0.430, 0.800)
                        };
                        let frame = u < il + 0.011 || u > ir - 0.011 || v < ib + 0.012 || v > it - 0.014;
                        let kick = in_door && v < 0.34;
                        if frame {
                            rgb = [0.46, 0.47, 0.48];
                            h = -0.49;
                            rough = 0.54;
                        } else if kick {
                            rgb = [0.16, 0.17, 0.19];
                            h = -0.51;
                            rough = 0.72;
                        } else {
                            let gx = (u - il) / (ir - il);
                            let gy = (v - ib) / (it - ib);
                            let g_ref = clamp01(gx * 0.4 + gy * 0.65) * 0.35;
                            rgb = mix_rgb([0.055, 0.075, 0.11], [0.17, 0.22, 0.28], g_ref);
                            h = -0.55;
                            rough = 0.20; // ~51
                        }
                    }
                }

                // Thin dark metal balcony railing bars crossing in front of the dark loggia!
                let rail_bot = 0.125;
                let rail_top = 0.415;
                if v >= rail_bot && v <= rail_top {
                    let in_top_rail = v > rail_top - 0.026;
                    let in_bot_rail = v < rail_bot + 0.018;
                    let bar_phase = (bx * 12.0).fract();
                    let bar_d = bar_phase.min(1.0 - bar_phase) / 12.0 * (br - bl);
                    let in_bar = bar_d < 0.0042;
                    let in_side_post = u < bl + 0.008 || u > br - 0.008;

                    if in_top_rail || in_bot_rail || in_bar || in_side_post {
                        let sheen = if in_top_rail {
                            smoothstep(rail_top - 0.026, rail_top, v) * 0.25
                        } else {
                            (1.0 - bar_d / 0.0042).max(0.0) * 0.18
                        };
                        rgb = [0.15 + sheen * 0.4, 0.16 + sheen * 0.4, 0.175 + sheen * 0.4];
                        h = if in_top_rail { 0.14 } else { 0.10 };
                        rough = 0.38;
                    }
                }
            }
        }

        (rgb, rough, h)
    })
}

/// Layer 4: Industrial Factory / Warehouse Cladding (32 periodic vertical corrugated ribs).
fn generate_industrial() -> PbrTexture {
    build_texture(6.2, |u, v| {
        let streak = vertical_streak(u, 36, 68, 401);
        let n_grime = tile_fbm(u, v, 14, 3, 402);
        let n_fine = tile_fbm(u, v, 34, 3, 403);

        // 32 exact periodic vertical corrugated sheet-metal ribs across u = 0..1.
        let s = (u * 32.0 * TAU).sin();
        let rib = (s * 1.15).clamp(-1.0, 1.0) * 0.45 + s * 0.55; // crisp rounded-trapezoid profile

        let metal_base = 0.75 + (n_fine - 0.5) * 0.045 + rib * 0.065;
        let mut rgb = [metal_base * 0.985, metal_base * 1.00, metal_base * 1.018];
        let mut rough = 0.44 - rib * 0.055 + (n_fine - 0.5) * 0.06;
        let mut h = rib * 0.175 + (n_fine - 0.5) * 0.012;

        // Vertical sheet-metal overlap seams every 8 ribs (4 sheets across u).
        let sheet_f = (u * 4.0).fract();
        let sheet_d = sheet_f.min(1.0 - sheet_f);
        if sheet_d < 0.008 {
            let seam = 1.0 - smoothstep(0.0, 0.008, sheet_d);
            rgb = scale_rgb(rgb, 1.0 - seam * 0.22);
            h -= seam * 0.04;
        }
        // Horizontal sheet overlap lap seam at v = 0.44.
        if v > 0.430 && v < 0.452 {
            let lap_shadow = 1.0 - smoothstep(0.430, 0.442, v);
            let lap_step = smoothstep(0.440, 0.448, v);
            rgb = scale_rgb(rgb, 1.0 - lap_shadow * 0.24 + lap_step * 0.04);
            h += lap_step * 0.03 - lap_shadow * 0.03;
            // Subtle fastener dots on rib crests.
            if (v - 0.446).abs() < 0.004 && s > 0.65 {
                rgb = scale_rgb(rgb, 0.72);
                h += 0.025;
            }
        }

        // Subtle weathering grime near bottom of metal cladding and below window/roof flashing.
        let lower_grime = (1.0 - smoothstep(0.22, 0.40, v)) * (0.35 + 0.65 * streak) * (0.6 + 0.4 * n_grime);
        let under_win_grime = smoothstep(0.56, 0.67, v) * (1.0 - smoothstep(0.67, 0.685, v)) * streak;
        let top_grime = smoothstep(0.89, 0.965, v) * streak;
        let grime_amt = clamp01(lower_grime * 0.72 + under_win_grime * 0.45 + top_grime * 0.35);
        rgb = mix_rgb(rgb, [0.43, 0.41, 0.38], grime_amt * 0.46);
        rough = lerp(rough, 0.78, grime_amt * 0.72);

        // Top galvanized drip flashing cap.
        if v > 0.950 {
            let ao = 1.0 - smoothstep(0.950, 0.964, v);
            let cap = smoothstep(0.960, 0.968, v);
            rgb = scale_rgb(rgb, 1.0 - ao * 0.24);
            rgb = mix_rgb(rgb, [0.49, 0.51, 0.54], cap);
            h = lerp(h, 0.145, cap);
            rough = lerp(rough, 0.46, cap);
        }

        // Darker concrete dado lower band (v < 0.22).
        if v < 0.234 {
            let (vor_d1, _, _) = tile_voronoi(u, v, 44, 404);
            let conc_n = tile_fbm(u, v, 12, 4, 405);
            let pit = 1.0 - smoothstep(0.0, 0.14, vor_d1);

            if v >= 0.206 {
                // Sloped concrete/metal flashing ledge capping dado.
                let lv = (v - 0.206) / (0.234 - 0.206);
                let l_shade = lerp(0.45, 0.60, lv) + (n_fine - 0.5) * 0.04;
                rgb = [l_shade, l_shade * 1.01, l_shade * 1.02];
                h = 0.21 + lv * 0.03;
                rough = 0.72;
            } else {
                let luma = 0.435 + (conc_n - 0.5) * 0.085 + (n_fine - 0.5) * 0.045 - pit * 0.03;
                rgb = [luma, luma * 1.005, luma * 1.01];
                // Splash grime near base + drip shadow right under flashing ledge.
                let base_dirt = (1.0 - smoothstep(0.0, 0.09, v)) * (0.5 + 0.5 * streak);
                let ledge_ao = smoothstep(0.180, 0.206, v);
                rgb = mix_rgb(rgb, [0.27, 0.27, 0.25], base_dirt * 0.48);
                rgb = scale_rgb(rgb, 1.0 - ledge_ao * 0.28);
                // Subtle concrete expansion seams aligned with sheet seams.
                if sheet_d < 0.016 {
                    rgb = scale_rgb(rgb, 1.0 - (1.0 - smoothstep(0.0, 0.016, sheet_d)) * 0.36);
                    h = -0.06;
                } else {
                    h = 0.09 + (conc_n - 0.5) * 0.032 - pit * 0.025;
                }
                rough = 0.89 + (n_fine - 0.5) * 0.06;
            }
        }

        // Industrial clerestory multi-pane steel window strip (v = 0.68..0.86).
        let wb = 0.680;
        let wt = 0.860;
        if v >= wb - 0.016 && v <= wt + 0.016 {
            let in_header = v < wb || v > wt;
            if in_header {
                let sill_shade = if v < wb { 0.32 } else { 0.26 };
                rgb = [sill_shade, sill_shade * 1.04, sill_shade * 1.10];
                h = 0.145;
                rough = 0.48;
            } else {
                let wy = (v - wb) / (wt - wb);
                let pane_f = (u * 16.0).fract();
                let pane_i = (u * 16.0).floor() as i32;
                let pane_d = pane_f.min(1.0 - pane_f);
                let major_d = sheet_d;

                let in_major_mullion = major_d < 0.032;
                let in_minor_mullion = pane_d < 0.065;
                let in_transom = (wy - 0.50).abs() < 0.036;
                let in_border = wy < 0.055 || wy > 0.945;

                if in_major_mullion || in_minor_mullion || in_transom || in_border {
                    let steel_luma = if in_major_mullion { 0.24 } else { 0.30 };
                    rgb = [steel_luma, steel_luma * 1.03, steel_luma * 1.08];
                    h = if in_major_mullion { -0.09 } else { -0.13 };
                    rough = 0.46;
                } else {
                    let pj = tile_hash_xy(pane_i, 0, 16, 1, 408);
                    let diag = clamp01(pane_f * 0.45 + wy * 0.65);
                    let glint_pos = (pane_f * 0.8 - wy * 0.55 + 0.12).abs();
                    let glint = (1.0 - smoothstep(0.0, 0.22, glint_pos)) * 0.45;
                    let base_g = [0.12, 0.16, 0.20];
                    let refl_g = [0.30 + (pj - 0.5) * 0.08, 0.36 + (pj - 0.5) * 0.08, 0.42 + (pj - 0.5) * 0.08];
                    rgb = mix_rgb(base_g, refl_g, diag * 0.44 + glint * 0.40 + pj * 0.14);

                    // Subtle dust film gathered along lower corners of factory panes.
                    let dust = (1.0 - smoothstep(0.0, 0.32, wy)) * (0.4 + 0.6 * n_fine);
                    rgb = mix_rgb(rgb, [0.30, 0.31, 0.29], dust * 0.24);
                    // Faint top overhang shadow inside strip window.
                    let top_ao = 1.0 - (1.0 - smoothstep(0.0, 0.14, 1.0 - wy)) * 0.30;
                    rgb = scale_rgb(rgb, top_ao);

                    h = -0.24;
                    rough = lerp(0.22, 0.32, dust); // ~56..82 (glossy industrial glass)
                }
            }
        }

        (rgb, rough, h)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_five_valid_512_building_textures() {
        let textures = generate_building_textures();
        assert_eq!(textures.len(), 5);
        let expected_bytes = (TEX_SIZE * TEX_SIZE * 4) as usize;
        for (i, tex) in textures.iter().enumerate() {
            assert_eq!(tex.width, 512, "layer {i} width mismatch");
            assert_eq!(tex.height, 512, "layer {i} height mismatch");
            assert_eq!(tex.albedo.len(), expected_bytes, "layer {i} albedo size mismatch");
            assert_eq!(tex.normal.len(), expected_bytes, "layer {i} normal size mismatch");
        }
    }
}
