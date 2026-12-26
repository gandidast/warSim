pub mod features;
pub mod noise;
pub mod terrain;
pub mod town_gen;

use features::{
    build_bridges_for_road, catmull_rom_chain, distance_to_polyline, find_and_place_hilltop_ruin,
    grade_road_into_heightmap,
};
use glam::Vec2;
use noise::{fbm2, hash2f, sample_farmland_parcel, smoothstep};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use terrain::{
    RiverProfile, WATER_LEVEL, build_base_heightmap_typed, flatten_plateau, sample_height_raw,
};
use town_gen::generate_organic_european_town;
use warsim_core::{
    Biome, Bridge, Building, BuildingKind, HomebaseSite, MapData, MapType, PlazaRect, PlazaSurface,
    PropInstance, PropKind, RoadSegment, SimRng, TerrainKind, TreeInstance, TreeKind,
};

const RUNWAY_LOCAL_X: f32 = -76.0;
const RUNWAY_HALF_LEN: f32 = 110.0; // 220 m total length
const RUNWAY_WIDTH: f32 = 22.0;
const YARD_HALF_EXTENTS: [f32; 2] = [28.0, 22.0];
const HELIPAD_LOCAL: [f32; 2] = [0.0, -48.0];
const HELIPAD_HALF_EXTENTS: [f32; 2] = [14.0, 14.0];
const HANGAR_SIZE: [f32; 3] = [20.0, 11.5, 30.0];
const HANGAR_LOCALS: [[f32; 2]; 2] = [[-34.0, 52.0], [-34.0, -88.0]];

/// Parameters controlling procedural battlefield generation.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MapGenConfig {
    pub seed: u64,
    pub size_m: f32,
    pub height_res: u32,
    pub surface_res: u32,
    /// `0.1..=2.0`, default `1.0` (rolling hills with tactical ridges).
    pub hilliness: f32,
    /// `0.0..=1.0`, default `0.55`.
    pub forest_density: f32,
    /// `0.4..=1.8`, default `1.0`.
    pub town_size: f32,
    pub river_enabled: bool,
    #[serde(default)]
    pub biome: Biome,
    #[serde(default)]
    pub map_type: MapType,
}

impl Default for MapGenConfig {
    fn default() -> Self {
        Self {
            seed: 19890427,
            size_m: 4096.0,
            height_res: 513,
            surface_res: 2048,
            hilliness: 1.0,
            forest_density: 0.55,
            town_size: 1.0,
            river_enabled: true,
            biome: Biome::CentralEuropeSummer,
            map_type: MapType::RiverValley,
        }
    }
}

/// Local coordinate frame matching `instanced.wgsl` and `point_in_plaza`.
#[derive(Clone, Debug)]
struct HomebaseZone {
    site: HomebaseSite,
    target_y: f32,
}

impl HomebaseZone {
    fn axes(&self) -> (Vec2, Vec2) {
        let (s, c) = self.site.yaw.sin_cos();
        (Vec2::new(c, -s), Vec2::new(s, c))
    }

    fn local_to_world(&self, lx: f32, lz: f32) -> Vec2 {
        let (ax, az) = self.axes();
        Vec2::from_array(self.site.center) + ax * lx + az * lz
    }

    fn world_to_local(&self, x: f32, z: f32) -> (f32, f32) {
        let d = Vec2::new(x - self.site.center[0], z - self.site.center[1]);
        let (ax, az) = self.axes();
        (d.dot(ax), d.dot(az))
    }

    fn is_in_clear_zone(&self, x: f32, z: f32, runway_pad: f32, pad: f32) -> bool {
        let (lx, lz) = self.world_to_local(x, z);
        if (lx - RUNWAY_LOCAL_X).abs() <= RUNWAY_WIDTH * 0.5 + runway_pad
            && lz.abs() <= RUNWAY_HALF_LEN + runway_pad
        {
            return true;
        }
        if lx.abs() <= YARD_HALF_EXTENTS[0] + pad && lz.abs() <= YARD_HALF_EXTENTS[1] + pad {
            return true;
        }
        if (lx - HELIPAD_LOCAL[0]).abs() <= HELIPAD_HALF_EXTENTS[0] + pad
            && (lz - HELIPAD_LOCAL[1]).abs() <= HELIPAD_HALF_EXTENTS[1] + pad
        {
            return true;
        }
        for &[hx, hz] in &HANGAR_LOCALS {
            if (lx - hx).abs() <= HANGAR_SIZE[0] * 0.5 + pad
                && (lz - hz).abs() <= HANGAR_SIZE[2] * 0.5 + pad
            {
                return true;
            }
        }
        false
    }

    fn build_runway_road(&self) -> RoadSegment {
        let start = Vec2::from_array(self.site.runway_start);
        let end = Vec2::from_array(self.site.runway_end);
        let steps = 22usize;
        let mut points = Vec::with_capacity(steps + 1);
        for i in 0..=steps {
            let t = i as f32 / steps as f32;
            points.push(start.lerp(end, t).to_array());
        }
        RoadSegment {
            points,
            width: RUNWAY_WIDTH,
            is_asphalt: true,
        }
    }
}

fn build_site(side: u8, center: Vec2, yaw: f32) -> HomebaseSite {
    let (s, c) = yaw.sin_cos();
    let ax = Vec2::new(c, -s);
    let az = Vec2::new(s, c);
    let helipad = center + ax * HELIPAD_LOCAL[0] + az * HELIPAD_LOCAL[1];
    let runway_start = center + ax * RUNWAY_LOCAL_X - az * RUNWAY_HALF_LEN;
    let runway_end = center + ax * RUNWAY_LOCAL_X + az * RUNWAY_HALF_LEN;
    HomebaseSite {
        side,
        center: center.to_array(),
        yaw,
        helipad: helipad.to_array(),
        runway_start: runway_start.to_array(),
        runway_end: runway_end.to_array(),
    }
}

fn min_dist_to_roads(pt: Vec2, roads: &[RoadSegment]) -> f32 {
    let mut best = f32::INFINITY;
    for r in roads {
        let (d, _) = distance_to_polyline(&r.points, pt);
        best = best.min((d - r.width * 0.5).max(0.0));
    }
    best
}

fn site_river_min(site: &HomebaseSite, river: &RiverProfile) -> f32 {
    let (s, c) = site.yaw.sin_cos();
    let ax = Vec2::new(c, -s);
    let az = Vec2::new(s, c);
    let center = Vec2::from_array(site.center);
    let mut min_sb = f32::INFINITY;
    let sample_locals = [
        [0.0, 0.0],
        [YARD_HALF_EXTENTS[0], YARD_HALF_EXTENTS[1]],
        [YARD_HALF_EXTENTS[0], -YARD_HALF_EXTENTS[1]],
        [-YARD_HALF_EXTENTS[0], YARD_HALF_EXTENTS[1]],
        [-YARD_HALF_EXTENTS[0], -YARD_HALF_EXTENTS[1]],
        [HELIPAD_LOCAL[0], HELIPAD_LOCAL[1]],
        [HELIPAD_LOCAL[0] + HELIPAD_HALF_EXTENTS[0], HELIPAD_LOCAL[1] + HELIPAD_HALF_EXTENTS[1]],
        [HELIPAD_LOCAL[0] - HELIPAD_HALF_EXTENTS[0], HELIPAD_LOCAL[1] - HELIPAD_HALF_EXTENTS[1]],
        [RUNWAY_LOCAL_X, -RUNWAY_HALF_LEN],
        [RUNWAY_LOCAL_X, -RUNWAY_HALF_LEN * 0.5],
        [RUNWAY_LOCAL_X, 0.0],
        [RUNWAY_LOCAL_X, RUNWAY_HALF_LEN * 0.5],
        [RUNWAY_LOCAL_X, RUNWAY_HALF_LEN],
        [RUNWAY_LOCAL_X - RUNWAY_WIDTH * 0.5, -RUNWAY_HALF_LEN],
        [RUNWAY_LOCAL_X - RUNWAY_WIDTH * 0.5, RUNWAY_HALF_LEN],
        [RUNWAY_LOCAL_X + RUNWAY_WIDTH * 0.5, -RUNWAY_HALF_LEN],
        [RUNWAY_LOCAL_X + RUNWAY_WIDTH * 0.5, RUNWAY_HALF_LEN],
    ];
    for [lx, lz] in sample_locals {
        let p = center + ax * lx + az * lz;
        min_sb = min_sb.min(river.query(p.x, p.y).0);
    }
    for &[hx, hz] in &HANGAR_LOCALS {
        let ex = HANGAR_SIZE[0] * 0.5;
        let ez = HANGAR_SIZE[2] * 0.5;
        for sx in [-ex, ex] {
            for sz in [-ez, ez] {
                let p = center + ax * (hx + sx) + az * (hz + sz);
                min_sb = min_sb.min(river.query(p.x, p.y).0);
            }
        }
    }
    min_sb
}

