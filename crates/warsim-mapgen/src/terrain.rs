use crate::noise::{fbm2, ridged2, smoothstep};
use glam::Vec2;
use rayon::prelude::*;
use warsim_core::{MapType, SimRng};

pub const WATER_LEVEL: f32 = 22.0;

pub struct RiverProfile {
    pub centerline: Vec<[f32; 2]>,
    pub half_width: Vec<f32>,
    /// Additional distributary channels for `RiverDelta` maps.
    pub extra_channels: Vec<(Vec<[f32; 2]>, Vec<f32>)>,
    /// Coastal shoreline parameters for `CoastalPeninsula`: `(size_m, base_coast_z, bay_depth_m, bay_half_w, phase)`.
    pub coastal_params: Option<[f32; 5]>,
}

fn query_polyline_signed_bank(pts: &[[f32; 2]], hws: &[f32], x: f32, z: f32) -> (f32, f32, f32, [f32; 2]) {
    let p = Vec2::new(x, z);
    let mut best_d2 = f32::INFINITY;
    let mut best_hw = 30.0f32;
    let mut best_t = 0.0f32;
    let mut best_pt = [0.0f32, 0.0f32];
    let seg_count = pts.len().saturating_sub(1);

    for i in 0..seg_count {
        let a = Vec2::from_array(pts[i]);
        let b = Vec2::from_array(pts[i + 1]);
        let ab = b - a;
        let len2 = ab.length_squared();
        let u = if len2 > 1e-6 {
            ((p - a).dot(ab) / len2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let proj = a + ab * u;
        let d2 = p.distance_squared(proj);
        if d2 < best_d2 {
            best_d2 = d2;
            best_hw = hws[i] + (hws[i + 1] - hws[i]) * u;
            best_t = (i as f32 + u) / seg_count as f32;
            best_pt = proj.to_array();
        }
    }

    let dist = best_d2.sqrt();
    (dist - best_hw, best_hw, best_t, best_pt)
}

impl RiverProfile {
    /// Generates a meandering Central European river flowing roughly WSW -> ENE.
    pub fn generate(size_m: f32, seed: u64) -> Self {
        let mut rng = SimRng::new(seed ^ 0xC1A0_F100);
        let samples = 160usize;
        let base_z = size_m * rng.range_f32(0.42, 0.58);
        let slope = rng.range_f32(-0.18, 0.18);
        let amp1 = size_m * rng.range_f32(0.08, 0.14);
        let amp2 = size_m * rng.range_f32(0.03, 0.06);
        let phase1 = rng.range_f32(0.0, std::f32::consts::TAU);
        let phase2 = rng.range_f32(0.0, std::f32::consts::TAU);
        let base_hw = rng.range_f32(28.0, 38.0);

        let mut centerline = Vec::with_capacity(samples);
        let mut half_width = Vec::with_capacity(samples);

        for i in 0..samples {
            let t = i as f32 / (samples - 1) as f32;
            let x = -120.0 + t * (size_m + 240.0);
            let z = base_z
                + (t - 0.5) * size_m * slope
                + (t * std::f32::consts::TAU * 1.15 + phase1).sin() * amp1
                + (t * std::f32::consts::TAU * 2.4 + phase2).sin() * amp2;
            let hw = base_hw + ((t * 9.3 + phase1).sin() * 0.5 + 0.5) * 14.0;
            centerline.push([x, z]);
            half_width.push(hw);
        }

        Self {
            centerline,
            half_width,
            extra_channels: Vec::new(),
            coastal_params: None,
        }
    }

    /// Generates water/river profiles tailored to the selected `MapType`.
    pub fn generate_for_type(size_m: f32, seed: u64, map_type: MapType) -> Self {
        match map_type {
            MapType::RiverValley => Self::generate(size_m, seed),
            MapType::HighlandPass => {
                let mut rv = Self::generate(size_m, seed ^ 0x4A11_7711);
                for hw in &mut rv.half_width {
                    *hw = (*hw * 0.52).clamp(14.0, 22.0);
                }
                rv
            }
            MapType::RiverDelta => {
                let mut rng = SimRng::new(seed ^ 0xD317_A001);
                let samples = 160usize;
                let base_z = size_m * 0.50;
                let phase = rng.range_f32(0.0, std::f32::consts::TAU);

                // Wide central main river channel.
                let mut main_c = Vec::with_capacity(samples);
                let mut main_hw = Vec::with_capacity(samples);
                for i in 0..samples {
                    let t = i as f32 / (samples - 1) as f32;
                    let x = -120.0 + t * (size_m + 240.0);
                    let z = base_z
                        + (t * std::f32::consts::TAU * 1.1 + phase).sin() * size_m * 0.055;
                    let hw = 30.0 + ((t * 7.2 + phase).sin() * 0.5 + 0.5) * 10.0;
                    main_c.push([x, z]);
                    main_hw.push(hw);
                }

                // Northern & southern looping distributary channels forming 2-3 low tactical islands.
                let mut north_c = Vec::with_capacity(samples);
                let mut north_hw = Vec::with_capacity(samples);
                let mut south_c = Vec::with_capacity(samples);
                let mut south_hw = Vec::with_capacity(samples);
                for i in 0..samples {
                    let t = i as f32 / (samples - 1) as f32;
                    let x = -120.0 + t * (size_m + 240.0);
                    let envelope = (t * std::f32::consts::PI).sin().powf(0.85);
                    let mz = main_c[i][1];
                    let n_off = envelope * size_m * 0.145 * (0.78 + 0.22 * (t * 6.5 + phase).cos());
                    let s_off = envelope * size_m * 0.140 * (0.78 + 0.22 * (t * 5.8 - phase).sin());
                    north_c.push([x, mz - n_off]);
                    north_hw.push(24.0 + envelope * 10.0);
                    south_c.push([x, mz + s_off]);
                    south_hw.push(24.0 + envelope * 10.0);
                }

                Self {
                    centerline: main_c,
                    half_width: main_hw,
                    extra_channels: vec![(north_c, north_hw), (south_c, south_hw)],
                    coastal_params: None,
                }
            }
            MapType::CoastalPeninsula => {
                let mut rng = SimRng::new(seed ^ 0xC0A5_7A1E);
                let phase = rng.range_f32(0.0, std::f32::consts::TAU);
                let base_coast_z = size_m * 0.65;
                let bay_depth = size_m * 0.26;
                let bay_half_w = size_m * 0.20;

                // Short northern feeder river entering the head of the central tidal bay.
                let samples = 64usize;
                let mut feeder_c = Vec::with_capacity(samples);
                let mut feeder_hw = Vec::with_capacity(samples);
                for i in 0..samples {
                    let t = i as f32 / (samples - 1) as f32;
                    let z = -60.0 + t * (base_coast_z - bay_depth + 140.0);
                    let x = size_m * 0.50
                        + (t * std::f32::consts::TAU * 1.3 + phase).sin() * size_m * 0.045;
                    let hw = 18.0 + t * 24.0;
                    feeder_c.push([x, z]);
                    feeder_hw.push(hw);
                }

                Self {
                    centerline: feeder_c,
                    half_width: feeder_hw,
                    extra_channels: Vec::new(),
                    coastal_params: Some([size_m, base_coast_z, bay_depth, bay_half_w, phase]),
                }
            }
        }
    }

    /// Evaluates the signed distance from the coastal shoreline (`> 0` on dry northern land, `< 0` in southern sea/bay).
    #[inline]
    pub fn coastal_signed_bank(&self, x: f32, z: f32) -> Option<f32> {
        let [size_m, base_coast_z, bay_depth, bay_half_w, phase] = self.coastal_params?;
        let nx = (x / size_m).clamp(-0.5, 1.5);
        let curve = (nx * std::f32::consts::TAU * 1.25 + phase).sin() * (size_m * 0.032)
            + (nx * std::f32::consts::TAU * 2.7 - phase * 0.5).cos() * (size_m * 0.015);
        let dx_bay = (x - size_m * 0.50) / bay_half_w.max(1.0);
        let bay_indent = (-dx_bay * dx_bay * 1.65).exp() * bay_depth;
        let shore_z = base_coast_z + curve - bay_indent;
        Some(shore_z - z)
    }

    /// Returns `(signed_distance_from_bank, interpolated_half_width, t_along_river, nearest_point)`.
    pub fn query(&self, x: f32, z: f32) -> (f32, f32, f32, [f32; 2]) {
        let mut best = query_polyline_signed_bank(&self.centerline, &self.half_width, x, z);
        for (c, hw) in &self.extra_channels {
            let q = query_polyline_signed_bank(c, hw, x, z);
            if q.0 < best.0 {
                best = q;
            }
        }
        if let Some(sea_sb) = self.coastal_signed_bank(x, z) {
            if sea_sb < best.0 {
                best = (sea_sb, 200.0, 0.5, [x, z + sea_sb]);
            }
        }
        best
    }

    /// Returns the river center `(x, z)` and local unit tangent at parameter `t` in `[0, 1]`.
    pub fn sample_at(&self, t: f32) -> ([f32; 2], [f32; 2], f32) {
        let max_i = (self.centerline.len() - 1) as f32;
        let ft = (t.clamp(0.0, 1.0)) * max_i;
        let i0 = ft.floor() as usize;
        let i1 = (i0 + 1).min(self.centerline.len() - 1);
        let u = ft - i0 as f32;
        let a = Vec2::from_array(self.centerline[i0]);
        let b = Vec2::from_array(self.centerline[i1]);
        let pos = a.lerp(b, u);
        let tangent = (b - a).normalize_or(Vec2::X);
        let hw = self.half_width[i0] + (self.half_width[i1] - self.half_width[i0]) * u;
        (pos.to_array(), tangent.to_array(), hw)
    }
}

/// Builds the base rolling Central European heightmap (with optional carved river valley).
pub fn build_base_heightmap(
    size_m: f32,
    height_res: u32,
    hilliness: f32,
    seed: u64,
    river: Option<&RiverProfile>,
) -> Vec<f32> {
    build_base_heightmap_typed(size_m, height_res, hilliness, seed, river, MapType::RiverValley)
}

/// Builds a base heightmap tailored to the chosen `MapType` topology.
pub fn build_base_heightmap_typed(
    size_m: f32,
    height_res: u32,
    hilliness: f32,
    seed: u64,
    river: Option<&RiverProfile>,
    map_type: MapType,
) -> Vec<f32> {
    let spacing = size_m / (height_res - 1) as f32;
    let type_hill_mult = match map_type {
        MapType::RiverValley => 1.0,
        MapType::RiverDelta => 0.42,
        MapType::CoastalPeninsula => 0.72,
        MapType::HighlandPass => 1.45,
    };
    let hill_scale = (hilliness * type_hill_mult).clamp(0.1, 2.4);

    let rows: Vec<Vec<f32>> = (0..height_res)
        .into_par_iter()
        .map(|iz| {
            let z = iz as f32 * spacing;
            let mut row = Vec::with_capacity(height_res as usize);
            for ix in 0..height_res {
                let x = ix as f32 * spacing;

                // Broad rolling European hills + tactical ridges.
                let macro_h = fbm2(x * 0.00048, z * 0.00048, seed ^ 0x1010, 4);
                let ridge_h = ridged2(x * 0.00062, z * 0.00062, seed ^ 0x2020, 3);
                let detail_h = fbm2(x * 0.0021, z * 0.0021, seed ^ 0x3030, 3) - 0.5;
                let micro_h = fbm2(x * 0.0075, z * 0.0075, seed ^ 0x4040, 2) - 0.5;

                let nx = (x / size_m) * 2.0 - 1.0;
                let nz = (z / size_m) * 2.0 - 1.0;
                let flank_bias = match map_type {
                    MapType::HighlandPass => (nz.abs().powf(1.25) * 1.15 + nx.abs().powf(2.2) * 0.18) * 68.0,
                    MapType::RiverDelta => (nz.abs().powf(2.2) * 0.30) * 28.0,
                    MapType::CoastalPeninsula => ((-nz).max(0.0).powf(1.6) * 0.45) * 34.0,
                    MapType::RiverValley => (nz.abs().powf(1.6) * 0.72 + nx.abs().powf(2.0) * 0.25) * 48.0,
                };

                let base_elev = match map_type {
                    MapType::RiverDelta => WATER_LEVEL + 6.5,
                    MapType::CoastalPeninsula => WATER_LEVEL + 10.0,
                    _ => 34.0,
                };
                let mut h = base_elev
                    + (macro_h * 58.0 + ridge_h * 34.0 + flank_bias) * hill_scale
                    + detail_h * 11.0 * hill_scale.max(0.35)
                    + micro_h * 1.6;

                if let Some(rv) = river {
                    if let Some(sea_sb) = rv.coastal_signed_bank(x, z) {
                        // Gentle sandy coastal beach sloping cleanly into the southern ocean & central bay (zero cliffs!).
                        let coast_t = smoothstep(-45.0, 210.0, sea_sb);
                        let sea_floor = WATER_LEVEL - 8.5 + micro_h * 0.5;
                        let coastal_land = h.max(WATER_LEVEL + 4.2);
                        h = sea_floor + (coastal_land - sea_floor) * coast_t;
                    }

                    // Carve smooth gentle river channels (main + delta distributaries / feeder stream).
                    let mut chan_sb = query_polyline_signed_bank(&rv.centerline, &rv.half_width, x, z).0;
                    for (c, hw) in &rv.extra_channels {
                        let q = query_polyline_signed_bank(c, hw, x, z).0;
                        if q < chan_sb {
                            chan_sb = q;
                        }
                    }
                    let valley_outer = match map_type {
                        MapType::RiverDelta => 240.0,
                        MapType::HighlandPass => 310.0,
                        _ => 390.0,
                    };
                    let valley_t = smoothstep(26.0, valley_outer, chan_sb);
                    let valley_floor = WATER_LEVEL + 4.5 + (macro_h - 0.5) * 2.4;
                    if rv.coastal_params.is_none() || chan_sb < 180.0 {
                        h = valley_floor + (h - valley_floor) * valley_t;
                    }

                    if chan_sb < 48.0 {
                        let bed_t = smoothstep(-22.0, 48.0, chan_sb);
                        let channel_depth = WATER_LEVEL - 4.8 + (micro_h * 0.6);
                        let bank_top = h.max(WATER_LEVEL + 2.8);
                        h = channel_depth + (bank_top - channel_depth) * bed_t;
                    }

                    // Guarantee open sea/bay floor stays cleanly submerged even where feeder stream meets the coast.
                    if let Some(sea_sb) = rv.coastal_signed_bank(x, z) {
                        if sea_sb < 0.0 {
                            let depth_t = smoothstep(0.0, -90.0, sea_sb);
                            let target_floor = WATER_LEVEL - 1.2 - depth_t * 8.0;
                            h = h.min(target_floor);
                        }
                    }
                }

                row.push(h);
            }
            row
        })
        .collect();

    let mut heights = Vec::with_capacity((height_res * height_res) as usize);
    for r in rows {
        heights.extend_from_slice(&r);
    }
    heights
}

/// Smoothly levels terrain gently around a town plateau so European streets & buildings sit cleanly.
pub fn flatten_plateau(
    heights: &mut [f32],
    height_res: u32,
    size_m: f32,
    center: [f32; 2],
    inner_r: f32,
    outer_r: f32,
    target_y: f32,
    strength: f32,
    river: Option<&RiverProfile>,
) {
    let spacing = size_m / (height_res - 1) as f32;
    let c = Vec2::from_array(center);
    for iz in 0..height_res {
        let z = iz as f32 * spacing;
        for ix in 0..height_res {
            let x = ix as f32 * spacing;
            let d = c.distance(Vec2::new(x, z));
            if d >= outer_r {
                continue;
            }
            // Smoothly fade out flattening toward the river corridor (never a hard cliff cutoff!).
            let river_fade = river
                .map(|rv| smoothstep(42.0, 175.0, rv.query(x, z).0))
                .unwrap_or(1.0);
            let w = (1.0 - smoothstep(inner_r, outer_r, d)) * strength * river_fade;
            if w < 1e-4 {
                continue;
            }
            let idx = (iz * height_res + ix) as usize;
            heights[idx] = heights[idx] + (target_y - heights[idx]) * w;
        }
    }
}

/// Samples bilinear height directly from a raw height slice.
#[inline]
pub fn sample_height_raw(heights: &[f32], height_res: u32, size_m: f32, x: f32, z: f32) -> f32 {
    let max_idx = (height_res - 1) as f32;
    let gx = (x / size_m * max_idx).clamp(0.0, max_idx);
    let gz = (z / size_m * max_idx).clamp(0.0, max_idx);
    let x0 = gx.floor() as u32;
    let z0 = gz.floor() as u32;
    let x1 = (x0 + 1).min(height_res - 1);
    let z1 = (z0 + 1).min(height_res - 1);
    let fx = gx - x0 as f32;
    let fz = gz - z0 as f32;
    let stride = height_res as usize;
    let h00 = heights[(z0 as usize) * stride + (x0 as usize)];
    let h10 = heights[(z0 as usize) * stride + (x1 as usize)];
    let h01 = heights[(z1 as usize) * stride + (x0 as usize)];
    let h11 = heights[(z1 as usize) * stride + (x1 as usize)];
    let hx0 = h00 + (h10 - h00) * fx;
    let hx1 = h01 + (h11 - h01) * fx;
    hx0 + (hx1 - hx0) * fz
}
