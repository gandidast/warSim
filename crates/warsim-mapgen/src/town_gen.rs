use crate::features::{catmull_rom_chain, distance_to_polyline};
use crate::terrain::{RiverProfile, WATER_LEVEL, sample_height_raw};
use glam::Vec2;
use std::f32::consts::{FRAC_PI_2, PI, TAU};
use warsim_core::{
    Building, BuildingKind, PlazaRect, PlazaSurface, PropInstance, PropKind, RoadSegment, SimRng,
    TreeInstance, TreeKind,
};

pub struct TownGenOutput {
    pub buildings: Vec<Building>,
    pub town_streets: Vec<RoadSegment>,
    pub plazas: Vec<PlazaRect>,
    pub props: Vec<PropInstance>,
    pub town_trees: Vec<TreeInstance>,
}

const WALL_PALETTES: &[[f32; 3]] = &[
    [0.93, 0.89, 0.79], // Warm cream
    [0.89, 0.81, 0.67], // Ochre sandstone
    [0.84, 0.83, 0.80], // Light stone gray
    [0.94, 0.83, 0.70], // Soft apricot plaster
    [0.81, 0.85, 0.77], // Muted sage stucco
    [0.96, 0.94, 0.90], // Whitewashed stucco
    [0.88, 0.78, 0.71], // Warm rose-taupe
    [0.91, 0.83, 0.62], // Pale Bavarian mustard
];

const FACHWERK_WALLS: &[[f32; 3]] = &[
    [0.95, 0.93, 0.88],
    [0.92, 0.89, 0.81],
    [0.96, 0.92, 0.84],
];

const ROOF_PALETTES: &[[f32; 3]] = &[
    [0.63, 0.24, 0.16], // Classic terracotta red
    [0.50, 0.19, 0.13], // Deep clay tile
    [0.69, 0.30, 0.18], // Warm Bavarian tile
    [0.58, 0.26, 0.17], // Russet clay tile
    [0.25, 0.27, 0.31], // Dark slate
    [0.34, 0.28, 0.25], // Weathered brown-slate
];

const PLATTENBAU_WALLS: &[[f32; 3]] = &[
    [0.82, 0.83, 0.84],
    [0.86, 0.83, 0.77],
    [0.77, 0.82, 0.79],
    [0.84, 0.79, 0.76],
];

const INDUSTRIAL_WALLS: &[[f32; 3]] = &[
    [0.76, 0.78, 0.80],
    [0.72, 0.75, 0.76],
    [0.79, 0.76, 0.71],
];

const CONTAINER_TINTS: &[[f32; 3]] = &[
    [0.22, 0.36, 0.52], // Freight blue
    [0.56, 0.22, 0.20], // Oxide red
    [0.23, 0.40, 0.28], // Container green
    [0.54, 0.31, 0.19], // Weathered rust
    [0.64, 0.50, 0.24], // Muted ochre
    [0.38, 0.42, 0.46], // Slate steel
];

/// Oriented 2D box matching `instanced.wgsl` rotation:
/// local `+X` = `(cos(yaw), -sin(yaw))`, local `+Z` = `(sin(yaw), cos(yaw))`.
#[derive(Clone, Copy)]
struct Obb2 {
    center: Vec2,
    half_x: f32,
    half_z: f32,
    yaw: f32,
}

impl Obb2 {
    fn axes(&self) -> (Vec2, Vec2) {
        yaw_basis(self.yaw)
    }

    fn corners(&self) -> [Vec2; 4] {
        let (ax, az) = self.axes();
        let ex = ax * self.half_x;
        let ez = az * self.half_z;
        [
            self.center - ex - ez,
            self.center + ex - ez,
            self.center + ex + ez,
            self.center - ex + ez,
        ]
    }

    fn bounding_radius(&self) -> f32 {
        (self.half_x * self.half_x + self.half_z * self.half_z).sqrt()
    }

    fn overlaps_with_gap(&self, other: &Obb2, gap: f32) -> bool {
        let pad = gap.max(0.0) * 0.5;
        let br = self.bounding_radius() + other.bounding_radius() + gap.max(0.0);
        if self.center.distance_squared(other.center) > br * br {
            return false;
        }
        let (ax0, az0) = self.axes();
        let (ax1, az1) = other.axes();
        let d = other.center - self.center;
        let s_hx = self.half_x + pad;
        let s_hz = self.half_z + pad;
        let o_hx = other.half_x + pad;
        let o_hz = other.half_z + pad;

        for axis in [ax0, az0, ax1, az1] {
            let dist = d.dot(axis).abs();
            let proj_s = s_hx * ax0.dot(axis).abs() + s_hz * az0.dot(axis).abs();
            let proj_o = o_hx * ax1.dot(axis).abs() + o_hz * az1.dot(axis).abs();
            if dist >= proj_s + proj_o {
                return false;
            }
        }
        true
    }

    fn contains_point(&self, p: Vec2, margin: f32) -> bool {
        let (ax, az) = self.axes();
        let d = p - self.center;
        d.dot(ax).abs() <= self.half_x + margin && d.dot(az).abs() <= self.half_z + margin
    }

    fn from_plaza(plaza: &PlazaRect) -> Self {
        Self {
            center: Vec2::from_array(plaza.center),
            half_x: plaza.half_extents[0],
            half_z: plaza.half_extents[1],
            yaw: plaza.yaw,
        }
    }
}

struct RoadBounds {
    min_x: f32,
    max_x: f32,
    min_z: f32,
    max_z: f32,
}

impl RoadBounds {
    fn from_road(road: &RoadSegment) -> Self {
        let mut min_x = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut min_z = f32::INFINITY;
        let mut max_z = f32::NEG_INFINITY;
        for pt in &road.points {
            min_x = min_x.min(pt[0]);
            max_x = max_x.max(pt[0]);
            min_z = min_z.min(pt[1]);
            max_z = max_z.max(pt[1]);
        }
        Self {
            min_x,
            max_x,
            min_z,
            max_z,
        }
    }

    fn could_hit(&self, center: Vec2, radius: f32) -> bool {
        center.x + radius >= self.min_x
            && center.x - radius <= self.max_x
            && center.y + radius >= self.min_z
            && center.y - radius <= self.max_z
    }
}

struct PlacementCtx<'a> {
    river: Option<&'a RiverProfile>,
    heights: &'a [f32],
    height_res: u32,
    size_m: f32,
    all_roads: Vec<RoadSegment>,
    road_bounds: Vec<RoadBounds>,
    obbs: Vec<Obb2>,
    buildings: Vec<Building>,
    plazas: Vec<PlazaRect>,
    props: Vec<PropInstance>,
    trees: Vec<TreeInstance>,
}

impl<'a> PlacementCtx<'a> {
    fn new(
        river: Option<&'a RiverProfile>,
        heights: &'a [f32],
        height_res: u32,
        size_m: f32,
        roads: Vec<RoadSegment>,
    ) -> Self {
        let road_bounds = roads.iter().map(RoadBounds::from_road).collect();
        Self {
            river,
            heights,
            height_res,
            size_m,
            all_roads: roads,
            road_bounds,
            obbs: Vec::new(),
            buildings: Vec::new(),
            plazas: Vec::new(),
            props: Vec::new(),
            trees: Vec::new(),
        }
    }

    #[inline]
    fn ground_y(&self, x: f32, z: f32) -> f32 {
        sample_height_raw(self.heights, self.height_res, self.size_m, x, z)
    }

    #[inline]
    fn river_dist(&self, p: Vec2) -> f32 {
        self.river.map(|rv| rv.query(p.x, p.y).0).unwrap_or(9999.0)
    }

    fn slope_grad(&self, p: Vec2) -> f32 {
        let e = 8.0f32;
        let hx = (self.ground_y(p.x + e, p.y) - self.ground_y(p.x - e, p.y)) / (2.0 * e);
        let hz = (self.ground_y(p.x, p.y + e) - self.ground_y(p.x, p.y - e)) / (2.0 * e);
        (hx * hx + hz * hz).sqrt()
    }

    fn dist_to_any_road(&self, p: Vec2) -> f32 {
        let mut best = f32::INFINITY;
        for (r, rb) in self.all_roads.iter().zip(&self.road_bounds) {
            if rb.could_hit(p, best.min(500.0)) {
                let (d, _) = distance_to_polyline(&r.points, p);
                let edge_d = (d - r.width * 0.5).max(0.0);
                if edge_d < best {
                    best = edge_d;
                }
            }
        }
        best
    }

    fn clear_of_roads_point(&self, p: Vec2, extra_margin: f32) -> bool {
        for (r, rb) in self.all_roads.iter().zip(&self.road_bounds) {
            let need = r.width * 0.5 + extra_margin;
            if !rb.could_hit(p, need) {
                continue;
            }
            let (d, _) = distance_to_polyline(&r.points, p);
            if d < need {
                return false;
            }
        }
        true
    }

    fn clear_of_roads_obb(&self, obb: &Obb2, extra_margin: f32) -> bool {
        let br = obb.bounding_radius();
        let (ax, az) = obb.axes();
        // Sample center, perimeter edges every ~5.5 m, and corners so no road cuts through a long building.
        let nx = ((obb.half_x * 2.0 / 5.5).ceil() as usize).max(1);
        let nz = ((obb.half_z * 2.0 / 5.5).ceil() as usize).max(1);

        for (r, rb) in self.all_roads.iter().zip(&self.road_bounds) {
            let need = r.width * 0.5 + extra_margin;
            if !rb.could_hit(obb.center, br + need) {
                continue;
            }
            let (dc, _) = distance_to_polyline(&r.points, obb.center);
            if dc < need {
                return false;
            }
            // Check 4 edges of the footprint.
            for ix in 0..=nx {
                let u = -1.0 + 2.0 * (ix as f32 / nx as f32);
                let lx = ax * (u * obb.half_x);
                for side in [-1.0f32, 1.0f32] {
                    let p = obb.center + lx + az * (side * obb.half_z);
                    if distance_to_polyline(&r.points, p).0 < need {
                        return false;
                    }
                }
            }
            for iz in 1..nz {
                let v = -1.0 + 2.0 * (iz as f32 / nz as f32);
                let lz = az * (v * obb.half_z);
                for side in [-1.0f32, 1.0f32] {
                    let p = obb.center + ax * (side * obb.half_x) + lz;
                    if distance_to_polyline(&r.points, p).0 < need {
                        return false;
                    }
                }
            }
        }
        true
    }

    fn can_place_obb(
        &self,
        obb: &Obb2,
        building_gap: f32,
        road_margin: f32,
        min_river_bank: f32,
        max_slope: f32,
        skip_plaza_idx: Option<usize>,
    ) -> bool {
        let c = obb.center;
        if c.x < 92.0 || c.y < 92.0 || c.x > self.size_m - 92.0 || c.y > self.size_m - 92.0 {
            return false;
        }
        let min_sb = min_river_bank.max(58.0);
        if self.river_dist(c) < min_sb {
            return false;
        }
        if self.river.is_some() && self.ground_y(c.x, c.y) < WATER_LEVEL + 3.0 {
            return false;
        }
        if self.slope_grad(c) > max_slope {
            return false;
        }
        for corner in obb.corners() {
            if corner.x < 72.0
                || corner.y < 72.0
                || corner.x > self.size_m - 72.0
                || corner.y > self.size_m - 72.0
            {
                return false;
            }
            if self.river_dist(corner) < min_sb {
                return false;
            }
            if self.river.is_some() && self.ground_y(corner.x, corner.y) < WATER_LEVEL + 2.8 {
                return false;
            }
            if self.slope_grad(corner) > max_slope {
                return false;
            }
        }
        if !self.clear_of_roads_obb(obb, road_margin) {
            return false;
        }
        for (idx, plaza) in self.plazas.iter().enumerate() {
            if skip_plaza_idx == Some(idx) {
                continue;
            }
            let p_obb = Obb2::from_plaza(plaza);
            if obb.overlaps_with_gap(&p_obb, 0.8) {
                return false;
            }
        }
        for existing in &self.obbs {
            if obb.overlaps_with_gap(existing, building_gap) {
                return false;
            }
        }
        true
    }

    fn can_place_plaza_patch(
        &self,
        obb: &Obb2,
        road_margin: f32,
        min_river_bank: f32,
        max_slope: f32,
        plaza_gap: f32,
        skip_plaza_idx: Option<usize>,
    ) -> bool {
        let c = obb.center;
        if c.x < 92.0 || c.y < 92.0 || c.x > self.size_m - 92.0 || c.y > self.size_m - 92.0 {
            return false;
        }
        let min_sb = min_river_bank.max(58.0);
        if self.river_dist(c) < min_sb {
            return false;
        }
        if self.river.is_some() && self.ground_y(c.x, c.y) < WATER_LEVEL + 3.0 {
            return false;
        }
        if self.slope_grad(c) > max_slope {
            return false;
        }
        for corner in obb.corners() {
            if corner.x < 72.0
                || corner.y < 72.0
                || corner.x > self.size_m - 72.0
                || corner.y > self.size_m - 72.0
            {
                return false;
            }
            if self.river_dist(corner) < min_sb {
                return false;
            }
            if self.river.is_some() && self.ground_y(corner.x, corner.y) < WATER_LEVEL + 2.8 {
                return false;
            }
        }
        if !self.clear_of_roads_obb(obb, road_margin) {
            return false;
        }
        for (idx, plaza) in self.plazas.iter().enumerate() {
            if skip_plaza_idx == Some(idx) {
                continue;
            }
            let p_obb = Obb2::from_plaza(plaza);
            let gap = if idx == 0 { 1.2 } else { plaza_gap };
            if obb.overlaps_with_gap(&p_obb, gap) {
                return false;
            }
        }
        true
    }

    fn dist_to_other_road(&self, p: Vec2, skip_idx: Option<usize>) -> f32 {
        let mut best = f32::INFINITY;
        for (idx, (r, rb)) in self.all_roads.iter().zip(&self.road_bounds).enumerate() {
            if skip_idx == Some(idx) {
                continue;
            }
            if rb.could_hit(p, best.min(200.0)) {
                let (d, _) = distance_to_polyline(&r.points, p);
                if d < best {
                    best = d;
                }
            }
        }
        best
    }

    fn nearest_road_tangent(&self, p: Vec2) -> Option<(Vec2, Vec2, f32)> {
        let mut best_d = f32::INFINITY;
        let mut best = None;
        for (r, rb) in self.all_roads.iter().zip(&self.road_bounds) {
            if !rb.could_hit(p, best_d.min(220.0)) {
                continue;
            }
            let (d, t) = distance_to_polyline(&r.points, p);
            if d < best_d {
                if let Some((rp, rtan)) = sample_polyline_param(&r.points, t) {
                    best_d = d;
                    best = Some((rp, rtan, d));
                }
            }
        }
        best
    }