fn site_road_clearance(site: &HomebaseSite, roads: &[RoadSegment]) -> (f32, f32) {
    let (s, c) = site.yaw.sin_cos();
    let ax = Vec2::new(c, -s);
    let az = Vec2::new(s, c);
    let center = Vec2::from_array(site.center);

    let mut hangar_min = f32::INFINITY;
    for &[hx, hz] in &HANGAR_LOCALS {
        let h_center = center + ax * hx + az * hz;
        let h_rad = (HANGAR_SIZE[0] * 0.5).hypot(HANGAR_SIZE[2] * 0.5);
        hangar_min = hangar_min.min(min_dist_to_roads(h_center, roads) - h_rad);
    }

    let mut fp_min = min_dist_to_roads(center, roads) - YARD_HALF_EXTENTS[0].hypot(YARD_HALF_EXTENTS[1]);
    fp_min = fp_min.min(
        min_dist_to_roads(Vec2::from_array(site.helipad), roads)
            - HELIPAD_HALF_EXTENTS[0].hypot(HELIPAD_HALF_EXTENTS[1]),
    );
    let r_start = Vec2::from_array(site.runway_start);
    let r_end = Vec2::from_array(site.runway_end);
    for i in 0..=8 {
        let p = r_start.lerp(r_end, i as f32 / 8.0);
        fp_min = fp_min.min(min_dist_to_roads(p, roads) - RUNWAY_WIDTH * 0.5);
    }
    (hangar_min, fp_min)
}

fn select_homebase_site(
    side: u8,
    size: f32,
    town_center: Vec2,
    roads: &[RoadSegment],
    river: Option<&RiverProfile>,
    heights: &[f32],
    h_res: u32,
) -> HomebaseZone {
    let yaw = if side == 0 { 0.0 } else { std::f32::consts::PI };
    let target_x = if side == 0 { size * 0.13 } else { size * 0.87 };
    let x_offsets: [f32; 5] = [0.0, -0.015, 0.015, -0.03, 0.03];
    // On >= 3 km maps keep even the outer runway edge >= 260 m inside the border; on smaller
    // test maps keep the base center >= 260 m inside the border (runway still >= 150 m inside).
    let runway_margin = if size >= 3000.0 {
        260.0 + (-RUNWAY_LOCAL_X) + RUNWAY_WIDTH * 0.5
    } else {
        260.0
    };
    let z_margin = if size >= 3000.0 {
        260.0 + RUNWAY_HALF_LEN
    } else {
        260.0
    };
    let is_coastal = river.is_some_and(|r| r.coastal_params.is_some());
    let z_max = if is_coastal {
        (size * 0.48).max(z_margin + 10.0)
    } else {
        size - z_margin
    };
    let z_steps = 28usize;

    let mut best_site: Option<(f32, HomebaseSite)> = None;
    for min_road_gap in [18.0f32, 6.0, 2.0, -10.0] {
        for &dx_frac in &x_offsets {
            let cx = (target_x + dx_frac * size).clamp(runway_margin, size - runway_margin);
            for iz in 0..=z_steps {
                let t = iz as f32 / z_steps as f32;
                let cz = z_margin + t * (z_max - z_margin).max(0.0);
                let center = Vec2::new(cx, cz);
                let dist_tc = center.distance(town_center);
                if dist_tc < 650.0 {
                    continue;
                }
                let site = build_site(side, center, yaw);
                let r_start = Vec2::from_array(site.runway_start);
                let r_end = Vec2::from_array(site.runway_end);
                if r_start.x < 120.0
                    || r_start.y < 120.0
                    || r_start.x > size - 120.0
                    || r_start.y > size - 120.0
                    || r_end.x < 120.0
                    || r_end.y < 120.0
                    || r_end.x > size - 120.0
                    || r_end.y > size - 120.0
                {
                    continue;
                }
                let min_sb = river.map(|rv| site_river_min(&site, rv)).unwrap_or(9999.0);
                if min_sb < 112.0 {
                    continue;
                }
                let (hangar_gap, fp_gap) = site_road_clearance(&site, roads);
                if min_road_gap >= 0.0 && (hangar_gap < min_road_gap || fp_gap < min_road_gap * 0.5)
                {
                    continue;
                }

                let (sy, cy) = yaw.sin_cos();
                let ax = Vec2::new(cy, -sy);
                let rw_mid = center + ax * RUNWAY_LOCAL_X;
                let yd_edge = center + ax * YARD_HALF_EXTENTS[0];
                let h_c = sample_height_raw(heights, h_res, size, cx, cz);
                let h_samples = [
                    h_c,
                    sample_height_raw(heights, h_res, size, r_start.x, r_start.y),
                    sample_height_raw(heights, h_res, size, r_end.x, r_end.y),
                    sample_height_raw(heights, h_res, size, rw_mid.x, rw_mid.y),
                    sample_height_raw(heights, h_res, size, yd_edge.x, yd_edge.y),
                ];
                let h_min = h_samples.into_iter().fold(f32::INFINITY, f32::min);
                let h_max = h_samples.into_iter().fold(f32::NEG_INFINITY, f32::max);
                let relief = h_max - h_min;

                let road_d = min_dist_to_roads(center, roads);
                let x_pen = (cx - target_x).abs() * 0.35;
                let road_score = road_d.min(180.0) * 0.45 - (road_d - 420.0).max(0.0) * 0.08;
                let score = min_sb.min(280.0) * 0.25
                    + dist_tc.min(1150.0) * 0.08
                    + road_score
                    + hangar_gap.clamp(-40.0, 80.0) * 0.4
                    - relief * 2.2
                    - x_pen;

                if best_site.as_ref().is_none_or(|(bs, _)| score > *bs) {
                    best_site = Some((score, site));
                }
            }
        }
        if best_site.is_some() {
            break;
        }
    }

    let site = best_site
        .map(|(_, s)| s)
        .unwrap_or_else(|| build_site(side, Vec2::new(target_x, z_margin), yaw));
    let raw_y = sample_height_raw(heights, h_res, size, site.center[0], site.center[1]);
    let target_y = if river.is_some() {
        raw_y.max(WATER_LEVEL + 7.5)
    } else {
        raw_y.max(WATER_LEVEL + 8.0)
    };
    HomebaseZone { site, target_y }
}

/// Smoothly levels the airstrip runway corridor to the base plateau elevation.
fn level_runway_strip(
    heights: &mut [f32],
    h_res: u32,
    size_m: f32,
    start: [f32; 2],
    end: [f32; 2],
    width: f32,
    target_y: f32,
    river: Option<&RiverProfile>,
) {
    let a = Vec2::from_array(start);
    let b = Vec2::from_array(end);
    let ab = b - a;
    let len2 = ab.length_squared().max(1e-6);
    let half_flat = width * 0.5 + 5.0;
    let outer_blend = half_flat + 24.0;
    let spacing = size_m / (h_res - 1) as f32;

    let ix0 = ((a.x.min(b.x) - outer_blend) / spacing).floor().max(0.0) as u32;
    let ix1 = ((a.x.max(b.x) + outer_blend) / spacing)
        .ceil()
        .min((h_res - 1) as f32) as u32;
    let iz0 = ((a.y.min(b.y) - outer_blend) / spacing).floor().max(0.0) as u32;
    let iz1 = ((a.y.max(b.y) + outer_blend) / spacing)
        .ceil()
        .min((h_res - 1) as f32) as u32;

    for iz in iz0..=iz1 {
        let z = iz as f32 * spacing;
        for ix in ix0..=ix1 {
            let x = ix as f32 * spacing;
            let p = Vec2::new(x, z);
            let u = ((p - a).dot(ab) / len2).clamp(0.0, 1.0);
            let dist = p.distance(a + ab * u);
            if dist >= outer_blend {
                continue;
            }
            let river_fade = river
                .map(|rv| smoothstep(42.0, 110.0, rv.query(x, z).0))
                .unwrap_or(1.0);
            let w = (1.0 - smoothstep(half_flat, outer_blend, dist)) * river_fade;
            if w < 1e-4 {
                continue;
            }
            let idx = (iz * h_res + ix) as usize;
            heights[idx] += (target_y - heights[idx]) * w;
        }
    }
}

/// Builds a short asphalt connector road linking the staging yard exit to the nearest
/// safe highway point on the same side of the river without intersecting the base or town.
fn build_connector_road(
    zone: &HomebaseZone,
    highways: &[RoadSegment],
    river: Option<&RiverProfile>,
    town_center: Vec2,
    town_radius: f32,
    buildings: &[Building],
) -> Option<RoadSegment> {
    let exit = zone.local_to_world(YARD_HALF_EXTENTS[0] - 2.0, 0.0);
    let mut best: Option<(f32, Vec<[f32; 2]>)> = None;

    for road in highways {
        let stride = (road.points.len() / 36).max(1);
        for (i, &pt_arr) in road.points.iter().enumerate() {
            if i % stride != 0 && i != road.points.len() - 1 {
                continue;
            }
            let tp = Vec2::from_array(pt_arr);
            if let Some(rv) = river {
                if rv.query(tp.x, tp.y).0 < 66.0 {
                    continue;
                }
            }
            let dist = exit.distance(tp);
            if dist < 12.0 {
                continue;
            }
            let approach_len = (dist * 0.35).clamp(12.0, 40.0);
            let approach = zone.local_to_world(YARD_HALF_EXTENTS[0] + approach_len, 0.0);
            let ctrl = if dist > 55.0 && (tp - exit).dot(zone.axes().0) > 10.0 {
                vec![exit.to_array(), approach.to_array(), tp.to_array()]
            } else {
                vec![exit.to_array(), tp.to_array()]
            };
            let samples = ((dist / 18.0).ceil() as usize).clamp(10, 32);
            let pts = catmull_rom_chain(&ctrl, samples);

            // Verify every point clears river (>= 62 m) and stays clear of runway/hangars.
            let mut valid = true;
            let mut town_pen = 0.0f32;
            for (k, &p_arr) in pts.iter().enumerate() {
                let p = Vec2::from_array(p_arr);
                if let Some(rv) = river {
                    if rv.query(p.x, p.y).0 < 62.0 {
                        valid = false;
                        break;
                    }
                }
                if k > 1 {
                    let (lx, lz) = zone.world_to_local(p.x, p.y);
                    if (lx - RUNWAY_LOCAL_X).abs() <= RUNWAY_WIDTH * 0.5 + 14.0
                        && lz.abs() <= RUNWAY_HALF_LEN + 14.0
                    {
                        valid = false;
                        break;
                    }
                    if (lx - HELIPAD_LOCAL[0]).abs() <= HELIPAD_HALF_EXTENTS[0] + 8.0
                        && (lz - HELIPAD_LOCAL[1]).abs() <= HELIPAD_HALF_EXTENTS[1] + 8.0
                    {
                        valid = false;
                        break;
                    }
                    for &[hx, hz] in &HANGAR_LOCALS {
                        if (lx - hx).abs() <= HANGAR_SIZE[0] * 0.5 + 9.0
                            && (lz - hz).abs() <= HANGAR_SIZE[2] * 0.5 + 9.0
                        {
                            valid = false;
                            break;
                        }
                    }
                    if !valid {
                        break;
                    }
                }
                if p.distance(town_center) < town_radius + 35.0 {
                    town_pen += 120.0;
                }
            }
            if !valid {
                continue;
            }

            let mut bldg_hits = 0usize;
            for b in buildings {
                let bp = Vec2::new(b.pos[0], b.pos[2]);
                let br = (b.size[0] * 0.5).hypot(b.size[2] * 0.5) + 6.5;
                if distance_to_polyline(&pts, bp).0 < br {
                    bldg_hits += 1;
                }
            }
            let score = dist + town_pen + (bldg_hits as f32) * 8000.0;
            if best.as_ref().is_none_or(|(bs, _)| score < *bs) {
                best = Some((score, pts));
            }
        }
    }

    best.map(|(_, points)| RoadSegment {
        points,
        width: 9.0,
        is_asphalt: true,
    })
}

fn snow_dust_roof(roof: [f32; 3], rng: &mut SimRng) -> [f32; 3] {
    let frost = rng.range_f32(0.42, 0.58);
    let snow = [0.74, 0.79, 0.86];
    [
        roof[0] + (snow[0] - roof[0]) * frost,
        roof[1] + (snow[1] - roof[1]) * frost,
        roof[2] + (snow[2] - roof[2]) * frost,
    ]
}

/// Tests if `(x, z)` falls inside an oriented rectangular `PlazaRect`.
#[inline]
fn point_in_plaza(p: &PlazaRect, x: f32, z: f32) -> bool {
    let dx = x - p.center[0];
    let dz = z - p.center[1];
    let c = p.yaw.cos();
    let s = p.yaw.sin();
    let lx = dx * c - dz * s;
    let lz = dx * s + dz * c;
    lx.abs() <= p.half_extents[0] && lz.abs() <= p.half_extents[1]
}