    fn push_building(
        &mut self,
        pos: Vec2,
        size: [f32; 3],
        yaw: f32,
        kind: BuildingKind,
        wall_color: [f32; 3],
        roof_color: [f32; 3],
        max_garrison_squads: u8,
    ) {
        let y = self.ground_y(pos.x, pos.y);
        self.obbs.push(Obb2 {
            center: pos,
            half_x: size[0] * 0.5,
            half_z: size[2] * 0.5,
            yaw,
        });
        self.buildings.push(Building {
            pos: [pos.x, y, pos.y],
            size,
            yaw,
            kind,
            wall_color,
            roof_color,
            max_garrison_squads,
        });
    }

    fn can_place_prop(&self, p: Vec2, road_margin: f32, building_margin: f32) -> bool {
        if p.x < 64.0 || p.y < 64.0 || p.x > self.size_m - 64.0 || p.y > self.size_m - 64.0 {
            return false;
        }
        if self.river_dist(p) < 44.0 {
            return false;
        }
        if self.river.is_some() && self.ground_y(p.x, p.y) < WATER_LEVEL + 2.5 {
            return false;
        }
        if !self.clear_of_roads_point(p, road_margin) {
            return false;
        }
        if building_margin >= 0.0 {
            for obb in &self.obbs {
                if obb.contains_point(p, building_margin) {
                    return false;
                }
            }
        }
        true
    }

    fn push_prop(&mut self, p: Vec2, scale: [f32; 3], yaw: f32, kind: PropKind, tint: [f32; 3]) {
        let y = self.ground_y(p.x, p.y);
        self.props.push(PropInstance {
            pos: [p.x, y, p.y],
            scale,
            yaw,
            kind,
            tint,
        });
    }

    fn push_tree(&mut self, p: Vec2, scale: f32, yaw: f32, kind: TreeKind, tint: [f32; 3]) {
        let y = self.ground_y(p.x, p.y);
        self.trees.push(TreeInstance {
            pos: [p.x, y, p.y],
            scale,
            yaw,
            kind,
            tint,
        });
    }

    fn add_street(&mut self, seg: RoadSegment) {
        self.road_bounds.push(RoadBounds::from_road(&seg));
        self.all_roads.push(seg);
    }
}

#[inline]
fn yaw_basis(yaw: f32) -> (Vec2, Vec2) {
    let (sy, cy) = yaw.sin_cos();
    (Vec2::new(cy, -sy), Vec2::new(sy, cy))
}

#[inline]
fn dir_to_yaw(dir: Vec2) -> f32 {
    dir.x.atan2(dir.y)
}

fn polyline_length(pts: &[[f32; 2]]) -> f32 {
    pts.windows(2)
        .map(|w| Vec2::from_array(w[0]).distance(Vec2::from_array(w[1])))
        .sum()
}

/// Ensures consecutive vertices are spaced at most `max_step` meters apart so clipping stays tight.
fn resample_polyline(pts: &[[f32; 2]], max_step: f32) -> Vec<[f32; 2]> {
    if pts.len() < 2 {
        return pts.to_vec();
    }
    let mut out = Vec::with_capacity(pts.len() * 2);
    out.push(pts[0]);
    for w in pts.windows(2) {
        let a = Vec2::from_array(w[0]);
        let b = Vec2::from_array(w[1]);
        let d = a.distance(b);
        if d > max_step {
            let steps = (d / max_step).ceil() as usize;
            for k in 1..steps {
                let t = k as f32 / steps as f32;
                out.push(a.lerp(b, t).to_array());
            }
        }
        out.push(w[1]);
    }
    out
}

/// Samples position and unit forward tangent along a polyline at arc-length `dist`.
fn sample_polyline_at(pts: &[[f32; 2]], dist: f32) -> Option<(Vec2, Vec2)> {
    if pts.len() < 2 {
        return None;
    }
    let mut acc = 0.0f32;
    for w in pts.windows(2) {
        let a = Vec2::from_array(w[0]);
        let b = Vec2::from_array(w[1]);
        let seg_len = a.distance(b);
        if seg_len < 1e-4 {
            continue;
        }
        if acc + seg_len >= dist {
            let u = ((dist - acc) / seg_len).clamp(0.0, 1.0);
            let tan = (b - a) / seg_len;
            return Some((a.lerp(b, u), tan));
        }
        acc += seg_len;
    }
    None
}

fn sample_polyline_param(pts: &[[f32; 2]], t: f32) -> Option<(Vec2, Vec2)> {
    if pts.len() < 2 {
        return None;
    }
    let segs = pts.len() - 1;
    let ft = t.clamp(0.0, 1.0) * segs as f32;
    let idx = (ft.floor() as usize).min(segs - 1);
    let u = (ft - idx as f32).clamp(0.0, 1.0);
    let a = Vec2::from_array(pts[idx]);
    let b = Vec2::from_array(pts[idx + 1]);
    let tan = (b - a).normalize_or(Vec2::X);
    Some((a.lerp(b, u), tan))
}

/// Clips a street polyline so every point stays safely clear of the river (`sb >= min_bank_dist`)
/// and map borders, discarding sub-segments shorter than `min_len`.
fn clip_street_away_from_river_min_len(
    pts: Vec<[f32; 2]>,
    river: Option<&RiverProfile>,
    min_bank_dist: f32,
    size_m: f32,
    min_len: f32,
) -> Vec<Vec<[f32; 2]>> {
    let dense = resample_polyline(&pts, 7.5);
    let margin = 95.0f32;
    let mut result = Vec::new();
    let mut cur: Vec<[f32; 2]> = Vec::new();

    for pt in dense {
        let in_bounds =
            pt[0] >= margin && pt[1] >= margin && pt[0] <= size_m - margin && pt[1] <= size_m - margin;
        let river_ok = river
            .map(|rv| rv.query(pt[0], pt[1]).0 >= min_bank_dist)
            .unwrap_or(true);
        if in_bounds && river_ok {
            cur.push(pt);
        } else if !cur.is_empty() {
            if cur.len() >= 2 && polyline_length(&cur) >= min_len {
                result.push(std::mem::take(&mut cur));
            } else {
                cur.clear();
            }
        }
    }
    if cur.len() >= 2 && polyline_length(&cur) >= min_len {
        result.push(cur);
    }
    result
}

/// Clips a street polyline so every point stays safely clear of the river (`sb >= min_bank_dist`)
/// and map borders, discarding sub-segments shorter than `45 m`.
fn clip_street_away_from_river(
    pts: Vec<[f32; 2]>,
    river: Option<&RiverProfile>,
    min_bank_dist: f32,
    size_m: f32,
) -> Vec<Vec<[f32; 2]>> {
    clip_street_away_from_river_min_len(pts, river, min_bank_dist, size_m, 45.0)
}

fn point_in_polygon(poly: &[[f32; 2]], p: Vec2) -> bool {
    if poly.len() < 3 {
        return false;
    }
    let mut inside = false;
    let mut j = poly.len() - 1;
    for i in 0..poly.len() {
        let a = poly[i];
        let b = poly[j];
        let intersects = ((a[1] > p.y) != (b[1] > p.y))
            && (p.x < (b[0] - a[0]) * (p.y - a[1]) / ((b[1] - a[1]) + 1e-12) + a[0]);
        if intersects {
            inside = !inside;
        }
        j = i;
    }
    inside
}

fn jitter_color(c: [f32; 3], rng: &mut SimRng, amt: f32) -> [f32; 3] {
    [
        (c[0] + rng.range_f32(-amt, amt)).clamp(0.0, 1.0),
        (c[1] + rng.range_f32(-amt, amt)).clamp(0.0, 1.0),
        (c[2] + rng.range_f32(-amt, amt)).clamp(0.0, 1.0),
    ]
}

fn polyline_clears_obb(pts: &[[f32; 2]], obb: &Obb2, margin: f32, skip_start: usize) -> bool {
    for pt in pts.iter().skip(skip_start) {
        if obb.contains_point(Vec2::from_array(*pt), margin) {
            return false;
        }
    }
    true
}

fn pick_courtyard_shade_tree(rng: &mut SimRng) -> (TreeKind, f32, [f32; 3]) {
    if rng.chance(0.5) {
        (
            TreeKind::Beech,
            rng.range_f32(0.50, 0.70),
            [
                rng.range_f32(0.84, 1.08),
                rng.range_f32(0.90, 1.08),
                rng.range_f32(0.75, 0.92),
            ],
        )
    } else {
        (
            TreeKind::Oak,
            rng.range_f32(0.48, 0.68),
            [
                rng.range_f32(0.84, 1.10),
                rng.range_f32(0.88, 1.06),
                rng.range_f32(0.74, 0.92),
            ],
        )
    }
}

/// Builds a C¹-seamless closed Catmull-Rom loop by wrapping control points before calling `catmull_rom_chain`.
fn catmull_rom_closed(ctrl: &[[f32; 2]], samples_per_seg: usize) -> Vec<[f32; 2]> {
    let n = ctrl.len();
    if n < 3 {
        return ctrl.to_vec();
    }
    let mut ext = Vec::with_capacity(n + 3);
    ext.push(ctrl[n - 1]);
    ext.extend_from_slice(ctrl);
    ext.push(ctrl[0]);
    ext.push(ctrl[1]);
    let raw = catmull_rom_chain(&ext, samples_per_seg);
    let start = samples_per_seg;
    let end = (n + 1) * samples_per_seg;
    if end < raw.len() {
        raw[start..=end].to_vec()
    } else {
        raw
    }
}

fn push_point_away_from_river(mut p: Vec2, river: Option<&RiverProfile>, min_sb: f32) -> Vec2 {
    let Some(rv) = river else {
        return p;
    };
    for _ in 0..6 {
        let (sb, _, _, nearest) = rv.query(p.x, p.y);
        if sb >= min_sb {
            break;
        }
        let npt = Vec2::from_array(nearest);
        let away = (p - npt).normalize_or(Vec2::Y);
        p += away * (min_sb - sb + 2.0);
    }
    p
}

fn angle_diff(a: f32, b: f32) -> f32 {
    let mut d = (a - b) % TAU;
    if d > PI {
        d -= TAU;
    } else if d < -PI {
        d += TAU;
    }
    d
}

fn pick_roof(rng: &mut SimRng, warm_only: bool) -> [f32; 3] {
    if warm_only {
        ROOF_PALETTES[rng.range_usize(4)]
    } else {
        ROOF_PALETTES[rng.range_usize(ROOF_PALETTES.len())]
    }
}

fn pick_garden_tree(rng: &mut SimRng) -> (TreeKind, f32, [f32; 3]) {
    if rng.chance(0.45) {
        (
            TreeKind::Birch,
            rng.range_f32(0.68, 0.96),
            [
                rng.range_f32(0.90, 1.08),
                rng.range_f32(0.92, 1.08),
                rng.range_f32(0.80, 0.96),
            ],
        )
    } else {
        (
            TreeKind::Oak,
            rng.range_f32(0.60, 0.88),
            [
                rng.range_f32(0.86, 1.12),
                rng.range_f32(0.90, 1.08),
                rng.range_f32(0.76, 0.94),
            ],
        )
    }
}

/// Generates an authentic, organic Central European *Kleinstadt*:
/// 1. Central cobblestone Marktplatz/Kirchplatz with Church, Rathaus, Fountain, lamps & trees.
/// 2. Curved organic historic *Ringstraße / Uferstraße* following the river promenade cleanly.
/// 3. 4–5 curved Catmull-Rom radial & suburban spur streets radiating outward.
/// 4. Tight wall-to-wall Altstadt rowhouses + courtyard sheds/cobblestones, cohesive U-shaped
///    Plattenbau Wohnsiedlung, Einfamilienhäuser with hedges/walls/drives/sheds, industrial
///    Gewerbegebiet with shipping containers, and rural satellite farmsteads with hay bales.
#[allow(clippy::too_many_arguments)]
pub fn generate_organic_european_town(
    town_center: [f32; 2],
    town_size: f32,
    town_angle: f32,
    main_roads: &[RoadSegment],
    river: Option<&RiverProfile>,
    heights: &[f32],
    height_res: u32,
    size_m: f32,
    rng: &mut SimRng,
) -> TownGenOutput {
    let scale = town_size.clamp(0.4, 1.8);
    let outer_radius = 290.0 * scale;
    let tc = Vec2::from_array(town_center);
    let fwd = Vec2::new(town_angle.cos(), town_angle.sin());

    let mut ctx = PlacementCtx::new(river, heights, height_res, size_m, main_roads.to_vec());
    let mut town_streets: Vec<RoadSegment> = Vec::new();

    // -------------------------------------------------------------------------
    // 1. Central Marktplatz / Kirchplatz (kept >= 68 m from river bank!)
    // -------------------------------------------------------------------------
    let plaza_scale = scale.clamp(0.75, 1.18);
    let markt_hx = 28.0 * plaza_scale;
    let markt_hz = 22.0 * plaza_scale;
    let markt_yaw = town_angle + rng.range_f32(-0.18, 0.18);
    let (m_ax, m_az) = yaw_basis(markt_yaw);
    let plaza_diag = (markt_hx * markt_hx + markt_hz * markt_hz).sqrt();

    // Pick a Marktplatz spot right near town_center that avoids main road intersections cutting the square.
    let mut best_mc = push_point_away_from_river(tc, river, 68.0 + plaza_diag);
    let mut best_score = f32::NEG_INFINITY;
    for r_off in [34.0f32, 46.0, 58.0, 72.0] {
        for i in 0..12 {
            let ang = town_angle + (i as f32 / 12.0) * TAU + 0.25;
            let cand = tc + Vec2::new(ang.cos(), ang.sin()) * r_off;
            if cand.x < 130.0
                || cand.y < 130.0
                || cand.x > size_m - 130.0
                || cand.y > size_m - 130.0
            {
                continue;
            }
            let sb = ctx.river_dist(cand);
            if river.is_some() && sb < 68.0 + plaza_diag {
                continue;
            }
            if river.is_some() && ctx.ground_y(cand.x, cand.y) < WATER_LEVEL + 3.5 {
                continue;
            }
            let road_d = ctx.dist_to_any_road(cand).min(60.0);
            let slope_pen = ctx.slope_grad(cand) * 140.0;
            let river_bonus = sb.min(260.0) * 0.08;
            let score = road_d * 1.4 + river_bonus - r_off * 0.38 - slope_pen;
            if score > best_score {
                best_score = score;
                best_mc = cand;
            }
        }
    }
    let markt_center = push_point_away_from_river(best_mc, river, 68.0 + plaza_diag);
    let markt_plaza = PlazaRect {
        center: markt_center.to_array(),
        half_extents: [markt_hx, markt_hz],
        yaw: markt_yaw,
        surface: PlazaSurface::Cobblestone,
    };
    let markt_obb = Obb2::from_plaza(&markt_plaza);
    ctx.plazas.push(markt_plaza);

    // -------------------------------------------------------------------------
    // 2. Curved Historic Ring Road (Ringstraße / Uferstraße)
    // -------------------------------------------------------------------------
    let ring_center = tc.lerp(markt_center, 0.48);
    let base_ring_r = rng.range_f32(125.0, 165.0) * scale;
    let amp2 = rng.range_f32(0.04, 0.09);
    let amp3 = rng.range_f32(0.05, 0.11);
    let amp5 = rng.range_f32(0.025, 0.055);
    let phase2 = rng.range_f32(0.0, TAU);
    let phase3 = rng.range_f32(0.0, TAU);
    let phase5 = rng.range_f32(0.0, TAU);

    let ring_ctrl_n = 20usize;
    let mut ring_ctrl: Vec<[f32; 2]> = Vec::with_capacity(ring_ctrl_n);
    for i in 0..ring_ctrl_n {
        let theta = (i as f32 / ring_ctrl_n as f32) * TAU;
        let dir = Vec2::new(theta.cos(), theta.sin());
        let wave = 1.0
            + amp2 * (2.0 * theta + phase2).sin()
            + amp3 * (3.0 * theta + phase3).sin()
            + amp5 * (5.0 * theta + phase5).cos();
        let mut r = base_ring_r * wave;
        let mut p = ring_center + dir * r;

        // Ensure Ringstraße cleanly clears the central Marktplatz cobblestone.
        if markt_obb.contains_point(p, 16.0) {
            for _ in 0..10 {
                r += 8.0;
                p = ring_center + dir * r;
                if !markt_obb.contains_point(p, 16.0) {
                    break;
                }
            }
        }

        // Smooth promenade shaping on the river side (Uferstraße!).
        if let Some(rv) = river {
            if rv.query(p.x, p.y).0 < 72.0 {
                let mut cur_r = r;
                while cur_r > (plaza_diag + 24.0).max(58.0) {
                    let cand = ring_center + dir * cur_r;
                    if rv.query(cand.x, cand.y).0 >= 70.0 {
                        p = cand;
                        break;
                    }
                    cur_r -= 4.0;
                }
                p = push_point_away_from_river(p, river, 68.0);
            }
        }

        p.x = p.x.clamp(108.0, size_m - 108.0);
        p.y = p.y.clamp(108.0, size_m - 108.0);
        ring_ctrl.push(p.to_array());
    }

    // Two gentle Laplacian smoothing passes give a flowing medieval loop / riverfront promenade.
    let mut ring_smooth = ring_ctrl.clone();
    for _ in 0..2 {
        for i in 0..ring_ctrl_n {
            let prev = Vec2::from_array(ring_ctrl[(i + ring_ctrl_n - 1) % ring_ctrl_n]);
            let cur = Vec2::from_array(ring_ctrl[i]);
            let next = Vec2::from_array(ring_ctrl[(i + 1) % ring_ctrl_n]);
            let mut sp = prev * 0.22 + cur * 0.56 + next * 0.22;
            sp = push_point_away_from_river(sp, river, 66.0);
            sp.x = sp.x.clamp(108.0, size_m - 108.0);
            sp.y = sp.y.clamp(108.0, size_m - 108.0);
            ring_smooth[i] = sp.to_array();
        }
        ring_ctrl.copy_from_slice(&ring_smooth);
    }

    let ring_loop = catmull_rom_closed(&ring_ctrl, 8);
    let mut ring_street_indices: Vec<usize> = Vec::new();
    let mut ring_all_road_indices: Vec<usize> = Vec::new();
    let ring_width = rng.range_f32(8.0, 8.8);
    for seg in clip_street_away_from_river(ring_loop.clone(), river, 60.0, size_m) {
        let road = RoadSegment {
            points: seg,
            width: ring_width,
            is_asphalt: true,
        };
        let idx = town_streets.len();
        ring_all_road_indices.push(ctx.all_roads.len());
        ctx.add_street(road.clone());
        town_streets.push(road);
        ring_street_indices.push(idx);
    }

    // -------------------------------------------------------------------------
    // 3. 4–5 Curved Organic Radial & Suburban Spur Streets (+ 1–2 Altstadt lanes)
    // -------------------------------------------------------------------------
    let radial_target = if scale < 0.65 { 4 } else { 5 };
    let base_rad_ang = town_angle + rng.range_f32(0.32, 0.72);
    let mut radial_angles: Vec<f32> = Vec::new();
    let mut radial_street_indices: Vec<usize> = Vec::new();

    for i in 0..radial_target {
        let mut ang = base_rad_ang + (i as f32 / radial_target as f32) * TAU
            + rng.range_f32(-0.22, 0.22);

        // Nudge slightly away from exact main-road overlap so radials fan into outer quarters.
        for _ in 0..4 {
            let dir = Vec2::new(ang.cos(), ang.sin());
            let probe = ring_center + dir * (base_ring_r + 75.0);
            if ctx.dist_to_any_road(probe) < 18.0 && radial_angles.len() < radial_target {
                ang += 0.24;
            }
        }
        // Skip/nudge directions plunging straight into the river immediately outside the Ringstraße.
        let mut chosen_dir = Vec2::new(ang.cos(), ang.sin());
        let mut start_pt = None;
        for nudge in [0.0f32, 0.22, -0.22, 0.42, -0.42] {
            let a = ang + nudge;
            let d = Vec2::new(a.cos(), a.sin());
            let mid_probe = ring_center + d * (base_ring_r + 85.0);
            if river.is_some() && ctx.river_dist(mid_probe) < 78.0 {
                continue;
            }
            if let Some(sp) = nearest_point_on_streets(&town_streets, &ring_street_indices, ring_center + d * base_ring_r) {
                ang = a;
                chosen_dir = d;
                start_pt = Some(sp);
                break;
            }
        }
        let Some(p0) = start_pt else {
            continue;
        };
        radial_angles.push(ang);

        let radial_len = rng.range_f32(135.0, 215.0) * scale;
        let curve_sign = if rng.chance(0.5) { 1.0 } else { -1.0 };
        let curve_rate = rng.range_f32(0.08, 0.20) * curve_sign;
        let mut ctrl = vec![p0.to_array()];
        let mut cur = p0;
        let mut heading = chosen_dir.y.atan2(chosen_dir.x);
        let seg_step = radial_len / 4.0;

        for step in 0..4 {
            heading += curve_rate * (0.65 + 0.35 * step as f32);
            let step_dir = Vec2::new(heading.cos(), heading.sin());
            let mut next = cur + step_dir * seg_step;

            // Gently bend away from steeper slopes so roads hug terrain contours.
            let lat = Vec2::new(-step_dir.y, step_dir.x);
            let g0 = ctx.slope_grad(next);
            if g0 > 0.14 {
                let gl = ctx.slope_grad(next + lat * 18.0);
                let gr = ctx.slope_grad(next - lat * 18.0);
                if gl < gr && gl < g0 {
                    next += lat * 16.0;
                    heading = (next - cur).y.atan2((next - cur).x);
                } else if gr < g0 {
                    next -= lat * 16.0;
                    heading = (next - cur).y.atan2((next - cur).x);
                }
            }

            // Curve naturally parallel to the river instead of plunging straight toward it.
            if let Some(rv) = river {
                let (sb, _, _, npt) = rv.query(next.x, next.y);
                if sb < 86.0 {
                    let away = (next - Vec2::from_array(npt)).normalize_or(lat);
                    next += away * (86.0 - sb);
                    heading = (next - cur).y.atan2((next - cur).x);
                }
            }
            next.x = next.x.clamp(108.0, size_m - 108.0);
            next.y = next.y.clamp(108.0, size_m - 108.0);
            ctrl.push(next.to_array());
            cur = next;
        }

        let curve = catmull_rom_chain(&ctrl, 10);
        let r_width = rng.range_f32(6.9, 7.6);
        for seg in clip_street_away_from_river(curve, river, 60.0, size_m) {
            let road = RoadSegment {
                points: seg,
                width: r_width,
                is_asphalt: true,
            };
            let idx = town_streets.len();
            ctx.add_street(road.clone());
            town_streets.push(road);
            radial_street_indices.push(idx);
        }
    }

    // Add 1–2 short curved suburban spur loops connecting outer quarters.
    let mut spur_street_indices: Vec<usize> = Vec::new();
    let spur_target = if radial_street_indices.len() >= 3 { 2 } else { 1 };
    let mut spurs_added = 0usize;
    for &rad_idx in &radial_street_indices {
        if spurs_added >= spur_target {
            break;
        }
        let r_pts = town_streets[rad_idx].points.clone();
        let r_len = polyline_length(&r_pts);
        if r_len < 95.0 {
            continue;
        }
        let Some((mid_pt, tan)) = sample_polyline_at(&r_pts, r_len * rng.range_f32(0.42, 0.58)) else {
            continue;
        };
        let side = if rng.chance(0.5) { 1.0 } else { -1.0 };
        let lat = Vec2::new(-tan.y, tan.x) * side;
        let spur_len = rng.range_f32(72.0, 105.0) * scale.clamp(0.75, 1.25);
        let c1 = mid_pt + lat * (spur_len * 0.36) + tan * (spur_len * 0.14);
        let c2 = mid_pt + lat * (spur_len * 0.72) + tan * (spur_len * 0.34);
        let c3 = mid_pt + lat * (spur_len * 0.96) + tan * (spur_len * 0.18);
        if river.is_some() && ctx.river_dist(c2) < 74.0 {
            continue;
        }
        let spur_pts = catmull_rom_chain(
            &[mid_pt.to_array(), c1.to_array(), c2.to_array(), c3.to_array()],
            9,
        );
        let clipped = clip_street_away_from_river(spur_pts, river, 60.0, size_m);
        if let Some(seg) = clipped.into_iter().next() {
            let road = RoadSegment {
                points: seg,
                width: 6.4,
                is_asphalt: true,
            };
            let idx = town_streets.len();
            ctx.add_street(road.clone());
            town_streets.push(road);
            spur_street_indices.push(idx);
            spurs_added += 1;
        }
    }

    // -------------------------------------------------------------------------
    // 4A. Landmark Anchors on Marktplatz: Fountain, Church, Rathaus
    // -------------------------------------------------------------------------
    // Central Fountain (scale [1.0, 1.0, 1.0]).
    let fountain_pos = [
        markt_center,
        markt_center + m_ax * 3.5,
        markt_center - m_ax * 3.5,
        markt_center + m_az * 3.5,
        markt_center - m_az * 3.5,
    ]
    .into_iter()
    .find(|&p| ctx.can_place_prop(p, 2.2, 2.0))
    .unwrap_or(markt_center);
    if ctx.river_dist(fountain_pos) >= 44.0 {
        ctx.push_prop(
            fountain_pos,
            [1.0, 1.0, 1.0],
            markt_yaw,
            PropKind::Fountain,
            [0.86, 0.85, 0.80],
        );
    }

    // Place Church on one prominent edge of the Marktplatz.
    let church_size = [18.0, rng.range_f32(36.0, 41.0), 30.0];
    let church_candidates: [(Vec2, f32, usize); 4] = [
        (markt_center - m_az * (markt_hz + 1.8 + church_size[2] * 0.5), markt_yaw, 0),
        (markt_center - m_ax * (markt_hx + 1.8 + church_size[2] * 0.5), markt_yaw + FRAC_PI_2, 1),
        (markt_center + m_ax * (markt_hx + 1.8 + church_size[2] * 0.5), markt_yaw - FRAC_PI_2, 2),
        (markt_center + m_az * (markt_hz + 1.8 + church_size[2] * 0.5), markt_yaw + PI, 3),
    ];
    let mut church_side = None;
    let mut church_obb: Option<Obb2> = None;
    for (cpos, cyaw, sid) in church_candidates {
        let obb = Obb2 {
            center: cpos,
            half_x: church_size[0] * 0.5,
            half_z: church_size[2] * 0.5,
            yaw: cyaw,
        };
        if ctx.can_place_obb(&obb, 2.5, 2.2, 58.0, 0.22, None) {
            ctx.push_building(
                cpos,
                church_size,
                cyaw,
                BuildingKind::Church,
                [0.89, 0.85, 0.77],
                [0.24, 0.27, 0.30],
                3,
            );
            church_side = Some(sid);
            church_obb = Some(obb);
            break;
        }
    }
    // Fallback near Marktplatz if all 4 cardinal slots were grazed by main roads.
    if church_side.is_none() {
        for k in 0..12 {
            let a = markt_yaw + (k as f32 / 12.0) * TAU;
            let cpos = markt_center + Vec2::new(a.cos(), a.sin()) * (plaza_diag + 22.0);
            let cyaw = dir_to_yaw(Vec2::new(a.cos(), a.sin()));
            let obb = Obb2 {
                center: cpos,
                half_x: church_size[0] * 0.5,
                half_z: church_size[2] * 0.5,
                yaw: cyaw,
            };
            if ctx.can_place_obb(&obb, 2.5, 2.2, 58.0, 0.22, None) {
                ctx.push_building(
                    cpos,
                    church_size,
                    cyaw,
                    BuildingKind::Church,
                    [0.89, 0.85, 0.77],
                    [0.24, 0.27, 0.30],
                    3,
                );
                church_obb = Some(obb);
                break;
            }
        }
    }

    // Place Rathaus facing the Marktplatz (preferring opposite the Church!).
    let rathaus_size = [
        rng.range_f32(13.5, 15.0),
        rng.range_f32(16.5, 19.0),
        rng.range_f32(23.5, 26.5),
    ];
    let preferred_rathaus_order: [usize; 4] = match church_side {
        Some(0) => [3, 1, 2, 0],
        Some(1) => [2, 3, 0, 1],
        Some(2) => [1, 3, 0, 2],
        _ => [0, 2, 1, 3],
    };
    let rathaus_slots: [(Vec2, f32); 4] = [
        (markt_center - m_az * (markt_hz + 1.8 + rathaus_size[0] * 0.5), markt_yaw + FRAC_PI_2),
        (markt_center - m_ax * (markt_hx + 1.8 + rathaus_size[0] * 0.5), markt_yaw),
        (markt_center + m_ax * (markt_hx + 1.8 + rathaus_size[0] * 0.5), markt_yaw + PI),
        (markt_center + m_az * (markt_hz + 1.8 + rathaus_size[0] * 0.5), markt_yaw - FRAC_PI_2),
    ];
    let mut rathaus_side = None;
    let mut rathaus_obb: Option<Obb2> = None;
    for sid in preferred_rathaus_order {
        if church_side == Some(sid) {
            continue;
        }
        let (rpos, ryaw) = rathaus_slots[sid];
        let obb = Obb2 {
            center: rpos,
            half_x: rathaus_size[0] * 0.5,
            half_z: rathaus_size[2] * 0.5,
            yaw: ryaw,
        };
        if ctx.can_place_obb(&obb, 2.0, 2.0, 58.0, 0.22, None) {
            ctx.push_building(
                rpos,
                rathaus_size,
                ryaw,
                BuildingKind::Rathaus,
                [0.92, 0.85, 0.72],
                [0.54, 0.21, 0.14],
                3,
            );
            rathaus_side = Some(sid);
            rathaus_obb = Some(obb);
            break;
        }
    }
    if rathaus_side.is_none() {
        for k in 0..12 {
            let a = markt_yaw + 0.5 + (k as f32 / 12.0) * TAU;
            let rpos = markt_center + Vec2::new(a.cos(), a.sin()) * (plaza_diag + 18.0);
            let ryaw = dir_to_yaw(Vec2::new(-a.sin(), a.cos()));
            let obb = Obb2 {
                center: rpos,
                half_x: rathaus_size[0] * 0.5,
                half_z: rathaus_size[2] * 0.5,
                yaw: ryaw,
            };
            if ctx.can_place_obb(&obb, 2.0, 2.0, 58.0, 0.22, None) {
                ctx.push_building(
                    rpos,
                    rathaus_size,
                    ryaw,
                    BuildingKind::Rathaus,
                    [0.92, 0.85, 0.72],
                    [0.54, 0.21, 0.14],
                    3,
                );
                rathaus_obb = Some(obb);
                break;
            }
        }
    }

    // -------------------------------------------------------------------------
    // 3B. Dense Inner Altstadt Gassen Network (4–5 curved narrow lanes, 5.5–6.4 m)
    // -------------------------------------------------------------------------
    let mut lane_street_indices: Vec<usize> = Vec::new();
    let mut lane_all_road_indices: Vec<usize> = Vec::new();
    let mut radial_ring_endpoints: Vec<Vec2> = Vec::new();

    let clears_landmarks = |pts: &[[f32; 2]], markt_m: f32, skip_start: usize| -> bool {
        if !polyline_clears_obb(pts, &markt_obb, markt_m, skip_start) {
            return false;
        }
        if let Some(co) = &church_obb {
            if !polyline_clears_obb(pts, co, 3.2, 0) {
                return false;
            }
        }
        if let Some(ro) = &rathaus_obb {
            if !polyline_clears_obb(pts, ro, 2.8, 0) {
                return false;
            }
        }
        true
    };

    // 1) Collect corner-radiating Gasse candidates from all 4 Marktplatz corners,
    //    ordered by distance to the Ringstraße descending (deepest interior pockets first).
    let mut corner_candidates: Vec<(Vec2, Vec2, Vec2, f32, f32)> = Vec::new();
    for (sx, sz) in [(1.0f32, 1.0f32), (-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0)] {
        let mut edge_pt =
            markt_center + m_ax * (sx * (markt_hx + 2.0)) + m_az * (sz * (markt_hz + 2.0));
        // Gently nudge outward if a corner kisses the Church/Rathaus footprint.
        for _ in 0..5 {
            let near_c = church_obb
                .as_ref()
                .is_some_and(|o| o.contains_point(edge_pt, 3.4));
            let near_r = rathaus_obb
                .as_ref()
                .is_some_and(|o| o.contains_point(edge_pt, 3.0));
            if !near_c && !near_r {
                break;
            }
            edge_pt += (m_ax * sx + m_az * sz).normalize_or(m_ax) * 2.5;
        }
        let dir = (m_ax * sx * rng.range_f32(0.58, 0.80) + m_az * sz * rng.range_f32(0.58, 0.80))
            .normalize_or(m_ax);
        if let Some(ring_pt) = nearest_point_on_streets(
            &town_streets,
            &ring_street_indices,
            edge_pt + dir * (base_ring_r * 1.15),
        ) {
            let dist = edge_pt.distance(ring_pt);
            if (38.0..=270.0).contains(&dist) {
                corner_candidates.push((edge_pt, ring_pt, dir, sx, dist));
            }
        }
    }
    corner_candidates.sort_by(|a, b| b.4.total_cmp(&a.4));

    let try_add_corner_lane = |edge_pt: Vec2,
                               ring_pt: Vec2,
                               dir: Vec2,
                               sx: f32,
                               ctx: &mut PlacementCtx<'_>,
                               town_streets: &mut Vec<RoadSegment>,
                               lane_street_indices: &mut Vec<usize>,
                               lane_all_road_indices: &mut Vec<usize>,
                               radial_ring_endpoints: &mut Vec<Vec2>,
                               rng: &mut SimRng|
     -> bool {
        if radial_ring_endpoints.iter().any(|p| p.distance(ring_pt) < 24.0) {
            return false;
        }
        let dist = edge_pt.distance(ring_pt);
        let bow = rng.range_f32(6.5, 14.5) * (dist / 120.0).clamp(0.7, 1.3);
        for sign in [sx, -sx] {
            let perp = Vec2::new(-dir.y, dir.x) * sign;
            let c1 = edge_pt.lerp(ring_pt, 0.34) + perp * (bow * rng.range_f32(0.65, 1.05));
            let c2 = edge_pt.lerp(ring_pt, 0.68) + perp * (bow * rng.range_f32(-0.45, 0.75));
            let raw = catmull_rom_chain(
                &[edge_pt.to_array(), c1.to_array(), c2.to_array(), ring_pt.to_array()],
                9,
            );
            let Some(seg) = clip_street_away_from_river_min_len(raw, river, 60.0, size_m, 34.0)
                .into_iter()
                .next()
            else {
                continue;
            };
            if !clears_landmarks(&seg, 0.6, 2) {
                continue;
            }
            // Reject lanes that hug parallel right along a main road shoulder.
            let mid_len = seg.len().saturating_sub(4).max(1);
            let near_main = seg
                .iter()
                .skip(2)
                .take(mid_len)
                .filter(|pt| {
                    let v = Vec2::from_array(**pt);
                    main_roads
                        .iter()
                        .any(|mr| distance_to_polyline(&mr.points, v).0 < mr.width * 0.5 + 5.2)
                })
                .count();
            if (near_main as f32 / mid_len as f32) > 0.45 {
                continue;
            }
            // Reject lanes closely paralleling an already placed corner Gasse in the interior.
            let near_lane = seg
                .iter()
                .skip(3)
                .take(seg.len().saturating_sub(6))
                .filter(|pt| {
                    let v = Vec2::from_array(**pt);
                    lane_street_indices
                        .iter()
                        .any(|&li| distance_to_polyline(&town_streets[li].points, v).0 < 12.0)
                })
                .count();
            if seg.len() > 8 && (near_lane as f32 / (seg.len() - 6) as f32) > 0.42 {
                continue;
            }

            let road = RoadSegment {
                points: seg,
                width: rng.range_f32(5.55, 6.35),
                is_asphalt: true,
            };
            let idx = town_streets.len();
            lane_all_road_indices.push(ctx.all_roads.len());
            ctx.add_street(road.clone());
            town_streets.push(road);
            lane_street_indices.push(idx);
            radial_ring_endpoints.push(ring_pt);
            return true;
        }
        false
    };

    // Place up to 3 longest corner radial Gassen first, reserving 2 slots for curved cross-links.
    let mut deferred_corners = Vec::new();
    for cand in corner_candidates {
        if lane_street_indices.len() < 3 {
            try_add_corner_lane(
                cand.0,
                cand.1,
                cand.2,
                cand.3,
                &mut ctx,
                &mut town_streets,
                &mut lane_street_indices,
                &mut lane_all_road_indices,
                &mut radial_ring_endpoints,
                rng,
            );
        } else {
            deferred_corners.push(cand);
        }
    }

    // 2) Add 2 curved interior cross-link Gassen (Quergassen / Hintergassen) slicing through
    //    the widest open quadrants inside the Ringstraße, snapped cleanly onto existing streets.
    let mut cross_midpoints: Vec<Vec2> = Vec::new();
    let mut cross_added = 0usize;
    let sector_count = 16usize;
    let base_arc_phase = rng.range_f32(0.0, TAU);
    let mut cross_arc_candidates: Vec<(f32, f32, f32, f32)> = Vec::new();
    for &r_frac in &[0.58f32, 0.70, 0.46] {
        for i in 0..sector_count {
            let a_mid = base_arc_phase + (i as f32 / sector_count as f32) * TAU + r_frac * 0.7;
            let span = rng.range_f32(0.85, 1.32);
            let mid_pt = ring_center + Vec2::new(a_mid.cos(), a_mid.sin()) * (base_ring_r * r_frac);
            let score = mid_pt.distance(markt_center)
                + church_obb
                    .as_ref()
                    .map(|o| mid_pt.distance(o.center).min(95.0) * 0.45)
                    .unwrap_or(0.0)
                + rathaus_obb
                    .as_ref()
                    .map(|o| mid_pt.distance(o.center).min(95.0) * 0.35)
                    .unwrap_or(0.0);
            cross_arc_candidates.push((a_mid, span, r_frac, score));
        }
    }
    cross_arc_candidates.sort_by(|a, b| b.3.total_cmp(&a.3));

    for (a_mid, span, r_frac, _) in cross_arc_candidates {
        if lane_street_indices.len() >= 5 || cross_added >= 2 {
            break;
        }
        let r_arc = base_ring_r * r_frac;
        let mid_probe = ring_center + Vec2::new(a_mid.cos(), a_mid.sin()) * r_arc;
        if cross_midpoints.iter().any(|m| m.distance(mid_probe) < base_ring_r * 0.48) {
            continue;
        }
        let wob_amp = rng.range_f32(4.0, 7.5);
        let wob_phase = rng.range_f32(0.0, TAU);
        let steps = 5usize;
        let mut ctrl: Vec<Vec2> = Vec::with_capacity(steps);
        for k in 0..steps {
            let u = k as f32 / (steps - 1) as f32;
            let theta = a_mid + (u - 0.5) * span;
            let r = r_arc + wob_amp * (u * PI * 1.5 + wob_phase).sin();
            ctrl.push(ring_center + Vec2::new(theta.cos(), theta.sin()) * r);
        }

        // Extend both arc ends slightly along their tangents to T-junction cleanly into a nearby street.
        for end_idx in [0usize, steps - 1] {
            let ep = ctrl[end_idx];
            let tangent = if end_idx == 0 {
                (ep - ctrl[1]).normalize_or(Vec2::X)
            } else {
                (ep - ctrl[steps - 2]).normalize_or(Vec2::X)
            };
            let mut best_snap: Option<(Vec2, f32)> = None;
            for road in &ctx.all_roads {
                let (d, t) = distance_to_polyline(&road.points, ep + tangent * 10.0);
                if d <= 42.0 {
                    if let Some((rp, _)) = sample_polyline_param(&road.points, t) {
                        let step_d = ep.distance(rp);
                        if (3.0..=48.0).contains(&step_d)
                            && tangent.dot((rp - ep).normalize_or(tangent)) > 0.28
                            && best_snap.is_none_or(|(_, bd)| step_d < bd)
                        {
                            best_snap = Some((rp, step_d));
                        }
                    }
                }
            }
            if let Some((snap_pt, _)) = best_snap {
                ctrl[end_idx] = snap_pt;
            }
        }

        let ctrl_arr: Vec<[f32; 2]> = ctrl.iter().map(|v| v.to_array()).collect();
        let raw = catmull_rom_chain(&ctrl_arr, 8);
        let Some(seg) = clip_street_away_from_river_min_len(raw, river, 60.0, size_m, 34.0)
            .into_iter()
            .next()
        else {
            continue;
        };
        if !clears_landmarks(&seg, 3.5, 0) {
            continue;
        }
        // Keep the entire cross-link comfortably inside the Ringstraße (ends may touch it).
        let interior_count = seg.len().saturating_sub(4).max(1);
        let inside_ok = seg.iter().skip(2).take(interior_count).all(|pt| {
            let v = Vec2::from_array(*pt);
            point_in_polygon(&ring_loop, v) && v.distance(ring_center) < base_ring_r * 0.96
        });
        if !inside_ok {
            continue;
        }
        let ring_too_close = seg
            .iter()
            .skip(2)
            .take(interior_count)
            .filter(|pt| {
                let v = Vec2::from_array(**pt);
                ring_street_indices
                    .iter()
                    .any(|&ri| distance_to_polyline(&town_streets[ri].points, v).0 < 13.5)
            })
            .count();
        if (ring_too_close as f32 / interior_count as f32) > 0.30 {
            continue;
        }
        let parallel_conflict = seg
            .iter()
            .skip(2)
            .take(interior_count)
            .filter(|pt| {
                let v = Vec2::from_array(**pt);
                let hit_lane = lane_street_indices
                    .iter()
                    .any(|&li| distance_to_polyline(&town_streets[li].points, v).0 < 12.0);
                let hit_main = main_roads
                    .iter()
                    .any(|mr| distance_to_polyline(&mr.points, v).0 < mr.width * 0.5 + 6.5);
                hit_lane || hit_main
            })
            .count();
        if (parallel_conflict as f32 / interior_count as f32) > 0.36 {
            continue;
        }

        let road = RoadSegment {
            points: seg,
            width: rng.range_f32(5.55, 6.35),
            is_asphalt: true,
        };
        let idx = town_streets.len();
        lane_all_road_indices.push(ctx.all_roads.len());
        ctx.add_street(road.clone());
        town_streets.push(road);
        lane_street_indices.push(idx);
        cross_midpoints.push(mid_probe);
        cross_added += 1;
    }

    // If we still have fewer than 5 lanes, try the 4th Marktplatz corner Gasse!
    for cand in deferred_corners {
        if lane_street_indices.len() >= 5 {
            break;
        }
        try_add_corner_lane(
            cand.0,
            cand.1,
            cand.2,
            cand.3,
            &mut ctx,
            &mut town_streets,
            &mut lane_street_indices,
            &mut lane_all_road_indices,
            &mut radial_ring_endpoints,
            rng,
        );
    }

    // Frame open edges of the Marktplatz with tight historic townhouses!
    for sid in 0..4usize {
        if church_side == Some(sid) || rathaus_side == Some(sid) {
            continue;
        }
        let (edge_dir, tan_dir, half_span, half_out) = match sid {
            0 => (-m_az, m_ax, markt_hx, markt_hz),
            1 => (-m_ax, m_az, markt_hz, markt_hx),
            2 => (m_ax, -m_az, markt_hz, markt_hx),
            _ => (m_az, -m_ax, markt_hx, markt_hz),
        };
        let mut cursor = -half_span + 3.5;
        let end = half_span - 3.5;
        let mut prev_d = 0.0f32;
        while cursor < end {
            let (kind, w, h, d, garrison) = pick_altstadt_spec(rng, cursor < -half_span + 9.0);
            if prev_d > 0.0 {
                cursor += prev_d * 0.5 + rng.range_f32(0.15, 0.38) + d * 0.5;
            } else {
                cursor += d * 0.5;
            }
            if cursor > end {
                break;
            }
            let pos = markt_center
                + edge_dir * (half_out + 1.3 + rng.range_f32(0.0, 0.45) + w * 0.5)
                + tan_dir * cursor;
            let yaw = dir_to_yaw(tan_dir) + rng.range_f32(-0.018, 0.018);
            let obb = Obb2 {
                center: pos,
                half_x: w * 0.5,
                half_z: d * 0.5,
                yaw,
            };
            if ctx.can_place_obb(&obb, 0.15, 1.65, 58.0, 0.22, None) {
                let wall = jitter_color(
                    if kind == BuildingKind::FachwerkHouse {
                        FACHWERK_WALLS[rng.range_usize(FACHWERK_WALLS.len())]
                    } else {
                        WALL_PALETTES[rng.range_usize(WALL_PALETTES.len())]
                    },
                    rng,
                    0.032,
                );
                let roof = jitter_color(
                    pick_roof(rng, kind == BuildingKind::FachwerkHouse),
                    rng,
                    0.025,
                );
                ctx.push_building(pos, [w, h, d], yaw, kind, wall, roof, garrison);
                prev_d = d;
            } else {
                cursor += 2.6;
                prev_d = 0.0;
            }
        }
    }

    // Marktplatz corner StreetLamps & 3–4 framed Birch/Oak plaza trees!
    let lamp_offsets = [
        (-markt_hx + 2.4, -markt_hz + 2.4),
        (markt_hx - 2.4, -markt_hz + 2.4),
        (markt_hx - 2.4, markt_hz - 2.4),
        (-markt_hx + 2.4, markt_hz - 2.4),
        (0.0, -markt_hz + 2.1),
        (0.0, markt_hz - 2.1),
    ];
    for (lx, lz) in lamp_offsets {
        let lp = markt_center + m_ax * lx + m_az * lz;
        if ctx.can_place_prop(lp, 1.2, 0.9) {
            ctx.push_prop(
                lp,
                [1.0, 1.0, 1.0],
                dir_to_yaw((markt_center - lp).normalize_or(m_az)),
                PropKind::StreetLamp,
                [0.24, 0.26, 0.28],
            );
        }
    }

    let plaza_tree_slots = [
        (-markt_hx * 0.68, -markt_hz * 0.58),
        (markt_hx * 0.68, -markt_hz * 0.56),
        (markt_hx * 0.66, markt_hz * 0.58),
        (-markt_hx * 0.66, markt_hz * 0.56),
    ];
    let want_plaza_trees = if rng.chance(0.5) { 4 } else { 3 };
    let mut placed_plaza_trees = 0usize;
    for (tx, tz) in plaza_tree_slots {
        if placed_plaza_trees >= want_plaza_trees {
            break;
        }
        let tp = markt_center
            + m_ax * (tx + rng.range_f32(-1.4, 1.4))
            + m_az * (tz + rng.range_f32(-1.2, 1.2));
        if tp.distance(fountain_pos) < 10.0 {
            continue;
        }
        if ctx.can_place_prop(tp, 2.0, 2.8) {
            let (tk, tscale, tint) = pick_garden_tree(rng);
            ctx.push_tree(tp, tscale * 1.04, rng.range_f32(0.0, TAU), tk, tint);
            placed_plaza_trees += 1;
        }
    }

    // -------------------------------------------------------------------------
    // 4B. Tight Wall-to-Wall Altstadt Street Fronts (Ringstraße inner, main roads
    //     inside ring, all inner Gassen, and Ringstraße outer)
    // -------------------------------------------------------------------------
    let mut courtyard_candidates: Vec<(Vec2, f32, Vec2)> = Vec::new();

    // 4B-1: Inner side of the Ringstraße (continuous historic perimeter wall).
    for &road_idx in &ring_all_road_indices {
        let pts = ctx.all_roads[road_idx].points.clone();
        let st_width = ctx.all_roads[road_idx].width;
        line_altstadt_street(
            &mut ctx,
            &pts,
            st_width,
            Some(road_idx),
            &ring_loop,
            ring_center,
            f32::INFINITY,
            AltstadtSideMode::RingInnerOnly,
            true,
            1.55,
            (1.65, 2.35),
            &mut courtyard_candidates,
            rng,
        );
    }

    // 4B-2: Both sides of main roads inside the Ringstraße!
    for road_idx in 0..main_roads.len() {
        let pts = ctx.all_roads[road_idx].points.clone();
        let st_width = ctx.all_roads[road_idx].width;
        let sub_segs = clip_polyline_near_ring(&pts, ring_center, base_ring_r * 1.15);
        for sub in sub_segs {
            line_altstadt_street(
                &mut ctx,
                &sub,
                st_width,
                Some(road_idx),
                &ring_loop,
                ring_center,
                base_ring_r * 0.96,
                AltstadtSideMode::BothInsideRing,
                true,
                1.60,
                (1.70, 2.40),
                &mut courtyard_candidates,
                rng,
            );
        }
    }

    // 4B-3: Both sides of all inner Gassen!
    for &road_idx in &lane_all_road_indices {
        let pts = ctx.all_roads[road_idx].points.clone();
        let st_width = ctx.all_roads[road_idx].width;
        line_altstadt_street(
            &mut ctx,
            &pts,
            st_width,
            Some(road_idx),
            &ring_loop,
            ring_center,
            base_ring_r * 1.04,
            AltstadtSideMode::BothInsideRing,
            true,
            1.35,
            (1.45, 2.15),
            &mut courtyard_candidates,
            rng,
        );
    }

    // 4B-4: Outer side of the Ringstraße (slightly softer historic frontage transition).
    for &road_idx in &ring_all_road_indices {
        let pts = ctx.all_roads[road_idx].points.clone();
        let st_width = ctx.all_roads[road_idx].width;
        line_altstadt_street(
            &mut ctx,
            &pts,
            st_width,
            Some(road_idx),
            &ring_loop,
            ring_center,
            f32::INFINITY,
            AltstadtSideMode::RingOuterOnly,
            false,
            1.85,
            (2.4, 3.6),
            &mut courtyard_candidates,
            rng,
        );
    }

    // -------------------------------------------------------------------------
    // 4B-5: Interior Block Courtyards (Innenhöfe) inside dist < base_ring_r * 0.96
    //       1) Secondary courtyard wings / back-houses
    //       2) Cobblestone & GravelDrive PlazaRect patches
    //       3) StoneWall/GardenHedge dividers, CourtyardSheds, 1–2 small Oak/Beech trees
    // -------------------------------------------------------------------------
    let interior_max_r = base_ring_r * 0.96;
    let wing_cap = (85.0 * scale).round().max(20.0) as usize;
    let mut wings_placed = 0usize;

    let mut pocket_grid: Vec<Vec2> = Vec::new();
    let grid_step = 8.5f32;
    let n_half = (interior_max_r / grid_step).ceil() as i32;
    for gz in -n_half..=n_half {
        for gx in -n_half..=n_half {
            let p = ring_center
                + Vec2::new(
                    gx as f32 * grid_step + rng.range_f32(-1.8, 1.8),
                    gz as f32 * grid_step + rng.range_f32(-1.8, 1.8),
                );
            if p.distance(ring_center) < interior_max_r
                && point_in_polygon(&ring_loop, p)
                && !markt_obb.contains_point(p, 2.5)
            {
                pocket_grid.push(p);
            }
        }
    }
    // Deterministic Fisher-Yates shuffle so back-houses fill every interior quadrant evenly.
    for i in (1..pocket_grid.len()).rev() {
        let j = rng.range_usize(i + 1);
        pocket_grid.swap(i, j);
    }

    // Pass A: Secondary courtyard wings / back-houses inside open block pockets.
    for &p in &pocket_grid {
        if wings_placed >= wing_cap {
            break;
        }
        if church_obb.as_ref().is_some_and(|o| o.contains_point(p, 4.5)) {
            continue;
        }
        if !ctx.clear_of_roads_point(p, 2.6) {
            continue;
        }
        let base_yaw = ctx
            .nearest_road_tangent(p)
            .map(|(_, tan, _)| dir_to_yaw(tan))
            .unwrap_or(markt_yaw);
        let wing_yaw = if rng.chance(0.35) {
            base_yaw + FRAC_PI_2
        } else {
            base_yaw
        } + rng.range_f32(-0.04, 0.04);

        let is_fachwerk = rng.chance(0.45);
        let kind = if is_fachwerk {
            BuildingKind::FachwerkHouse
        } else {
            BuildingKind::AltstadtRowhouse
        };
        for scale_try in [1.0f32, 0.84] {
            let w = (rng.range_f32(6.4, 8.2) * scale_try).max(5.8);
            let h = rng.range_f32(6.8, 9.8) * scale_try.max(0.9);
            let d = (rng.range_f32(7.4, 10.2) * scale_try).max(6.6);
            let obb = Obb2 {
                center: p,
                half_x: w * 0.5,
                half_z: d * 0.5,
                yaw: wing_yaw,
            };
            if church_obb
                .as_ref()
                .is_some_and(|o| obb.overlaps_with_gap(o, 3.2))
            {
                continue;
            }
            if ctx.can_place_obb(&obb, 0.65, 1.5, 58.0, 0.22, None) {
                let wall = jitter_color(
                    if is_fachwerk {
                        FACHWERK_WALLS[rng.range_usize(FACHWERK_WALLS.len())]
                    } else {
                        WALL_PALETTES[rng.range_usize(WALL_PALETTES.len())]
                    },
                    rng,
                    0.032,
                );
                let warm_roof = is_fachwerk || rng.chance(0.3);
                let roof = jitter_color(pick_roof(rng, warm_roof), rng, 0.025);
                ctx.push_building(p, [w, h, d], wing_yaw, kind, wall, roof, 2);
                let (wax, waz) = yaw_basis(wing_yaw);
                let side_s = if rng.chance(0.5) { 1.0 } else { -1.0 };
                courtyard_candidates.push((p + wax * (side_s * w * 0.5), wing_yaw, wax * side_s));
                courtyard_candidates.push((p + waz * (side_s * d * 0.5), wing_yaw, waz * side_s));
                wings_placed += 1;
                break;
            }
        }
    }

    // Pass B: Cobblestone & GravelDrive PlazaRect patches inside dense interior blocks.
    let mut courtyard_rects: Vec<(Vec2, f32, f32, f32)> = Vec::new();
    let max_courtyards = (64.0 * scale).round().max(18.0) as usize;

    // Combine street-front rear pockets with interior grid centers for tight coverage.
    let mut plaza_seeds: Vec<(Vec2, f32)> = Vec::with_capacity(courtyard_candidates.len() + pocket_grid.len());
    for (rear_edge, cy_yaw, rear_dir) in &courtyard_candidates {
        let p = *rear_edge + *rear_dir * 5.8;
        if p.distance(ring_center) < interior_max_r && point_in_polygon(&ring_loop, p) {
            plaza_seeds.push((p, *cy_yaw));
        }
    }
    let p_step = 9.5f32;
    let pn_half = (interior_max_r / p_step).ceil() as i32;
    for gz in -pn_half..=pn_half {
        for gx in -pn_half..=pn_half {
            let p = ring_center + Vec2::new(gx as f32 * p_step, gz as f32 * p_step);
            if p.distance(ring_center) < interior_max_r
                && point_in_polygon(&ring_loop, p)
                && !markt_obb.contains_point(p, 2.5)
            {
                let yaw = ctx
                    .nearest_road_tangent(p)
                    .map(|(_, tan, _)| dir_to_yaw(tan))
                    .unwrap_or(markt_yaw);
                plaza_seeds.push((p, yaw));
            }
        }
    }

    for (cy_pos, cy_yaw) in plaza_seeds {
        if courtyard_rects.len() >= max_courtyards {
            break;
        }
        if cy_pos.distance(ring_center) >= interior_max_r || !point_in_polygon(&ring_loop, cy_pos) {
            continue;
        }
        if !ctx.clear_of_roads_point(cy_pos, 2.6) {
            continue;
        }
        if courtyard_rects
            .iter()
            .any(|(c, _, _, _)| c.distance(cy_pos) < 9.5)
        {
            continue;
        }
        // Skip if buried entirely beneath an existing building roof.
        if ctx.obbs.iter().any(|o| o.contains_point(cy_pos, 0.2)) {
            continue;
        }
        for &(hx, hz) in &[(9.0f32, 9.5f32), (7.6, 8.2), (6.4, 6.8), (5.2, 5.6), (4.5, 4.8)] {
            let cy_obb = Obb2 {
                center: cy_pos,
                half_x: hx,
                half_z: hz,
                yaw: cy_yaw,
            };
            if !ctx.can_place_plaza_patch(&cy_obb, 0.85, 58.0, 0.22, -0.5, None) {
                continue;
            }
            // Ensure at least 2 of the 4 inner quadrants are open ground (not just under buildings).
            let (ax, az) = yaw_basis(cy_yaw);
            let open_samples = [(-0.5f32, -0.5f32), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)]
                .iter()
                .filter(|&&(u, v)| {
                    let sp = cy_pos + ax * (u * hx) + az * (v * hz);
                    !ctx.obbs.iter().any(|o| o.contains_point(sp, 0.0))
                })
                .count();
            if open_samples < 2 {
                continue;
            }
            let surface = if rng.chance(0.74) {
                PlazaSurface::Cobblestone
            } else {
                PlazaSurface::GravelDrive
            };
            ctx.plazas.push(PlazaRect {
                center: cy_pos.to_array(),
                half_extents: [hx, hz],
                yaw: cy_yaw,
                surface,
            });
            courtyard_rects.push((cy_pos, hx, hz, cy_yaw));
            break;
        }
    }

    // Pass C: Courtyard details — sheds, StoneWall/GardenHedge dividers, 1–2 small Oak/Beech shade trees.
    let mut courtyard_tree_positions: Vec<Vec2> = Vec::new();
    let mut courtyard_shed_positions: Vec<Vec2> = Vec::new();
    for &(cy_pos, hx, hz, cy_yaw) in &courtyard_rects {
        let (ax, az) = yaw_basis(cy_yaw);

        // Optional CourtyardShed tucked along an edge/corner of the courtyard.
        let mut shed_placed_at: Option<Vec2> = None;
        if rng.chance(0.62) {
            for (sx, sz) in [(0.55f32, 0.45f32), (-0.55, 0.45), (0.55, -0.45), (-0.55, -0.45)] {
                let sp = cy_pos + ax * (sx * (hx - 1.2)) + az * (sz * (hz - 1.2));
                if courtyard_shed_positions.iter().any(|p| p.distance(sp) < 5.0) {
                    continue;
                }
                if ctx.river_dist(sp) >= 58.0 && ctx.can_place_prop(sp, 1.8, 0.9) {
                    ctx.push_prop(
                        sp,
                        [
                            rng.range_f32(2.8, 3.8),
                            rng.range_f32(2.4, 3.0),
                            rng.range_f32(3.6, 4.9),
                        ],
                        cy_yaw + if rng.chance(0.5) { 0.0 } else { FRAC_PI_2 },
                        PropKind::CourtyardShed,
                        [
                            rng.range_f32(0.70, 0.86),
                            rng.range_f32(0.64, 0.78),
                            rng.range_f32(0.54, 0.68),
                        ],
                    );
                    courtyard_shed_positions.push(sp);
                    shed_placed_at = Some(sp);
                    break;
                }
            }
        }

        // StoneWall or GardenHedge divider framing/bisecting the courtyard.
        if rng.chance(0.68) {
            let use_wall = rng.chance(0.58);
            let (kind, thick, height, tint) = if use_wall {
                (
                    PropKind::StoneWall,
                    rng.range_f32(0.50, 0.66),
                    rng.range_f32(1.10, 1.48),
                    [
                        rng.range_f32(0.76, 0.88),
                        rng.range_f32(0.74, 0.86),
                        rng.range_f32(0.70, 0.80),
                    ],
                )
            } else {
                (
                    PropKind::GardenHedge,
                    rng.range_f32(0.82, 1.05),
                    rng.range_f32(1.20, 1.52),
                    [
                        rng.range_f32(0.76, 0.94),
                        rng.range_f32(0.86, 1.04),
                        rng.range_f32(0.70, 0.86),
                    ],
                )
            };
            let along_x = rng.chance(0.5);
            let dir = if along_x { ax } else { az };
            let perp = if along_x { az } else { ax };
            let max_len = if along_x { hx * 1.45 } else { hz * 1.45 };
            let seg_len = max_len.clamp(4.8, 9.5);
            let offset = (if rng.chance(0.5) { 1.0 } else { -1.0 })
                * (if along_x { hz } else { hx })
                * rng.range_f32(0.28, 0.68);
            let wp = cy_pos + perp * offset;
            let end_a = wp - dir * (seg_len * 0.5);
            let end_b = wp + dir * (seg_len * 0.5);
            if ctx.river_dist(wp) >= 58.0
                && ctx.can_place_prop(wp, 1.8, 0.8)
                && ctx.can_place_prop(end_a, 1.6, 0.6)
                && ctx.can_place_prop(end_b, 1.6, 0.6)
                && shed_placed_at.is_none_or(|sp| sp.distance(wp) >= 3.2)
            {
                ctx.push_prop(wp, [thick, height, seg_len], dir_to_yaw(dir), kind, tint);
            }
        }

        // 1–2 small courtyard shade trees (Oak / Beech) per inner courtyard.
        let want_trees = if hx >= 6.8 && rng.chance(0.55) { 2 } else { 1 };
        let mut placed_trees = 0usize;
        for _ in 0..8 {
            if placed_trees >= want_trees {
                break;
            }
            let tp = cy_pos
                + ax * rng.range_f32(-hx * 0.62, hx * 0.62)
                + az * rng.range_f32(-hz * 0.62, hz * 0.62);
            if courtyard_tree_positions.iter().any(|p| p.distance(tp) < 5.0) {
                continue;
            }
            if shed_placed_at.is_some_and(|sp| sp.distance(tp) < 3.4) {
                continue;
            }
            if ctx.river_dist(tp) >= 58.0 && ctx.can_place_prop(tp, 2.0, 1.8) {
                let (tk, tscale, tint) = pick_courtyard_shade_tree(rng);
                ctx.push_tree(tp, tscale, rng.range_f32(0.0, TAU), tk, tint);
                courtyard_tree_positions.push(tp);
                placed_trees += 1;
            }
        }
    }

    // -------------------------------------------------------------------------
    // 4C. Wohnsiedlung — Cohesive U-shaped Courtyard of 4–5 PlattenbauBlocks
    // -------------------------------------------------------------------------
    let mut plat_angle_opt: Option<f32> = None;
    let mut best_plat: Option<(Vec2, f32, Vec<(Vec2, [f32; 3], f32)>)> = None;

    for i in 0..16 {
        let ang = town_angle + 0.65 + (i as f32 / 16.0) * TAU;
        let dir = Vec2::new(ang.cos(), ang.sin());
        let dist = base_ring_r + rng.range_f32(82.0, 128.0);
        let center = ring_center + dir * dist;
        if ctx.river_dist(center) < 98.0 {
            continue;
        }
        let p_yaw = dir_to_yaw(dir);
        let (pax, paz) = yaw_basis(p_yaw);

        // U-shaped courtyard: 2 back spine slabs? -> 1 long rear + left wing + right wing + 2 offset slabs = 4–5 blocks!
        let d_long = rng.range_f32(34.0, 40.0);
        let d_wing = rng.range_f32(32.0, 38.0);
        let h_base = rng.range_f32(14.5, 17.5);
        let layout: [(Vec2, [f32; 3], f32); 5] = [
            // Rear back block closing the U.
            (center - paz * 29.0, [13.5, h_base + 1.0, d_long], p_yaw + FRAC_PI_2),
            // Left wing framing the lawn/parking court.
            (center - pax * 31.0 + paz * 4.0, [13.5, h_base, d_wing], p_yaw),
            // Right wing framing the lawn/parking court.
            (center + pax * 31.0 + paz * 4.0, [13.5, h_base - 0.6, d_wing], p_yaw),
            // Rear-flank companion slab slightly offset for authentic Zeilenbau rhythm.
            (center - pax * 43.0 - paz * 34.0, [13.5, h_base + 0.4, 30.0], p_yaw + FRAC_PI_2),
            // Outer front-flank slab opening toward the ring road.
            (center + pax * 52.0 + paz * 24.0, [13.5, h_base - 1.2, 30.0], p_yaw),
        ];

        let mut valid_blocks = Vec::new();
        let mut temp_obbs: Vec<Obb2> = Vec::new();
        for &(bpos, bsize, byaw) in &layout {
            let obb = Obb2 {
                center: bpos,
                half_x: bsize[0] * 0.5,
                half_z: bsize[2] * 0.5,
                yaw: byaw,
            };
            if ctx.can_place_obb(&obb, 5.5, 3.0, 48.0, 0.20, None)
                && temp_obbs.iter().all(|o| !obb.overlaps_with_gap(o, 5.5))
            {
                temp_obbs.push(obb);
                valid_blocks.push((bpos, bsize, byaw));
            }
        }
        // Check central ConcreteYard parking apron fits cleanly inside the U.
        let yard_center = center + paz * 12.0;
        let yard_obb = Obb2 {
            center: yard_center,
            half_x: 18.0,
            half_z: 10.5,
            yaw: p_yaw,
        };
        if valid_blocks.len() >= 4
            && ctx.can_place_obb(&yard_obb, 1.0, 2.0, 48.0, 0.20, None)
            && temp_obbs.iter().all(|o| !yard_obb.overlaps_with_gap(o, 1.0))
        {
            best_plat = Some((center, p_yaw, valid_blocks));
            plat_angle_opt = Some(ang);
            break;
        }
        if valid_blocks.len() >= 4 && best_plat.is_none() {
            best_plat = Some((center, p_yaw, valid_blocks));
            plat_angle_opt = Some(ang);
        }
    }

    if let Some((plat_center, p_yaw, blocks)) = best_plat {
        let (pax, paz) = yaw_basis(p_yaw);
        for (i, (bpos, bsize, byaw)) in blocks.into_iter().enumerate() {
            ctx.push_building(
                bpos,
                bsize,
                byaw,
                BuildingKind::PlattenbauBlock,
                PLATTENBAU_WALLS[i % PLATTENBAU_WALLS.len()],
                [0.30, 0.31, 0.33],
                3,
            );
        }
        let yard_center = plat_center + paz * 12.0;
        let yard_obb = Obb2 {
            center: yard_center,
            half_x: 18.0,
            half_z: 10.5,
            yaw: p_yaw,
        };
        if ctx.can_place_obb(&yard_obb, 0.4, 1.8, 46.0, 0.22, None) {
            ctx.plazas.push(PlazaRect {
                center: yard_center.to_array(),
                half_extents: [18.0, 10.5],
                yaw: p_yaw,
                surface: PlazaSurface::ConcreteYard,
            });
            for (lx, lz) in [(-16.0, -8.5), (16.0, -8.5), (-16.0, 8.5), (16.0, 8.5)] {
                let lp = yard_center + pax * lx + paz * lz;
                if ctx.can_place_prop(lp, 1.4, 1.2) {
                    ctx.push_prop(
                        lp,
                        [1.0, 1.0, 1.0],
                        p_yaw,
                        PropKind::StreetLamp,
                        [0.24, 0.26, 0.28],
                    );
                }
            }
        }
        // Park Birch/Oak trees nestled inside the communal courtyard green.
        for _ in 0..10 {
            let tp = plat_center
                + pax * rng.range_f32(-22.0, 22.0)
                + paz * rng.range_f32(-19.0, 2.0);
            if ctx.can_place_prop(tp, 2.5, 4.0) {
                let (tk, tscale, tint) = pick_garden_tree(rng);
                ctx.push_tree(tp, tscale, rng.range_f32(0.0, TAU), tk, tint);
            }
        }
    }

    // -------------------------------------------------------------------------
    // 4D. Industrial Quarter (Gewerbegebiet) along Eastern/Western Highway Approach
    // -------------------------------------------------------------------------
    let hw_dir = if !main_roads.is_empty() && main_roads[0].points.len() >= 2 {
        let (_, t) = distance_to_polyline(&main_roads[0].points, tc);
        sample_polyline_param(&main_roads[0].points, t)
            .map(|(_, d)| d)
            .unwrap_or(fwd)
    } else {
        fwd
    };
    let hw_yaw = dir_to_yaw(hw_dir);
    let mut ind_best: Option<(Vec2, f32, f32, f32)> = None;

    for end_sign in [1.0f32, -1.0f32] {
        let approach_ang = (hw_dir * end_sign).y.atan2((hw_dir * end_sign).x);
        if let Some(pa) = plat_angle_opt {
            if angle_diff(approach_ang, pa).abs() < 0.72 {
                continue;
            }
        }
        for lat_sign in [1.0f32, -1.0f32] {
            let lat_vec = Vec2::new(-hw_dir.y, hw_dir.x) * lat_sign;
            let cand = tc
                + hw_dir * (end_sign * (base_ring_r + rng.range_f32(150.0, 195.0)))
                + lat_vec * 76.0;
            let y_hx = 56.0 * scale.clamp(0.85, 1.15);
            let y_hz = 70.0 * scale.clamp(0.85, 1.15);
            let y_obb = Obb2 {
                center: cand,
                half_x: y_hx,
                half_z: y_hz,
                yaw: hw_yaw,
            };
            if ctx.river_dist(cand) < 92.0 {
                continue;
            }
            if ctx.can_place_obb(&y_obb, 4.0, 2.5, 48.0, 0.20, None) {
                ind_best = Some((cand, hw_yaw, y_hx, y_hz));
                break;
            }
        }
        if ind_best.is_some() {
            break;
        }
    }

    // Fallback industrial search if highway flank was blocked by hills/river.
    if ind_best.is_none() {
        for i in 0..16 {
            let ang = town_angle + (i as f32 / 16.0) * TAU;
            if let Some(pa) = plat_angle_opt {
                if angle_diff(ang, pa).abs() < 0.8 {
                    continue;
                }
            }
            let dir = Vec2::new(ang.cos(), ang.sin());
            let cand = ring_center + dir * (base_ring_r + 175.0);
            let y_hx = 54.0 * scale.clamp(0.85, 1.12);
            let y_hz = 68.0 * scale.clamp(0.85, 1.12);
            let y_yaw = dir_to_yaw(dir);
            let y_obb = Obb2 {
                center: cand,
                half_x: y_hx,
                half_z: y_hz,
                yaw: y_yaw,
            };
            if ctx.river_dist(cand) >= 92.0
                && ctx.can_place_obb(&y_obb, 4.0, 2.5, 48.0, 0.20, None)
            {
                ind_best = Some((cand, y_yaw, y_hx, y_hz));
                break;
            }
        }
    }

    if let Some((ind_center, ind_yaw, y_hx, y_hz)) = ind_best {
        let ind_plaza_idx = ctx.plazas.len();
        ctx.plazas.push(PlazaRect {
            center: ind_center.to_array(),
            half_extents: [y_hx, y_hz],
            yaw: ind_yaw,
            surface: PlazaSurface::ConcreteYard,
        });
        let (iax, iaz) = yaw_basis(ind_yaw);

        // 4–5 IndustrialWarehouses arranged neatly around the loading yard!
        let wh_slots: [(f32, f32, f32); 5] = [
            (-y_hx * 0.60, -y_hz * 0.42, ind_yaw),
            (y_hx * 0.60, -y_hz * 0.42, ind_yaw),
            (-y_hx * 0.60, y_hz * 0.34, ind_yaw),
            (y_hx * 0.60, y_hz * 0.34, ind_yaw),
            (0.0, -y_hz * 0.66, ind_yaw + FRAC_PI_2),
        ];
        for (i, &(ox, oz, base_y)) in wh_slots.iter().enumerate() {
            let wsize = if i == 4 {
                [rng.range_f32(17.0, 20.0), rng.range_f32(10.0, 12.8), rng.range_f32(23.0, 27.0)]
            } else {
                [rng.range_f32(20.0, 25.0), rng.range_f32(9.8, 13.2), rng.range_f32(34.0, 44.0)]
            };
            let bpos = ind_center + iax * ox + iaz * oz;
            let byaw = base_y + rng.range_f32(-0.03, 0.03);
            let obb = Obb2 {
                center: bpos,
                half_x: wsize[0] * 0.5,
                half_z: wsize[2] * 0.5,
                yaw: byaw,
            };
            if ctx.can_place_obb(&obb, 5.5, 2.5, 46.0, 0.22, Some(ind_plaza_idx)) {
                ctx.push_building(
                    bpos,
                    wsize,
                    byaw,
                    BuildingKind::IndustrialWarehouse,
                    INDUSTRIAL_WALLS[i % INDUSTRIAL_WALLS.len()],
                    [0.27, 0.30, 0.34],
                    3,
                );
            }
        }

        // Clusters of colored ShippingContainers (scale [2.4, 2.6, 6.0]) on the open ConcreteYard!
        let container_clusters: [(f32, f32, usize, f32); 3] = [
            (0.0, y_hz * 0.44, 5, ind_yaw),
            (-y_hx * 0.14, -y_hz * 0.02, 4, ind_yaw + FRAC_PI_2),
            (y_hx * 0.15, y_hz * 0.10, 4, ind_yaw),
        ];
        for (cx, cz, count, cyaw) in container_clusters {
            let (cax, caz) = yaw_basis(cyaw);
            let cluster_base = ind_center + iax * cx + iaz * cz;
            for k in 0..count {
                let row = (k / 2) as f32;
                let col = (k % 2) as f32;
                let cp = cluster_base + cax * (col * 3.1 - 1.55) + caz * (row * 6.8 - 6.8);
                if ctx.can_place_prop(cp, 2.0, 1.8) {
                    let tint = CONTAINER_TINTS[rng.range_usize(CONTAINER_TINTS.len())];
                    ctx.push_prop(
                        cp,
                        [2.4, 2.6, 6.0],
                        cyaw + rng.range_f32(-0.04, 0.04),
                        PropKind::ShippingContainer,
                        tint,
                    );
                }
            }
        }

        // Industrial apron StreetLamps.
        for (lx, lz) in [
            (-y_hx + 3.0, y_hz - 3.0),
            (y_hx - 3.0, y_hz - 3.0),
            (0.0, y_hz - 3.0),
            (0.0, -y_hz + 3.0),
        ] {
            let lp = ind_center + iax * lx + iaz * lz;
            if ctx.can_place_prop(lp, 1.5, 1.5) {
                ctx.push_prop(lp, [1.0, 1.0, 1.0], ind_yaw, PropKind::StreetLamp, [0.24, 0.26, 0.28]);
            }
        }
    }

    // -------------------------------------------------------------------------
    // 4E. Suburban Ring (Einfamilienhäuser) along curved outer radial & spur streets
    // -------------------------------------------------------------------------
    let suburban_indices: Vec<usize> = radial_street_indices
        .iter()
        .chain(spur_street_indices.iter())
        .copied()
        .collect();

    for st_idx in suburban_indices {
        let pts = town_streets[st_idx].points.clone();
        let st_width = town_streets[st_idx].width;
        let st_len = polyline_length(&pts);

        for side in [-1.0f32, 1.0f32] {
            let mut s = rng.range_f32(16.0, 26.0);
            while s < st_len - 12.0 {
                if !rng.chance(0.76) {
                    s += rng.range_f32(18.0, 26.0);
                    continue;
                }
                let Some((pt, tan)) = sample_polyline_at(&pts, s) else {
                    break;
                };
                if pt.distance(ring_center) < base_ring_r + 14.0 {
                    s += 14.0;
                    continue;
                }
                let w = rng.range_f32(9.6, 12.4);
                let h = rng.range_f32(6.8, 9.2);
                let d = rng.range_f32(11.4, 14.4);
                let setback = st_width * 0.5 + w * 0.5 + rng.range_f32(7.0, 10.5);
                let nrm = Vec2::new(-tan.y, tan.x);
                let pos = pt + nrm * (side * setback);
                let yaw = dir_to_yaw(tan) + if side > 0.0 { 0.0 } else { PI };
                let obb = Obb2 {
                    center: pos,
                    half_x: w * 0.5,
                    half_z: d * 0.5,
                    yaw,
                };
                if ctx.can_place_obb(&obb, 9.5, 4.2, 44.0, 0.22, None) {
                    ctx.push_building(
                        pos,
                        [w, h, d],
                        yaw,
                        BuildingKind::SuburbanHouse,
                        WALL_PALETTES[rng.range_usize(WALL_PALETTES.len())],
                        pick_roof(rng, false),
                        1,
                    );
                    decorate_suburban_lot(&mut ctx, pos, [w, d], yaw, nrm * side, tan, rng);
                }
                s += d + rng.range_f32(10.5, 16.0);
            }
        }
    }

    // -------------------------------------------------------------------------
    // 4F. Rural Satellite Farmsteads (Bauernhöfe) on flat farmland away from town
    // -------------------------------------------------------------------------
    let min_farm_dist = (outer_radius * 1.45).max(base_ring_r * 2.2);
    let mut farm_centers: Vec<Vec2> = Vec::new();
    let target_farms = if rng.chance(0.5) { 4 } else { 3 };

    for _ in 0..90 {
        if farm_centers.len() >= target_farms {
            break;
        }
        let fx = rng.range_f32(size_m * 0.14, size_m * 0.86);
        let fz = rng.range_f32(size_m * 0.14, size_m * 0.86);
        let pos = Vec2::new(fx, fz);
        if pos.distance(tc) <= min_farm_dist {
            continue;
        }
        if farm_centers.iter().any(|fc| fc.distance(pos) < 190.0) {
            continue;
        }
        // Prefer open flat farmland within scenic distance of roads.
        let road_d = ctx.dist_to_any_road(pos);
        if !main_roads.is_empty() && !(24.0..=260.0).contains(&road_d) {
            continue;
        }
        let fsize = [
            rng.range_f32(17.0, 19.5),
            rng.range_f32(8.5, 9.6),
            rng.range_f32(24.0, 28.0),
        ];
        let fyaw = rng.range_f32(0.0, TAU);
        let obb = Obb2 {
            center: pos,
            half_x: fsize[0] * 0.5,
            half_z: fsize[2] * 0.5,
            yaw: fyaw,
        };
        if !ctx.can_place_obb(&obb, 14.0, 6.0, 56.0, 0.14, None) {
            continue;
        }
        ctx.push_building(
            pos,
            fsize,
            fyaw,
            BuildingKind::FarmhouseBarn,
            WALL_PALETTES[rng.range_usize(WALL_PALETTES.len())],
            pick_roof(rng, true),
            2,
        );
        farm_centers.push(pos);

        let (fax, faz) = yaw_basis(fyaw);
        let drive_center = pos + fax * (fsize[0] * 0.5 + 14.0);
        let drive_obb = Obb2 {
            center: drive_center,
            half_x: 13.0,
            half_z: 14.0,
            yaw: fyaw,
        };
        if ctx.river_dist(drive_center) >= 50.0
            && ctx.clear_of_roads_obb(&drive_obb, 2.5)
        {
            ctx.plazas.push(PlazaRect {
                center: drive_center.to_array(),
                half_extents: [13.0, 14.0],
                yaw: fyaw,
                surface: PlazaSurface::GravelDrive,
            });
            // Optional farmyard courtyard shed on the opposite edge of the gravel apron.
            let shed_p = drive_center + fax * 9.0 - faz * 9.0;
            if ctx.can_place_prop(shed_p, 2.5, 1.5) {
                ctx.push_prop(
                    shed_p,
                    [4.2, 3.0, 6.0],
                    fyaw + FRAC_PI_2,
                    PropKind::CourtyardShed,
                    [0.74, 0.66, 0.54],
                );
            }
        }

        // 2–3 orchard trees beside the farmstead.
        let orchard_count = if rng.chance(0.5) { 3 } else { 2 };
        let mut orchard_placed = 0usize;
        for _ in 0..8 {
            if orchard_placed >= orchard_count {
                break;
            }
            let tp = pos
                - fax * rng.range_f32(fsize[0] * 0.5 + 7.0, fsize[0] * 0.5 + 19.0)
                + faz * rng.range_f32(-14.0, 14.0);
            if ctx.can_place_prop(tp, 3.0, 4.0) {
                let (tk, tscale, tint) = pick_garden_tree(rng);
                ctx.push_tree(tp, tscale * 0.92, rng.range_f32(0.0, TAU), tk, tint);
                orchard_placed += 1;
            }
        }

        // Cluster of 4–7 golden HayBale props out in the adjacent field!
        let bale_origin = pos
            + faz * (if rng.chance(0.5) { 1.0 } else { -1.0 } * rng.range_f32(28.0, 44.0))
            + fax * rng.range_f32(-18.0, 22.0);
        let bale_count = 4 + rng.range_usize(4); // 4..=7
        let mut placed_bales: Vec<Vec2> = Vec::with_capacity(bale_count);
        for _ in 0..(bale_count * 4) {
            if placed_bales.len() >= bale_count {
                break;
            }
            let bp = bale_origin
                + Vec2::new(rng.range_f32(-9.0, 9.0), rng.range_f32(-9.0, 9.0));
            if placed_bales.iter().any(|p| p.distance(bp) < 2.4) {
                continue;
            }
            if ctx.can_place_prop(bp, 3.0, 3.5) {
                let bs = rng.range_f32(0.95, 1.25);
                ctx.push_prop(
                    bp,
                    [bs, bs * rng.range_f32(0.9, 1.1), bs],
                    rng.range_f32(0.0, TAU),
                    PropKind::HayBale,
                    [
                        rng.range_f32(0.95, 1.05),
                        rng.range_f32(0.84, 0.96),
                        rng.range_f32(0.52, 0.64),
                    ],
                );
                placed_bales.push(bp);
            }
        }
    }

    // -------------------------------------------------------------------------
    // 5. Street Lamps along Ringstraße, Inner Gassen, and Main Roads in Core
    // -------------------------------------------------------------------------
    let mut lamp_side = 1.0f32;
    for &st_idx in &ring_street_indices {
        let pts = &town_streets[st_idx].points;
        let st_width = town_streets[st_idx].width;
        let st_len = polyline_length(pts);
        let mut s = 14.0f32;
        while s < st_len - 8.0 {
            if let Some((pt, tan)) = sample_polyline_at(pts, s) {
                let nrm = Vec2::new(-tan.y, tan.x);
                let lp = pt + nrm * (lamp_side * (st_width * 0.5 + 1.25));
                if ctx.river_dist(lp) >= 58.0 && ctx.can_place_prop(lp, 0.5, 0.35) {
                    ctx.push_prop(
                        lp,
                        [1.0, 1.0, 1.0],
                        dir_to_yaw(tan) + if lamp_side > 0.0 { 0.0 } else { PI },
                        PropKind::StreetLamp,
                        [0.24, 0.26, 0.28],
                    );
                }
                lamp_side = -lamp_side;
            }
            s += 38.0;
        }
    }

    for &st_idx in &lane_street_indices {
        let pts = &town_streets[st_idx].points;
        let st_width = town_streets[st_idx].width;
        let st_len = polyline_length(pts);
        let mut s = 10.0f32;
        while s < st_len - 6.0 {
            if let Some((pt, tan)) = sample_polyline_at(pts, s) {
                let nrm = Vec2::new(-tan.y, tan.x);
                let lp = pt + nrm * (lamp_side * (st_width * 0.5 + 0.95));
                if ctx.river_dist(lp) >= 58.0 && ctx.can_place_prop(lp, 0.45, 0.3) {
                    ctx.push_prop(
                        lp,
                        [1.0, 1.0, 1.0],
                        dir_to_yaw(tan) + if lamp_side > 0.0 { 0.0 } else { PI },
                        PropKind::StreetLamp,
                        [0.24, 0.26, 0.28],
                    );
                }
                lamp_side = -lamp_side;
            }
            s += 26.0;
        }
    }

    for road in main_roads {
        let sub_segs = clip_polyline_near_ring(&road.points, ring_center, base_ring_r * 1.05);
        for sub in sub_segs {
            let st_len = polyline_length(&sub);
            let mut s = 12.0f32;
            while s < st_len - 8.0 {
                if let Some((pt, tan)) = sample_polyline_at(&sub, s) {
                    if pt.distance(ring_center) < interior_max_r
                        && point_in_polygon(&ring_loop, pt)
                        && !markt_obb.contains_point(pt, 1.0)
                    {
                        let nrm = Vec2::new(-tan.y, tan.x);
                        let lp = pt + nrm * (lamp_side * (road.width * 0.5 + 1.15));
                        if ctx.river_dist(lp) >= 58.0 && ctx.can_place_prop(lp, 0.5, 0.35) {
                            ctx.push_prop(
                                lp,
                                [1.0, 1.0, 1.0],
                                dir_to_yaw(tan) + if lamp_side > 0.0 { 0.0 } else { PI },
                                PropKind::StreetLamp,
                                [0.24, 0.26, 0.28],
                            );
                        }
                        lamp_side = -lamp_side;
                    }
                }
                s += 34.0;
            }
        }
    }

    TownGenOutput {
        buildings: ctx.buildings,
        town_streets,
        plazas: ctx.plazas,
        props: ctx.props,
        town_trees: ctx.trees,
    }
}