/// Generates a rich, organic Central European 3D battlefield map.
pub fn generate_central_europe(cfg: &MapGenConfig) -> MapData {
    let mut rng = SimRng::new(cfg.seed);
    let size = cfg.size_m.max(1024.0);
    let h_res = cfg.height_res.max(65);
    let s_res = cfg.surface_res.max(128);

    // Biome ecological modifiers (terrain relief & forest coverage).
    let (effective_hilliness, effective_forest) = match cfg.biome {
        Biome::CentralEuropeSummer => (cfg.hilliness, cfg.forest_density),
        Biome::EasternSteppeAutumn => (cfg.hilliness * 0.72, cfg.forest_density * 0.65),
        Biome::AlpineWinter => (cfg.hilliness * 1.25, cfg.forest_density),
    };
    let map_scale = (size / 4096.0).clamp(0.5, 2.0);
    let road_sample_scale = (size / 4096.0).max(1.0);

    // 1. Water/river topology tailored to MapType (always enabled for Delta & Coastal).
    let use_water = cfg.river_enabled
        || matches!(cfg.map_type, MapType::RiverDelta | MapType::CoastalPeninsula);
    let river = use_water.then(|| RiverProfile::generate_for_type(size, cfg.seed, cfg.map_type));

    // 2. Base heightmap scaled by biome hilliness & map topology.
    let mut heights = build_base_heightmap_typed(
        size,
        h_res,
        effective_hilliness,
        cfg.seed,
        river.as_ref(),
        cfg.map_type,
    );

    // 3. Pick a strategic town plateau gracefully elevated above water.
    let town_t = rng.range_f32(0.42, 0.58);
    let town_center = if cfg.map_type == MapType::CoastalPeninsula {
        // Place coastal town on dry northern headland overlooking the central bay.
        let tx = size * rng.range_f32(0.24, 0.36);
        let tz = size * rng.range_f32(0.28, 0.42);
        [tx, tz]
    } else if let Some(rv) = &river {
        let (pt, tan, hw) = rv.sample_at(town_t);
        let normal = Vec2::new(-tan[1], tan[0]);
        let side = if rng.chance(0.5) { 1.0 } else { -1.0 };
        let offset = hw + 305.0 * cfg.town_size.clamp(0.5, 1.4) * road_sample_scale;
        let tc = Vec2::from_array(pt) + normal * (side * offset);
        [
            tc.x.clamp(size * 0.28, size * 0.72),
            tc.y.clamp(size * 0.25, size * 0.75),
        ]
    } else {
        [
            size * rng.range_f32(0.38, 0.62),
            size * rng.range_f32(0.38, 0.62),
        ]
    };

    let raw_town_y = sample_height_raw(&heights, h_res, size, town_center[0], town_center[1]);
    let town_target_y = if river.is_some() {
        raw_town_y.clamp(WATER_LEVEL + 6.5, WATER_LEVEL + 15.0)
    } else {
        raw_town_y.max(WATER_LEVEL + 10.0)
    };
    let town_radius = 290.0 * cfg.town_size.clamp(0.4, 1.8);
    flatten_plateau(
        &mut heights,
        h_res,
        size,
        town_center,
        town_radius * 0.55,
        town_radius * 1.75,
        town_target_y,
        0.58,
        river.as_ref(),
    );

    // 4. Primary asphalt highways, cross-valley Landstraße, secondary roads & farm tracks.
    let mut roads = Vec::new();
    let town_angle = rng.range_f32(-0.35, 0.35);
    let tc = Vec2::from_array(town_center);
    let ew_margin = (300.0 * map_scale).min(size * 0.16);
    let ns_margin = (350.0 * map_scale).min(size * 0.18);
    let ew_samples = (36.0 * road_sample_scale).round() as usize;
    let west_samples = (30.0 * road_sample_scale).round() as usize;
    let dirt_samples = (28.0 * road_sample_scale).round() as usize;

    // Keep CoastalPeninsula EW highway cleanly north of the southern sea & central bay.
    let ew_max_z = if cfg.map_type == MapType::CoastalPeninsula {
        size * 0.44
    } else {
        size - ew_margin
    };
    let ew_ctrl = vec![
        [
            0.0,
            (tc.y + rng.range_f32(-280.0, 280.0) * map_scale).clamp(ew_margin, ew_max_z),
        ],
        [
            tc.x * 0.5,
            (tc.y + rng.range_f32(-190.0, 190.0) * map_scale).clamp(ew_margin, ew_max_z),
        ],
        town_center,
        [
            tc.x + (size - tc.x) * 0.5,
            (tc.y + rng.range_f32(-190.0, 190.0) * map_scale).clamp(ew_margin, ew_max_z),
        ],
        [
            size,
            (tc.y + rng.range_f32(-280.0, 280.0) * map_scale).clamp(ew_margin, ew_max_z),
        ],
    ];
    roads.push(RoadSegment {
        points: catmull_rom_chain(&ew_ctrl, ew_samples),
        width: 11.5,
        is_asphalt: true,
    });

    let ns_ctrl = vec![
        [
            (tc.x + rng.range_f32(-320.0, 320.0) * map_scale).clamp(ns_margin, size - ns_margin),
            0.0,
        ],
        [
            (tc.x + rng.range_f32(-160.0, 160.0) * map_scale).clamp(ns_margin, size - ns_margin),
            tc.y * 0.5,
        ],
        town_center,
        [
            (tc.x + rng.range_f32(-160.0, 160.0) * map_scale).clamp(ns_margin, size - ns_margin),
            tc.y + (size - tc.y) * 0.5,
        ],
        [
            (tc.x + rng.range_f32(-320.0, 320.0) * map_scale).clamp(ns_margin, size - ns_margin),
            size,
        ],
    ];
    roads.push(RoadSegment {
        points: catmull_rom_chain(&ns_ctrl, ew_samples),
        width: 11.0,
        is_asphalt: true,
    });

    let west_x = (size * rng.range_f32(0.18, 0.27))
        .min(tc.x - 420.0 * map_scale)
        .max(320.0 * map_scale);
    let west_ctrl = vec![
        [west_x + rng.range_f32(-120.0, 120.0) * map_scale, 0.0],
        [west_x + rng.range_f32(-140.0, 140.0) * map_scale, size * 0.34],
        [west_x + rng.range_f32(-90.0, 90.0) * map_scale, size * 0.55],
        [west_x + rng.range_f32(80.0, 260.0) * map_scale, size * 0.78],
        [(tc.x - 240.0 * map_scale).max(ns_margin), size],
    ];
    roads.push(RoadSegment {
        points: catmull_rom_chain(&west_ctrl, west_samples),
        width: 9.0,
        is_asphalt: true,
    });

    let east_x = (size * rng.range_f32(0.76, 0.86))
        .max(tc.x + 420.0 * map_scale)
        .min(size - 320.0 * map_scale);
    let dirt_ctrl = vec![
        [east_x, 0.0],
        [east_x - rng.range_f32(100.0, 220.0) * map_scale, size * 0.30],
        [east_x + rng.range_f32(-80.0, 120.0) * map_scale, size * 0.52],
        [east_x - rng.range_f32(60.0, 180.0) * map_scale, size * 0.78],
        [east_x, size],
    ];
    roads.push(RoadSegment {
        points: catmull_rom_chain(&dirt_ctrl, dirt_samples),
        width: 7.0,
        is_asphalt: false,
    });

    // 4b. Pick two opposite-flank military Homebase sites & flatten gentle 160 m plateaus.
    let homebase_zones = [
        select_homebase_site(0, size, tc, &roads, river.as_ref(), &heights, h_res),
        select_homebase_site(1, size, tc, &roads, river.as_ref(), &heights, h_res),
    ];
    for zone in &homebase_zones {
        flatten_plateau(
            &mut heights,
            h_res,
            size,
            zone.site.center,
            110.0,
            160.0,
            zone.target_y,
            0.88,
            river.as_ref(),
        );
        level_runway_strip(
            &mut heights,
            h_res,
            size,
            zone.site.runway_start,
            zone.site.runway_end,
            RUNWAY_WIDTH,
            zone.target_y,
            river.as_ref(),
        );
    }

    // Bridges where asphalt roads cross the river (capped to <= 2 on RiverDelta so bridge layers & amphibians shine!).
    let mut bridges: Vec<Bridge> = Vec::new();
    if let Some(rv) = &river {
        for r in &roads {
            if r.is_asphalt {
                bridges.extend(build_bridges_for_road(r, rv, &heights, h_res, size));
            }
        }
        if cfg.map_type == MapType::RiverDelta && bridges.len() > 2 {
            bridges.truncate(2);
        }
    }

    for r in &roads {
        grade_road_into_heightmap(&mut heights, h_res, size, r, river.as_ref(), &bridges);
    }

    // 5. Generate authentic ORGANIC Central European Kleinstadt (Marktplatz, Ringstraße, Fachwerk, Plattenbau, suburbs, farmsteads).
    let town = generate_organic_european_town(
        town_center,
        cfg.town_size,
        town_angle,
        &roads,
        river.as_ref(),
        &heights,
        h_res,
        size,
        &mut rng,
    );
    let mut buildings = town.buildings;
    let mut plazas = town.plazas;
    let mut props = town.props;
    let mut trees = town.town_trees;
    for st in &town.town_streets {
        grade_road_into_heightmap(&mut heights, h_res, size, st, river.as_ref(), &bridges);
    }
    roads.extend(town.town_streets);

    // Scenic hilltop ruin overlooking the valley.
    let ruin_opt = find_and_place_hilltop_ruin(
        &heights,
        h_res,
        size,
        town_center,
        river.as_ref(),
        &mut rng,
    );
    let mut landmark_ruin = ruin_opt.as_ref().map(|b| [b.pos[0], b.pos[2]]);
    if let Some(ruin) = ruin_opt {
        buildings.push(ruin);
    }

    // 5b. Build Homebase connector roads, clear stray countryside assets from bases, and add base geometry.
    let main_highways = roads[..4].to_vec();
    let mut connector_roads = Vec::with_capacity(2);
    for zone in &homebase_zones {
        if let Some(conn) = build_connector_road(
            zone,
            &main_highways,
            river.as_ref(),
            tc,
            town_radius,
            &buildings,
        ) {
            connector_roads.push(conn);
        }
    }

    // Remove stray rural buildings/props/town trees that overlap homebases or connector roads.
    buildings.retain(|b| {
        let bp = Vec2::new(b.pos[0], b.pos[2]);
        let br = (b.size[0] * 0.5).hypot(b.size[2] * 0.5);
        for zone in &homebase_zones {
            if zone.is_in_clear_zone(bp.x, bp.y, 24.0 + br, 12.0 + br) {
                if landmark_ruin == Some([b.pos[0], b.pos[2]]) {
                    landmark_ruin = None;
                }
                return false;
            }
        }
        for conn in &connector_roads {
            if distance_to_polyline(&conn.points, bp).0 < conn.width * 0.5 + br + 1.0 {
                if landmark_ruin == Some([b.pos[0], b.pos[2]]) {
                    landmark_ruin = None;
                }
                return false;
            }
        }
        true
    });
    props.retain(|p| {
        let pp = Vec2::new(p.pos[0], p.pos[2]);
        !homebase_zones
            .iter()
            .any(|z| z.is_in_clear_zone(pp.x, pp.y, 20.0, 8.0))
            && !connector_roads
                .iter()
                .any(|c| distance_to_polyline(&c.points, pp).0 < c.width * 0.5 + 3.0)
    });
    trees.retain(|t| {
        let tp = Vec2::new(t.pos[0], t.pos[2]);
        !homebase_zones
            .iter()
            .any(|z| z.is_in_clear_zone(tp.x, tp.y, 20.0, 10.0))
            && !connector_roads
                .iter()
                .any(|c| distance_to_polyline(&c.points, tp).0 < c.width * 0.5 + 4.0)
    });

    // Add staging yard, helipad, two hangars, and concrete airstrip runway for both homebases.
    let mut homebases = Vec::with_capacity(2);
    for zone in &homebase_zones {
        plazas.push(PlazaRect {
            center: zone.site.center,
            half_extents: YARD_HALF_EXTENTS,
            yaw: zone.site.yaw,
            surface: PlazaSurface::ConcreteYard,
        });
        plazas.push(PlazaRect {
            center: zone.site.helipad,
            half_extents: HELIPAD_HALF_EXTENTS,
            yaw: zone.site.yaw,
            surface: PlazaSurface::ConcreteYard,
        });
        for &[hx, hz] in &HANGAR_LOCALS {
            let hp = zone.local_to_world(hx, hz);
            let hy = sample_height_raw(&heights, h_res, size, hp.x, hp.y);
            buildings.push(Building {
                pos: [hp.x, hy, hp.y],
                size: HANGAR_SIZE,
                yaw: zone.site.yaw,
                kind: BuildingKind::IndustrialWarehouse,
                wall_color: [0.68, 0.71, 0.67],
                roof_color: [0.27, 0.30, 0.33],
                max_garrison_squads: 3,
            });
        }
        let runway = zone.build_runway_road();
        level_runway_strip(
            &mut heights,
            h_res,
            size,
            zone.site.runway_start,
            zone.site.runway_end,
            RUNWAY_WIDTH,
            zone.target_y,
            river.as_ref(),
        );
        roads.push(runway);
        homebases.push(zone.site.clone());
    }
    for conn in connector_roads {
        grade_road_into_heightmap(&mut heights, h_res, size, &conn, river.as_ref(), &bridges);
        roads.push(conn);
    }

    // Apply Alpine Winter snow-dusted/slate roof colors and seasonal town tree tints.
    if cfg.biome == Biome::AlpineWinter {
        for b in &mut buildings {
            b.roof_color = snow_dust_roof(b.roof_color, &mut rng);
        }
    }
    if cfg.biome != Biome::CentralEuropeSummer {
        for t in &mut trees {
            t.tint = tree_tint(t.kind, cfg.biome, &mut rng);
        }
    }

    // Re-sync exact ground elevation on all buildings, props & town trees after final road grading.
    for b in &mut buildings {
        b.pos[1] = sample_height_raw(&heights, h_res, size, b.pos[0], b.pos[2]);
    }
    for p in &mut props {
        p.pos[1] = sample_height_raw(&heights, h_res, size, p.pos[0], p.pos[2]);
    }
    for t in &mut trees {
        t.pos[1] = sample_height_raw(&heights, h_res, size, t.pos[0], t.pos[2]);
    }

    // 6. Populate high-res surface classification maps (2048×2048 default = 2m texel).
    let s_count = (s_res as usize) * (s_res as usize);
    let s_spacing = size / s_res as f32;
    let h_eps = size / (h_res - 1) as f32;
    let forest_thresh = 0.78 - effective_forest.clamp(0.0, 1.0) * 0.30;

    type SurfaceRow = (Vec<TerrainKind>, Vec<u16>, Vec<u8>, Vec<u8>);
    let rows: Vec<SurfaceRow> = (0..s_res)
        .into_par_iter()
        .map(|iz| {
            let z = (iz as f32 + 0.5) * s_spacing;
            let mut row_kind = Vec::with_capacity(s_res as usize);
            let mut row_field = Vec::with_capacity(s_res as usize);
            let mut row_forest = Vec::with_capacity(s_res as usize);
            let mut row_edge = Vec::with_capacity(s_res as usize);

            for ix in 0..s_res {
                let x = (ix as f32 + 0.5) * s_spacing;
                let h = sample_height_raw(&heights, h_res, size, x, z);

                let hl = sample_height_raw(&heights, h_res, size, x - h_eps, z);
                let hr = sample_height_raw(&heights, h_res, size, x + h_eps, z);
                let hd = sample_height_raw(&heights, h_res, size, x, z - h_eps);
                let hu = sample_height_raw(&heights, h_res, size, x, z + h_eps);
                let normal_y = (2.0 * h_eps)
                    / ((hl - hr) * (hl - hr) + (2.0 * h_eps) * (2.0 * h_eps) + (hd - hu) * (hd - hu))
                        .sqrt();
                let slope_deg = normal_y.clamp(-1.0, 1.0).acos().to_degrees();

                let river_bank_dist = river.as_ref().map(|rv| rv.query(x, z).0).unwrap_or(9999.0);

                // Distinct tactical forest blocks across all 4 quadrants.
                let f_macro = fbm2(x * 0.0020, z * 0.0020, cfg.seed ^ 0xF0FE, 4);
                let f_detail = fbm2(x * 0.0065, z * 0.0065, cfg.seed ^ 0xAB12, 2);
                let f_contrast = ((f_macro - 0.5) * 1.48 + 0.5).clamp(0.0, 1.0);
                let slope_bonus = ((slope_deg - 10.0) / 20.0).clamp(0.0, 0.22);
                let elev_bonus = ((h - (WATER_LEVEL + 48.0)) / 95.0).clamp(0.0, 0.12);
                let forest_score = f_contrast * 0.80 + f_detail * 0.20 + slope_bonus + elev_bonus;

                let dist_town = Vec2::new(x, z).distance(tc);
                let in_town_core = dist_town < town_radius * 0.96;

                let kind;
                let mut field_id = 0u16;
                let mut forest_d = 0u8;
                let mut edge_val = 0u8;

                if river.is_some() && (h < WATER_LEVEL + 1.5 || river_bank_dist < 8.5) {
                    kind = TerrainKind::RiverBed;
                } else if slope_deg > 26.0 {
                    kind = TerrainKind::RockSlope;
                } else if !in_town_core && forest_score > forest_thresh - 0.06 && river_bank_dist > 22.0 {
                    let strength = ((forest_score - (forest_thresh - 0.06)) / 0.26).clamp(0.0, 1.0);
                    forest_d = (strength * 255.0) as u8;
                    if forest_score > forest_thresh {
                        kind = TerrainKind::ForestFloor;
                    } else {
                        kind = TerrainKind::GrassMeadow;
                    }
                } else if !in_town_core && slope_deg < 18.5 && river_bank_dist > 20.0 {
                    let parcel = sample_farmland_parcel(x, z, cfg.seed);
                    let crop_hash = hash2f(parcel.cell_id as i32, 31, cfg.seed ^ 0xBEEF);
                    field_id = parcel.cell_id;
                    if parcel.edge_dist < 6.0 {
                        edge_val = ((1.0 - parcel.edge_dist / 6.0) * 255.0) as u8;
                    }
                    kind = if crop_hash < 0.30 {
                        TerrainKind::GrassMeadow
                    } else if crop_hash < 0.80 {
                        TerrainKind::CropField
                    } else {
                        TerrainKind::PlowedSoil
                    };
                } else {
                    kind = TerrainKind::GrassMeadow;
                }

                row_kind.push(kind);
                row_field.push(field_id);
                row_forest.push(forest_d);
                row_edge.push(edge_val);
            }
            (row_kind, row_field, row_forest, row_edge)
        })
        .collect();

    let mut terrain_kind = Vec::with_capacity(s_count);
    let mut field_id = Vec::with_capacity(s_count);
    let mut forest_density = Vec::with_capacity(s_count);
    let mut field_edge = Vec::with_capacity(s_count);
    for (rk, rf, rfo, re) in rows {
        terrain_kind.extend_from_slice(&rk);
        field_id.extend_from_slice(&rf);
        forest_density.extend_from_slice(&rfo);
        field_edge.extend_from_slice(&re);
    }

    // Rasterize oriented rectangular paved plazas/courtyards/driveways (NO circular puddles!).
    let s_stride = s_res as usize;
    for pl in &plazas {
        let bound_r = pl.half_extents[0].hypot(pl.half_extents[1]) + 2.0;
        let ix0 = ((pl.center[0] - bound_r) / s_spacing).floor().max(0.0) as usize;
        let ix1 = ((pl.center[0] + bound_r) / s_spacing)
            .ceil()
            .min((s_res - 1) as f32) as usize;
        let iz0 = ((pl.center[1] - bound_r) / s_spacing).floor().max(0.0) as usize;
        let iz1 = ((pl.center[1] + bound_r) / s_spacing)
            .ceil()
            .min((s_res - 1) as f32) as usize;
        for iz in iz0..=iz1 {
            let z = (iz as f32 + 0.5) * s_spacing;
            for ix in ix0..=ix1 {
                let x = (ix as f32 + 0.5) * s_spacing;
                if point_in_plaza(pl, x, z) {
                    let idx = iz * s_stride + ix;
                    if terrain_kind[idx] != TerrainKind::RiverBed {
                        terrain_kind[idx] = TerrainKind::UrbanPavement;
                        forest_density[idx] = 0;
                        field_id[idx] = 0;
                        field_edge[idx] = 0;
                    }
                }
            }
        }
    }

    // Fast bbox road stamping for simulation passability/cover & tactical overlay.
    let mut road_mask = vec![0u8; s_count];
    for r in &roads {
        let half = r.width * 0.5;
        let pad = half + 3.2;
        for seg in r.points.windows(2) {
            let a = Vec2::from_array(seg[0]);
            let b = Vec2::from_array(seg[1]);
            let ab = b - a;
            let len2 = ab.length_squared();
            let ix0 = ((a.x.min(b.x) - pad) / s_spacing).floor().max(0.0) as usize;
            let ix1 = ((a.x.max(b.x) + pad) / s_spacing)
                .ceil()
                .min((s_res - 1) as f32) as usize;
            let iz0 = ((a.y.min(b.y) - pad) / s_spacing).floor().max(0.0) as usize;
            let iz1 = ((a.y.max(b.y) + pad) / s_spacing)
                .ceil()
                .min((s_res - 1) as f32) as usize;

            for iz in iz0..=iz1 {
                let z = (iz as f32 + 0.5) * s_spacing;
                for ix in ix0..=ix1 {
                    let x = (ix as f32 + 0.5) * s_spacing;
                    let p = Vec2::new(x, z);
                    let u = if len2 > 1e-6 {
                        ((p - a).dot(ab) / len2).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    let d = p.distance(a + ab * u);
                    if d >= pad {
                        continue;
                    }
                    let cov = (1.0 - (d - half * 0.72) / (half * 0.28 + 3.2)).clamp(0.0, 1.0);
                    let v = if r.is_asphalt {
                        (128.0 + cov * 127.0) as u8
                    } else {
                        (cov * 120.0) as u8
                    };
                    let idx = iz * s_stride + ix;
                    if v > road_mask[idx] {
                        road_mask[idx] = v;
                    }
                    if r.is_asphalt && v >= 128 {
                        forest_density[idx] = 0;
                        field_edge[idx] = 0;
                        terrain_kind[idx] = TerrainKind::AsphaltRoad;
                    } else if !r.is_asphalt && v >= 48 {
                        forest_density[idx] = 0;
                        field_edge[idx] = 0;
                        terrain_kind[idx] = TerrainKind::DirtTrack;
                    }
                }
            }
        }
    }

    // 7. Assemble MapData and scatter layered ecological vegetation (trees, birches, underbrush, grass tufts, river reeds).
    let mut map = MapData {
        seed: cfg.seed,
        size_m: size,
        height_res: h_res,
        heights,
        surface_res: s_res,
        terrain_kind,
        field_id,
        forest_density,
        road_mask,
        field_edge,
        water_level: WATER_LEVEL,
        river_enabled: river.is_some(),
        river_centerline: river.as_ref().map(|r| r.centerline.clone()).unwrap_or_default(),
        river_half_width: river.as_ref().map(|r| r.half_width.clone()).unwrap_or_default(),
        roads,
        bridges,
        buildings,
        trees: Vec::new(),
        props,
        plazas,
        town_center,
        landmark_ruin,
        biome: cfg.biome,
        map_type: cfg.map_type,
        homebases,
    };

    // Rich forest ecology: dense interior canopy + Silver Birch & shrub margins + hedgerows!
    let step_m = 13.5f32;
    let cells = (size / step_m) as usize;
    let mut wild_trees = Vec::with_capacity(32_000);
    for cz in 0..cells {
        for cx in 0..cells {
            let x = (cx as f32 + rng.range_f32(0.08, 0.92)) * step_m;
            let z = (cz as f32 + rng.range_f32(0.08, 0.92)) * step_m;
            if x < 16.0 || z < 16.0 || x > size - 16.0 || z > size - 16.0 {
                continue;
            }
            if homebase_zones
                .iter()
                .any(|z_hb| z_hb.is_in_clear_zone(x, z, 20.0, 10.0))
            {
                continue;
            }
            let idx = map.surface_index(x, z);
            if map.road_mask[idx] > 14 {
                continue;
            }
            let h = map.sample_height(x, z);
            if map.river_enabled && h < map.water_level + 1.6 {
                continue;
            }

            let fd = map.forest_density[idx] as f32 / 255.0;
            if fd > 0.35 {
                // Forest interior: lush overlapping canopy!
                if !rng.chance(0.55 + fd * 0.36) {
                    continue;
                }
                let kind = if cfg.biome == Biome::AlpineWinter {
                    let roll = rng.next_f32();
                    let pine_prob = if h > WATER_LEVEL + 56.0 { 0.78 } else { 0.72 };
                    if roll < pine_prob {
                        TreeKind::Pine
                    } else if roll < pine_prob + 0.12 {
                        TreeKind::Beech
                    } else if roll < pine_prob + 0.20 {
                        TreeKind::Oak
                    } else {
                        TreeKind::Birch
                    }
                } else if h > WATER_LEVEL + 56.0 {
                    if rng.chance(0.68) {
                        TreeKind::Pine
                    } else if rng.chance(0.85) {
                        TreeKind::Beech
                    } else {
                        TreeKind::Oak
                    }
                } else {
                    let roll = rng.next_f32();
                    if roll < 0.38 {
                        TreeKind::Oak
                    } else if roll < 0.72 {
                        TreeKind::Beech
                    } else if roll < 0.92 {
                        TreeKind::Pine
                    } else {
                        TreeKind::Birch
                    }
                };
                let scale = match kind {
                    TreeKind::Pine => rng.range_f32(0.85, 1.48),
                    TreeKind::Oak => rng.range_f32(0.82, 1.38),
                    TreeKind::Beech => rng.range_f32(0.85, 1.35),
                    TreeKind::Birch => rng.range_f32(0.82, 1.24),
                    TreeKind::HedgerowBush => 1.0,
                };
                let tint = tree_tint(kind, cfg.biome, &mut rng);
                wild_trees.push(TreeInstance {
                    pos: [x, h, z],
                    scale,
                    yaw: rng.range_f32(0.0, std::f32::consts::TAU),
                    kind,
                    tint,
                });
                // Scatter occasional forest underbrush shrub under the canopy.
                if rng.chance(0.18) {
                    let sx = x + rng.range_f32(-4.0, 4.0);
                    let sz = z + rng.range_f32(-4.0, 4.0);
                    if !homebase_zones
                        .iter()
                        .any(|z_hb| z_hb.is_in_clear_zone(sx, sz, 20.0, 10.0))
                    {
                        wild_trees.push(TreeInstance {
                            pos: [sx, map.sample_height(sx, sz), sz],
                            scale: rng.range_f32(0.75, 1.25),
                            yaw: rng.range_f32(0.0, std::f32::consts::TAU),
                            kind: TreeKind::HedgerowBush,
                            tint: tree_tint(TreeKind::HedgerowBush, cfg.biome, &mut rng),
                        });
                    }
                }
            } else if fd > 0.08 {
                // Forest margin: pioneer Silver Birch + dense shrubs feathering naturally into meadows!
                if !rng.chance(0.45 + fd * 0.85) {
                    continue;
                }
                let roll = rng.next_f32();
                let kind = if cfg.biome == Biome::AlpineWinter {
                    if roll < 0.30 {
                        TreeKind::HedgerowBush
                    } else if roll < 0.72 {
                        TreeKind::Pine
                    } else if roll < 0.90 {
                        TreeKind::Birch
                    } else {
                        TreeKind::Oak
                    }
                } else if roll < 0.42 {
                    TreeKind::HedgerowBush
                } else if roll < 0.72 {
                    TreeKind::Birch
                } else if roll < 0.88 {
                    TreeKind::Oak
                } else {
                    TreeKind::Pine
                };
                let scale = match kind {
                    TreeKind::HedgerowBush => rng.range_f32(0.78, 1.38),
                    TreeKind::Birch => rng.range_f32(0.72, 1.18),
                    _ => rng.range_f32(0.68, 1.05),
                };
                wild_trees.push(TreeInstance {
                    pos: [x, h, z],
                    scale,
                    yaw: rng.range_f32(0.0, std::f32::consts::TAU),
                    kind,
                    tint: tree_tint(kind, cfg.biome, &mut rng),
                });
            } else if map.field_edge[idx] > 175 && rng.chance(0.62) {
                // Dense authentic European hedgerows & solitary field boundary oaks/birches!
                let roll = rng.next_f32();
                let kind = if cfg.biome == Biome::AlpineWinter {
                    if roll < 0.54 {
                        TreeKind::HedgerowBush
                    } else if roll < 0.80 {
                        TreeKind::Pine
                    } else if roll < 0.92 {
                        TreeKind::Oak
                    } else {
                        TreeKind::Birch
                    }
                } else if roll < 0.68 {
                    TreeKind::HedgerowBush
                } else if roll < 0.88 {
                    TreeKind::Oak
                } else {
                    TreeKind::Birch
                };
                let scale = if kind == TreeKind::HedgerowBush {
                    rng.range_f32(0.85, 1.45)
                } else {
                    rng.range_f32(0.70, 1.10)
                };
                wild_trees.push(TreeInstance {
                    pos: [x, h, z],
                    scale,
                    yaw: rng.range_f32(0.0, std::f32::consts::TAU),
                    kind,
                    tint: tree_tint(kind, cfg.biome, &mut rng),
                });
            }
        }
    }

    // Scenic riverbank trees (Birch/Beech/Shrub) + dense shoreline reeds (`Schilf`)!
    if let Some(rv) = &river {
        for i in 0..rv.centerline.len().saturating_sub(1) {
            let p = Vec2::from_array(rv.centerline[i]);
            let q = Vec2::from_array(rv.centerline[i + 1]);
            let tan = (q - p).normalize_or(Vec2::X);
            let nrm = Vec2::new(-tan.y, tan.x);
            let hw = rv.half_width[i];
            for side in [-1.0f32, 1.0f32] {
                if rng.chance(0.65) {
                    let bank = p + nrm * (side * (hw + rng.range_f32(16.0, 32.0)));
                    if map.in_bounds(bank.x, bank.y)
                        && map.road_mask[map.surface_index(bank.x, bank.y)] < 14
                        && !map.is_on_bridge(bank.x, bank.y)
                        && !homebase_zones
                            .iter()
                            .any(|z_hb| z_hb.is_in_clear_zone(bank.x, bank.y, 20.0, 10.0))
                    {
                        let bh = map.sample_height(bank.x, bank.y);
                        if bh >= map.water_level + 1.2 {
                            let roll = rng.next_f32();
                            let kind = if cfg.biome == Biome::AlpineWinter {
                                if roll < 0.36 {
                                    TreeKind::Pine
                                } else if roll < 0.64 {
                                    TreeKind::Birch
                                } else if roll < 0.84 {
                                    TreeKind::HedgerowBush
                                } else {
                                    TreeKind::Beech
                                }
                            } else if roll < 0.36 {
                                TreeKind::Birch
                            } else if roll < 0.68 {
                                TreeKind::Beech
                            } else {
                                TreeKind::HedgerowBush
                            };
                            wild_trees.push(TreeInstance {
                                pos: [bank.x, bh, bank.y],
                                scale: rng.range_f32(0.75, 1.22),
                                yaw: rng.range_f32(0.0, std::f32::consts::TAU),
                                kind,
                                tint: tree_tint(kind, cfg.biome, &mut rng),
                            });
                        }
                    }
                }
                // Scatter lush riverbank reed clusters right along the wet waterline!
                for _ in 0..10 {
                    let along = rng.range_f32(0.0, 1.0);
                    let rp = p.lerp(q, along)
                        + nrm * (side * (hw + rng.range_f32(-6.0, 10.0)));
                    if !map.in_bounds(rp.x, rp.y) || map.is_on_bridge(rp.x, rp.y) {
                        continue;
                    }
                    let rh = map.sample_height(rp.x, rp.y);
                    if rh >= map.water_level - 0.35 && rh <= map.water_level + 1.65 {
                        let tint = match cfg.biome {
                            Biome::CentralEuropeSummer => [
                                rng.range_f32(0.84, 1.12),
                                rng.range_f32(0.88, 1.10),
                                rng.range_f32(0.80, 1.00),
                            ],
                            Biome::EasternSteppeAutumn => [
                                rng.range_f32(0.96, 1.18),
                                rng.range_f32(0.80, 0.96),
                                rng.range_f32(0.48, 0.66),
                            ],
                            Biome::AlpineWinter => [
                                rng.range_f32(0.86, 1.04),
                                rng.range_f32(0.90, 1.06),
                                rng.range_f32(0.96, 1.12),
                            ],
                        };
                        map.props.push(PropInstance {
                            pos: [rp.x, rh, rp.y],
                            scale: [
                                rng.range_f32(0.85, 1.45),
                                rng.range_f32(0.75, 1.35),
                                rng.range_f32(0.85, 1.45),
                            ],
                            yaw: rng.range_f32(0.0, std::f32::consts::TAU),
                            kind: PropKind::RiverReed,
                            tint,
                        });
                    }
                }
            }
        }
    }

    // Deterministic sub-sample across ENTIRE map if wild trees exceed budget (town trees always kept!).
    // Scales smoothly from 24k on 4×4 km maps up to 32k on 6×6 km maps.
    let tree_budget_t = ((size - 4096.0) / 2048.0).clamp(0.0, 1.0);
    let max_wild_trees = (24_000.0 + tree_budget_t * 8_000.0).round() as usize;
    if wild_trees.len() > max_wild_trees {
        for i in (1..wild_trees.len()).rev() {
            let j = rng.range_usize(i + 1);
            wild_trees.swap(i, j);
        }
        wild_trees.truncate(max_wild_trees);
    }
    trees.extend(wild_trees);
    map.trees = trees;

    // CoastalPeninsula harbor containers near the bay shoreline.
    if cfg.map_type == MapType::CoastalPeninsula {
        if let Some(rv) = &river {
            let mut placed = 0usize;
            for step in 0..80 {
                if placed >= 18 {
                    break;
                }
                let x = size * (0.30 + (step as f32 / 80.0) * 0.40);
                let z = size * (0.34 + rng.range_f32(0.0, 0.24));
                let sb = rv.query(x, z).0;
                if (16.0..=54.0).contains(&sb) {
                    let y = map.sample_height(x, z);
                    if y >= map.water_level + 1.4 {
                        map.props.push(PropInstance {
                            pos: [x, y, z],
                            scale: [1.0, 1.0, 1.0],
                            yaw: rng.range_f32(-0.25, 0.25),
                            kind: PropKind::ShippingContainer,
                            tint: [0.22 + (step % 3) as f32 * 0.16, 0.34, 0.48],
                        });
                        placed += 1;
                    }
                }
            }
        }
    }

    // Scatter lush close-up GrassTuft clusters across meadows, forest edges, roadsides & town parks!
    let grass_count = 14_000usize;
    let mut added_grass = 0usize;
    for _ in 0..(grass_count * 3) {
        if added_grass >= grass_count {
            break;
        }
        let gx = rng.range_f32(30.0, size - 30.0);
        let gz = rng.range_f32(30.0, size - 30.0);
        if homebase_zones
            .iter()
            .any(|z_hb| z_hb.is_in_clear_zone(gx, gz, 14.0, 4.0))
        {
            continue;
        }
        let idx = map.surface_index(gx, gz);
        if map.road_mask[idx] > 28 {
            continue;
        }
        let tk = map.terrain_kind[idx];
        if matches!(tk, TerrainKind::UrbanPavement | TerrainKind::PlowedSoil | TerrainKind::RiverBed | TerrainKind::RockSlope) {
            continue;
        }
        let gh = map.sample_height(gx, gz);
        if map.river_enabled && gh < map.water_level + 1.4 {
            continue;
        }
        // Favor meadows, hedgerows & forest margins over dense crop interiors.
        let keep_prob = if map.forest_density[idx] > 20 || map.field_edge[idx] > 140 {
            0.95
        } else if tk == TerrainKind::GrassMeadow {
            0.85
        } else {
            0.18
        };
        if !rng.chance(keep_prob) {
            continue;
        }
        let tint = match cfg.biome {
            Biome::CentralEuropeSummer => [
                rng.range_f32(0.82, 1.16),
                rng.range_f32(0.86, 1.12),
                rng.range_f32(0.76, 1.00),
            ],
            Biome::EasternSteppeAutumn => [
                rng.range_f32(0.96, 1.22),
                rng.range_f32(0.78, 0.98),
                rng.range_f32(0.44, 0.64),
            ],
            Biome::AlpineWinter => [
                rng.range_f32(0.88, 1.08),
                rng.range_f32(0.94, 1.12),
                rng.range_f32(1.00, 1.18),
            ],
        };
        map.props.push(PropInstance {
            pos: [gx, gh, gz],
            scale: [
                rng.range_f32(0.85, 1.85),
                rng.range_f32(0.70, 1.45),
                rng.range_f32(0.85, 1.85),
            ],
            yaw: rng.range_f32(0.0, std::f32::consts::TAU),
            kind: PropKind::GrassTuft,
            tint,
        });
        added_grass += 1;
    }

    map
}

#[inline]
fn tree_tint(kind: TreeKind, biome: Biome, rng: &mut SimRng) -> [f32; 3] {
    match biome {
        Biome::CentralEuropeSummer => match kind {
            TreeKind::Pine => [
                rng.range_f32(0.80, 1.06),
                rng.range_f32(0.86, 1.08),
                rng.range_f32(0.80, 1.02),
            ],
            TreeKind::Birch => [
                rng.range_f32(0.92, 1.16),
                rng.range_f32(0.94, 1.14),
                rng.range_f32(0.80, 0.98),
            ],
            TreeKind::Oak | TreeKind::Beech => [
                rng.range_f32(0.82, 1.18),
                rng.range_f32(0.88, 1.12),
                rng.range_f32(0.74, 0.96),
            ],
            TreeKind::HedgerowBush => [
                rng.range_f32(0.82, 1.12),
                rng.range_f32(0.88, 1.10),
                rng.range_f32(0.78, 0.96),
            ],
        },
        Biome::EasternSteppeAutumn => match kind {
            TreeKind::Pine => [
                rng.range_f32(0.76, 0.98),
                rng.range_f32(0.80, 1.00),
                rng.range_f32(0.70, 0.88),
            ],
            TreeKind::Birch => [
                rng.range_f32(1.06, 1.28),
                rng.range_f32(0.88, 1.08),
                rng.range_f32(0.36, 0.58),
            ],
            TreeKind::Oak | TreeKind::Beech => {
                if rng.chance(0.55) {
                    // Warm golden amber
                    [
                        rng.range_f32(1.08, 1.28),
                        rng.range_f32(0.72, 0.92),
                        rng.range_f32(0.32, 0.50),
                    ]
                } else {
                    // Deep russet copper
                    [
                        rng.range_f32(0.98, 1.18),
                        rng.range_f32(0.48, 0.68),
                        rng.range_f32(0.28, 0.44),
                    ]
                }
            }
            TreeKind::HedgerowBush => [
                rng.range_f32(0.94, 1.14),
                rng.range_f32(0.72, 0.90),
                rng.range_f32(0.42, 0.60),
            ],
        },
        Biome::AlpineWinter => match kind {
            TreeKind::Pine => [
                rng.range_f32(0.74, 0.94),
                rng.range_f32(0.84, 1.02),
                rng.range_f32(0.86, 1.06),
            ],
            TreeKind::Birch => [
                rng.range_f32(0.96, 1.16),
                rng.range_f32(1.00, 1.18),
                rng.range_f32(1.06, 1.24),
            ],
            TreeKind::Oak | TreeKind::Beech => [
                rng.range_f32(0.90, 1.10),
                rng.range_f32(0.96, 1.14),
                rng.range_f32(1.04, 1.22),
            ],
            TreeKind::HedgerowBush => [
                rng.range_f32(0.88, 1.08),
                rng.range_f32(0.94, 1.12),
                rng.range_f32(1.02, 1.20),
            ],
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn central_europe_invariants_and_determinism() {
        let cfg = MapGenConfig {
            seed: 202601,
            size_m: 2048.0,
            height_res: 257,
            surface_res: 512,
            hilliness: 1.0,
            forest_density: 0.55,
            town_size: 0.9,
            river_enabled: true,
            biome: Biome::CentralEuropeSummer,
            map_type: MapType::RiverValley,
        };
        let a = generate_central_europe(&cfg);
        let b = generate_central_europe(&cfg);

        assert_eq!(a.heights.len(), b.heights.len());
        for (ha, hb) in a.heights.iter().zip(b.heights.iter()) {
            assert_eq!(ha.to_bits(), hb.to_bits());
            assert!(ha.is_finite());
        }

        assert!(!a.buildings.is_empty(), "town must contain buildings");
        assert!(!a.trees.is_empty(), "map must contain trees");
        assert!(!a.roads.is_empty(), "map must contain roads");
        assert!(!a.bridges.is_empty(), "river map must contain bridges");
        assert!(!a.plazas.is_empty(), "organic town must contain plazas");
        assert!(!a.props.is_empty(), "map must contain urban & ecology props");

        for bld in &a.buildings {
            assert!(
                bld.pos[1] >= a.water_level + 1.0,
                "building submerged at y={} (water={})",
                bld.pos[1],
                a.water_level
            );
        }

        for br in &a.bridges {
            assert!(br.deck_y > a.water_level + 2.0);
            let hs = a.sample_height(br.start[0], br.start[1]);
            let he = a.sample_height(br.end[0], br.end[1]);
            assert!(
                (br.deck_y - hs).abs() < 3.5 && (br.deck_y - he).abs() < 3.5,
                "bridge deck {} mismatches bank heights ({}, {})",
                br.deck_y,
                hs,
                he
            );
        }

        let rv = RiverProfile::generate(cfg.size_m, cfg.seed);
        for road in a.roads.iter().skip(4) {
            for pt in &road.points {
                let (sb, _, _, _) = rv.query(pt[0], pt[1]);
                assert!(
                    sb >= 48.0,
                    "town street point {:?} enters river bank corridor (sb={sb})",
                    pt
                );
            }
        }

        let field_cells = a.field_id.iter().filter(|&&f| f > 0).count();
        assert!(field_cells > 1000, "should generate patchwork fields");
        assert_eq!(a.biome, Biome::CentralEuropeSummer);
        assert_eq!(a.homebases.len(), 2);
        let d_hb = Vec2::from_array(a.homebases[0].center)
            .distance(Vec2::from_array(a.homebases[1].center));
        assert!(d_hb > cfg.size_m * 0.55, "homebases too close: {d_hb}");
    }

    #[test]
    fn biomes_6km_scaling_and_homebases_are_deterministic_and_valid() {
        let mut pine_frac_summer = 0.0f32;
        let mut pine_frac_winter = 0.0f32;
        let mut forest_summer = 0usize;
        let mut forest_autumn = 0usize;

        for &biome in Biome::all() {
            let cfg = MapGenConfig {
                seed: 19890427,
                size_m: 6144.0,
                height_res: 257,
                surface_res: 512,
                hilliness: 1.0,
                forest_density: 0.55,
                town_size: 1.0,
                river_enabled: true,
                biome,
                map_type: MapType::RiverValley,
            };
            let a = generate_central_europe(&cfg);
            let b = generate_central_europe(&cfg);

            assert_eq!(a.biome, biome);
            assert_eq!(b.biome, biome);
            assert_eq!(a.size_m, 6144.0);
            assert_eq!(a.heights.len(), b.heights.len());
            for (ha, hb) in a.heights.iter().zip(b.heights.iter()) {
                assert_eq!(ha.to_bits(), hb.to_bits());
                assert!(ha.is_finite());
            }

            assert_eq!(a.homebases.len(), 2, "must generate 2 homebases for {biome:?}");
            assert_eq!(a.homebases[0].side, 0);
            assert_eq!(a.homebases[1].side, 1);
            assert_eq!(a.homebases[0].center, b.homebases[0].center);
            assert_eq!(a.homebases[1].center, b.homebases[1].center);

            let hb_sep = Vec2::from_array(a.homebases[0].center)
                .distance(Vec2::from_array(a.homebases[1].center));
            assert!(
                hb_sep > cfg.size_m * 0.55,
                "{biome:?}: homebases too close ({hb_sep})"
            );

            let rv = RiverProfile::generate(cfg.size_m, cfg.seed);
            let tc = Vec2::from_array(a.town_center);
            for hb in &a.homebases {
                let c = Vec2::from_array(hb.center);
                let rs = Vec2::from_array(hb.runway_start);
                let re = Vec2::from_array(hb.runway_end);
                assert!((rs.distance(re) - 220.0).abs() < 0.25, "runway must be 220 m");
                assert!(c.distance(tc) >= 650.0, "homebase too close to town");
                assert!(rv.query(c.x, c.y).0 >= 110.0, "homebase too close to river");
                assert!(
                    rs.x >= 240.0 && re.x >= 240.0 && rs.x <= cfg.size_m - 240.0 && re.x <= cfg.size_m - 240.0,
                    "runway outside safe X margin: rs={rs:?} re={re:?}"
                );
                assert!(
                    rs.y >= 240.0 && re.y >= 240.0 && rs.y <= cfg.size_m - 240.0 && re.y <= cfg.size_m - 240.0,
                    "runway outside safe Z margin: rs={rs:?} re={re:?}"
                );

                let zone = HomebaseZone {
                    site: hb.clone(),
                    target_y: 0.0,
                };
                for t in &a.trees {
                    assert!(
                        !zone.is_in_clear_zone(t.pos[0], t.pos[2], 18.0, 2.0),
                        "{biome:?}: tree {:?} intrudes into homebase side={}",
                        t.pos,
                        hb.side
                    );
                }
            }

            let pines = a.trees.iter().filter(|t| t.kind == TreeKind::Pine).count();
            let pine_frac = pines as f32 / a.trees.len().max(1) as f32;
            let forest_cells = a.terrain_kind.iter().filter(|&&k| k == TerrainKind::ForestFloor).count();
            match biome {
                Biome::CentralEuropeSummer => {
                    pine_frac_summer = pine_frac;
                    forest_summer = forest_cells;
                }
                Biome::EasternSteppeAutumn => {
                    forest_autumn = forest_cells;
                }
                Biome::AlpineWinter => {
                    pine_frac_winter = pine_frac;
                }
            }
        }

        assert!(
            pine_frac_winter > pine_frac_summer + 0.15,
            "AlpineWinter ({pine_frac_winter:.2}) should be strongly pine-dominated vs summer ({pine_frac_summer:.2})"
        );
        assert!(
            forest_autumn < forest_summer,
            "EasternSteppeAutumn ({forest_autumn}) should be more open than summer ({forest_summer})"
        );
    }

    #[test]
    fn map_types_delta_coastal_and_highland_are_valid() {
        for map_type in [MapType::RiverDelta, MapType::CoastalPeninsula, MapType::HighlandPass] {
            let cfg = MapGenConfig {
                seed: 20261223,
                size_m: 2048.0,
                height_res: 129,
                surface_res: 256,
                map_type,
                ..Default::default()
            };
            let m = generate_central_europe(&cfg);
            assert_eq!(m.map_type, map_type);
            assert!(m.river_enabled, "{map_type:?} must have water enabled");

            let town_h = m.sample_height(m.town_center[0], m.town_center[1]);
            assert!(
                town_h >= m.water_level + 1.0,
                "{map_type:?}: town_center height {town_h:.1} must stay dry above {:.1}",
                m.water_level
            );
            for hb in &m.homebases {
                let hh = m.sample_height(hb.center[0], hb.center[1]);
                assert!(
                    hh >= m.water_level + 1.0,
                    "{map_type:?}: homebase {} height {hh:.1} must stay dry above {:.1}",
                    hb.side,
                    m.water_level
                );
            }

            if map_type == MapType::CoastalPeninsula {
                let total = m.heights.len();
                let wet = m.heights.iter().filter(|&&h| h < m.water_level).count();
                let frac = wet as f32 / total.max(1) as f32;
                assert!(
                    frac >= 0.25,
                    "CoastalPeninsula water coverage {frac:.2} should be >= 0.25"
                );
            }
            if map_type == MapType::RiverDelta {
                assert!(
                    m.bridges.len() <= 2,
                    "RiverDelta should cap auto-bridges <= 2 (got {})",
                    m.bridges.len()
                );
            }
        }
    }
}