#[derive(Clone, Copy)]
enum AltstadtSideMode {
    RingInnerOnly,
    RingOuterOnly,
    BothInsideRing,
}

fn clip_polyline_near_ring(pts: &[[f32; 2]], center: Vec2, radius: f32) -> Vec<Vec<[f32; 2]>> {
    let dense = resample_polyline(pts, 7.5);
    let mut out = Vec::new();
    let mut cur: Vec<[f32; 2]> = Vec::new();
    for pt in dense {
        if Vec2::from_array(pt).distance(center) <= radius {
            cur.push(pt);
        } else if !cur.is_empty() {
            if cur.len() >= 2 && polyline_length(&cur) >= 24.0 {
                out.push(std::mem::take(&mut cur));
            } else {
                cur.clear();
            }
        }
    }
    if cur.len() >= 2 && polyline_length(&cur) >= 24.0 {
        out.push(cur);
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn line_altstadt_street(
    ctx: &mut PlacementCtx<'_>,
    pts: &[[f32; 2]],
    st_width: f32,
    skip_road_idx: Option<usize>,
    ring_loop: &[[f32; 2]],
    ring_center: Vec2,
    max_r: f32,
    mode: AltstadtSideMode,
    tight_mode: bool,
    road_margin: f32,
    setback_range: (f32, f32),
    courtyard_candidates: &mut Vec<(Vec2, f32, Vec2)>,
    rng: &mut SimRng,
) {
    let st_len = polyline_length(pts);
    if st_len < 16.0 {
        return;
    }

    for side in [-1.0f32, 1.0f32] {
        let mut s = if tight_mode {
            rng.range_f32(1.5, 4.5)
        } else {
            rng.range_f32(4.0, 8.0)
        };
        let mut prev_d = 0.0f32;
        while s < st_len - 2.5 {
            if !tight_mode && !rng.chance(0.88) {
                s += rng.range_f32(8.0, 12.0);
                prev_d = 0.0;
                continue;
            }
            let Some((pt, tan_probe)) = sample_polyline_at(pts, s) else {
                break;
            };
            let nrm_probe = Vec2::new(-tan_probe.y, tan_probe.x);
            let side_probe = pt + nrm_probe * (side * 6.0);
            let side_ok = match mode {
                AltstadtSideMode::RingInnerOnly => point_in_polygon(ring_loop, side_probe),
                AltstadtSideMode::RingOuterOnly => !point_in_polygon(ring_loop, side_probe),
                AltstadtSideMode::BothInsideRing => {
                    point_in_polygon(ring_loop, pt) && pt.distance(ring_center) < max_r
                }
            };
            if !side_ok {
                s += 4.5;
                prev_d = 0.0;
                continue;
            }

            let near_junction = ctx.dist_to_other_road(pt, skip_road_idx) < 18.0;
            let (kind, w_base, h, d_base, garrison) = pick_altstadt_spec(rng, near_junction);

            if prev_d > 0.0 {
                let gap = if tight_mode {
                    rng.range_f32(0.05, 0.38)
                } else {
                    rng.range_f32(0.25, 1.15)
                };
                s += prev_d * 0.5 + gap + d_base * 0.5;
                if s >= st_len - 2.0 {
                    break;
                }
            } else {
                s += d_base * 0.5;
            }

            let base_sb = rng.range_f32(setback_range.0, setback_range.1);
            let facade_jitter = if tight_mode {
                rng.range_f32(-0.30, 0.45)
            } else {
                rng.range_f32(-0.20, 0.65)
            };
            let yaw_jitter = rng.range_f32(-0.022, 0.022);
            let bldg_gap = if tight_mode { 0.12 } else { 0.35 };

            let mut placed = false;
            let d_scales: &[f32] = if tight_mode { &[1.0, 0.82, 0.68] } else { &[1.0, 0.86] };
            let bumps: &[f32] = if tight_mode { &[0.0, 0.8, 1.8, 3.0] } else { &[0.0, 1.4, 2.8] };
            let sb_nudges: &[f32] = if tight_mode { &[0.0, 0.65] } else { &[0.0] };

            'try_place: for &d_sc in d_scales {
                let d_try = (d_base * d_sc).max(6.6);
                let w_try = if d_sc < 0.8 { (w_base * 0.84).max(6.8) } else { w_base };
                for &sb_nudge in sb_nudges {
                    let setback = st_width * 0.5 + w_try * 0.5 + base_sb + facade_jitter + sb_nudge;
                    for &bump in bumps {
                        let bs = s + bump;
                        if bs >= st_len - 2.0 {
                            continue;
                        }
                        let Some((bp, bt)) = sample_polyline_at(pts, bs) else {
                            continue;
                        };
                        let bn = Vec2::new(-bt.y, bt.x);
                        let bpos = bp + bn * (side * setback);
                        let pos_ok = match mode {
                            AltstadtSideMode::RingInnerOnly => point_in_polygon(ring_loop, bpos),
                            AltstadtSideMode::RingOuterOnly => !point_in_polygon(ring_loop, bpos),
                            AltstadtSideMode::BothInsideRing => {
                                point_in_polygon(ring_loop, bpos)
                                    && bpos.distance(ring_center) < max_r
                            }
                        };
                        if !pos_ok {
                            continue;
                        }
                        let byaw =
                            dir_to_yaw(bt) + if side > 0.0 { 0.0 } else { PI } + yaw_jitter;
                        let bobb = Obb2 {
                            center: bpos,
                            half_x: w_try * 0.5,
                            half_z: d_try * 0.5,
                            yaw: byaw,
                        };
                        if ctx.can_place_obb(&bobb, bldg_gap, road_margin, 58.0, 0.22, None) {
                            let wall = jitter_color(
                                if kind == BuildingKind::FachwerkHouse {
                                    FACHWERK_WALLS[rng.range_usize(FACHWERK_WALLS.len())]
                                } else {
                                    WALL_PALETTES[rng.range_usize(WALL_PALETTES.len())]
                                },
                                rng,
                                0.035,
                            );
                            let roof = jitter_color(
                                pick_roof(rng, kind == BuildingKind::FachwerkHouse),
                                rng,
                                0.025,
                            );
                            ctx.push_building(
                                bpos,
                                [w_try, h, d_try],
                                byaw,
                                kind,
                                wall,
                                roof,
                                garrison,
                            );
                            if matches!(mode, AltstadtSideMode::RingInnerOnly | AltstadtSideMode::BothInsideRing)
                                && rng.chance(0.55)
                            {
                                let rear_dir = bn * side;
                                courtyard_candidates.push((
                                    bpos + rear_dir * (w_try * 0.5 + 0.5),
                                    byaw,
                                    rear_dir,
                                ));
                            }
                            s = bs;
                            prev_d = d_try;
                            placed = true;
                            break 'try_place;
                        }
                    }
                }
            }

            if !placed {
                s += if tight_mode { 2.8 } else { 5.5 };
                prev_d = 0.0;
            }
        }
    }
}

fn pick_altstadt_spec(rng: &mut SimRng, favor_corner: bool) -> (BuildingKind, f32, f32, f32, u8) {
    let roll = rng.next_f32();
    let corner_thresh = if favor_corner { 0.42 } else { 0.18 };
    if roll < corner_thresh {
        (
            BuildingKind::CornerTownhouse,
            rng.range_f32(10.6, 12.8),
            rng.range_f32(12.6, 16.4),
            rng.range_f32(10.6, 13.4),
            3,
        )
    } else if roll < corner_thresh + 0.42 {
        (
            BuildingKind::AltstadtRowhouse,
            rng.range_f32(8.8, 11.2),
            rng.range_f32(9.8, 14.0),
            rng.range_f32(8.2, 11.0),
            2,
        )
    } else {
        (
            BuildingKind::FachwerkHouse,
            rng.range_f32(8.4, 10.6),
            rng.range_f32(9.0, 12.6),
            rng.range_f32(8.0, 10.6),
            2,
        )
    }
}

fn nearest_point_on_streets(
    streets: &[RoadSegment],
    indices: &[usize],
    target: Vec2,
) -> Option<Vec2> {
    let mut best_d = f32::INFINITY;
    let mut best_p = None;
    for &idx in indices {
        let pts = &streets[idx].points;
        let (d, t) = distance_to_polyline(pts, target);
        if d < best_d {
            best_d = d;
            best_p = sample_polyline_param(pts, t).map(|(p, _)| p);
        }
    }
    best_p
}

#[allow(clippy::too_many_arguments)]
fn decorate_suburban_lot(
    ctx: &mut PlacementCtx<'_>,
    house_pos: Vec2,
    house_wd: [f32; 2],
    house_yaw: f32,
    away_from_road: Vec2,
    street_tan: Vec2,
    rng: &mut SimRng,
) {
    let [w, d] = house_wd;
    let front_dist = w * 0.5 + 5.8;
    let front_center = house_pos - away_from_road * front_dist;
    let lot_half_z = d * 0.5 + rng.range_f32(4.2, 6.0);
    let lot_back_dist = w * 0.5 + rng.range_f32(9.0, 12.5);
    let tan_yaw = dir_to_yaw(street_tan);
    let nrm_yaw = dir_to_yaw(away_from_road);

    // Small GravelDrive connecting house flank toward the street edge.
    let drive_side = if rng.chance(0.5) { 1.0 } else { -1.0 };
    let drive_center = house_pos - away_from_road * (w * 0.5 + 3.2) + street_tan * (drive_side * (d * 0.5 + 2.2));
    let drive_obb = Obb2 {
        center: drive_center,
        half_x: 2.3,
        half_z: 4.5,
        yaw: nrm_yaw,
    };
    if ctx.river_dist(drive_center) >= 46.0
        && ctx.clear_of_roads_point(drive_center, 2.4)
        && ctx.plazas.iter().all(|pl| !drive_obb.overlaps_with_gap(&Obb2::from_plaza(pl), 0.5))
    {
        ctx.plazas.push(PlazaRect {
            center: drive_center.to_array(),
            half_extents: [2.3, 4.5],
            yaw: nrm_yaw,
            surface: PlazaSurface::GravelDrive,
        });
    }

    // Lot-line GardenHedge or StoneWall along front border (leaving driveway gap!) & side edges.
    let use_hedge = rng.chance(0.70);
    let (lot_kind, thick, height, tint) = if use_hedge {
        (
            PropKind::GardenHedge,
            rng.range_f32(0.95, 1.15),
            rng.range_f32(1.30, 1.60),
            [
                rng.range_f32(0.78, 0.96),
                rng.range_f32(0.88, 1.05),
                rng.range_f32(0.72, 0.88),
            ],
        )
    } else {
        (
            PropKind::StoneWall,
            rng.range_f32(0.55, 0.72),
            rng.range_f32(1.15, 1.45),
            [
                rng.range_f32(0.78, 0.90),
                rng.range_f32(0.76, 0.87),
                rng.range_f32(0.72, 0.82),
            ],
        )
    };

    // Front lot-line segment on the non-driveway side (verify midpoint and both ends clear).
    let front_seg_len = (d + 3.0).clamp(6.0, 14.0);
    let front_seg_pos = front_center - street_tan * (drive_side * 2.2);
    let front_end_a = front_seg_pos - street_tan * (front_seg_len * 0.5);
    let front_end_b = front_seg_pos + street_tan * (front_seg_len * 0.5);
    if ctx.can_place_prop(front_seg_pos, 1.6, 1.2)
        && ctx.can_place_prop(front_end_a, 1.4, 0.8)
        && ctx.can_place_prop(front_end_b, 1.4, 0.8)
    {
        ctx.push_prop(front_seg_pos, [thick, height, front_seg_len], tan_yaw, lot_kind, tint);
    }
    // Side lot lines framing the garden (verify midpoint and both ends clear).
    let side_len = (w + 10.0).clamp(11.0, 20.0);
    for s_dir in [-1.0f32, 1.0f32] {
        let sp = house_pos + street_tan * (s_dir * lot_half_z) + away_from_road * 2.5;
        let side_end_a = sp - away_from_road * (side_len * 0.5);
        let side_end_b = sp + away_from_road * (side_len * 0.5);
        if ctx.can_place_prop(sp, 2.0, 1.4)
            && ctx.can_place_prop(side_end_a, 1.6, 0.8)
            && ctx.can_place_prop(side_end_b, 1.6, 0.8)
        {
            ctx.push_prop(sp, [thick, height, side_len], nrm_yaw, lot_kind, tint);
        }
    }

    // Backyard CourtyardShed (~55% chance).
    if rng.chance(0.55) {
        let shed_pos = house_pos
            + away_from_road * (lot_back_dist - 1.5)
            - street_tan * (drive_side * (d * 0.25 + rng.range_f32(0.0, 2.0)));
        if ctx.can_place_prop(shed_pos, 2.6, 2.0) {
            ctx.push_prop(
                shed_pos,
                [
                    rng.range_f32(3.4, 4.4),
                    rng.range_f32(2.6, 3.1),
                    rng.range_f32(4.2, 5.6),
                ],
                house_yaw,
                PropKind::CourtyardShed,
                [
                    rng.range_f32(0.72, 0.88),
                    rng.range_f32(0.66, 0.80),
                    rng.range_f32(0.56, 0.70),
                ],
            );
        }
    }

    // 1–3 garden Oak/Birch trees in back/side corners.
    let tree_count = 1 + rng.range_usize(3);
    for k in 0..tree_count {
        let lat_s = if k % 2 == 0 { 1.0 } else { -1.0 };
        let tp = house_pos
            + away_from_road * rng.range_f32(w * 0.5 + 3.5, lot_back_dist + 3.5)
            + street_tan * (lat_s * rng.range_f32(d * 0.22, lot_half_z - 1.2));
        if ctx.can_place_prop(tp, 2.8, 3.0) {
            let (tk, tscale, tint) = pick_garden_tree(rng);
            ctx.push_tree(tp, tscale * 0.90, rng.range_f32(0.0, TAU), tk, tint);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{MapGenConfig, generate_central_europe};

    #[test]
    fn altstadt_density_and_safety_invariants() {
        for &(seed, size_m, town_size) in &[
            (202601u64, 2048.0f32, 0.9f32),
            (19890427, 4096.0, 1.0),
            (424242, 4096.0, 1.0),
            (777777, 4096.0, 1.0),
            (999001, 2048.0, 0.45),
        ] {
            let cfg = MapGenConfig {
                seed,
                size_m,
                height_res: 257,
                surface_res: 512,
                hilliness: 1.0,
                forest_density: 0.55,
                town_size,
                river_enabled: true,
                biome: warsim_core::Biome::CentralEuropeSummer,
                map_type: warsim_core::MapType::RiverValley,
            };
            let map = generate_central_europe(&cfg);
            let rv = RiverProfile::generate(cfg.size_m, cfg.seed);

            // Exclude optional hilltop ruin at the end if any.
            let town_bldgs: Vec<&Building> = map
                .buildings
                .iter()
                .filter(|b| b.kind != BuildingKind::HilltopRuin)
                .collect();

            let obbs: Vec<Obb2> = town_bldgs
                .iter()
                .map(|b| Obb2 {
                    center: Vec2::new(b.pos[0], b.pos[2]),
                    half_x: b.size[0] * 0.5,
                    half_z: b.size[2] * 0.5,
                    yaw: b.yaw,
                })
                .collect();

            // 1. Zero building-building overlap.
            for i in 0..obbs.len() {
                for j in (i + 1)..obbs.len() {
                    assert!(
                        !obbs[i].overlaps_with_gap(&obbs[j], 0.0),
                        "seed={seed}: buildings {i} ({:?}) and {j} ({:?}) overlap!",
                        town_bldgs[i].kind,
                        town_bldgs[j].kind
                    );
                }
            }

            // 2. Zero building-road overlap.
            let ctx = PlacementCtx::new(
                Some(&rv),
                &map.heights,
                map.height_res,
                map.size_m,
                map.roads.clone(),
            );
            for (i, obb) in obbs.iter().enumerate() {
                assert!(
                    ctx.clear_of_roads_obb(obb, 0.0),
                    "seed={seed}: building {i} ({:?}) overlaps a road!",
                    town_bldgs[i].kind
                );
            }

            // 3. River bank safety sb >= 58.0 for all buildings & >= 60.0 for all town streets.
            for (i, obb) in obbs.iter().enumerate() {
                let sb_c = rv.query(obb.center.x, obb.center.y).0;
                assert!(
                    sb_c >= 58.0,
                    "seed={seed}: building {i} center sb={sb_c} < 58.0"
                );
                for corner in obb.corners() {
                    let sb = rv.query(corner.x, corner.y).0;
                    assert!(
                        sb >= 58.0,
                        "seed={seed}: building {i} corner sb={sb} < 58.0"
                    );
                }
            }
            let town_streets = &map.roads[4..];
            for (si, st) in town_streets.iter().enumerate() {
                for pt in &st.points {
                    let sb = rv.query(pt[0], pt[1]).0;
                    assert!(
                        sb >= 60.0,
                        "seed={seed}: town street {si} point {:?} sb={sb} < 60.0",
                        pt
                    );
                }
            }

            // 4. Marktplatz stays open around Fountain/Church/Rathaus.
            let markt_obb = Obb2::from_plaza(&map.plazas[0]);
            for (i, obb) in obbs.iter().enumerate() {
                assert!(
                    !obb.overlaps_with_gap(&markt_obb, 0.0),
                    "seed={seed}: building {i} ({:?}) intrudes into Marktplatz!",
                    town_bldgs[i].kind
                );
            }

            let lane_count = town_streets.iter().filter(|r| r.width <= 6.4).count();
            let narrow_gassen = town_streets
                .iter()
                .filter(|r| r.width >= 5.5 && r.width <= 6.39)
                .count();
            let altstadt_count = town_bldgs
                .iter()
                .filter(|b| {
                    matches!(
                        b.kind,
                        BuildingKind::AltstadtRowhouse
                            | BuildingKind::FachwerkHouse
                            | BuildingKind::CornerTownhouse
                    )
                })
                .count();
            let cobble_plazas = map
                .plazas
                .iter()
                .filter(|p| p.surface == PlazaSurface::Cobblestone)
                .count();
            let gravel_plazas = map
                .plazas
                .iter()
                .filter(|p| p.surface == PlazaSurface::GravelDrive)
                .count();
            let sheds = map
                .props
                .iter()
                .filter(|p| p.kind == PropKind::CourtyardShed)
                .count();
            let walls = map
                .props
                .iter()
                .filter(|p| p.kind == PropKind::StoneWall)
                .count();
            let hedges = map
                .props
                .iter()
                .filter(|p| p.kind == PropKind::GardenHedge)
                .count();
            let lamps = map
                .props
                .iter()
                .filter(|p| p.kind == PropKind::StreetLamp)
                .count();

            let courtyard_trees = map
                .trees
                .iter()
                .filter(|t| matches!(t.kind, TreeKind::Oak | TreeKind::Beech))
                .filter(|t| {
                    Vec2::new(t.pos[0], t.pos[2]).distance(Vec2::from_array(map.town_center)) < 200.0
                })
                .count();

            println!(
                "seed={seed} town_size={town_size}: total_bldgs={} altstadt={} streets={} (narrow_gassen={} <=6.4={}) plazas={} (cobble={} gravel={}) sheds={} walls={} hedges={} lamps={} core_oak_beech={}",
                town_bldgs.len(),
                altstadt_count,
                town_streets.len(),
                narrow_gassen,
                lane_count,
                map.plazas.len(),
                cobble_plazas,
                gravel_plazas,
                sheds,
                walls,
                hedges,
                lamps,
                courtyard_trees
            );
        }
    }
}
