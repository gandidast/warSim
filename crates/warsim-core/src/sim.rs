use std::cmp::Ordering;
use std::collections::BinaryHeap;
use std::f32::consts::{PI, SQRT_2};

use crate::ai::AiBrainState;
use crate::los::{check_los, check_los_damaged, BuildingGrid, LosResult};
use crate::map::{Building, BuildingKind, MapData, TerrainKind};
use crate::nation::{NationCatalog, NationConfig, NationId, UnitArchetype, UnitRole};
use crate::net_types::{NetUnit, NetWorldSnapshot, PlayerCommand};
use crate::rng::SimRng;
use crate::roster::{TeamRoster, builtin_presets_for};
use crate::sim_types::{
    is_on_any_bridge_deck, is_on_any_bridge_or_ramp, is_on_bridge_deck, player_color,
    sample_walkable_y, sample_walkable_y_with_temp, AiDifficulty, BattleOutcome, BattleScale,
    BattleStats, CaptureZone, CaptureZoneId, CombatLogEntry, CommanderStance, CommanderTaskforce,
    CounterBatteryPing, ExplosionEvent, ExplosionKind, FireRule, FormationKind, JetMission,
    MAX_PLAYERS, MatchRules, Minefield, MissionMode, MoraleState, OrderMoveMode, Platoon,
    PlatoonId, PlayerId, PlayerSlotConfig, Projectile, ProjectileKind, ReconDrone, SimHudView,
    SimPlayerState, SimUnit, SmokeCloud, TaskforceId, TechTreeState, TechUpgradeId, TempBridge,
    UnitId, UnitOrder, WeatherKind, WeatherPreference,
};
use crate::map::HomebaseSite;

const NAV_GRID_RES: usize = 512;
const ASTAR_MAX_EXPANDED: usize = 64000;
const BGRID_DIM: usize = 64;
const HEURISTIC_WEIGHT: f32 = 1.18;
const SPOTTING_INTERVAL_SEC: f32 = 0.25;
const SUPPLY_INTERVAL_SEC: f32 = 0.5;
const COMMANDER_INTERVAL_SEC: f32 = 1.2;
const VEHICLE_BUILDING_PAD_M: f32 = 2.2;
const FORMATION_SPACING_M: f32 = 18.0;
const MAX_COMBAT_LOG: usize = 60;
const BASE_START_CP: f32 = 250.0;
const MAX_TASKFORCE_UNITS: usize = 16;

/// Impact arc relative to the target hull's forward `+Z` facing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ArmorArc {
    Front,
    Side,
    Rear,
    Top,
}

#[derive(Clone, Copy, Debug)]
struct OpenNode {
    f_score: f32,
    idx: usize,
}

impl PartialEq for OpenNode {
    fn eq(&self, other: &Self) -> bool {
        self.f_score.to_bits() == other.f_score.to_bits() && self.idx == other.idx
    }
}

impl Eq for OpenNode {}

impl Ord for OpenNode {
    fn cmp(&self, other: &Self) -> Ordering {
        // Reverse order for min-heap behavior; break ties deterministically by cell index.
        other
            .f_score
            .total_cmp(&self.f_score)
            .then_with(|| other.idx.cmp(&self.idx))
    }
}

impl PartialOrd for OpenNode {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Geometric descriptor of a bridge for approach-gate routing, centerline snapping, and single-file crossing.
#[derive(Clone, Copy, Debug)]
pub struct BridgeNav {
    pub start: [f32; 2],
    pub end: [f32; 2],
    pub mid: [f32; 2],
    pub dir: [f32; 2],
    pub right: [f32; 2],
    pub len: f32,
    pub half_w: f32,
    pub approach_a: [f32; 2],
    pub approach_b: [f32; 2],
}

impl BridgeNav {
    #[inline]
    fn local_coords(&self, xz: [f32; 2]) -> (f32, f32) {
        let rx = xz[0] - self.mid[0];
        let rz = xz[1] - self.mid[1];
        let along = rx * self.dir[0] + rz * self.dir[1];
        let across = rx * self.right[0] + rz * self.right[1];
        (along, across)
    }

    #[inline]
    fn is_on_or_near(&self, xz: [f32; 2], pad_along: f32, pad_across: f32) -> bool {
        let (along, across) = self.local_coords(xz);
        along.abs() <= self.len * 0.5 + pad_along && across.abs() <= self.half_w + pad_across
    }
}

/// Movement domain layer for `NavGrid` A* queries.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NavMode {
    Vehicle,
    Infantry,
    Amphibious,
}

/// Precomputed 512×512 navigation cost grid with 8-connected A* pathfinding, smoothing,
/// and spatial building index for hard vehicle-OBB collision checks.
#[derive(Clone, Debug)]
pub struct NavGrid {
    pub res: usize,
    pub cell_size: f32,
    pub size_m: f32,
    pub veh_cost: Vec<f32>,
    pub inf_cost: Vec<f32>,
    pub amphib_cost: Vec<f32>,
    pub veh_exterior_connected: Vec<bool>,
    bridges: Vec<BridgeNav>,
    building_cell_size: f32,
    building_cells: Vec<Vec<usize>>,
    building_obbs: Vec<([f32; 2], [f32; 2], f32)>,
    indexed_building_count: usize,
}

impl NavGrid {
    pub fn build(map: &MapData) -> Self {
        let res = NAV_GRID_RES;
        let size_m = map.size_m.max(1.0);
        let cell_size = size_m / res as f32;
        let count = res * res;
        let mut veh_cost = vec![1.0f32; count];
        let mut inf_cost = vec![1.0f32; count];

        // Build fast 64×64 spatial index for building OBB overlap & collision queries.
        let building_cell_size = (size_m / BGRID_DIM as f32).max(1.0);
        let mut building_cells = vec![Vec::new(); BGRID_DIM * BGRID_DIM];
        let mut building_obbs = Vec::with_capacity(map.buildings.len());
        let idx_pad = 2.6f32;
        for (bi, b) in map.buildings.iter().enumerate() {
            building_obbs.push(([b.pos[0], b.pos[2]], [b.size[0] * 0.5, b.size[2] * 0.5], b.yaw));
            let half = b.aabb_half_extents_xz();
            let min_cx = ((b.pos[0] - half[0] - idx_pad) / building_cell_size)
                .floor()
                .clamp(0.0, (BGRID_DIM - 1) as f32) as usize;
            let max_cx = ((b.pos[0] + half[0] + idx_pad) / building_cell_size)
                .floor()
                .clamp(0.0, (BGRID_DIM - 1) as f32) as usize;
            let min_cz = ((b.pos[2] - half[1] - idx_pad) / building_cell_size)
                .floor()
                .clamp(0.0, (BGRID_DIM - 1) as f32) as usize;
            let max_cz = ((b.pos[2] + half[1] + idx_pad) / building_cell_size)
                .floor()
                .clamp(0.0, (BGRID_DIM - 1) as f32) as usize;
            for cz in min_cz..=max_cz {
                for cx in min_cx..=max_cx {
                    building_cells[cz * BGRID_DIM + cx].push(bi);
                }
            }
        }
        let indexed_building_count = map.buildings.len();

        // (a) Terrain / water / slopes.
        for cz in 0..res {
            let z = (cz as f32 + 0.5) * cell_size;
            for cx in 0..res {
                let x = (cx as f32 + 0.5) * cell_size;
                let idx = cz * res + cx;

                if is_on_bridge_deck(map, x, z).is_some() {
                    veh_cost[idx] = 0.60;
                    inf_cost[idx] = 0.60;
                    continue;
                }

                let h = map.sample_height(x, z);
                let sidx = map.surface_index(x, z);
                let terrain = map.terrain_kind[sidx];
                let road_mask = map.road_mask[sidx];

                let is_water = h < map.water_level + 0.05
                    || (terrain == TerrainKind::RiverBed && h < map.water_level + 0.12);
                if is_water {
                    veh_cost[idx] = f32::INFINITY;
                    inf_cost[idx] = f32::INFINITY;
                    continue;
                }

                let (mut vc, mut ic): (f32, f32) = match terrain {
                    TerrainKind::AsphaltRoad | TerrainKind::BridgeDeck => (0.48, 0.48),
                    TerrainKind::DirtTrack => (0.72, 0.72),
                    TerrainKind::ForestFloor => (1.8, 1.15),
                    TerrainKind::GrassMeadow
                    | TerrainKind::CropField
                    | TerrainKind::PlowedSoil
                    | TerrainKind::UrbanPavement => (1.0, 1.0),
                    TerrainKind::RockSlope => (1.25, 1.15),
                    TerrainKind::RiverBed => (1.2, 1.1),
                };

                if road_mask >= 128 {
                    vc = vc.min(0.48);
                    ic = ic.min(0.48);
                } else if road_mask > 24 {
                    vc = vc.min(0.72);
                    ic = ic.min(0.72);
                }

                let n = map.sample_normal(x, z);
                let ny = n[1].clamp(0.001, 1.0);
                let slope = (n[0] * n[0] + n[2] * n[2]).sqrt() / ny;
                let on_road = road_mask > 24
                    || matches!(
                        terrain,
                        TerrainKind::AsphaltRoad | TerrainKind::DirtTrack | TerrainKind::BridgeDeck
                    );
                let max_veh_slope = if on_road { 0.95 } else { 0.48 };
                if slope > max_veh_slope {
                    vc = f32::INFINITY;
                } else if slope > 0.25 && vc.is_finite() {
                    vc *= 1.0 + (slope - 0.25) * 1.4;
                }
                if slope > 0.70 {
                    ic = f32::INFINITY;
                } else if slope > 0.35 && ic.is_finite() {
                    ic *= 1.0 + (slope - 0.35) * 1.1;
                }

                veh_cost[idx] = vc;
                inf_cost[idx] = ic;
            }
        }

        // (b) Broad roads & plazas BEFORE strict building OBB blocking so road carving never overwrites buildings.
        for road in &map.roads {
            let half_w = (road.width * 0.5 + 3.5).max(8.0);
            let r_cost = if road.is_asphalt { 0.48 } else { 0.72 };
            for seg in road.points.windows(2) {
                let dx = seg[1][0] - seg[0][0];
                let dz = seg[1][1] - seg[0][1];
                let len = (dx * dx + dz * dz).sqrt();
                let steps = (len / 4.0).ceil().max(1.0) as usize;
                let nx_dir = if len > 0.01 { -dz / len } else { 0.0 };
                let nz_dir = if len > 0.01 { dx / len } else { 1.0 };
                let w_steps = ((half_w * 2.0) / 4.0).ceil().max(2.0) as usize;
                for ia in 0..=steps {
                    let t = ia as f32 / steps as f32;
                    let bx = seg[0][0] + dx * t;
                    let bz = seg[0][1] + dz * t;
                    for iw in 0..=w_steps {
                        let w = -half_w + (iw as f32 / w_steps as f32) * (half_w * 2.0);
                        let x = bx + nx_dir * w;
                        let z = bz + nz_dir * w;
                        if x < 0.0 || z < 0.0 || x >= size_m || z >= size_m {
                            continue;
                        }
                        if map.sample_height(x, z) < map.water_level + 0.05
                            && is_on_bridge_deck(map, x, z).is_none()
                        {
                            continue;
                        }
                        let cx = (x / cell_size).floor().clamp(0.0, (res - 1) as f32) as usize;
                        let cz = (z / cell_size).floor().clamp(0.0, (res - 1) as f32) as usize;
                        let idx = cz * res + cx;
                        veh_cost[idx] = veh_cost[idx].min(r_cost);
                        inf_cost[idx] = inf_cost[idx].min(r_cost);
                    }
                }
            }
        }

        for plaza in &map.plazas {
            let hx = plaza.half_extents[0];
            let hz = plaza.half_extents[1];
            let bound = (hx * hx + hz * hz).sqrt();
            let c = plaza.yaw.cos();
            let s = plaza.yaw.sin();
            let min_cx = ((plaza.center[0] - bound) / cell_size)
                .floor()
                .clamp(0.0, (res - 1) as f32) as usize;
            let max_cx = ((plaza.center[0] + bound) / cell_size)
                .floor()
                .clamp(0.0, (res - 1) as f32) as usize;
            let min_cz = ((plaza.center[1] - bound) / cell_size)
                .floor()
                .clamp(0.0, (res - 1) as f32) as usize;
            let max_cz = ((plaza.center[1] + bound) / cell_size)
                .floor()
                .clamp(0.0, (res - 1) as f32) as usize;
            for cz in min_cz..=max_cz {
                let z = (cz as f32 + 0.5) * cell_size;
                for cx in min_cx..=max_cx {
                    let x = (cx as f32 + 0.5) * cell_size;
                    let dx = x - plaza.center[0];
                    let dz = z - plaza.center[1];
                    let lx = dx * c - dz * s;
                    let lz = dx * s + dz * c;
                    if lx.abs() <= hx
                        && lz.abs() <= hz
                        && map.sample_height(x, z) >= map.water_level + 0.05
                    {
                        let idx = cz * res + cx;
                        veh_cost[idx] = veh_cost[idx].min(0.75);
                        inf_cost[idx] = inf_cost[idx].min(0.75);
                    }
                }
            }
        }

        // (c) Strict map.buildings OBBs (pad = VEHICLE_BUILDING_PAD_M so A* matches hard collision!).
        let veh_pad = VEHICLE_BUILDING_PAD_M;
        for b in &map.buildings {
            let half = b.aabb_half_extents_xz();
            let min_cx = ((b.pos[0] - half[0] - veh_pad) / cell_size)
                .floor()
                .clamp(0.0, (res - 1) as f32) as usize;
            let max_cx = ((b.pos[0] + half[0] + veh_pad) / cell_size)
                .floor()
                .clamp(0.0, (res - 1) as f32) as usize;
            let min_cz = ((b.pos[2] - half[1] - veh_pad) / cell_size)
                .floor()
                .clamp(0.0, (res - 1) as f32) as usize;
            let max_cz = ((b.pos[2] + half[1] + veh_pad) / cell_size)
                .floor()
                .clamp(0.0, (res - 1) as f32) as usize;

            for cz in min_cz..=max_cz {
                let z = (cz as f32 + 0.5) * cell_size;
                for cx in min_cx..=max_cx {
                    let x = (cx as f32 + 0.5) * cell_size;
                    if point_in_building_xz(b, x, z, veh_pad) {
                        let idx = cz * res + cx;
                        veh_cost[idx] = f32::INFINITY;
                        if inf_cost[idx].is_finite() {
                            inf_cost[idx] = inf_cost[idx].max(1.5);
                        } else {
                            inf_cost[idx] = 1.5;
                        }
                    }
                }
            }
        }

        // (d) Narrow road centerlines ONLY on cells where NO building OBB overlaps (pad = 1.4).
        for road in &map.roads {
            let half_w = (road.width * 0.35).min(3.2);
            let r_cost = if road.is_asphalt { 0.48 } else { 0.72 };
            for seg in road.points.windows(2) {
                let dx = seg[1][0] - seg[0][0];
                let dz = seg[1][1] - seg[0][1];
                let len = (dx * dx + dz * dz).sqrt();
                let steps = (len / 2.5).ceil().max(1.0) as usize;
                let nx_dir = if len > 0.01 { -dz / len } else { 0.0 };
                let nz_dir = if len > 0.01 { dx / len } else { 1.0 };
                let w_steps = ((half_w * 2.0) / 2.0).ceil().max(2.0) as usize;
                for ia in 0..=steps {
                    let t = ia as f32 / steps as f32;
                    let bx = seg[0][0] + dx * t;
                    let bz = seg[0][1] + dz * t;
                    for iw in 0..=w_steps {
                        let w = -half_w + (iw as f32 / w_steps as f32) * (half_w * 2.0);
                        let x = bx + nx_dir * w;
                        let z = bz + nz_dir * w;
                        if x < 0.0 || z < 0.0 || x >= size_m || z >= size_m {
                            continue;
                        }
                        if map.sample_height(x, z) < map.water_level + 0.05
                            && is_on_bridge_deck(map, x, z).is_none()
                        {
                            continue;
                        }
                        let cx = (x / cell_size).floor().clamp(0.0, (res - 1) as f32) as usize;
                        let cz = (z / cell_size).floor().clamp(0.0, (res - 1) as f32) as usize;
                        let cell_x = (cx as f32 + 0.5) * cell_size;
                        let cell_z = (cz as f32 + 0.5) * cell_size;
                        if bgrid_overlaps_xz(
                            &building_cells,
                            building_cell_size,
                            &map.buildings,
                            cell_x,
                            cell_z,
                            VEHICLE_BUILDING_PAD_M,
                        ) || bgrid_overlaps_xz(
                            &building_cells,
                            building_cell_size,
                            &map.buildings,
                            x,
                            z,
                            VEHICLE_BUILDING_PAD_M,
                        ) {
                            continue;
                        }
                        let idx = cz * res + cx;
                        veh_cost[idx] = veh_cost[idx].min(r_cost);
                        inf_cost[idx] = inf_cost[idx].min(r_cost);
                    }
                }
            }
        }

        // (e) Bridges + aligned approach ramps LAST so both banks connect cleanly without overhanging water.
        let mut bridges_nav: Vec<BridgeNav> = Vec::new();
        for br in &map.bridges {
            let dx = br.end[0] - br.start[0];
            let dz = br.end[1] - br.start[1];
            let len = (dx * dx + dz * dz).sqrt();
            if len < 0.5 {
                continue;
            }
            let dir_x = dx / len;
            let dir_z = dz / len;
            let right_x = -dir_z;
            let right_z = dir_x;
            let mid = [0.5 * (br.start[0] + br.end[0]), 0.5 * (br.start[1] + br.end[1])];

            let step = (cell_size * 0.35).clamp(1.8, 3.0);
            // Deck body matching bridge width with generous abutment overlap so angled decks never disconnect.
            let deck_half_w = (br.width * 0.5 + 2.4).max(cell_size * 0.78);
            let along_deck_steps = ((len + 24.0) / step).ceil().max(1.0) as usize;
            let across_deck_steps = ((deck_half_w * 2.0) / step).ceil().max(2.0) as usize;
            for ia in 0..=along_deck_steps {
                let s = -12.0 + (ia as f32 / along_deck_steps as f32) * (len + 24.0);
                for iw in 0..=across_deck_steps {
                    let w = -deck_half_w + (iw as f32 / across_deck_steps as f32) * (deck_half_w * 2.0);
                    let x = br.start[0] + dir_x * s + right_x * w;
                    let z = br.start[1] + dir_z * s + right_z * w;
                    if x < 0.0 || z < 0.0 || x >= size_m || z >= size_m {
                        continue;
                    }
                    let cx = (x / cell_size).floor().clamp(0.0, (res - 1) as f32) as usize;
                    let cz = (z / cell_size).floor().clamp(0.0, (res - 1) as f32) as usize;
                    let idx = cz * res + cx;
                    // Extra-low cost on centerline so A* naturally hugs the middle of the deck.
                    let c = if w.abs() <= cell_size * 0.55 { 0.38 } else { 0.80 };
                    veh_cost[idx] = veh_cost[idx].min(c).max(0.38);
                    inf_cost[idx] = inf_cost[idx].min(c).max(0.38);
                }
            }

            // Wide dry-land approach ramps connecting both abutments seamlessly, NEVER carving through buildings!
            let ramp_half_w = br.width * 0.5 + 8.5;
            let across_ramp_steps = ((ramp_half_w * 2.0) / step).ceil().max(2.0) as usize;
            for (s0, s1) in [(-42.0f32, -6.0f32), (len + 6.0, len + 42.0)] {
                let r_steps = ((s1 - s0) / step).ceil().max(1.0) as usize;
                for ia in 0..=r_steps {
                    let s = s0 + (ia as f32 / r_steps as f32) * (s1 - s0);
                    for iw in 0..=across_ramp_steps {
                        let w = -ramp_half_w + (iw as f32 / across_ramp_steps as f32) * (ramp_half_w * 2.0);
                        let x = br.start[0] + dir_x * s + right_x * w;
                        let z = br.start[1] + dir_z * s + right_z * w;
                        if x < 0.0 || z < 0.0 || x >= size_m || z >= size_m {
                            continue;
                        }
                        if map.sample_height(x, z) < map.water_level + 0.05 {
                            continue;
                        }
                        if bgrid_overlaps_xz(
                            &building_cells,
                            building_cell_size,
                            &map.buildings,
                            x,
                            z,
                            1.5,
                        ) {
                            continue;
                        }
                        let cx = (x / cell_size).floor().clamp(0.0, (res - 1) as f32) as usize;
                        let cz = (z / cell_size).floor().clamp(0.0, (res - 1) as f32) as usize;
                        let idx = cz * res + cx;
                        let c = if w.abs() <= br.width * 0.5 { 0.42 } else { 0.50 };
                        veh_cost[idx] = c;
                        inf_cost[idx] = c;
                    }
                }
            }

            // Pick guaranteed passable, dry, building-free approach points AFTER stamping ramps.
            let find_approach = |sign: f32, anchor: [f32; 2]| -> [f32; 2] {
                for dist_off in [24.0f32, 18.0, 32.0, 40.0, 14.0] {
                    for lat_off in [0.0f32, 6.0, -6.0, 12.0, -12.0] {
                        let x = (anchor[0] + dir_x * sign * dist_off + right_x * lat_off)
                            .clamp(8.0, size_m - 8.0);
                        let z = (anchor[1] + dir_z * sign * dist_off + right_z * lat_off)
                            .clamp(8.0, size_m - 8.0);
                        if map.sample_height(x, z) < map.water_level + 0.05 {
                            continue;
                        }
                        if bgrid_overlaps_xz(
                            &building_cells,
                            building_cell_size,
                            &map.buildings,
                            x,
                            z,
                            2.2,
                        ) {
                            continue;
                        }
                        let cx = (x / cell_size).floor().clamp(0.0, (res - 1) as f32) as usize;
                        let cz = (z / cell_size).floor().clamp(0.0, (res - 1) as f32) as usize;
                        if veh_cost[cz * res + cx].is_finite() {
                            return [x, z];
                        }
                    }
                }
                [
                    (anchor[0] + dir_x * sign * 24.0).clamp(8.0, size_m - 8.0),
                    (anchor[1] + dir_z * sign * 24.0).clamp(8.0, size_m - 8.0),
                ]
            };
            let approach_a = find_approach(-1.0, br.start);
            let approach_b = find_approach(1.0, br.end);
            bridges_nav.push(BridgeNav {
                start: br.start,
                end: br.end,
                mid,
                dir: [dir_x, dir_z],
                right: [right_x, right_z],
                len,
                half_w: br.width * 0.5,
                approach_a,
                approach_b,
            });
        }

        let veh_exterior_connected = compute_exterior_connected(&veh_cost, res);

        let amphib_cost: Vec<f32> = veh_cost
            .iter()
            .enumerate()
            .map(|(idx, &vc)| {
                if vc.is_finite() {
                    return vc;
                }
                let cx = idx % res;
                let cz = idx / res;
                let x = (cx as f32 + 0.5) * cell_size;
                let z = (cz as f32 + 0.5) * cell_size;
                let h = map.sample_height(x, z);
                let terrain = map.terrain_kind[map.surface_index(x, z)];
                let is_water = h < map.water_level + 0.05
                    || (terrain == TerrainKind::RiverBed && h < map.water_level + 0.12);
                if is_water
                    && !bgrid_overlaps_xz(
                        &building_cells,
                        building_cell_size,
                        &map.buildings,
                        x,
                        z,
                        0.6,
                    )
                {
                    2.6
                } else {
                    f32::INFINITY
                }
            })
            .collect();

        Self {
            res,
            cell_size,
            size_m,
            veh_cost,
            inf_cost,
            amphib_cost,
            veh_exterior_connected,
            bridges: bridges_nav,
            building_cell_size,
            building_cells,
            building_obbs,
            indexed_building_count,
        }
    }

    /// Stamps a deployed temporary pioneer bridge and its approach ramps into all NavGrid cost layers.
    pub fn add_temp_bridge(&mut self, tb: &TempBridge, map: &MapData) {
        let dx = tb.end[0] - tb.start[0];
        let dz = tb.end[1] - tb.start[1];
        let len = (dx * dx + dz * dz).sqrt();
        if len < 0.5 {
            return;
        }
        let dir_x = dx / len;
        let dir_z = dz / len;
        let right_x = -dir_z;
        let right_z = dir_x;
        let mid = [0.5 * (tb.start[0] + tb.end[0]), 0.5 * (tb.start[1] + tb.end[1])];
        let approach_a = [
            (tb.start[0] - dir_x * 22.0).clamp(8.0, self.size_m - 8.0),
            (tb.start[1] - dir_z * 22.0).clamp(8.0, self.size_m - 8.0),
        ];
        let approach_b = [
            (tb.end[0] + dir_x * 22.0).clamp(8.0, self.size_m - 8.0),
            (tb.end[1] + dir_z * 22.0).clamp(8.0, self.size_m - 8.0),
        ];
        self.bridges.push(BridgeNav {
            start: tb.start,
            end: tb.end,
            mid,
            dir: [dir_x, dir_z],
            right: [right_x, right_z],
            len,
            half_w: tb.width * 0.5,
            approach_a,
            approach_b,
        });

        let step = (self.cell_size * 0.35).clamp(1.8, 3.0);
        let deck_half_w = (tb.width * 0.5 + 2.4).max(self.cell_size * 0.78);
        let along_deck_steps = ((len + 22.0) / step).ceil().max(1.0) as usize;
        let across_deck_steps = ((deck_half_w * 2.0) / step).ceil().max(2.0) as usize;
        for ia in 0..=along_deck_steps {
            let s = -11.0 + (ia as f32 / along_deck_steps as f32) * (len + 22.0);
            for iw in 0..=across_deck_steps {
                let w = -deck_half_w + (iw as f32 / across_deck_steps as f32) * (deck_half_w * 2.0);
                let x = tb.start[0] + dir_x * s + right_x * w;
                let z = tb.start[1] + dir_z * s + right_z * w;
                if x < 0.0 || z < 0.0 || x >= self.size_m || z >= self.size_m {
                    continue;
                }
                let cx = (x / self.cell_size).floor().clamp(0.0, (self.res - 1) as f32) as usize;
                let cz = (z / self.cell_size).floor().clamp(0.0, (self.res - 1) as f32) as usize;
                let idx = cz * self.res + cx;
                let c = if w.abs() <= self.cell_size * 0.55 { 0.42 } else { 0.80 };
                self.veh_cost[idx] = self.veh_cost[idx].min(c).max(0.42);
                self.inf_cost[idx] = self.inf_cost[idx].min(c).max(0.42);
                self.amphib_cost[idx] = self.amphib_cost[idx].min(c).max(0.42);
            }
        }
        let ramp_half_w = tb.width * 0.5 + 8.0;
        let across_ramp_steps = ((ramp_half_w * 2.0) / step).ceil().max(2.0) as usize;
        for (s0, s1) in [(-32.0f32, -6.0f32), (len + 6.0, len + 32.0)] {
            let r_steps = ((s1 - s0) / step).ceil().max(1.0) as usize;
            for ia in 0..=r_steps {
                let s = s0 + (ia as f32 / r_steps as f32) * (s1 - s0);
                for iw in 0..=across_ramp_steps {
                    let w = -ramp_half_w + (iw as f32 / across_ramp_steps as f32) * (ramp_half_w * 2.0);
                    let x = tb.start[0] + dir_x * s + right_x * w;
                    let z = tb.start[1] + dir_z * s + right_z * w;
                    if x < 0.0 || z < 0.0 || x >= self.size_m || z >= self.size_m {
                        continue;
                    }
                    if map.sample_height(x, z) < map.water_level + 0.05 {
                        continue;
                    }
                    let cx = (x / self.cell_size).floor().clamp(0.0, (self.res - 1) as f32) as usize;
                    let cz = (z / self.cell_size).floor().clamp(0.0, (self.res - 1) as f32) as usize;
                    let idx = cz * self.res + cx;
                    self.veh_cost[idx] = 0.48;
                    self.inf_cost[idx] = 0.48;
                    self.amphib_cost[idx] = 0.48;
                }
            }
        }
        self.veh_exterior_connected = compute_exterior_connected(&self.veh_cost, self.res);
    }

    /// Returns true if the vehicle nav cell at `xz` is reachable from the outer map border
    /// (excludes sealed courtyard pockets surrounded by buildings).
    #[inline]
    pub fn is_exterior_connected(&self, xz: [f32; 2]) -> bool {
        if xz[0] < 0.0 || xz[1] < 0.0 || xz[0] > self.size_m || xz[1] > self.size_m {
            return false;
        }
        let (cx, cz) = self.cell_of(xz);
        self.veh_exterior_connected
            .get(cz * self.res + cx)
            .copied()
            .unwrap_or(false)
    }

    #[inline]
    fn any_building_obb_overlap(&self, x: f32, z: f32, pad: f32) -> bool {
        if x < 0.0 || z < 0.0 || x >= self.size_m || z >= self.size_m {
            return false;
        }
        let cx = (x / self.building_cell_size)
            .floor()
            .clamp(0.0, (BGRID_DIM - 1) as f32) as usize;
        let cz = (z / self.building_cell_size)
            .floor()
            .clamp(0.0, (BGRID_DIM - 1) as f32) as usize;
        for &bi in &self.building_cells[cz * BGRID_DIM + cx] {
            if let Some(&(center, half, yaw)) = self.building_obbs.get(bi) {
                let dx = x - center[0];
                let dz = z - center[1];
                let c = yaw.cos();
                let s = yaw.sin();
                let lx = dx * c - dz * s;
                let lz = dx * s + dz * c;
                if lx.abs() <= half[0] + pad && lz.abs() <= half[1] + pad {
                    return true;
                }
            }
        }
        false
    }

    #[inline]
    fn any_building_overlaps_xz(&self, map: &MapData, x: f32, z: f32, pad: f32) -> bool {
        if map.buildings.len() != self.indexed_building_count || pad > 2.5 {
            return map
                .buildings
                .iter()
                .any(|b| point_in_building_xz(b, x, z, pad));
        }
        bgrid_overlaps_xz(
            &self.building_cells,
            self.building_cell_size,
            &map.buildings,
            x,
            z,
            pad,
        )
    }

    /// Resolves hard vehicle OBB collision against all buildings with margin `pad`.
    /// Returns `Ok(desired)` when clear, `Ok(slid)` after projecting along the wall tangent,
    /// or `Err(cur)` when completely blocked and the vehicle must remain outside.
    fn resolve_vehicle_building_collision(
        &self,
        map: &MapData,
        cur_xz: [f32; 2],
        desired_xz: [f32; 2],
        pad: f32,
    ) -> Result<[f32; 2], [f32; 2]> {
        if map.buildings.is_empty() {
            return Ok(desired_xz);
        }
        let mut hits: Vec<usize> = Vec::new();
        if map.buildings.len() != self.indexed_building_count || pad > 2.5 {
            for (bi, b) in map.buildings.iter().enumerate() {
                if point_in_building_xz(b, desired_xz[0], desired_xz[1], pad) {
                    hits.push(bi);
                }
            }
        } else {
            let cx = (desired_xz[0] / self.building_cell_size)
                .floor()
                .clamp(0.0, (BGRID_DIM - 1) as f32) as usize;
            let cz = (desired_xz[1] / self.building_cell_size)
                .floor()
                .clamp(0.0, (BGRID_DIM - 1) as f32) as usize;
            for &bi in &self.building_cells[cz * BGRID_DIM + cx] {
                if let Some(b) = map.buildings.get(bi) {
                    if point_in_building_xz(b, desired_xz[0], desired_xz[1], pad) {
                        hits.push(bi);
                    }
                }
            }
        }
        if hits.is_empty() {
            return Ok(desired_xz);
        }

        // Try tangent-projected slide against each hit building facade.
        for bi in hits {
            let b = &map.buildings[bi];
            let c = b.yaw.cos();
            let s = b.yaw.sin();
            let hx = b.size[0] * 0.5 + pad;
            let hz = b.size[2] * 0.5 + pad;

            let cdx = cur_xz[0] - b.pos[0];
            let cdz = cur_xz[1] - b.pos[2];
            let clx = cdx * c - cdz * s;
            let clz = cdx * s + cdz * c;

            let ddx = desired_xz[0] - b.pos[0];
            let ddz = desired_xz[1] - b.pos[2];
            let dlx = ddx * c - ddz * s;
            let dlz = ddx * s + ddz * c;

            let out_x = clx.abs() - hx;
            let out_z = clz.abs() - hz;

            let (slx, slz) = if out_x > 0.0 || out_z > 0.0 {
                if out_x >= out_z {
                    let sign = if clx >= 0.0 { 1.0 } else { -1.0 };
                    (sign * (hx + 0.02), dlz)
                } else {
                    let sign = if clz >= 0.0 { 1.0 } else { -1.0 };
                    (dlx, sign * (hz + 0.02))
                }
            } else {
                // Vehicle started inside padded zone: only allow outward movement toward nearest exit face.
                let pen_x = hx - clx.abs();
                let pen_z = hz - clz.abs();
                if pen_x <= pen_z {
                    let sign = if clx >= 0.0 { 1.0 } else { -1.0 };
                    if (dlx - clx) * sign > 0.0 {
                        (dlx, dlz)
                    } else {
                        (clx + sign * dist_xz(cur_xz, desired_xz).max(0.05), dlz)
                    }
                } else {
                    let sign = if clz >= 0.0 { 1.0 } else { -1.0 };
                    if (dlz - clz) * sign > 0.0 {
                        (dlx, dlz)
                    } else {
                        (dlx, clz + sign * dist_xz(cur_xz, desired_xz).max(0.05))
                    }
                }
            };

            let wx = (b.pos[0] + c * slx + s * slz).clamp(4.0, self.size_m - 4.0);
            let wz = (b.pos[2] - s * slx + c * slz).clamp(4.0, self.size_m - 4.0);

            if out_x > 0.0 || out_z > 0.0 {
                if !self.any_building_overlaps_xz(map, wx, wz, pad) {
                    return Ok([wx, wz]);
                }
            } else {
                // Escaping from inside pad: accept if strictly less penetrated into this building and not penetrating others.
                let new_pen_x = hx - slx.abs();
                let new_pen_z = hz - slz.abs();
                let cur_min_pen = (hx - clx.abs()).min(hz - clz.abs());
                let new_min_pen = new_pen_x.min(new_pen_z);
                if new_min_pen < cur_min_pen {
                    return Ok([wx, wz]);
                }
            }
        }

        Err(cur_xz)
    }

    #[inline]
    pub fn cell_of(&self, xz: [f32; 2]) -> (usize, usize) {
        let max_i = (self.res - 1) as f32;
        let cx = (xz[0] / self.cell_size).floor().clamp(0.0, max_i) as usize;
        let cz = (xz[1] / self.cell_size).floor().clamp(0.0, max_i) as usize;
        (cx, cz)
    }

    #[inline]
    pub fn cell_center(&self, cx: usize, cz: usize) -> [f32; 2] {
        [
            (cx as f32 + 0.5) * self.cell_size,
            (cz as f32 + 0.5) * self.cell_size,
        ]
    }

    #[inline]
    fn cost_slice_mode(&self, mode: NavMode) -> &[f32] {
        match mode {
            NavMode::Infantry => &self.inf_cost,
            NavMode::Vehicle => &self.veh_cost,
            NavMode::Amphibious => &self.amphib_cost,
        }
    }

    #[inline]
    fn cost_slice(&self, is_infantry: bool) -> &[f32] {
        if is_infantry {
            &self.inf_cost
        } else {
            &self.veh_cost
        }
    }

    #[inline]
    pub fn is_passable_mode(&self, x: f32, z: f32, mode: NavMode) -> bool {
        if x < 0.0 || z < 0.0 || x > self.size_m || z > self.size_m {
            return false;
        }
        let (cx, cz) = self.cell_of([x, z]);
        self.cost_slice_mode(mode)[cz * self.res + cx].is_finite()
    }

    #[inline]
    pub fn cost_at_cell(&self, cx: usize, cz: usize, is_infantry: bool) -> f32 {
        self.cost_slice(is_infantry)[cz * self.res + cx]
    }

    #[inline]
    pub fn cost_at_xz(&self, x: f32, z: f32, is_infantry: bool) -> f32 {
        let (cx, cz) = self.cell_of([x, z]);
        self.cost_at_cell(cx, cz, is_infantry)
    }

    #[inline]
    pub fn is_passable_xz(&self, x: f32, z: f32, is_infantry: bool) -> bool {
        if x < 0.0 || z < 0.0 || x > self.size_m || z > self.size_m {
            return false;
        }
        self.cost_at_xz(x, z, is_infantry).is_finite()
    }

    #[allow(dead_code)]
    fn nearest_passable_cell(
        &self,
        cx: usize,
        cz: usize,
        is_infantry: bool,
        max_radius_cells: usize,
    ) -> Option<(usize, usize)> {
        self.nearest_passable_cell_mode(
            cx,
            cz,
            if is_infantry { NavMode::Infantry } else { NavMode::Vehicle },
            max_radius_cells,
        )
    }

    fn nearest_passable_cell_mode(
        &self,
        cx: usize,
        cz: usize,
        mode: NavMode,
        max_radius_cells: usize,
    ) -> Option<(usize, usize)> {
        let costs = self.cost_slice_mode(mode);
        if costs[cz * self.res + cx].is_finite() {
            return Some((cx, cz));
        }
        let mut best: Option<((usize, usize), i32)> = None;
        let r_i = max_radius_cells as i32;
        for dz in -r_i..=r_i {
            for dx in -r_i..=r_i {
                let d2 = dx * dx + dz * dz;
                if d2 == 0 || d2 > r_i * r_i {
                    continue;
                }
                let nx = cx as i32 + dx;
                let nz = cz as i32 + dz;
                if nx < 0 || nz < 0 || nx >= self.res as i32 || nz >= self.res as i32 {
                    continue;
                }
                let nux = nx as usize;
                let nuz = nz as usize;
                if costs[nuz * self.res + nux].is_finite() {
                    if best.map_or(true, |(_, bd2)| d2 < bd2) {
                        best = Some(((nux, nuz), d2));
                    }
                }
            }
        }
        best.map(|(cell, _)| cell)
    }

    pub fn nearest_passable_xz(
        &self,
        xz: [f32; 2],
        is_infantry: bool,
        max_radius_cells: usize,
    ) -> Option<[f32; 2]> {
        let mode = if is_infantry {
            NavMode::Infantry
        } else {
            NavMode::Vehicle
        };
        self.nearest_passable_xz_mode(xz, mode, max_radius_cells)
    }

    pub fn nearest_passable_xz_mode(
        &self,
        xz: [f32; 2],
        mode: NavMode,
        max_radius_cells: usize,
    ) -> Option<[f32; 2]> {
        let (cx, cz) = self.cell_of(xz);
        self.nearest_passable_cell_mode(cx, cz, mode, max_radius_cells)
            .map(|(nx, nz)| self.cell_center(nx, nz))
    }

    pub fn nearest_safe_vehicle_xz(
        &self,
        map: &MapData,
        temp_bridges: &[TempBridge],
        xz: [f32; 2],
        mode: NavMode,
        max_radius_cells: usize,
    ) -> Option<[f32; 2]> {
        let (cx, cz) = self.cell_of(xz);
        let r_i = max_radius_cells as i32;
        let mut best: Option<([f32; 2], f32)> = None;
        for dz in -r_i..=r_i {
            for dx in -r_i..=r_i {
                if dx * dx + dz * dz > r_i * r_i {
                    continue;
                }
                let nx = cx as i32 + dx;
                let nz = cz as i32 + dz;
                if nx < 0 || nz < 0 || nx >= self.res as i32 || nz >= self.res as i32 {
                    continue;
                }
                let pt = self.cell_center(nx as usize, nz as usize);
                if !self.is_passable_mode(pt[0], pt[1], mode) {
                    continue;
                }
                if mode != NavMode::Infantry {
                    if self.any_building_overlaps_xz(map, pt[0], pt[1], VEHICLE_BUILDING_PAD_M) {
                        continue;
                    }
                    let on_br = is_on_any_bridge_deck(map, temp_bridges, pt[0], pt[1]).is_some();
                    if !on_br {
                        let terrain_bad = if mode == NavMode::Amphibious {
                            is_steep_cliff_only(map, pt[0], pt[1])
                        } else {
                            is_water_or_steep_cliff(map, pt[0], pt[1])
                        };
                        if terrain_bad {
                            continue;
                        }
                    }
                }
                let d2 = (pt[0] - xz[0]).powi(2) + (pt[1] - xz[1]).powi(2);
                if best.is_none_or(|(_, bd2)| d2 < bd2) {
                    best = Some((pt, d2));
                }
            }
        }
        best.map(|(pt, _)| pt)
    }

    #[inline]
    pub fn is_passable_xz_mode(&self, x: f32, z: f32, mode: NavMode) -> bool {
        self.is_passable_mode(x, z, mode)
    }

    #[inline]
    pub fn bridge_containing(&self, xz: [f32; 2], pad_along: f32, pad_across: f32) -> Option<&BridgeNav> {
        self.bridges
            .iter()
            .find(|b| b.is_on_or_near(xz, pad_along, pad_across))
    }

    #[inline]
    fn is_bridge_protected_wp(&self, wp: [f32; 2]) -> bool {
        self.bridges.iter().any(|b| {
            dist_xz(wp, b.mid) <= 28.0
                || dist_xz(wp, b.start) <= 18.0
                || dist_xz(wp, b.end) <= 18.0
                || dist_xz(wp, b.approach_a) <= 28.0
                || dist_xz(wp, b.approach_b) <= 28.0
                || b.is_on_or_near(wp, 30.0, 12.0)
        })
    }

    /// Detects whether segment `[a, b]` intersects the rectangular deck footprint of a bridge diagonally.
    fn chord_clips_bridge_edge(&self, a: [f32; 2], b: [f32; 2]) -> bool {
        if self.bridges.is_empty() {
            return false;
        }
        let d = dist_xz(a, b);
        if d < 1.0 {
            return false;
        }
        let steps = (d / 6.0).ceil().max(2.0) as usize;
        for br in &self.bridges {
            let mut touched = false;
            let mut near_edge = false;
            for i in 0..=steps {
                let t = i as f32 / steps as f32;
                let px = a[0] + (b[0] - a[0]) * t;
                let pz = a[1] + (b[1] - a[1]) * t;
                let (along, across) = br.local_coords([px, pz]);
                if along.abs() <= br.len * 0.5 + 3.0 && across.abs() <= br.half_w + 6.0 {
                    touched = true;
                    if across.abs() > br.half_w * 0.60 {
                        near_edge = true;
                    }
                }
            }
            if touched && near_edge {
                return true;
            }
        }
        false
    }

    /// Rewrites ANY bridge crossing run in `path` into clean centerline gates
    /// `[entry_app, entry_abut, exit_abut, exit_app]` (skipping gates already behind `start`).
    fn enforce_bridge_gates(&self, start: [f32; 2], path: Vec<[f32; 2]>) -> Vec<[f32; 2]> {
        if self.bridges.is_empty() || path.is_empty() {
            return path;
        }
        let mut pts = path;
        for br in &self.bridges {
            // Find first and last indices touching this bridge deck/ramp zone (or segment crossing midpoint).
            let mut first_hit: Option<usize> = None;
            let mut last_hit: Option<usize> = None;
            for (k, &p) in pts.iter().enumerate() {
                let prev = if k == 0 { start } else { pts[k - 1] };
                let (a0, c0) = br.local_coords(prev);
                let (a1, c1) = br.local_coords(p);
                let pt_on = a1.abs() <= br.len * 0.5 + 16.0 && c1.abs() <= br.half_w + 10.0;
                let crosses_mid = (a0 * a1 <= 0.0) && (a0 - a1).abs() > 1e-3 && {
                    let t = (a0 / (a0 - a1)).clamp(0.0, 1.0);
                    (c0 + (c1 - c0) * t).abs() <= br.half_w + 14.0
                };
                if pt_on || crosses_mid {
                    if first_hit.is_none() {
                        first_hit = Some(k);
                    }
                    last_hit = Some(k);
                }
            }
            let (Some(fi), Some(li)) = (first_hit, last_hit) else {
                continue;
            };
            // Only inject gates if the path actually traverses from one side toward the other.
            let prev_pt = if fi == 0 { start } else { pts[fi - 1] };
            let next_pt = pts[li];
            let (along_prev, _) = br.local_coords(prev_pt);
            let (along_last, _) = br.local_coords(next_pt);
            let (along_start, _) = br.local_coords(start);
            let span = (along_last - along_prev).abs();
            if span < br.len * 0.35 && fi == li {
                continue;
            }
            let a_to_b = if (along_last - along_prev).abs() > 1.0 {
                along_last > along_prev
            } else {
                along_prev < 0.0
            };
            let (entry_app, entry_abut, exit_abut, exit_app) = if a_to_b {
                (br.approach_a, br.start, br.end, br.approach_b)
            } else {
                (br.approach_b, br.end, br.start, br.approach_a)
            };
            let dir_sign = if a_to_b { 1.0 } else { -1.0 };
            let mut gates: Vec<[f32; 2]> = Vec::with_capacity(4);
            let (ea_along, _) = br.local_coords(entry_app);
            let (eb_along, _) = br.local_coords(entry_abut);
            let (xa_along, _) = br.local_coords(exit_abut);
            let (xb_along, _) = br.local_coords(exit_app);
            // Skip gates already behind `start` along the bridge travel direction so units never backtrack.
            if (ea_along - along_start) * dir_sign > 4.0
                && fi > 0
                && self.is_passable_xz(entry_app[0], entry_app[1], false)
                && !self.any_building_obb_overlap(entry_app[0], entry_app[1], VEHICLE_BUILDING_PAD_M)
            {
                gates.push(entry_app);
            }
            if (eb_along - along_start) * dir_sign > 2.0 {
                gates.push(entry_abut);
            }
            if (xa_along - along_start) * dir_sign > 2.0 {
                gates.push(exit_abut);
            }
            if li + 1 < pts.len()
                && (xb_along - along_start) * dir_sign > 4.0
                && self.is_passable_xz(exit_app[0], exit_app[1], false)
                && !self.any_building_obb_overlap(exit_app[0], exit_app[1], VEHICLE_BUILDING_PAD_M)
            {
                gates.push(exit_app);
            }
            if !gates.is_empty() {
                let mut rebuilt = Vec::with_capacity(pts.len() + gates.len());
                rebuilt.extend_from_slice(&pts[..fi]);
                for g in gates {
                    if rebuilt.last().map_or(true, |&p| dist_xz(p, g) > 3.5) {
                        rebuilt.push(g);
                    }
                }
                for &p in &pts[(li + 1)..] {
                    if rebuilt.last().map_or(true, |&prev| dist_xz(prev, p) > 2.5) {
                        rebuilt.push(p);
                    }
                }
                pts = rebuilt;
            }
        }
        pts
    }

    fn chord_hits_water(&self, a: [f32; 2], b: [f32; 2], is_infantry: bool) -> bool {
        let d = dist_xz(a, b);
        let steps = (d / (self.cell_size * 1.5)).ceil().max(1.0) as usize;
        for i in 1..steps {
            let t = i as f32 / steps as f32;
            let x = a[0] + (b[0] - a[0]) * t;
            let z = a[1] + (b[1] - a[1]) * t;
            if !self.is_passable_xz(x, z, is_infantry) && !self.any_building_overlaps_xz_dummy(x, z) {
                return true;
            }
        }
        false
    }

    #[inline]
    fn any_building_overlaps_xz_dummy(&self, x: f32, z: f32) -> bool {
        let cx = (x / self.building_cell_size).floor().clamp(0.0, (BGRID_DIM - 1) as f32) as usize;
        let cz = (z / self.building_cell_size).floor().clamp(0.0, (BGRID_DIM - 1) as f32) as usize;
        !self.building_cells[cz * BGRID_DIM + cx].is_empty()
    }

    /// 8-connected A* pathfinder supporting `Vehicle`, `Infantry`, and `Amphibious` cost layers.
    pub fn find_path_mode(
        &self,
        start_xz: [f32; 2],
        goal_xz: [f32; 2],
        mode: NavMode,
    ) -> Vec<[f32; 2]> {
        if mode == NavMode::Amphibious {
            let (raw_pts, _reached) = self.find_path_raw_mode(start_xz, goal_xz, NavMode::Amphibious);
            return self.smooth_path_mode(start_xz, raw_pts, NavMode::Amphibious);
        }
        self.find_path(start_xz, goal_xz, mode == NavMode::Infantry)
    }

    /// 8-connected A* pathfinder with octile heuristic, 36000-node expansion cap, and smoothing.
    /// Routes via explicit 3-leg bridge gates `[start -> approach_a -> mid -> approach_b -> goal]`
    /// when crossing the river or when a direct search hits the expansion cap.
    pub fn find_path(
        &self,
        start_xz: [f32; 2],
        goal_xz: [f32; 2],
        is_infantry: bool,
    ) -> Vec<[f32; 2]> {
        let (raw_pts, reached) = self.find_path_raw(start_xz, goal_xz, is_infantry);
        let needs_bridge_gates = !reached
            || (!self.bridges.is_empty()
                && self.chord_hits_water(start_xz, goal_xz, is_infantry)
                && self.bridges.iter().any(|b| {
                    raw_pts.iter().any(|&p| b.is_on_or_near(p, 12.0, 12.0))
                }));

        if !needs_bridge_gates || self.bridges.is_empty() {
            let sm = self.smooth_path(start_xz, raw_pts, is_infantry);
            return if is_infantry {
                sm
            } else {
                self.enforce_bridge_gates(start_xz, sm)
            };
        }

        // If direct A* already reached the goal and crosses a bridge cleanly, enforce aligned bridge gates.
        if reached && !raw_pts.is_empty() {
            let direct_len: f32 = raw_pts.windows(2).map(|w| dist_xz(w[0], w[1])).sum();
            if direct_len < self.size_m * 1.4 {
                let sm = self.smooth_path(start_xz, raw_pts, is_infantry);
                return self.enforce_bridge_gates(start_xz, sm);
            }
        }

        // Sort candidate bridges deterministically by straight-line detour distance.
        let mut bridges: Vec<(&BridgeNav, f32)> = self
            .bridges
            .iter()
            .map(|b| (b, dist_xz(start_xz, b.mid) + dist_xz(b.mid, goal_xz)))
            .collect();
        bridges.sort_by(|a, b| a.1.total_cmp(&b.1));

        let mut best_combined: Option<(Vec<[f32; 2]>, f32)> = None;
        for &(br, _) in bridges.iter() {
            let (near_app, near_abut, far_abut, far_app) =
                if dist_xz(start_xz, br.approach_a) <= dist_xz(start_xz, br.approach_b) {
                    (br.approach_a, br.start, br.end, br.approach_b)
                } else {
                    (br.approach_b, br.end, br.start, br.approach_a)
                };
            let (leg1, r1) = self.find_path_raw(start_xz, near_app, is_infantry);
            if !r1 || leg1.is_empty() {
                continue;
            }
            let (leg3, r3) = self.find_path_raw(far_app, goal_xz, is_infantry);
            if !r3 || leg3.is_empty() {
                continue;
            }
            let mut combined = leg1;
            combined.push(near_abut);
            combined.push(far_abut);
            combined.push(far_app);
            combined.extend(leg3.into_iter().skip(1));
            let total_len: f32 = combined
                .windows(2)
                .map(|w| dist_xz(w[0], w[1]))
                .sum();
            if best_combined.as_ref().map_or(true, |(_, bl)| total_len < *bl) {
                best_combined = Some((combined, total_len));
            }
        }

        if let Some((combined, _)) = best_combined {
            let sm = self.smooth_path(start_xz, combined, is_infantry);
            self.enforce_bridge_gates(start_xz, sm)
        } else {
            let sm = self.smooth_path(start_xz, raw_pts, is_infantry);
            self.enforce_bridge_gates(start_xz, sm)
        }
    }

    fn find_path_raw(
        &self,
        start_xz: [f32; 2],
        goal_xz: [f32; 2],
        is_infantry: bool,
    ) -> (Vec<[f32; 2]>, bool) {
        self.find_path_raw_mode(
            start_xz,
            goal_xz,
            if is_infantry { NavMode::Infantry } else { NavMode::Vehicle },
        )
    }

    fn find_path_raw_mode(
        &self,
        start_xz: [f32; 2],
        goal_xz: [f32; 2],
        mode: NavMode,
    ) -> (Vec<[f32; 2]>, bool) {
        let costs = self.cost_slice_mode(mode);
        let (raw_sx, raw_sz) = self.cell_of(start_xz);
        let (raw_gx, raw_gz) = self.cell_of(goal_xz);

        let _is_infantry = mode == NavMode::Infantry;
        let Some((sx, sz)) = self.nearest_passable_cell_mode(raw_sx, raw_sz, mode, 20) else {
            return (Vec::new(), false);
        };
        let Some((gx, gz)) = self.nearest_passable_cell_mode(raw_gx, raw_gz, mode, 20) else {
            return (Vec::new(), false);
        };

        let exact_goal_ok = raw_gx == gx && raw_gz == gz && self.is_passable_mode(goal_xz[0], goal_xz[1], mode);
        let final_goal = if exact_goal_ok {
            [
                goal_xz[0].clamp(2.0, self.size_m - 2.0),
                goal_xz[1].clamp(2.0, self.size_m - 2.0),
            ]
        } else {
            self.cell_center(gx, gz)
        };

        if sx == gx && sz == gz {
            return (vec![final_goal], true);
        }

        let res = self.res;
        let total = res * res;
        let start_idx = sz * res + sx;
        let goal_idx = gz * res + gx;

        let mut g_score = vec![f32::INFINITY; total];
        let mut came_from = vec![u32::MAX; total];
        let mut closed = vec![0u8; total];
        let mut open = BinaryHeap::with_capacity(256);

        g_score[start_idx] = 0.0;
        let start_h = octile_heuristic(sx, sz, gx, gz);
        open.push(OpenNode {
            f_score: start_h,
            idx: start_idx,
        });

        let mut best_idx = start_idx;
        let mut best_h = start_h;
        let mut expanded = 0usize;
        let mut reached = false;

        const DIRS: [(i32, i32, f32); 8] = [
            (-1, 0, 1.0),
            (1, 0, 1.0),
            (0, -1, 1.0),
            (0, 1, 1.0),
            (-1, -1, SQRT_2),
            (1, -1, SQRT_2),
            (-1, 1, SQRT_2),
            (1, 1, SQRT_2),
        ];

        while let Some(node) = open.pop() {
            let cur = node.idx;
            if closed[cur] != 0 {
                continue;
            }
            closed[cur] = 1;

            if cur == goal_idx {
                best_idx = cur;
                reached = true;
                break;
            }

            expanded += 1;
            let cx = cur % res;
            let cz = cur / res;
            let cur_h = octile_heuristic(cx, cz, gx, gz);
            if cur_h < best_h {
                best_h = cur_h;
                best_idx = cur;
            }
            if expanded >= ASTAR_MAX_EXPANDED {
                break;
            }

            let cur_cost = costs[cur];
            let cur_g = g_score[cur];

            for &(dx, dz, step_len) in &DIRS {
                let nx_i = cx as i32 + dx;
                let nz_i = cz as i32 + dz;
                if nx_i < 0 || nz_i < 0 || nx_i >= res as i32 || nz_i >= res as i32 {
                    continue;
                }
                let nx = nx_i as usize;
                let nz = nz_i as usize;
                let nidx = nz * res + nx;
                if closed[nidx] != 0 {
                    continue;
                }
                let n_cost = costs[nidx];
                if !n_cost.is_finite() {
                    continue;
                }
                // Disallow cutting diagonally across impassable river/building corners,
                // EXCEPT between two adjacent bridge-deck cells so narrow angled bridges never pinch A*.
                if dx != 0 && dz != 0 {
                    let c1 = costs[cz * res + nx];
                    let c2 = costs[nz * res + cx];
                    if !c1.is_finite() || !c2.is_finite() {
                        let both_bridge = cur_cost <= 0.85
                            && n_cost <= 0.85
                            && self
                                .bridge_containing(self.cell_center(cx, cz), 14.0, 6.0)
                                .is_some()
                            && self
                                .bridge_containing(self.cell_center(nx, nz), 14.0, 6.0)
                                .is_some();
                        if !both_bridge {
                            continue;
                        }
                    }
                }

                let tentative_g = cur_g + 0.5 * (cur_cost + n_cost) * step_len;
                if tentative_g < g_score[nidx] {
                    came_from[nidx] = cur as u32;
                    g_score[nidx] = tentative_g;
                    let f = tentative_g + octile_heuristic(nx, nz, gx, gz);
                    open.push(OpenNode {
                        f_score: f,
                        idx: nidx,
                    });
                }
            }
        }

        // Reconstruct raw cell path.
        let mut raw_pts = Vec::new();
        let mut cur = best_idx;
        raw_pts.push(self.cell_center(cur % res, cur / res));
        while cur != start_idx {
            let prev = came_from[cur];
            if prev == u32::MAX {
                break;
            }
            cur = prev as usize;
            raw_pts.push(self.cell_center(cur % res, cur / res));
        }
        raw_pts.reverse();

        if reached && !raw_pts.is_empty() {
            let last = raw_pts.len() - 1;
            raw_pts[last] = final_goal;
        }
        (raw_pts, reached)
    }

    fn smooth_path(
        &self,
        start_xz: [f32; 2],
        raw_pts: Vec<[f32; 2]>,
        is_infantry: bool,
    ) -> Vec<[f32; 2]> {
        self.smooth_path_mode(
            start_xz,
            raw_pts,
            if is_infantry { NavMode::Infantry } else { NavMode::Vehicle },
        )
    }

    fn smooth_path_mode(
        &self,
        start_xz: [f32; 2],
        raw_pts: Vec<[f32; 2]>,
        mode: NavMode,
    ) -> Vec<[f32; 2]> {
        if raw_pts.len() <= 1 {
            return raw_pts;
        }
        let _is_infantry = mode == NavMode::Infantry;

        // Smooth waypoints via string-pulling while guaranteeing passability along every segment.
        let mut smoothed = Vec::with_capacity(raw_pts.len());
        let mut anchor_idx = 0usize;
        let mut anchor_pos = if self.is_passable_mode(start_xz[0], start_xz[1], mode) {
            start_xz
        } else {
            raw_pts[0]
        };

        while anchor_idx < raw_pts.len() - 1 {
            let mut farthest = anchor_idx + 1;
            for cand in ((anchor_idx + 2)..raw_pts.len()).rev() {
                // Never string-pull past bridge approach ramps or midpoints so vehicles align straight onto the bridge!
                let skips_bridge_gate = ((anchor_idx + 1)..cand)
                    .any(|k| self.is_bridge_protected_wp(raw_pts[k]));
                if skips_bridge_gate {
                    continue;
                }
                if mode == NavMode::Vehicle && self.chord_clips_bridge_edge(anchor_pos, raw_pts[cand]) {
                    continue;
                }
                if self.segment_passable_mode(anchor_pos, raw_pts[cand], mode) {
                    farthest = cand;
                    break;
                }
            }
            anchor_pos = raw_pts[farthest];
            smoothed.push(anchor_pos);
            anchor_idx = farthest;
        }

        let _ = _is_infantry;
        smoothed
    }

    fn segment_passable_mode(&self, a: [f32; 2], b: [f32; 2], mode: NavMode) -> bool {
        let dx = b[0] - a[0];
        let dz = b[1] - a[1];
        let dist = (dx * dx + dz * dz).sqrt();
        let step = if mode != NavMode::Infantry {
            (self.cell_size * 0.25).clamp(2.0, 3.0)
        } else {
            (self.cell_size * 0.30).max(2.0)
        };
        let steps = (dist / step).ceil().max(1.0) as usize;
        for i in 1..steps {
            let t = i as f32 / steps as f32;
            let x = a[0] + dx * t;
            let z = a[1] + dz * t;
            if !self.is_passable_mode(x, z, mode) {
                return false;
            }
            if mode != NavMode::Infantry
                && self.any_building_obb_overlap(x, z, VEHICLE_BUILDING_PAD_M)
            {
                return false;
            }
        }
        true
    }
}

#[inline]
fn unit_nav_mode(arch: &UnitArchetype) -> NavMode {
    if arch.role.is_infantry() {
        NavMode::Infantry
    } else if arch.is_amphibious {
        NavMode::Amphibious
    } else {
        NavMode::Vehicle
    }
}

#[inline]
fn role_accel_brake(role: UnitRole) -> (f32, f32) {
    match role {
        UnitRole::MainBattleTank
        | UnitRole::SelfPropelledArtillery
        | UnitRole::BridgeLayer => (12.0, 18.0),
        UnitRole::InfantryFightingVehicle | UnitRole::AirDefense => (15.0, 22.0),
        UnitRole::Recon
        | UnitRole::AtgmTeam
        | UnitRole::Logistics
        | UnitRole::CommandVehicle => (18.0, 26.0),
        UnitRole::LineInfantry => (22.0, 28.0),
        UnitRole::AttackHelicopter => (24.0, 26.0),
        UnitRole::TransportHelicopter => (20.0, 22.0),
        UnitRole::StrikeAircraft => (58.0, 40.0),
        UnitRole::InterceptorAircraft => (75.0, 50.0),
    }
}

#[inline]
fn octile_heuristic(ax: usize, az: usize, bx: usize, bz: usize) -> f32 {
    let dx = ax.abs_diff(bx) as f32;
    let dz = az.abs_diff(bz) as f32;
    let dmin = dx.min(dz);
    let dmax = dx.max(dz);
    HEURISTIC_WEIGHT * (dmax + (SQRT_2 - 1.0) * dmin)
}

#[inline]
fn point_in_building_xz(b: &Building, x: f32, z: f32, pad: f32) -> bool {
    let dx = x - b.pos[0];
    let dz = z - b.pos[2];
    let c = b.yaw.cos();
    let s = b.yaw.sin();
    let lx = dx * c - dz * s;
    let lz = dx * s + dz * c;
    lx.abs() <= b.size[0] * 0.5 + pad && lz.abs() <= b.size[2] * 0.5 + pad
}

#[inline]
fn bgrid_overlaps_xz(
    cells: &[Vec<usize>],
    cell_size: f32,
    buildings: &[Building],
    x: f32,
    z: f32,
    pad: f32,
) -> bool {
    if buildings.is_empty() || x < 0.0 || z < 0.0 {
        return false;
    }
    let cx = (x / cell_size).floor() as i32;
    let cz = (z / cell_size).floor() as i32;
    if cx < 0 || cz < 0 || cx >= BGRID_DIM as i32 || cz >= BGRID_DIM as i32 {
        return false;
    }
    for &bi in &cells[(cz as usize) * BGRID_DIM + (cx as usize)] {
        if let Some(b) = buildings.get(bi) {
            if point_in_building_xz(b, x, z, pad) {
                return true;
            }
        }
    }
    false
}

#[inline]
fn point_in_building_3d(b: &Building, x: f32, y: f32, z: f32) -> bool {
    if y < b.pos[1] - 0.5 || y > b.pos[1] + b.size[1] {
        return false;
    }
    point_in_building_xz(b, x, z, 0.0)
}

#[inline]
fn normalize_angle(mut a: f32) -> f32 {
    while a > PI {
        a -= 2.0 * PI;
    }
    while a <= -PI {
        a += 2.0 * PI;
    }
    a
}

#[inline]
fn angle_diff(from: f32, to: f32) -> f32 {
    normalize_angle(to - from)
}

#[inline]
fn slew_angle(current: f32, target: f32, max_delta: f32) -> f32 {
    let diff = angle_diff(current, target);
    if diff.abs() <= max_delta {
        normalize_angle(target)
    } else {
        normalize_angle(current + diff.signum() * max_delta)
    }
}

#[inline]
pub(crate) fn yaw_from_dir(dx: f32, dz: f32) -> f32 {
    dx.atan2(dz)
}

#[inline]
pub(crate) fn dist_xz(a: [f32; 2], b: [f32; 2]) -> f32 {
    let dx = b[0] - a[0];
    let dz = b[1] - a[1];
    (dx * dx + dz * dz).sqrt()
}

#[inline]
fn dist_xz_3d(a: [f32; 3], b: [f32; 3]) -> f32 {
    let dx = b[0] - a[0];
    let dz = b[2] - a[2];
    (dx * dx + dz * dz).sqrt()
}

/// Tests whether a 3D line segment intersects an active smoke cloud sphere.
pub fn segment_hits_smoke(from: [f32; 3], to: [f32; 3], cloud: &SmokeCloud) -> bool {
    if cloud.age >= cloud.duration || cloud.radius_m <= 0.5 {
        return false;
    }
    let vx = to[0] - from[0];
    let vy = to[1] - from[1];
    let vz = to[2] - from[2];
    let len_sq = vx * vx + vy * vy + vz * vz;
    let t = if len_sq < 1e-6 {
        0.0
    } else {
        let wx = cloud.pos[0] - from[0];
        let wy = cloud.pos[1] - from[1];
        let wz = cloud.pos[2] - from[2];
        ((wx * vx + wy * vy + wz * vz) / len_sq).clamp(0.0, 1.0)
    };
    let px = from[0] + vx * t - cloud.pos[0];
    let py = from[1] + vy * t - cloud.pos[1];
    let pz = from[2] + vz * t - cloud.pos[2];
    let r = cloud.radius_m * 0.95;
    px * px + py * py + pz * pz <= r * r
}

fn segment_hits_sphere(a: [f32; 3], b: [f32; 3], center: [f32; 3], radius: f32) -> Option<f32> {
    let vx = b[0] - a[0];
    let vy = b[1] - a[1];
    let vz = b[2] - a[2];
    let len_sq = vx * vx + vy * vy + vz * vz;
    let t = if len_sq < 1e-6 {
        0.0
    } else {
        let wx = center[0] - a[0];
        let wy = center[1] - a[1];
        let wz = center[2] - a[2];
        ((wx * vx + wy * vy + wz * vz) / len_sq).clamp(0.0, 1.0)
    };
    let px = a[0] + vx * t - center[0];
    let py = a[1] + vy * t - center[1];
    let pz = a[2] + vz * t - center[2];
    if px * px + py * py + pz * pz <= radius * radius {
        Some(t)
    } else {
        None
    }
}

/// Classifies hit direction relative to target's hull orientation (`local +Z = (sin yaw, 0, cos yaw)`).
/// `to_shooter_xz` points from the target toward the incoming threat.
pub fn armor_arc(target_hull_yaw: f32, to_shooter_xz: [f32; 2], is_top_attack: bool) -> ArmorArc {
    if is_top_attack {
        return ArmorArc::Top;
    }
    let len = (to_shooter_xz[0] * to_shooter_xz[0] + to_shooter_xz[1] * to_shooter_xz[1]).sqrt();
    if len < 1e-5 {
        return ArmorArc::Front;
    }
    let sx = to_shooter_xz[0] / len;
    let sz = to_shooter_xz[1] / len;
    let fx = target_hull_yaw.sin();
    let fz = target_hull_yaw.cos();
    let dot = fx * sx + fz * sz;
    if dot >= 0.5 {
        ArmorArc::Front
    } else if dot <= -0.5 {
        ArmorArc::Rear
    } else {
        ArmorArc::Side
    }
}

fn find_archetype(cfg: &NationConfig, role: UnitRole) -> UnitArchetype {
    cfg.units
        .iter()
        .find(|u| u.role == role)
        .cloned()
        .unwrap_or_else(|| cfg.units[0].clone())
}

fn nation_code(nation: NationId) -> &'static str {
    nation.short_code()
}

fn unit_eye_pos(unit: &SimUnit, other_pos: [f32; 3], map: &MapData) -> [f32; 3] {
    if unit.archetype.role.is_air() {
        return [unit.pos[0], unit.pos[1] + 0.5, unit.pos[2]];
    }
    if let Some(bi) = unit.garrisoned_building {
        if let Some(b) = map.buildings.get(bi) {
            let dx = other_pos[0] - b.pos[0];
            let dz = other_pos[2] - b.pos[2];
            let d = (dx * dx + dz * dz).sqrt();
            let half = b.aabb_half_extents_xz();
            let push = (half[0].max(half[1]) + 3.5).min((d - 1.0).max(0.0));
            let y = b.pos[1] + (b.size[1] * 0.65).clamp(3.5, 7.5);
            if d > 1.0 {
                return [
                    b.pos[0] + (dx / d) * push,
                    y,
                    b.pos[2] + (dz / d) * push,
                ];
            }
            return [b.pos[0], y, b.pos[2]];
        }
    }
    let h_off = if unit.archetype.role.is_infantry() {
        1.65
    } else {
        2.4
    };
    [unit.pos[0], unit.pos[1] + h_off, unit.pos[2]]
}

fn is_point_near_any_building(map: &MapData, x: f32, z: f32, margin: f32) -> bool {
    for b in &map.buildings {
        if point_in_building_xz(b, x, z, margin) {
            return true;
        }
    }
    false
}

fn is_point_near_any_tree(map: &MapData, x: f32, z: f32, radius: f32) -> bool {
    let r2 = radius * radius;
    for t in &map.trees {
        let dx = t.pos[0] - x;
        let dz = t.pos[2] - z;
        if dx * dx + dz * dz <= r2 {
            return true;
        }
    }
    false
}

/// Deterministic, headless WARNO-inspired tactical simulation world.
#[derive(Clone, Debug)]
pub struct SimWorld {
    pub player_nation: NationId,
    pub side_nations: [NationId; 2],
    pub nations: NationCatalog,
    pub deu_cfg: NationConfig,
    pub rus_cfg: NationConfig,
    pub nav: NavGrid,
    pub rng: SimRng,
    pub sim_time_sec: f32,
    pub match_duration_sec: f32,
    pub vp_deu: f32,
    pub vp_rus: f32,
    pub vp_limit: f32,
    pub outcome: BattleOutcome,
    pub stats: BattleStats,
    pub units: Vec<SimUnit>,
    pub platoons: Vec<Platoon>,
    pub projectiles: Vec<Projectile>,
    pub smoke_clouds: Vec<SmokeCloud>,
    pub explosions: Vec<ExplosionEvent>,
    pub zones: Vec<CaptureZone>,
    pub combat_log: Vec<CombatLogEntry>,
    pub telemetry_events: Vec<String>,
    pub ai_enabled_deu: bool,
    pub ai_enabled_rus: bool,
    pub ai_difficulty: AiDifficulty,
    pub sandbox_mode: bool,
    pub fog_of_war_enabled: bool,
    pub mission_mode: MissionMode,
    pub prep_time_remaining: f32,
    pub cp_deu: f32,
    pub cp_rus: f32,
    pub tech_deu: TechTreeState,
    pub tech_rus: TechTreeState,
    pub homebases: Vec<HomebaseSite>,
    pub taskforces: Vec<CommanderTaskforce>,
    pub battle_scale: BattleScale,
    pub building_hp: Vec<f32>,
    pub building_max_hp: Vec<f32>,
    pub building_damage_version: u32,
    pub minefields: Vec<Minefield>,
    pub temp_bridges: Vec<TempBridge>,
    pub drones: Vec<ReconDrone>,
    pub counter_battery_pings: Vec<CounterBatteryPing>,
    pub drone_cooldown_deu: f32,
    pub drone_cooldown_rus: f32,
    pub weather_pref: WeatherPreference,
    pub weather: WeatherKind,
    prev_weather: WeatherKind,
    weather_blend: f32,
    weather_timer: f32,
    next_mine_id: u32,
    next_temp_bridge_id: u32,
    pub(crate) next_drone_id: u32,
    initial_hp_deu: f32,
    initial_hp_rus: f32,
    pub(crate) next_unit_id: u32,
    next_platoon_id: u32,
    next_proj_id: u32,
    spotting_timer: f32,
    ai_timer: f32,
    supply_timer: f32,
    commander_timer: f32,
    defense_assault_started_at: Option<f32>,
    defense_wave_spawned: bool,
    pub airstrike_charges_deu: u8,
    pub airstrike_charges_rus: u8,
    pub defense_timer_sec: f32,
    time_warn_120_sent: bool,
    time_warn_45_sent: bool,
    pub(crate) last_ai_airstrike_deu: f32,
    pub(crate) last_ai_airstrike_rus: f32,
    pub(crate) last_ai_econ_deu: f32,
    pub(crate) last_ai_econ_rus: f32,
    pub(crate) ai_brains: [AiBrainState; MAX_PLAYERS],
    pub(crate) ai_next_think: [f32; MAX_PLAYERS],
    pub(crate) ai_difficulty_override: [Option<AiDifficulty>; MAX_PLAYERS],
    // Multi-player (2–4 slots, teams/FFA, LAN host-authoritative).
    pub local_player_id: PlayerId,
    pub players: Vec<SimPlayerState>,
    pub team_vp: [f32; MAX_PLAYERS],
    pub is_multiplayer: bool,
    pub rules: MatchRules,
    pub uses_live_economy: bool,
    pub snapshot_seq: u64,
}

impl SimWorld {
    fn empty(
        map: &MapData,
        player_nation: NationId,
        deu_cfg: NationConfig,
        rus_cfg: NationConfig,
        seed: u64,
        ai_enabled_deu: bool,
        ai_enabled_rus: bool,
    ) -> Self {
        let side_nations = [NationId::Germany, NationId::Russia];
        let nations = NationCatalog::from_pair(deu_cfg, rus_cfg);
        Self::empty_with_catalog(
            map,
            player_nation,
            side_nations,
            nations,
            seed,
            ai_enabled_deu,
            ai_enabled_rus,
        )
    }

    fn empty_with_catalog(
        map: &MapData,
        player_nation: NationId,
        side_nations: [NationId; 2],
        nations: NationCatalog,
        seed: u64,
        ai_enabled_deu: bool,
        ai_enabled_rus: bool,
    ) -> Self {
        let deu_cfg = nations.get(NationId::Germany).clone();
        let rus_cfg = nations.get(NationId::Russia).clone();
        let mut building_hp = Vec::with_capacity(map.buildings.len());
        let mut building_max_hp = Vec::with_capacity(map.buildings.len());
        for b in &map.buildings {
            let max_hp = building_max_hp_for_kind(b.kind);
            building_hp.push(max_hp);
            building_max_hp.push(max_hp);
        }
        let default_hb = |side: u8| -> HomebaseSite {
            map.homebases
                .iter()
                .find(|h| h.side == side)
                .cloned()
                .unwrap_or_else(|| {
                    let x = if side == 0 {
                        map.size_m * 0.14
                    } else {
                        map.size_m * 0.86
                    };
                    let z = map.size_m * 0.5;
                    HomebaseSite {
                        side,
                        center: [x, z],
                        yaw: if side == 0 { 0.0 } else { PI },
                        helipad: [x, (z + 60.0).min(map.size_m - 40.0)],
                        runway_start: [(x - 90.0).max(40.0), (z - 70.0).max(40.0)],
                        runway_end: [(x + 90.0).min(map.size_m - 40.0), (z - 70.0).max(40.0)],
                    }
                })
        };
        let local_player_id = if player_nation == side_nations[0] {
            PlayerId(0)
        } else {
            PlayerId(1)
        };
        let players = vec![
            SimPlayerState {
                id: PlayerId(0),
                name: side_nations[0].label_de().to_string(),
                nation: side_nations[0],
                team: 0,
                color: player_color(PlayerId(0)),
                is_ai: ai_enabled_deu,
                ai_difficulty: AiDifficulty::Medium,
                cp: BASE_START_CP,
                cp_income_per_sec: 0.0,
                vp: 0.0,
                tech: TechTreeState::default(),
                airstrike_charges: 0,
                drone_cooldown: 0.0,
                initial_hp: 0.0,
                strength_pct: 100.0,
                kills: 0,
                losses: 0,
                homebase: default_hb(0),
                last_ai_airstrike: -60.0,
                last_ai_econ: -60.0,
            },
            SimPlayerState {
                id: PlayerId(1),
                name: side_nations[1].label_de().to_string(),
                nation: side_nations[1],
                team: 1,
                color: player_color(PlayerId(1)),
                is_ai: ai_enabled_rus,
                ai_difficulty: AiDifficulty::Medium,
                cp: BASE_START_CP,
                cp_income_per_sec: 0.0,
                vp: 0.0,
                tech: TechTreeState::default(),
                airstrike_charges: 0,
                drone_cooldown: 0.0,
                initial_hp: 0.0,
                strength_pct: 100.0,
                kills: 0,
                losses: 0,
                homebase: default_hb(1),
                last_ai_airstrike: -60.0,
                last_ai_econ: -60.0,
            },
        ];
        Self {
            player_nation,
            side_nations,
            nations,
            deu_cfg,
            rus_cfg,
            nav: NavGrid::build(map),
            rng: SimRng::new(seed),
            sim_time_sec: 0.0,
            match_duration_sec: 1200.0,
            vp_deu: 0.0,
            vp_rus: 0.0,
            vp_limit: 1000.0,
            outcome: BattleOutcome::Ongoing,
            stats: BattleStats::default(),
            units: Vec::new(),
            platoons: Vec::new(),
            projectiles: Vec::new(),
            smoke_clouds: Vec::new(),
            explosions: Vec::new(),
            zones: Vec::new(),
            combat_log: Vec::new(),
            telemetry_events: Vec::new(),
            ai_enabled_deu,
            ai_enabled_rus,
            ai_difficulty: AiDifficulty::Medium,
            sandbox_mode: false,
            fog_of_war_enabled: true,
            mission_mode: MissionMode::Conquest,
            prep_time_remaining: 0.0,
            cp_deu: BASE_START_CP,
            cp_rus: BASE_START_CP,
            tech_deu: TechTreeState::default(),
            tech_rus: TechTreeState::default(),
            homebases: map.homebases.clone(),
            taskforces: Vec::new(),
            battle_scale: BattleScale::Small,
            building_hp,
            building_max_hp,
            building_damage_version: 0,
            minefields: Vec::new(),
            temp_bridges: Vec::new(),
            drones: Vec::new(),
            counter_battery_pings: Vec::new(),
            drone_cooldown_deu: 0.0,
            drone_cooldown_rus: 0.0,
            weather_pref: WeatherPreference::Dynamic,
            weather: WeatherKind::Clear,
            prev_weather: WeatherKind::Clear,
            weather_blend: 1.0,
            weather_timer: 135.0,
            next_mine_id: 1,
            next_temp_bridge_id: 1,
            next_drone_id: 1,
            initial_hp_deu: 0.0,
            initial_hp_rus: 0.0,
            next_unit_id: 1,
            next_platoon_id: 1,
            next_proj_id: 1,
            spotting_timer: 0.0,
            ai_timer: 0.5,
            supply_timer: SUPPLY_INTERVAL_SEC,
            commander_timer: COMMANDER_INTERVAL_SEC,
            defense_assault_started_at: None,
            defense_wave_spawned: false,
            airstrike_charges_deu: 0,
            airstrike_charges_rus: 0,
            defense_timer_sec: 0.0,
            time_warn_120_sent: false,
            time_warn_45_sent: false,
            last_ai_airstrike_deu: -60.0,
            last_ai_airstrike_rus: -60.0,
            last_ai_econ_deu: -60.0,
            last_ai_econ_rus: -60.0,
            ai_brains: std::array::from_fn(|_| AiBrainState::default()),
            ai_next_think: [0.5; MAX_PLAYERS],
            ai_difficulty_override: [None; MAX_PLAYERS],
            local_player_id,
            players,
            team_vp: [0.0; MAX_PLAYERS],
            is_multiplayer: false,
            rules: MatchRules::default(),
            uses_live_economy: true,
            snapshot_seq: 0,
        }
    }

    pub fn new_skirmish(
        map: &MapData,
        player_nation: NationId,
        deu_cfg: NationConfig,
        rus_cfg: NationConfig,
        scale: BattleScale,
        seed: u64,
    ) -> Self {
        Self::new_battle(
            map,
            player_nation,
            deu_cfg,
            rus_cfg,
            scale,
            MissionMode::Conquest,
            seed,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn new_battle(
        map: &MapData,
        player_nation: NationId,
        deu_cfg: NationConfig,
        rus_cfg: NationConfig,
        scale: BattleScale,
        mission_mode: MissionMode,
        seed: u64,
    ) -> Self {
        Self::new_battle_with_roster(
            map,
            player_nation,
            deu_cfg,
            rus_cfg,
            scale,
            mission_mode,
            seed,
            None,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn new_battle_with_roster(
        map: &MapData,
        player_nation: NationId,
        deu_cfg: NationConfig,
        rus_cfg: NationConfig,
        scale: BattleScale,
        mission_mode: MissionMode,
        seed: u64,
        player_roster: Option<&TeamRoster>,
    ) -> Self {
        let enemy_nation = player_nation.default_rival();
        let nations = NationCatalog::from_pair(deu_cfg, rus_cfg);
        Self::new_battle_full(
            map,
            player_nation,
            enemy_nation,
            nations,
            scale,
            mission_mode,
            seed,
            player_roster,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn new_battle_full(
        map: &MapData,
        player_nation: NationId,
        enemy_nation: NationId,
        nations: NationCatalog,
        scale: BattleScale,
        mission_mode: MissionMode,
        seed: u64,
        player_roster: Option<&TeamRoster>,
    ) -> Self {
        let enemy_nation = if enemy_nation == player_nation {
            player_nation.default_rival()
        } else {
            enemy_nation
        };
        let side_nations = if (player_nation == NationId::Germany && enemy_nation == NationId::Russia)
            || (player_nation == NationId::Russia && enemy_nation == NationId::Germany)
        {
            [NationId::Germany, NationId::Russia]
        } else {
            [player_nation, enemy_nation]
        };
        let ai_enabled_deu = side_nations[0] != player_nation;
        let ai_enabled_rus = side_nations[1] != player_nation;
        let mut world = Self::empty_with_catalog(
            map,
            player_nation,
            side_nations,
            nations,
            seed,
            ai_enabled_deu,
            ai_enabled_rus,
        );
        world.mission_mode = mission_mode;
        world.battle_scale = scale;
        world.match_duration_sec = mission_mode.match_duration_for(scale);
        let use_live_econ = mission_mode.uses_live_economy();
        let active_roster = player_roster.filter(|r| r.nation == player_nation);

        // Farther spawn separation: use map.homebases (side 0 = DEU, side 1 = RUS) when present,
        // else place near 14% and 86% of size_m (>= 2600m on 4km, >= 4000m on 6km).
        // Compute anchors FIRST so Conquest capture zones can be balanced symmetrically between sides.
        let axis = find_spawn_axis(map);
        let margin = (map.size_m * 0.06).clamp(36.0, 140.0);
        let half_span = map.size_m * 0.36; // 50% ± 36% = 14% and 86%
        let mid = [map.size_m * 0.5, map.size_m * 0.5];

        let deu_anchor = if let Some(hb) = map.homebases.iter().find(|h| h.side == 0) {
            world.safe_spawn_xz(map, hb.center, false)
        } else {
            let raw = [
                (mid[0] - axis[0] * half_span).clamp(margin, map.size_m - margin),
                (mid[1] - axis[1] * half_span).clamp(margin, map.size_m - margin),
            ];
            find_best_spawn_clearing(map, &world.nav, raw, [0.0, 0.0], 0.0, 0.0, 110.0)
        };
        let rus_anchor = if let Some(hb) = map.homebases.iter().find(|h| h.side == 1) {
            world.safe_spawn_xz(map, hb.center, false)
        } else {
            let raw = [
                (mid[0] + axis[0] * half_span).clamp(margin, map.size_m - margin),
                (mid[1] + axis[1] * half_span).clamp(margin, map.size_m - margin),
            ];
            find_best_spawn_clearing(map, &world.nav, raw, [0.0, 0.0], 0.0, 0.0, 110.0)
        };

        let tc = map.town_center;
        let bridge_center = if let Some(b) = map.bridges.first() {
            [0.5 * (b.start[0] + b.end[0]), 0.5 * (b.start[1] + b.end[1])]
        } else if map.river_enabled && !map.river_centerline.is_empty() {
            let mid_r = map.river_centerline[map.river_centerline.len() / 2];
            [
                mid_r[0].clamp(80.0, map.size_m - 80.0),
                mid_r[1].clamp(80.0, map.size_m - 80.0),
            ]
        } else {
            let off = (map.size_m * 0.14).min(240.0);
            [
                (tc[0] + off).clamp(80.0, map.size_m - 80.0),
                (tc[1] - off * 0.55).clamp(80.0, map.size_m - 80.0),
            ]
        };

        if mission_mode != MissionMode::Annihilation {
            let raw_high = map
                .landmark_ruin
                .unwrap_or_else(|| find_high_ground_zone(map, &world.nav, tc, bridge_center));
            if mission_mode == MissionMode::Conquest {
                let mut placed: Vec<[f32; 2]> = Vec::with_capacity(3);
                // Zone 1: Marktplatz (fairly balanced toward bisector if town is skewed).
                let z1 = pick_fair_zone_center(
                    map,
                    &world.nav,
                    tc,
                    deu_anchor,
                    rus_anchor,
                    &placed,
                    true,
                );
                placed.push(z1);
                world.zones.push(CaptureZone {
                    id: CaptureZoneId(1),
                    name: "Marktplatz".to_string(),
                    center: z1,
                    radius_m: 78.0,
                    owner: None,
                    contested: false,
                    capture_progress: 0.0,
                    owner_team: None,
                    owner_player: None,
                    capturing_team: None,
                    capture_strength: 0.0,
                });

                // Zone 2: Hauptbrücke (try fairest bridge first, else balanced bisector spot).
                let mut br_cand = bridge_center;
                if map.bridges.len() > 1 {
                    if let Some(best_b) = map.bridges.iter().min_by(|a, b| {
                        let am = [0.5 * (a.start[0] + a.end[0]), 0.5 * (a.start[1] + a.end[1])];
                        let bm = [0.5 * (b.start[0] + b.end[0]), 0.5 * (b.start[1] + b.end[1])];
                        let askew = (dist_xz(am, deu_anchor) - dist_xz(am, rus_anchor)).abs();
                        let bskew = (dist_xz(bm, deu_anchor) - dist_xz(bm, rus_anchor)).abs();
                        askew.total_cmp(&bskew)
                    }) {
                        br_cand = [
                            0.5 * (best_b.start[0] + best_b.end[0]),
                            0.5 * (best_b.start[1] + best_b.end[1]),
                        ];
                    }
                }
                let z2 = pick_fair_zone_center(
                    map,
                    &world.nav,
                    br_cand,
                    deu_anchor,
                    rus_anchor,
                    &placed,
                    true,
                );
                placed.push(z2);
                world.zones.push(CaptureZone {
                    id: CaptureZoneId(2),
                    name: "Hauptbrücke".to_string(),
                    center: z2,
                    radius_m: 72.0,
                    owner: None,
                    contested: false,
                    capture_progress: 0.0,
                    owner_team: None,
                    owner_player: None,
                    capturing_team: None,
                    capture_strength: 0.0,
                });

                // Zone 3: Strategische Höhe (balanced perpendicular bisector).
                let z3 = pick_fair_zone_center(
                    map,
                    &world.nav,
                    raw_high,
                    deu_anchor,
                    rus_anchor,
                    &placed,
                    false,
                );
                world.zones.push(CaptureZone {
                    id: CaptureZoneId(3),
                    name: "Strategische Höhe".to_string(),
                    center: z3,
                    radius_m: 72.0,
                    owner: None,
                    contested: false,
                    capture_progress: 0.0,
                    owner_team: None,
                    owner_player: None,
                    capturing_team: None,
                    capture_strength: 0.0,
                });
            } else {
                // Defense / Assault: keep landmark objectives centered on the town & bridge.
                world.zones.push(CaptureZone {
                    id: CaptureZoneId(1),
                    name: "Marktplatz".to_string(),
                    center: tc,
                    radius_m: 78.0,
                    owner: None,
                    contested: false,
                    capture_progress: 0.0,
                    owner_team: None,
                    owner_player: None,
                    capturing_team: None,
                    capture_strength: 0.0,
                });
                world.zones.push(CaptureZone {
                    id: CaptureZoneId(2),
                    name: "Hauptbrücke".to_string(),
                    center: bridge_center,
                    radius_m: 72.0,
                    owner: None,
                    contested: false,
                    capture_progress: 0.0,
                    owner_team: None,
                    owner_player: None,
                    capturing_team: None,
                    capture_strength: 0.0,
                });
                world.zones.push(CaptureZone {
                    id: CaptureZoneId(3),
                    name: "Strategische Höhe".to_string(),
                    center: raw_high,
                    radius_m: 72.0,
                    owner: None,
                    contested: false,
                    capture_progress: 0.0,
                    owner_team: None,
                    owner_player: None,
                    capturing_team: None,
                    capture_strength: 0.0,
                });
            }
        }

        let (mbt_n, ifv_n, recon_n, spg_n, aa_n, atgm_n, log_n) = match scale {
            BattleScale::Tiny => (1usize, 1usize, 1usize, 0usize, 0usize, 1usize, 0usize),
            BattleScale::Small => (3usize, 2usize, 2usize, 1usize, 0usize, 1usize, 1usize),
            BattleScale::Medium => (4, 4, 2, 2, 1, 2, 1),
            BattleScale::Large => (6, 6, 3, 3, 2, 2, 1),
            BattleScale::Huge => (10, 10, 4, 4, 3, 4, 2),
        };

        let enemy_nation = world.enemy_nation_of(player_nation);
        let (p_anchor, e_anchor) = if world.side_idx(player_nation) == 0 {
            (deu_anchor, rus_anchor)
        } else {
            (rus_anchor, deu_anchor)
        };
        let spawn_player_side =
            |w: &mut SimWorld, anchor: [f32; 2], yaw: f32, pre_load: bool, entrench: bool| {
                if let Some(roster) = active_roster {
                    w.spawn_from_roster(
                        map,
                        player_nation,
                        anchor,
                        yaw,
                        roster,
                        pre_load,
                        entrench,
                        bridge_center,
                    );
                } else {
                    w.spawn_battlegroup_ext(
                        map,
                        player_nation,
                        anchor,
                        yaw,
                        mbt_n,
                        ifv_n,
                        recon_n,
                        spg_n,
                        aa_n,
                        atgm_n,
                        log_n,
                        pre_load,
                        false,
                        entrench,
                        bridge_center,
                    );
                }
            };

        match mission_mode {
            MissionMode::Conquest | MissionMode::Annihilation => {
                let p_yaw = yaw_from_dir(tc[0] - p_anchor[0], tc[1] - p_anchor[1]);
                let e_yaw = yaw_from_dir(tc[0] - e_anchor[0], tc[1] - e_anchor[1]);
                spawn_player_side(&mut world, p_anchor, p_yaw, true, false);
                let ai_roster = {
                    let enemy_cfg = world.nation_cfg(enemy_nation);
                    let presets = builtin_presets_for(enemy_cfg, scale, mission_mode);
                    let preset_pool = if matches!(scale, BattleScale::Tiny | BattleScale::Small) {
                        3.min(presets.len())
                    } else {
                        presets.len()
                    };
                    let idx = (seed as usize)
                        .wrapping_mul(1103515245)
                        .wrapping_add(12345)
                        % preset_pool.max(1);
                    presets[idx].roster.clone()
                };
                world.spawn_from_roster(
                    map,
                    enemy_nation,
                    e_anchor,
                    e_yaw,
                    &ai_roster,
                    true,
                    false,
                    bridge_center,
                );
            }
            MissionMode::Defense => {
                world.prep_time_remaining = 90.0;
                let def_yaw = yaw_from_dir(e_anchor[0] - tc[0], e_anchor[1] - tc[1]);
                let atk_yaw = yaw_from_dir(tc[0] - e_anchor[0], tc[1] - e_anchor[1]);
                let prog = if world.side_idx(player_nation) == 0 { 1.0 } else { -1.0 };
                for z in &mut world.zones {
                    z.owner = Some(player_nation);
                    z.capture_progress = prog;
                }
                let def_pos = find_exterior_defense_spawn(map, &world.nav, tc, e_anchor);
                spawn_player_side(&mut world, def_pos, def_yaw, false, true);
                world.spawn_battlegroup_ext(
                    map,
                    enemy_nation,
                    e_anchor,
                    atk_yaw,
                    mbt_n,
                    ifv_n,
                    recon_n,
                    spg_n,
                    aa_n,
                    atgm_n,
                    log_n,
                    true,
                    false,
                    false,
                    bridge_center,
                );
            }
            MissionMode::Assault => {
                let atk_yaw = yaw_from_dir(tc[0] - p_anchor[0], tc[1] - p_anchor[1]);
                let def_yaw = yaw_from_dir(p_anchor[0] - tc[0], p_anchor[1] - tc[1]);
                let prog = if world.side_idx(enemy_nation) == 0 { 1.0 } else { -1.0 };
                for z in &mut world.zones {
                    z.owner = Some(enemy_nation);
                    z.capture_progress = prog;
                }
                spawn_player_side(&mut world, p_anchor, atk_yaw, true, false);
                let def_pos = find_exterior_defense_spawn(map, &world.nav, tc, p_anchor);
                world.spawn_battlegroup_ext(
                    map,
                    enemy_nation,
                    def_pos,
                    def_yaw,
                    mbt_n,
                    ifv_n,
                    recon_n,
                    spg_n,
                    aa_n,
                    atgm_n,
                    log_n,
                    false,
                    false,
                    true,
                    bridge_center,
                );
            }
        }

        // Fixed-force setup for Assault & Defense (no live BP / reinforcement economy).
        world.uses_live_economy = use_live_econ;
        if !use_live_econ {
            world.cp_deu = 0.0;
            world.cp_rus = 0.0;
            if let Some(roster) = active_roster {
                world.apply_prebattle_doctrines(player_nation, &roster.doctrines);
                *world.airstrike_charges_mut(player_nation) = roster.airstrike_sorties;
            }
        }

        // Snapshot initial combat HP for strength % readout and Annihilation victory condition.
        let s0 = world.side_nations[0];
        let s1 = world.side_nations[1];
        world.initial_hp_deu = world
            .units
            .iter()
            .filter(|u| u.nation == s0 && !u.archetype.role.is_strike_aircraft())
            .map(|u| u.max_hp)
            .sum();
        world.initial_hp_rus = world
            .units
            .iter()
            .filter(|u| u.nation == s1 && !u.archetype.role.is_strike_aircraft())
            .map(|u| u.max_hp)
            .sum();

        let dur_min = (world.match_duration_sec / 60.0).round() as u32;
        let mode_msg = match mission_mode {
            MissionMode::Conquest => {
                format!("Gefecht gestartet ({}) — Eroberung, 3 Zonen aktiv.", scale.short_de())
            }
            MissionMode::Annihilation => {
                format!("Vernichtungsschlacht ({}) — Feind unter 12% bringen!", scale.short_de())
            }
            MissionMode::Defense => {
                format!("Verteidigung (Feste Streitmacht): 90s Aufbau, dann {dur_min} Min halten!")
            }
            MissionMode::Assault => {
                format!("Angriff (Feste Streitmacht): Alle 3 Zonen in {dur_min} Min erobern!")
            }
        };
        world.log_event(None, mode_msg);
        let grid = BuildingGrid::build(map);
        world.update_spotting(map, &grid);
        world
    }

    /// Creates an open-ended interactive Sandbox / Debug world with both AIs off,
    /// Fog of War off, Tier II & III unlocked, and standard capture zones for AI tests.
    pub fn new_sandbox(
        map: &MapData,
        player_nation: NationId,
        deu_cfg: NationConfig,
        rus_cfg: NationConfig,
        seed: u64,
    ) -> Self {
        let enemy_nation = player_nation.default_rival();
        let nations = NationCatalog::from_pair(deu_cfg, rus_cfg);
        Self::new_sandbox_full(map, player_nation, enemy_nation, nations, seed)
    }

    pub fn new_sandbox_full(
        map: &MapData,
        player_nation: NationId,
        enemy_nation: NationId,
        nations: NationCatalog,
        seed: u64,
    ) -> Self {
        let enemy_nation = if enemy_nation == player_nation {
            player_nation.default_rival()
        } else {
            enemy_nation
        };
        let side_nations = if (player_nation == NationId::Germany && enemy_nation == NationId::Russia)
            || (player_nation == NationId::Russia && enemy_nation == NationId::Germany)
        {
            [NationId::Germany, NationId::Russia]
        } else {
            [player_nation, enemy_nation]
        };
        let mut world = Self::empty_with_catalog(
            map,
            player_nation,
            side_nations,
            nations,
            seed,
            false,
            false,
        );
        world.sandbox_mode = true;
        world.fog_of_war_enabled = false;
        world.cp_deu = 99_999.0;
        world.cp_rus = 99_999.0;
        world.match_duration_sec = 9999.0;
        world.tech_deu.unlocked = vec![TechUpgradeId::UnlockTier2, TechUpgradeId::UnlockTier3];
        world.tech_rus.unlocked = vec![TechUpgradeId::UnlockTier2, TechUpgradeId::UnlockTier3];

        let tc = map.town_center;
        let bridge_center = if let Some(b) = map.bridges.first() {
            [0.5 * (b.start[0] + b.end[0]), 0.5 * (b.start[1] + b.end[1])]
        } else if map.river_enabled && !map.river_centerline.is_empty() {
            let mid = map.river_centerline[map.river_centerline.len() / 2];
            [
                mid[0].clamp(80.0, map.size_m - 80.0),
                mid[1].clamp(80.0, map.size_m - 80.0),
            ]
        } else {
            let off = (map.size_m * 0.14).min(240.0);
            [
                (tc[0] + off).clamp(80.0, map.size_m - 80.0),
                (tc[1] - off * 0.55).clamp(80.0, map.size_m - 80.0),
            ]
        };
        world.zones.push(CaptureZone {
            id: CaptureZoneId(1),
            name: "Marktplatz".to_string(),
            center: tc,
            radius_m: 78.0,
            owner: None,
            contested: false,
            capture_progress: 0.0,
            owner_team: None,
            owner_player: None,
            capturing_team: None,
            capture_strength: 0.0,
        });
        world.zones.push(CaptureZone {
            id: CaptureZoneId(2),
            name: "Hauptbrücke".to_string(),
            center: bridge_center,
            radius_m: 72.0,
            owner: None,
            contested: false,
            capture_progress: 0.0,
            owner_team: None,
            owner_player: None,
            capturing_team: None,
            capture_strength: 0.0,
        });
        let high_center = map
            .landmark_ruin
            .unwrap_or_else(|| find_high_ground_zone(map, &world.nav, tc, bridge_center));
        world.zones.push(CaptureZone {
            id: CaptureZoneId(3),
            name: "Strategische Höhe".to_string(),
            center: high_center,
            radius_m: 72.0,
            owner: None,
            contested: false,
            capture_progress: 0.0,
            owner_team: None,
            owner_player: None,
            capturing_team: None,
            capture_strength: 0.0,
        });
        world.log_event(
            None,
            "Sandbox / Debug-Modus gestartet — Einheiten frei platzieren & testen!".to_string(),
        );
        world
    }

    pub fn sandbox_spawn_units(
        &mut self,
        map: &MapData,
        nation: NationId,
        archetype_id: &str,
        center_xz: [f32; 2],
        count: usize,
    ) -> Vec<UnitId> {
        let arch = self
            .nation_cfg(nation)
            .units
            .iter()
            .find(|a| a.id == archetype_id)
            .cloned();
        let Some(arch) = arch else {
            return Vec::new();
        };

        let n = count.clamp(1, 6);
        let clamped = [
            center_xz[0].clamp(24.0, map.size_m - 24.0),
            center_xz[1].clamp(24.0, map.size_m - 24.0),
        ];
        let yaw = yaw_from_dir(
            map.town_center[0] - clamped[0],
            map.town_center[1] - clamped[1],
        );
        let right = [yaw.cos(), -yaw.sin()];
        let pid = if let Some(p) = self
            .platoons
            .iter()
            .find(|p| p.nation == nation && p.name == "Sandbox-Trupp")
        {
            p.id
        } else {
            let id = self.alloc_platoon_id();
            self.platoons.push(Platoon {
                id,
                nation,
                owner: self.owner_for_nation(nation),
                name: "Sandbox-Trupp".to_string(),
                role_summary: "Frei platzierte Einheiten".to_string(),
                unit_ids: Vec::new(),
            });
            id
        };

        let spacing = if arch.role.is_infantry() { 9.0 } else { 15.0 };
        let mut ids = Vec::with_capacity(n);
        for k in 0..n {
            let off = (k as f32 - (n - 1) as f32 * 0.5) * spacing;
            let raw = [
                (clamped[0] + right[0] * off).clamp(16.0, map.size_m - 16.0),
                (clamped[1] + right[1] * off).clamp(16.0, map.size_m - 16.0),
            ];
        let pos = if arch.role.is_helicopter() || arch.role.is_aircraft() {
                raw
            } else {
                self.safe_spawn_xz(map, raw, arch.role.is_infantry())
            };
            let is_air_jet = arch.role.is_aircraft();
            let cs = format_callsign(nation, arch.role, self.next_unit_id as usize);
            let uid = self.spawn_unit(map, pid, nation, arch.clone(), cs, pos, yaw);
            if is_air_jet {
                if let Some(u) = self.find_unit_mut(uid) {
                    u.jet_mission = if arch.role.is_strike_aircraft() {
                        JetMission::CloseAirSupport
                    } else {
                        JetMission::AirSuperiority
                    };
                    u.order = UnitOrder::AirPatrol { center: clamped };
                    u.waypoints = vec![clamped];
                }
            }
            if let Some(p) = self.platoons.iter_mut().find(|p| p.id == pid) {
                p.unit_ids.push(uid);
            }
            ids.push(uid);
        }
        let grid = BuildingGrid::build(map);
        self.update_spotting(map, &grid);
        self.log_event(
            Some(nation),
            format!("Sandbox: {n}× {} platziert.", arch.name),
        );
        ids
    }

    pub fn sandbox_delete_near(&mut self, xz: [f32; 2], radius_m: f32) -> usize {
        let mut removed_ids = Vec::new();
        for u in &self.units {
            if dist_xz([u.pos[0], u.pos[2]], xz) <= radius_m {
                removed_ids.push(u.id);
            }
        }
        if removed_ids.is_empty() {
            return 0;
        }
        self.units.retain(|u| !removed_ids.contains(&u.id));
        for u in &mut self.units {
            u.passengers.retain(|p| !removed_ids.contains(p));
            if u.current_target.is_some_and(|t| removed_ids.contains(&t)) {
                u.current_target = None;
            }
            if u.loaded_in.is_some_and(|t| removed_ids.contains(&t)) {
                u.loaded_in = None;
            }
        }
        for p in &mut self.platoons {
            p.unit_ids.retain(|id| !removed_ids.contains(id));
        }
        for tf in &mut self.taskforces {
            tf.unit_ids.retain(|id| !removed_ids.contains(id));
        }
        removed_ids.len()
    }

    pub fn sandbox_clear_units(&mut self, nation_filter: Option<NationId>) {
        match nation_filter {
            Some(nat) => {
                let removed: Vec<UnitId> = self
                    .units
                    .iter()
                    .filter(|u| u.nation == nat)
                    .map(|u| u.id)
                    .collect();
                self.units.retain(|u| u.nation != nat);
                self.platoons.retain(|p| p.nation != nat);
                self.taskforces.retain(|tf| tf.nation != nat);
                self.drones.retain(|d| d.nation != nat);
                self.minefields.retain(|m| m.nation != nat);
                self.projectiles.retain(|p| p.nation != nat);
                for u in &mut self.units {
                    if u.current_target.is_some_and(|t| removed.contains(&t)) {
                        u.current_target = None;
                    }
                }
                self.log_event(
                    Some(nat),
                    format!("Sandbox: {} Einheiten entfernt.", nation_code(nat)),
                );
            }
            None => {
                self.units.clear();
                self.platoons.clear();
                self.taskforces.clear();
                self.projectiles.clear();
                self.smoke_clouds.clear();
                self.explosions.clear();
                self.minefields.clear();
                self.drones.clear();
                self.temp_bridges.clear();
                self.counter_battery_pings.clear();
                self.drone_cooldown_deu = 0.0;
                self.drone_cooldown_rus = 0.0;
                self.stats = BattleStats::default();
                self.log_event(None, "Sandbox: Karte geleert.".to_string());
            }
        }
    }

    pub fn sandbox_clear_temp_bridges(&mut self, map: &MapData) {
        self.temp_bridges.clear();
        self.nav = NavGrid::build(map);
    }

    pub fn sandbox_heal_rearm_all(&mut self) {
        let deu_aps = self.tech_deu.has_aps();
        let rus_aps = self.tech_rus.has_aps();
        let deu_mines = self.tech_deu.has_ambush_camo() || self.tech_deu.has_field_engineers();
        let rus_mines = self.tech_rus.has_ambush_camo() || self.tech_rus.has_field_engineers();
        for u in &mut self.units {
            if !u.alive {
                continue;
            }
            u.hp = u.max_hp;
            u.morale = 100.0;
            u.ammo = u.archetype.ammo_capacity;
            u.atgm_ammo = u.archetype.secondary_atgm_ammo;
            u.fuel = u.archetype.fuel_capacity;
            u.smoke_charges = u.archetype.smoke_charges;
            u.flares = if u.archetype.role.is_interceptor() {
                6
            } else if u.archetype.role.is_air() {
                4
            } else {
                0
            };
            u.bridge_kits = if u.archetype.role.is_bridge_layer() {
                1
            } else {
                0
            };
            u.supply_remaining = u.archetype.supply_capacity;
            u.reload_timer = 0.0;
            u.atgm_reload_timer = 0.0;
            u.mine_slow_timer = 0.0;
            let has_aps = if u.nation == NationId::Germany { deu_aps } else { rus_aps };
            u.aps_charges = if has_aps
                && matches!(
                    u.archetype.role,
                    UnitRole::MainBattleTank | UnitRole::InfantryFightingVehicle
                )
            {
                3
            } else {
                0
            };
            let mine_base = if matches!(u.archetype.role, UnitRole::LineInfantry | UnitRole::Recon) {
                1u8
            } else if u.archetype.role.is_logistics() {
                2u8
            } else {
                0u8
            };
            let has_mine_bonus = if u.nation == NationId::Germany {
                deu_mines
            } else {
                rus_mines
            };
            u.mine_kits = mine_base
                + if has_mine_bonus
                    && matches!(
                        u.archetype.role,
                        UnitRole::LineInfantry | UnitRole::Recon | UnitRole::Logistics
                    )
                {
                    1
                } else {
                    0
                };
        }
        self.drone_cooldown_deu = 0.0;
        self.drone_cooldown_rus = 0.0;
        self.log_event(
            None,
            "Sandbox: Alle Einheiten geheilt & aufmunitioniert.".to_string(),
        );
    }

    pub fn sandbox_toggle_doctrine(&mut self, nation: NationId, upg: TechUpgradeId) {
        let tech = self.tech_mut(nation);
        if let Some(pos) = tech.unlocked.iter().position(|&id| id == upg) {
            tech.unlocked.remove(pos);
        } else {
            tech.unlocked.push(upg);
        }
        let has_aps = self.tech_for(nation).has_aps();
        let has_mine_b =
            self.tech_for(nation).has_ambush_camo() || self.tech_for(nation).has_field_engineers();
        for u in &mut self.units {
            if u.nation != nation || !u.alive {
                continue;
            }
            if matches!(
                u.archetype.role,
                UnitRole::MainBattleTank | UnitRole::InfantryFightingVehicle
            ) {
                u.aps_charges = if has_aps { 3 } else { 0 };
            }
            if matches!(
                u.archetype.role,
                UnitRole::LineInfantry | UnitRole::Recon | UnitRole::Logistics
            ) {
                let base = if u.archetype.role.is_logistics() { 2 } else { 1 };
                u.mine_kits = base + if has_mine_b { 1 } else { 0 };
            }
        }
    }

    pub fn sandbox_set_weather(&mut self, weather: WeatherKind) {
        self.weather_pref = WeatherPreference::Fixed(weather);
        self.weather = weather;
        self.prev_weather = weather;
        self.weather_blend = 1.0;
    }

    pub fn sandbox_set_ai(&mut self, nation: NationId, enabled: bool) {
        if self.side_idx(nation) == 0 {
            self.ai_enabled_deu = enabled;
        } else {
            self.ai_enabled_rus = enabled;
        }
    }

    pub fn sandbox_spawn_drone(&mut self, map: &MapData, nation: NationId, target_xz: [f32; 2]) -> u32 {
        let center = [
            target_xz[0].clamp(40.0, map.size_m - 40.0),
            target_xz[1].clamp(40.0, map.size_m - 40.0),
        ];
        let orbit_r = 85.0;
        let px = center[0] + orbit_r;
        let pz = center[1];
        let py = sample_walkable_y(map, px, pz) + 105.0;
        let id = self.next_drone_id;
        self.next_drone_id += 1;
        self.drones.push(ReconDrone {
            id,
            nation,
            owner: self.owner_for_nation(nation),
            center,
            pos: [px, py, pz],
            yaw: 0.0,
            orbit_angle: 0.0,
            remaining_sec: 35.0,
            hp: 28.0,
            max_hp: 28.0,
        });
        self.log_event(
            Some(nation),
            format!("Sandbox: {} Aufklärungsdrohne gestartet.", nation_code(nation)),
        );
        id
    }

    pub fn new_unit_showcase(
        map: &MapData,
        nation: NationId,
        deu_cfg: NationConfig,
        rus_cfg: NationConfig,
    ) -> Self {
        let mut world = Self::empty(map, nation, deu_cfg, rus_cfg, 1, false, false);
        let cfg = world.nation_cfg(nation).clone();

        let roles = [
            UnitRole::MainBattleTank,
            UnitRole::InfantryFightingVehicle,
            UnitRole::LineInfantry,
            UnitRole::Recon,
            UnitRole::SelfPropelledArtillery,
        ];
        let spacing = 14.0f32;
        let count = roles.len();
        let half_span = (count.saturating_sub(1) as f32) * spacing * 0.5;
        let line_center = find_unit_showcase_meadow(map, &world.nav, half_span + 16.0);

        let pid = world.alloc_platoon_id();
        let mut unit_ids = Vec::with_capacity(count);
        for (i, role) in roles.iter().enumerate() {
            let arch = find_archetype(&cfg, *role);
            let offset_x = (i as f32 - (count - 1) as f32 * 0.5) * spacing;
            let x = (line_center[0] + offset_x).clamp(8.0, map.size_m - 8.0);
            let z = line_center[1].clamp(8.0, map.size_m - 8.0);
            let callsign = format_callsign(nation, *role, i);
            let uid = world.spawn_unit(map, pid, nation, arch, callsign, [x, z], 0.0);
            unit_ids.push(uid);
        }
        world.platoons.push(Platoon {
            id: pid,
            nation,
            owner: world.owner_for_nation(nation),
            name: "Fahrzeugschau".to_string(),
            role_summary: "Alle 5 Truppengattungen".to_string(),
            unit_ids,
        });
        world
    }

    pub fn new_action_showcase(
        map: &MapData,
        deu_cfg: NationConfig,
        rus_cfg: NationConfig,
        seed: u64,
    ) -> Self {
        let mut world = Self::empty(
            map,
            NationId::Germany,
            deu_cfg,
            rus_cfg,
            seed,
            true,
            true,
        );
        let grid = BuildingGrid::build(map);

        let half_corridor = (map.size_m * 0.28).clamp(180.0, 325.0);
        let (center, dir) = find_clear_los_corridor(map, &world.nav, &grid, half_corridor);
        let deu_anchor = [
            (center[0] - dir[0] * half_corridor).clamp(60.0, map.size_m - 60.0),
            (center[1] - dir[1] * half_corridor).clamp(60.0, map.size_m - 60.0),
        ];
        let rus_anchor = [
            (center[0] + dir[0] * half_corridor).clamp(60.0, map.size_m - 60.0),
            (center[1] + dir[1] * half_corridor).clamp(60.0, map.size_m - 60.0),
        ];

        world.zones.push(CaptureZone {
            id: CaptureZoneId(1),
            name: "Gefechtsfeld".to_string(),
            center,
            radius_m: 78.0,
            owner: None,
            contested: false,
            capture_progress: 0.0,
            owner_team: None,
            owner_player: None,
            capturing_team: None,
            capture_strength: 0.0,
        });

        let deu_yaw = yaw_from_dir(dir[0], dir[1]);
        let rus_yaw = yaw_from_dir(-dir[0], -dir[1]);

        let deu_ids = world.spawn_battlegroup(
            map,
            NationId::Germany,
            deu_anchor,
            deu_yaw,
            4,
            3,
            2,
            2,
            false,
            true,
        );
        let rus_ids = world.spawn_battlegroup(
            map,
            NationId::Russia,
            rus_anchor,
            rus_yaw,
            4,
            3,
            2,
            2,
            false,
            true,
        );

        let right = [-dir[1], dir[0]];
        // Issue live attack orders so tracers, ATGMs, explosions, and smoke ignite within seconds.
        let deu_direct: Vec<UnitId> = deu_ids
            .iter()
            .copied()
            .filter(|id| {
                world
                    .find_unit(*id)
                    .map_or(false, |u| !u.archetype.is_indirect)
            })
            .collect();
        let deu_arty: Vec<UnitId> = deu_ids
            .iter()
            .copied()
            .filter(|id| {
                world
                    .find_unit(*id)
                    .map_or(false, |u| u.archetype.is_indirect)
            })
            .collect();
        let rus_direct: Vec<UnitId> = rus_ids
            .iter()
            .copied()
            .filter(|id| {
                world
                    .find_unit(*id)
                    .map_or(false, |u| !u.archetype.is_indirect)
            })
            .collect();
        let rus_arty: Vec<UnitId> = rus_ids
            .iter()
            .copied()
            .filter(|id| {
                world
                    .find_unit(*id)
                    .map_or(false, |u| u.archetype.is_indirect)
            })
            .collect();

        world.issue_move_formation(
            map,
            &deu_direct,
            [center[0] - dir[0] * 110.0, center[1] - dir[1] * 110.0],
            OrderMoveMode::AttackMove,
        );
        world.issue_move_formation(
            map,
            &rus_direct,
            [center[0] + dir[0] * 110.0, center[1] + dir[1] * 110.0],
            OrderMoveMode::AttackMove,
        );

        // 3 HE artillery tubes + 1 smoke tube flanking slightly so smoke doesn't block all LOS.
        if let Some(&id0) = deu_arty.first() {
            world.issue_fire_position(&[id0], rus_anchor, false);
        }
        if let Some(&id1) = deu_arty.get(1) {
            world.issue_fire_position(
                &[id1],
                [center[0] + right[0] * 48.0, center[1] + right[1] * 48.0],
                true,
            );
        }
        for (i, &id) in rus_arty.iter().enumerate() {
            let lateral = (i as f32 - 0.5) * 38.0;
            world.issue_fire_position(
                &[id],
                [
                    deu_anchor[0] + right[0] * lateral,
                    deu_anchor[1] + right[1] * lateral,
                ],
                false,
            );
        }

        // Stagger initial reload timers slightly so volleys ripple continuously from second 1.
        for (idx, u) in world.units.iter_mut().enumerate() {
            if u.archetype.is_indirect {
                u.reload_timer = 0.6 + (idx % 3) as f32 * 0.7;
            } else {
                u.reload_timer = 0.15 + (idx % 5) as f32 * 0.35;
                u.atgm_reload_timer = 0.4 + (idx % 3) as f32 * 0.8;
            }
        }

        world.update_spotting(map, &grid);
        world
    }

    #[allow(clippy::too_many_arguments)]
    fn spawn_battlegroup(
        &mut self,
        map: &MapData,
        nation: NationId,
        anchor: [f32; 2],
        facing_yaw: f32,
        mbt_n: usize,
        ifv_n: usize,
        recon_n: usize,
        spg_n: usize,
        pre_load_infantry: bool,
        spawn_action_inf_outside: bool,
    ) -> Vec<UnitId> {
        self.spawn_battlegroup_ext(
            map,
            nation,
            anchor,
            facing_yaw,
            mbt_n,
            ifv_n,
            recon_n,
            spg_n,
            0,
            0,
            0,
            pre_load_infantry,
            spawn_action_inf_outside,
            false,
            map.town_center,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn spawn_from_roster(
        &mut self,
        map: &MapData,
        nation: NationId,
        anchor: [f32; 2],
        facing_yaw: f32,
        roster: &TeamRoster,
        pre_load_infantry: bool,
        entrench_town: bool,
        bridge_center: [f32; 2],
    ) -> Vec<UnitId> {
        let cfg = self.nation_cfg(nation).clone();
        let fwd = [facing_yaw.sin(), facing_yaw.cos()];
        let right = [-fwd[1], fwd[0]];

        let mut mbts = Vec::new();
        let mut ifvs = Vec::new();
        let mut infs = Vec::new();
        let mut recons = Vec::new();
        let mut spgs = Vec::new();
        let mut aas = Vec::new();
        let mut atgms = Vec::new();
        let mut logs = Vec::new();
        let mut helis = Vec::new();
        let mut interceptors = Vec::new();

        for e in &roster.entries {
            if e.count == 0 {
                continue;
            }
            let Some(arch) = cfg.units.iter().find(|a| a.id == e.archetype_id).cloned() else {
                continue;
            };
            for _ in 0..e.count {
                match arch.role {
                    UnitRole::MainBattleTank => mbts.push(arch.clone()),
                    UnitRole::InfantryFightingVehicle => ifvs.push(arch.clone()),
                    UnitRole::LineInfantry => infs.push(arch.clone()),
                    UnitRole::Recon => recons.push(arch.clone()),
                    UnitRole::SelfPropelledArtillery => spgs.push(arch.clone()),
                    UnitRole::AirDefense => aas.push(arch.clone()),
                    UnitRole::AtgmTeam => atgms.push(arch.clone()),
                    UnitRole::Logistics | UnitRole::BridgeLayer => logs.push(arch.clone()),
                    UnitRole::AttackHelicopter | UnitRole::TransportHelicopter => {
                        helis.push(arch.clone())
                    }
                    UnitRole::InterceptorAircraft | UnitRole::StrikeAircraft => {
                        interceptors.push(arch.clone())
                    }
                    UnitRole::CommandVehicle => mbts.push(arch.clone()),
                }
            }
        }

        let mut all_ids = Vec::new();
        let (mbt_name, ifv_name, rec_name, spg_name) = match nation {
            NationId::Germany => (
                "Panzerzug Leo",
                "Panzergrenadierzug",
                "Aufklärungszug",
                "Artilleriezug",
            ),
            NationId::Russia => (
                "Panzerzug T-90",
                "Mot-Schützenzug",
                "Aufklärungszug",
                "Artilleriezug",
            ),
            NationId::China => (
                "Panzerzug ZTZ-99A",
                "Sturm-Schützenzug",
                "Aufklärungszug",
                "Artilleriezug",
            ),
            NationId::France => (
                "Escadron Leclerc",
                "Compagnie VBCI",
                "Escadron AMX-10RC",
                "Batterie CAESAR",
            ),
            NationId::Britain => (
                "Armoured Troop Chally",
                "Warrior Company",
                "CVR(T) Recce",
                "AS-90 Battery",
            ),
        };

        // MBTs.
        if !mbts.is_empty() {
            let pid = self.alloc_platoon_id();
            let mut ids = Vec::with_capacity(mbts.len());
            let n = mbts.len();
            for (i, arch) in mbts.into_iter().enumerate() {
                let lat = (i as f32 - (n.saturating_sub(1) as f32) * 0.5) * 24.0;
                let row = (i / 6) as f32;
                let raw = [
                    anchor[0] + right[0] * lat + fwd[0] * (18.0 - row * 22.0),
                    anchor[1] + right[1] * lat + fwd[1] * (18.0 - row * 22.0),
                ];
                let pos = self.safe_spawn_xz(map, raw, false);
                let cs = format_callsign(nation, arch.role, i);
                let uid = self.spawn_unit(map, pid, nation, arch, cs, pos, facing_yaw);
                ids.push(uid);
                all_ids.push(uid);
            }
            self.platoons.push(Platoon {
                id: pid,
                nation,
                owner: self.owner_for_nation(nation),
                name: mbt_name.to_string(),
                role_summary: format!("{}× KPz", n),
                unit_ids: ids,
            });
        }

        // IFVs + Infantry (auto-loaded into available IFV seats when pre_load_infantry).
        if !ifvs.is_empty() || !infs.is_empty() {
            let pid = self.alloc_platoon_id();
            let mut ids = Vec::new();
            let mut free_ifvs: Vec<(UnitId, [f32; 2])> = Vec::new();
            let ifv_n = ifvs.len();
            let inf_n = infs.len();

            for (i, arch) in ifvs.into_iter().enumerate() {
                let lat = (i as f32 - (ifv_n.saturating_sub(1) as f32) * 0.5) * 26.0;
                let row = (i / 6) as f32;
                let raw = [
                    anchor[0] + right[0] * lat - fwd[0] * (16.0 + row * 22.0),
                    anchor[1] + right[1] * lat - fwd[1] * (16.0 + row * 22.0),
                ];
                let pos = self.safe_spawn_xz(map, raw, false);
                let uid = self.spawn_unit(
                    map,
                    pid,
                    nation,
                    arch,
                    format_callsign(nation, UnitRole::InfantryFightingVehicle, i),
                    pos,
                    facing_yaw,
                );
                free_ifvs.push((uid, pos));
                ids.push(uid);
                all_ids.push(uid);
            }

            for (i, arch) in infs.into_iter().enumerate() {
                let mount_ifv = if pre_load_infantry {
                    free_ifvs.get(i).copied()
                } else {
                    None
                };
                let inf_pos = if let Some((_, tp)) = mount_ifv {
                    tp
                } else {
                    let ilat = (i as f32 - (inf_n.saturating_sub(1) as f32) * 0.5) * 22.0;
                    let iraw = [
                        anchor[0] + right[0] * ilat + fwd[0] * 48.0,
                        anchor[1] + right[1] * ilat + fwd[1] * 48.0,
                    ];
                    self.safe_spawn_xz(map, iraw, true)
                };
                let inf_id = self.spawn_unit(
                    map,
                    pid,
                    nation,
                    arch,
                    format_callsign(nation, UnitRole::LineInfantry, i),
                    inf_pos,
                    facing_yaw,
                );
                if let Some((tid, _)) = mount_ifv {
                    if let Some(ifv) = self.find_unit_mut(tid) {
                        ifv.passengers.push(inf_id);
                    }
                    if let Some(inf) = self.find_unit_mut(inf_id) {
                        inf.loaded_in = Some(tid);
                    }
                }
                ids.push(inf_id);
                all_ids.push(inf_id);
            }

            let summary = match (ifv_n > 0, inf_n > 0) {
                (true, true) => format!("{ifv_n}× SPz / {inf_n}× INF"),
                (true, false) => format!("{ifv_n}× SPz"),
                _ => format!("{inf_n}× INF"),
            };
            self.platoons.push(Platoon {
                id: pid,
                nation,
                owner: self.owner_for_nation(nation),
                name: ifv_name.to_string(),
                role_summary: summary,
                unit_ids: ids,
            });
        }

        // Recon.
        if !recons.is_empty() {
            let pid = self.alloc_platoon_id();
            let mut ids = Vec::with_capacity(recons.len());
            let n = recons.len();
            for (i, arch) in recons.into_iter().enumerate() {
                let side = if i % 2 == 0 { -1.0 } else { 1.0 };
                let rank = (i / 2) as f32;
                let lat = side * (62.0 + rank * 22.0);
                let raw = [
                    anchor[0] + right[0] * lat + fwd[0] * 42.0,
                    anchor[1] + right[1] * lat + fwd[1] * 42.0,
                ];
                let pos = self.safe_spawn_xz(map, raw, false);
                let uid = self.spawn_unit(
                    map,
                    pid,
                    nation,
                    arch,
                    format_callsign(nation, UnitRole::Recon, i),
                    pos,
                    facing_yaw,
                );
                ids.push(uid);
                all_ids.push(uid);
            }
            self.platoons.push(Platoon {
                id: pid,
                nation,
                owner: self.owner_for_nation(nation),
                name: rec_name.to_string(),
                role_summary: format!("{n}× AUFK"),
                unit_ids: ids,
            });
        }

        // Artillery.
        if !spgs.is_empty() {
            let pid = self.alloc_platoon_id();
            let mut ids = Vec::with_capacity(spgs.len());
            let n = spgs.len();
            let back_dist = (map.size_m * 0.08).clamp(85.0, 155.0);
            for (i, arch) in spgs.into_iter().enumerate() {
                let lat = (i as f32 - (n.saturating_sub(1) as f32) * 0.5) * 32.0;
                let raw = [
                    anchor[0] + right[0] * lat - fwd[0] * back_dist,
                    anchor[1] + right[1] * lat - fwd[1] * back_dist,
                ];
                let pos = self.safe_spawn_xz(map, raw, false);
                let uid = self.spawn_unit(
                    map,
                    pid,
                    nation,
                    arch,
                    format_callsign(nation, UnitRole::SelfPropelledArtillery, i),
                    pos,
                    facing_yaw,
                );
                ids.push(uid);
                all_ids.push(uid);
            }
            self.platoons.push(Platoon {
                id: pid,
                nation,
                owner: self.owner_for_nation(nation),
                name: spg_name.to_string(),
                role_summary: format!("{n}× ART"),
                unit_ids: ids,
            });
        }

        // Entrench infantry into intact town/bridge buildings on Defense mode.
        if entrench_town && !map.buildings.is_empty() {
            let inf_ids: Vec<UnitId> = all_ids
                .iter()
                .copied()
                .filter(|&id| {
                    self.find_unit(id)
                        .is_some_and(|u| u.archetype.role.is_infantry() && u.loaded_in.is_none())
                })
                .collect();
            for inf_id in inf_ids {
                let mut best_b: Option<(usize, f32)> = None;
                for (bi, b) in map.buildings.iter().enumerate() {
                    if self.building_hp.get(bi).copied().unwrap_or(1.0) <= 0.0 {
                        continue;
                    }
                    if self.building_reserved_count(bi) >= b.max_garrison_squads.max(1) as usize {
                        continue;
                    }
                    let d_tc = dist_xz([b.pos[0], b.pos[2]], map.town_center);
                    let d_br = dist_xz([b.pos[0], b.pos[2]], bridge_center);
                    let score = d_tc.min(d_br + 20.0);
                    if score <= 240.0 && best_b.map_or(true, |(_, bs)| score < bs) {
                        best_b = Some((bi, score));
                    }
                }
                if let Some((bi, _)) = best_b {
                    let b = &map.buildings[bi];
                    if let Some(u) = self.find_unit_mut(inf_id) {
                        u.garrisoned_building = Some(bi);
                        u.pos = [b.pos[0], b.pos[1], b.pos[2]];
                    }
                }
            }
        }

        // Support platoon: AA, ATGM, LOG.
        if !aas.is_empty() || !atgms.is_empty() || !logs.is_empty() {
            let pid = self.alloc_platoon_id();
            let mut ids = Vec::new();
            let mut summary_parts = Vec::new();
            if !aas.is_empty() {
                let n = aas.len();
                for (i, arch) in aas.into_iter().enumerate() {
                    let lat = (i as f32 - (n.saturating_sub(1) as f32) * 0.5) * 34.0;
                    let raw = [
                        anchor[0] + right[0] * lat - fwd[0] * 48.0,
                        anchor[1] + right[1] * lat - fwd[1] * 48.0,
                    ];
                    let pos = self.safe_spawn_xz(map, raw, false);
                    let uid = self.spawn_unit(
                        map,
                        pid,
                        nation,
                        arch,
                        format_callsign(nation, UnitRole::AirDefense, i),
                        pos,
                        facing_yaw,
                    );
                    ids.push(uid);
                    all_ids.push(uid);
                }
                summary_parts.push(format!("{n}× FLAK"));
            }
            if !atgms.is_empty() {
                let n = atgms.len();
                for (i, arch) in atgms.into_iter().enumerate() {
                    let lat = if n == 1 {
                        36.0
                    } else {
                        (i as f32 - (n.saturating_sub(1) as f32) * 0.5) * 52.0
                    };
                    let base = if entrench_town { bridge_center } else { anchor };
                    let raw = [
                        base[0] + right[0] * lat + fwd[0] * (if entrench_town { -22.0 } else { 28.0 }),
                        base[1] + right[1] * lat + fwd[1] * (if entrench_town { -22.0 } else { 28.0 }),
                    ];
                    let pos = self.safe_spawn_xz(map, raw, false);
                    let uid = self.spawn_unit(
                        map,
                        pid,
                        nation,
                        arch,
                        format_callsign(nation, UnitRole::AtgmTeam, i),
                        pos,
                        facing_yaw,
                    );
                    ids.push(uid);
                    all_ids.push(uid);
                }
                summary_parts.push(format!("{n}× PAW"));
            }
            if !logs.is_empty() {
                let mut n_log = 0usize;
                let mut n_bru = 0usize;
                for (i, arch) in logs.into_iter().enumerate() {
                    let lat = 42.0 + i as f32 * 20.0;
                    let raw = [
                        anchor[0] + right[0] * lat - fwd[0] * 64.0,
                        anchor[1] + right[1] * lat - fwd[1] * 64.0,
                    ];
                    let pos = self.safe_spawn_xz(map, raw, false);
                    let role = arch.role;
                    if role.is_bridge_layer() {
                        n_bru += 1;
                    } else {
                        n_log += 1;
                    }
                    let uid = self.spawn_unit(
                        map,
                        pid,
                        nation,
                        arch,
                        format_callsign(nation, role, i),
                        pos,
                        facing_yaw,
                    );
                    ids.push(uid);
                    all_ids.push(uid);
                }
                if n_log > 0 {
                    summary_parts.push(format!("{n_log}× LOG"));
                }
                if n_bru > 0 {
                    summary_parts.push(format!("{n_bru}× BRÜ"));
                }
            }
            self.platoons.push(Platoon {
                id: pid,
                nation,
                owner: self.owner_for_nation(nation),
                name: "Unterstützungszug".to_string(),
                role_summary: summary_parts.join(" / "),
                unit_ids: ids,
            });
        }

        // Helicopters spawn at Homebase helipad.
        if !helis.is_empty() {
            let pid = self.alloc_platoon_id();
            let mut ids = Vec::with_capacity(helis.len());
            let n = helis.len();
            let hp_xz = self.helipad_for(map, nation);
            for (i, arch) in helis.into_iter().enumerate() {
                let lat = (i as f32 - (n.saturating_sub(1) as f32) * 0.5) * 38.0;
                let pos = [
                    (hp_xz[0] + right[0] * lat).clamp(32.0, map.size_m - 32.0),
                    (hp_xz[1] + right[1] * lat).clamp(32.0, map.size_m - 32.0),
                ];
                let role = arch.role;
                let uid = self.spawn_unit(
                    map,
                    pid,
                    nation,
                    arch,
                    format_callsign(nation, role, i),
                    pos,
                    facing_yaw,
                );
                ids.push(uid);
                all_ids.push(uid);
            }
            self.platoons.push(Platoon {
                id: pid,
                nation,
                owner: self.owner_for_nation(nation),
                name: "Heeresflieger".to_string(),
                role_summary: format!("{n}× HUB"),
                unit_ids: ids,
            });
        }

        // Owned Interceptors spawn airborne at Homebase runway on Combat Air Patrol.
        if !interceptors.is_empty() {
            let pid = self.alloc_platoon_id();
            let mut ids = Vec::with_capacity(interceptors.len());
            let n = interceptors.len();
            let rw_xz = self.runway_for(map, nation);
            for (i, arch) in interceptors.into_iter().enumerate() {
                let lat = (i as f32 - (n.saturating_sub(1) as f32) * 0.5) * 55.0;
                let pos = [
                    (rw_xz[0] + right[0] * lat).clamp(40.0, map.size_m - 40.0),
                    (rw_xz[1] + right[1] * lat).clamp(40.0, map.size_m - 40.0),
                ];
                let role = arch.role;
                let uid = self.spawn_unit(
                    map,
                    pid,
                    nation,
                    arch,
                    format_callsign(nation, role, i),
                    pos,
                    facing_yaw,
                );
                if let Some(u) = self.find_unit_mut(uid) {
                    u.jet_mission = if role.is_strike_aircraft() {
                        JetMission::CloseAirSupport
                    } else {
                        JetMission::AirSuperiority
                    };
                    u.order = UnitOrder::AirPatrol {
                        center: map.town_center,
                    };
                    u.waypoints = vec![map.town_center];
                }
                ids.push(uid);
                all_ids.push(uid);
            }
            self.platoons.push(Platoon {
                id: pid,
                nation,
                owner: self.owner_for_nation(nation),
                name: "Jagdstaffel".to_string(),
                role_summary: format!("{n}× ABJ"),
                unit_ids: ids,
            });
        }

        all_ids
    }

    fn apply_prebattle_doctrines(&mut self, nation: NationId, doctrines: &[TechUpgradeId]) {
        for &upg in doctrines {
            if matches!(upg, TechUpgradeId::UnlockTier2 | TechUpgradeId::UnlockTier3) {
                continue;
            }
            if self.tech_for(nation).has(upg) || self.tech_for(nation).is_blocked_by_sibling(upg) {
                continue;
            }
            self.tech_mut(nation).unlocked.push(upg);
            match upg {
                TechUpgradeId::DoctrineArmorAps => {
                    for u in &mut self.units {
                        if u.nation == nation && u.alive {
                            if matches!(
                                u.archetype.role,
                                UnitRole::MainBattleTank | UnitRole::InfantryFightingVehicle
                            ) {
                                u.aps_charges = u.aps_charges.max(3);
                            }
                            if !u.archetype.role.is_infantry()
                                && !u.archetype.role.is_air()
                                && !u.archetype.role.is_logistics()
                            {
                                u.smoke_charges = u.smoke_charges.saturating_add(2);
                            }
                        }
                    }
                }
                TechUpgradeId::DoctrineAmbushCamo | TechUpgradeId::DoctrineFieldEngineers => {
                    for u in &mut self.units {
                        if u.nation == nation
                            && u.alive
                            && matches!(
                                u.archetype.role,
                                UnitRole::LineInfantry | UnitRole::Recon | UnitRole::Logistics
                            )
                        {
                            u.mine_kits = u.mine_kits.saturating_add(1).min(3);
                        }
                    }
                }
                _ => {}
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn spawn_battlegroup_ext(
        &mut self,
        map: &MapData,
        nation: NationId,
        anchor: [f32; 2],
        facing_yaw: f32,
        mbt_n: usize,
        ifv_n: usize,
        recon_n: usize,
        spg_n: usize,
        aa_n: usize,
        atgm_n: usize,
        log_n: usize,
        pre_load_infantry: bool,
        spawn_action_inf_outside: bool,
        entrench_town: bool,
        bridge_center: [f32; 2],
    ) -> Vec<UnitId> {
        let cfg = self.nation_cfg(nation).clone();
        let fwd = [facing_yaw.sin(), facing_yaw.cos()];
        let right = [-fwd[1], fwd[0]];

        let mbt_arch = find_archetype(&cfg, UnitRole::MainBattleTank);
        let ifv_arch = find_archetype(&cfg, UnitRole::InfantryFightingVehicle);
        let inf_arch = find_archetype(&cfg, UnitRole::LineInfantry);
        let recon_arch = find_archetype(&cfg, UnitRole::Recon);
        let spg_arch = find_archetype(&cfg, UnitRole::SelfPropelledArtillery);

        let mut all_ids = Vec::new();
        let (mbt_name, ifv_name, rec_name, spg_name) = match nation {
            NationId::Germany => (
                "Panzerzug Leo",
                "Panzergrenadierzug",
                "Aufklärungszug",
                "Artilleriezug",
            ),
            NationId::Russia => (
                "Panzerzug T-90",
                "Mot-Schützenzug",
                "Aufklärungszug",
                "Artilleriezug",
            ),
            NationId::China => (
                "Panzerzug ZTZ-99A",
                "Sturm-Schützenzug",
                "Aufklärungszug",
                "Artilleriezug",
            ),
            NationId::France => (
                "Escadron Leclerc",
                "Compagnie VBCI",
                "Escadron AMX-10RC",
                "Batterie CAESAR",
            ),
            NationId::Britain => (
                "Armoured Troop Chally",
                "Warrior Company",
                "CVR(T) Recce",
                "AS-90 Battery",
            ),
        };

        // MBTs front center line (wrapped into neat ranks of 6 for large/huge divisions).
        if mbt_n > 0 {
            let pid_mbt = self.alloc_platoon_id();
            let mut mbt_ids = Vec::with_capacity(mbt_n);
            for i in 0..mbt_n {
                let col = i % 6;
                let row = i / 6;
                let row_cnt = (mbt_n - row * 6).min(6);
                let lat = (col as f32 - (row_cnt.saturating_sub(1) as f32) * 0.5) * 24.0;
                let depth = 18.0 - row as f32 * 22.0;
                let raw = [
                    anchor[0] + right[0] * lat + fwd[0] * depth,
                    anchor[1] + right[1] * lat + fwd[1] * depth,
                ];
                let pos = self.safe_spawn_xz(map, raw, false);
                let uid = self.spawn_unit(
                    map,
                    pid_mbt,
                    nation,
                    mbt_arch.clone(),
                    format_callsign(nation, UnitRole::MainBattleTank, i),
                    pos,
                    facing_yaw,
                );
                mbt_ids.push(uid);
                all_ids.push(uid);
            }
            self.platoons.push(Platoon {
                id: pid_mbt,
                nation,
                owner: self.owner_for_nation(nation),
                name: mbt_name.to_string(),
                role_summary: format!("{}× KPz", mbt_n),
                unit_ids: mbt_ids,
            });
        }

        // IFVs slightly behind MBTs (wrapped into ranks of 6) + Infantry.
        if ifv_n > 0 {
            let pid_ifv = self.alloc_platoon_id();
            let mut ifv_platoon_ids = Vec::new();
            let inf_count = if spawn_action_inf_outside {
                2.min(ifv_n)
            } else {
                ifv_n
            };
            for i in 0..ifv_n {
                let col = i % 6;
                let row = i / 6;
                let row_cnt = (ifv_n - row * 6).min(6);
                let lat = (col as f32 - (row_cnt.saturating_sub(1) as f32) * 0.5) * 26.0;
                let depth = -16.0 - row as f32 * 22.0;
                let raw = [
                    anchor[0] + right[0] * lat + fwd[0] * depth,
                    anchor[1] + right[1] * lat + fwd[1] * depth,
                ];
                let pos = self.safe_spawn_xz(map, raw, false);
                let ifv_id = self.spawn_unit(
                    map,
                    pid_ifv,
                    nation,
                    ifv_arch.clone(),
                    format_callsign(nation, UnitRole::InfantryFightingVehicle, i),
                    pos,
                    facing_yaw,
                );
                ifv_platoon_ids.push(ifv_id);
                all_ids.push(ifv_id);

                if i < inf_count {
                    let inf_pos = if pre_load_infantry {
                        pos
                    } else {
                        let icol = i % 6;
                        let irow = i / 6;
                        let irow_cnt = (inf_count - irow * 6).min(6);
                        let ilat = (icol as f32 - (irow_cnt.saturating_sub(1) as f32) * 0.5) * 32.0;
                        let idepth = 50.0 - irow as f32 * 18.0;
                        let iraw = [
                            anchor[0] + right[0] * ilat + fwd[0] * idepth,
                            anchor[1] + right[1] * ilat + fwd[1] * idepth,
                        ];
                        self.safe_spawn_xz(map, iraw, true)
                    };
                    let inf_id = self.spawn_unit(
                        map,
                        pid_ifv,
                        nation,
                        inf_arch.clone(),
                        format_callsign(nation, UnitRole::LineInfantry, i),
                        inf_pos,
                        facing_yaw,
                    );
                    if pre_load_infantry {
                        if let Some(ifv) = self.find_unit_mut(ifv_id) {
                            ifv.passengers.push(inf_id);
                        }
                        if let Some(inf) = self.find_unit_mut(inf_id) {
                            inf.loaded_in = Some(ifv_id);
                        }
                    }
                    ifv_platoon_ids.push(inf_id);
                    all_ids.push(inf_id);
                }
            }
            self.platoons.push(Platoon {
                id: pid_ifv,
                nation,
                owner: self.owner_for_nation(nation),
                name: ifv_name.to_string(),
                role_summary: format!("{}× SPz / {}× INF", ifv_n, inf_count),
                unit_ids: ifv_platoon_ids,
            });
        }

        // Recon on the forward flanks.
        if recon_n > 0 {
            let pid_rec = self.alloc_platoon_id();
            let mut rec_ids = Vec::with_capacity(recon_n);
            for i in 0..recon_n {
                let side = if i % 2 == 0 { -1.0 } else { 1.0 };
                let rank = (i / 2) as f32;
                let lat = side * (62.0 + rank * 22.0);
                let raw = [
                    anchor[0] + right[0] * lat + fwd[0] * 42.0,
                    anchor[1] + right[1] * lat + fwd[1] * 42.0,
                ];
                let pos = self.safe_spawn_xz(map, raw, false);
                let uid = self.spawn_unit(
                    map,
                    pid_rec,
                    nation,
                    recon_arch.clone(),
                    format_callsign(nation, UnitRole::Recon, i),
                    pos,
                    facing_yaw,
                );
                rec_ids.push(uid);
                all_ids.push(uid);
            }
            self.platoons.push(Platoon {
                id: pid_rec,
                nation,
                owner: self.owner_for_nation(nation),
                name: rec_name.to_string(),
                role_summary: format!("{}× AUFK", recon_n),
                unit_ids: rec_ids,
            });
        }

        // SPGs rearward.
        if spg_n > 0 {
            let pid_spg = self.alloc_platoon_id();
            let mut spg_ids = Vec::with_capacity(spg_n);
            let back_dist = (map.size_m * 0.08).clamp(85.0, 155.0);
            for i in 0..spg_n {
                let lat = (i as f32 - (spg_n.saturating_sub(1) as f32) * 0.5) * 32.0;
                let raw = [
                    anchor[0] + right[0] * lat - fwd[0] * back_dist,
                    anchor[1] + right[1] * lat - fwd[1] * back_dist,
                ];
                let pos = self.safe_spawn_xz(map, raw, false);
                let uid = self.spawn_unit(
                    map,
                    pid_spg,
                    nation,
                    spg_arch.clone(),
                    format_callsign(nation, UnitRole::SelfPropelledArtillery, i),
                    pos,
                    facing_yaw,
                );
                spg_ids.push(uid);
                all_ids.push(uid);
            }
            self.platoons.push(Platoon {
                id: pid_spg,
                nation,
                owner: self.owner_for_nation(nation),
                name: spg_name.to_string(),
                role_summary: format!("{}× ART", spg_n),
                unit_ids: spg_ids,
            });
        }

        // Entrench infantry into Altstadt buildings near town center & bridge for Defense/Assault modes.
        if entrench_town && !map.buildings.is_empty() {
            let inf_ids: Vec<UnitId> = all_ids
                .iter()
                .copied()
                .filter(|&id| {
                    self.find_unit(id)
                        .is_some_and(|u| u.archetype.role.is_infantry() && u.loaded_in.is_none())
                })
                .collect();
            for inf_id in inf_ids {
                let mut best_b: Option<(usize, f32)> = None;
                for (bi, b) in map.buildings.iter().enumerate() {
                    if self.building_reserved_count(bi) >= b.max_garrison_squads.max(1) as usize {
                        continue;
                    }
                    let d_tc = dist_xz([b.pos[0], b.pos[2]], map.town_center);
                    let d_br = dist_xz([b.pos[0], b.pos[2]], bridge_center);
                    let score = d_tc.min(d_br + 20.0);
                    if score <= 240.0 && best_b.map_or(true, |(_, bs)| score < bs) {
                        best_b = Some((bi, score));
                    }
                }
                if let Some((bi, _)) = best_b {
                    let b = &map.buildings[bi];
                    if let Some(u) = self.find_unit_mut(inf_id) {
                        u.garrisoned_building = Some(bi);
                        u.pos = [b.pos[0], b.pos[1], b.pos[2]];
                    }
                }
            }
        }

        // Support Platoon: AirDefense, AtgmTeam, Logistics.
        if aa_n > 0 || atgm_n > 0 || log_n > 0 {
            let pid_sup = self.alloc_platoon_id();
            let mut sup_ids = Vec::new();
            let mut summary_parts = Vec::new();

            if aa_n > 0 {
                let aa_arch = find_archetype(&cfg, UnitRole::AirDefense);
                for i in 0..aa_n {
                    let lat = (i as f32 - (aa_n.saturating_sub(1) as f32) * 0.5) * 34.0;
                    let raw = [
                        anchor[0] + right[0] * lat - fwd[0] * 48.0,
                        anchor[1] + right[1] * lat - fwd[1] * 48.0,
                    ];
                    let pos = self.safe_spawn_xz(map, raw, false);
                    let uid = self.spawn_unit(
                        map,
                        pid_sup,
                        nation,
                        aa_arch.clone(),
                        format_callsign(nation, UnitRole::AirDefense, i),
                        pos,
                        facing_yaw,
                    );
                    sup_ids.push(uid);
                    all_ids.push(uid);
                }
                summary_parts.push(format!("{}× FLAK", aa_n));
            }

            if atgm_n > 0 {
                let atgm_arch = find_archetype(&cfg, UnitRole::AtgmTeam);
                for i in 0..atgm_n {
                    let lat = if atgm_n == 1 {
                        36.0
                    } else {
                        (i as f32 - (atgm_n.saturating_sub(1) as f32) * 0.5) * 58.0
                    };
                    let base = if entrench_town { bridge_center } else { anchor };
                    let raw = [
                        base[0] + right[0] * lat + fwd[0] * (if entrench_town { -22.0 } else { 28.0 }),
                        base[1] + right[1] * lat + fwd[1] * (if entrench_town { -22.0 } else { 28.0 }),
                    ];
                    let pos = self.safe_spawn_xz(map, raw, false);
                    let uid = self.spawn_unit(
                        map,
                        pid_sup,
                        nation,
                        atgm_arch.clone(),
                        format_callsign(nation, UnitRole::AtgmTeam, i),
                        pos,
                        facing_yaw,
                    );
                    sup_ids.push(uid);
                    all_ids.push(uid);
                }
                summary_parts.push(format!("{}× PAW", atgm_n));
            }

            if log_n > 0 {
                let log_arch = find_archetype(&cfg, UnitRole::Logistics);
                for i in 0..log_n {
                    let lat = 42.0 + (i as f32) * 20.0;
                    let raw = [
                        anchor[0] + right[0] * lat - fwd[0] * 64.0,
                        anchor[1] + right[1] * lat - fwd[1] * 64.0,
                    ];
                    let pos = self.safe_spawn_xz(map, raw, false);
                    let uid = self.spawn_unit(
                        map,
                        pid_sup,
                        nation,
                        log_arch.clone(),
                        format_callsign(nation, UnitRole::Logistics, i),
                        pos,
                        facing_yaw,
                    );
                    sup_ids.push(uid);
                    all_ids.push(uid);
                }
                summary_parts.push(format!("{}× LOG", log_n));
            }

            self.platoons.push(Platoon {
                id: pid_sup,
                nation,
                owner: self.owner_for_nation(nation),
                name: "Unterstützungszug".to_string(),
                role_summary: summary_parts.join(" / "),
                unit_ids: sup_ids,
            });
        }

        all_ids
    }

    pub(crate) fn safe_spawn_xz(&self, map: &MapData, raw: [f32; 2], is_infantry: bool) -> [f32; 2] {
        let clamped = [
            raw[0].clamp(18.0, map.size_m - 18.0),
            raw[1].clamp(18.0, map.size_m - 18.0),
        ];
        let is_good_vehicle = |p: [f32; 2], bpad: f32| -> bool {
            if !self.nav.is_passable_xz(p[0], p[1], false)
                || !self.nav.is_exterior_connected(p)
                || is_point_near_any_building(map, p[0], p[1], bpad)
            {
                return false;
            }
            let mut open_n = 0u8;
            for (dx, dz) in [(8.0f32, 0.0), (-8.0, 0.0), (0.0, 8.0), (0.0, -8.0)] {
                let np = [
                    (p[0] + dx).clamp(8.0, map.size_m - 8.0),
                    (p[1] + dz).clamp(8.0, map.size_m - 8.0),
                ];
                if self.nav.is_passable_xz(np[0], np[1], false)
                    && self.nav.is_exterior_connected(np)
                {
                    open_n += 1;
                }
            }
            open_n >= 3
        };
        let is_good_inf = |p: [f32; 2]| -> bool {
            self.nav.is_passable_xz(p[0], p[1], true)
                && self.nav.is_exterior_connected(p)
                && !is_point_near_any_building(map, p[0], p[1], 2.2)
        };

        if if is_infantry {
            is_good_inf(clamped)
        } else {
            is_good_vehicle(clamped, 6.5)
        } {
            return clamped;
        }

        // First pass: strict clearance + exterior connectivity up to 180m.
        for r in [8.0f32, 16.0, 26.0, 40.0, 58.0, 80.0, 108.0, 140.0, 180.0] {
            let steps = if r < 50.0 { 16usize } else { 24usize };
            for k in 0..steps {
                let a = (k as f32 / steps as f32) * 2.0 * PI;
                let cand = [
                    (clamped[0] + a.cos() * r).clamp(18.0, map.size_m - 18.0),
                    (clamped[1] + a.sin() * r).clamp(18.0, map.size_m - 18.0),
                ];
                if if is_infantry {
                    is_good_inf(cand)
                } else {
                    is_good_vehicle(cand, 6.5)
                } {
                    return cand;
                }
            }
        }

        // Second pass: slightly relaxed building margin (4.0m) but STILL strictly exterior-connected.
        if !is_infantry {
            for r in [12.0f32, 24.0, 40.0, 64.0, 96.0, 136.0, 180.0] {
                for k in 0..20usize {
                    let a = (k as f32 / 20.0) * 2.0 * PI;
                    let cand = [
                        (clamped[0] + a.cos() * r).clamp(18.0, map.size_m - 18.0),
                        (clamped[1] + a.sin() * r).clamp(18.0, map.size_m - 18.0),
                    ];
                    if is_good_vehicle(cand, 4.0) {
                        return cand;
                    }
                }
            }
        }

        // Third pass: nearest exterior-connected asphalt road point.
        let mut best_road: Option<([f32; 2], f32)> = None;
        for road in &map.roads {
            if !road.is_asphalt {
                continue;
            }
            for &pt in &road.points {
                let p = [
                    pt[0].clamp(18.0, map.size_m - 18.0),
                    pt[1].clamp(18.0, map.size_m - 18.0),
                ];
                if self.nav.is_passable_xz(p[0], p[1], is_infantry)
                    && self.nav.is_exterior_connected(p)
                    && (is_infantry || !is_point_near_any_building(map, p[0], p[1], 3.2))
                {
                    let d = dist_xz(p, clamped);
                    if best_road.map_or(true, |(_, bd)| d < bd) {
                        best_road = Some((p, d));
                    }
                }
            }
        }
        if let Some((rp, _)) = best_road {
            return rp;
        }
        self.nav
            .nearest_passable_xz(clamped, is_infantry, 24)
            .unwrap_or(clamped)
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn spawn_unit(
        &mut self,
        map: &MapData,
        platoon_id: PlatoonId,
        nation: NationId,
        archetype: UnitArchetype,
        callsign: String,
        xz: [f32; 2],
        yaw: f32,
    ) -> UnitId {
        let owner = self.owner_for_nation(nation);
        self.spawn_unit_internal(map, platoon_id, owner, nation, archetype, callsign, xz, yaw)
    }

    #[allow(clippy::too_many_arguments)]
    fn spawn_unit_internal(
        &mut self,
        map: &MapData,
        platoon_id: PlatoonId,
        owner: PlayerId,
        nation: NationId,
        archetype: UnitArchetype,
        callsign: String,
        xz: [f32; 2],
        yaw: f32,
    ) -> UnitId {
        let id = self.alloc_unit_id();
        let altitude_m = if archetype.role.is_helicopter() {
            if archetype.cruise_altitude_m > 0.0 {
                archetype.cruise_altitude_m
            } else {
                38.0
            }
        } else if archetype.role.is_aircraft() {
            archetype.cruise_altitude_m.max(150.0)
        } else {
            0.0
        };
        let y = sample_walkable_y_with_temp(map, &self.temp_bridges, xz[0], xz[1]) + altitude_m;
        let flares = if archetype.role.is_aircraft() {
            6
        } else if archetype.role.is_air() {
            4
        } else {
            0
        };
        let bridge_kits = if archetype.role.is_bridge_layer() {
            1
        } else {
            0
        };
        let supply_remaining = archetype.supply_capacity;
        let aps_charges = if self.tech_for_player(owner, nation).has_aps()
            && matches!(
                archetype.role,
                UnitRole::MainBattleTank | UnitRole::InfantryFightingVehicle
            )
        {
            3
        } else {
            0
        };
        let mine_base = if matches!(archetype.role, UnitRole::LineInfantry | UnitRole::Recon) {
            1u8
        } else if archetype.role.is_logistics() {
            2u8
        } else {
            0u8
        };
        let mine_bonus = if (self.tech_for_player(owner, nation).has_ambush_camo()
            || self.tech_for_player(owner, nation).has_field_engineers())
            && matches!(
                archetype.role,
                UnitRole::LineInfantry | UnitRole::Recon | UnitRole::Logistics
            )
        {
            1
        } else {
            0
        };
        let default_roe = if matches!(archetype.role, UnitRole::Recon | UnitRole::AtgmTeam) {
            FireRule::Ambush
        } else {
            FireRule::FireAtWill
        };
        let unit = SimUnit {
            id,
            platoon_id,
            nation,
            owner,
            callsign,
            pos: [xz[0], y, xz[1]],
            vel: [0.0; 3],
            hull_yaw: yaw,
            turret_yaw: yaw,
            hp: archetype.hp,
            max_hp: archetype.hp,
            morale: 100.0,
            ammo: archetype.ammo_capacity,
            atgm_ammo: archetype.secondary_atgm_ammo,
            fuel: archetype.fuel_capacity,
            smoke_charges: archetype.smoke_charges,
            reload_timer: 0.0,
            atgm_reload_timer: 0.0,
            aim_timer: 0.0,
            recoil: 0.0,
            hit_flash: 0.0,
            combat_repair_delay: 0.0,
            alive: true,
            wreck_smoke_timer: 0.0,
            garrisoned_building: None,
            loaded_in: None,
            passengers: Vec::new(),
            order: UnitOrder::Idle,
            waypoints: Vec::new(),
            current_target: None,
            spotted_by_player: 0.0,
            spotted_by_enemy: 0.0,
            firing_reveal_timer: 0.0,
            last_known_pos: None,
            last_known_timer: 0.0,
            kills: 0,
            altitude_m,
            rotor_angle: 0.0,
            flares,
            supply_remaining,
            taskforce_id: None,
            airstrike_stage: 0,
            airstrike_target: None,
            fire_rule: default_roe,
            stationary_sec: 0.0,
            concealed_level: 0,
            aps_charges,
            aps_cooldown: 0.0,
            auto_smoke_cooldown: 0.0,
            mine_kits: mine_base + mine_bonus,
            mine_slow_timer: 0.0,
            repath_cooldown: 0.0,
            stuck_timer: 0.0,
            cur_speed_mps: 0.0,
            bridge_kits,
            pending_air_unload: false,
            jet_mission: if archetype.role.is_strike_aircraft() {
                JetMission::CloseAirSupport
            } else {
                JetMission::AirSuperiority
            },
            bank_angle: 0.0,
            afterburner: if archetype.role.is_aircraft() { 0.45 } else { 0.0 },
            player_override: false,
            spotted_mask: 0,
            spotted_timers: [0.0; MAX_PLAYERS],
            archetype,
        };
        self.units.push(unit);
        id
    }

    #[inline]
    fn alloc_unit_id(&mut self) -> UnitId {
        let id = UnitId(self.next_unit_id);
        self.next_unit_id += 1;
        id
    }

    #[inline]
    pub(crate) fn alloc_platoon_id(&mut self) -> PlatoonId {
        let id = PlatoonId(self.next_platoon_id);
        self.next_platoon_id += 1;
        id
    }

    #[inline]
    fn alloc_proj_id(&mut self) -> u32 {
        let id = self.next_proj_id;
        self.next_proj_id += 1;
        id
    }

    pub fn log_event(&mut self, nation: Option<NationId>, text: String) {
        self.combat_log.push(CombatLogEntry {
            time_sec: self.sim_time_sec,
            nation,
            owner: nation.map(default_owner_for_nation),
            text,
        });
        if self.combat_log.len() > MAX_COMBAT_LOG {
            let overflow = self.combat_log.len() - MAX_COMBAT_LOG;
            self.combat_log.drain(0..overflow);
        }
    }

    #[inline]
    pub fn nation_cfg(&self, nation: NationId) -> &NationConfig {
        self.nations.get(nation)
    }

    #[inline]
    pub fn side_idx(&self, nation: NationId) -> usize {
        if nation == self.side_nations[0] {
            0
        } else if nation == self.side_nations[1] {
            1
        } else if matches!(nation, NationId::Germany | NationId::France | NationId::Britain) {
            0
        } else {
            1
        }
    }

    #[inline]
    pub fn enemy_nation_of(&self, nation: NationId) -> NationId {
        if nation == self.side_nations[0] {
            self.side_nations[1]
        } else if nation == self.side_nations[1] {
            self.side_nations[0]
        } else {
            nation.default_rival()
        }
    }

    #[inline]
    pub(crate) fn owner_for_nation(&self, nation: NationId) -> PlayerId {
        PlayerId(self.side_idx(nation) as u8)
    }

    #[inline]
    pub fn cp_for(&self, nation: NationId) -> f32 {
        if self.side_idx(nation) == 0 {
            self.cp_deu
        } else {
            self.cp_rus
        }
    }

    #[inline]
    pub(crate) fn cp_mut(&mut self, nation: NationId) -> &mut f32 {
        if self.side_idx(nation) == 0 {
            &mut self.cp_deu
        } else {
            &mut self.cp_rus
        }
    }

    #[inline]
    pub fn tech_for(&self, nation: NationId) -> &TechTreeState {
        if self.side_idx(nation) == 0 {
            &self.tech_deu
        } else {
            &self.tech_rus
        }
    }

    #[inline]
    pub(crate) fn tech_mut(&mut self, nation: NationId) -> &mut TechTreeState {
        if self.side_idx(nation) == 0 {
            &mut self.tech_deu
        } else {
            &mut self.tech_rus
        }
    }

    pub(crate) fn homebase_for(&self, nation: NationId) -> Option<&HomebaseSite> {
        let side = self.side_idx(nation) as u8;
        self.homebases.iter().find(|h| h.side == side)
    }

    fn helipad_for(&self, map: &MapData, nation: NationId) -> [f32; 2] {
        if let Some(hb) = self.homebase_for(nation) {
            return hb.helipad;
        }
        if self.side_idx(nation) == 0 {
            [map.size_m * 0.14, map.size_m * 0.5]
        } else {
            [map.size_m * 0.86, map.size_m * 0.5]
        }
    }

    fn runway_for(&self, map: &MapData, nation: NationId) -> [f32; 2] {
        if let Some(hb) = self.homebase_for(nation) {
            return hb.runway_start;
        }
        if self.side_idx(nation) == 0 {
            [map.size_m * 0.08, map.size_m * 0.5]
        } else {
            [map.size_m * 0.92, map.size_m * 0.5]
        }
    }

    #[inline]
    fn effective_ai_difficulty(&self) -> AiDifficulty {
        if self.sandbox_mode {
            self.ai_difficulty
        } else if self.ai_enabled_deu && self.ai_enabled_rus {
            AiDifficulty::Medium
        } else {
            self.ai_difficulty
        }
    }

    pub fn airstrike_charges_for(&self, nation: NationId) -> u8 {
        if self.side_idx(nation) == 0 {
            self.airstrike_charges_deu
        } else {
            self.airstrike_charges_rus
        }
    }

    fn airstrike_charges_mut(&mut self, nation: NationId) -> &mut u8 {
        if self.side_idx(nation) == 0 {
            &mut self.airstrike_charges_deu
        } else {
            &mut self.airstrike_charges_rus
        }
    }

    pub fn time_remaining_sec(&self) -> f32 {
        if self.mission_mode == MissionMode::Defense {
            (self.match_duration_sec - self.defense_timer_sec).max(0.0)
        } else {
            (self.match_duration_sec - self.sim_time_sec).max(0.0)
        }
    }

    pub fn set_player_ai_difficulty_override(&mut self, pid: PlayerId, diff: Option<AiDifficulty>) {
        let idx = (pid.0 as usize) % MAX_PLAYERS;
        self.ai_difficulty_override[idx] = diff;
    }

    pub fn set_ai_difficulty(&mut self, difficulty: AiDifficulty) {
        if !(self.ai_enabled_deu && self.ai_enabled_rus) {
            let ai_nation = self.enemy_nation_of(self.player_nation);
            let is_ai = if self.side_idx(ai_nation) == 0 {
                self.ai_enabled_deu
            } else {
                self.ai_enabled_rus
            };
            if is_ai && !self.mission_mode.uses_live_economy() {
                // Fixed-force modes: fair preset doctrines & finite CAS charges (no BP cheating).
                let (docs, sorties): (&[TechUpgradeId], u8) = match difficulty {
                    AiDifficulty::Easy => (&[], 0),
                    AiDifficulty::Medium => (&[TechUpgradeId::DoctrineArmorAps], 0),
                    AiDifficulty::Hard => (
                        &[
                            TechUpgradeId::DoctrineArmorAps,
                            TechUpgradeId::DoctrinePrecisionArty,
                        ],
                        1,
                    ),
                    AiDifficulty::Extreme | AiDifficulty::Hardcore => (
                        &[
                            TechUpgradeId::DoctrineArmorAps,
                            TechUpgradeId::DoctrinePrecisionArty,
                            TechUpgradeId::DoctrineReconDrone,
                        ],
                        1,
                    ),
                };
                self.tech_mut(ai_nation).unlocked.clear();
                self.apply_prebattle_doctrines(ai_nation, docs);
                *self.airstrike_charges_mut(ai_nation) = sorties;
            }
        }
        self.ai_difficulty = difficulty;
    }

    pub(crate) fn cp_income_for(&self, nation: NationId) -> f32 {
        if !self.mission_mode.uses_live_economy() {
            return 0.0;
        }
        let zone_bonus = if self.mission_mode == MissionMode::Conquest {
            self.zones.iter().filter(|z| z.owner == Some(nation)).count() as f32 * 3.0
        } else {
            0.0
        };
        let kills = if self.side_idx(nation) == 0 {
            self.stats.kills_deu
        } else {
            self.stats.kills_rus
        };
        let kill_bonus = (kills as f32 * 0.25).min(2.5);
        let base = 6.0 + zone_bonus + kill_bonus;
        let is_single_ai = !(self.ai_enabled_deu && self.ai_enabled_rus)
            && nation != self.player_nation
            && if self.side_idx(nation) == 0 {
                self.ai_enabled_deu
            } else {
                self.ai_enabled_rus
            };
        if is_single_ai {
            base * self.ai_difficulty.cp_income_mult()
        } else {
            base
        }
    }

    pub(crate) fn strength_pct(&self, nation: NationId) -> f32 {
        let initial = if self.side_idx(nation) == 0 {
            self.initial_hp_deu
        } else {
            self.initial_hp_rus
        };
        let cur: f32 = self
            .units
            .iter()
            .filter(|u| u.nation == nation && u.alive && !u.archetype.role.is_strike_aircraft())
            .map(|u| u.hp)
            .sum();
        if initial <= 0.0 {
            let any_alive = self
                .units
                .iter()
                .any(|u| u.nation == nation && u.alive && !u.archetype.role.is_strike_aircraft());
            return if any_alive { 100.0 } else { 0.0 };
        }
        (cur / initial * 100.0).clamp(0.0, 100.0)
    }

    fn max_smoke_for(&self, u: &SimUnit) -> u8 {
        let bonus = if self.tech_for_player(u.owner, u.nation).has_aps()
            && !u.archetype.role.is_infantry()
            && !u.archetype.role.is_air()
            && !u.archetype.role.is_logistics()
        {
            2
        } else {
            0
        };
        u.archetype.smoke_charges.saturating_add(bonus)
    }

    pub fn set_weather_preference(&mut self, pref: WeatherPreference) {
        self.weather_pref = pref;
        match pref {
            WeatherPreference::Fixed(w) => {
                self.prev_weather = w;
                self.weather = w;
                self.weather_blend = 1.0;
                self.weather_timer = 9999.0;
            }
            WeatherPreference::Dynamic => {
                self.weather_timer = self.rng.range_f32(120.0, 175.0);
            }
        }
    }

    /// Returns interpolated `(fog_mult, cloud_boost, sun_dim, precip_intensity)`.
    pub fn weather_visuals(&self) -> (f32, f32, f32, f32) {
        let t = self.weather_blend.clamp(0.0, 1.0);
        let a = self.prev_weather;
        let b = self.weather;
        (
            a.fog_density_mult() + (b.fog_density_mult() - a.fog_density_mult()) * t,
            a.cloud_boost() + (b.cloud_boost() - a.cloud_boost()) * t,
            a.sun_dim() + (b.sun_dim() - a.sun_dim()) * t,
            a.precip_intensity() + (b.precip_intensity() - a.precip_intensity()) * t,
        )
    }

    pub fn weather_visibility_mult(&self) -> f32 {
        let t = self.weather_blend.clamp(0.0, 1.0);
        self.prev_weather.visibility_mult()
            + (self.weather.visibility_mult() - self.prev_weather.visibility_mult()) * t
    }

    pub fn drone_cooldown_for(&self, nation: NationId) -> f32 {
        if self.side_idx(nation) == 0 {
            self.drone_cooldown_deu
        } else {
            self.drone_cooldown_rus
        }
    }

    pub fn destroyed_buildings_count(&self) -> usize {
        self.building_hp.iter().filter(|&&hp| hp <= 0.0).count()
    }

    pub fn hud_view(&self) -> SimHudView<'_> {
        let (weather_fog_mult, weather_cloud_boost, weather_sun_dim, weather_precip) =
            self.weather_visuals();
        let local_ps = self.player_state(self.local_player_id);
        let cp_player = if self.is_multiplayer {
            local_ps.map_or(0.0, |p| p.cp)
        } else {
            self.cp_for(self.player_nation)
        };
        let cp_income_per_sec = if self.uses_live_economy {
            if self.is_multiplayer {
                self.cp_income_for_player(self.local_player_id) * self.rules.cp_income_mult
            } else {
                self.cp_income_for(self.player_nation)
            }
        } else {
            0.0
        };
        let tech_player = if self.is_multiplayer {
            local_ps
                .map(|p| &p.tech)
                .unwrap_or_else(|| self.tech_for(self.player_nation))
        } else {
            self.tech_for(self.player_nation)
        };
        let drone_cooldown_player = if self.is_multiplayer {
            local_ps.map_or(0.0, |p| p.drone_cooldown)
        } else {
            self.drone_cooldown_for(self.player_nation)
        };
        let airstrike_charges_player = if self.is_multiplayer {
            local_ps.map_or(0, |p| p.airstrike_charges)
        } else {
            self.airstrike_charges_for(self.player_nation)
        };
        SimHudView {
            player_nation: self.player_nation,
            enemy_nation: self.enemy_nation_of(self.player_nation),
            side_nations: self.side_nations,
            sim_time_sec: self.sim_time_sec,
            match_duration_sec: self.match_duration_sec,
            vp_deu: self.vp_deu,
            vp_rus: self.vp_rus,
            vp_limit: self.vp_limit,
            outcome: self.outcome.clone(),
            stats: &self.stats,
            units: &self.units,
            platoons: &self.platoons,
            zones: &self.zones,
            combat_log: &self.combat_log,
            mission_mode: self.mission_mode,
            prep_time_remaining: self.prep_time_remaining,
            cp_player,
            cp_income_per_sec,
            strength_deu_pct: self.strength_pct(self.side_nations[0]),
            strength_rus_pct: self.strength_pct(self.side_nations[1]),
            tech_player,
            taskforces: &self.taskforces,
            homebases: &self.homebases,
            weather: self.weather,
            weather_vis_mult: self.weather_visibility_mult(),
            weather_fog_mult,
            weather_cloud_boost,
            weather_sun_dim,
            weather_precip,
            minefields: &self.minefields,
            drones: &self.drones,
            drone_cooldown_player,
            counter_battery_pings: &self.counter_battery_pings,
            destroyed_buildings_count: self.destroyed_buildings_count(),
            ai_difficulty: self.ai_difficulty,
            uses_live_economy: self.uses_live_economy,
            time_remaining_sec: self.time_remaining_sec(),
            airstrike_charges_player,
            sandbox_mode: self.sandbox_mode,
            fog_of_war_enabled: self.fog_of_war_enabled,
            temp_bridges: &self.temp_bridges,
            local_player_id: self.local_player_id,
            players: &self.players,
            team_vp: self.team_vp,
            is_multiplayer: self.is_multiplayer,
        }
    }

    pub fn find_unit(&self, id: UnitId) -> Option<&SimUnit> {
        self.units.iter().find(|u| u.id == id)
    }

    pub fn find_unit_mut(&mut self, id: UnitId) -> Option<&mut SimUnit> {
        self.units.iter_mut().find(|u| u.id == id)
    }

    pub(crate) fn find_unit_idx(&self, id: UnitId) -> Option<usize> {
        self.units.iter().position(|u| u.id == id)
    }

    pub fn center_of_faction(&self, nation: NationId) -> [f32; 2] {
        let mut sx = 0.0f32;
        let mut sz = 0.0f32;
        let mut n = 0usize;
        for u in &self.units {
            if u.nation == nation && u.alive && !u.is_embarked() {
                sx += u.pos[0];
                sz += u.pos[2];
                n += 1;
            }
        }
        if n == 0 {
            for u in &self.units {
                if u.nation == nation && u.alive {
                    sx += u.pos[0];
                    sz += u.pos[2];
                    n += 1;
                }
            }
        }
        if n == 0 {
            [self.nav.size_m * 0.5, self.nav.size_m * 0.5]
        } else {
            [sx / n as f32, sz / n as f32]
        }
    }

    // -----------------------------------------------------------------------
    // Player Order APIs
    // -----------------------------------------------------------------------

    pub fn issue_move_formation(
        &mut self,
        map: &MapData,
        unit_ids: &[UnitId],
        target_xz: [f32; 2],
        mode: OrderMoveMode,
    ) {
        self.issue_move_formation_ex(
            map,
            unit_ids,
            target_xz,
            mode,
            false,
            false,
            FormationKind::Line,
        );
    }

    pub fn issue_move_formation_queued(
        &mut self,
        map: &MapData,
        unit_ids: &[UnitId],
        target_xz: [f32; 2],
        mode: OrderMoveMode,
        append: bool,
    ) {
        self.issue_move_formation_ex(
            map,
            unit_ids,
            target_xz,
            mode,
            append,
            false,
            FormationKind::Line,
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub fn issue_move_formation_ex(
        &mut self,
        map: &MapData,
        unit_ids: &[UnitId],
        target_xz: [f32; 2],
        mode: OrderMoveMode,
        append: bool,
        converge_on_point: bool,
        formation: FormationKind,
    ) {
        let mut idxs = Vec::new();
        for &id in unit_ids {
            if let Some(i) = self.find_unit_idx(id) {
                let u = &self.units[i];
                if u.alive && !u.is_embarked() {
                    idxs.push(i);
                }
            }
        }
        if idxs.is_empty() {
            return;
        }

        let mut cx = 0.0f32;
        let mut cz = 0.0f32;
        for &i in &idxs {
            let anchor = if append {
                self.units[i]
                    .waypoints
                    .last()
                    .copied()
                    .unwrap_or([self.units[i].pos[0], self.units[i].pos[2]])
            } else {
                [self.units[i].pos[0], self.units[i].pos[2]]
            };
            cx += anchor[0];
            cz += anchor[1];
        }
        cx /= idxs.len() as f32;
        cz /= idxs.len() as f32;

        let dx = target_xz[0] - cx;
        let dz = target_xz[1] - cz;
        let dlen = (dx * dx + dz * dz).sqrt();
        let (fx, fz) = if dlen > 1.0 {
            (dx / dlen, dz / dlen)
        } else {
            (0.0, 1.0)
        };
        let rx = -fz;
        let rz = fx;
        let n = idxs.len();

        for (slot_i, &ui) in idxs.iter().enumerate() {
            let raw_slot = if converge_on_point || n <= 1 {
                [
                    target_xz[0].clamp(8.0, map.size_m - 8.0),
                    target_xz[1].clamp(8.0, map.size_m - 8.0),
                ]
            } else {
                let (lat, back) = match formation {
                    FormationKind::Line => {
                        let offset = (slot_i as f32 - (n - 1) as f32 * 0.5) * FORMATION_SPACING_M;
                        (offset, 0.0)
                    }
                    FormationKind::Wedge => {
                        if slot_i == 0 {
                            (0.0, 0.0)
                        } else {
                            let rank = ((slot_i + 1) / 2) as f32;
                            let side = if slot_i % 2 == 1 { 1.0 } else { -1.0 };
                            (side * rank * FORMATION_SPACING_M * 0.95, rank * FORMATION_SPACING_M * 0.90)
                        }
                    }
                    FormationKind::Column => {
                        let offset = slot_i as f32 * (FORMATION_SPACING_M * 0.95);
                        (0.0, offset)
                    }
                    FormationKind::Box => {
                        let cols = (n as f32).sqrt().ceil() as usize;
                        let col = slot_i % cols;
                        let row = slot_i / cols;
                        let lat = (col as f32 - (cols.saturating_sub(1) as f32) * 0.5)
                            * FORMATION_SPACING_M;
                        let back = row as f32 * FORMATION_SPACING_M;
                        (lat, back)
                    }
                };
                [
                    (target_xz[0] + rx * lat - fx * back).clamp(8.0, map.size_m - 8.0),
                    (target_xz[1] + rz * lat - fz * back).clamp(8.0, map.size_m - 8.0),
                ]
            };

            if self.units[ui].garrisoned_building.is_some() {
                self.exit_garrison(map, ui);
            }

            let is_air = self.units[ui].archetype.role.is_air();
            let is_owned_jet =
                self.units[ui].archetype.role.is_aircraft() && self.units[ui].airstrike_stage == 0;
            let nav_mode = unit_nav_mode(&self.units[ui].archetype);
            let can_append = append
                && !self.units[ui].waypoints.is_empty()
                && matches!(
                    self.units[ui].order,
                    UnitOrder::MoveTo { .. }
                        | UnitOrder::AttackMove { .. }
                        | UnitOrder::ReverseTo { .. }
                );
            let start = if can_append {
                self.units[ui].waypoints.last().copied().unwrap()
            } else {
                [self.units[ui].pos[0], self.units[ui].pos[2]]
            };
            let (slot, path) = if is_air {
                (raw_slot, vec![raw_slot])
            } else {
                let s = self
                    .nav
                    .nearest_passable_xz_mode(raw_slot, nav_mode, 18)
                    .unwrap_or(raw_slot);
                let p = self.nav.find_path_mode(start, s, nav_mode);
                (s, p)
            };

            let u = &mut self.units[ui];
            if is_owned_jet {
                u.waypoints = vec![raw_slot];
                u.order = UnitOrder::AirPatrol { center: raw_slot };
                if u.jet_mission == JetMission::ReturnToBase {
                    u.jet_mission = if u.archetype.role.is_strike_aircraft() {
                        JetMission::CloseAirSupport
                    } else {
                        JetMission::AirSuperiority
                    };
                }
                continue;
            }
            if can_append {
                for (pi, wp) in path.into_iter().enumerate() {
                    if pi == 0 && u.waypoints.last().is_some_and(|last| dist_xz(*last, wp) < 4.0) {
                        continue;
                    }
                    u.waypoints.push(wp);
                }
            } else {
                u.waypoints = path;
            }
            u.order = match mode {
                OrderMoveMode::Move => {
                    if !can_append {
                        u.current_target = None;
                    }
                    UnitOrder::MoveTo { target: slot }
                }
                OrderMoveMode::AttackMove => UnitOrder::AttackMove { target: slot },
                OrderMoveMode::Reverse => UnitOrder::ReverseTo { target: slot },
            };
        }
    }

    pub fn issue_attack_target(&mut self, unit_ids: &[UnitId], target_id: UnitId) {
        let Some((target_alive, target_owner)) =
            self.find_unit(target_id).map(|u| (u.alive, u.owner))
        else {
            return;
        };
        if !target_alive {
            return;
        }
        for &id in unit_ids {
            let is_enemy = self
                .find_unit(id)
                .is_some_and(|u| u.alive && !u.is_embarked() && self.are_enemies(u.owner, target_owner));
            if !is_enemy {
                continue;
            }
            if let Some(u) = self.find_unit_mut(id) {
                u.order = UnitOrder::AttackTarget { target: target_id };
                u.current_target = Some(target_id);
                u.waypoints.clear();
            }
        }
    }

    pub fn issue_fire_position(&mut self, unit_ids: &[UnitId], target_xz: [f32; 2], smoke: bool) {
        let clamped = [
            target_xz[0].clamp(4.0, self.nav.size_m - 4.0),
            target_xz[1].clamp(4.0, self.nav.size_m - 4.0),
        ];
        for &id in unit_ids {
            if let Some(u) = self.find_unit_mut(id) {
                if u.alive && !u.is_embarked() {
                    u.order = UnitOrder::FirePosition {
                        target: clamped,
                        smoke,
                    };
                    u.current_target = None;
                    u.waypoints.clear();
                }
            }
        }
    }

    pub fn issue_garrison(&mut self, map: &MapData, unit_ids: &[UnitId], building_idx: usize) {
        let Some(building) = map.buildings.get(building_idx) else {
            return;
        };
        if self.building_hp.get(building_idx).copied().unwrap_or(1.0) <= 0.0 {
            return;
        }
        let cap = building.max_garrison_squads.max(1) as usize;
        let mut used = self.building_reserved_count(building_idx);
        let b_xz = [building.pos[0], building.pos[2]];

        for &id in unit_ids {
            if used >= cap {
                break;
            }
            let Some(ui) = self.find_unit_idx(id) else {
                continue;
            };
            if !self.units[ui].alive || !self.units[ui].archetype.role.is_infantry() {
                continue;
            }
            if self.units[ui].garrisoned_building == Some(building_idx) {
                continue;
            }
            if let Some(tid) = self.units[ui].loaded_in {
                self.unload_single_passenger(map, tid, id);
            }
            if self.units[ui].garrisoned_building.is_some() {
                self.exit_garrison(map, ui);
            }
            let start = [self.units[ui].pos[0], self.units[ui].pos[2]];
            let path = self.nav.find_path(start, b_xz, true);
            let u = &mut self.units[ui];
            u.waypoints = path;
            u.order = UnitOrder::GarrisonBuilding { building_idx };
            used += 1;
        }
    }

    pub fn issue_mount(&mut self, map: &MapData, unit_ids: &[UnitId], transport_id: UnitId) {
        let Some((t_alive, t_nation, t_cap, t_used, t_xz)) = self.find_unit(transport_id).map(|t| {
            (
                t.alive,
                t.nation,
                t.archetype.can_transport_squads as usize,
                t.passengers.len(),
                [t.pos[0], t.pos[2]],
            )
        }) else {
            return;
        };
        if !t_alive || t_cap == 0 {
            return;
        }
        let mut reserved = self
            .units
            .iter()
            .filter(|u| {
                u.alive && matches!(u.order, UnitOrder::MountTransport { transport_id: tid } if tid == transport_id)
            })
            .count()
            + t_used;

        for &id in unit_ids {
            if reserved >= t_cap {
                break;
            }
            let Some(ui) = self.find_unit_idx(id) else {
                continue;
            };
            let u = &self.units[ui];
            if !u.alive
                || u.id == transport_id
                || u.nation != t_nation
                || !u.archetype.role.is_infantry()
                || u.is_embarked()
            {
                continue;
            }
            if u.garrisoned_building.is_some() {
                self.exit_garrison(map, ui);
            }
            let start = [self.units[ui].pos[0], self.units[ui].pos[2]];
            let path = self.nav.find_path(start, t_xz, true);
            let u = &mut self.units[ui];
            u.waypoints = path;
            u.order = UnitOrder::MountTransport { transport_id };
            reserved += 1;
        }
    }

    pub fn issue_dismount_or_unload(&mut self, map: &MapData, unit_ids: &[UnitId]) {
        for &id in unit_ids {
            let Some(ui) = self.find_unit_idx(id) else {
                continue;
            };
            if !self.units[ui].alive {
                continue;
            }
            if !self.units[ui].passengers.is_empty() {
                let is_trans_heli = self.units[ui].archetype.role.is_transport_helicopter();
                if is_trans_heli {
                    let tx = self.units[ui].pos[0];
                    let tz = self.units[ui].pos[2];
                    if map.river_enabled && map.sample_height(tx, tz) < map.water_level + 0.15 {
                        let nat = self.units[ui].nation;
                        let cs = self.units[ui].callsign.clone();
                        self.log_event(
                            Some(nat),
                            format!("{cs}: Absetzen über Wasser nicht möglich!"),
                        );
                        continue;
                    }
                    if self.units[ui].altitude_m > 7.0 {
                        self.units[ui].pending_air_unload = true;
                        self.units[ui].waypoints.clear();
                        continue;
                    }
                }
                let passengers = self.units[ui].passengers.clone();
                for pid in passengers {
                    self.unload_single_passenger(map, id, pid);
                }
            } else if let Some(tid) = self.units[ui].loaded_in {
                self.unload_single_passenger(map, tid, id);
            } else if self.units[ui].garrisoned_building.is_some() {
                self.exit_garrison(map, ui);
                self.units[ui].order = UnitOrder::Idle;
            } else if self.units[ui].archetype.role.is_infantry() {
                // Dismounted infantry: mount nearest friendly transport with free capacity!
                let nation = self.units[ui].nation;
                let u_xz = [self.units[ui].pos[0], self.units[ui].pos[2]];
                let nearest_transport = self
                    .units
                    .iter()
                    .filter(|t| {
                        t.alive
                            && t.nation == nation
                            && (t.archetype.can_transport_squads as usize) > t.passengers.len()
                    })
                    .map(|t| (t.id, dist_xz(u_xz, [t.pos[0], t.pos[2]])))
                    .min_by(|a, b| a.1.total_cmp(&b.1))
                    .map(|(tid, _)| tid);
                if let Some(tid) = nearest_transport {
                    self.issue_mount(map, &[id], tid);
                }
            }
        }
    }

    pub fn set_fire_rule(&mut self, unit_ids: &[UnitId], rule: FireRule) {
        for &id in unit_ids {
            if let Some(u) = self.find_unit_mut(id) {
                if u.alive {
                    u.fire_rule = rule;
                }
            }
        }
    }

    pub fn cycle_fire_rule(&mut self, unit_ids: &[UnitId]) -> Option<FireRule> {
        let next = unit_ids
            .iter()
            .find_map(|id| self.find_unit(*id).filter(|u| u.alive).map(|u| u.fire_rule.cycle()))?;
        self.set_fire_rule(unit_ids, next);
        Some(next)
    }

    pub fn issue_lay_minefield(
        &mut self,
        map: &MapData,
        unit_ids: &[UnitId],
        target_xz: [f32; 2],
    ) -> bool {
        let clamped = [
            target_xz[0].clamp(12.0, map.size_m - 12.0),
            target_xz[1].clamp(12.0, map.size_m - 12.0),
        ];
        // Pick the closest selected alive unit that carries a mine kit.
        let best = unit_ids
            .iter()
            .filter_map(|&id| {
                let ui = self.find_unit_idx(id)?;
                let u = &self.units[ui];
                if u.alive && !u.is_embarked() && !u.archetype.role.is_air() && u.mine_kits > 0 {
                    Some((ui, dist_xz([u.pos[0], u.pos[2]], clamped)))
                } else {
                    None
                }
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(ui, _)| ui);
        let Some(ui) = best else {
            return false;
        };
        if self.units[ui].garrisoned_building.is_some() {
            self.exit_garrison(map, ui);
        }
        let is_inf = self.units[ui].archetype.role.is_infantry();
        let start = [self.units[ui].pos[0], self.units[ui].pos[2]];
        let goal = self.nav.nearest_passable_xz(clamped, is_inf, 12).unwrap_or(clamped);
        let path = self.nav.find_path(start, goal, is_inf);
        let u = &mut self.units[ui];
        u.waypoints = path;
        u.order = UnitOrder::LayMinefield { target: goal };
        true
    }

    /// Directly drives a unit in First-Person mode (`throttle` in `[-1, 1]`, `steer` in `[-1, 1]`, `climb` in `[-1, 1]` for helicopters).
    /// Right-handed Y-up: increasing yaw turns left (`+Z` toward `+X`), so `steer = -1` (A) adds yaw.
    #[allow(clippy::too_many_arguments)]
    pub fn direct_control_move(
        &mut self,
        map: &MapData,
        _building_grid: &BuildingGrid,
        unit_id: UnitId,
        throttle: f32,
        steer: f32,
        climb: f32,
        aim_yaw: f32,
        dt: f32,
    ) {
        let Some(ui) = self.find_unit_idx(unit_id) else {
            return;
        };
        if !self.units[ui].alive || self.units[ui].is_embarked() {
            return;
        }
        if self.units[ui].garrisoned_building.is_some()
            && (throttle.abs() > 0.05 || steer.abs() > 0.05)
        {
            self.exit_garrison(map, ui);
        }

        let (is_inf, is_air, cur_xz, nx, nz, fx, fz, speed) = {
            let u = &mut self.units[ui];
            u.order = UnitOrder::Idle;
            u.waypoints.clear();

            let is_inf = u.archetype.role.is_infantry();
            let is_air = u.archetype.role.is_air();
            let is_heli = u.archetype.role.is_helicopter();
            let turn_rad = u.archetype.turn_rate_deg_s.to_radians();
            if steer.abs() > 0.01 {
                u.hull_yaw += -steer * turn_rad * dt;
            }

            // Aim turret / infantry facing smoothly toward camera yaw.
            if is_inf {
                u.turret_yaw = aim_yaw;
                if throttle.abs() > 0.05 && steer.abs() <= 0.01 {
                    u.hull_yaw = aim_yaw;
                }
            } else {
                let max_step = u.archetype.turret_rate_deg_s.to_radians() * 1.65 * dt;
                let diff = (aim_yaw - u.turret_yaw + PI).rem_euclid(2.0 * PI) - PI;
                u.turret_yaw += diff.clamp(-max_step, max_step);
            }

            if is_heli {
                u.rotor_angle = (u.rotor_angle + 24.0 * dt) % (2.0 * PI);
                let alt_min = 16.0;
                let alt_max = 95.0;
                if u.altitude_m < alt_min {
                    u.altitude_m = alt_min;
                }
                if climb.abs() > 0.01 {
                    u.altitude_m = (u.altitude_m + climb * 18.0 * dt).clamp(alt_min, alt_max);
                }
                let gy = sample_walkable_y(map, u.pos[0], u.pos[2]);
                u.pos[1] = gy + u.altitude_m;
            }

            let can_move = is_inf || u.fuel > 0.0 || u.archetype.fuel_capacity <= 0.0;
            let mut speed = if can_move && throttle.abs() > 0.01 {
                let base = (u.archetype.max_speed_kmh / 3.6) * throttle;
                if throttle < 0.0 { base * 0.5 } else { base }
            } else {
                0.0
            };
            if is_inf && throttle.abs() > 0.01 {
                speed *= 1.35; // Crisp infantry responsiveness
            }

            let fx = u.hull_yaw.sin();
            let fz = u.hull_yaw.cos();
            let nx = (u.pos[0] + fx * speed * dt).clamp(6.0, map.size_m - 6.0);
            let nz = (u.pos[2] + fz * speed * dt).clamp(6.0, map.size_m - 6.0);
            (is_inf, is_air, [u.pos[0], u.pos[2]], nx, nz, fx, fz, speed)
        };

        if speed.abs() > 0.01 {
            if is_air {
                let u = &mut self.units[ui];
                let alt = u.altitude_m.clamp(16.0, 145.0);
                let ny = sample_walkable_y(map, nx, nz) + alt;
                u.altitude_m = alt;
                u.vel = [fx * speed, 0.0, fz * speed];
                u.pos = [nx, ny, nz];
            } else if is_inf {
                if self.nav.is_passable_xz(nx, nz, true) {
                    let ny = sample_walkable_y(map, nx, nz);
                    let u = &mut self.units[ui];
                    u.vel = [fx * speed, 0.0, fz * speed];
                    u.pos = [nx, ny, nz];
                } else {
                    self.units[ui].vel = [0.0, 0.0, 0.0];
                }
            } else {
                // Hard physical building OBB collision with smooth wall-tangent sliding (pad = 2.2).
                match self.nav.resolve_vehicle_building_collision(
                    map,
                    cur_xz,
                    [nx, nz],
                    VEHICLE_BUILDING_PAD_M,
                ) {
                    Ok([tx, tz]) => {
                        let in_bldg = self
                            .nav
                            .any_building_overlaps_xz(map, tx, tz, VEHICLE_BUILDING_PAD_M);
                        let moved_ok = !in_bldg
                            && !is_water_or_steep_cliff(map, tx, tz)
                            && (self.nav.is_passable_xz(tx, tz, false)
                                || (tx - nx).abs() > 1e-4
                                || (tz - nz).abs() > 1e-4);
                        if moved_ok {
                            let ny = sample_walkable_y(map, tx, tz);
                            let mx = tx - cur_xz[0];
                            let mz = tz - cur_xz[1];
                            let inv_dt = 1.0 / dt.max(1e-4);
                            let u = &mut self.units[ui];
                            u.vel = [mx * inv_dt, 0.0, mz * inv_dt];
                            u.pos = [tx, ny, tz];
                            if u.archetype.fuel_capacity > 0.0 {
                                let md = (mx * mx + mz * mz).sqrt();
                                u.fuel = (u.fuel - md * 0.04).max(0.0);
                            }
                        } else {
                            self.units[ui].vel = [0.0, 0.0, 0.0];
                        }
                    }
                    Err(_) => {
                        self.units[ui].vel = [0.0, 0.0, 0.0];
                    }
                }
            }
        } else {
            self.units[ui].vel = [0.0, 0.0, 0.0];
        }
        self.units[ui].firing_reveal_timer = self.units[ui].firing_reveal_timer.max(0.0);
    }

    /// Fires the directly controlled unit's main weapon or secondary ATGM along `aim_dir`.
    pub fn direct_control_fire(
        &mut self,
        map: &MapData,
        unit_id: UnitId,
        aim_dir: [f32; 3],
        use_atgm: bool,
    ) -> bool {
        let Some(ui) = self.find_unit_idx(unit_id) else {
            return false;
        };
        let (alive, embarked, ready_main, ready_atgm, nation, origin, arch_role) = {
            let u = &self.units[ui];
            let eye_h = if u.archetype.role.is_helicopter() {
                -0.6
            } else if u.archetype.role.is_infantry() {
                1.65
            } else {
                2.4
            };
            (
                u.alive,
                u.is_embarked(),
                u.reload_timer <= 0.0 && u.ammo > 0,
                u.archetype.secondary_atgm_ammo > 0 && u.atgm_ammo > 0 && u.atgm_reload_timer <= 0.0,
                u.nation,
                [u.pos[0], u.pos[1] + eye_h, u.pos[2]],
                u.archetype.role,
            )
        };
        if !alive || embarked {
            return false;
        }
        let firing_atgm = use_atgm && ready_atgm;
        if use_atgm && !firing_atgm {
            return false;
        }
        if !use_atgm && !ready_main {
            return false;
        }

        let dl = (aim_dir[0] * aim_dir[0] + aim_dir[1] * aim_dir[1] + aim_dir[2] * aim_dir[2])
            .sqrt()
            .max(1e-4);
        let dir = [aim_dir[0] / dl, aim_dir[1] / dl, aim_dir[2] / dl];

        // Snap slightly onto any enemy near the player's crosshair ray for crisp feel & ATGM lock.
        let mut locked_idx: Option<usize> = None;
        let mut best_t = 2600.0f32;
        for (ei, e) in self.units.iter().enumerate() {
            if !e.alive || e.nation == nation || e.is_embarked() {
                continue;
            }
            let vx = e.pos[0] - origin[0];
            let vy = (e.pos[1] + 1.5) - origin[1];
            let vz = e.pos[2] - origin[2];
            let t = vx * dir[0] + vy * dir[1] + vz * dir[2];
            if t < 8.0 || t > best_t {
                continue;
            }
            let px = origin[0] + dir[0] * t - e.pos[0];
            let py = origin[1] + dir[1] * t - (e.pos[1] + 1.5);
            let pz = origin[2] + dir[2] * t - e.pos[2];
            let perp = (px * px + py * py + pz * pz).sqrt();
            let tol = (4.5 + t * 0.015).min(24.0);
            if perp <= tol {
                best_t = t;
                locked_idx = Some(ei);
            }
        }

        let target_pos = if let Some(ti) = locked_idx {
            let e = &self.units[ti];
            [e.pos[0], e.pos[1] + 1.4, e.pos[2]]
        } else if let Some(hit) = map.raycast_terrain(origin, dir, 2600.0) {
            hit
        } else {
            [
                origin[0] + dir[0] * 1200.0,
                origin[1] + dir[1] * 1200.0,
                origin[2] + dir[2] * 1200.0,
            ]
        };

        let kind = if firing_atgm {
            if arch_role == UnitRole::AirDefense
                && locked_idx.is_some_and(|ti| self.units[ti].archetype.role.is_air())
            {
                ProjectileKind::SamMissile
            } else {
                ProjectileKind::Atgm
            }
        } else {
            classify_primary_projectile(&self.units[ui].archetype)
        };
        let morale_state = self.units[ui].morale_state();
        let reload_mult = self.tech_for(nation).reload_mult();

        // Update turret/gun yaw to exact shot azimuth.
        let shot_yaw = dir[0].atan2(dir[2]);
        {
            let u = &mut self.units[ui];
            u.turret_yaw = shot_yaw;
            if arch_role.is_infantry() {
                u.hull_yaw = shot_yaw;
            }
            if firing_atgm {
                u.atgm_ammo = u.atgm_ammo.saturating_sub(1);
                u.atgm_reload_timer = 7.5 * reload_mult;
            } else {
                u.ammo = u.ammo.saturating_sub(1);
                u.reload_timer = (u.archetype.reload_sec * reload_mult).max(0.25);
            }
            u.recoil = 1.0;
            u.firing_reveal_timer = 5.0;
        }
        self.stats.shots_fired += 1;

        self.spawn_projectile(
            PendingShot {
                shooter_idx: ui,
                target_idx: locked_idx,
                target_pos,
                kind,
                use_atgm: firing_atgm,
                morale_state,
                ambush_bonus: false,
            },
            map,
        );
        true
    }

    pub fn issue_pop_smoke(&mut self, unit_ids: &[UnitId]) {
        for &id in unit_ids {
            let spawn = if let Some(u) = self.find_unit_mut(id) {
                if u.alive && !u.is_embarked() && u.smoke_charges > 0 {
                    u.smoke_charges -= 1;
                    let sx = u.pos[0] + u.turret_yaw.sin() * 14.0;
                    let sz = u.pos[2] + u.turret_yaw.cos() * 14.0;
                    Some((u.nation, u.callsign.clone(), [sx, u.pos[1] + 2.2, sz]))
                } else {
                    None
                }
            } else {
                None
            };
            if let Some((nation, callsign, pos)) = spawn {
                self.smoke_clouds.push(SmokeCloud {
                    pos,
                    radius_m: 4.5,
                    max_radius_m: 22.0,
                    age: 0.0,
                    duration: 24.0,
                });
                self.log_event(Some(nation), format!("{callsign} wirft Nebel!"));
            }
        }
    }

    /// Marks units as currently executing a manual player command that overrides
    /// any assigned Commander/Taskforce order until completion or `[X]` stop.
    pub fn mark_player_override(&mut self, unit_ids: &[UnitId]) {
        for &id in unit_ids {
            if let Some(u) = self.find_unit_mut(id) {
                if u.alive && u.taskforce_id.is_some() {
                    u.player_override = true;
                }
            }
        }
    }

    /// Assigns a dedicated air mission to selected owned supersonic jets.
    pub fn issue_jet_mission(
        &mut self,
        unit_ids: &[UnitId],
        mission: JetMission,
        target_xz: Option<[f32; 2]>,
    ) {
        for &id in unit_ids {
            let mut log_info: Option<(NationId, String)> = None;
            if let Some(u) = self.find_unit_mut(id) {
                if u.alive && u.archetype.role.is_aircraft() && u.airstrike_stage == 0 {
                    u.jet_mission = mission;
                    u.current_target = None;
                    if let Some(tgt) = target_xz {
                        u.order = UnitOrder::AirPatrol { center: tgt };
                        u.waypoints = vec![tgt];
                    } else if mission == JetMission::ReturnToBase {
                        u.waypoints.clear();
                    }
                    log_info = Some((u.nation, u.callsign.clone()));
                }
            }
            if let Some((nat, cs)) = log_info {
                self.log_event(
                    Some(nat),
                    format!("{cs}: Auftrag → {}", mission.label_de()),
                );
            }
        }
    }

    pub fn issue_stop(&mut self, unit_ids: &[UnitId]) {
        let mut wake_commander = false;
        for &id in unit_ids {
            if let Some(u) = self.find_unit_mut(id) {
                if u.alive {
                    u.order = UnitOrder::Idle;
                    u.waypoints.clear();
                    u.current_target = None;
                    if u.player_override {
                        u.player_override = false;
                        if u.taskforce_id.is_some() {
                            wake_commander = true;
                        }
                    } else if u.taskforce_id.is_some() {
                        wake_commander = true;
                    }
                }
            }
        }
        if wake_commander {
            self.commander_timer = 0.0;
        }
    }

    // -----------------------------------------------------------------------
    // V3 Mission, Economy, Techtree, Air Support & Kampfgruppen-Kommandeur APIs
    // -----------------------------------------------------------------------

    pub fn skip_prep_time(&mut self) {
        if self.prep_time_remaining > 0.0 {
            self.prep_time_remaining = 0.0;
            self.ai_timer = 0.0;
            self.ai_next_think = [0.0; MAX_PLAYERS];
            if self.mission_mode == MissionMode::Defense && self.defense_assault_started_at.is_none()
            {
                self.defense_assault_started_at = Some(self.sim_time_sec);
            }
            self.log_event(
                None,
                "Vorbereitungszeit übersprungen — Feindlicher Sturmangriff beginnt!".to_string(),
            );
        }
    }

    pub fn buy_upgrade(&mut self, nation: NationId, upg: TechUpgradeId) -> bool {
        if !self.mission_mode.uses_live_economy() {
            return false;
        }
        if self.tech_for(nation).has(upg) {
            return false;
        }
        if self.tech_for(nation).is_blocked_by_sibling(upg) {
            return false;
        }
        if let Some(prereq) = upg.prereq() {
            if !self.tech_for(nation).has(prereq) {
                return false;
            }
        }
        let cost = upg.cost_cp() as f32;
        if self.cp_for(nation) < cost {
            return false;
        }
        *self.cp_mut(nation) -= cost;
        self.tech_mut(nation).unlocked.push(upg);
        self.apply_doctrine_unit_bonuses(PlayerId(0), nation, upg);

        self.log_event(
            Some(nation),
            format!("{} erforscht: {}!", nation_code(nation), upg.label_de()),
        );
        true
    }

    pub(crate) fn apply_doctrine_unit_bonuses(
        &mut self,
        owner: PlayerId,
        nation: NationId,
        upg: TechUpgradeId,
    ) {
        let is_mp = self.is_multiplayer;
        match upg {
            TechUpgradeId::DoctrineArmorAps => {
                for u in &mut self.units {
                    let mine = if is_mp { u.owner == owner } else { u.nation == nation };
                    if mine && u.alive {
                        if matches!(
                            u.archetype.role,
                            UnitRole::MainBattleTank | UnitRole::InfantryFightingVehicle
                        ) {
                            u.aps_charges = u.aps_charges.max(3);
                        }
                        if !u.archetype.role.is_infantry()
                            && !u.archetype.role.is_air()
                            && !u.archetype.role.is_logistics()
                        {
                            u.smoke_charges = u.smoke_charges.saturating_add(2);
                        }
                    }
                }
            }
            TechUpgradeId::DoctrineAmbushCamo | TechUpgradeId::DoctrineFieldEngineers => {
                for u in &mut self.units {
                    let mine = if is_mp { u.owner == owner } else { u.nation == nation };
                    if mine
                        && u.alive
                        && matches!(
                            u.archetype.role,
                            UnitRole::LineInfantry | UnitRole::Recon | UnitRole::Logistics
                        )
                    {
                        u.mine_kits = u.mine_kits.saturating_add(1).min(3);
                    }
                }
            }
            _ => {}
        }
    }

    pub fn call_recon_drone(
        &mut self,
        map: &MapData,
        nation: NationId,
        target_xz: [f32; 2],
    ) -> bool {
        if !self.tech_for(nation).has_recon_drone() {
            return false;
        }
        // Only 1 active recon drone per nation at a time.
        if self.drones.iter().any(|d| d.nation == nation) {
            return false;
        }
        let use_live_econ = self.mission_mode.uses_live_economy();
        if self.drone_cooldown_for(nation) > 0.0 || (use_live_econ && self.cp_for(nation) < 110.0) {
            return false;
        }
        if use_live_econ {
            *self.cp_mut(nation) -= 110.0;
        }
        if self.side_idx(nation) == 0 {
            self.drone_cooldown_deu = 95.0;
        } else {
            self.drone_cooldown_rus = 95.0;
        }
        let center = [
            target_xz[0].clamp(40.0, map.size_m - 40.0),
            target_xz[1].clamp(40.0, map.size_m - 40.0),
        ];
        let orbit_r = 85.0;
        let px = center[0] + orbit_r;
        let pz = center[1];
        let py = sample_walkable_y(map, px, pz) + 105.0;
        let id = self.next_drone_id;
        self.next_drone_id += 1;
        self.drones.push(ReconDrone {
            id,
            nation,
            owner: self.owner_for_nation(nation),
            center,
            pos: [px, py, pz],
            yaw: 0.0,
            orbit_angle: 0.0,
            remaining_sec: 35.0,
            hp: 28.0,
            max_hp: 28.0,
        });
        self.log_event(
            Some(nation),
            format!(
                "{} startet Aufklärungsdrohne ({:.0}, {:.0}) — 35 s / 380 m Sektor!",
                nation_code(nation),
                center[0],
                center[1]
            ),
        );
        true
    }

    pub fn issue_deploy_bridge(
        &mut self,
        map: &MapData,
        unit_ids: &[UnitId],
        click_xz: [f32; 2],
    ) -> bool {
        let Some((span_a, span_b, _deck_y)) = find_bridge_span(map, click_xz) else {
            self.log_event(
                Some(self.player_nation),
                "Keine gültige Brückenstelle (18–135 m über Wasser, flache Ufer).".to_string(),
            );
            return false;
        };
        let mut issued = false;
        for &id in unit_ids {
            let Some(ui) = self.find_unit_idx(id) else {
                continue;
            };
            if !self.units[ui].alive || !self.units[ui].archetype.role.is_bridge_layer() {
                continue;
            }
            if self.units[ui].bridge_kits == 0 {
                let cs = self.units[ui].callsign.clone();
                let nat = self.units[ui].nation;
                self.log_event(
                    Some(nat),
                    format!("{cs}: Keine Brücke geladen — erst bei LOG-LKW nachfüllen!"),
                );
                continue;
            }
            let start = [self.units[ui].pos[0], self.units[ui].pos[2]];
            let abutment = if dist_xz(start, span_a) <= dist_xz(start, span_b) {
                span_a
            } else {
                span_b
            };
            let goal = self
                .nav
                .nearest_passable_xz_mode(abutment, NavMode::Vehicle, 14)
                .unwrap_or(abutment);
            let path = self.nav.find_path_mode(start, goal, NavMode::Vehicle);
            let u = &mut self.units[ui];
            u.order = UnitOrder::DeployBridge { target: click_xz };
            u.waypoints = path;
            u.current_target = None;
            issued = true;
        }
        issued
    }

    /// Applies combat/explosion damage to a deployed temporary bridge. NEVER affects `map.bridges`.
    pub fn damage_temp_bridge(&mut self, tb_id: u32, dmg: f32, map: &MapData) {
        if dmg <= 0.0 {
            return;
        }
        let Some(pos) = self.temp_bridges.iter().position(|b| b.id == tb_id) else {
            return;
        };
        self.temp_bridges[pos].hp = (self.temp_bridges[pos].hp - dmg).max(0.0);
        if self.temp_bridges[pos].hp > 0.0 {
            return;
        }
        let collapsed = self.temp_bridges.remove(pos);
        let mid = [
            (collapsed.start[0] + collapsed.end[0]) * 0.5,
            collapsed.deck_y + 0.5,
            (collapsed.start[1] + collapsed.end[1]) * 0.5,
        ];
        self.explosions.push(ExplosionEvent {
            pos: mid,
            radius_m: 16.0,
            age: 0.0,
            duration: 1.6,
            kind: ExplosionKind::HeBlast,
        });
        self.log_event(
            None,
            "Pionierbrücke wurde zerstört und ist eingestürzt!".to_string(),
        );
        // Rebuild NavGrid without collapsed temp bridge, preserving all other intact temp bridges.
        let mut new_nav = NavGrid::build(map);
        for tb in &self.temp_bridges {
            new_nav.add_temp_bridge(tb, map);
        }
        self.nav = new_nav;

        // Sink non-amphibious ground units standing over deep water on the collapsed span.
        let side_nations = self.side_nations;
        let mut sunk_logs = Vec::new();
        for u in &mut self.units {
            if !u.alive
                || u.is_embarked()
                || u.archetype.role.is_air()
                || u.archetype.is_amphibious
            {
                continue;
            }
            if is_on_any_bridge_deck(map, std::slice::from_ref(&collapsed), u.pos[0], u.pos[2])
                .is_some()
                && map.river_enabled
                && map.sample_height(u.pos[0], u.pos[2]) < map.water_level - 0.5
            {
                u.hp = 0.0;
                u.alive = false;
                u.vel = [0.0; 3];
                u.order = UnitOrder::Idle;
                u.waypoints.clear();
                u.current_target = None;
                u.wreck_smoke_timer = 15.0;
                let sidx = if u.nation == side_nations[0] {
                    0
                } else if u.nation == side_nations[1] {
                    1
                } else if matches!(u.nation, NationId::Germany | NationId::France | NationId::Britain) {
                    0
                } else {
                    1
                };
                if sidx == 0 {
                    self.stats.losses_deu += 1;
                    self.stats.kills_rus += 1;
                } else {
                    self.stats.losses_rus += 1;
                    self.stats.kills_deu += 1;
                }
                sunk_logs.push((u.nation, format!("{} ist im Fluss versunken!", u.callsign)));
            }
        }
        for (nat, msg) in sunk_logs {
            self.log_event(Some(nat), msg);
        }
    }

    pub fn requisition_unit(
        &mut self,
        map: &MapData,
        nation: NationId,
        archetype_id: &str,
        rally_xz: Option<[f32; 2]>,
    ) -> Option<UnitId> {
        if !self.mission_mode.uses_live_economy() {
            return None;
        }
        let arch = self
            .nation_cfg(nation)
            .units
            .iter()
            .find(|a| a.id == archetype_id)
            .cloned()?;

        if self.tech_for(nation).max_unlocked_tier() < arch.tech_tier {
            return None;
        }
        let cost = arch.cost_cp as f32;
        if self.cp_for(nation) < cost {
            return None;
        }
        *self.cp_mut(nation) -= cost;

        let is_heli = arch.role.is_helicopter();
        let is_int = arch.role.is_aircraft();
        let spawn_xz = if is_heli {
            let hp = self.helipad_for(map, nation);
            [
                hp[0].clamp(20.0, map.size_m - 20.0),
                hp[1].clamp(20.0, map.size_m - 20.0),
            ]
        } else if is_int {
            let rw = self.runway_for(map, nation);
            [
                rw[0].clamp(40.0, map.size_m - 40.0),
                rw[1].clamp(40.0, map.size_m - 40.0),
            ]
        } else {
            let base = if let Some(hb) = self.homebase_for(nation) {
                hb.center
            } else if self.side_idx(nation) == 0 {
                [map.size_m * 0.14, map.size_m * 0.5]
            } else {
                [map.size_m * 0.86, map.size_m * 0.5]
            };
            let idx = self.next_unit_id as f32;
            let raw = [
                base[0] + (idx * 2.1).cos() * 28.0,
                base[1] + (idx * 1.7).sin() * 28.0,
            ];
            self.safe_spawn_xz(map, raw, arch.role.is_infantry())
        };
        let yaw = yaw_from_dir(
            map.town_center[0] - spawn_xz[0],
            map.town_center[1] - spawn_xz[1],
        );

        let platoon_name = if is_int {
            "Jagdstaffel"
        } else if is_heli {
            "Heeresflieger"
        } else {
            "Verstärkung"
        };
        let pid = if let Some(p) = self
            .platoons
            .iter()
            .find(|p| p.nation == nation && p.name == platoon_name)
        {
            p.id
        } else {
            let new_pid = self.alloc_platoon_id();
            self.platoons.push(Platoon {
                id: new_pid,
                nation,
                owner: self.owner_for_nation(nation),
                name: platoon_name.to_string(),
                role_summary: if is_int {
                    "Abfangjäger".to_string()
                } else if is_heli {
                    "Hubschrauber".to_string()
                } else {
                    "Reserve-Einheiten".to_string()
                },
                unit_ids: Vec::new(),
            });
            new_pid
        };

        let callsign = format_callsign(nation, arch.role, self.next_unit_id as usize);
        let arch_name = arch.name.clone();
        let uid = self.spawn_unit(map, pid, nation, arch, callsign, spawn_xz, yaw);
        if self.tech_for(nation).has_aps() {
            if let Some(u) = self.find_unit_mut(uid) {
                if !u.archetype.role.is_infantry()
                    && !u.archetype.role.is_air()
                    && !u.archetype.role.is_logistics()
                {
                    u.smoke_charges = u.smoke_charges.saturating_add(2);
                }
            }
        }
        if let Some(p) = self.platoons.iter_mut().find(|p| p.id == pid) {
            p.unit_ids.push(uid);
        }

        if is_int {
            let patrol_center = rally_xz.unwrap_or(map.town_center);
            if let Some(u) = self.find_unit_mut(uid) {
                u.jet_mission = if u.archetype.role.is_strike_aircraft() {
                    JetMission::CloseAirSupport
                } else {
                    JetMission::AirSuperiority
                };
                u.order = UnitOrder::AirPatrol {
                    center: patrol_center,
                };
                u.waypoints = vec![patrol_center];
            }
        } else if let Some(rally) = rally_xz {
            self.issue_move_formation(map, &[uid], rally, OrderMoveMode::AttackMove);
        }

        self.log_event(
            Some(nation),
            format!("{} ruft Verstärkung: {arch_name}!", nation_code(nation)),
        );
        Some(uid)
    }

    pub fn call_airstrike(
        &mut self,
        map: &MapData,
        nation: NationId,
        archetype_id: &str,
        target_xz: [f32; 2],
    ) -> bool {
        let owner = self.owner_for_nation(nation);
        self.call_airstrike_for_player(map, owner, nation, archetype_id, target_xz)
    }

    pub fn call_airstrike_for_player(
        &mut self,
        map: &MapData,
        owner: PlayerId,
        nation: NationId,
        archetype_id: &str,
        target_xz: [f32; 2],
    ) -> bool {
        let Some(arch) = self
            .nation_cfg(nation)
            .units
            .iter()
            .find(|a| a.id == archetype_id && a.role.is_strike_aircraft())
            .cloned() else {
            return false;
        };

        if self.is_multiplayer {
            if self.uses_live_economy {
                let cost = arch.cost_cp as f32;
                let Some(ps) = self.player_state(owner) else {
                    return false;
                };
                if ps.tech.max_unlocked_tier() < arch.tech_tier || ps.cp < cost {
                    return false;
                }
                if let Some(pm) = self.player_state_mut(owner) {
                    pm.cp -= cost;
                }
            } else {
                let Some(ps) = self.player_state(owner) else {
                    return false;
                };
                if ps.airstrike_charges == 0 {
                    return false;
                }
                if let Some(pm) = self.player_state_mut(owner) {
                    pm.airstrike_charges -= 1;
                }
            }
        } else if self.mission_mode.uses_live_economy() {
            if self.tech_for(nation).max_unlocked_tier() < arch.tech_tier {
                return false;
            }
            let cost = arch.cost_cp as f32;
            if self.cp_for(nation) < cost {
                return false;
            }
            *self.cp_mut(nation) -= cost;
        } else {
            if self.airstrike_charges_for(nation) == 0 {
                return false;
            }
            *self.airstrike_charges_mut(nation) -= 1;
        }

        let hb_opt = if self.is_multiplayer {
            self.player_state(owner)
                .map(|p| &p.homebase)
                .or_else(|| self.homebase_for(nation))
        } else {
            self.homebase_for(nation)
        };
        let (runway_start, runway_end) = if let Some(hb) = hb_opt {
            (hb.runway_start, hb.runway_end)
        } else if self.side_idx(nation) == 0 {
            ([40.0, map.size_m * 0.5], [320.0, map.size_m * 0.5])
        } else {
            (
                [map.size_m - 40.0, map.size_m * 0.5],
                [map.size_m - 320.0, map.size_m * 0.5],
            )
        };
        let yaw = yaw_from_dir(runway_end[0] - runway_start[0], runway_end[1] - runway_start[1]);
        let clamped_target = [
            target_xz[0].clamp(20.0, map.size_m - 20.0),
            target_xz[1].clamp(20.0, map.size_m - 20.0),
        ];

        let platoon_name = match nation {
            NationId::Germany => "Luftwaffe",
            NationId::Russia => "Luftstreitkräfte",
            NationId::China => "PLAAF Luftschlag",
            NationId::France => "Armée de l'Air",
            NationId::Britain => "Royal Air Force",
        };
        let pid = if let Some(p) = self.platoons.iter().find(|p| {
            let same_owner = if self.is_multiplayer {
                p.owner == owner
            } else {
                p.nation == nation
            };
            same_owner && p.name == platoon_name
        }) {
            p.id
        } else {
            let new_pid = self.alloc_platoon_id();
            self.platoons.push(Platoon {
                id: new_pid,
                nation,
                owner,
                name: platoon_name.to_string(),
                role_summary: "CAS-Luftunterstützung".to_string(),
                unit_ids: Vec::new(),
            });
            new_pid
        };

        let callsign = format_callsign(nation, arch.role, self.next_unit_id as usize);
        let uid = if self.is_multiplayer {
            self.spawn_unit_for_player(
                map,
                pid,
                owner,
                nation,
                arch,
                callsign.clone(),
                runway_start,
                yaw,
            )
        } else {
            self.spawn_unit(
                map,
                pid,
                nation,
                arch,
                callsign.clone(),
                runway_start,
                yaw,
            )
        };
        if let Some(u) = self.find_unit_mut(uid) {
            u.altitude_m = 0.0;
            u.pos[1] = sample_walkable_y(map, runway_start[0], runway_start[1]);
            u.ammo = 5;
            u.airstrike_stage = 1;
            u.airstrike_target = Some(clamped_target);
            u.order = UnitOrder::FirePosition {
                target: clamped_target,
                smoke: false,
            };
            u.waypoints = vec![runway_end, clamped_target];
        }
        if let Some(p) = self.platoons.iter_mut().find(|p| p.id == pid) {
            p.unit_ids.push(uid);
        }

        self.log_event(
            Some(nation),
            format!("{callsign} startet zum Luftschlag!"),
        );
        true
    }

    pub fn assign_to_taskforce(
        &mut self,
        slot: usize,
        unit_ids: &[UnitId],
        stance: CommanderStance,
        objective_xz: [f32; 2],
    ) {
        let slot = slot.min(3);
        let tf_id = TaskforceId((slot + 1) as u32);
        let tf_name = taskforce_slot_name(slot);
        let clamped_obj = [
            objective_xz[0].clamp(16.0, self.nav.size_m - 16.0),
            objective_xz[1].clamp(16.0, self.nav.size_m - 16.0),
        ];

        // Determine nation from first valid unit or fallback to player_nation.
        let nation = unit_ids
            .iter()
            .find_map(|&id| {
                self.find_unit(id)
                    .filter(|u| u.alive && !u.archetype.role.is_strike_aircraft())
                    .map(|u| u.nation)
            })
            .unwrap_or(self.player_nation);

        // Detach units from any previous taskforce first.
        for &uid in unit_ids {
            for tf in &mut self.taskforces {
                tf.unit_ids.retain(|&id| id != uid);
            }
            if let Some(u) = self.find_unit_mut(uid) {
                if u.taskforce_id.is_some() {
                    u.taskforce_id = None;
                }
            }
        }
        self.taskforces
            .retain(|tf| tf.id == tf_id || !tf.unit_ids.is_empty());

        let pos = if let Some(i) = self.taskforces.iter().position(|t| t.id == tf_id) {
            i
        } else {
            let near_zone = self
                .zones
                .iter()
                .filter(|z| dist_xz(z.center, clamped_obj) <= 140.0)
                .min_by(|a, b| {
                    dist_xz(a.center, clamped_obj).total_cmp(&dist_xz(b.center, clamped_obj))
                })
                .map(|z| z.id);
            let init_obj = near_zone
                .and_then(|zid| self.zones.iter().find(|z| z.id == zid).map(|z| z.center))
                .unwrap_or(clamped_obj);
            self.taskforces.push(CommanderTaskforce {
                id: tf_id,
                nation,
                owner: self.owner_for_nation(nation),
                name: tf_name.to_string(),
                stance,
                objective_xz: init_obj,
                unit_ids: Vec::new(),
                status_text: "Bereit".to_string(),
                role_label: "Verbundgruppe".to_string(),
                target_zone: near_zone,
            });
            self.taskforces.len() - 1
        };

        // Preserve existing objective & zone when appending more units to an active slot.
        let was_empty = self.taskforces[pos].unit_ids.is_empty();
        self.taskforces[pos].nation = nation;
        self.taskforces[pos].name = tf_name.to_string();
        if was_empty {
            self.taskforces[pos].stance = stance;
        }

        for &uid in unit_ids {
            if self.taskforces[pos].unit_ids.len() >= MAX_TASKFORCE_UNITS {
                break;
            }
            if self.taskforces[pos].unit_ids.contains(&uid) {
                continue;
            }
            let valid = self
                .find_unit(uid)
                .is_some_and(|u| u.alive && !u.archetype.role.is_strike_aircraft());
            if valid {
                self.taskforces[pos].unit_ids.push(uid);
                if let Some(u) = self.find_unit_mut(uid) {
                    u.taskforce_id = Some(tf_id);
                }
            }
        }

        let ids_copy = self.taskforces[pos].unit_ids.clone();
        let st_copy = self.taskforces[pos].stance;
        let role_lbl = self.infer_taskforce_role_label(&ids_copy, st_copy);
        let n = ids_copy.len();
        self.taskforces[pos].role_label = role_lbl;
        self.taskforces[pos].status_text = format!(
            "{} bereit ({n}/{MAX_TASKFORCE_UNITS} Einh.)",
            st_copy.label_de()
        );
        self.commander_timer = 0.0;
    }

    pub fn remove_unit_from_taskforce(&mut self, unit_id: UnitId) {
        for tf in &mut self.taskforces {
            tf.unit_ids.retain(|&id| id != unit_id);
        }
        if let Some(u) = self.find_unit_mut(unit_id) {
            u.taskforce_id = None;
        }
        self.taskforces.retain(|tf| !tf.unit_ids.is_empty());
        let updates: Vec<(TaskforceId, String)> = self
            .taskforces
            .iter()
            .map(|tf| (tf.id, self.infer_taskforce_role_label(&tf.unit_ids, tf.stance)))
            .collect();
        for (id, lbl) in updates {
            if let Some(tf) = self.taskforces.iter_mut().find(|t| t.id == id) {
                tf.role_label = lbl;
            }
        }
    }

    pub fn set_taskforce_stance(&mut self, tf_id: TaskforceId, stance: CommanderStance) {
        let role_upd = self
            .taskforces
            .iter()
            .find(|t| t.id == tf_id)
            .map(|t| self.infer_taskforce_role_label(&t.unit_ids, stance));
        if let Some(tf) = self.taskforces.iter_mut().find(|t| t.id == tf_id) {
            tf.stance = stance;
            if let Some(lbl) = role_upd {
                tf.role_label = lbl;
            }
            tf.status_text = format!("Befehl: {}", stance.label_de());
            self.commander_timer = 0.0;
        }
    }

    pub fn set_taskforce_zone_objective(&mut self, tf_id: TaskforceId, zone_id: CaptureZoneId) {
        let Some((center, zname)) = self
            .zones
            .iter()
            .find(|z| z.id == zone_id)
            .map(|z| (z.center, z.name.clone()))
        else {
            return;
        };
        if let Some(tf) = self.taskforces.iter_mut().find(|t| t.id == tf_id) {
            tf.target_zone = Some(zone_id);
            tf.objective_xz = center;
            tf.status_text = format!("Ziel: {zname}");
            self.commander_timer = 0.0;
        }
    }

    pub fn set_taskforce_objective(&mut self, tf_id: TaskforceId, objective_xz: [f32; 2]) {
        let clamped = [
            objective_xz[0].clamp(16.0, self.nav.size_m - 16.0),
            objective_xz[1].clamp(16.0, self.nav.size_m - 16.0),
        ];
        if let Some(tf) = self.taskforces.iter_mut().find(|t| t.id == tf_id) {
            tf.target_zone = None;
            tf.objective_xz = clamped;
            tf.status_text = format!("Neues Ziel ({:.0}, {:.0})", clamped[0], clamped[1]);
            self.commander_timer = 0.0;
        }
    }

    pub fn disband_taskforce(&mut self, tf_id: TaskforceId) {
        if let Some(idx) = self.taskforces.iter().position(|t| t.id == tf_id) {
            let removed = self.taskforces.remove(idx);
            for uid in removed.unit_ids {
                if let Some(u) = self.find_unit_mut(uid) {
                    if u.taskforce_id == Some(tf_id) {
                        u.taskforce_id = None;
                    }
                }
            }
        }
    }

    pub fn disband_all_taskforces(&mut self, nation: NationId) {
        let ids: Vec<TaskforceId> = self
            .taskforces
            .iter()
            .filter(|t| t.nation == nation)
            .map(|t| t.id)
            .collect();
        for id in ids {
            self.disband_taskforce(id);
        }
    }

    fn infer_taskforce_role_label(&self, unit_ids: &[UnitId], stance: CommanderStance) -> String {
        let mut mbt = 0usize;
        let mut ifv = 0usize;
        let mut inf = 0usize;
        let mut recon = 0usize;
        let mut atgm = 0usize;
        let mut arty = 0usize;
        let mut heli = 0usize;
        for &uid in unit_ids {
            if let Some(u) = self.find_unit(uid) {
                match u.archetype.role {
                    UnitRole::MainBattleTank => mbt += 1,
                    UnitRole::InfantryFightingVehicle => ifv += 1,
                    UnitRole::LineInfantry => inf += 1,
                    UnitRole::Recon => recon += 1,
                    UnitRole::AtgmTeam => atgm += 1,
                    UnitRole::SelfPropelledArtillery => arty += 1,
                    UnitRole::AttackHelicopter => heli += 1,
                    _ => {}
                }
            }
        }
        if arty > 0 && mbt == 0 && ifv == 0 {
            "Feuerbasis".to_string()
        } else if heli > 0 && heli >= mbt + ifv {
            "Luftkavallerie".to_string()
        } else if (recon + atgm) > 0 && mbt == 0 && (recon + atgm) >= inf {
            "Aufklärer & Jagd".to_string()
        } else if mbt > 0 && ifv > 0 {
            if stance == CommanderStance::Flank {
                "Flankenkeil".to_string()
            } else {
                "Panzerstoß".to_string()
            }
        } else if stance == CommanderStance::Defend && inf + atgm > 0 {
            "Sicherung".to_string()
        } else {
            match stance {
                CommanderStance::Assault => "Stoßtrupp".to_string(),
                CommanderStance::Defend => "Abwehrgruppe".to_string(),
                CommanderStance::Flank => "Flankenkeil".to_string(),
                CommanderStance::ReconScreen => "Aufklärungszug".to_string(),
                CommanderStance::FireSupport => "Feuer & Schutz".to_string(),
            }
        }
    }

    pub fn auto_organize_taskforces(&mut self, map: &MapData, nation: NationId) {
        self.disband_all_taskforces(nation);

        let all_units: Vec<(UnitId, UnitRole)> = self
            .units
            .iter()
            .filter(|u| {
                u.nation == nation
                    && u.alive
                    && !u.is_embarked()
                    && !u.archetype.role.is_strike_aircraft()
            })
            .map(|u| (u.id, u.archetype.role))
            .collect();
        if all_units.is_empty() {
            return;
        }

        let home_anchor = self
            .homebase_for(nation)
            .map(|h| h.center)
            .unwrap_or_else(|| self.center_of_faction(nation));
        let enemy_anchor = self
            .homebase_for(self.enemy_nation_of(nation))
            .map(|h| h.center)
            .unwrap_or_else(|| [map.size_m - home_anchor[0], map.size_m - home_anchor[1]]);
        let axis = {
            let dx = enemy_anchor[0] - home_anchor[0];
            let dz = enemy_anchor[1] - home_anchor[1];
            let l = (dx * dx + dz * dz).sqrt().max(1.0);
            [dx / l, dz / l]
        };
        let right = [-axis[1], axis[0]];

        // Sort capture zones by distance to own homebase: near / mid / far.
        let mut sorted_zones: Vec<(CaptureZoneId, [f32; 2], String)> = self
            .zones
            .iter()
            .map(|z| (z.id, z.center, z.name.clone()))
            .collect();
        sorted_zones.sort_by(|a, b| {
            dist_xz(a.1, home_anchor).total_cmp(&dist_xz(b.1, home_anchor))
        });

        let (near_obj, near_zid, mid_obj, mid_zid, far_obj, far_zid) = if sorted_zones.len() >= 3 {
            (
                sorted_zones[0].1,
                Some(sorted_zones[0].0),
                sorted_zones[1].1,
                Some(sorted_zones[1].0),
                sorted_zones[2].1,
                Some(sorted_zones[2].0),
            )
        } else if sorted_zones.len() == 2 {
            (
                sorted_zones[0].1,
                Some(sorted_zones[0].0),
                sorted_zones[1].1,
                Some(sorted_zones[1].0),
                sorted_zones[1].1,
                Some(sorted_zones[1].0),
            )
        } else if sorted_zones.len() == 1 {
            let c = sorted_zones[0].1;
            let zid = Some(sorted_zones[0].0);
            (c, zid, c, zid, c, zid)
        } else {
            let tc = map.town_center;
            let near = [
                (tc[0] - axis[0] * 140.0).clamp(40.0, map.size_m - 40.0),
                (tc[1] - axis[1] * 140.0).clamp(40.0, map.size_m - 40.0),
            ];
            let far = [
                (tc[0] + right[0] * 240.0).clamp(40.0, map.size_m - 40.0),
                (tc[1] + right[1] * 240.0).clamp(40.0, map.size_m - 40.0),
            ];
            (near, None, tc, None, far, None)
        };

        let mut mbts = Vec::new();
        let mut ifvs = Vec::new();
        let mut infs = Vec::new();
        let mut recons = Vec::new();
        let mut atgms = Vec::new();
        let mut artys = Vec::new();
        let mut aas = Vec::new();
        let mut logs = Vec::new();
        let mut helis = Vec::new();
        let mut cmds = Vec::new();

        for (id, role) in all_units {
            match role {
                UnitRole::MainBattleTank => mbts.push(id),
                UnitRole::InfantryFightingVehicle => ifvs.push(id),
                UnitRole::LineInfantry => infs.push(id),
                UnitRole::Recon => recons.push(id),
                UnitRole::AtgmTeam => atgms.push(id),
                UnitRole::SelfPropelledArtillery => artys.push(id),
                UnitRole::AirDefense => aas.push(id),
                UnitRole::Logistics | UnitRole::BridgeLayer => logs.push(id),
                UnitRole::AttackHelicopter | UnitRole::TransportHelicopter => helis.push(id),
                UnitRole::CommandVehicle => cmds.push(id),
                UnitRole::StrikeAircraft | UnitRole::InterceptorAircraft => {}
            }
        }

        let mut g_alpha: Vec<UnitId> = Vec::new();
        let mut g_bravo: Vec<UnitId> = Vec::new();
        let mut g_charlie: Vec<UnitId> = Vec::new();
        let mut g_delta: Vec<UnitId> = Vec::new();

        let push_capped = |target: &mut Vec<UnitId>, overflow: &mut Vec<UnitId>, id: UnitId| {
            if target.len() < MAX_TASKFORCE_UNITS {
                target.push(id);
            } else {
                overflow.push(id);
            }
        };

        // Slot 0 — KG Alpha: Main armored spearhead (~60% MBTs & IFVs + inf + 1 AA + 1 LOG + CMD).
        let alpha_mbt_n = if mbts.len() <= 1 {
            mbts.len()
        } else {
            ((mbts.len() as f32) * 0.6).ceil() as usize
        };
        let alpha_ifv_n = if ifvs.len() <= 1 {
            ifvs.len()
        } else {
            ((ifvs.len() as f32) * 0.6).ceil() as usize
        };
        for id in mbts.drain(..alpha_mbt_n) {
            push_capped(&mut g_alpha, &mut g_delta, id);
        }
        for id in ifvs.drain(..alpha_ifv_n) {
            push_capped(&mut g_alpha, &mut g_delta, id);
        }
        for id in cmds.drain(..) {
            push_capped(&mut g_alpha, &mut g_delta, id);
        }
        if let Some(id) = aas.pop() {
            push_capped(&mut g_alpha, &mut g_delta, id);
        }
        if let Some(id) = logs.pop() {
            push_capped(&mut g_alpha, &mut g_delta, id);
        }
        let alpha_inf_n = infs.len().min(alpha_ifv_n.max(1));
        for id in infs.drain(..alpha_inf_n) {
            push_capped(&mut g_alpha, &mut g_delta, id);
        }

        // Slot 1 — KG Bravo: Recon, ATGM hunters, helicopters & fast flanking armor.
        for id in recons.drain(..) {
            push_capped(&mut g_bravo, &mut g_delta, id);
        }
        for id in atgms.drain(..) {
            push_capped(&mut g_bravo, &mut g_delta, id);
        }
        for id in helis.drain(..) {
            push_capped(&mut g_bravo, &mut g_delta, id);
        }
        for id in mbts.drain(..) {
            push_capped(&mut g_bravo, &mut g_delta, id);
        }
        for id in ifvs.drain(..) {
            push_capped(&mut g_bravo, &mut g_delta, id);
        }

        // Slot 2 — KG Charlie: Artillery + remaining infantry / AA / LOG security.
        let charlie_has_arty = !artys.is_empty();
        for id in artys.drain(..) {
            push_capped(&mut g_charlie, &mut g_delta, id);
        }
        for id in infs.drain(..) {
            push_capped(&mut g_charlie, &mut g_delta, id);
        }
        for id in aas.drain(..) {
            push_capped(&mut g_charlie, &mut g_delta, id);
        }
        for id in logs.drain(..) {
            push_capped(&mut g_charlie, &mut g_delta, id);
        }

        // If Alpha ended up empty (e.g. odd custom roster), avoid leaving Slot 0 blank.
        let alpha_stance = if self.mission_mode == MissionMode::Defense {
            CommanderStance::Defend
        } else {
            CommanderStance::Assault
        };
        let bravo_stance = if matches!(
            self.mission_mode,
            MissionMode::Assault | MissionMode::Annihilation
        ) {
            CommanderStance::Flank
        } else {
            CommanderStance::ReconScreen
        };
        let charlie_stance = if charlie_has_arty {
            CommanderStance::FireSupport
        } else {
            CommanderStance::Defend
        };
        let (charlie_obj, charlie_zid) = if charlie_has_arty {
            (mid_obj, mid_zid)
        } else {
            (near_obj, near_zid)
        };

        let defs: [(usize, Vec<UnitId>, CommanderStance, [f32; 2], Option<CaptureZoneId>); 4] = [
            (0, g_alpha, alpha_stance, mid_obj, mid_zid),
            (1, g_bravo, bravo_stance, far_obj, far_zid),
            (2, g_charlie, charlie_stance, charlie_obj, charlie_zid),
            (3, g_delta, CommanderStance::Assault, mid_obj, mid_zid),
        ];

        let mut created = 0usize;
        for (slot, ids, stance, obj, zid) in defs {
            if ids.is_empty() {
                continue;
            }
            created += 1;
            self.assign_to_taskforce(slot, &ids, stance, obj);
            let tf_id = TaskforceId((slot + 1) as u32);
            if let Some(tf) = self.taskforces.iter_mut().find(|t| t.id == tf_id) {
                tf.objective_xz = obj;
                tf.target_zone = zid;
            }
        }
        self.commander_timer = 0.0;
        self.log_event(
            Some(nation),
            format!("Kommandeur: {created} Kampfgruppen automatisch eingeteilt!"),
        );
    }

    pub fn assign_unassigned_to_taskforces(&mut self, map: &MapData, nation: NationId) -> usize {
        let has_any = self.taskforces.iter().any(|t| t.nation == nation);
        if !has_any {
            self.auto_organize_taskforces(map, nation);
            return self
                .taskforces
                .iter()
                .filter(|t| t.nation == nation)
                .map(|t| t.unit_ids.len())
                .sum();
        }

        let free_units: Vec<(UnitId, UnitRole)> = self
            .units
            .iter()
            .filter(|u| {
                u.nation == nation
                    && u.alive
                    && !u.is_embarked()
                    && !u.archetype.role.is_strike_aircraft()
                    && u.taskforce_id.is_none()
            })
            .map(|u| (u.id, u.archetype.role))
            .collect();
        let mut assigned = 0usize;

        for (uid, role) in free_units {
            let mut best: Option<(TaskforceId, i32)> = None;
            for tf in self.taskforces.iter().filter(|t| t.nation == nation) {
                if tf.unit_ids.len() >= MAX_TASKFORCE_UNITS {
                    continue;
                }
                let has_aa = tf.unit_ids.iter().any(|id| {
                    self.find_unit(*id)
                        .is_some_and(|u| u.archetype.role == UnitRole::AirDefense)
                });
                let has_log = tf.unit_ids.iter().any(|id| {
                    self.find_unit(*id)
                        .is_some_and(|u| u.archetype.role.is_logistics())
                });
                let score = match role {
                    UnitRole::SelfPropelledArtillery => {
                        if tf.stance == CommanderStance::FireSupport {
                            100
                        } else {
                            20
                        }
                    }
                    UnitRole::Recon | UnitRole::AtgmTeam | UnitRole::AttackHelicopter => {
                        if matches!(
                            tf.stance,
                            CommanderStance::ReconScreen | CommanderStance::Flank
                        ) {
                            95
                        } else {
                            30
                        }
                    }
                    UnitRole::Logistics => {
                        if !has_log {
                            80 + tf.unit_ids.len() as i32 * 4
                        } else {
                            15
                        }
                    }
                    UnitRole::AirDefense => {
                        if !has_aa {
                            if tf.stance == CommanderStance::Assault {
                                90
                            } else {
                                70
                            }
                        } else {
                            20
                        }
                    }
                    _ => {
                        let stance_bonus = match tf.stance {
                            CommanderStance::Assault | CommanderStance::Defend => 65,
                            CommanderStance::Flank => 55,
                            _ => 25,
                        };
                        stance_bonus - tf.unit_ids.len() as i32 * 3
                    }
                };
                if best.map_or(true, |(_, bs)| score > bs) {
                    best = Some((tf.id, score));
                }
            }

            if let Some((tf_id, _)) = best {
                if let Some(tf) = self.taskforces.iter_mut().find(|t| t.id == tf_id) {
                    tf.unit_ids.push(uid);
                    let ids_copy = tf.unit_ids.clone();
                    let st_copy = tf.stance;
                    if let Some(u) = self.find_unit_mut(uid) {
                        u.taskforce_id = Some(tf_id);
                    }
                    let role_lbl = self.infer_taskforce_role_label(&ids_copy, st_copy);
                    if let Some(tf) = self.taskforces.iter_mut().find(|t| t.id == tf_id) {
                        tf.role_label = role_lbl;
                    }
                    assigned += 1;
                }
            }
        }
        if assigned > 0 {
            self.commander_timer = 0.0;
            self.log_event(
                Some(nation),
                format!("Kommandeur: {assigned} Reserve-Einh. den Kampfgruppen zugeteilt."),
            );
        }
        assigned
    }

    fn building_reserved_count(&self, building_idx: usize) -> usize {
        self.units
            .iter()
            .filter(|u| {
                u.alive
                    && (u.garrisoned_building == Some(building_idx)
                        || matches!(
                            u.order,
                            UnitOrder::GarrisonBuilding { building_idx: bi } if bi == building_idx
                        ))
            })
            .count()
    }

    fn exit_garrison(&mut self, map: &MapData, ui: usize) {
        let Some(bi) = self.units[ui].garrisoned_building.take() else {
            return;
        };
        if let Some(b) = map.buildings.get(bi) {
            let half = b.aabb_half_extents_xz();
            let rad = half[0].max(half[1]) + 6.5;
            let yaw = self.units[ui].hull_yaw;
            let mut placed = [b.pos[0] + yaw.sin() * rad, b.pos[2] + yaw.cos() * rad];
            for k in 0..8 {
                let a = yaw + k as f32 * (PI * 0.25);
                let cand = [
                    (b.pos[0] + a.sin() * rad).clamp(6.0, map.size_m - 6.0),
                    (b.pos[2] + a.cos() * rad).clamp(6.0, map.size_m - 6.0),
                ];
                if self.nav.is_passable_xz(cand[0], cand[1], true)
                    && !is_point_near_any_building(map, cand[0], cand[1], 1.2)
                {
                    placed = cand;
                    break;
                }
            }
            let y = sample_walkable_y(map, placed[0], placed[1]);
            self.units[ui].pos = [placed[0], y, placed[1]];
        }
    }

    fn unload_single_passenger(&mut self, map: &MapData, transport_id: UnitId, inf_id: UnitId) {
        let Some(ti) = self.find_unit_idx(transport_id) else {
            return;
        };
        let slot_idx = self.units[ti]
            .passengers
            .iter()
            .position(|&p| p == inf_id)
            .unwrap_or(0);
        self.units[ti].passengers.retain(|&p| p != inf_id);
        let t_pos = self.units[ti].pos;
        let t_yaw = self.units[ti].hull_yaw;

        let fan = (slot_idx as f32 - 0.5) * 0.55;
        let out_yaw = t_yaw + PI + fan;
        let dist = 9.0 + (slot_idx as f32) * 2.5;
        let raw = [
            (t_pos[0] + out_yaw.sin() * dist).clamp(6.0, map.size_m - 6.0),
            (t_pos[2] + out_yaw.cos() * dist).clamp(6.0, map.size_m - 6.0),
        ];
        let drop = if self.nav.is_passable_xz(raw[0], raw[1], true) {
            raw
        } else {
            self.nav.nearest_passable_xz(raw, true, 5).unwrap_or(raw)
        };
        let y = sample_walkable_y(map, drop[0], drop[1]);

        if let Some(inf) = self.find_unit_mut(inf_id) {
            inf.loaded_in = None;
            inf.pos = [drop[0], y, drop[1]];
            inf.vel = [0.0; 3];
            inf.order = UnitOrder::Idle;
            inf.waypoints.clear();
        }
    }

    // -----------------------------------------------------------------------
    // Main Simulation Step
    // -----------------------------------------------------------------------

    pub fn step(&mut self, dt: f32, map: &MapData, building_grid: &BuildingGrid) {
        if dt <= 0.0 {
            return;
        }
        let dt = dt.min(0.2);

        self.sync_legacy_into_players();
        self.update_visual_fx(dt);
        if self.outcome != BattleOutcome::Ongoing {
            return;
        }

        self.sim_time_sec += dt;

        // Defense mode prep-time countdown & assault wake-up + wave 2 reinforcement.
        let prev_prep = self.prep_time_remaining;
        if self.prep_time_remaining > 0.0 {
            self.prep_time_remaining = (self.prep_time_remaining - dt).max(0.0);
            if prev_prep > 0.0 && self.prep_time_remaining <= 0.0 {
                self.ai_timer = 0.0;
                self.ai_next_think = [0.0; MAX_PLAYERS];
                if self.mission_mode == MissionMode::Defense
                    && self.defense_assault_started_at.is_none()
                {
                    self.defense_assault_started_at = Some(self.sim_time_sec);
                }
                self.log_event(
                    None,
                    "ALARM: Vorbereitungszeit abgelaufen — Feind greift an!".to_string(),
                );
            }
        }
        if self.mission_mode == MissionMode::Defense && self.prep_time_remaining <= 0.0 {
            self.defense_timer_sec += dt;
            if !self.defense_wave_spawned && self.defense_timer_sec >= 75.0 {
                self.defense_wave_spawned = true;
                self.spawn_defense_wave(map);
            }
        }

        // Countdown pressure warnings in Assault & Defense modes.
        if !self.mission_mode.uses_live_economy() && self.prep_time_remaining <= 0.0 {
            let rem = self.time_remaining_sec();
            if !self.time_warn_120_sent && rem <= 120.0 {
                self.time_warn_120_sent = true;
                self.log_event(None, "ACHTUNG: Nur noch 2 Minuten verbleibend!".to_string());
            } else if !self.time_warn_45_sent && rem <= 45.0 {
                self.time_warn_45_sent = true;
                self.log_event(None, "LETZTE PHASE: Weniger als 45 Sekunden!".to_string());
            }
        }

        // Passive CP income (infinite CP in Sandbox; disabled when uses_live_economy == false).
        if self.sandbox_mode {
            self.cp_deu = self.cp_deu.max(99_999.0);
            self.cp_rus = self.cp_rus.max(99_999.0);
            for p in &mut self.players {
                p.cp = p.cp.max(99_999.0);
                p.cp_income_per_sec = 0.0;
            }
        } else if self.uses_live_economy {
            if self.is_multiplayer {
                let incomes: Vec<(usize, f32)> = self
                    .players
                    .iter()
                    .enumerate()
                    .map(|(idx, p)| (idx, self.cp_income_for_player(p.id) * self.rules.cp_income_mult))
                    .collect();
                for (idx, inc) in incomes {
                    self.players[idx].cp_income_per_sec = inc;
                    self.players[idx].cp += inc * dt;
                }
            } else {
                let s0 = self.side_nations[0];
                let s1 = self.side_nations[1];
                let inc_0 = self.cp_income_for(s0);
                let inc_1 = self.cp_income_for(s1);
                self.cp_deu += inc_0 * dt;
                self.cp_rus += inc_1 * dt;
                if self.players.len() == 2 {
                    self.players[0].cp = self.cp_deu;
                    self.players[0].cp_income_per_sec = inc_0;
                    self.players[1].cp = self.cp_rus;
                    self.players[1].cp_income_per_sec = inc_1;
                }
            }
        } else {
            for p in &mut self.players {
                p.cp_income_per_sec = 0.0;
            }
        }

        self.update_timers_and_morale(dt);
        self.update_weather(dt, map);
        self.update_drones(dt, map);
        self.update_minefields(dt, map);

        self.spotting_timer -= dt;
        if self.spotting_timer <= 0.0 {
            self.spotting_timer += SPOTTING_INTERVAL_SEC;
            self.update_spotting(map, building_grid);
        }

        self.supply_timer -= dt;
        if self.supply_timer <= 0.0 {
            self.supply_timer += SUPPLY_INTERVAL_SEC;
            self.update_logistics(map);
        }

        self.commander_timer -= dt;
        if self.commander_timer <= 0.0 {
            self.commander_timer += COMMANDER_INTERVAL_SEC;
            self.update_taskforces(map);
        }

        let enemy_nation = self.enemy_nation_of(self.player_nation);
        for t in &mut self.ai_next_think {
            *t -= dt;
        }
        if self.is_multiplayer {
            let ai_slots: Vec<(PlayerId, NationId, AiDifficulty, u8)> = self
                .players
                .iter()
                .filter(|p| p.is_ai)
                .map(|p| {
                    let d = self.ai_difficulty_override[(p.id.0 as usize) % MAX_PLAYERS]
                        .unwrap_or(p.ai_difficulty);
                    (p.id, p.nation, d, p.team)
                })
                .collect();
            for (pid, nation, diff, team) in ai_slots {
                let idx = (pid.0 as usize) % MAX_PLAYERS;
                if self.ai_next_think[idx] <= 0.0 {
                    self.ai_next_think[idx] = diff.ai_interval_sec();
                    if self.prep_time_remaining > 0.0 && team != 0 {
                        continue;
                    }
                    self.run_tactical_ai(pid, nation, diff, map, building_grid);
                }
            }
        } else {
            let base_diff = self.effective_ai_difficulty();
            let s0 = self.side_nations[0];
            let s1 = self.side_nations[1];
            if self.ai_enabled_deu && self.ai_next_think[0] <= 0.0 {
                let diff = self.ai_difficulty_override[0].unwrap_or(base_diff);
                self.ai_next_think[0] = diff.ai_interval_sec();
                if !(self.prep_time_remaining > 0.0 && enemy_nation == s0) {
                    self.run_tactical_ai(PlayerId(0), s0, diff, map, building_grid);
                }
            }
            if self.ai_enabled_rus && self.ai_next_think[1] <= 0.0 {
                let diff = self.ai_difficulty_override[1].unwrap_or(base_diff);
                self.ai_next_think[1] = diff.ai_interval_sec();
                if !(self.prep_time_remaining > 0.0 && enemy_nation == s1) {
                    self.run_tactical_ai(PlayerId(1), s1, diff, map, building_grid);
                }
            }
        }

        self.update_movement(dt, map, building_grid);
        self.update_combat(dt, map, building_grid);
        self.update_projectiles(dt, map);
        self.update_zones_and_vp(dt);
        self.sync_players_into_legacy();
    }

    fn spawn_defense_wave(&mut self, map: &MapData) {
        let enemy_nation = self.enemy_nation_of(self.player_nation);
        let tc = map.town_center;
        let bridge_center = map
            .bridges
            .first()
            .map(|b| [0.5 * (b.start[0] + b.end[0]), 0.5 * (b.start[1] + b.end[1])])
            .unwrap_or(tc);
        let anchor = if let Some(hb) = self.homebase_for(enemy_nation) {
            self.safe_spawn_xz(map, hb.center, false)
        } else {
            let axis = find_spawn_axis(map);
            let sign = if self.side_idx(enemy_nation) == 0 {
                -1.0
            } else {
                1.0
            };
            let raw = [
                (map.size_m * 0.5 + axis[0] * sign * map.size_m * 0.36)
                    .clamp(40.0, map.size_m - 40.0),
                (map.size_m * 0.5 + axis[1] * sign * map.size_m * 0.36)
                    .clamp(40.0, map.size_m - 40.0),
            ];
            self.safe_spawn_xz(map, raw, false)
        };
        let yaw = yaw_from_dir(tc[0] - anchor[0], tc[1] - anchor[1]);
        let (mut mbt_n, mut ifv_n, spg_n, aa_n, atgm_n, heli_n) = match self.battle_scale {
            BattleScale::Tiny => (1usize, 1usize, 0usize, 0usize, 0usize, 0usize),
            BattleScale::Small => (2usize, 2usize, 0usize, 0usize, 1usize, 0usize),
            BattleScale::Medium => (3, 2, 1, 1, 1, 0),
            BattleScale::Large => (4, 3, 1, 1, 1, 1),
            BattleScale::Huge => (7, 5, 2, 2, 2, 2),
        };
        if matches!(self.ai_difficulty, AiDifficulty::Easy) {
            mbt_n = mbt_n.saturating_sub(1).max(1);
            ifv_n = ifv_n.saturating_sub(1).max(1);
        }
        let mut wave_ids = self.spawn_battlegroup_ext(
            map,
            enemy_nation,
            anchor,
            yaw,
            mbt_n,
            ifv_n,
            0,
            spg_n,
            aa_n,
            atgm_n,
            0,
            true,
            false,
            false,
            bridge_center,
        );
        if heli_n > 0 {
            let cfg = self.nation_cfg(enemy_nation).clone();
            let h_arch = find_archetype(&cfg, UnitRole::AttackHelicopter);
            let hp_xz = self.helipad_for(map, enemy_nation);
            let pid = self.alloc_platoon_id();
            let uid = self.spawn_unit(
                map,
                pid,
                enemy_nation,
                h_arch,
                format_callsign(enemy_nation, UnitRole::AttackHelicopter, 1),
                hp_xz,
                yaw,
            );
            self.platoons.push(Platoon {
                id: pid,
                nation: enemy_nation,
                owner: self.owner_for_nation(enemy_nation),
                name: "Sturm-Heeresflieger".to_string(),
                role_summary: "1× HUB".to_string(),
                unit_ids: vec![uid],
            });
            wave_ids.push(uid);
        }

        let added_hp: f32 = wave_ids
            .iter()
            .filter_map(|&id| self.find_unit(id).map(|u| u.max_hp))
            .sum();
        if self.side_idx(enemy_nation) == 0 {
            self.initial_hp_deu += added_hp;
        } else {
            self.initial_hp_rus += added_hp;
        }

        let combat_ids: Vec<UnitId> = wave_ids
            .into_iter()
            .filter(|&id| {
                self.find_unit(id)
                    .is_some_and(|u| !u.is_embarked() && !u.archetype.is_indirect)
            })
            .collect();
        self.issue_move_formation(map, &combat_ids, tc, OrderMoveMode::AttackMove);
        self.log_event(
            Some(enemy_nation),
            "WARNUNG: Zweite feindliche Angriffswelle eingetroffen!".to_string(),
        );
    }

    fn update_logistics(&mut self, map: &MapData) {
        let dt_tick = SUPPLY_INTERVAL_SEC;
        let count = self.units.len();

        // Collect active logistics trucks (idx, owner, pos, supply_remaining, mult, is_eng, under_fire).
        let mut trucks: Vec<(usize, PlayerId, [f32; 2], f32, f32, bool, bool)> = Vec::new();
        for i in 0..count {
            let u = &self.units[i];
            if u.alive
                && !u.is_embarked()
                && u.archetype.role.is_logistics()
                && u.supply_remaining > 0.0
            {
                let tech = self.tech_for_player(u.owner, u.nation);
                let mult = tech.supply_mult();
                let is_eng = tech.has_field_engineers();
                let under_fire = u.combat_repair_delay > 0.0;
                trucks.push((
                    i,
                    u.owner,
                    [u.pos[0], u.pos[2]],
                    u.supply_remaining,
                    mult,
                    is_eng,
                    under_fire,
                ));
            }
        }

        for (ti, t_owner, t_xz, mut supply_left, mult, is_eng, truck_under_fire) in trucks {
            let radius = if is_eng { 95.0 } else { 52.0 };
            let hp_step = 3.5 * mult * dt_tick;
            let fuel_step = 35.0 * mult * dt_tick;
            let t_nation = self.units[ti].nation;
            let has_aps_doctrine = self.tech_for_player(t_owner, t_nation).has_aps();
            for ui in 0..count {
                if ui == ti || supply_left <= 0.0 {
                    continue;
                }
                if !self.are_allies(t_owner, self.units[ui].owner) {
                    continue;
                }
                let max_smoke = self.max_smoke_for(&self.units[ui]);
                let u = &mut self.units[ui];
                if !u.alive
                    || u.is_embarked()
                    || u.archetype.role.is_aircraft()
                {
                    continue;
                }
                if dist_xz(t_xz, [u.pos[0], u.pos[2]]) > radius {
                    continue;
                }

                // Repair HP (+3.5 HP/s * tech.supply_mult) only when out of combat (prevents immortal tank+LOG turtling).
                if !truck_under_fire
                    && u.combat_repair_delay <= 0.0
                    && u.hp < u.max_hp
                    && supply_left > 0.0
                {
                    let need = u.max_hp - u.hp;
                    let give = need.min(hp_step).min(supply_left / 0.6);
                    if give > 0.0 {
                        u.hp = (u.hp + give).min(u.max_hp);
                        supply_left = (supply_left - give * 0.6).max(0.0);
                    }
                }
                // Refill fuel.
                if u.fuel < u.archetype.fuel_capacity && supply_left > 0.0 {
                    let need = u.archetype.fuel_capacity - u.fuel;
                    let give = need.min(fuel_step).min(supply_left / 0.05);
                    if give > 0.0 {
                        u.fuel = (u.fuel + give).min(u.archetype.fuel_capacity);
                        supply_left = (supply_left - give * 0.05).max(0.0);
                    }
                }
                // Refill primary ammo.
                if u.ammo < u.archetype.ammo_capacity && supply_left > 0.0 {
                    let unit_cost = if u.archetype.ammo_capacity >= 100 {
                        0.35
                    } else {
                        1.0
                    };
                    let batch = ((u.archetype.ammo_capacity as f32 * 0.12).ceil().max(1.0) * mult)
                        as u16;
                    let need = u.archetype.ammo_capacity - u.ammo;
                    let affordable = (supply_left / unit_cost).floor().max(0.0) as u16;
                    let give = need.min(batch).min(affordable);
                    if give > 0 {
                        u.ammo = u.ammo.saturating_add(give);
                        supply_left = (supply_left - give as f32 * unit_cost).max(0.0);
                    }
                }
                // Refill ATGM / SAM ammo.
                if u.atgm_ammo < u.archetype.secondary_atgm_ammo && supply_left >= 6.0 {
                    u.atgm_ammo = u.atgm_ammo.saturating_add(1);
                    supply_left = (supply_left - 6.0).max(0.0);
                }
                // Refill smoke charges.
                if u.smoke_charges < max_smoke && supply_left >= 4.0 {
                    u.smoke_charges = u.smoke_charges.saturating_add(1);
                    supply_left = (supply_left - 4.0).max(0.0);
                }
                // Restock bridge layer kit (requires 400 supply points).
                if u.archetype.role.is_bridge_layer()
                    && u.bridge_kits == 0
                    && supply_left >= 400.0
                {
                    u.bridge_kits = 1;
                    supply_left = (supply_left - 400.0).max(0.0);
                }
                // Field Engineers refill APS charges (only out of combat) & mine kits!
                if is_eng {
                    if !truck_under_fire
                        && u.combat_repair_delay <= 0.0
                        && has_aps_doctrine
                        && matches!(
                            u.archetype.role,
                            UnitRole::MainBattleTank | UnitRole::InfantryFightingVehicle
                        )
                        && u.aps_charges < 3
                        && supply_left >= 10.0
                    {
                        u.aps_charges = u.aps_charges.saturating_add(1);
                        supply_left = (supply_left - 10.0).max(0.0);
                    }
                    if matches!(
                        u.archetype.role,
                        UnitRole::LineInfantry | UnitRole::Recon | UnitRole::Logistics
                    ) && u.mine_kits < 2
                        && supply_left >= 12.0
                    {
                        u.mine_kits = u.mine_kits.saturating_add(1);
                        supply_left = (supply_left - 12.0).max(0.0);
                    }
                }
            }
            self.units[ti].supply_remaining = supply_left.max(0.0);
        }

        // Helipad auto-rearm & repair for helicopters hovering near homebase helipad.
        for ui in 0..count {
            let is_heli = self.units[ui].alive && self.units[ui].archetype.role.is_helicopter();
            if !is_heli {
                continue;
            }
            let u_owner = self.units[ui].owner;
            let nation = self.units[ui].nation;
            let hp_xz = if self.is_multiplayer {
                self.player_state(u_owner)
                    .map(|p| p.homebase.helipad)
                    .unwrap_or_else(|| self.helipad_for(map, nation))
            } else {
                self.helipad_for(map, nation)
            };
            let d = dist_xz([self.units[ui].pos[0], self.units[ui].pos[2]], hp_xz);
            if d <= 42.0 {
                let mult = self.tech_for_player(u_owner, nation).supply_mult();
                let u = &mut self.units[ui];
                u.hp = (u.hp + 6.0 * mult * dt_tick).min(u.max_hp);
                u.fuel = (u.fuel + 80.0 * mult * dt_tick).min(u.archetype.fuel_capacity);
                if u.ammo < u.archetype.ammo_capacity {
                    let add = ((u.archetype.ammo_capacity as f32 * 0.25).ceil().max(2.0) * mult)
                        as u16;
                    u.ammo = u.ammo.saturating_add(add).min(u.archetype.ammo_capacity);
                }
                if u.atgm_ammo < u.archetype.secondary_atgm_ammo {
                    u.atgm_ammo = u.atgm_ammo.saturating_add(1).min(u.archetype.secondary_atgm_ammo);
                }
                if u.flares < 4 {
                    u.flares = (u.flares + 1).min(4);
                }
            }
        }
    }

    fn update_visual_fx(&mut self, dt: f32) {
        for cloud in &mut self.smoke_clouds {
            cloud.age += dt;
            let grow = (cloud.age / 4.0).clamp(0.0, 1.0);
            let fade = if cloud.age > cloud.duration - 4.0 {
                ((cloud.duration - cloud.age) / 4.0).clamp(0.0, 1.0)
            } else {
                1.0
            };
            let target_r = cloud.max_radius_m * (0.25 + 0.75 * grow) * (0.25 + 0.75 * fade);
            cloud.radius_m = target_r.max(0.1);
        }
        self.smoke_clouds.retain(|c| c.age < c.duration);

        for exp in &mut self.explosions {
            exp.age += dt;
        }
        self.explosions.retain(|e| e.age < e.duration);

        for u in &mut self.units {
            u.recoil = (u.recoil - dt * 3.5).max(0.0);
            u.hit_flash = (u.hit_flash - dt * 2.5).max(0.0);
            if !u.alive {
                u.wreck_smoke_timer = (u.wreck_smoke_timer - dt).max(0.0);
            }
        }
    }

    fn update_weather(&mut self, dt: f32, map: &MapData) {
        if self.weather_blend < 1.0 {
            self.weather_blend = (self.weather_blend + dt / 18.0).min(1.0);
        }
        if !matches!(self.weather_pref, WeatherPreference::Dynamic) {
            return;
        }
        self.weather_timer -= dt;
        if self.weather_timer <= 0.0 {
            self.weather_timer = self.rng.range_f32(120.0, 180.0);
            let roll = self.rng.next_f32();
            let next = if roll < 0.35 {
                WeatherKind::Clear
            } else if roll < 0.62 {
                WeatherKind::LightRain
            } else if roll < 0.84 {
                WeatherKind::DenseFog
            } else {
                WeatherKind::Storm
            };
            if next != self.weather {
                self.prev_weather = self.weather;
                self.weather = next;
                self.weather_blend = 0.0;
                self.log_event(
                    None,
                    format!("WETTERUMSCHWUNG: {}!", next.label_de(map.biome)),
                );
            }
        }
    }

    fn update_drones(&mut self, dt: f32, map: &MapData) {
        self.drone_cooldown_deu = (self.drone_cooldown_deu - dt).max(0.0);
        self.drone_cooldown_rus = (self.drone_cooldown_rus - dt).max(0.0);
        let orbit_r = 85.0f32;
        for d in &mut self.drones {
            d.remaining_sec -= dt;
            d.orbit_angle = (d.orbit_angle + 0.50 * dt) % (2.0 * PI);
            let px = d.center[0] + d.orbit_angle.cos() * orbit_r;
            let pz = d.center[1] + d.orbit_angle.sin() * orbit_r;
            let py = sample_walkable_y(map, px, pz) + 105.0;
            d.yaw = yaw_from_dir(-d.orbit_angle.sin(), d.orbit_angle.cos());
            d.pos = [px, py, pz];
        }

        // Enemy Air-Defense & AA-capable units can engage and shoot down orbiting drones!
        let unit_count = self.units.len();
        let mut shot_down_logs: Vec<(Option<NationId>, String)> = Vec::new();
        for di in 0..self.drones.len() {
            if self.drones[di].remaining_sec <= 0.0 || self.drones[di].hp <= 0.0 {
                continue;
            }
            let d_owner = self.drones[di].owner;
            let d_nation = self.drones[di].nation;
            let d_pos = self.drones[di].pos;
            for ui in 0..unit_count {
                if self.drones[di].hp <= 0.0 {
                    break;
                }
                let (alive, embarked, u_owner, u_nation, can_aa, is_dedicated_aa, ammo, fire_rule, u_pos, u_turret, u_turret_rate, u_reload_base, u_reload, morale_st, u_id) = {
                    let u = &self.units[ui];
                    (
                        u.alive,
                        u.is_embarked(),
                        u.owner,
                        u.nation,
                        u.archetype.can_target_air,
                        u.archetype.role == UnitRole::AirDefense,
                        u.ammo,
                        u.fire_rule,
                        u.pos,
                        u.turret_yaw,
                        u.archetype.turret_rate_deg_s.to_radians(),
                        u.archetype.reload_sec,
                        u.reload_timer,
                        u.morale_state(),
                        u.id,
                    )
                };
                if !alive
                    || embarked
                    || !self.are_enemies(u_owner, d_owner)
                    || !can_aa
                    || ammo == 0
                    || fire_rule == FireRule::HoldFire
                {
                    continue;
                }
                let aa_mult = self.tech_for_player(u_owner, u_nation).aa_mult();
                let has_aa_net = self.tech_for_player(u_owner, u_nation).has_aa_net();
                let max_r = if self.units[ui].archetype.role.is_interceptor() {
                    2600.0
                } else if is_dedicated_aa {
                    (self.units[ui].archetype.weapon_range_m * 0.85 * aa_mult).min(2200.0)
                } else {
                    900.0
                };
                let horiz = dist_xz([u_pos[0], u_pos[2]], [d_pos[0], d_pos[2]]);
                if horiz > max_r {
                    continue;
                }
                // Don't distract turret if actively engaging a higher-priority enemy aircraft/unit unless idle.
                if !is_dedicated_aa && self.units[ui].current_target.is_some() {
                    continue;
                }
                let aim_yaw = yaw_from_dir(d_pos[0] - u_pos[0], d_pos[2] - u_pos[2]);
                let new_turret = slew_angle(u_turret, aim_yaw, u_turret_rate * dt);
                self.units[ui].turret_yaw = new_turret;
                if u_reload > 0.0 || angle_diff(new_turret, aim_yaw).abs() > 0.25 {
                    continue;
                }
                let reload_mult = morale_reload_mult(morale_st) * self.tech_for_player(u_owner, u_nation).reload_mult();
                {
                    let u = &mut self.units[ui];
                    u.reload_timer = u_reload_base * reload_mult;
                    u.ammo = u.ammo.saturating_sub(1);
                    u.recoil = 0.7;
                    u.firing_reveal_timer = 3.0;
                }
                let muzzle = [
                    u_pos[0] + new_turret.sin() * 2.8,
                    u_pos[1] + 2.15,
                    u_pos[2] + new_turret.cos() * 2.8,
                ];
                let dx = d_pos[0] - muzzle[0];
                let dy = d_pos[1] - muzzle[1];
                let dz = d_pos[2] - muzzle[2];
                let tot = (dx * dx + dy * dy + dz * dz).sqrt().max(1.0);
                let spd = 860.0f32;
                let pid = self.alloc_proj_id();
                self.projectiles.push(Projectile {
                    id: pid,
                    pos: muzzle,
                    prev_pos: muzzle,
                    vel: [dx / tot * spd, dy / tot * spd, dz / tot * spd],
                    gravity: 0.0,
                    target_pos: d_pos,
                    shooter_id: u_id,
                    nation: u_nation,
                    owner: self.units[ui].owner,
                    target_unit: None,
                    kind: ProjectileKind::AaTracer,
                    pen_mm: 20.0,
                    damage_ap: 0.0,
                    damage_he: 0.0,
                    he_radius_m: 0.0,
                    suppression: 0.0,
                    age: 0.0,
                    max_age: (tot / spd).clamp(0.08, 1.4),
                });
                self.explosions.push(ExplosionEvent {
                    pos: muzzle,
                    radius_m: 1.2,
                    age: 0.0,
                    duration: 0.18,
                    kind: ExplosionKind::MuzzleFlash,
                });
                let hit_chance = if is_dedicated_aa {
                    if has_aa_net { 0.90 } else { 0.78 }
                } else {
                    0.45
                };
                if self.rng.chance(hit_chance) {
                    let dmg = if is_dedicated_aa { 7.5 } else { 4.0 };
                    self.drones[di].hp = (self.drones[di].hp - dmg).max(0.0);
                    self.explosions.push(ExplosionEvent {
                        pos: d_pos,
                        radius_m: 2.6,
                        age: 0.0,
                        duration: 0.32,
                        kind: ExplosionKind::ArmorRicochet,
                    });
                    if self.drones[di].hp <= 0.0 {
                        self.explosions.push(ExplosionEvent {
                            pos: d_pos,
                            radius_m: 9.0,
                            age: 0.0,
                            duration: 1.1,
                            kind: ExplosionKind::UnitDestroyed,
                        });
                        shot_down_logs.push((
                            Some(u_nation),
                            format!(
                                "{} Aufklärungsdrohne von Flak abgeschossen!",
                                nation_code(d_nation)
                            ),
                        ));
                    }
                }
            }
        }
        for (nat, msg) in shot_down_logs {
            self.log_event(nat, msg);
        }
        self.drones.retain(|d| d.remaining_sec > 0.0 && d.hp > 0.0);
    }

    pub(crate) fn push_telemetry(&mut self, msg: String) {
        let s = self.sim_time_sec.max(0.0).round() as u32;
        if self.telemetry_events.len() >= 512 {
            self.telemetry_events.drain(0..64);
        }
        self.telemetry_events
            .push(format!("[t={:02}:{:02}] {msg}", s / 60, s % 60));
    }

    fn update_minefields(&mut self, dt: f32, map: &MapData) {
        if self.minefields.is_empty() {
            return;
        }
        let mut detonations: Vec<(usize, usize, [f32; 3], NationId)> = Vec::new();
        let mut logs: Vec<(Option<NationId>, String)> = Vec::new();
        let mut kills: Vec<(usize, NationId, String)> = Vec::new();

        for mi in 0..self.minefields.len() {
            let m_center = self.minefields[mi].center;
            let m_rad = self.minefields[mi].radius_m;
            let m_nation = self.minefields[mi].nation;
            let mut m_charges = self.minefields[mi].charges;
            let mut m_spotted = self.minefields[mi].spotted_by_enemy;

            let m_owner = self.minefields[mi].owner;
            let mut m_spotted_mask = self.minefields[mi].spotted_mask;

            // Spotting by enemy infantry/recon (110m) or recon drones (160m).
            for drone in &self.drones {
                if self.are_enemies(drone.owner, m_owner) && dist_xz(drone.center, m_center) <= 160.0 {
                    let bt = 1u8 << (self.player_team(drone.owner) & 7);
                    if (m_spotted_mask & bt) == 0 {
                        m_spotted_mask |= bt;
                        m_spotted = true;
                        logs.push((
                            Some(self.enemy_nation_of(m_nation)),
                            "Feindliches Minenfeld aufgeklärt!".to_string(),
                        ));
                    }
                }
            }
            for u in &self.units {
                if u.alive
                    && self.are_enemies(u.owner, m_owner)
                    && !u.is_embarked()
                    && matches!(u.archetype.role, UnitRole::LineInfantry | UnitRole::Recon)
                    && dist_xz([u.pos[0], u.pos[2]], m_center) <= 110.0
                {
                    let bt = 1u8 << (self.player_team(u.owner) & 7);
                    if (m_spotted_mask & bt) == 0 {
                        m_spotted_mask |= bt;
                        m_spotted = true;
                        logs.push((
                            Some(self.enemy_nation_of(m_nation)),
                            "Feindliches Minenfeld aufgeklärt!".to_string(),
                        ));
                    }
                }
            }

            // Disarming by enemy infantry (35m, slow) or Field Engineer logistics (48m, fast).
            if m_charges > 0 && m_spotted {
                let mut disarm_rate = 0.0f32;
                for u in &self.units {
                    if !u.alive || !self.are_enemies(u.owner, m_owner) || u.is_embarked() {
                        continue;
                    }
                    let d = dist_xz([u.pos[0], u.pos[2]], m_center);
                    if u.archetype.role.is_logistics()
                        && self.tech_for_player(u.owner, u.nation).has_field_engineers()
                        && d <= 48.0
                    {
                        disarm_rate += dt / 2.2;
                    } else if u.archetype.role.is_infantry() && d <= 35.0 {
                        disarm_rate += dt / 4.5;
                    }
                }
                if disarm_rate > 0.0 && self.rng.chance(disarm_rate.clamp(0.0, 0.9)) {
                    m_charges = m_charges.saturating_sub(1);
                }
            }

            // Triggering mines by moving enemy ground vehicles.
            if m_charges > 0 {
                for ui in 0..self.units.len() {
                    if m_charges == 0 {
                        break;
                    }
                    let u = &self.units[ui];
                    if !u.alive
                        || !self.are_enemies(u.owner, m_owner)
                        || u.is_embarked()
                        || u.archetype.role.is_infantry()
                        || u.archetype.role.is_air()
                        || u.mine_slow_timer > 3.6
                    {
                        continue;
                    }
                    let spd = (u.vel[0] * u.vel[0] + u.vel[2] * u.vel[2]).sqrt();
                    if spd < 0.5 {
                        continue;
                    }
                    if dist_xz([u.pos[0], u.pos[2]], m_center) <= m_rad {
                        m_charges -= 1;
                        m_spotted = true;
                        m_spotted_mask |= 1u8 << (self.player_team(u.owner) & 7);
                        detonations.push((mi, ui, u.pos, m_nation));
                    }
                }
            }

            self.minefields[mi].charges = m_charges;
            self.minefields[mi].spotted_by_enemy = m_spotted;
            self.minefields[mi].spotted_mask = m_spotted_mask;
        }

        for (_mi, ui, pos, m_nation) in detonations {
            let (dead_nation, dead_cs) = {
                let u = &mut self.units[ui];
                u.hp = (u.hp - 48.0).max(0.0);
                u.morale = (u.morale - 55.0).max(0.0);
                u.hit_flash = 0.45;
                u.combat_repair_delay = 8.0;
                u.mine_slow_timer = 5.0;
                (u.nation, u.callsign.clone())
            };
            self.explosions.push(ExplosionEvent {
                pos: [pos[0], pos[1] + 1.0, pos[2]],
                radius_m: 10.5,
                age: 0.0,
                duration: 1.5,
                kind: ExplosionKind::HeBlast,
            });
            logs.push((
                Some(m_nation),
                format!("FEIND AUF PANZERMINE GEFAHREN ({dead_cs})!"),
            ));
            if self.units[ui].hp <= 0.0 {
                kills.push((ui, dead_nation, dead_cs));
            }
        }

        for (ui, dead_nation, dead_cs) in kills {
            if !self.units[ui].alive {
                continue;
            }
            let dead_pos = self.units[ui].pos;
            let dead_cost = self.units[ui].archetype.cost_cp;
            let dead_role = self.units[ui].archetype.role.short_tag_de();
            self.units[ui].alive = false;
            self.units[ui].hp = 0.0;
            self.units[ui].vel = [0.0; 3];
            self.units[ui].order = UnitOrder::Idle;
            self.units[ui].waypoints.clear();
            self.units[ui].wreck_smoke_timer = 90.0;
            if self.side_idx(dead_nation) == 0 {
                self.stats.losses_deu += 1;
                self.stats.kills_rus += 1;
                self.cp_rus += (dead_cost as f32 * 0.08).clamp(8.0, 28.0);
            } else {
                self.stats.losses_rus += 1;
                self.stats.kills_deu += 1;
                self.cp_deu += (dead_cost as f32 * 0.08).clamp(8.0, 28.0);
            }
            self.explosions.push(ExplosionEvent {
                pos: [dead_pos[0], dead_pos[1] + 1.5, dead_pos[2]],
                radius_m: 11.5,
                age: 0.0,
                duration: 2.2,
                kind: ExplosionKind::UnitDestroyed,
            });
            logs.push((Some(self.enemy_nation_of(dead_nation)), format!("Mine zerstört {dead_cs}!")));
            self.push_telemetry(format!(
                "KILL Mine -> {dead_cs}[{dead_role}] ({})",
                dead_nation.short_code()
            ));
        }

        for (nat, txt) in logs {
            self.log_event(nat, txt);
        }
        self.minefields.retain(|m| m.charges > 0);
        let _ = map;
    }

    pub fn damage_building(&mut self, bi: usize, dmg: f32, map: &MapData) {
        if bi >= self.building_hp.len() || dmg <= 0.0 {
            return;
        }
        let max_hp = self.building_max_hp[bi];
        if max_hp <= 0.0 {
            return;
        }
        let prev = self.building_hp[bi];
        if prev <= 0.0 {
            return;
        }
        let now = (prev - dmg).max(0.0);
        self.building_hp[bi] = now;
        let crossed_damaged = prev > max_hp * 0.55 && now <= max_hp * 0.55;
        let collapsed = prev > 0.0 && now <= 0.0;
        if crossed_damaged || collapsed {
            self.building_damage_version = self.building_damage_version.wrapping_add(1);
        }
        if collapsed {
            let b = &map.buildings[bi];
            let bpos = b.pos;
            let dust_r = (b.size[0].max(b.size[2]) * 1.4).clamp(14.0, 26.0);
            self.smoke_clouds.push(SmokeCloud {
                pos: [bpos[0], bpos[1] + 3.0, bpos[2]],
                radius_m: 5.0,
                max_radius_m: dust_r.min(22.0),
                age: 0.0,
                duration: 22.0,
            });
            self.explosions.push(ExplosionEvent {
                pos: [bpos[0], bpos[1] + 4.0, bpos[2]],
                radius_m: 14.0,
                age: 0.0,
                duration: 1.8,
                kind: ExplosionKind::HeBlast,
            });
            // Eject any garrisoned squads with injury & heavy suppression!
            let mut ejected = Vec::new();
            for ui in 0..self.units.len() {
                if self.units[ui].alive && self.units[ui].garrisoned_building == Some(bi) {
                    ejected.push(ui);
                }
            }
            for ui in ejected {
                self.exit_garrison(map, ui);
                let u = &mut self.units[ui];
                u.hp = (u.hp - u.max_hp * 0.35).max(5.0);
                u.morale = 28.0;
                u.hit_flash = 0.5;
                u.combat_repair_delay = 8.0;
                u.order = UnitOrder::Idle;
                u.waypoints.clear();
            }
            self.log_event(None, "Gebäude durch Beschuss eingestürzt!".to_string());
        }
    }

    fn update_timers_and_morale(&mut self, dt: f32) {
        for p in &mut self.counter_battery_pings {
            p.timer = (p.timer - dt).max(0.0);
        }
        self.counter_battery_pings.retain(|p| p.timer > 0.0);

        for u in &mut self.units {
            if !u.alive {
                continue;
            }
            u.reload_timer = (u.reload_timer - dt).max(0.0);
            u.atgm_reload_timer = (u.atgm_reload_timer - dt).max(0.0);
            u.aim_timer = (u.aim_timer - dt).max(0.0);
            u.firing_reveal_timer = (u.firing_reveal_timer - dt).max(0.0);
            u.aps_cooldown = (u.aps_cooldown - dt).max(0.0);
            u.auto_smoke_cooldown = (u.auto_smoke_cooldown - dt).max(0.0);
            u.mine_slow_timer = (u.mine_slow_timer - dt).max(0.0);
            u.repath_cooldown = (u.repath_cooldown - dt).max(0.0);
            u.combat_repair_delay = (u.combat_repair_delay - dt).max(0.0);

            let prev_p = u.spotted_by_player;
            let prev_e = u.spotted_by_enemy;
            u.spotted_by_player = (u.spotted_by_player - dt).max(0.0);
            u.spotted_by_enemy = (u.spotted_by_enemy - dt).max(0.0);
            for st in &mut u.spotted_timers {
                *st = (*st - dt).max(0.0);
            }

            if u.nation != self.player_nation && prev_p > 0.0 && u.spotted_by_player <= 0.0 {
                u.last_known_pos = Some(u.pos);
                u.last_known_timer = 20.0;
            } else if u.nation == self.player_nation && prev_e > 0.0 && u.spotted_by_enemy <= 0.0 {
                u.last_known_pos = Some(u.pos);
                u.last_known_timer = 20.0;
            }

            if u.last_known_timer > 0.0 {
                u.last_known_timer = (u.last_known_timer - dt).max(0.0);
                if u.last_known_timer <= 0.0 {
                    u.last_known_pos = None;
                }
            }

            // Morale recovery (faster when unpinned and not taking hits; doubled inside buildings).
            let under_fire = u.hit_flash > 0.0;
            let mut rec = match u.morale_state() {
                MoraleState::Steady => {
                    if under_fire {
                        0.0
                    } else {
                        3.5
                    }
                }
                MoraleState::Shaken => {
                    if under_fire {
                        -0.6
                    } else {
                        2.1
                    }
                }
                MoraleState::Pinned => {
                    if under_fire {
                        -1.0
                    } else {
                        1.4
                    }
                }
                MoraleState::Panicked => {
                    if under_fire {
                        -1.2
                    } else {
                        1.0
                    }
                }
            };
            if u.garrisoned_building.is_some() && rec > 0.0 {
                rec *= 1.8;
            }
            u.morale = (u.morale + rec * dt).clamp(0.0, 100.0);
        }
    }

    fn update_spotting(&mut self, map: &MapData, building_grid: &BuildingGrid) {
        let count = self.units.len();
        let mut spotted_masks = vec![0u8; count];
        let local_team = self.player_team(self.local_player_id);
        let weather_vis = self.weather_visibility_mult();

        // Precompute concealed_level for HUD badges & asymmetric detection.
        for ti in 0..count {
            if !self.units[ti].alive || self.units[ti].is_embarked() {
                self.units[ti].concealed_level = 0;
                continue;
            }
            let t = &self.units[ti];
            if t.archetype.role.is_air() || t.firing_reveal_timer > 0.0 {
                self.units[ti].concealed_level = 0;
                continue;
            }
            let cover = map.cover_score(t.pos[0], t.pos[2]);
            let camo_net = self.tech_for_player(t.owner, t.nation).has_ambush_camo()
                && t.stationary_sec >= 4.0;
            let in_bldg = t.garrisoned_building.is_some();
            self.units[ti].concealed_level = if in_bldg
                || camo_net
                || (cover > 0.35 && t.stationary_sec >= 1.5 && t.archetype.stealth >= 0.45)
            {
                2
            } else if cover > 0.18 || (t.archetype.stealth >= 0.60 && t.stationary_sec >= 1.0) {
                1
            } else {
                0
            };
        }

        // 1. Recon drones spot within a balanced 380m tactical sector, respecting forest cover, buildings, weather & smoke!
        for drone in &self.drones {
            let d_eye = drone.pos;
            let d_team = self.player_team(drone.owner);
            for ti in 0..count {
                let t = &self.units[ti];
                if !t.alive || t.is_embarked() || !self.are_enemies(drone.owner, t.owner) {
                    continue;
                }
                let d_xz = dist_xz([d_eye[0], d_eye[2]], [t.pos[0], t.pos[2]]);
                if d_xz > 380.0 {
                    continue;
                }
                let t_eye = unit_eye_pos(t, d_eye, map);
                if self.is_blocked_by_smoke(d_eye, t_eye) {
                    continue;
                }
                let base_sig = (1.0 - t.archetype.stealth).powf(1.35).clamp(0.14, 1.0);
                let terrain_cover = if t.archetype.role.is_air() {
                    0.0
                } else {
                    map.cover_score(t.pos[0], t.pos[2])
                };
                let cover_mult = (1.0 - terrain_cover * 0.55).clamp(0.42, 1.0);
                let garrison_mult = if t.garrisoned_building.is_some() { 0.45 } else { 1.0 };
                let eff_range = (380.0
                    * weather_vis
                    * cover_mult
                    * garrison_mult
                    * (base_sig * 1.25).clamp(0.35, 1.0))
                    .max(110.0);
                if d_xz <= eff_range {
                    spotted_masks[ti] |= 1u8 << (d_team & 7);
                }
            }
        }

        // 2. Asymmetric Signature × Optics spotting between units (multi-team bitmask).
        for ti in 0..count {
            let t = &self.units[ti];
            if !t.alive || t.is_embarked() {
                continue;
            }
            let target_speed = (t.vel[0] * t.vel[0] + t.vel[2] * t.vel[2]).sqrt();
            let is_air = t.archetype.role.is_air();
            let base_sig = if is_air {
                0.92
            } else {
                (1.0 - t.archetype.stealth).powf(1.35).clamp(0.14, 1.0)
            };
            let terrain_cover = if is_air {
                0.0
            } else {
                map.cover_score(t.pos[0], t.pos[2])
            };
            let garrison_mult = if let Some(bi) = t.garrisoned_building {
                if self.building_hp.get(bi).copied().unwrap_or(1.0) <= 0.0 {
                    0.42
                } else {
                    0.24
                }
            } else {
                1.0
            };
            let motion_mult = if is_air {
                1.0
            } else if target_speed > 0.8 {
                1.48
            } else if t.stationary_sec >= 2.0 {
                0.72
            } else {
                1.0
            };
            let camo_net_mult = if !is_air
                && self.tech_for_player(t.owner, t.nation).has_ambush_camo()
                && t.stationary_sec >= 4.0
            {
                0.55
            } else {
                1.0
            };
            let fire_sig_add = if t.firing_reveal_timer > 0.0 {
                match t.archetype.role {
                    UnitRole::MainBattleTank | UnitRole::SelfPropelledArtillery => 0.92,
                    UnitRole::LineInfantry => 0.42,
                    _ => 0.72,
                }
            } else {
                0.0
            };

            for oi in 0..count {
                if oi == ti {
                    continue;
                }
                let o = &self.units[oi];
                if !o.alive || o.is_embarked() || !self.are_enemies(o.owner, t.owner) {
                    continue;
                }
                let o_team = self.player_team(o.owner);
                let o_bit = 1u8 << (o_team & 7);
                if (spotted_masks[ti] & o_bit) != 0 {
                    continue;
                }

                let d = dist_xz_3d(o.pos, t.pos);
                let o_tech = self.tech_for_player(o.owner, o.nation);
                let tech_optics = o_tech.optics_mult();
                let recon_bonus = if o.archetype.role == UnitRole::Recon {
                    1.45
                } else {
                    1.0
                };
                let thermal_range = if o.archetype.has_thermal { 1.12 } else { 1.0 };
                let cover_penalty = if o.archetype.has_thermal {
                    1.0 - terrain_cover * 0.44
                } else {
                    1.0 - terrain_cover * 0.58
                };
                // Thermal optics mitigate 35% of weather visibility loss.
                let o_weather = if o.archetype.has_thermal {
                    weather_vis + (1.0 - weather_vis) * 0.35
                } else {
                    weather_vis
                };
                let sig = ((base_sig * cover_penalty * garrison_mult * motion_mult * camo_net_mult)
                    + fire_sig_add)
                    .clamp(0.08, 1.35);
                let aa_share_bonus = if is_air && o_tech.has_aa_net() {
                    1.20
                } else {
                    1.0
                };
                let recon_jet_bonus = if o.archetype.role.is_aircraft()
                    && o.airstrike_stage == 0
                    && o.jet_mission == JetMission::ReconSweep
                {
                    1.60
                } else {
                    1.0
                };
                let max_detect = (o.archetype.optics_range_m
                    * recon_bonus
                    * recon_jet_bonus
                    * thermal_range
                    * tech_optics
                    * o_weather
                    * aa_share_bonus
                    * sig)
                    .max(75.0);
                if d > max_detect {
                    continue;
                }

                let o_eye = unit_eye_pos(o, t.pos, map);
                let t_eye = unit_eye_pos(t, o.pos, map);
                if self.is_blocked_by_smoke(o_eye, t_eye) {
                    continue;
                }

                match check_los_damaged(map, building_grid, &self.building_hp, o_eye, t_eye) {
                    LosResult::Blocked => continue,
                    LosResult::Obscured(vis) => {
                        let base_vis = if o.archetype.has_thermal {
                            (vis * 1.25).min(1.0)
                        } else {
                            vis
                        };
                        let eff_vis = if t.firing_reveal_timer > 0.0 {
                            let floor_vis = if o.archetype.has_thermal { 0.72 } else { 0.48 };
                            base_vis.max(floor_vis)
                        } else {
                            base_vis.max(0.22)
                        };
                        if d > max_detect * eff_vis {
                            continue;
                        }
                    }
                    LosResult::Clear => {}
                }

                spotted_masks[ti] |= o_bit;
            }
        }

        let local_bit = 1u8 << (local_team & 7);
        for i in 0..count {
            let new_bits = spotted_masks[i];
            let u_team = self.player_team(self.units[i].owner);
            let u_is_ally = u_team == local_team;
            let is_firing = self.units[i].firing_reveal_timer > 0.0;
            if self.is_multiplayer {
                let dur = if is_firing { 2.6 } else { 1.4 };
                for tm in 0..MAX_PLAYERS {
                    let bit = 1u8 << (tm & 7);
                    if (new_bits & bit) != 0 {
                        self.units[i].spotted_timers[tm] =
                            self.units[i].spotted_timers[tm].max(dur);
                        self.units[i].spotted_mask |= bit;
                    } else if self.units[i].spotted_timers[tm] > 0.0 {
                        self.units[i].spotted_mask |= bit;
                    } else {
                        if tm == local_team as usize
                            && !u_is_ally
                            && (self.units[i].spotted_mask & bit) != 0
                        {
                            self.units[i].last_known_pos = Some(self.units[i].pos);
                            self.units[i].last_known_timer = 18.0;
                        }
                        self.units[i].spotted_mask &= !bit;
                    }
                }
                if (new_bits & local_bit) != 0 {
                    self.units[i].spotted_by_player =
                        self.units[i].spotted_by_player.max(dur);
                    if !u_is_ally {
                        self.units[i].last_known_pos = None;
                        self.units[i].last_known_timer = 0.0;
                    }
                }
                let enemy_bits = new_bits & !(1u8 << (u_team & 7));
                if enemy_bits != 0 && u_is_ally {
                    self.units[i].spotted_by_enemy =
                        self.units[i].spotted_by_enemy.max(dur);
                    self.units[i].last_known_pos = None;
                    self.units[i].last_known_timer = 0.0;
                }
            } else {
                let dur = if is_firing { 2.2 } else { 1.25 };
                if new_bits != 0 {
                    self.units[i].spotted_mask |= new_bits;
                }
                if (new_bits & local_bit) != 0 {
                    self.units[i].spotted_by_player =
                        self.units[i].spotted_by_player.max(dur);
                    if !u_is_ally {
                        self.units[i].last_known_pos = None;
                        self.units[i].last_known_timer = 0.0;
                    }
                }
                let enemy_bits = new_bits & !(1u8 << (u_team & 7));
                if enemy_bits != 0 {
                    self.units[i].spotted_by_enemy =
                        self.units[i].spotted_by_enemy.max(dur);
                    if u_is_ally {
                        self.units[i].last_known_pos = None;
                        self.units[i].last_known_timer = 0.0;
                    }
                }
                // Decay stale bits when legacy timers expire in 2-player mode.
                if self.units[i].spotted_by_player <= 0.0 && (new_bits & local_bit) == 0 {
                    self.units[i].spotted_mask &= !local_bit;
                }
                if self.units[i].spotted_by_enemy <= 0.0 && enemy_bits == 0 {
                    let opp_bit = 1u8 << ((1 - local_team) & 7);
                    self.units[i].spotted_mask &= !opp_bit;
                }
            }
        }
    }

    fn is_blocked_by_smoke(&self, from: [f32; 3], to: [f32; 3]) -> bool {
        self.smoke_clouds
            .iter()
            .any(|cloud| segment_hits_smoke(from, to, cloud))
    }

    // -----------------------------------------------------------------------
    // Tactical AI (symmetrical per nation)
    // -----------------------------------------------------------------------

    // -----------------------------------------------------------------------
    // Intelligent Kampfgruppen-Kommandeur (Combined-Arms Taskforce AI)
    // -----------------------------------------------------------------------

    pub(crate) fn find_nearby_cover_spot(
        &self,
        map: &MapData,
        anchor: [f32; 2],
        radius: f32,
        is_inf: bool,
    ) -> [f32; 2] {
        let mut best_pt = anchor;
        let mut best_score = f32::NEG_INFINITY;
        for k in 0..12 {
            let ang = (k as f32 / 12.0) * 2.0 * PI;
            let r = if k < 4 { radius * 0.45 } else { radius };
            let cand = [
                (anchor[0] + ang.cos() * r).clamp(24.0, map.size_m - 24.0),
                (anchor[1] + ang.sin() * r).clamp(24.0, map.size_m - 24.0),
            ];
            if !self.nav.is_passable_xz(cand[0], cand[1], is_inf) {
                continue;
            }
            let sidx = map.surface_index(cand[0], cand[1]);
            let forest_bonus = if map.terrain_kind[sidx] == TerrainKind::ForestFloor {
                100.0 + map.forest_density[sidx] as f32 * 0.25
            } else {
                0.0
            };
            let elev_bonus = map.sample_height(cand[0], cand[1]) * 0.8;
            let score = forest_bonus + elev_bonus - dist_xz(cand, anchor) * 0.2;
            if score > best_score {
                best_score = score;
                best_pt = cand;
            }
        }
        best_pt
    }

    fn update_taskforces(&mut self, map: &MapData) {
        if self.taskforces.is_empty() {
            return;
        }
        let player_nation = self.player_nation;

        // Prune dead units from taskforces first.
        for tf in &mut self.taskforces {
            tf.unit_ids.retain(|&id| {
                self.units
                    .iter()
                    .any(|u| u.id == id && u.alive && !u.archetype.role.is_strike_aircraft())
            });
        }
        self.taskforces.retain(|tf| !tf.unit_ids.is_empty());

        let tf_snapshots: Vec<(TaskforceId, NationId, PlayerId, CommanderStance, [f32; 2], Vec<UnitId>)> =
            self.taskforces
                .iter()
                .map(|tf| (tf.id, tf.nation, tf.owner, tf.stance, tf.objective_xz, tf.unit_ids.clone()))
                .collect();

        for (tf_id, nation, tf_owner, stance, obj, unit_ids) in tf_snapshots {
            let tf_team = self.player_team(tf_owner);
            let known_enemy_units: Vec<([f32; 2], UnitRole)> = self
                .units
                .iter()
                .filter(|u| {
                    u.alive
                        && self.are_enemies(tf_owner, u.owner)
                        && !u.is_embarked()
                        && if self.is_multiplayer {
                            u.is_spotted_for_team(tf_team, self.player_team(u.owner))
                        } else {
                            u.is_spotted_for(nation, player_nation)
                        }
                })
                .map(|u| ([u.pos[0], u.pos[2]], u.archetype.role))
                .collect();
            let known_enemies: Vec<[f32; 2]> = known_enemy_units.iter().map(|e| e.0).collect();
            let enemy_aa: Vec<[f32; 2]> = known_enemy_units
                .iter()
                .filter(|e| e.1 == UnitRole::AirDefense)
                .map(|e| e.0)
                .collect();
            let enemy_armor: Vec<[f32; 2]> = known_enemy_units
                .iter()
                .filter(|e| {
                    matches!(
                        e.1,
                        UnitRole::MainBattleTank | UnitRole::InfantryFightingVehicle
                    )
                })
                .map(|e| e.0)
                .collect();
            let near_enemies: Vec<[f32; 2]> = known_enemies
                .iter()
                .copied()
                .filter(|&e| dist_xz(e, obj) <= 700.0)
                .collect();

            // Compute centroid of active combat units & find KG logistics anchor.
            let mut cx = 0.0f32;
            let mut cz = 0.0f32;
            let mut cn = 0usize;
            let mut kg_log_pos: Option<[f32; 2]> = None;
            for &uid in &unit_ids {
                if let Some(u) = self.find_unit(uid) {
                    if u.alive && !u.is_embarked() {
                        if u.archetype.role.is_logistics() {
                            if u.supply_remaining > 0.0 && kg_log_pos.is_none() {
                                kg_log_pos = Some([u.pos[0], u.pos[2]]);
                            }
                        } else if !u.archetype.role.is_air() && !u.archetype.is_indirect {
                            cx += u.pos[0];
                            cz += u.pos[2];
                            cn += 1;
                        }
                    }
                }
            }
            let group_center = if cn > 0 {
                [cx / cn as f32, cz / cn as f32]
            } else {
                obj
            };

            // Threat axis points from objective toward nearest spotted enemy (<1500m) or enemy homebase.
            let enemy_base = self
                .homebase_for(self.enemy_nation_of(nation))
                .map(|h| h.center)
                .unwrap_or_else(|| {
                    let own = self
                        .homebase_for(nation)
                        .map(|h| h.center)
                        .unwrap_or([0.0, map.size_m * 0.5]);
                    [map.size_m - own[0], map.size_m - own[1]]
                });
            let threat_ref = if !known_enemies.is_empty() {
                let ne = nearest_point(obj, &known_enemies);
                if dist_xz(obj, ne) < 1500.0 {
                    ne
                } else {
                    enemy_base
                }
            } else {
                enemy_base
            };
            let threat_dir = {
                let dx = threat_ref[0] - obj[0];
                let dz = threat_ref[1] - obj[1];
                let l = (dx * dx + dz * dz).sqrt();
                if l > 1.0 { [dx / l, dz / l] } else { [1.0, 0.0] }
            };
            let right = [-threat_dir[1], threat_dir[0]];
            let flank_side = if tf_id.0 % 2 == 0 { 1.0f32 } else { -1.0f32 };

            // Collect free-seat IFVs inside this KG for long-distance infantry mounting.
            let kg_transports: Vec<(UnitId, [f32; 2])> = unit_ids
                .iter()
                .filter_map(|&id| {
                    let u = self.find_unit(id)?;
                    if u.alive
                        && !u.is_embarked()
                        && (u.archetype.can_transport_squads as usize) > u.passengers.len()
                    {
                        Some((id, [u.pos[0], u.pos[2]]))
                    } else {
                        None
                    }
                })
                .collect();

            let mut retreating_cnt = 0usize;
            let mut contact = !near_enemies.is_empty();
            let mut armor_slot = 0usize;
            let mut recon_slot = 0usize;
            let mut newly_dismounted: Vec<UnitId> = Vec::new();
            let mut assault_smoke_fired = false;

            for (slot_i, &uid) in unit_ids.iter().enumerate() {
                let Some(ui) = self.find_unit_idx(uid) else {
                    continue;
                };
                if !self.units[ui].alive
                    || self.units[ui].is_embarked()
                    || self.units[ui].player_override
                {
                    continue;
                }
                let role = self.units[ui].archetype.role;
                let pos_xz = [self.units[ui].pos[0], self.units[ui].pos[2]];
                let hp_frac = self.units[ui].hp_frac();
                let smoke_charges = self.units[ui].smoke_charges;
                let order = self.units[ui].order;
                let passengers_copy = self.units[ui].passengers.clone();
                let has_passengers = !passengers_copy.is_empty();
                let is_garrisoned = self.units[ui].garrisoned_building.is_some();
                let max_r = self.units[ui].archetype.weapon_range_m;
                let min_r = self.units[ui].archetype.min_range_m;
                let is_indirect = self.units[ui].archetype.is_indirect;
                let mine_kits = self.units[ui].mine_kits;
                let spotted_by_enemy = self.units[ui].spotted_by_enemy > 0.0;

                if !known_enemies.is_empty()
                    && dist_xz(pos_xz, nearest_point(pos_xz, &known_enemies)) <= max_r
                {
                    contact = true;
                }

                // 1. Universal survivability: smoke & reverse toward KG logistics when critically damaged.
                if !role.is_infantry()
                    && !role.is_air()
                    && hp_frac < 0.42
                    && !known_enemies.is_empty()
                {
                    let ne = nearest_point(pos_xz, &known_enemies);
                    if dist_xz(pos_xz, ne) < 1300.0 {
                        retreating_cnt += 1;
                        if smoke_charges > 0 {
                            self.issue_pop_smoke(&[uid]);
                        }
                        if !matches!(order, UnitOrder::ReverseTo { .. }) {
                            let retreat = if let Some(lp) = kg_log_pos {
                                lp
                            } else {
                                let dx = pos_xz[0] - ne[0];
                                let dz = pos_xz[1] - ne[1];
                                let l = (dx * dx + dz * dz).sqrt().max(1.0);
                                [
                                    (pos_xz[0] + dx / l * 135.0).clamp(24.0, map.size_m - 24.0),
                                    (pos_xz[1] + dz / l * 135.0).clamp(24.0, map.size_m - 24.0),
                                ]
                            };
                            self.issue_move_formation(map, &[uid], retreat, OrderMoveMode::Reverse);
                        }
                        continue;
                    }
                }

                // 2. Logistics actively seeks the neediest unit INSIDE its own KG first.
                if role.is_logistics() {
                    let needy_kg = unit_ids
                        .iter()
                        .filter_map(|&mid| {
                            let m = self.find_unit(mid)?;
                            if m.alive
                                && !m.is_embarked()
                                && !m.archetype.role.is_logistics()
                                && !m.archetype.role.is_air()
                                && (m.hp_frac() < 0.90
                                    || m.ammo * 2 < m.archetype.ammo_capacity
                                    || m.fuel < m.archetype.fuel_capacity * 0.45)
                            {
                                let urgency = (1.0 - m.hp_frac()) * 100.0
                                    + if m.ammo * 2 < m.archetype.ammo_capacity {
                                        35.0
                                    } else {
                                        0.0
                                    };
                                Some(([m.pos[0], m.pos[2]], urgency))
                            } else {
                                None
                            }
                        })
                        .max_by(|a, b| a.1.total_cmp(&b.1))
                        .map(|x| x.0);
                    let target_pt = needy_kg.unwrap_or([
                        (group_center[0] - threat_dir[0] * 75.0).clamp(20.0, map.size_m - 20.0),
                        (group_center[1] - threat_dir[1] * 75.0).clamp(20.0, map.size_m - 20.0),
                    ]);
                    if dist_xz(pos_xz, target_pt) > 38.0 && order_target_dist(order, target_pt) > 36.0 {
                        self.issue_move_formation(map, &[uid], target_pt, OrderMoveMode::Move);
                    }
                    continue;
                }

                // 3. Air defense actively escorts the moving group centroid inside its umbrella.
                if role == UnitRole::AirDefense {
                    let aa_pt = [
                        (group_center[0] - threat_dir[0] * 65.0 + right[0] * 20.0)
                            .clamp(24.0, map.size_m - 24.0),
                        (group_center[1] - threat_dir[1] * 65.0 + right[1] * 20.0)
                            .clamp(24.0, map.size_m - 24.0),
                    ];
                    if dist_xz(pos_xz, aa_pt) > 75.0 && order_target_dist(order, aa_pt) > 68.0 {
                        self.issue_move_formation(map, &[uid], aa_pt, OrderMoveMode::AttackMove);
                    }
                    continue;
                }

                // 4. Indirect artillery pounds enemy clusters & drops smoke screens during Assaults.
                if is_indirect {
                    let pool = if !near_enemies.is_empty() {
                        &near_enemies
                    } else {
                        &known_enemies
                    };
                    if stance == CommanderStance::Assault
                        && !assault_smoke_fired
                        && near_enemies.len() >= 2
                        && dist_xz(group_center, obj) < 360.0
                    {
                        let ne = nearest_point(group_center, &near_enemies);
                        let smoke_pt = [
                            0.5 * (group_center[0] + ne[0]),
                            0.5 * (group_center[1] + ne[1]),
                        ];
                        let d_sm = dist_xz(pos_xz, smoke_pt);
                        let already_smoked = self.smoke_clouds.iter().any(|c| {
                            c.age < c.duration && dist_xz([c.pos[0], c.pos[2]], smoke_pt) <= 45.0
                        });
                        if d_sm >= min_r && d_sm <= max_r && !already_smoked {
                            self.issue_fire_position(&[uid], smoke_pt, true);
                            assault_smoke_fired = true;
                            continue;
                        }
                    }

                    if !pool.is_empty() {
                        let best_cluster = pool
                            .iter()
                            .copied()
                            .filter(|&e| {
                                let d = dist_xz(pos_xz, e);
                                d >= min_r && d <= max_r
                            })
                            .max_by_key(|&e| {
                                pool.iter().filter(|&&o| dist_xz(e, o) <= 75.0).count()
                            });
                        if let Some(tgt) = best_cluster {
                            if !matches!(order, UnitOrder::FirePosition { target, .. } if dist_xz(target, tgt) < 70.0)
                            {
                                self.issue_fire_position(&[uid], tgt, false);
                            }
                        }
                    } else if dist_xz(pos_xz, obj) < min_r + 140.0 {
                        let back = [
                            (pos_xz[0] - threat_dir[0] * 220.0).clamp(24.0, map.size_m - 24.0),
                            (pos_xz[1] - threat_dir[1] * 220.0).clamp(24.0, map.size_m - 24.0),
                        ];
                        if order_target_dist(order, back) > 75.0 {
                            self.issue_move_formation(map, &[uid], back, OrderMoveMode::Move);
                        }
                    }
                    continue;
                }

                // 5. Attack helicopters evade enemy AA & orbit-hunt spotted armor from the flanks.
                if role.is_helicopter() {
                    if !enemy_aa.is_empty() {
                        let near_aa = nearest_point(pos_xz, &enemy_aa);
                        if dist_xz(pos_xz, near_aa) < 1650.0 {
                            let dx = pos_xz[0] - near_aa[0];
                            let dz = pos_xz[1] - near_aa[1];
                            let l = (dx * dx + dz * dz).sqrt().max(1.0);
                            let evade = [
                                (pos_xz[0] + dx / l * 260.0).clamp(32.0, map.size_m - 32.0),
                                (pos_xz[1] + dz / l * 260.0).clamp(32.0, map.size_m - 32.0),
                            ];
                            if order_target_dist(order, evade) > 90.0 {
                                self.issue_move_formation(map, &[uid], evade, OrderMoveMode::Move);
                            }
                            continue;
                        }
                    }
                    let hunt_ref = if !enemy_armor.is_empty() {
                        nearest_point(obj, &enemy_armor)
                    } else if !near_enemies.is_empty() {
                        nearest_point(obj, &near_enemies)
                    } else {
                        obj
                    };
                    let standoff = (max_r * 0.72).clamp(480.0, 950.0);
                    let orbit_pt = [
                        (hunt_ref[0] - threat_dir[0] * standoff + right[0] * flank_side * 170.0)
                            .clamp(32.0, map.size_m - 32.0),
                        (hunt_ref[1] - threat_dir[1] * standoff + right[1] * flank_side * 170.0)
                            .clamp(32.0, map.size_m - 32.0),
                    ];
                    if dist_xz(pos_xz, orbit_pt) > 95.0 && order_target_dist(order, orbit_pt) > 90.0 {
                        self.issue_move_formation(map, &[uid], orbit_pt, OrderMoveMode::AttackMove);
                    }
                    continue;
                }

                // 6. Recon & ATGM teams: Ambush ROE + forest/elevation cover spots!
                if matches!(role, UnitRole::Recon | UnitRole::AtgmTeam) {
                    let rs = recon_slot;
                    recon_slot += 1;
                    let side = if rs % 2 == 0 { -1.0 } else { 1.0 };

                    if matches!(stance, CommanderStance::ReconScreen | CommanderStance::Defend) {
                        self.units[ui].fire_rule = FireRule::Ambush;
                    }
                    if stance == CommanderStance::ReconScreen
                        && !known_enemies.is_empty()
                        && (hp_frac < 0.72
                            || (spotted_by_enemy
                                && dist_xz(pos_xz, nearest_point(pos_xz, &known_enemies)) < 380.0))
                    {
                        if smoke_charges > 0 {
                            self.issue_pop_smoke(&[uid]);
                        }
                        let pull_back = [
                            (pos_xz[0] - threat_dir[0] * 150.0).clamp(24.0, map.size_m - 24.0),
                            (pos_xz[1] - threat_dir[1] * 150.0).clamp(24.0, map.size_m - 24.0),
                        ];
                        self.issue_move_formation(map, &[uid], pull_back, OrderMoveMode::Reverse);
                        continue;
                    }
                    let anchor = match stance {
                        CommanderStance::ReconScreen => [
                            (obj[0] + right[0] * side * (75.0 + (rs / 2) as f32 * 45.0)
                                + threat_dir[0] * 105.0)
                                .clamp(24.0, map.size_m - 24.0),
                            (obj[1] + right[1] * side * (75.0 + (rs / 2) as f32 * 45.0)
                                + threat_dir[1] * 105.0)
                                .clamp(24.0, map.size_m - 24.0),
                        ],
                        CommanderStance::Defend => [
                            (obj[0] + right[0] * side * 95.0 + threat_dir[0] * 25.0)
                                .clamp(24.0, map.size_m - 24.0),
                            (obj[1] + right[1] * side * 95.0 + threat_dir[1] * 25.0)
                                .clamp(24.0, map.size_m - 24.0),
                        ],
                        CommanderStance::Flank => [
                            (obj[0] + right[0] * flank_side * 220.0 + threat_dir[0] * 20.0)
                                .clamp(24.0, map.size_m - 24.0),
                            (obj[1] + right[1] * flank_side * 220.0 + threat_dir[1] * 20.0)
                                .clamp(24.0, map.size_m - 24.0),
                        ],
                        CommanderStance::Assault => [
                            (obj[0] + right[0] * side * 80.0 + threat_dir[0] * 70.0)
                                .clamp(24.0, map.size_m - 24.0),
                            (obj[1] + right[1] * side * 80.0 + threat_dir[1] * 70.0)
                                .clamp(24.0, map.size_m - 24.0),
                        ],
                        CommanderStance::FireSupport => [
                            (obj[0] - threat_dir[0] * 160.0 + right[0] * side * 90.0)
                                .clamp(24.0, map.size_m - 24.0),
                            (obj[1] - threat_dir[1] * 160.0 + right[1] * side * 90.0)
                                .clamp(24.0, map.size_m - 24.0),
                        ],
                    };
                    let cover = self.find_nearby_cover_spot(map, anchor, 90.0, role.is_infantry());
                    if dist_xz(pos_xz, cover) > 58.0 && order_target_dist(order, cover) > 68.0 {
                        let mode = if stance == CommanderStance::ReconScreen {
                            OrderMoveMode::Move
                        } else {
                            OrderMoveMode::AttackMove
                        };
                        self.issue_move_formation(map, &[uid], cover, mode);
                    }
                    continue;
                }

                // 7. IFV dismount (with KG inheritance!) & Infantry auto-mount for long marches.
                let enemy_close = !known_enemies.is_empty()
                    && dist_xz(pos_xz, nearest_point(pos_xz, &known_enemies)) < 320.0;
                if has_passengers && (dist_xz(pos_xz, obj) <= 200.0 || enemy_close) {
                    self.issue_dismount_or_unload(map, &[uid]);
                    newly_dismounted.extend(passengers_copy);
                }

                if role.is_infantry()
                    && !is_garrisoned
                    && dist_xz(pos_xz, obj) > 360.0
                    && !matches!(order, UnitOrder::MountTransport { .. })
                {
                    if let Some((tid, _)) = kg_transports
                        .iter()
                        .find(|(_, tp)| dist_xz(pos_xz, *tp) <= 140.0)
                    {
                        self.issue_mount(map, &[uid], *tid);
                        continue;
                    }
                }

                // Auto minefield placement on Defend stance.
                if stance == CommanderStance::Defend
                    && role.is_infantry()
                    && !is_garrisoned
                    && mine_kits > 0
                    && dist_xz(pos_xz, obj) < 180.0
                {
                    let mine_pt = [
                        (obj[0] + threat_dir[0] * 55.0).clamp(24.0, map.size_m - 24.0),
                        (obj[1] + threat_dir[1] * 55.0).clamp(24.0, map.size_m - 24.0),
                    ];
                    let already = self
                        .minefields
                        .iter()
                        .any(|m| m.nation == nation && dist_xz(m.center, mine_pt) <= 90.0);
                    if !already {
                        self.issue_lay_minefield(map, &[uid], mine_pt);
                        continue;
                    }
                }

                // 8. MBT / IFV / Infantry stance formations oriented toward threat_dir!
                let aslot = armor_slot;
                armor_slot += 1;
                let lat = ((aslot as f32) - 1.5) * 26.0;
                let role_fwd = if role == UnitRole::MainBattleTank {
                    25.0
                } else if role == UnitRole::InfantryFightingVehicle {
                    -10.0
                } else {
                    0.0
                };

                match stance {
                    CommanderStance::Assault => {
                        if role.is_infantry() && !is_garrisoned && dist_xz(pos_xz, obj) <= 180.0 {
                            if let Some(bi) = self.find_nearby_garrison_building(map, obj, 150.0) {
                                self.issue_garrison(map, &[uid], bi);
                                continue;
                            }
                        }
                        let goal = [
                            (obj[0] + right[0] * lat + threat_dir[0] * role_fwd)
                                .clamp(24.0, map.size_m - 24.0),
                            (obj[1] + right[1] * lat + threat_dir[1] * role_fwd)
                                .clamp(24.0, map.size_m - 24.0),
                        ];
                        if dist_xz(pos_xz, goal) > 48.0 && order_target_dist(order, goal) > 68.0 {
                            self.issue_move_formation(map, &[uid], goal, OrderMoveMode::AttackMove);
                        }
                    }
                    CommanderStance::Defend => {
                        if role.is_infantry() && !is_garrisoned {
                            if let Some(bi) = self.find_nearby_garrison_building(map, obj, 185.0) {
                                self.issue_garrison(map, &[uid], bi);
                                continue;
                            }
                        }
                        // Semicircle defensive arc facing threat_dir (hull-front toward enemy!).
                        let spread = (aslot as f32 - 1.5) * 0.42;
                        let arc_dir_x = threat_dir[0] * spread.cos() - threat_dir[1] * spread.sin();
                        let arc_dir_z = threat_dir[0] * spread.sin() + threat_dir[1] * spread.cos();
                        let hold = [
                            (obj[0] + arc_dir_x * 48.0).clamp(24.0, map.size_m - 24.0),
                            (obj[1] + arc_dir_z * 48.0).clamp(24.0, map.size_m - 24.0),
                        ];
                        if dist_xz(pos_xz, hold) > 58.0 && order_target_dist(order, hold) > 68.0 {
                            self.issue_move_formation(map, &[uid], hold, OrderMoveMode::AttackMove);
                        }
                    }
                    CommanderStance::Flank => {
                        let goal = [
                            (obj[0] + right[0] * (lat * 0.7) + threat_dir[0] * role_fwd)
                                .clamp(24.0, map.size_m - 24.0),
                            (obj[1] + right[1] * (lat * 0.7) + threat_dir[1] * role_fwd)
                                .clamp(24.0, map.size_m - 24.0),
                        ];
                        let rel_lat = (pos_xz[0] - obj[0]) * right[0] + (pos_xz[1] - obj[1]) * right[1];
                        let need_arc = dist_xz(pos_xz, obj) > 220.0 && (rel_lat * flank_side) < 110.0;
                        if need_arc {
                            let flank_wp = [
                                (obj[0] + right[0] * flank_side * 235.0 - threat_dir[0] * 55.0)
                                    .clamp(24.0, map.size_m - 24.0),
                                (obj[1] + right[1] * flank_side * 235.0 - threat_dir[1] * 55.0)
                                    .clamp(24.0, map.size_m - 24.0),
                            ];
                            if order_target_dist(order, goal) > 75.0
                                && order_target_dist(order, flank_wp) > 75.0
                            {
                                self.issue_move_formation(map, &[uid], flank_wp, OrderMoveMode::Move);
                                self.issue_move_formation_queued(
                                    map,
                                    &[uid],
                                    goal,
                                    OrderMoveMode::AttackMove,
                                    true,
                                );
                            }
                        } else if dist_xz(pos_xz, goal) > 52.0 && order_target_dist(order, goal) > 68.0
                        {
                            self.issue_move_formation(map, &[uid], goal, OrderMoveMode::AttackMove);
                        }
                    }
                    CommanderStance::ReconScreen => {
                        let side = if slot_i % 2 == 0 { -1.0 } else { 1.0 };
                        let screen = [
                            (obj[0] + right[0] * side * (60.0 + (slot_i / 2) as f32 * 35.0)
                                + threat_dir[0] * 35.0)
                                .clamp(24.0, map.size_m - 24.0),
                            (obj[1] + right[1] * side * (60.0 + (slot_i / 2) as f32 * 35.0)
                                + threat_dir[1] * 35.0)
                                .clamp(24.0, map.size_m - 24.0),
                        ];
                        if dist_xz(pos_xz, screen) > 65.0 && order_target_dist(order, screen) > 68.0
                        {
                            self.issue_move_formation(map, &[uid], screen, OrderMoveMode::Move);
                        }
                    }
                    CommanderStance::FireSupport => {
                        let ref_pt = if !near_enemies.is_empty() {
                            nearest_point(pos_xz, &near_enemies)
                        } else {
                            obj
                        };
                        let d = dist_xz(pos_xz, ref_pt);
                        let ideal = (max_r * 0.72).clamp(320.0, 1400.0);
                        if d > ideal + 150.0 {
                            let dx = pos_xz[0] - ref_pt[0];
                            let dz = pos_xz[1] - ref_pt[1];
                            let l = (dx * dx + dz * dz).sqrt().max(1.0);
                            let stand = [
                                (ref_pt[0] + dx / l * ideal).clamp(24.0, map.size_m - 24.0),
                                (ref_pt[1] + dz / l * ideal).clamp(24.0, map.size_m - 24.0),
                            ];
                            if order_target_dist(order, stand) > 68.0 {
                                self.issue_move_formation(
                                    map,
                                    &[uid],
                                    stand,
                                    OrderMoveMode::AttackMove,
                                );
                            }
                        }
                    }
                }
            }

            // Inherit taskforce membership for infantry that just dismounted from a KG IFV.
            if !newly_dismounted.is_empty() {
                for inf_id in newly_dismounted {
                    if let Some(u) = self.find_unit_mut(inf_id) {
                        if u.alive && u.taskforce_id.is_none() {
                            u.taskforce_id = Some(tf_id);
                        }
                    }
                    if let Some(tf) = self.taskforces.iter_mut().find(|t| t.id == tf_id) {
                        if tf.unit_ids.len() < MAX_TASKFORCE_UNITS && !tf.unit_ids.contains(&inf_id)
                        {
                            tf.unit_ids.push(inf_id);
                        }
                    }
                }
            }

            let n_total = self
                .taskforces
                .iter()
                .find(|t| t.id == tf_id)
                .map_or(unit_ids.len(), |t| t.unit_ids.len());
            let status = if retreating_cnt > 0 {
                format!("Weicht unter Nebel aus ({retreating_cnt} beschädigt)")
            } else {
                match (stance, contact) {
                    (CommanderStance::Assault, true) => {
                        format!("Panzerkeil im Gefecht ({n_total} Einh.)")
                    }
                    (CommanderStance::Assault, false) => {
                        format!("Rückt im Verbund vor ({n_total} Einh.)")
                    }
                    (CommanderStance::Defend, true) => "Abwehrkampf aktiv!".to_string(),
                    (CommanderStance::Defend, false) => "Hält Abwehrlinie".to_string(),
                    (CommanderStance::Flank, true) => "Flankenangriff — Feindkontakt!".to_string(),
                    (CommanderStance::Flank, false) => "Flankenmanöver aktiv".to_string(),
                    (CommanderStance::ReconScreen, true) => {
                        "Hinterhalt & Aufklärung (Feind gesichtet!)".to_string()
                    }
                    (CommanderStance::ReconScreen, false) => "Aufklärungsschirm aktiv".to_string(),
                    (CommanderStance::FireSupport, true) => "Feuerschlag auf Cluster!".to_string(),
                    (CommanderStance::FireSupport, false) => "Feuerunterstützung bereit".to_string(),
                }
            };
            if let Some(tf) = self.taskforces.iter_mut().find(|t| t.id == tf_id) {
                tf.status_text = status;
            }
        }
    }

    pub(crate) fn find_nearby_garrison_building(
        &self,
        map: &MapData,
        pos_xz: [f32; 2],
        max_dist: f32,
    ) -> Option<usize> {
        let mut best: Option<(usize, f32)> = None;
        for (bi, b) in map.buildings.iter().enumerate() {
            if self.building_hp.get(bi).copied().unwrap_or(1.0) <= 0.0 {
                continue;
            }
            let d = dist_xz(pos_xz, [b.pos[0], b.pos[2]]);
            if d > max_dist {
                continue;
            }
            if self.building_reserved_count(bi) >= b.max_garrison_squads.max(1) as usize {
                continue;
            }
            let near_zone = self.zones.is_empty()
                || self
                    .zones
                    .iter()
                    .any(|z| dist_xz([b.pos[0], b.pos[2]], z.center) <= z.radius_m + 140.0);
            let score = if near_zone { d } else { d + 200.0 };
            if best.map_or(true, |(_, bs)| score < bs) {
                best = Some((bi, score));
            }
        }
        best.map(|(bi, _)| bi)
    }

    // -----------------------------------------------------------------------
    // Movement, Separation, Mounting & Garrison Arrival
    // -----------------------------------------------------------------------

    fn update_movement(&mut self, dt: f32, map: &MapData, building_grid: &BuildingGrid) {
        let count = self.units.len();
        // Snapshot positions for deterministic soft separation and transport tracking.
        let snap_pos: Vec<[f32; 3]> = self.units.iter().map(|u| u.pos).collect();
        let snap_flags: Vec<(bool, bool, bool, bool, bool, bool, bool, bool)> = self
            .units
            .iter()
            .map(|u| {
                (
                    u.alive,
                    u.is_embarked(),
                    u.garrisoned_building.is_some(),
                    u.archetype.role.is_infantry(),
                    u.archetype.role.is_helicopter(),
                    u.archetype.role.is_strike_aircraft(),
                    u.archetype.role.is_interceptor(),
                    u.archetype.is_amphibious,
                )
            })
            .collect();

        let mut mount_completions: Vec<(UnitId, UnitId)> = Vec::new();
        let mut garrison_completions: Vec<(usize, usize)> = Vec::new();
        let mut mine_completions: Vec<(usize, [f32; 2])> = Vec::new();
        let mut bridge_completions: Vec<(usize, [f32; 2])> = Vec::new();
        let mut heli_unload_completions: Vec<(UnitId, Vec<UnitId>)> = Vec::new();
        let mut repaths: Vec<(usize, [f32; 2], NavMode, Option<[f32; 2]>)> = Vec::new();
        let mut despawn_ids: Vec<UnitId> = Vec::new();
        let mut pending_bombs: Vec<(usize, [f32; 3])> = Vec::new();

        for i in 0..count {
            let (alive, embarked, garrisoned, is_inf, is_heli, is_air_jet, is_interceptor, is_amphib) =
                snap_flags[i];
            let nav_mode = if is_inf {
                NavMode::Infantry
            } else if is_amphib {
                NavMode::Amphibious
            } else {
                NavMode::Vehicle
            };
            if !alive || embarked || garrisoned {
                self.units[i].vel = [0.0; 3];
                continue;
            }

            // ---------------------------------------------------------------
            // Owned Supersonic Jets (AirSuperiority / CAS / ReconSweep / RTB; NEVER despawns!)
            // ---------------------------------------------------------------
            let is_owned_jet = is_interceptor || (is_air_jet && self.units[i].airstrike_stage == 0);
            if is_owned_jet {
                let max_mps = (self.units[i].archetype.max_speed_kmh / 3.6).max(240.0);
                let cruise_mps = (max_mps * 0.66).max(175.0);
                let cruise_alt = self.units[i].archetype.cruise_altitude_m.max(145.0);
                let cur_xz = [self.units[i].pos[0], self.units[i].pos[2]];
                let cur_speed = self.units[i].cur_speed_mps.max(cruise_mps * 0.55);
                let nation = self.units[i].nation;
                let rw_xz = self.runway_for(map, nation);
                let is_strike = self.units[i].archetype.role.is_strike_aircraft();
                let mission = self.units[i].jet_mission;

                let needs_auto_rtb = (self.units[i].atgm_ammo == 0 && self.units[i].ammo < 20)
                    || self.units[i].hp_frac() < 0.30;
                let d_rw = dist_xz(cur_xz, rw_xz);
                let rearming = d_rw <= 280.0
                    && (self.units[i].atgm_ammo < self.units[i].archetype.secondary_atgm_ammo
                        || self.units[i].ammo < self.units[i].archetype.ammo_capacity
                        || self.units[i].hp < self.units[i].max_hp
                        || self.units[i].flares < 6);
                if rearming {
                    let u = &mut self.units[i];
                    u.hp = (u.hp + 34.0 * dt).min(u.max_hp);
                    u.fuel = u.archetype.fuel_capacity;
                    if u.ammo < u.archetype.ammo_capacity {
                        u.ammo = u.ammo.saturating_add(16).min(u.archetype.ammo_capacity);
                    }
                    if u.atgm_ammo < u.archetype.secondary_atgm_ammo && u.reload_timer <= 0.0 {
                        u.atgm_ammo = u.atgm_ammo.saturating_add(1);
                        u.reload_timer = 1.2;
                    }
                    u.flares = 6;
                    if mission == JetMission::ReturnToBase
                        && u.hp >= u.max_hp * 0.99
                        && u.ammo >= u.archetype.ammo_capacity
                        && u.atgm_ammo >= u.archetype.secondary_atgm_ammo
                    {
                        u.jet_mission = if is_strike {
                            JetMission::CloseAirSupport
                        } else {
                            JetMission::AirSuperiority
                        };
                    }
                }

                let patrol_center = match self.units[i].order {
                    UnitOrder::AirPatrol { center } => center,
                    _ => map.town_center,
                };
                let mut target_speed = cruise_mps;
                let mut target_alt = cruise_alt;
                let steer_xz;
                let rtb_active = needs_auto_rtb || mission == JetMission::ReturnToBase;

                if rtb_active {
                    steer_xz = rw_xz;
                    target_speed = if d_rw < 450.0 { cruise_mps * 0.78 } else { max_mps * 0.92 };
                    target_alt = if d_rw < 320.0 { 95.0 } else { cruise_alt };
                } else if let Some(tid) = self.units[i].current_target {
                    if let Some(ti) = self.find_unit_idx(tid) {
                        if self.units[ti].alive {
                            let tp = [snap_pos[ti][0], snap_pos[ti][2]];
                            let t_is_air = self.units[ti].archetype.role.is_air();
                            let td = dist_xz(cur_xz, tp);
                            match mission {
                                JetMission::AirSuperiority if t_is_air => {
                                    target_speed = max_mps;
                                    if td > 320.0 {
                                        steer_xz = tp;
                                    } else {
                                        let ang = (cur_xz[1] - tp[1]).atan2(cur_xz[0] - tp[0]) + 0.65;
                                        steer_xz = [tp[0] + ang.cos() * 300.0, tp[1] + ang.sin() * 300.0];
                                    }
                                }
                                JetMission::CloseAirSupport if !t_is_air => {
                                    if td > 260.0 {
                                        steer_xz = tp;
                                        target_speed = max_mps * 0.90;
                                        target_alt = if td < 900.0 { 95.0 } else { cruise_alt };
                                    } else {
                                        // Pull up and swing around for next CAS pass.
                                        let ang = (cur_xz[1] - tp[1]).atan2(cur_xz[0] - tp[0]) + 0.85;
                                        steer_xz = [tp[0] + ang.cos() * 480.0, tp[1] + ang.sin() * 480.0];
                                        target_speed = max_mps * 0.95;
                                        target_alt = cruise_alt;
                                    }
                                }
                                _ => {
                                    let r = if mission == JetMission::ReconSweep { 420.0 } else { 290.0 };
                                    let ang = (cur_xz[1] - patrol_center[1]).atan2(cur_xz[0] - patrol_center[0]) + 0.50;
                                    steer_xz = [patrol_center[0] + ang.cos() * r, patrol_center[1] + ang.sin() * r];
                                    if mission == JetMission::ReconSweep {
                                        target_speed = (cruise_mps * 1.15).min(max_mps);
                                        target_alt = cruise_alt + 25.0;
                                    }
                                }
                            }
                        } else {
                            let r = if mission == JetMission::ReconSweep { 420.0 } else { 290.0 };
                            let ang = (cur_xz[1] - patrol_center[1]).atan2(cur_xz[0] - patrol_center[0]) + 0.50;
                            steer_xz = [patrol_center[0] + ang.cos() * r, patrol_center[1] + ang.sin() * r];
                        }
                    } else {
                        let r = if mission == JetMission::ReconSweep { 420.0 } else { 290.0 };
                        let ang = (cur_xz[1] - patrol_center[1]).atan2(cur_xz[0] - patrol_center[0]) + 0.50;
                        steer_xz = [patrol_center[0] + ang.cos() * r, patrol_center[1] + ang.sin() * r];
                    }
                } else {
                    let (r, spd_mult) = match mission {
                        JetMission::ReconSweep => (420.0, 1.15),
                        JetMission::CloseAirSupport => (260.0, 0.92),
                        _ => (290.0, 1.0),
                    };
                    target_speed = (cruise_mps * spd_mult).min(max_mps);
                    if mission == JetMission::ReconSweep {
                        target_alt = cruise_alt + 25.0;
                    }
                    let d_center = dist_xz(cur_xz, patrol_center);
                    if d_center > r * 1.65 {
                        steer_xz = patrol_center;
                        target_speed = max_mps * 0.92;
                    } else {
                        let ang = (cur_xz[1] - patrol_center[1]).atan2(cur_xz[0] - patrol_center[0]) + 0.50;
                        steer_xz = [patrol_center[0] + ang.cos() * r, patrol_center[1] + ang.sin() * r];
                    }
                }

                let dx = steer_xz[0] - cur_xz[0];
                let dz = steer_xz[1] - cur_xz[1];
                let desired_yaw = yaw_from_dir(dx, dz);
                let yaw_err = angle_diff(self.units[i].hull_yaw, desired_yaw);
                let turn_rate = self.units[i].archetype.turn_rate_deg_s.to_radians().max(1.25);
                let new_yaw = slew_angle(self.units[i].hull_yaw, desired_yaw, turn_rate * dt);

                // Smooth supersonic acceleration / deceleration + dynamic afterburner glow.
                let accel_rate = if target_speed > cur_speed { 48.0 } else { 36.0 };
                let speed = if (target_speed - cur_speed).abs() < accel_rate * dt {
                    target_speed
                } else {
                    cur_speed + (target_speed - cur_speed).signum() * accel_rate * dt
                }
                .clamp(120.0, max_mps);
                let spd_ratio = ((speed - cruise_mps * 0.65) / (max_mps - cruise_mps * 0.65).max(1.0))
                    .clamp(0.0, 1.0);
                let ab_target = (0.25 + spd_ratio * 0.75 + if target_speed > cur_speed + 8.0 { 0.2 } else { 0.0 })
                    .clamp(0.25, 1.0);
                let target_bank = (-yaw_err * 1.35).clamp(-1.05, 1.05);

                let nx = (cur_xz[0] + new_yaw.sin() * speed * dt).clamp(60.0, map.size_m - 60.0);
                let nz = (cur_xz[1] + new_yaw.cos() * speed * dt).clamp(60.0, map.size_m - 60.0);
                let gy = sample_walkable_y(map, nx, nz);
                let cur_alt = self.units[i].altitude_m;
                let alt_rate = 38.0;
                let alt = if (target_alt - cur_alt).abs() < alt_rate * dt {
                    target_alt
                } else {
                    cur_alt + (target_alt - cur_alt).signum() * alt_rate * dt
                };
                let u = &mut self.units[i];
                u.hull_yaw = new_yaw;
                u.turret_yaw = new_yaw;
                u.altitude_m = alt;
                u.pos = [nx, gy + alt, nz];
                u.cur_speed_mps = speed;
                u.bank_angle += (target_bank - u.bank_angle) * (4.5 * dt).min(1.0);
                u.afterburner += (ab_target - u.afterburner) * (5.0 * dt).min(1.0);
                u.vel = [new_yaw.sin() * speed, 0.0, new_yaw.cos() * speed];
                continue;
            }

            // ---------------------------------------------------------------
            // CAS Jet 3-stage airstrike state machine (takeoff -> bomb -> egress)
            // ---------------------------------------------------------------
            if is_air_jet && self.units[i].airstrike_stage > 0 {
                let cruise_speed = (self.units[i].archetype.max_speed_kmh / 3.6).max(120.0);
                let cruise_alt = self.units[i].archetype.cruise_altitude_m.max(135.0);
                let cur_xz = [self.units[i].pos[0], self.units[i].pos[2]];
                let cur_speed = (self.units[i].vel[0] * self.units[i].vel[0]
                    + self.units[i].vel[2] * self.units[i].vel[2])
                    .sqrt()
                    .max(22.0);
                let target_xz = self.units[i]
                    .airstrike_target
                    .unwrap_or(map.town_center);
                let nation = self.units[i].nation;
                let stage = self.units[i].airstrike_stage;

                match stage {
                    1 => {
                        let wp = self.units[i]
                            .waypoints
                            .first()
                            .copied()
                            .unwrap_or(target_xz);
                        let on_runway = self.units[i].waypoints.len() >= 2;
                        let dx = wp[0] - cur_xz[0];
                        let dz = wp[1] - cur_xz[1];
                        let d = (dx * dx + dz * dz).sqrt();
                        let desired_yaw = yaw_from_dir(dx, dz);
                        let turn_rate = if on_runway {
                            2.5
                        } else {
                            self.units[i].archetype.turn_rate_deg_s.to_radians()
                        };
                        let new_yaw = slew_angle(self.units[i].hull_yaw, desired_yaw, turn_rate * dt);
                        let accel = if on_runway { 58.0 } else { 70.0 };
                        let speed = (cur_speed + accel * dt).min(cruise_speed);
                        let nx = cur_xz[0] + new_yaw.sin() * speed * dt;
                        let nz = cur_xz[1] + new_yaw.cos() * speed * dt;

                        let target_alt = if on_runway && speed < cruise_speed * 0.45 {
                            0.0
                        } else {
                            cruise_alt
                        };
                        let alt = if self.units[i].altitude_m < target_alt {
                            (self.units[i].altitude_m + 38.0 * dt).min(target_alt)
                        } else {
                            target_alt
                        };
                        let gy = sample_walkable_y(map, nx, nz);
                        let u = &mut self.units[i];
                        u.hull_yaw = new_yaw;
                        u.turret_yaw = new_yaw;
                        u.altitude_m = alt;
                        u.pos = [nx, gy + alt, nz];
                        u.vel = [new_yaw.sin() * speed, 0.0, new_yaw.cos() * speed];

                        if on_runway && d < 50.0 {
                            u.waypoints.remove(0);
                        } else if !on_runway && dist_xz([nx, nz], target_xz) <= 165.0 {
                            u.airstrike_stage = 2;
                            u.reload_timer = 0.0;
                        }
                    }
                    2 => {
                        let yaw = self.units[i].hull_yaw;
                        let speed = cruise_speed;
                        let nx = cur_xz[0] + yaw.sin() * speed * dt;
                        let nz = cur_xz[1] + yaw.cos() * speed * dt;
                        let alt = (self.units[i].altitude_m + 38.0 * dt).min(cruise_alt);
                        let gy = sample_walkable_y(map, nx, nz);
                        let mut drop_now = false;
                        {
                            let u = &mut self.units[i];
                            u.altitude_m = alt;
                            u.pos = [nx, gy + alt, nz];
                            u.vel = [yaw.sin() * speed, 0.0, yaw.cos() * speed];
                            if u.ammo > 0 && u.reload_timer <= 0.0 {
                                u.ammo -= 1;
                                u.reload_timer = 0.16;
                                drop_now = true;
                            }
                        }
                        if drop_now {
                            let idx_off = self.units[i].ammo as f32 - 2.0;
                            let tx = target_xz[0] + yaw.sin() * idx_off * 18.0;
                            let tz = target_xz[1] + yaw.cos() * idx_off * 18.0;
                            let ty = sample_walkable_y(map, tx, tz);
                            pending_bombs.push((i, [tx, ty, tz]));
                        }
                        if self.units[i].ammo == 0 {
                            let u_owner = self.units[i].owner;
                            let hb_opt = if self.is_multiplayer {
                                self.player_state(u_owner)
                                    .map(|p| &p.homebase)
                                    .or_else(|| self.homebase_for(nation))
                            } else {
                                self.homebase_for(nation)
                            };
                            let egress = if let Some(hb) = hb_opt {
                                let rx = hb.runway_start[0] - hb.runway_end[0];
                                let rz = hb.runway_start[1] - hb.runway_end[1];
                                let l = (rx * rx + rz * rz).sqrt().max(1.0);
                                [
                                    hb.runway_start[0] + (rx / l) * 650.0,
                                    hb.runway_start[1] + (rz / l) * 650.0,
                                ]
                            } else if self.side_idx(nation) == 0 {
                                [-300.0, map.size_m * 0.5]
                            } else {
                                [map.size_m + 300.0, map.size_m * 0.5]
                            };
                            self.units[i].airstrike_stage = 3;
                            self.units[i].waypoints = vec![egress];
                        }
                    }
                    _ => {
                        let egress = self.units[i]
                            .waypoints
                            .first()
                            .copied()
                            .unwrap_or([-300.0, map.size_m * 0.5]);
                        let dx = egress[0] - cur_xz[0];
                        let dz = egress[1] - cur_xz[1];
                        let desired_yaw = yaw_from_dir(dx, dz);
                        let turn_rate = self.units[i].archetype.turn_rate_deg_s.to_radians();
                        let new_yaw = slew_angle(self.units[i].hull_yaw, desired_yaw, turn_rate * dt);
                        let speed = cruise_speed;
                        let nx = cur_xz[0] + new_yaw.sin() * speed * dt;
                        let nz = cur_xz[1] + new_yaw.cos() * speed * dt;
                        let gy = sample_walkable_y(map, nx, nz);
                        let alt = self.units[i].altitude_m.max(cruise_alt);
                        let u = &mut self.units[i];
                        u.hull_yaw = new_yaw;
                        u.turret_yaw = new_yaw;
                        u.pos = [nx, gy + alt, nz];
                        u.vel = [new_yaw.sin() * speed, 0.0, new_yaw.cos() * speed];
                        if nx < -120.0
                            || nz < -120.0
                            || nx > map.size_m + 120.0
                            || nz > map.size_m + 120.0
                        {
                            despawn_ids.push(u.id);
                        }
                    }
                }
                continue;
            }

            // ---------------------------------------------------------------
            // Helicopters: ignore NavGrid & buildings, spin rotor, auto-RTB!
            // ---------------------------------------------------------------
            if is_heli {
                self.units[i].rotor_angle = (self.units[i].rotor_angle + 24.0 * dt) % (2.0 * PI);
                let nation = self.units[i].nation;
                let hp_xz = self.helipad_for(map, nation);
                let cur_xz = [self.units[i].pos[0], self.units[i].pos[2]];

                // Auto-RTB to homebase helipad when ammo & ATGMs are exhausted.
                if self.units[i].ammo == 0 && self.units[i].atgm_ammo == 0 {
                    let already_rtb = self.units[i]
                        .waypoints
                        .last()
                        .is_some_and(|&wp| dist_xz(wp, hp_xz) < 20.0);
                    if !already_rtb && dist_xz(cur_xz, hp_xz) > 25.0 {
                        let cs = self.units[i].callsign.clone();
                        self.units[i].order = UnitOrder::MoveTo { target: hp_xz };
                        self.units[i].waypoints = vec![hp_xz];
                        self.log_event(
                            Some(nation),
                            format!("{cs} kehrt zum Heliport zurück (Munition leer)."),
                        );
                    }
                }

                // Pop reached waypoints.
                while let Some(&wp) = self.units[i].waypoints.first() {
                    if dist_xz(cur_xz, wp) <= 14.0 {
                        self.units[i].waypoints.remove(0);
                    } else {
                        break;
                    }
                }

                let over_dry_land = !map.river_enabled
                    || map.sample_height(cur_xz[0], cur_xz[1]) >= map.water_level + 0.15;
                let my_id = self.units[i].id;
                let inf_mounting_near = over_dry_land
                    && self.units.iter().any(|u| {
                        u.alive
                            && u.nation == nation
                            && matches!(u.order, UnitOrder::MountTransport { transport_id } if transport_id == my_id)
                            && dist_xz([u.pos[0], u.pos[2]], cur_xz) <= 140.0
                    });
                let pending_drop = self.units[i].pending_air_unload && over_dry_land;
                let near_pad_rearm = dist_xz(cur_xz, hp_xz) <= 38.0
                    && (self.units[i].ammo < self.units[i].archetype.ammo_capacity
                        || self.units[i].atgm_ammo < self.units[i].archetype.secondary_atgm_ammo
                        || self.units[i].hp < self.units[i].max_hp);
                let cruise_alt = self.units[i].archetype.cruise_altitude_m.max(38.0);
                let target_alt = if pending_drop || inf_mounting_near {
                    4.5
                } else if near_pad_rearm {
                    14.0
                } else {
                    cruise_alt
                };
                let alt_rate = if pending_drop || inf_mounting_near {
                    24.0
                } else {
                    12.0
                };
                let cur_alt = self.units[i].altitude_m;
                let new_alt = if (target_alt - cur_alt).abs() < alt_rate * dt {
                    target_alt
                } else {
                    cur_alt + (target_alt - cur_alt).signum() * alt_rate * dt
                };
                if pending_drop && new_alt <= 6.5 {
                    let pax = self.units[i].passengers.clone();
                    self.units[i].pending_air_unload = false;
                    heli_unload_completions.push((my_id, pax));
                }

                if let Some(&wp) = self.units[i].waypoints.first() {
                    let tx = wp[0] - cur_xz[0];
                    let tz = wp[1] - cur_xz[1];
                    let tdist = (tx * tx + tz * tz).sqrt().max(0.1);
                    let dir_x = tx / tdist;
                    let dir_z = tz / tdist;
                    let max_speed = self.units[i].archetype.max_speed_kmh / 3.6;
                    let is_final_wp = self.units[i].waypoints.len() == 1;
                    let desired_speed = if is_final_wp {
                        max_speed.min((2.0 * 14.0 * tdist).sqrt().max(4.0))
                    } else {
                        max_speed
                    };
                    let prev_spd = self.units[i].cur_speed_mps;
                    let speed = if desired_speed > prev_spd {
                        (prev_spd + 16.0 * dt).min(desired_speed)
                    } else {
                        (prev_spd - 18.0 * dt).max(desired_speed)
                    };
                    let step_dist = (speed * dt).min(tdist);
                    let nx = (cur_xz[0] + dir_x * step_dist).clamp(20.0, map.size_m - 20.0);
                    let nz = (cur_xz[1] + dir_z * step_dist).clamp(20.0, map.size_m - 20.0);
                    let desired_yaw = yaw_from_dir(dir_x, dir_z);
                    let turn_rate = self.units[i].archetype.turn_rate_deg_s.to_radians();
                    let new_yaw = slew_angle(self.units[i].hull_yaw, desired_yaw, turn_rate * dt);
                    let gy = sample_walkable_y(map, nx, nz);
                    let u = &mut self.units[i];
                    u.hull_yaw = new_yaw;
                    if u.current_target.is_none() {
                        u.turret_yaw = new_yaw;
                    }
                    u.altitude_m = new_alt;
                    u.pos = [nx, gy + new_alt, nz];
                    u.cur_speed_mps = step_dist / dt.max(1e-4);
                    u.vel = [dir_x * u.cur_speed_mps, 0.0, dir_z * u.cur_speed_mps];
                    if u.archetype.fuel_capacity > 0.0 {
                        u.fuel = (u.fuel - step_dist * 0.015).max(0.0);
                    }
                } else {
                    if matches!(
                        self.units[i].order,
                        UnitOrder::MoveTo { .. }
                            | UnitOrder::AttackMove { .. }
                            | UnitOrder::ReverseTo { .. }
                    ) {
                        self.units[i].order = UnitOrder::Idle;
                        self.units[i].player_override = false;
                    }
                    let gy = sample_walkable_y(map, cur_xz[0], cur_xz[1]);
                    let u = &mut self.units[i];
                    u.altitude_m = new_alt;
                    u.pos[1] = gy + new_alt;
                    u.cur_speed_mps = (u.cur_speed_mps - 18.0 * dt).max(0.0);
                    u.vel = [0.0; 3];
                }
                continue;
            }

            let order = self.units[i].order;
            let cur_xz = [self.units[i].pos[0], self.units[i].pos[2]];

            // Handle special orders that update or complete on proximity.
            match order {
                UnitOrder::LayMinefield { target } => {
                    if dist_xz(cur_xz, target) <= 28.0 {
                        mine_completions.push((i, target));
                        continue;
                    }
                    if self.units[i].waypoints.is_empty() && self.units[i].repath_cooldown <= 0.0 {
                        repaths.push((i, target, nav_mode, None));
                    }
                }
                UnitOrder::DeployBridge { target } => {
                    let arrived_near_target = dist_xz(cur_xz, target) <= 34.0
                        || self.units[i].waypoints.is_empty()
                            && dist_xz(cur_xz, target) <= 95.0;
                    if arrived_near_target {
                        bridge_completions.push((i, target));
                        continue;
                    }
                    if self.units[i].waypoints.is_empty() && self.units[i].repath_cooldown <= 0.0 {
                        repaths.push((i, target, nav_mode, None));
                    }
                }
                UnitOrder::GarrisonBuilding { building_idx } => {
                    if let Some(b) = map.buildings.get(building_idx) {
                        if self.building_hp.get(building_idx).copied().unwrap_or(1.0) <= 0.0 {
                            self.units[i].order = UnitOrder::Idle;
                            self.units[i].player_override = false;
                            self.units[i].waypoints.clear();
                            continue;
                        }
                        let b_xz = [b.pos[0], b.pos[2]];
                        let half = b.aabb_half_extents_xz();
                        let reach = half[0].max(half[1]) + 14.0;
                        if dist_xz(cur_xz, b_xz) <= reach {
                            garrison_completions.push((i, building_idx));
                            continue;
                        }
                        if self.units[i].waypoints.is_empty() && self.units[i].repath_cooldown <= 0.0 {
                            repaths.push((i, b_xz, NavMode::Infantry, None));
                        }
                    } else {
                        self.units[i].order = UnitOrder::Idle;
                        self.units[i].player_override = false;
                        self.units[i].waypoints.clear();
                    }
                }
                UnitOrder::MountTransport { transport_id } => {
                    if let Some(ti) = self.find_unit_idx(transport_id) {
                        if !self.units[ti].alive {
                            self.units[i].order = UnitOrder::Idle;
                            self.units[i].player_override = false;
                            self.units[i].waypoints.clear();
                            continue;
                        }
                        let t_xz = [snap_pos[ti][0], snap_pos[ti][2]];
                        let t_heli_ok = !self.units[ti].archetype.role.is_helicopter()
                            || self.units[ti].altitude_m <= 10.0;
                        if dist_xz(cur_xz, t_xz) <= 16.0 && t_heli_ok {
                            mount_completions.push((self.units[i].id, transport_id));
                            continue;
                        }
                        if self.units[i].waypoints.is_empty()
                            || dist_xz(*self.units[i].waypoints.last().unwrap(), t_xz) > 22.0
                        {
                            repaths.push((i, t_xz, NavMode::Infantry, None));
                        }
                    } else {
                        self.units[i].order = UnitOrder::Idle;
                        self.units[i].player_override = false;
                        self.units[i].waypoints.clear();
                    }
                }
                UnitOrder::AttackTarget { target } => {
                    if let Some(ti) = self.find_unit_idx(target) {
                        let my_owner = self.units[i].owner;
                        let my_nation = self.units[i].nation;
                        let t_xz = [snap_pos[ti][0], snap_pos[ti][2]];
                        let d = dist_xz(cur_xz, t_xz);
                        let spotted_ok = if self.is_multiplayer {
                            self.units[ti].is_spotted_for_team(
                                self.player_team(my_owner),
                                self.player_team(self.units[ti].owner),
                            )
                        } else {
                            self.units[ti].is_spotted_for(my_nation, self.player_nation)
                        };
                        if !self.units[ti].alive
                            || self.units[ti].is_embarked()
                            || (!spotted_ok && d > 110.0)
                        {
                            self.units[i].order = UnitOrder::Idle;
                            self.units[i].player_override = false;
                            self.units[i].current_target = None;
                            self.units[i].waypoints.clear();
                            continue;
                        }
                        let eff_r = self.units[i]
                            .archetype
                            .weapon_range_m
                            .max(self.units[i].archetype.secondary_atgm_range_m);
                        let has_los = if self.units[i].archetype.is_indirect {
                            true
                        } else {
                            let s_eye = unit_eye_pos(&self.units[i], snap_pos[ti], map);
                            let t_eye = unit_eye_pos(&self.units[ti], snap_pos[i], map);
                            if self.is_blocked_by_smoke(s_eye, t_eye) {
                                false
                            } else {
                                match check_los_damaged(
                                    map,
                                    building_grid,
                                    &self.building_hp,
                                    s_eye,
                                    t_eye,
                                ) {
                                    LosResult::Clear => true,
                                    LosResult::Obscured(vis) => vis >= 0.28,
                                    LosResult::Blocked => false,
                                }
                            }
                        };
                        if (!has_los || d > eff_r * 0.90) && self.units[i].waypoints.is_empty() {
                            repaths.push((i, t_xz, nav_mode, None));
                        } else if d <= eff_r * 0.85 && has_los {
                            self.units[i].waypoints.clear();
                        }
                    } else {
                        self.units[i].order = UnitOrder::Idle;
                        self.units[i].player_override = false;
                        self.units[i].current_target = None;
                        self.units[i].waypoints.clear();
                    }
                }
                UnitOrder::FirePosition { target, .. } => {
                    let d = dist_xz(cur_xz, target);
                    let max_r = self.units[i].archetype.weapon_range_m;
                    if d > max_r * 0.95 && self.units[i].waypoints.is_empty() {
                        repaths.push((i, target, nav_mode, None));
                    } else if d <= max_r * 0.90 {
                        self.units[i].waypoints.clear();
                    }
                }
                _ => {}
            }

            // Pop reached waypoints (slightly wider radius on non-bridge intermediate turns for fluid curves).
            let near_any_bridge_pop = self.nav.bridge_containing(cur_xz, 36.0, 14.0).is_some()
                || is_on_any_bridge_deck(map, &self.temp_bridges, cur_xz[0], cur_xz[1]).is_some();
            while let Some(&wp) = self.units[i].waypoints.first() {
                let next_wp_opt = self.units[i].waypoints.get(1).copied();
                let is_inter = next_wp_opt.is_some();
                let pop_r = if is_inf {
                    4.5
                } else if near_any_bridge_pop {
                    6.0
                } else if is_inter {
                    9.5
                } else {
                    6.5
                };
                if dist_xz(cur_xz, wp) <= pop_r {
                    if let Some(next_wp) = next_wp_opt
                        && !is_inf
                        && dist_xz(cur_xz, wp) > 3.0
                        && !self.nav.segment_passable_mode(cur_xz, next_wp, nav_mode)
                    {
                        break;
                    }
                    self.units[i].waypoints.remove(0);
                } else {
                    break;
                }
            }

            let is_reverse = matches!(order, UnitOrder::ReverseTo { .. });
            let has_fuel = self.units[i].archetype.fuel_capacity <= 0.0 || self.units[i].fuel > 0.0;

            if self.units[i].waypoints.is_empty() || !has_fuel {
                self.units[i].vel = [0.0; 3];
                self.units[i].cur_speed_mps = 0.0;
                self.units[i].stationary_sec = (self.units[i].stationary_sec + dt).min(60.0);
                self.units[i].stuck_timer = 0.0;
                if matches!(
                    order,
                    UnitOrder::MoveTo { .. }
                        | UnitOrder::AttackMove { .. }
                        | UnitOrder::ReverseTo { .. }
                ) && self.units[i].waypoints.is_empty()
                {
                    self.units[i].order = UnitOrder::Idle;
                    self.units[i].player_override = false;
                }
                continue;
            }

            let wp = self.units[i].waypoints[0];
            let tx = wp[0] - cur_xz[0];
            let tz = wp[1] - cur_xz[1];
            let tdist = (tx * tx + tz * tz).sqrt();
            if tdist < 0.1 {
                self.units[i].vel = [0.0; 3];
                self.units[i].cur_speed_mps = 0.0;
                self.units[i].stationary_sec = (self.units[i].stationary_sec + dt).min(60.0);
                continue;
            }

            let mut dir_x = tx / tdist;
            let mut dir_z = tz / tdist;

            let (alive, embarked, garrisoned, is_inf, is_heli, is_air_jet, _is_int, is_amphib_f) =
                snap_flags[i];
            let _ = (alive, embarked, garrisoned, is_heli, is_air_jet);

            let on_bridge =
                is_on_any_bridge_deck(map, &self.temp_bridges, cur_xz[0], cur_xz[1]).is_some();
            let in_water_cur = !on_bridge
                && is_amphib_f
                && map.river_enabled
                && map.sample_height(cur_xz[0], cur_xz[1]) < map.water_level - 0.1;
            let active_bridge = self.nav.bridge_containing(cur_xz, 36.0, 14.0).copied();
            let near_bridge = on_bridge || active_bridge.is_some();
            let heading_onto_bridge = active_bridge.is_some_and(|br| {
                on_bridge
                    || br.is_on_or_near(wp, 12.0, 5.0)
                    || self.units[i]
                        .waypoints
                        .get(1)
                        .is_some_and(|&nw| br.is_on_or_near(nw, 12.0, 5.0))
            });

            // Soft unit-unit separation (longitudinal-only near bridges + clean two-way/single-file lane yielding).
            let mut sep_x = 0.0f32;
            let mut sep_z = 0.0f32;
            let mut yield_speed_mult = 1.0f32;
            let my_rad = if is_inf { 2.8 } else { 6.2 };
            for j in 0..count {
                if j == i {
                    continue;
                }
                let (ja, je, jg, j_inf, j_heli, j_jet, j_int, _) = snap_flags[j];
                if !ja || je || jg || j_heli || j_jet || j_int {
                    continue;
                }
                let other_rad = if j_inf { 2.8 } else { 6.2 };
                let min_d = my_rad + other_rad;
                let rx = cur_xz[0] - snap_pos[j][0];
                let rz = cur_xz[1] - snap_pos[j][2];
                let d2 = rx * rx + rz * rz;
                if d2 > 0.01 && d2 < min_d * min_d {
                    let d = d2.sqrt();
                    let push = (min_d - d) / min_d;
                    if let Some(br) = active_bridge {
                        // Only separate longitudinally along the bridge, NEVER shove off the side!
                        let along_push = ((rx / d) * br.dir[0] + (rz / d) * br.dir[1]) * push * 0.45;
                        sep_x += br.dir[0] * along_push;
                        sep_z += br.dir[1] * along_push;
                        let fwd_dot = (-rx / d) * dir_x + (-rz / d) * dir_z;
                        let (_, my_across) = br.local_coords(cur_xz);
                        let (other_along, other_across) = br.local_coords([snap_pos[j][0], snap_pos[j][2]]);
                        let lane_off = (br.half_w - 2.6).clamp(0.0, 1.9);
                        let same_lane = (my_across - other_across).abs() < 3.4;
                        if !is_inf && !j_inf && lane_off < 1.1 && !on_bridge && heading_onto_bridge && other_along.abs() <= br.len * 0.5 + 4.0 {
                            // Narrow single-lane bridge occupied: wait cleanly at the approach,
                            // but break head-on approach deadlocks deterministically by UnitId.
                            let both_approaching = !self.units[j].waypoints.is_empty()
                                && other_along.abs() > br.len * 0.5 - 1.5;
                            let i_yields = !both_approaching || self.units[i].id.0 > self.units[j].id.0;
                            if i_yields {
                                yield_speed_mult = yield_speed_mult.min(0.0);
                            }
                        } else if !is_inf && !j_inf && d < 13.5 && same_lane && fwd_dot > 0.45 {
                            let j_moving_toward_i = self.units[j].vel[0] * (rx / d)
                                + self.units[j].vel[2] * (rz / d)
                                > 0.5;
                            if !j_moving_toward_i || self.units[i].id.0 > self.units[j].id.0 {
                                yield_speed_mult = yield_speed_mult.min(0.12);
                            }
                        } else if !is_inf && !j_inf && d < 11.5 && my_across.abs() > other_across.abs() + 0.9 && j < i && same_lane {
                            yield_speed_mult = yield_speed_mult.min(0.25);
                        }
                    } else {
                        let sep_scale = if self.units[i].stuck_timer > 0.5 {
                            0.35
                        } else {
                            1.0
                        };
                        sep_x += (rx / d) * push * 0.65 * sep_scale;
                        sep_z += (rz / d) * push * 0.65 * sep_scale;
                    }
                }
            }

            // Smooth proportional lane alignment toward right-hand lane (wide bridges) or centerline (narrow bridges).
            if let Some(br) = active_bridge {
                if heading_onto_bridge {
                    let (_, across) = br.local_coords(cur_xz);
                    let travel_sign = if dir_x * br.dir[0] + dir_z * br.dir[1] >= 0.0 {
                        1.0
                    } else {
                        -1.0
                    };
                    let lane_off = (br.half_w - 2.6).clamp(0.0, 1.9);
                    let target_across = if lane_off >= 1.1 {
                        travel_sign * lane_off
                    } else {
                        0.0
                    };
                    let lat_err = target_across - across;
                    let steer_lat = (lat_err / br.half_w.max(2.5)).clamp(-0.62, 0.62);
                    dir_x += br.right[0] * steer_lat;
                    dir_z += br.right[1] * steer_lat;
                }
            }

            dir_x += sep_x;
            dir_z += sep_z;
            let dlen = (dir_x * dir_x + dir_z * dir_z).sqrt();
            if dlen > 1e-4 {
                dir_x /= dlen;
                dir_z /= dlen;
            }

            // Compute terrain-, morale-, cornering-, and arrival-modified target speed.
            let (accel_mps2, brake_mps2) = role_accel_brake(self.units[i].archetype.role);
            let mut target_speed = (self.units[i].archetype.max_speed_kmh / 3.6) * yield_speed_mult;
            if self.units[i].mine_slow_timer > 0.0 {
                target_speed *= 0.35;
            }
            if is_reverse {
                target_speed *= 0.42;
            }
            target_speed *= match self.units[i].morale_state() {
                MoraleState::Steady => 1.0,
                MoraleState::Shaken => 0.90,
                MoraleState::Pinned => 0.45,
                MoraleState::Panicked => 0.30,
            };
            if matches!(order, UnitOrder::AttackMove { .. })
                && self.units[i].current_target.is_some()
            {
                target_speed *= if is_inf { 0.45 } else { 0.72 };
            }

            if on_bridge {
                target_speed *= 1.15;
            } else if in_water_cur {
                target_speed *= 0.34;
            } else {
                match map.sample_terrain(cur_xz[0], cur_xz[1]) {
                    TerrainKind::AsphaltRoad | TerrainKind::BridgeDeck => target_speed *= 1.25,
                    TerrainKind::DirtTrack => target_speed *= 1.08,
                    TerrainKind::ForestFloor => {
                        target_speed *= if is_inf { 0.90 } else { 0.65 };
                    }
                    _ => {}
                }
            }

            // Smooth arrival deceleration right at final destination (no early crawling).
            if !is_inf && self.units[i].waypoints.len() == 1 && tdist < 10.0 {
                let stop_cap = (2.0 * brake_mps2 * tdist).sqrt().max(4.0);
                target_speed = target_speed.min(stop_cap);
            }

            // Hull turning (forward toward travel dir, or reverse keeping front armor facing threat).
            let travel_yaw = yaw_from_dir(dir_x, dir_z);
            let desired_hull_yaw = if is_reverse {
                if let Some(tid) = self.units[i].current_target {
                    if let Some(ti) = self.find_unit_idx(tid) {
                        yaw_from_dir(
                            snap_pos[ti][0] - cur_xz[0],
                            snap_pos[ti][2] - cur_xz[1],
                        )
                    } else {
                        yaw_from_dir(-dir_x, -dir_z)
                    }
                } else {
                    yaw_from_dir(-dir_x, -dir_z)
                }
            } else {
                travel_yaw
            };

            let turn_rate = self.units[i].archetype.turn_rate_deg_s.to_radians()
                * if is_inf { 1.0 } else { 2.1 };
            let old_yaw = self.units[i].hull_yaw;
            let new_yaw = slew_angle(old_yaw, desired_hull_yaw, turn_rate * dt);
            self.units[i].hull_yaw = new_yaw;

            // Subtle, responsive turn throttle (no sluggish pivot stalls!).
            let effective_fwd_yaw = if is_reverse {
                normalize_angle(new_yaw + PI)
            } else {
                new_yaw
            };
            let heading_err = angle_diff(effective_fwd_yaw, travel_yaw).abs();
            let turn_speed_mult = if is_inf || is_reverse {
                1.0
            } else {
                (1.0 - (heading_err / PI) * 0.25).clamp(0.75, 1.0)
            };
            target_speed *= turn_speed_mult;

            // Smooth acceleration / braking inertia ramp!
            let prev_spd = self.units[i].cur_speed_mps;
            let speed = if target_speed > prev_spd {
                (prev_spd + accel_mps2 * dt).min(target_speed)
            } else {
                (prev_spd - brake_mps2 * dt).max(target_speed)
            };
            self.units[i].cur_speed_mps = speed;

            // Keep turret rotating passively with hull when idle/no target.
            if self.units[i].current_target.is_none()
                && !matches!(order, UnitOrder::FirePosition { .. })
            {
                let delta_hull = angle_diff(old_yaw, new_yaw);
                self.units[i].turret_yaw = normalize_angle(self.units[i].turret_yaw + delta_hull);
            }

            // Move crisply directly along the desired path direction (no wide turning-circle drift!).
            let step_dist = (speed * dt).min(tdist);
            let mut next_x = (cur_xz[0] + dir_x * step_dist).clamp(4.0, map.size_m - 4.0);
            let mut next_z = (cur_xz[1] + dir_z * step_dist).clamp(4.0, map.size_m - 4.0);

            if !self.nav.is_passable_xz_mode(next_x, next_z, nav_mode) {
                let bdx = tx / tdist;
                let bdz = tz / tdist;
                let cur_passable = self.nav.is_passable_xz_mode(cur_xz[0], cur_xz[1], nav_mode);
                let s45 = std::f32::consts::FRAC_1_SQRT_2;
                let candidates: [(f32, f32); 5] = [
                    (bdx, bdz),
                    (bdx * s45 - bdz * s45, bdx * s45 + bdz * s45),
                    (bdx * s45 + bdz * s45, -bdx * s45 + bdz * s45),
                    (bdx.signum(), 0.0),
                    (0.0, bdz.signum()),
                ];
                let mut moved = false;
                for (cdx, cdz) in candidates {
                    if cdx.abs() < 1e-4 && cdz.abs() < 1e-4 {
                        continue;
                    }
                    let wx = (cur_xz[0] + cdx * step_dist).clamp(4.0, map.size_m - 4.0);
                    let wz = (cur_xz[1] + cdz * step_dist).clamp(4.0, map.size_m - 4.0);
                    if self.nav.is_passable_xz_mode(wx, wz, nav_mode)
                        && (is_inf
                            || !self.nav.any_building_overlaps_xz(
                                map,
                                wx,
                                wz,
                                VEHICLE_BUILDING_PAD_M,
                            ))
                    {
                        next_x = wx;
                        next_z = wz;
                        moved = true;
                        break;
                    }
                }
                if !moved {
                    if !cur_passable || near_bridge {
                        // Allow escaping water/curb or finishing bridge deck step; hard building collision runs immediately below.
                        next_x = (cur_xz[0] + bdx * step_dist).clamp(4.0, map.size_m - 4.0);
                        next_z = (cur_xz[1] + bdz * step_dist).clamp(4.0, map.size_m - 4.0);
                    } else {
                        next_x = cur_xz[0];
                        next_z = cur_xz[1];
                        if self.units[i].repath_cooldown <= 0.0 && self.units[i].stuck_timer < 1.2 {
                            if let Some(&final_wp) = self.units[i].waypoints.last() {
                                repaths.push((i, final_wp, nav_mode, None));
                                self.units[i].repath_cooldown = 1.2;
                            }
                        }
                    }
                }
            }

            // Hard physical building OBB collision check for every ground vehicle (pad = 2.2m).
            if !is_inf && !is_heli && !is_air_jet {
                match self.nav.resolve_vehicle_building_collision(
                    map,
                    cur_xz,
                    [next_x, next_z],
                    VEHICLE_BUILDING_PAD_M,
                ) {
                    Ok([sx, sz]) => {
                        let next_on_bridge =
                            is_on_any_bridge_deck(map, &self.temp_bridges, sx, sz).is_some();
                        let terrain_ok = if is_amphib_f {
                            !is_steep_cliff_only(map, sx, sz)
                        } else {
                            !is_water_or_steep_cliff(map, sx, sz)
                        };
                        if on_bridge
                            || next_on_bridge
                            || is_on_any_bridge_or_ramp(map, &self.temp_bridges, sx, sz)
                            || terrain_ok
                        {
                            let slid = (sx - next_x).abs() > 1e-3 || (sz - next_z).abs() > 1e-3;
                            next_x = sx;
                            next_z = sz;
                            if slid
                                && dist_xz(cur_xz, [next_x, next_z]) < step_dist * 0.25
                                && self.units[i].repath_cooldown <= 0.0
                                && self.units[i].stuck_timer < 1.2
                            {
                                if let Some(&final_wp) = self.units[i].waypoints.last() {
                                    repaths.push((i, final_wp, nav_mode, None));
                                    self.units[i].repath_cooldown = 1.2;
                                }
                            }
                        } else if let Some(br) = active_bridge {
                            // Slide inward toward the bridge centerline along bank edge instead of freezing!
                            let (_, across) = br.local_coords(cur_xz);
                            let nx_c = (cur_xz[0] - br.right[0] * across.signum() * step_dist)
                                .clamp(4.0, map.size_m - 4.0);
                            let nz_c = (cur_xz[1] - br.right[1] * across.signum() * step_dist)
                                .clamp(4.0, map.size_m - 4.0);
                            if !is_water_or_steep_cliff(map, nx_c, nz_c)
                                || is_on_any_bridge_deck(map, &self.temp_bridges, nx_c, nz_c)
                                    .is_some()
                            {
                                next_x = nx_c;
                                next_z = nz_c;
                            } else {
                                next_x = cur_xz[0];
                                next_z = cur_xz[1];
                            }
                        } else {
                            next_x = cur_xz[0];
                            next_z = cur_xz[1];
                            if self.units[i].repath_cooldown <= 0.0 && self.units[i].stuck_timer < 1.2 {
                                if let Some(&final_wp) = self.units[i].waypoints.last() {
                                    repaths.push((i, final_wp, nav_mode, None));
                                    self.units[i].repath_cooldown = 1.2;
                                }
                            }
                        }
                    }
                    Err([sx, sz]) => {
                        next_x = sx;
                        next_z = sz;
                        if self.units[i].repath_cooldown <= 0.0 && self.units[i].stuck_timer < 1.2 {
                            if let Some(&final_wp) = self.units[i].waypoints.last() {
                                repaths.push((i, final_wp, nav_mode, None));
                                self.units[i].repath_cooldown = 1.2;
                            }
                        }
                    }
                }
            }

            let moved_x = next_x - cur_xz[0];
            let moved_z = next_z - cur_xz[1];
            let moved_d = (moved_x * moved_x + moved_z * moved_z).sqrt();
            let raw_ground_y = map.sample_height(next_x, next_z);
            let next_on_br =
                is_on_any_bridge_deck(map, &self.temp_bridges, next_x, next_z).is_some();
            let next_y = if is_amphib_f && !next_on_br && map.river_enabled && raw_ground_y < map.water_level - 0.1 {
                (map.water_level - 0.35).max(raw_ground_y)
            } else {
                sample_walkable_y_with_temp(map, &self.temp_bridges, next_x, next_z)
            };
            let old_y = self.units[i].pos[1];

            {
                let u = &mut self.units[i];
                u.pos = [next_x, next_y, next_z];
                u.vel = [moved_x / dt, (next_y - old_y) / dt, moved_z / dt];
                if step_dist > 0.05 && moved_d < step_dist * 0.2 {
                    u.cur_speed_mps *= 0.35;
                }
            }
            let speed_now = moved_d / dt.max(1e-4);
            if speed_now < 0.6 {
                let stuck_inc = if yield_speed_mult > 0.2 {
                    dt
                } else if !on_bridge {
                    dt * 0.5
                } else {
                    0.0
                };
                self.units[i].stationary_sec = (self.units[i].stationary_sec + dt).min(60.0);
                self.units[i].stuck_timer += stuck_inc;
                let cur_stuck = self.units[i].stuck_timer;
                let repath_cd = self.units[i].repath_cooldown;
                if cur_stuck >= 3.8 {
                    // Stage 2 escalating unstuck: snap to nearest safe spot + lateral detour.
                    let cur_p = [self.units[i].pos[0], self.units[i].pos[2]];
                    let esc = self
                        .nav
                        .nearest_safe_vehicle_xz(map, &self.temp_bridges, cur_p, nav_mode, 14)
                        .or_else(|| self.nav.nearest_passable_xz_mode(cur_p, nav_mode, 14));
                    if let Some(esc_pt) = esc {
                        if dist_xz(cur_p, esc_pt) <= 36.0 {
                            let ey = sample_walkable_y_with_temp(
                                map,
                                &self.temp_bridges,
                                esc_pt[0],
                                esc_pt[1],
                            );
                            self.units[i].pos = [esc_pt[0], ey, esc_pt[1]];
                        }
                    }
                    if self.units[i].waypoints.len() > 1 {
                        self.units[i].waypoints.remove(0);
                    }
                    if let Some(&final_wp) = self.units[i].waypoints.last() {
                        let up = [self.units[i].pos[0], self.units[i].pos[2]];
                        let fdx = final_wp[0] - up[0];
                        let fdz = final_wp[1] - up[1];
                        let fl = (fdx * fdx + fdz * fdz).sqrt().max(1.0);
                        let sign = if (((self.units[i].id.0) ^ (self.sim_time_sec as u32)) & 1) == 0 {
                            1.0
                        } else {
                            -1.0
                        };
                        let raw_via = [
                            (up[0] - (fdz / fl) * 55.0 * sign).clamp(6.0, map.size_m - 6.0),
                            (up[1] + (fdx / fl) * 55.0 * sign).clamp(6.0, map.size_m - 6.0),
                        ];
                        let via = self.nav.nearest_safe_vehicle_xz(
                            map,
                            &self.temp_bridges,
                            raw_via,
                            nav_mode,
                            8,
                        );
                        repaths.push((i, final_wp, nav_mode, via));
                    }
                    self.units[i].stuck_timer = 0.0;
                    self.units[i].repath_cooldown = 2.0;
                } else if cur_stuck >= 1.8 && repath_cd <= 0.0 {
                    // Stage 1 unstuck: step toward nearest safe cell and repath WITHOUT clearing stuck_timer!
                    let cur_p = [self.units[i].pos[0], self.units[i].pos[2]];
                    if let Some(esc) = self
                        .nav
                        .nearest_safe_vehicle_xz(map, &self.temp_bridges, cur_p, nav_mode, 10)
                    {
                        let edx = esc[0] - cur_p[0];
                        let edz = esc[1] - cur_p[1];
                        let ed = (edx * edx + edz * edz).sqrt();
                        if ed > 0.1 {
                            let step = ed.min(5.5);
                            let sx = (cur_p[0] + edx / ed * step).clamp(4.0, map.size_m - 4.0);
                            let sz = (cur_p[1] + edz / ed * step).clamp(4.0, map.size_m - 4.0);
                            let safe_step = is_inf
                                || !self.nav.any_building_overlaps_xz(
                                    map,
                                    sx,
                                    sz,
                                    VEHICLE_BUILDING_PAD_M,
                                )
                                || dist_xz([sx, sz], esc) < ed;
                            if safe_step {
                                let sy = sample_walkable_y_with_temp(
                                    map,
                                    &self.temp_bridges,
                                    sx,
                                    sz,
                                );
                                self.units[i].pos = [sx, sy, sz];
                            }
                        }
                    }
                    if self.units[i].waypoints.len() > 1 {
                        let wp0 = self.units[i].waypoints[0];
                        let cur_now = [self.units[i].pos[0], self.units[i].pos[2]];
                        if dist_xz(cur_now, wp0) < 16.0
                            || (!is_inf
                                && self.nav.any_building_overlaps_xz(
                                    map,
                                    wp0[0],
                                    wp0[1],
                                    VEHICLE_BUILDING_PAD_M,
                                ))
                        {
                            self.units[i].waypoints.remove(0);
                        }
                    }
                    if let Some(&final_wp) = self.units[i].waypoints.last() {
                        repaths.push((i, final_wp, nav_mode, None));
                    }
                    self.units[i].repath_cooldown = 1.5;
                }
            } else if speed_now >= 0.8 {
                self.units[i].stationary_sec = 0.0;
                self.units[i].stuck_timer = 0.0;
            }
            let u = &mut self.units[i];
            if u.archetype.fuel_capacity > 0.0 {
                u.fuel = (u.fuel - moved_d * 0.025).max(0.0);
            }
        }

        // Spawn CAS jet BombCluster projectiles.
        for (shooter_idx, target_pos) in pending_bombs {
            let morale_state = self.units[shooter_idx].morale_state();
            self.spawn_projectile(
                PendingShot {
                    shooter_idx,
                    target_idx: None,
                    target_pos,
                    kind: ProjectileKind::BombCluster,
                    use_atgm: false,
                    morale_state,
                    ambush_bonus: false,
                },
                map,
            );
        }

        // Complete transport helicopter air-drop unloads.
        for (heli_id, pax) in heli_unload_completions {
            for pid in pax {
                self.unload_single_passenger(map, heli_id, pid);
            }
        }

        // Complete BridgeLayer temporary bridge deployments.
        for (ui, target_xz) in bridge_completions {
            if self.units[ui].bridge_kits > 0 {
                if let Some((start, end, deck_y)) = find_bridge_span(map, target_xz) {
                    let mid = [(start[0] + end[0]) * 0.5, (start[1] + end[1]) * 0.5];
                    let overlaps = self.temp_bridges.iter().any(|b| {
                        let bm = [(b.start[0] + b.end[0]) * 0.5, (b.start[1] + b.end[1]) * 0.5];
                        dist_xz(bm, mid) < 16.0
                    });
                    if !overlaps {
                        let nation = self.units[ui].nation;
                        let cs = self.units[ui].callsign.clone();
                        let id = self.next_temp_bridge_id;
                        self.next_temp_bridge_id = self.next_temp_bridge_id.wrapping_add(1);
                        let tb = TempBridge {
                            id,
                            nation,
                            owner: self.units[ui].owner,
                            start,
                            end,
                            deck_y,
                            width: 10.5,
                            hp: 220.0,
                            max_hp: 220.0,
                        };
                        self.nav.add_temp_bridge(&tb, map);
                        self.temp_bridges.push(tb);
                        self.units[ui].bridge_kits = self.units[ui].bridge_kits.saturating_sub(1);
                        self.smoke_clouds.push(SmokeCloud {
                            pos: [mid[0], deck_y + 1.5, mid[1]],
                            radius_m: 6.0,
                            max_radius_m: 18.0,
                            age: 0.0,
                            duration: 4.5,
                        });
                        self.log_event(
                            Some(nation),
                            format!("{cs}: Pionierbrücke errichtet!"),
                        );
                    }
                }
            }
            self.units[ui].order = UnitOrder::Idle;
            self.units[ui].player_override = false;
            self.units[ui].waypoints.clear();
        }

        // Apply deferred repaths (supporting optional lateral detour leg for Stage-2 unstuck).
        for (ui, goal, mode, via) in repaths {
            let start = [self.units[ui].pos[0], self.units[ui].pos[2]];
            let path = if let Some(detour_pt) = via {
                let mut leg1 = self.nav.find_path_mode(start, detour_pt, mode);
                let leg2 = self.nav.find_path_mode(detour_pt, goal, mode);
                if let (Some(&last1), Some(&first2)) = (leg1.last(), leg2.first()) {
                    if dist_xz(last1, first2) < 4.0 {
                        leg1.extend(leg2.into_iter().skip(1));
                    } else {
                        leg1.extend(leg2);
                    }
                } else {
                    leg1.extend(leg2);
                }
                leg1
            } else {
                self.nav.find_path_mode(start, goal, mode)
            };
            self.units[ui].waypoints = path;
        }

        // Complete minefield laying orders (cap 12 per nation).
        for (ui, target_xz) in mine_completions {
            let nation = self.units[ui].nation;
            if self.units[ui].mine_kits > 0 {
                let count_nat = self
                    .minefields
                    .iter()
                    .filter(|m| m.nation == nation)
                    .count();
                if count_nat < 12 {
                    self.units[ui].mine_kits -= 1;
                    let mid = self.next_mine_id;
                    self.next_mine_id += 1;
                    self.minefields.push(Minefield {
                        id: mid,
                        nation,
                        owner: self.owner_for_nation(nation),
                        center: target_xz,
                        radius_m: 26.0,
                        charges: 4,
                        spotted_by_enemy: false,
                        spotted_mask: 0,
                    });
                    self.log_event(
                        Some(nation),
                        "Panzerminenfeld verlegt!".to_string(),
                    );
                }
            }
            self.units[ui].order = UnitOrder::Idle;
            self.units[ui].player_override = false;
            self.units[ui].waypoints.clear();
        }

        // Complete garrison entries.
        for (ui, bi) in garrison_completions {
            let Some(b) = map.buildings.get(bi) else {
                continue;
            };
            let current = self
                .units
                .iter()
                .filter(|u| u.alive && u.garrisoned_building == Some(bi))
                .count();
            if current < b.max_garrison_squads.max(1) as usize {
                let u = &mut self.units[ui];
                u.garrisoned_building = Some(bi);
                u.pos = [b.pos[0], b.pos[1], b.pos[2]];
                u.vel = [0.0; 3];
                u.waypoints.clear();
                u.order = UnitOrder::Idle;
                u.player_override = false;
            } else {
                self.units[ui].order = UnitOrder::Idle;
                self.units[ui].player_override = false;
                self.units[ui].waypoints.clear();
            }
        }

        // Complete transport boarding.
        for (inf_id, trans_id) in mount_completions {
            let Some(ti) = self.find_unit_idx(trans_id) else {
                continue;
            };
            let cap = self.units[ti].archetype.can_transport_squads as usize;
            if self.units[ti].alive && self.units[ti].passengers.len() < cap {
                self.units[ti].passengers.push(inf_id);
                if let Some(inf) = self.find_unit_mut(inf_id) {
                    inf.loaded_in = Some(trans_id);
                    inf.vel = [0.0; 3];
                    inf.waypoints.clear();
                    inf.order = UnitOrder::Idle;
                    inf.player_override = false;
                }
            }
        }

        // Cleanly despawn exited CAS jets LAST so indices in repaths/garrison_completions stay valid.
        if !despawn_ids.is_empty() {
            for id in &despawn_ids {
                for p in &mut self.platoons {
                    p.unit_ids.retain(|uid| uid != id);
                }
                for tf in &mut self.taskforces {
                    tf.unit_ids.retain(|uid| uid != id);
                }
            }
            self.units.retain(|u| !despawn_ids.contains(&u.id));
        }
    }

    // -----------------------------------------------------------------------
    // Autonomous Targeting, Turret Tracking & Firing
    // -----------------------------------------------------------------------

    fn update_combat(&mut self, dt: f32, map: &MapData, building_grid: &BuildingGrid) {
        if self.prep_time_remaining > 0.0 {
            return;
        }
        let count = self.units.len();
        let player_nation = self.player_nation;
        let mut pending_shots: Vec<PendingShot> = Vec::new();

        for i in 0..count {
            if !self.units[i].alive
                || self.units[i].is_embarked()
                || (self.units[i].archetype.role.is_strike_aircraft()
                    && self.units[i].airstrike_stage > 0)
                || self.units[i].archetype.role.is_logistics()
                || self.units[i].archetype.role.is_bridge_layer()
            {
                continue;
            }
            let morale_state = self.units[i].morale_state();
            if morale_state == MoraleState::Panicked {
                continue;
            }

            let order = self.units[i].order;
            let my_pos = self.units[i].pos;
            let my_owner = self.units[i].owner;
            let my_nation = self.units[i].nation;
            let my_arch = self.units[i].archetype.clone();
            let turret_rate = my_arch.turret_rate_deg_s.to_radians();
            let tech_reload = self.tech_for_player(my_owner, my_nation).reload_mult();

            // Explicit FirePosition order (typically artillery smoke/HE).
            if let UnitOrder::FirePosition { target, smoke } = order {
                let d = dist_xz([my_pos[0], my_pos[2]], target);
                let aim_yaw = yaw_from_dir(target[0] - my_pos[0], target[1] - my_pos[2]);
                self.units[i].turret_yaw =
                    slew_angle(self.units[i].turret_yaw, aim_yaw, turret_rate * dt);

                if d >= my_arch.min_range_m
                    && d <= my_arch.weapon_range_m
                    && self.units[i].reload_timer <= 0.0
                    && self.units[i].ammo > 0
                    && angle_diff(self.units[i].turret_yaw, aim_yaw).abs() <= 0.32
                {
                    let kind = if smoke {
                        ProjectileKind::ArtillerySmoke
                    } else if my_arch.is_indirect {
                        ProjectileKind::ArtilleryHe
                    } else {
                        classify_primary_projectile(&my_arch)
                    };
                    let reload_mult = morale_reload_mult(morale_state) * tech_reload;
                    self.units[i].reload_timer = my_arch.reload_sec * reload_mult;
                    self.units[i].ammo = self.units[i].ammo.saturating_sub(1);
                    self.units[i].recoil = 1.0;
                    self.units[i].firing_reveal_timer = 4.0;
                    let tgt_y = sample_walkable_y(map, target[0], target[1]);
                    if kind == ProjectileKind::ArtilleryHe {
                        if self.is_multiplayer {
                            let shooter_team = self.player_team(my_owner);
                            let local_team = self.player_team(self.local_player_id);
                            let mut detecting_teams: Vec<u8> = Vec::new();
                            let mut first_detect_nation: Option<NationId> = None;
                            for p in &self.players {
                                if p.team != shooter_team && p.tech.has_precision_arty() {
                                    if !detecting_teams.contains(&p.team) {
                                        detecting_teams.push(p.team);
                                    }
                                    if first_detect_nation.is_none() {
                                        first_detect_nation = Some(p.nation);
                                    }
                                }
                            }
                            if !detecting_teams.is_empty() {
                                self.counter_battery_pings.push(CounterBatteryPing {
                                    pos: [my_pos[0], my_pos[1] + 4.0, my_pos[2]],
                                    nation: my_nation,
                                    owner: my_owner,
                                    timer: 16.0,
                                });
                                for &et in &detecting_teams {
                                    self.units[i].spotted_mask |= 1u8 << (et & 7);
                                }
                                if detecting_teams.contains(&local_team) {
                                    self.units[i].spotted_by_player =
                                        self.units[i].spotted_by_player.max(3.5);
                                }
                                self.log_event(
                                    first_detect_nation,
                                    "COBRA Gegenbatterie-Radar: Feindliche Artillerie geortet!"
                                        .to_string(),
                                );
                            }
                        } else {
                            let opp = self.enemy_nation_of(my_nation);
                            if self.tech_for(opp).has_precision_arty() {
                                self.counter_battery_pings.push(CounterBatteryPing {
                                    pos: [my_pos[0], my_pos[1] + 4.0, my_pos[2]],
                                    nation: my_nation,
                                    owner: self.units[i].owner,
                                    timer: 16.0,
                                });
                                if my_nation == player_nation {
                                    self.units[i].spotted_by_enemy =
                                        self.units[i].spotted_by_enemy.max(3.5);
                                } else {
                                    self.units[i].spotted_by_player =
                                        self.units[i].spotted_by_player.max(3.5);
                                }
                                self.log_event(
                                    Some(opp),
                                    "COBRA Gegenbatterie-Radar: Feindliche Artillerie geortet!"
                                        .to_string(),
                                );
                            }
                        }
                    }
                    pending_shots.push(PendingShot {
                        shooter_idx: i,
                        target_idx: None,
                        target_pos: [target[0], tgt_y, target[1]],
                        kind,
                        use_atgm: false,
                        morale_state,
                        ambush_bonus: false,
                    });
                }
                continue;
            }

            // Pick target: respect explicit AttackTarget if valid, else best spotted threat (respecting ROE!).
            let my_fire_rule = self.units[i].fire_rule;
            let my_spotted_by_enemy = if self.is_multiplayer {
                let my_team = self.player_team(my_owner);
                (self.units[i].spotted_mask & !(1u8 << (my_team & 7))) != 0
            } else {
                self.units[i].is_spotted_for(self.enemy_nation_of(my_nation), player_nation)
            };
            let mut chosen_idx: Option<usize> = None;
            let mut chosen_use_atgm = false;

            if let UnitOrder::AttackTarget { target: tid } = order {
                if let Some(ti) = self.find_unit_idx(tid) {
                    if let Some((use_atgm, _)) =
                        self.can_engage(i, ti, map, building_grid, my_nation, player_nation, true)
                    {
                        chosen_idx = Some(ti);
                        chosen_use_atgm = use_atgm;
                    }
                }
            }

            if chosen_idx.is_none() && my_fire_rule != FireRule::HoldFire {
                let mut best_score = f32::NEG_INFINITY;
                for ti in 0..count {
                    if ti == i {
                        continue;
                    }
                    let Some((use_atgm, dist)) =
                        self.can_engage(i, ti, map, building_grid, my_nation, player_nation, true)
                    else {
                        continue;
                    };
                    let t = &self.units[ti];
                    // Ambush ROE: hold fire until target is close (<= 62% range), flank/rear exposed, or we are already spotted!
                    if my_fire_rule == FireRule::Ambush && !my_spotted_by_enemy {
                        let eff_r = if use_atgm {
                            my_arch.secondary_atgm_range_m
                        } else {
                            my_arch.weapon_range_m
                        };
                        let to_shooter = [my_pos[0] - t.pos[0], my_pos[2] - t.pos[2]];
                        let arc = armor_arc(t.hull_yaw, to_shooter, false);
                        let flank_ok = matches!(arc, ArmorArc::Side | ArmorArc::Rear);
                        if dist > eff_r * 0.62 && !flank_ok {
                            continue;
                        }
                    }
                    let is_armored = t.archetype.armor.front_mm >= 40.0;
                    let is_air_tgt = t.archetype.role.is_air();
                    let mut score = 2000.0 - dist * 0.55;
                    if my_arch.can_target_air && is_air_tgt {
                        score += 1400.0;
                    } else if my_arch.role == UnitRole::MainBattleTank && is_armored {
                        score += 650.0;
                    } else if use_atgm && is_armored {
                        score += 550.0;
                    } else if !is_armored
                        && matches!(
                            my_arch.role,
                            UnitRole::InfantryFightingVehicle
                                | UnitRole::Recon
                                | UnitRole::LineInfantry
                        )
                    {
                        score += 300.0;
                    }
                    if t.hp_frac() < 0.45 {
                        score += 220.0;
                    }
                    if score > best_score {
                        best_score = score;
                        chosen_idx = Some(ti);
                        chosen_use_atgm = use_atgm;
                    }
                }
            }

            self.units[i].current_target = chosen_idx.map(|ti| self.units[ti].id);
            let Some(ti) = chosen_idx else {
                continue;
            };

            let t_pos = self.units[ti].pos;
            let t_vel = self.units[ti].vel;
            let t_is_air = self.units[ti].archetype.role.is_air();
            let aim_h_track = if t_is_air { 0.5 } else { 1.4 };
            let track_pos = if my_arch.role == UnitRole::AirDefense || t_is_air {
                compute_lead_pos(
                    [my_pos[0], my_pos[1] + 2.15, my_pos[2]],
                    [t_pos[0], t_pos[1] + aim_h_track, t_pos[2]],
                    t_vel,
                    860.0,
                    1.0,
                )
            } else {
                t_pos
            };
            let aim_yaw = yaw_from_dir(track_pos[0] - my_pos[0], track_pos[2] - my_pos[2]);
            self.units[i].turret_yaw =
                slew_angle(self.units[i].turret_yaw, aim_yaw, turret_rate * dt);

            let aligned = angle_diff(self.units[i].turret_yaw, aim_yaw).abs() <= 0.19;
            if !aligned {
                continue;
            }

            let d = dist_xz_3d(my_pos, t_pos);
            let reload_mult = morale_reload_mult(morale_state) * tech_reload;
            let aa_mult = if t_is_air {
                self.tech_for_player(my_owner, my_nation).aa_mult()
            } else {
                1.0
            };
            let ambush_bonus = !my_spotted_by_enemy && !t_is_air;

            if chosen_use_atgm
                && self.units[i].atgm_ammo > 0
                && self.units[i].atgm_reload_timer <= 0.0
                && d <= my_arch.secondary_atgm_range_m * aa_mult
                && d >= 60.0
            {
                let is_int = my_arch.role.is_interceptor() && t_is_air;
                let is_strike_cas = my_arch.role.is_strike_aircraft() && !t_is_air;
                let is_sam = my_arch.role == UnitRole::AirDefense && t_is_air;
                let shot_kind = if is_int {
                    ProjectileKind::AamMissile
                } else if is_sam {
                    ProjectileKind::SamMissile
                } else if is_strike_cas {
                    ProjectileKind::BombCluster
                } else {
                    ProjectileKind::Atgm
                };
                self.units[i].atgm_ammo -= 1;
                let sam_cd = if is_int {
                    3.2
                } else if is_sam && self.tech_for_player(my_owner, my_nation).has_aa_net() {
                    3.6
                } else if is_sam {
                    5.0
                } else {
                    8.5
                };
                self.units[i].atgm_reload_timer = sam_cd * reload_mult;
                self.units[i].recoil = 0.65;
                self.units[i].firing_reveal_timer = 4.5;
                let aim_h = if t_is_air { 0.5 } else { 1.5 };
                pending_shots.push(PendingShot {
                    shooter_idx: i,
                    target_idx: Some(ti),
                    target_pos: [t_pos[0], t_pos[1] + aim_h, t_pos[2]],
                    kind: shot_kind,
                    use_atgm: true,
                    morale_state,
                    ambush_bonus,
                });
            } else if self.units[i].reload_timer <= 0.0
                && self.units[i].ammo > 0
                && d <= my_arch.weapon_range_m * aa_mult
                && d >= my_arch.min_range_m
            {
                self.units[i].reload_timer = my_arch.reload_sec * reload_mult;
                self.units[i].ammo = self.units[i].ammo.saturating_sub(1);
                self.units[i].recoil = 1.0;
                self.units[i].firing_reveal_timer = 3.5;
                let aim_h = if t_is_air { 0.5 } else { 1.4 };
                pending_shots.push(PendingShot {
                    shooter_idx: i,
                    target_idx: Some(ti),
                    target_pos: [t_pos[0], t_pos[1] + aim_h, t_pos[2]],
                    kind: classify_primary_projectile(&my_arch),
                    use_atgm: false,
                    morale_state,
                    ambush_bonus,
                });
            }
        }

        for shot in pending_shots {
            self.spawn_projectile(shot, map);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn can_engage(
        &self,
        si: usize,
        ti: usize,
        map: &MapData,
        building_grid: &BuildingGrid,
        my_nation: NationId,
        player_nation: NationId,
        require_spotted: bool,
    ) -> Option<(bool, f32)> {
        let s = &self.units[si];
        let t = &self.units[ti];
        if !t.alive || t.is_embarked() || !self.are_enemies(s.owner, t.owner) {
            return None;
        }
        let d = dist_xz_3d(s.pos, t.pos);
        let spotted_ok = if self.is_multiplayer {
            t.is_spotted_for_team(self.player_team(s.owner), self.player_team(t.owner))
        } else {
            t.is_spotted_for(my_nation, player_nation)
        };
        if require_spotted && !spotted_ok && d > 110.0 {
            return None;
        }
        let arch = &s.archetype;
        let t_is_air = t.archetype.role.is_air();
        let s_is_owned_jet = arch.role.is_aircraft() && s.airstrike_stage == 0;
        if s_is_owned_jet {
            match s.jet_mission {
                JetMission::AirSuperiority => {
                    if !t_is_air {
                        return None;
                    }
                }
                JetMission::CloseAirSupport => {
                    // CAS engages ground targets aggressively and air targets for self-defense.
                }
                JetMission::ReconSweep | JetMission::ReturnToBase => {
                    // Self-defense only against air threats.
                    if !t_is_air {
                        return None;
                    }
                }
            }
        } else if arch.role.is_interceptor() && !t_is_air {
            return None;
        }
        if t_is_air && !arch.can_target_air {
            return None;
        }
        let s_in_water = s.archetype.is_amphibious
            && map.river_enabled
            && is_on_any_bridge_deck(map, &self.temp_bridges, s.pos[0], s.pos[2]).is_none()
            && map.sample_height(s.pos[0], s.pos[2]) < map.water_level - 0.1;
        let aa_mult = if t_is_air {
            self.tech_for_player(s.owner, my_nation).aa_mult()
        } else {
            1.0
        };
        let is_armored = t.archetype.armor.front_mm >= 40.0;
        let atgm_min_r = if s_is_owned_jet {
            180.0
        } else {
            60.0
        };
        let atgm_ready = !s_in_water
            && s.atgm_ammo > 0
            && s.atgm_reload_timer <= 0.0
            && arch.secondary_atgm_range_m > 0.0
            && d <= arch.secondary_atgm_range_m * aa_mult
            && d >= atgm_min_r
            && if arch.role == UnitRole::AirDefense {
                t_is_air
            } else if s_is_owned_jet {
                if s.jet_mission == JetMission::CloseAirSupport && !t_is_air {
                    true
                } else {
                    t_is_air && arch.role.is_interceptor()
                }
            } else {
                !t_is_air
                    && is_armored
                    && (arch.secondary_atgm_pen_mm > arch.penetration_mm * 1.15
                        || d > arch.weapon_range_m)
            };

        let primary_ready = s.ammo > 0
            && d >= arch.min_range_m
            && d <= arch.weapon_range_m * aa_mult;

        if !atgm_ready && !primary_ready {
            return None;
        }

        if !arch.is_indirect {
            let s_eye = unit_eye_pos(s, t.pos, map);
            let t_eye = unit_eye_pos(t, s.pos, map);
            if self.is_blocked_by_smoke(s_eye, t_eye) {
                return None;
            }
            match check_los_damaged(map, building_grid, &self.building_hp, s_eye, t_eye) {
                LosResult::Blocked => return None,
                LosResult::Obscured(vis) => {
                    if vis < 0.28 {
                        return None;
                    }
                    if vis < 0.80 {
                        let eff_scale = (0.50 + 0.50 * vis).clamp(0.60, 1.0);
                        let max_r =
                            arch.weapon_range_m.max(arch.secondary_atgm_range_m) * aa_mult;
                        if d > max_r * eff_scale {
                            return None;
                        }
                    }
                }
                LosResult::Clear => {}
            }
        }

        Some((atgm_ready, d))
    }

    fn spawn_projectile(&mut self, shot: PendingShot, map: &MapData) {
        let s = &self.units[shot.shooter_idx];
        let shooter_id = s.id;
        let shooter_owner = s.owner;
        let shooter_nation = s.nation;
        let tech_pen = self.tech_for_player(shooter_owner, shooter_nation).pen_mult();
        let arch = &s.archetype;
        let barrel_h = if arch.role.is_infantry() {
            1.35
        } else if arch.role.is_air() {
            -0.6
        } else {
            2.15
        };
        let barrel_fwd = if arch.role.is_infantry() {
            0.9
        } else if arch.role.is_aircraft() {
            0.0
        } else {
            3.4
        };
        let muzzle = [
            s.pos[0] + s.turret_yaw.sin() * barrel_fwd,
            s.pos[1] + barrel_h,
            s.pos[2] + s.turret_yaw.cos() * barrel_fwd,
        ];

        let mut target = shot.target_pos;
        // Predictive velocity lead for AA flak and direct-fire weapons vs moving targets!
        if let Some(ti) = shot.target_idx {
            let t_vel = self.units[ti].vel;
            let (lead_speed, lead_factor) = match shot.kind {
                ProjectileKind::AaTracer => (860.0f32, 1.0f32),
                ProjectileKind::Apfsds => (arch.projectile_speed_mps.max(300.0), 0.85),
                ProjectileKind::Autocannon => (arch.projectile_speed_mps.max(220.0), 0.85),
                _ => (0.0, 0.0),
            };
            if lead_factor > 0.0 {
                target = compute_lead_pos(muzzle, target, t_vel, lead_speed, lead_factor);
            }
        }

        let dx_base = target[0] - muzzle[0];
        let dz_base = target[2] - muzzle[2];
        let dist = (dx_base * dx_base + dz_base * dz_base).sqrt().max(1.0);

        // Apply dispersion based on weapon type, accuracy, movement, ambush bonus, and morale.
        let moving = (s.vel[0] * s.vel[0] + s.vel[2] * s.vel[2]).sqrt() > 1.0;
        let morale_acc = match shot.morale_state {
            MoraleState::Steady => 1.0,
            MoraleState::Shaken => 0.85,
            MoraleState::Pinned => 0.45,
            MoraleState::Panicked => 0.25,
        };
        let ambush_acc = if shot.ambush_bonus { 1.25 } else { 1.0 };
        let s_swimming = arch.is_amphibious
            && map.river_enabled
            && is_on_any_bridge_deck(map, &self.temp_bridges, s.pos[0], s.pos[2]).is_none()
            && map.sample_height(s.pos[0], s.pos[2]) < map.water_level - 0.1;
        let eff_acc = (arch.accuracy_base
            * morale_acc
            * ambush_acc
            * if moving { 0.85 } else { 1.0 }
            * if s_swimming { 0.65 } else { 1.0 })
            .clamp(0.15, 0.99);

        let disp_r = match shot.kind {
            ProjectileKind::ArtilleryHe => (24.0 + dist * 0.022) * (1.2 - eff_acc * 0.5),
            ProjectileKind::ArtillerySmoke => (16.0 + dist * 0.014) * (1.2 - eff_acc * 0.4),
            ProjectileKind::Atgm => 0.6,
            ProjectileKind::SamMissile => 1.2,
            ProjectileKind::AamMissile => 0.8,
            ProjectileKind::BombCluster => 22.0,
            ProjectileKind::Apfsds => dist * 0.008 * (1.3 - eff_acc),
            ProjectileKind::Autocannon => dist * 0.018 * (1.3 - eff_acc),
            ProjectileKind::AaTracer => {
                // Deadly tight dispersion at close range (< 900m), gently loosening by 2500m.
                let t_r = ((dist - 900.0) / 1600.0).clamp(0.0, 1.0);
                let factor = 0.0045 + t_r * (0.011 - 0.0045);
                dist * factor * (1.25 - eff_acc)
            }
            ProjectileKind::SmallArms => dist * 0.025 * (1.3 - eff_acc),
        };
        let ang = self.rng.range_f32(0.0, 2.0 * PI);
        let rad = self.rng.next_f32().sqrt() * disp_r;
        target[0] += ang.cos() * rad;
        target[2] += ang.sin() * rad;
        if matches!(
            shot.kind,
            ProjectileKind::ArtilleryHe
                | ProjectileKind::ArtillerySmoke
                | ProjectileKind::BombCluster
        ) {
            target[1] = sample_walkable_y(map, target[0], target[2]);
        }

        let dx = target[0] - muzzle[0];
        let dy = target[1] - muzzle[1];
        let dz = target[2] - muzzle[2];
        let horiz = (dx * dx + dz * dz).sqrt().max(1.0);

        let (vel, gravity, max_age) = match shot.kind {
            ProjectileKind::Atgm => {
                let speed = 165.0f32;
                let tot = (dx * dx + dy * dy + dz * dz).sqrt().max(1.0);
                (
                    [dx / tot * speed, dy / tot * speed, dz / tot * speed],
                    0.0,
                    (tot / speed) + 4.5,
                )
            }
            ProjectileKind::SamMissile => {
                let speed = 310.0f32;
                let tot = (dx * dx + dy * dy + dz * dz).sqrt().max(1.0);
                (
                    [dx / tot * speed, dy / tot * speed, dz / tot * speed],
                    0.0,
                    (tot / speed) + 5.0,
                )
            }
            ProjectileKind::AamMissile => {
                let speed = 480.0f32;
                let tot = (dx * dx + dy * dy + dz * dz).sqrt().max(1.0);
                (
                    [dx / tot * speed, dy / tot * speed, dz / tot * speed],
                    0.0,
                    (tot / speed) + 5.5,
                )
            }
            ProjectileKind::BombCluster => {
                let g = 38.0f32;
                let drop_h = (muzzle[1] - target[1]).max(20.0);
                let flight_t = ((2.0 * drop_h) / g).sqrt().clamp(1.2, 4.5);
                (
                    [
                        dx / flight_t,
                        (dy + 0.5 * g * flight_t * flight_t) / flight_t,
                        dz / flight_t,
                    ],
                    g,
                    flight_t + 3.0,
                )
            }
            ProjectileKind::ArtilleryHe | ProjectileKind::ArtillerySmoke => {
                let speed_h = arch.projectile_speed_mps.max(150.0);
                let flight_t = (horiz / speed_h).clamp(3.0, 9.5);
                let g = 38.0f32;
                (
                    [
                        dx / flight_t,
                        (dy + 0.5 * g * flight_t * flight_t) / flight_t,
                        dz / flight_t,
                    ],
                    g,
                    flight_t + 3.0,
                )
            }
            ProjectileKind::Apfsds => {
                let speed = arch.projectile_speed_mps.max(300.0);
                let flight_t = (horiz / speed).max(0.05);
                let g = 3.0f32;
                (
                    [
                        dx / flight_t,
                        (dy + 0.5 * g * flight_t * flight_t) / flight_t,
                        dz / flight_t,
                    ],
                    g,
                    flight_t + 1.0,
                )
            }
            ProjectileKind::AaTracer => {
                let speed = 860.0f32;
                let tot = (dx * dx + dy * dy + dz * dz).sqrt().max(1.0);
                let flight_t = (tot / speed).max(0.04);
                let g = 1.2f32;
                (
                    [
                        dx / flight_t,
                        (dy + 0.5 * g * flight_t * flight_t) / flight_t,
                        dz / flight_t,
                    ],
                    g,
                    flight_t + 0.8,
                )
            }
            ProjectileKind::Autocannon | ProjectileKind::SmallArms => {
                let speed = arch.projectile_speed_mps.max(200.0);
                let flight_t = (horiz / speed).max(0.05);
                let g = 6.0f32;
                (
                    [
                        dx / flight_t,
                        (dy + 0.5 * g * flight_t * flight_t) / flight_t,
                        dz / flight_t,
                    ],
                    g,
                    flight_t + 1.0,
                )
            }
        };

        let (raw_pen_mm, damage_ap, damage_he, he_radius_m, suppression) =
            if shot.kind == ProjectileKind::AamMissile {
                (180.0, 58.0, 32.0, 12.0, 34.0)
            } else if shot.kind == ProjectileKind::SamMissile {
                (160.0, 48.0, 30.0, 10.0, 28.0)
            } else if shot.use_atgm {
                (arch.secondary_atgm_pen_mm, 48.0, 14.0, 5.5, 24.0)
            } else if shot.kind == ProjectileKind::ArtillerySmoke {
                (0.0, 0.0, 0.0, 0.0, 4.0)
            } else {
                (
                    arch.penetration_mm,
                    arch.damage_ap,
                    arch.damage_he,
                    arch.he_radius_m,
                    arch.suppression_power,
                )
            };
        let has_ambush_camo = self.tech_for_player(shooter_owner, shooter_nation).has_ambush_camo();
        let ambush_pen_mult = if shot.ambush_bonus {
            if has_ambush_camo { 1.35 } else { 1.15 }
        } else {
            1.0
        };
        let ambush_sup_mult = if shot.ambush_bonus {
            if has_ambush_camo { 2.0 } else { 1.6 }
        } else {
            1.0
        };
        let pen_mm = if shot.kind == ProjectileKind::ArtillerySmoke {
            0.0
        } else {
            raw_pen_mm * tech_pen * ambush_pen_mult
        };
        let suppression = suppression * ambush_sup_mult;

        let flash_r = match shot.kind {
            ProjectileKind::ArtilleryHe | ProjectileKind::ArtillerySmoke => 4.2,
            ProjectileKind::Apfsds | ProjectileKind::AamMissile => 2.8,
            ProjectileKind::SamMissile => 2.5,
            ProjectileKind::Atgm => 2.0,
            ProjectileKind::Autocannon => 1.3,
            ProjectileKind::AaTracer => 1.2,
            ProjectileKind::SmallArms => 0.7,
            ProjectileKind::BombCluster => 0.0,
        };
        if flash_r > 0.0 {
            self.explosions.push(ExplosionEvent {
                pos: muzzle,
                radius_m: flash_r,
                age: 0.0,
                duration: 0.22,
                kind: ExplosionKind::MuzzleFlash,
            });
        }

        // Direct-fire muzzle-flash reveal so victims are not shot by invisible ghosts.
        if matches!(
            shot.kind,
            ProjectileKind::Apfsds
                | ProjectileKind::Atgm
                | ProjectileKind::Autocannon
                | ProjectileKind::SmallArms
                | ProjectileKind::AaTracer
                | ProjectileKind::SamMissile
        ) {
            if let Some(ti) = shot.target_idx
                && ti < self.units.len()
                && !self.is_blocked_by_smoke(muzzle, target)
            {
                let victim_owner = self.units[ti].owner;
                let victim_nation = self.units[ti].nation;
                let victim_team = self.player_team(victim_owner);
                let shooter_pos = self.units[shot.shooter_idx].pos;
                let flash_range = if self.units[shot.shooter_idx].archetype.role.is_infantry() {
                    650.0
                } else {
                    2200.0
                };
                let d_st = dist_xz_3d(shooter_pos, self.units[ti].pos);
                let local_team = self.player_team(self.local_player_id);
                if d_st <= flash_range {
                    let su = &mut self.units[shot.shooter_idx];
                    let v_bit = 1u8 << (victim_team & 7);
                    su.spotted_mask |= v_bit;
                    su.spotted_timers[(victim_team as usize) % MAX_PLAYERS] =
                        su.spotted_timers[(victim_team as usize) % MAX_PLAYERS].max(2.2);
                    if victim_team == local_team {
                        su.spotted_by_player = su.spotted_by_player.max(2.2);
                        su.last_known_pos = None;
                        su.last_known_timer = 0.0;
                    } else if !self.is_multiplayer && victim_nation != self.player_nation {
                        su.spotted_by_enemy = su.spotted_by_enemy.max(2.2);
                    }
                } else if victim_team == local_team {
                    let su = &mut self.units[shot.shooter_idx];
                    if su.spotted_by_player <= 0.0 {
                        su.last_known_pos = Some(shooter_pos);
                        su.last_known_timer = su.last_known_timer.max(14.0);
                    }
                }
            }
        }

        let id = self.alloc_proj_id();
        self.projectiles.push(Projectile {
            id,
            pos: muzzle,
            prev_pos: muzzle,
            vel,
            gravity,
            target_pos: target,
            shooter_id,
            nation: shooter_nation,
            owner: self.units[shot.shooter_idx].owner,
            target_unit: shot.target_idx.map(|ti| self.units[ti].id),
            kind: shot.kind,
            pen_mm,
            damage_ap,
            damage_he,
            he_radius_m,
            suppression,
            age: 0.0,
            max_age,
        });
        self.stats.shots_fired += 1;
    }

    // -----------------------------------------------------------------------
    // Projectile Flight & Impact Resolution
    // -----------------------------------------------------------------------

    fn update_projectiles(&mut self, dt: f32, map: &MapData) {
        let mut remaining = Vec::with_capacity(self.projectiles.len());
        let mut impacts: Vec<(Projectile, [f32; 3], Option<UnitId>)> = Vec::new();

        let projs = std::mem::take(&mut self.projectiles);
        for mut p in projs {
            p.prev_pos = p.pos;
            p.age += dt;

            // Gentle ATGM & responsive SAM/AAM mid-course guidance toward target unit.
            if matches!(
                p.kind,
                ProjectileKind::Atgm | ProjectileKind::SamMissile | ProjectileKind::AamMissile
            ) {
                if let Some(tid) = p.target_unit {
                    if let Some(t) = self.find_unit(tid) {
                        if t.alive && !t.is_embarked() {
                            let aim_h = if t.archetype.role.is_air() { 0.5 } else { 1.4 };
                            let tx = t.pos[0] - p.pos[0];
                            let ty = (t.pos[1] + aim_h) - p.pos[1];
                            let tz = t.pos[2] - p.pos[2];
                            let td = (tx * tx + ty * ty + tz * tz).sqrt().max(0.1);
                            let min_spd = match p.kind {
                                ProjectileKind::AamMissile => 420.0,
                                ProjectileKind::SamMissile => 280.0,
                                _ => 140.0,
                            };
                            let speed = (p.vel[0] * p.vel[0] + p.vel[1] * p.vel[1] + p.vel[2] * p.vel[2])
                                .sqrt()
                                .max(min_spd);
                            let dx = tx / td * speed;
                            let dy = ty / td * speed;
                            let dz = tz / td * speed;
                            let gain = match p.kind {
                                ProjectileKind::AamMissile => 14.0,
                                ProjectileKind::SamMissile => 11.0,
                                _ => 6.0,
                            };
                            let blend = (dt * gain).clamp(0.0, 1.0);
                            p.vel[0] += (dx - p.vel[0]) * blend;
                            p.vel[1] += (dy - p.vel[1]) * blend;
                            p.vel[2] += (dz - p.vel[2]) * blend;
                            p.target_pos = [t.pos[0], t.pos[1] + aim_h, t.pos[2]];
                        }
                    }
                }
            }

            p.vel[1] -= p.gravity * dt;
            p.pos[0] += p.vel[0] * dt;
            p.pos[1] += p.vel[1] * dt;
            p.pos[2] += p.vel[2] * dt;

            // APS Hard-Kill Intercept against incoming ATGMs!
            if p.kind == ProjectileKind::Atgm {
                let mut aps_hit: Option<(usize, String, NationId, [f32; 3])> = None;
                for (ui, u) in self.units.iter().enumerate() {
                    if !u.alive
                        || u.is_embarked()
                        || !self.are_enemies(p.owner, u.owner)
                        || u.aps_charges == 0
                        || u.aps_cooldown > 0.0
                    {
                        continue;
                    }
                    let center = [u.pos[0], u.pos[1] + 1.8, u.pos[2]];
                    if segment_hits_sphere(p.prev_pos, p.pos, center, 16.0).is_some() {
                        aps_hit = Some((ui, u.callsign.clone(), u.nation, p.pos));
                        break;
                    }
                }
                if let Some((ui, cs, nat, ipos)) = aps_hit {
                    self.units[ui].aps_charges = self.units[ui].aps_charges.saturating_sub(1);
                    self.units[ui].aps_cooldown = 3.5;
                    self.explosions.push(ExplosionEvent {
                        pos: ipos,
                        radius_m: 5.5,
                        age: 0.0,
                        duration: 0.45,
                        kind: ExplosionKind::ApsIntercept,
                    });
                    self.log_event(Some(nat), format!("{cs} APS fängt PALR ab!"));
                    continue;
                }
            }

            // Check direct unit intersection along segment [prev_pos, pos] (with AaTracer proximity airburst!).
            let shooter_aa_net = self.tech_for_player(p.owner, p.nation).has_aa_net();
            let mut hit_unit: Option<(UnitId, f32, [f32; 3])> = None;
            if p.kind != ProjectileKind::ArtillerySmoke {
                for u in &self.units {
                    if !u.alive || u.is_embarked() || !self.are_enemies(p.owner, u.owner) {
                        continue;
                    }
                    let u_air = u.archetype.role.is_air();
                    if p.kind == ProjectileKind::BombCluster && (u_air || p.age < 0.25) {
                        continue;
                    }
                    let rad = if p.kind == ProjectileKind::AaTracer && u_air {
                        if shooter_aa_net { 14.5 } else { 8.5 }
                    } else if p.kind == ProjectileKind::AamMissile && u_air {
                        12.0
                    } else if p.kind == ProjectileKind::SamMissile && u_air {
                        10.5
                    } else if u_air {
                        5.2
                    } else if u.archetype.role.is_infantry() {
                        2.3
                    } else {
                        3.5
                    };
                    let cy = if u_air { u.pos[1] + 0.5 } else { u.pos[1] + 1.4 };
                    let center = [u.pos[0], cy, u.pos[2]];
                    if let Some(t) = segment_hits_sphere(p.prev_pos, p.pos, center, rad) {
                        if hit_unit.map_or(true, |(_, bt, _)| t < bt) {
                            let hp = [
                                p.prev_pos[0] + (p.pos[0] - p.prev_pos[0]) * t,
                                p.prev_pos[1] + (p.pos[1] - p.prev_pos[1]) * t,
                                p.prev_pos[2] + (p.pos[2] - p.prev_pos[2]) * t,
                            ];
                            hit_unit = Some((u.id, t, hp));
                        }
                    }
                }
            }

            if let Some((uid, _, hit_pos)) = hit_unit {
                impacts.push((p, hit_pos, Some(uid)));
                continue;
            }

            // Building hit (ignore shooter's own garrisoned building & collapsed rubble).
            let shooter_garr = self
                .find_unit(p.shooter_id)
                .and_then(|s| s.garrisoned_building);
            let mut hit_building: Option<usize> = None;
            if p.age > 0.08 && !map.buildings.is_empty() {
                for (bi, b) in map.buildings.iter().enumerate() {
                    if shooter_garr == Some(bi)
                        || self.building_hp.get(bi).copied().unwrap_or(1.0) <= 0.0
                    {
                        continue;
                    }
                    if point_in_building_3d(b, p.pos[0], p.pos[1], p.pos[2]) {
                        hit_building = Some(bi);
                        break;
                    }
                }
            }
            if let Some(bi) = hit_building {
                let hit_pos = p.pos;
                let b_dmg = match p.kind {
                    ProjectileKind::BombCluster => 95.0,
                    ProjectileKind::ArtilleryHe => 65.0,
                    ProjectileKind::Apfsds => 30.0,
                    ProjectileKind::Atgm => 40.0,
                    _ => 8.0,
                };
                self.damage_building(bi, b_dmg, map);
                impacts.push((p, hit_pos, None));
                continue;
            }

            // Terrain hit / out-of-bounds / expiry.
            let ground_y = map.sample_height(p.pos[0], p.pos[2]);
            if p.age > 0.12 && p.pos[1] <= ground_y {
                let hit_pos = [p.pos[0], ground_y, p.pos[2]];
                impacts.push((p, hit_pos, None));
                continue;
            }
            if p.age >= p.max_age
                || p.pos[0] < -200.0
                || p.pos[2] < -200.0
                || p.pos[0] > map.size_m + 200.0
                || p.pos[2] > map.size_m + 200.0
            {
                if matches!(
                    p.kind,
                    ProjectileKind::ArtilleryHe
                        | ProjectileKind::ArtillerySmoke
                        | ProjectileKind::BombCluster
                ) {
                    let hit_pos = [p.pos[0], ground_y, p.pos[2]];
                    impacts.push((p, hit_pos, None));
                }
                continue;
            }

            remaining.push(p);
        }

        self.projectiles = remaining;
        for (p, hit_pos, direct_target) in impacts {
            self.resolve_impact(&p, hit_pos, direct_target, map);
        }
    }

    pub fn resolve_impact(
        &mut self,
        proj: &Projectile,
        hit_pos: [f32; 3],
        direct_target: Option<UnitId>,
        map: &MapData,
    ) {
        if proj.kind == ProjectileKind::ArtillerySmoke {
            let y = sample_walkable_y(map, hit_pos[0], hit_pos[2]);
            self.smoke_clouds.push(SmokeCloud {
                pos: [hit_pos[0], y + 2.2, hit_pos[2]],
                radius_m: 6.0,
                max_radius_m: 44.0,
                age: 0.0,
                duration: 30.0,
            });
            return;
        }

        let mut killed_units: Vec<(usize, UnitId, NationId)> = Vec::new();
        let mut direct_hit_info: Option<(UnitId, f32, ArmorArc)> = None;
        let is_top_attack =
            matches!(proj.kind, ProjectileKind::ArtilleryHe | ProjectileKind::BombCluster);

        // Direct armor / HP hit resolution.
        if let Some(tid) = direct_target {
            if let Some(ti) = self.find_unit_idx(tid) {
                let target_alive = self.units[ti].alive;
                if target_alive {
                    // Decoy flare countermeasure for air units against incoming SAM/AAM missiles.
                    // Radar-guided AA cannon tracers (AaTracer) ignore flares!
                    if self.units[ti].archetype.role.is_air()
                        && self.units[ti].flares > 0
                        && matches!(proj.kind, ProjectileKind::SamMissile | ProjectileKind::AamMissile)
                    {
                        let dodge_p = if proj.kind == ProjectileKind::AamMissile {
                            0.35
                        } else {
                            0.40
                        };
                        let fpos = [
                            self.units[ti].pos[0],
                            self.units[ti].pos[1] - 1.5,
                            self.units[ti].pos[2],
                        ];
                        self.units[ti].flares = self.units[ti].flares.saturating_sub(1);
                        self.explosions.push(ExplosionEvent {
                            pos: fpos,
                            radius_m: 6.5,
                            age: 0.0,
                            duration: 1.15,
                            kind: ExplosionKind::MuzzleFlash,
                        });
                        if self.rng.chance(dodge_p) {
                            return;
                        }
                    }

                    let shooter_pos = self
                        .find_unit(proj.shooter_id)
                        .map(|s| s.pos)
                        .unwrap_or([
                            hit_pos[0] - proj.vel[0],
                            hit_pos[1] - proj.vel[1],
                            hit_pos[2] - proj.vel[2],
                        ]);
                    let travel_dist = dist_xz_3d(shooter_pos, self.units[ti].pos);
                    let to_shooter = [-proj.vel[0], -proj.vel[2]];
                    let arc = armor_arc(self.units[ti].hull_yaw, to_shooter, is_top_attack);
                    direct_hit_info = Some((tid, travel_dist, arc));
                    let armor = self.units[ti].archetype.armor;
                    let armor_mult = self
                        .tech_for_player(self.units[ti].owner, self.units[ti].nation)
                        .armor_mult();
                    let steep_dive = proj.kind == ProjectileKind::Atgm
                        && proj.vel[1] < -12.0
                        && (-proj.vel[1]) > (proj.vel[0].hypot(proj.vel[2]) * 0.12);
                    let mut base_armor_mm = match arc {
                        ArmorArc::Front => armor.front_mm,
                        ArmorArc::Side => armor.side_mm,
                        ArmorArc::Rear => armor.rear_mm,
                        ArmorArc::Top => armor.top_mm,
                    } * armor_mult;
                    if steep_dive && arc == ArmorArc::Front {
                        base_armor_mm *= 0.70;
                    }

                    // Kinetic shells lose penetration slightly over distance; HEAT/ATGM/SAM keeps full pen.
                    let range_pen_scale = match proj.kind {
                        ProjectileKind::Apfsds
                        | ProjectileKind::Autocannon
                        | ProjectileKind::AaTracer => {
                            (1.0 - 0.18 * (travel_dist / 2500.0)).clamp(0.65, 1.0)
                        }
                        _ => 1.0,
                    };
                    let eff_pen = proj.pen_mm * range_pen_scale;
                    let is_garrisoned = self.units[ti].garrisoned_building.is_some();
                    let gar_dmg_mult = if is_garrisoned { 0.40 } else { 1.0 };
                    let gar_sup_mult = if is_garrisoned { 0.45 } else { 1.0 };

                    let (damage, supp, exp_kind) = if base_armor_mm <= 1.0 {
                        (
                            proj.damage_he.max(proj.damage_ap * 0.35),
                            proj.suppression,
                            ExplosionKind::ArmorPenetration,
                        )
                    } else if eff_pen < base_armor_mm * 0.75 {
                        (0.0, proj.suppression * 0.45, ExplosionKind::ArmorRicochet)
                    } else if eff_pen < base_armor_mm {
                        let t = ((eff_pen / base_armor_mm - 0.75) / 0.25).clamp(0.0, 1.0);
                        let ricochet_chance = 0.55 * (1.0 - t);
                        if self.rng.chance(ricochet_chance) {
                            (0.0, proj.suppression * 0.50, ExplosionKind::ArmorRicochet)
                        } else {
                            (
                                proj.damage_ap * (0.28 + 0.52 * t),
                                proj.suppression * 0.85,
                                ExplosionKind::ArmorPenetration,
                            )
                        }
                    } else {
                        let overmatch = ((eff_pen - base_armor_mm) / (base_armor_mm + 100.0)).min(0.35);
                        (
                            proj.damage_ap * (1.0 + overmatch),
                            proj.suppression,
                            ExplosionKind::ArmorPenetration,
                        )
                    };

                    let airburst_mult = if proj.kind == ProjectileKind::AaTracer
                        && self.units[ti].archetype.role.is_air()
                        && self.tech_for_player(proj.owner, proj.nation).has_aa_net()
                    {
                        1.20
                    } else {
                        1.0
                    };
                    let final_dmg = damage * gar_dmg_mult * airburst_mult;
                    let (auto_smoke_id, auto_smoke_check) = {
                        let u = &mut self.units[ti];
                        u.hp = (u.hp - final_dmg).max(0.0);
                        u.morale = (u.morale - supp * gar_sup_mult).max(0.0);
                        u.hit_flash = 0.35;
                        u.combat_repair_delay = 8.0;
                        let trigger = u.alive
                            && u.hp > 0.0
                            && u.hp_frac() < 0.40
                            && u.smoke_charges > 0
                            && u.auto_smoke_cooldown <= 0.0
                            && !u.archetype.role.is_air()
                            && !u.archetype.role.is_infantry();
                        if trigger {
                            u.auto_smoke_cooldown = 25.0;
                        }
                        (u.id, (trigger, u.owner, u.nation))
                    };
                    if auto_smoke_check.0
                        && self
                            .tech_for_player(auto_smoke_check.1, auto_smoke_check.2)
                            .has_aps()
                    {
                        self.issue_pop_smoke(&[auto_smoke_id]);
                    }

                    let radius = if exp_kind == ExplosionKind::ArmorRicochet {
                        1.8
                    } else {
                        3.2
                    };
                    self.explosions.push(ExplosionEvent {
                        pos: hit_pos,
                        radius_m: radius,
                        age: 0.0,
                        duration: if exp_kind == ExplosionKind::ArmorRicochet {
                            0.45
                        } else {
                            0.7
                        },
                        kind: exp_kind,
                    });

                    if self.units[ti].hp <= 0.0 {
                        killed_units.push((ti, self.units[ti].id, self.units[ti].nation));
                    }
                }
            }
        }

        // HE splash damage & suppression.
        if proj.he_radius_m > 0.0 && (proj.damage_he > 0.0 || proj.suppression > 0.0) {
            if direct_target.is_none()
                || matches!(proj.kind, ProjectileKind::ArtilleryHe | ProjectileKind::BombCluster)
            {
                let vis_r = match proj.kind {
                    ProjectileKind::BombCluster => (proj.he_radius_m * 0.52).clamp(10.0, 22.0),
                    ProjectileKind::ArtilleryHe => (proj.he_radius_m * 0.48).clamp(7.0, 19.0),
                    _ => (proj.he_radius_m * 0.55).clamp(2.2, 6.5),
                };
                self.explosions.push(ExplosionEvent {
                    pos: hit_pos,
                    radius_m: vis_r,
                    age: 0.0,
                    duration: match proj.kind {
                        ProjectileKind::BombCluster => 1.8,
                        ProjectileKind::ArtilleryHe => 1.5,
                        _ => 0.65,
                    },
                    kind: ExplosionKind::HeBlast,
                });
            }

            let count = self.units.len();
            for ti in 0..count {
                if !self.units[ti].alive || self.units[ti].is_embarked() {
                    continue;
                }
                if !self.are_enemies(proj.owner, self.units[ti].owner) {
                    continue;
                }
                if direct_target == Some(self.units[ti].id)
                    && !matches!(proj.kind, ProjectileKind::ArtilleryHe | ProjectileKind::BombCluster)
                {
                    continue;
                }
                let d = dist_xz_3d(self.units[ti].pos, hit_pos);
                if d > proj.he_radius_m {
                    continue;
                }
                let falloff = (1.0 - d / proj.he_radius_m).clamp(0.0, 1.0);
                let is_garrisoned = self.units[ti].garrisoned_building.is_some();
                let gar_dmg_mult = if is_garrisoned { 0.40 } else { 1.0 };
                let gar_sup_mult = if is_garrisoned { 0.45 } else { 1.0 };

                let armor_mit = if matches!(
                    proj.kind,
                    ProjectileKind::ArtilleryHe | ProjectileKind::BombCluster
                ) {
                    let top = self.units[ti].archetype.armor.top_mm;
                    if top > 1.0 {
                        (1.0 - (top / 75.0)).clamp(0.24, 0.88)
                    } else {
                        1.0
                    }
                } else {
                    let front = self.units[ti].archetype.armor.front_mm;
                    if front > 30.0 {
                        0.15
                    } else if front > 5.0 {
                        0.45
                    } else {
                        1.0
                    }
                };

                let dmg = proj.damage_he * falloff * armor_mit * gar_dmg_mult;
                let sup = proj.suppression * falloff * gar_sup_mult;
                let u = &mut self.units[ti];
                u.hp = (u.hp - dmg).max(0.0);
                u.morale = (u.morale - sup).max(0.0);
                if dmg > 0.5 || sup > 2.0 {
                    u.hit_flash = u.hit_flash.max(0.28);
                }
                if dmg > 0.5 {
                    u.combat_repair_delay = 8.0;
                }
                if u.hp <= 0.0 && !killed_units.iter().any(|&(ki, _, _)| ki == ti) {
                    killed_units.push((ti, u.id, u.nation));
                }
            }

            // Building HE splash damage (1.5x with SMArt-155 / Precision Artillery doctrine!).
            if matches!(
                proj.kind,
                ProjectileKind::ArtilleryHe | ProjectileKind::BombCluster
            ) {
                let arty_b_mult = if proj.kind == ProjectileKind::ArtilleryHe
                    && self.tech_for_player(proj.owner, proj.nation).has_precision_arty()
                {
                    1.5
                } else {
                    1.0
                };
                let b_count = map.buildings.len();
                for bi in 0..b_count {
                    if self.building_hp.get(bi).copied().unwrap_or(0.0) <= 0.0 {
                        continue;
                    }
                    let b = &map.buildings[bi];
                    let d = dist_xz([b.pos[0], b.pos[2]], [hit_pos[0], hit_pos[2]]);
                    if d <= proj.he_radius_m + 10.0 {
                        let fall = (1.0 - d / (proj.he_radius_m + 10.0)).clamp(0.15, 1.0);
                        let base_b_dmg = if proj.kind == ProjectileKind::BombCluster {
                            165.0
                        } else {
                            95.0
                        };
                        self.damage_building(bi, base_b_dmg * fall * arty_b_mult, map);
                    }
                }
            }

            // SMArt-155 / Krasnopol top-attack submunition bonus strike on nearest spotted armored target within 28m!
            if proj.kind == ProjectileKind::ArtilleryHe
                && self.tech_for_player(proj.owner, proj.nation).has_precision_arty()
            {
                let mut best_armored: Option<(usize, f32)> = None;
                for (ti, u) in self.units.iter().enumerate() {
                    if !u.alive
                        || u.is_embarked()
                        || !self.are_enemies(proj.owner, u.owner)
                        || u.archetype.armor.front_mm < 40.0
                    {
                        continue;
                    }
                    let d = dist_xz([u.pos[0], u.pos[2]], [hit_pos[0], hit_pos[2]]);
                    let can_lock = (if self.is_multiplayer {
                        self.is_unit_visible_to(u, proj.owner)
                    } else {
                        u.is_spotted_for(proj.nation, self.player_nation)
                    }) || d <= 16.0;
                    if d <= 28.0 && can_lock && best_armored.map_or(true, |(_, bd)| d < bd) {
                        best_armored = Some((ti, d));
                    }
                }
                if let Some((ti, _)) = best_armored {
                    let upos = self.units[ti].pos;
                    self.units[ti].hp = (self.units[ti].hp - 20.0).max(0.0);
                    self.units[ti].morale = (self.units[ti].morale - 20.0).max(0.0);
                    self.units[ti].hit_flash = 0.45;
                    self.units[ti].combat_repair_delay = 8.0;
                    self.explosions.push(ExplosionEvent {
                        pos: [upos[0], upos[1] + 2.8, upos[2]],
                        radius_m: 5.5,
                        age: 0.0,
                        duration: 0.85,
                        kind: ExplosionKind::ArmorPenetration,
                    });
                    self.log_event(Some(proj.nation), "SMArt-Suchzünder Treffer!".to_string());
                    if self.units[ti].hp <= 0.0
                        && !killed_units.iter().any(|&(ki, _, _)| ki == ti)
                    {
                        killed_units.push((ti, self.units[ti].id, self.units[ti].nation));
                    }
                }
            }
        }

        // Damage ONLY deployed temporary bridges (permanent map.bridges remain indestructible!).
        if !self.temp_bridges.is_empty() {
            let mut tb_hits: Vec<(u32, f32)> = Vec::new();
            let hit_r = proj.he_radius_m.max(4.0);
            for tb in &self.temp_bridges {
                let s = [tb.start[0], tb.start[1]];
                let e = [tb.end[0], tb.end[1]];
                let ab = [e[0] - s[0], e[1] - s[1]];
                let len2 = (ab[0] * ab[0] + ab[1] * ab[1]).max(1.0);
                let px = hit_pos[0] - s[0];
                let pz = hit_pos[2] - s[1];
                let u = ((px * ab[0] + pz * ab[1]) / len2).clamp(0.0, 1.0);
                let cx = s[0] + ab[0] * u;
                let cz = s[1] + ab[1] * u;
                let d = dist_xz([hit_pos[0], hit_pos[2]], [cx, cz]);
                let max_d = tb.width * 0.5 + hit_r;
                if d <= max_d {
                    let fall = (1.0 - d / max_d).clamp(0.15, 1.0);
                    let dmg = match proj.kind {
                        ProjectileKind::ArtilleryHe => 75.0 * fall,
                        ProjectileKind::BombCluster => 140.0 * fall,
                        ProjectileKind::Atgm => 55.0,
                        ProjectileKind::Apfsds => 38.0,
                        _ => 0.0,
                    };
                    if dmg > 0.0 {
                        tb_hits.push((tb.id, dmg));
                    }
                }
            }
            for (tb_id, dmg) in tb_hits {
                self.damage_temp_bridge(tb_id, dmg, map);
            }
        }

        // Handle destroyed units and emergency passenger dismount.
        for (ti, _, dead_nation) in killed_units {
            if !self.units[ti].alive {
                continue;
            }
            let dead_pos = self.units[ti].pos;
            let dead_callsign = self.units[ti].callsign.clone();
            let dead_cost_cp = self.units[ti].archetype.cost_cp;
            let dead_role = self.units[ti].archetype.role.short_tag_de();
            let dead_id = self.units[ti].id;
            let passengers = std::mem::take(&mut self.units[ti].passengers);

            self.units[ti].alive = false;
            self.units[ti].hp = 0.0;
            self.units[ti].vel = [0.0; 3];
            self.units[ti].order = UnitOrder::Idle;
            self.units[ti].waypoints.clear();
            self.units[ti].current_target = None;
            self.units[ti].garrisoned_building = None;
            self.units[ti].wreck_smoke_timer = 90.0;

            let dead_owner = self.units[ti].owner;
            if self.side_idx(dead_nation) == 0 {
                self.stats.losses_deu += 1;
                self.stats.kills_rus += 1;
                if !self.is_multiplayer && self.uses_live_economy {
                    self.cp_rus += (dead_cost_cp as f32 * 0.08).clamp(8.0, 28.0);
                }
            } else {
                self.stats.losses_rus += 1;
                self.stats.kills_deu += 1;
                if !self.is_multiplayer && self.uses_live_economy {
                    self.cp_deu += (dead_cost_cp as f32 * 0.08).clamp(8.0, 28.0);
                }
            }
            if let Some(vp) = self.player_state_mut(dead_owner) {
                vp.losses += 1;
            }
            let bounty = (dead_cost_cp as f32 * 0.08).clamp(8.0, 28.0);
            let award_bounty = self.is_multiplayer && self.uses_live_economy;
            if let Some(sp) = self.player_state_mut(proj.owner) {
                sp.kills += 1;
                if award_bounty {
                    sp.cp += bounty;
                }
            }

            let (shooter_callsign, shooter_role, shooter_pos) =
                if let Some(s) = self.find_unit_mut(proj.shooter_id) {
                    s.kills += 1;
                    (s.callsign.clone(), s.archetype.role.short_tag_de(), s.pos)
                } else {
                    (nation_code(proj.nation).to_string(), "?", hit_pos)
                };
            let (kill_dist, arc_str) = match direct_hit_info {
                Some((id, d, arc)) if id == dead_id => (
                    d,
                    match arc {
                        ArmorArc::Front => "Front",
                        ArmorArc::Side => "Side",
                        ArmorArc::Rear => "Rear",
                        ArmorArc::Top => "Top",
                    },
                ),
                _ => (dist_xz_3d(shooter_pos, dead_pos), "Splash"),
            };

            self.explosions.push(ExplosionEvent {
                pos: [dead_pos[0], dead_pos[1] + 1.5, dead_pos[2]],
                radius_m: 11.5,
                age: 0.0,
                duration: 2.4,
                kind: ExplosionKind::UnitDestroyed,
            });
            self.log_event(
                Some(proj.nation),
                format!("{shooter_callsign} zerstört {dead_callsign}!"),
            );
            self.push_telemetry(format!(
                "KILL P{}({}) {shooter_callsign}[{shooter_role}] -> P{}({}) {dead_callsign}[{dead_role}] via {:?} dist={:.0}m arc={arc_str}",
                proj.owner.0,
                proj.nation.short_code(),
                dead_owner.0,
                dead_nation.short_code(),
                proj.kind,
                kill_dist,
            ));

            // Emergency dismount for surviving passengers (50–70% HP, Pinned morale).
            for (pi, pass_id) in passengers.into_iter().enumerate() {
                let ang = pi as f32 * 1.4 + self.rng.range_f32(0.0, 2.0 * PI);
                let raw = [
                    (dead_pos[0] + ang.sin() * 8.5).clamp(6.0, map.size_m - 6.0),
                    (dead_pos[2] + ang.cos() * 8.5).clamp(6.0, map.size_m - 6.0),
                ];
                let drop = self.nav.nearest_passable_xz(raw, true, 4).unwrap_or(raw);
                let y = sample_walkable_y(map, drop[0], drop[1]);
                let survive_frac = self.rng.range_f32(0.50, 0.70);
                if let Some(inf) = self.find_unit_mut(pass_id) {
                    if inf.alive {
                        inf.loaded_in = None;
                        inf.pos = [drop[0], y, drop[1]];
                        inf.vel = [0.0; 3];
                        inf.hp = (inf.max_hp * survive_frac).max(5.0);
                        inf.morale = 32.0; // Pinned
                        inf.order = UnitOrder::Idle;
                        inf.waypoints.clear();
                    }
                }
            }
        }
    }

    // -----------------------------------------------------------------------
    // Capture Zones & Victory Points
    // -----------------------------------------------------------------------

    fn update_zones_and_vp(&mut self, dt: f32) {
        if self.prep_time_remaining > 0.0 {
            return;
        }

        if self.is_multiplayer {
            self.update_zones_and_vp_multiplayer(dt);
            return;
        }

        let s0 = self.side_nations[0];
        let s1 = self.side_nations[1];
        if self.mission_mode != MissionMode::Annihilation && !self.zones.is_empty() {
            let mut zone_logs: Vec<(Option<NationId>, String)> = Vec::new();
            for z in &mut self.zones {
                let mut w_deu = 0.0f32;
                let mut w_rus = 0.0f32;
                for u in &self.units {
                    if !u.alive || u.is_embarked() || u.archetype.role.is_air() {
                        continue;
                    }
                    if dist_xz([u.pos[0], u.pos[2]], z.center) <= z.radius_m {
                        let w = match u.archetype.role {
                            UnitRole::LineInfantry | UnitRole::AtgmTeam => 1.2,
                            UnitRole::MainBattleTank => 1.0,
                            UnitRole::InfantryFightingVehicle | UnitRole::Recon => 0.9,
                            UnitRole::SelfPropelledArtillery => 0.5,
                            UnitRole::Logistics => 0.2,
                            _ => 0.8,
                        };
                        if u.nation == s0 {
                            w_deu += w;
                        } else if u.nation == s1 {
                            w_rus += w;
                        }
                    }
                }

                let prev_owner = z.owner;
                if w_deu > 0.0 && w_rus > 0.0 {
                    z.contested = true;
                } else if w_deu > 0.0 {
                    z.contested = false;
                    let rate = 0.075 + 0.025 * w_deu.min(3.0);
                    z.capture_progress = (z.capture_progress + rate * dt).clamp(-1.0, 1.0);
                } else if w_rus > 0.0 {
                    z.contested = false;
                    let rate = 0.075 + 0.025 * w_rus.min(3.0);
                    z.capture_progress = (z.capture_progress - rate * dt).clamp(-1.0, 1.0);
                } else {
                    z.contested = false;
                }

                if z.capture_progress >= 0.99 {
                    z.owner = Some(s0);
                } else if z.capture_progress <= -0.99 {
                    z.owner = Some(s1);
                } else if prev_owner == Some(s0) && z.capture_progress <= 0.0 {
                    z.owner = None;
                } else if prev_owner == Some(s1) && z.capture_progress >= 0.0 {
                    z.owner = None;
                }

                if z.owner != prev_owner {
                    if let Some(new_owner) = z.owner {
                        zone_logs.push((
                            Some(new_owner),
                            format!("{} erobert {}!", nation_code(new_owner), z.name),
                        ));
                    }
                }

                if self.mission_mode == MissionMode::Conquest {
                    if z.owner == Some(s0) {
                        self.vp_deu += 2.2 * dt;
                        self.team_vp[0] = self.vp_deu;
                    } else if z.owner == Some(s1) {
                        self.vp_rus += 2.2 * dt;
                        self.team_vp[1] = self.vp_rus;
                    }
                }
                z.owner_team = if z.owner == Some(s0) {
                    Some(0)
                } else if z.owner == Some(s1) {
                    Some(1)
                } else {
                    None
                };
                z.owner_player = z.owner_team.map(PlayerId);
                if z.capture_progress > 0.01 {
                    z.capturing_team = Some(0);
                    z.capture_strength = z.capture_progress.clamp(0.0, 1.0);
                } else if z.capture_progress < -0.01 {
                    z.capturing_team = Some(1);
                    z.capture_strength = (-z.capture_progress).clamp(0.0, 1.0);
                } else {
                    z.capturing_team = None;
                    z.capture_strength = 0.0;
                }
            }

            for (nat, txt) in zone_logs {
                self.push_telemetry(format!("ZONE {txt}"));
                self.log_event(nat, txt);
            }
        }

        // Victory / draw checks (disabled in Sandbox mode so sessions never end automatically).
        if self.sandbox_mode {
            return;
        }
        let deu_combat_alive = self.units.iter().any(|u| {
            u.nation == s0
                && u.alive
                && !u.archetype.role.is_logistics()
                && !u.archetype.role.is_strike_aircraft()
        });
        let rus_combat_alive = self.units.iter().any(|u| {
            u.nation == s1
                && u.alive
                && !u.archetype.role.is_logistics()
                && !u.archetype.role.is_strike_aircraft()
        });
        let deu_ever = self.units.iter().any(|u| u.nation == s0);
        let rus_ever = self.units.iter().any(|u| u.nation == s1);

        if self.mission_mode == MissionMode::Assault {
            let pn = self.player_nation;
            let en = self.enemy_nation_of(pn);
            let p_zones = self.zones.iter().filter(|z| z.owner == Some(pn)).count();
            let p_str = self.strength_pct(pn);
            let e_str = self.strength_pct(en);
            let p_alive = if pn == s0 { deu_combat_alive } else { rus_combat_alive };
            let e_alive = if en == s0 { deu_combat_alive } else { rus_combat_alive };
            let total_z = self.zones.len().max(1);

            if deu_ever && rus_ever && (p_zones >= total_z || !e_alive || e_str < 12.0) && p_alive {
                self.outcome = BattleOutcome::Victory(pn);
                self.log_event(
                    Some(pn),
                    "ANGRIFFSSIEG: Alle Ziele rechtzeitig erobert!".to_string(),
                );
            } else if deu_ever && rus_ever && (!p_alive || p_str < 12.0) {
                self.outcome = BattleOutcome::Victory(en);
                self.log_event(
                    Some(en),
                    "NIEDERLAGE: Angriffsverband zerschlagen!".to_string(),
                );
            } else if self.sim_time_sec >= self.match_duration_sec {
                self.outcome = BattleOutcome::Victory(en);
                self.log_event(
                    Some(en),
                    "ZEIT ABGELAUFEN: Nicht alle Zonen erobert!".to_string(),
                );
            }
            return;
        }

        if self.mission_mode == MissionMode::Defense {
            let pn = self.player_nation;
            let en = self.enemy_nation_of(pn);
            let e_zones = self.zones.iter().filter(|z| z.owner == Some(en)).count();
            let p_str = self.strength_pct(pn);
            let e_str = self.strength_pct(en);
            let p_alive = if pn == s0 { deu_combat_alive } else { rus_combat_alive };
            let e_alive = if en == s0 { deu_combat_alive } else { rus_combat_alive };
            let total_z = self.zones.len().max(1);

            if deu_ever && rus_ever && (e_zones >= total_z || !p_alive || p_str < 12.0) {
                self.outcome = BattleOutcome::Victory(en);
                self.log_event(
                    Some(en),
                    "VERTEIDIGUNG GEFALLEN: Alle Zonen verloren!".to_string(),
                );
            } else if self.defense_timer_sec >= self.match_duration_sec {
                self.outcome = BattleOutcome::Victory(pn);
                self.log_event(
                    Some(pn),
                    "ABWEHRSIEG: Stellung bis Zeitablauf gehalten!".to_string(),
                );
            } else if deu_ever
                && rus_ever
                && self.defense_wave_spawned
                && (!e_alive || e_str < 12.0)
                && p_alive
            {
                self.outcome = BattleOutcome::Victory(pn);
                self.log_event(
                    Some(pn),
                    "ABWEHRSIEG: Alle feindlichen Wellen zerschlagen!".to_string(),
                );
            }
            return;
        }

        if self.mission_mode == MissionMode::Annihilation {
            let s_deu = self.strength_pct(s0);
            let s_rus = self.strength_pct(s1);
            if deu_ever && rus_ever && (s_rus < 12.0 || !rus_combat_alive) && deu_combat_alive {
                self.outcome = BattleOutcome::Victory(s0);
                self.log_event(
                    Some(s0),
                    format!("Vernichtungssieg für {}!", s0.label_de()),
                );
            } else if deu_ever
                && rus_ever
                && (s_deu < 12.0 || !deu_combat_alive)
                && rus_combat_alive
            {
                self.outcome = BattleOutcome::Victory(s1);
                self.log_event(
                    Some(s1),
                    format!("Vernichtungssieg für {}!", s1.label_de()),
                );
            } else if self.sim_time_sec >= self.match_duration_sec {
                self.outcome = if (s_deu - s_rus).abs() < 2.0 {
                    BattleOutcome::Draw
                } else if s_deu > s_rus {
                    BattleOutcome::Victory(s0)
                } else {
                    BattleOutcome::Victory(s1)
                };
            }
            return;
        }

        if self.vp_deu >= self.vp_limit && self.vp_rus < self.vp_limit {
            self.outcome = BattleOutcome::Victory(s0);
            self.log_event(Some(s0), format!("Sieg für {}!", s0.label_de()));
        } else if self.vp_rus >= self.vp_limit && self.vp_deu < self.vp_limit {
            self.outcome = BattleOutcome::Victory(s1);
            self.log_event(Some(s1), format!("Sieg für {}!", s1.label_de()));
        } else if deu_ever && rus_ever && !rus_combat_alive && deu_combat_alive {
            self.outcome = BattleOutcome::Victory(s0);
            self.log_event(
                Some(s0),
                format!("Feind vernichtet — Sieg {}!", s0.short_code()),
            );
        } else if deu_ever && rus_ever && !deu_combat_alive && rus_combat_alive {
            self.outcome = BattleOutcome::Victory(s1);
            self.log_event(
                Some(s1),
                format!("Feind vernichtet — Sieg {}!", s1.short_code()),
            );
        } else if self.sim_time_sec >= self.match_duration_sec {
            self.outcome = if (self.vp_deu - self.vp_rus).abs() < 1.0 {
                BattleOutcome::Draw
            } else if self.vp_deu > self.vp_rus {
                BattleOutcome::Victory(s0)
            } else {
                BattleOutcome::Victory(s1)
            };
        }
    }

    // -----------------------------------------------------------------------
    // Multi-Player (2–4 Players, Teams/FFA, Commands & Snapshots)
    // -----------------------------------------------------------------------

    #[inline]
    pub fn player_state(&self, pid: PlayerId) -> Option<&SimPlayerState> {
        self.players.iter().find(|p| p.id == pid)
    }

    #[inline]
    pub fn player_state_mut(&mut self, pid: PlayerId) -> Option<&mut SimPlayerState> {
        self.players.iter_mut().find(|p| p.id == pid)
    }

    #[inline]
    pub fn player_team(&self, pid: PlayerId) -> u8 {
        self.players
            .iter()
            .find(|p| p.id == pid)
            .map_or(pid.0, |p| p.team)
    }

    #[inline]
    pub fn are_allies(&self, a: PlayerId, b: PlayerId) -> bool {
        a == b || self.player_team(a) == self.player_team(b)
    }

    #[inline]
    pub fn are_enemies(&self, a: PlayerId, b: PlayerId) -> bool {
        !self.are_allies(a, b)
    }

    #[inline]
    pub fn player_accent_color(&self, pid: PlayerId) -> [f32; 3] {
        self.players
            .iter()
            .find(|p| p.id == pid)
            .map_or_else(|| player_color(pid), |p| p.color)
    }

    #[inline]
    pub fn tech_for_player(&self, pid: PlayerId, fallback_nation: NationId) -> &TechTreeState {
        if self.is_multiplayer {
            self.players
                .iter()
                .find(|p| p.id == pid)
                .map(|p| &p.tech)
                .unwrap_or_else(|| self.tech_for(fallback_nation))
        } else {
            self.tech_for(fallback_nation)
        }
    }

    #[inline]
    pub fn is_unit_visible_to(&self, unit: &SimUnit, viewer: PlayerId) -> bool {
        if unit.is_embarked() {
            return false;
        }
        if !unit.alive || !self.fog_of_war_enabled {
            return true;
        }
        if self.are_allies(unit.owner, viewer) {
            return true;
        }
        if self.is_multiplayer {
            unit.is_spotted_for_team(self.player_team(viewer), self.player_team(unit.owner))
        } else {
            let viewer_nat = self
                .player_state(viewer)
                .map_or(self.player_nation, |p| p.nation);
            unit.is_spotted_for(viewer_nat, self.player_nation)
        }
    }

    pub fn cp_income_for_player(&self, pid: PlayerId) -> f32 {
        if !self.uses_live_economy {
            return 0.0;
        }
        let team = self.player_team(pid);
        let owned = self
            .zones
            .iter()
            .filter(|z| z.owner_team == Some(team))
            .count() as f32;
        let team_members = self
            .players
            .iter()
            .filter(|p| p.team == team)
            .count()
            .max(1) as f32;
        3.5 + (owned * 2.5) / team_members.sqrt()
    }

    pub fn strength_pct_for_player(&self, pid: PlayerId) -> f32 {
        let init = self
            .player_state(pid)
            .map_or(0.0, |p| p.initial_hp);
        if init <= 0.0 {
            return 100.0;
        }
        let cur: f32 = self
            .units
            .iter()
            .filter(|u| u.owner == pid && u.alive && !u.archetype.role.is_strike_aircraft())
            .map(|u| u.hp.max(0.0))
            .sum();
        (cur / init * 100.0).clamp(0.0, 100.0)
    }

    /// Mirrors legacy SP fields (`cp_deu/rus`, `tech_deu/rus`, `vp_deu/rus`, etc.) into `players[0..2]`
    /// so existing tests that mutate those fields directly continue working seamlessly.
    fn sync_legacy_into_players(&mut self) {
        if self.is_multiplayer || self.players.len() != 2 {
            return;
        }
        self.players[0].cp = self.cp_deu;
        self.players[1].cp = self.cp_rus;
        self.players[0].vp = self.vp_deu;
        self.players[1].vp = self.vp_rus;
        self.players[0].tech = self.tech_deu.clone();
        self.players[1].tech = self.tech_rus.clone();
        self.players[0].drone_cooldown = self.drone_cooldown_deu;
        self.players[1].drone_cooldown = self.drone_cooldown_rus;
        self.players[0].airstrike_charges = self.airstrike_charges_deu;
        self.players[1].airstrike_charges = self.airstrike_charges_rus;
        self.team_vp[0] = self.vp_deu;
        self.team_vp[1] = self.vp_rus;
    }

    fn sync_players_into_legacy(&mut self) {
        if self.is_multiplayer || self.players.len() != 2 {
            // Update strength_pct for MP HUD readouts.
            let ids: Vec<PlayerId> = self.players.iter().map(|p| p.id).collect();
            for pid in ids {
                let s = self.strength_pct_for_player(pid);
                let team = self.player_team(pid) as usize;
                let vp_val = if team < MAX_PLAYERS {
                    Some(self.team_vp[team])
                } else {
                    None
                };
                if let Some(p) = self.player_state_mut(pid) {
                    p.strength_pct = s;
                    if let Some(vp) = vp_val {
                        p.vp = vp;
                    }
                }
            }
            return;
        }
        self.players[0].cp = self.cp_deu;
        self.players[1].cp = self.cp_rus;
        self.players[0].vp = self.vp_deu;
        self.players[1].vp = self.vp_rus;
        self.players[0].strength_pct = self.strength_pct(NationId::Germany);
        self.players[1].strength_pct = self.strength_pct(NationId::Russia);
        self.team_vp[0] = self.vp_deu;
        self.team_vp[1] = self.vp_rus;
    }

    fn update_zones_and_vp_multiplayer(&mut self, dt: f32) {
        if self.mission_mode != MissionMode::Annihilation && !self.zones.is_empty() {
            let mut zone_logs: Vec<(Option<PlayerId>, String)> = Vec::new();
            for z in &mut self.zones {
                let mut team_w = [0.0f32; MAX_PLAYERS];
                let mut team_rep: [Option<PlayerId>; MAX_PLAYERS] = [None; MAX_PLAYERS];
                for u in &self.units {
                    if !u.alive || u.is_embarked() || u.archetype.role.is_air() {
                        continue;
                    }
                    if dist_xz([u.pos[0], u.pos[2]], z.center) <= z.radius_m {
                        let t = self
                            .players
                            .iter()
                            .find(|p| p.id == u.owner)
                            .map_or(u.owner.0, |p| p.team) as usize;
                        if t < MAX_PLAYERS {
                            let w = match u.archetype.role {
                                UnitRole::LineInfantry | UnitRole::AtgmTeam => 1.2,
                                UnitRole::MainBattleTank => 1.0,
                                UnitRole::InfantryFightingVehicle | UnitRole::Recon => 0.9,
                                UnitRole::SelfPropelledArtillery => 0.5,
                                UnitRole::Logistics => 0.2,
                                _ => 0.8,
                            };
                            team_w[t] += w;
                            if team_rep[t].is_none() {
                                team_rep[t] = Some(u.owner);
                            }
                        }
                    }
                }

                let active_teams: Vec<usize> = (0..MAX_PLAYERS).filter(|&t| team_w[t] > 0.0).collect();
                let prev_owner_team = z.owner_team;

                if active_teams.len() >= 2 {
                    z.contested = true;
                } else if active_teams.len() == 1 {
                    z.contested = false;
                    let t = active_teams[0];
                    let t_u8 = t as u8;
                    let rate = 0.075 + 0.025 * team_w[t].min(3.0);
                    if z.owner_team == Some(t_u8) {
                        z.capturing_team = Some(t_u8);
                        z.capture_strength = (z.capture_strength + rate * dt).clamp(0.0, 1.0);
                    } else if z.owner_team.is_some()
                        || (z.capturing_team.is_some() && z.capturing_team != Some(t_u8))
                    {
                        z.capture_strength = (z.capture_strength - rate * dt).max(0.0);
                        if z.capture_strength <= 0.0 {
                            z.owner_team = None;
                            z.owner_player = None;
                            z.capturing_team = Some(t_u8);
                        }
                    } else {
                        z.capturing_team = Some(t_u8);
                        z.capture_strength = (z.capture_strength + rate * dt).clamp(0.0, 1.0);
                        if z.capture_strength >= 0.99 {
                            z.owner_team = Some(t_u8);
                            z.owner_player = team_rep[t];
                        }
                    }
                } else {
                    z.contested = false;
                }

                if z.owner_team != prev_owner_team {
                    if let Some(new_t) = z.owner_team {
                        let lbl = self
                            .players
                            .iter()
                            .find(|p| p.team == new_t)
                            .map_or_else(|| format!("Team {}", new_t + 1), |p| p.name.clone());
                        zone_logs.push((z.owner_player, format!("{lbl} erobert {}!", z.name)));
                    }
                }

                // Keep legacy fields roughly synced for any shared HUD badge logic.
                z.owner = z.owner_player.and_then(|pid| {
                    self.players.iter().find(|p| p.id == pid).map(|p| p.nation)
                });
                z.capture_progress = match z.capturing_team {
                    Some(0) => z.capture_strength,
                    Some(1) => -z.capture_strength,
                    _ => 0.0,
                };

                if self.mission_mode == MissionMode::Conquest {
                    if let Some(ot) = z.owner_team {
                        self.team_vp[ot as usize] += 2.2 * dt;
                    }
                }
            }

            for (owner_opt, txt) in zone_logs {
                let nat = owner_opt.and_then(|pid| self.player_state(pid).map(|p| p.nation));
                self.push_telemetry(format!("ZONE {txt}"));
                self.combat_log.push(CombatLogEntry {
                    time_sec: self.sim_time_sec,
                    nation: nat,
                    owner: owner_opt,
                    text: txt,
                });
                if self.combat_log.len() > MAX_COMBAT_LOG {
                    let overflow = self.combat_log.len() - MAX_COMBAT_LOG;
                    self.combat_log.drain(0..overflow);
                }
            }
        }

        // Mirror team 0/1 VP for legacy HUD widgets.
        self.vp_deu = self.team_vp[0];
        self.vp_rus = self.team_vp[1];

        if self.sandbox_mode {
            return;
        }

        // Collect distinct active teams.
        let mut active_teams: Vec<u8> = self.players.iter().map(|p| p.team).collect();
        active_teams.sort_unstable();
        active_teams.dedup();
        if active_teams.len() < 2 {
            return;
        }

        let team_label = |w: &SimWorld, team: u8| -> String {
            let names: Vec<&str> = w
                .players
                .iter()
                .filter(|p| p.team == team)
                .map(|p| p.name.as_str())
                .collect();
            if names.len() == 1 {
                names[0].to_string()
            } else {
                format!("Team {}", team + 1)
            }
        };

        let team_has_combat_alive = |w: &SimWorld, team: u8| -> bool {
            w.units.iter().any(|u| {
                u.alive
                    && !u.archetype.role.is_logistics()
                    && !u.archetype.role.is_strike_aircraft()
                    && w.player_team(u.owner) == team
            })
        };

        let living_teams: Vec<u8> = active_teams
            .iter()
            .copied()
            .filter(|&t| team_has_combat_alive(self, t))
            .collect();

        if self.mission_mode == MissionMode::Conquest {
            let mut winner: Option<u8> = None;
            for &t in &active_teams {
                if self.team_vp[t as usize] >= self.vp_limit {
                    winner = match winner {
                        None => Some(t),
                        Some(w) if self.team_vp[t as usize] > self.team_vp[w as usize] => Some(t),
                        other => other,
                    };
                }
            }
            if let Some(wt) = winner {
                let lbl = team_label(self, wt);
                self.outcome = BattleOutcome::TeamVictory {
                    team: wt,
                    label: format!("Sieg für {lbl}!"),
                };
                return;
            }
            if living_teams.len() == 1 {
                let wt = living_teams[0];
                let lbl = team_label(self, wt);
                self.outcome = BattleOutcome::TeamVictory {
                    team: wt,
                    label: format!("Alle Gegner ausgeschaltet — Sieg für {lbl}!"),
                };
                return;
            }
            if self.sim_time_sec >= self.match_duration_sec {
                let mut sorted = active_teams.clone();
                sorted.sort_by(|&a, &b| self.team_vp[b as usize].total_cmp(&self.team_vp[a as usize]));
                if sorted.len() >= 2
                    && (self.team_vp[sorted[0] as usize] - self.team_vp[sorted[1] as usize]).abs() < 1.0
                {
                    self.outcome = BattleOutcome::Draw;
                } else {
                    let wt = sorted[0];
                    let lbl = team_label(self, wt);
                    self.outcome = BattleOutcome::TeamVictory {
                        team: wt,
                        label: format!("Punktesieg für {lbl}!"),
                    };
                }
            }
            return;
        }

        if self.mission_mode == MissionMode::Annihilation {
            if living_teams.len() == 1 {
                let wt = living_teams[0];
                let lbl = team_label(self, wt);
                self.outcome = BattleOutcome::TeamVictory {
                    team: wt,
                    label: format!("Vernichtungssieg für {lbl}!"),
                };
            } else if self.sim_time_sec >= self.match_duration_sec {
                let best = active_teams.iter().copied().max_by(|&a, &b| {
                    let sa: f32 = self
                        .players
                        .iter()
                        .filter(|p| p.team == a)
                        .map(|p| self.strength_pct_for_player(p.id))
                        .sum();
                    let sb: f32 = self
                        .players
                        .iter()
                        .filter(|p| p.team == b)
                        .map(|p| self.strength_pct_for_player(p.id))
                        .sum();
                    sa.total_cmp(&sb)
                });
                if let Some(wt) = best {
                    let lbl = team_label(self, wt);
                    self.outcome = BattleOutcome::TeamVictory {
                        team: wt,
                        label: format!("Sieg für {lbl}!"),
                    };
                } else {
                    self.outcome = BattleOutcome::Draw;
                }
            }
            return;
        }

        // Defense / Assault (Team 0 = defenders in Defense / attackers in Assault).
        let total_z = self.zones.len().max(1);
        let t0_zones = self.zones.iter().filter(|z| z.owner_team == Some(0)).count();
        let opp_zones = self
            .zones
            .iter()
            .filter(|z| z.owner_team.is_some_and(|t| t != 0))
            .count();
        if self.mission_mode == MissionMode::Assault {
            if t0_zones >= total_z || (living_teams.len() == 1 && living_teams[0] == 0) {
                let lbl = team_label(self, 0);
                self.outcome = BattleOutcome::TeamVictory {
                    team: 0,
                    label: format!("Angriffssieg für {lbl}!"),
                };
            } else if !living_teams.contains(&0) || self.sim_time_sec >= self.match_duration_sec {
                let wt = active_teams.iter().copied().find(|&t| t != 0).unwrap_or(1);
                let lbl = team_label(self, wt);
                self.outcome = BattleOutcome::TeamVictory {
                    team: wt,
                    label: format!("Abwehrsieg für {lbl}!"),
                };
            }
        } else if self.mission_mode == MissionMode::Defense {
            if opp_zones >= total_z || !living_teams.contains(&0) {
                let wt = active_teams.iter().copied().find(|&t| t != 0).unwrap_or(1);
                let lbl = team_label(self, wt);
                self.outcome = BattleOutcome::TeamVictory {
                    team: wt,
                    label: format!("Verteidigung gefallen — Sieg für {lbl}!"),
                };
            } else if self.defense_timer_sec >= self.match_duration_sec
                || (self.defense_wave_spawned && living_teams.len() == 1 && living_teams[0] == 0)
            {
                let lbl = team_label(self, 0);
                self.outcome = BattleOutcome::TeamVictory {
                    team: 0,
                    label: format!("Abwehrsieg für {lbl}!"),
                };
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn spawn_unit_for_player(
        &mut self,
        map: &MapData,
        platoon_id: PlatoonId,
        owner: PlayerId,
        nation: NationId,
        archetype: UnitArchetype,
        callsign: String,
        xz: [f32; 2],
        yaw: f32,
    ) -> UnitId {
        self.spawn_unit_internal(map, platoon_id, owner, nation, archetype, callsign, xz, yaw)
    }

    /// Creates a full 2–4 player host-authoritative multiplayer world (Teams or FFA).
    pub fn new_multiplayer_battle(
        map: &MapData,
        local_player_id: PlayerId,
        deu_cfg: NationConfig,
        rus_cfg: NationConfig,
        rules: MatchRules,
        slots: &[PlayerSlotConfig],
    ) -> Self {
        let nations = NationCatalog::from_pair(deu_cfg, rus_cfg);
        Self::new_multiplayer_battle_full(map, local_player_id, nations, rules, slots)
    }

    pub fn new_multiplayer_battle_full(
        map: &MapData,
        local_player_id: PlayerId,
        nations: NationCatalog,
        rules: MatchRules,
        slots: &[PlayerSlotConfig],
    ) -> Self {
        let active_slots: Vec<&PlayerSlotConfig> =
            slots.iter().filter(|s| s.active).take(MAX_PLAYERS).collect();
        let local_nation = active_slots
            .iter()
            .find(|s| s.id == local_player_id)
            .map_or(NationId::Germany, |s| s.nation);
        let mut world = Self::empty_with_catalog(
            map,
            local_nation,
            [NationId::Germany, NationId::Russia],
            nations.clone(),
            rules.seed,
            false,
            false,
        );
        world.is_multiplayer = true;
        world.local_player_id = local_player_id;
        world.rules = rules.clone();
        world.mission_mode = rules.mission_mode;
        world.battle_scale = rules.scale;
        world.fog_of_war_enabled = rules.fog_of_war;
        world.uses_live_economy = rules.enable_bp_economy;
        world.vp_limit = rules.vp_limit.max(100.0);
        world.match_duration_sec = (rules.match_duration_min.max(3) as f32) * 60.0;
        world.prep_time_remaining = if rules.mission_mode == MissionMode::Defense {
            60.0
        } else {
            0.0
        };
        world.weather_pref = rules.weather_pref;
        world.weather = match rules.weather_pref {
            WeatherPreference::Dynamic => WeatherKind::Clear,
            WeatherPreference::Fixed(w) => w,
        };
        world.prev_weather = world.weather;
        world.team_vp = [0.0; MAX_PLAYERS];

        let n_players = active_slots.len().max(1);
        let mid = [map.size_m * 0.5, map.size_m * 0.5];
        let margin = (map.size_m * 0.08).clamp(50.0, 180.0);
        let radius = map.size_m * 0.35;

        // Compute well-separated perimeter homebases for 2..=6 players.
        // For 3+ players, teammates are grouped together on the same angular sector
        // facing opposing teams (reduces to symmetric ring for FFA where each team has 1 player).
        let mut unique_teams: Vec<u8> = active_slots
            .iter()
            .map(|s| s.team.min((MAX_PLAYERS - 1) as u8))
            .collect();
        unique_teams.sort_unstable();
        unique_teams.dedup();
        let n_teams = unique_teams.len().max(1);

        let mut anchors: Vec<[f32; 2]> = Vec::with_capacity(n_players);
        let mut homebases: Vec<HomebaseSite> = Vec::with_capacity(n_players);
        for (idx, slot) in active_slots.iter().enumerate() {
            let center = if n_players == 2 {
                if let Some(hb) = map.homebases.iter().find(|h| h.side == idx as u8) {
                    world.safe_spawn_xz(map, hb.center, false)
                } else {
                    let axis = find_spawn_axis(map);
                    let sign = if idx == 0 { -1.0 } else { 1.0 };
                    let raw = [
                        (mid[0] + axis[0] * sign * radius).clamp(margin, map.size_m - margin),
                        (mid[1] + axis[1] * sign * radius).clamp(margin, map.size_m - margin),
                    ];
                    find_best_spawn_clearing(map, &world.nav, raw, [0.0, 0.0], 0.0, 0.0, 130.0)
                }
            } else {
                let slot_team = slot.team.min((MAX_PLAYERS - 1) as u8);
                let team_rank = unique_teams.iter().position(|&t| t == slot_team).unwrap_or(0);
                let sector = 2.0 * PI / n_teams as f32;
                let base_ang = -PI * 0.75 + team_rank as f32 * sector;
                let members: Vec<usize> = active_slots
                    .iter()
                    .enumerate()
                    .filter(|(_, s)| s.team.min((MAX_PLAYERS - 1) as u8) == slot_team)
                    .map(|(i, _)| i)
                    .collect();
                let k = members.len().max(1);
                let member_idx = members.iter().position(|&i| i == idx).unwrap_or(0);
                let span = (sector * 0.68).min(0.56 * PI);
                let offset = if k == 1 {
                    0.0
                } else {
                    -span * 0.5 + (member_idx as f32 / (k - 1) as f32) * span
                };
                let ang = base_ang + offset;
                let raw = [
                    (mid[0] + ang.cos() * radius).clamp(margin, map.size_m - margin),
                    (mid[1] + ang.sin() * radius).clamp(margin, map.size_m - margin),
                ];
                let cleared =
                    find_best_spawn_clearing(map, &world.nav, raw, [0.0, 0.0], 0.0, 0.0, 160.0);
                world.safe_spawn_xz(map, cleared, false)
            };
            let yaw = yaw_from_dir(mid[0] - center[0], mid[1] - center[1]);
            let right = [yaw.cos(), -yaw.sin()];
            let fwd = [yaw.sin(), yaw.cos()];
            let hb = HomebaseSite {
                side: slot.id.0,
                center,
                yaw,
                helipad: [
                    (center[0] - fwd[0] * 48.0 + right[0] * 38.0).clamp(32.0, map.size_m - 32.0),
                    (center[1] - fwd[1] * 48.0 + right[1] * 38.0).clamp(32.0, map.size_m - 32.0),
                ],
                runway_start: [
                    (center[0] - fwd[0] * 85.0 - right[0] * 95.0).clamp(40.0, map.size_m - 40.0),
                    (center[1] - fwd[1] * 85.0 - right[1] * 95.0).clamp(40.0, map.size_m - 40.0),
                ],
                runway_end: [
                    (center[0] - fwd[0] * 85.0 + right[0] * 95.0).clamp(40.0, map.size_m - 40.0),
                    (center[1] - fwd[1] * 85.0 + right[1] * 95.0).clamp(40.0, map.size_m - 40.0),
                ],
            };
            anchors.push(center);
            homebases.push(hb);
        }
        world.homebases = homebases.clone();

        // Populate SimPlayerState list.
        world.players.clear();
        for (idx, slot) in active_slots.iter().enumerate() {
            let mut tech = TechTreeState::default();
            if rules.tech_unlocked_start >= 1 {
                tech.unlocked.push(TechUpgradeId::UnlockTier2);
            }
            if rules.tech_unlocked_start >= 2 {
                tech.unlocked.push(TechUpgradeId::UnlockTier3);
            }
            if !rules.enable_bp_economy {
                for &doc in &slot.roster.doctrines {
                    if !matches!(doc, TechUpgradeId::UnlockTier2 | TechUpgradeId::UnlockTier3)
                        && !tech.has(doc)
                        && !tech.is_blocked_by_sibling(doc)
                    {
                        tech.unlocked.push(doc);
                    }
                }
            }
            world.players.push(SimPlayerState {
                id: slot.id,
                name: slot.name.clone(),
                nation: slot.nation,
                team: slot.team.min((MAX_PLAYERS - 1) as u8),
                color: slot.color,
                is_ai: slot.is_ai,
                ai_difficulty: slot.ai_difficulty,
                cp: if rules.enable_bp_economy {
                    rules.starting_cp.max(0.0)
                } else {
                    0.0
                },
                cp_income_per_sec: 0.0,
                vp: 0.0,
                tech,
                airstrike_charges: if rules.enable_bp_economy {
                    0
                } else {
                    slot.roster.airstrike_sorties
                },
                drone_cooldown: 0.0,
                initial_hp: 0.0,
                strength_pct: 100.0,
                kills: 0,
                losses: 0,
                homebase: homebases[idx].clone(),
                last_ai_airstrike: -60.0,
                last_ai_econ: -60.0,
            });
        }

        // Keep world.ai_difficulty synced with active AI slots for legacy HUD/report views.
        if let Some(first_ai) = world.players.iter().find(|p| p.is_ai) {
            world.ai_difficulty = first_ai.ai_difficulty;
        }

        // Fair capture zones centered around centroid of all active player anchors.
        let centroid = [
            anchors.iter().map(|a| a[0]).sum::<f32>() / n_players as f32,
            anchors.iter().map(|a| a[1]).sum::<f32>() / n_players as f32,
        ];
        if rules.mission_mode != MissionMode::Annihilation {
            let z_offset = (map.size_m * 0.095).clamp(180.0, 380.0);
            let zone_names = ["Marktplatz", "Kreuzung Nord", "Höhe Süd"];
            for zi in 0..3usize {
                let raw = if zi == 0 {
                    centroid
                } else {
                    let ang = if zi == 1 { -PI * 0.5 } else { PI * 0.5 };
                    [
                        (centroid[0] + ang.cos() * z_offset).clamp(90.0, map.size_m - 90.0),
                        (centroid[1] + ang.sin() * z_offset).clamp(90.0, map.size_m - 90.0),
                    ]
                };
                let z_pos = world.safe_spawn_xz(map, raw, false);
                let (init_owner_team, init_owner_player, init_owner_nation, init_strength, init_prog) =
                    if rules.mission_mode == MissionMode::Defense {
                        let def_slot = active_slots
                            .iter()
                            .find(|s| s.team.min((MAX_PLAYERS - 1) as u8) == 0);
                        (
                            Some(0),
                            def_slot.map(|s| s.id),
                            def_slot.map(|s| s.nation),
                            1.0,
                            1.0,
                        )
                    } else if rules.mission_mode == MissionMode::Assault {
                        let def_team = unique_teams.iter().copied().find(|&t| t != 0);
                        let def_slot = def_team.and_then(|dt| {
                            active_slots
                                .iter()
                                .find(|s| s.team.min((MAX_PLAYERS - 1) as u8) == dt)
                        });
                        (
                            def_team,
                            def_slot.map(|s| s.id),
                            def_slot.map(|s| s.nation),
                            if def_team.is_some() { 1.0 } else { 0.0 },
                            if def_team.is_some() { -1.0 } else { 0.0 },
                        )
                    } else {
                        (None, None, None, 0.0, 0.0)
                    };
                world.zones.push(CaptureZone {
                    id: CaptureZoneId((zi + 1) as u32),
                    name: zone_names[zi].to_string(),
                    center: z_pos,
                    radius_m: 76.0,
                    owner: init_owner_nation,
                    contested: false,
                    capture_progress: init_prog,
                    owner_team: init_owner_team,
                    owner_player: init_owner_player,
                    capturing_team: init_owner_team,
                    capture_strength: init_strength,
                });
            }
        }
        if rules.mission_mode == MissionMode::Defense {
            world.defense_wave_spawned = true;
        }

        // Spawn each active player's units with strict ownership `owner = slot.id`.
        for (idx, slot) in active_slots.iter().enumerate() {
            let cfg = nations.get(slot.nation);
            let roster = if rules.allow_custom_rosters && slot.roster.combat_unit_count(cfg) > 0 {
                slot.roster.clone()
            } else {
                builtin_presets_for(cfg, rules.scale, rules.mission_mode)
                    .into_iter()
                    .next()
                    .map(|p| p.roster)
                    .unwrap_or_else(|| slot.roster.clone())
            };
            let anchor = anchors[idx];
            let yaw = yaw_from_dir(centroid[0] - anchor[0], centroid[1] - anchor[1]);
            let before_u = world.units.len();
            let before_p = world.platoons.len();
            world.spawn_from_roster(
                map,
                slot.nation,
                anchor,
                yaw,
                &roster,
                true,
                false,
                centroid,
            );
            for u in &mut world.units[before_u..] {
                u.owner = slot.id;
            }
            for p in &mut world.platoons[before_p..] {
                p.owner = slot.id;
            }
            let init_hp: f32 = world.units[before_u..]
                .iter()
                .filter(|u| !u.archetype.role.is_strike_aircraft())
                .map(|u| u.max_hp)
                .sum();
            if let Some(ps) = world.player_state_mut(slot.id) {
                ps.initial_hp = init_hp;
                ps.strength_pct = 100.0;
            }
        }

        world.combat_log.push(CombatLogEntry {
            time_sec: 0.0,
            nation: None,
            owner: None,
            text: format!(
                "Multiplayer-Gefecht gestartet: {n_players} Spieler · {} · BP {}",
                rules.mission_mode.label_de(),
                if rules.enable_bp_economy { "AN" } else { "AUS" }
            ),
        });
        let grid = BuildingGrid::build(map);
        world.update_spotting(map, &grid);
        world
    }

    /// Server-side validated command dispatch — strictly prevents clients from controlling other players' units!
    pub fn apply_player_command(
        &mut self,
        map: &MapData,
        building_grid: &BuildingGrid,
        sender: PlayerId,
        cmd: &PlayerCommand,
    ) {
        let filter_owned = |w: &SimWorld, ids: &[UnitId]| -> Vec<UnitId> {
            ids.iter()
                .copied()
                .filter(|&id| w.find_unit(id).is_some_and(|u| u.alive && u.owner == sender))
                .collect()
        };
        let sender_nation = self
            .player_state(sender)
            .map_or(self.player_nation, |p| p.nation);

        match cmd {
            PlayerCommand::MoveFormation {
                unit_ids,
                target_xz,
                mode,
                append,
                converge_on_point,
                formation,
            } => {
                let owned = filter_owned(self, unit_ids);
                if !owned.is_empty() {
                    self.issue_move_formation_ex(
                        map,
                        &owned,
                        *target_xz,
                        *mode,
                        *append,
                        *converge_on_point,
                        *formation,
                    );
                    self.mark_player_override(&owned);
                }
            }
            PlayerCommand::AttackTarget {
                unit_ids,
                target_id,
            } => {
                let owned = filter_owned(self, unit_ids);
                if !owned.is_empty() {
                    self.issue_attack_target(&owned, *target_id);
                    self.mark_player_override(&owned);
                }
            }
            PlayerCommand::FirePosition {
                unit_ids,
                target_xz,
                smoke,
            } => {
                let owned = filter_owned(self, unit_ids);
                if !owned.is_empty() {
                    self.issue_fire_position(&owned, *target_xz, *smoke);
                    self.mark_player_override(&owned);
                }
            }
            PlayerCommand::PopSmoke { unit_ids } => {
                let owned = filter_owned(self, unit_ids);
                if !owned.is_empty() {
                    self.issue_pop_smoke(&owned);
                }
            }
            PlayerCommand::Mount {
                unit_ids,
                transport_id,
            } => {
                let owned = filter_owned(self, unit_ids);
                let trans_ok = self
                    .find_unit(*transport_id)
                    .is_some_and(|t| t.alive && self.are_allies(sender, t.owner));
                if !owned.is_empty() && trans_ok {
                    self.issue_mount(map, &owned, *transport_id);
                    self.mark_player_override(&owned);
                }
            }
            PlayerCommand::UnloadOrDismount { unit_ids } => {
                let owned = filter_owned(self, unit_ids);
                if !owned.is_empty() {
                    self.issue_dismount_or_unload(map, &owned);
                }
            }
            PlayerCommand::Garrison {
                unit_ids,
                building_idx,
            } => {
                let owned = filter_owned(self, unit_ids);
                if !owned.is_empty() {
                    self.issue_garrison(map, &owned, *building_idx);
                    self.mark_player_override(&owned);
                }
            }
            PlayerCommand::Stop { unit_ids } => {
                let owned = filter_owned(self, unit_ids);
                if !owned.is_empty() {
                    self.issue_stop(&owned);
                }
            }
            PlayerCommand::CycleFireRule { unit_ids } => {
                let owned = filter_owned(self, unit_ids);
                if !owned.is_empty() {
                    let _ = self.cycle_fire_rule(&owned);
                }
            }
            PlayerCommand::LayMinefield {
                unit_ids,
                target_xz,
            } => {
                let owned = filter_owned(self, unit_ids);
                if !owned.is_empty() {
                    self.issue_lay_minefield(map, &owned, *target_xz);
                    self.mark_player_override(&owned);
                }
            }
            PlayerCommand::DeployBridge {
                unit_ids,
                target_xz,
            } => {
                let owned = filter_owned(self, unit_ids);
                if !owned.is_empty() && self.issue_deploy_bridge(map, &owned, *target_xz) {
                    self.mark_player_override(&owned);
                }
            }
            PlayerCommand::JetMission {
                unit_ids,
                mission,
                target_xz,
            } => {
                let owned = filter_owned(self, unit_ids);
                if !owned.is_empty() {
                    self.issue_jet_mission(&owned, *mission, *target_xz);
                }
            }
            PlayerCommand::BuyUpgrade(upg) => {
                if !self.uses_live_economy {
                    return;
                }
                if let Some(ps) = self.player_state(sender).cloned() {
                    let prereq_ok = upg.prereq().is_none_or(|pr| ps.tech.has(pr));
                    let cost = upg.cost_cp() as f32;
                    if !ps.tech.has(*upg)
                        && !ps.tech.is_blocked_by_sibling(*upg)
                        && prereq_ok
                        && ps.cp >= cost
                    {
                        if let Some(pm) = self.player_state_mut(sender) {
                            pm.cp -= cost;
                            pm.tech.unlocked.push(*upg);
                        }
                        if !self.is_multiplayer {
                            *self.cp_mut(sender_nation) -= cost;
                            if !self.tech_for(sender_nation).has(*upg) {
                                self.tech_mut(sender_nation).unlocked.push(*upg);
                            }
                        }
                        self.apply_doctrine_unit_bonuses(sender, sender_nation, *upg);
                        self.log_event(
                            Some(sender_nation),
                            format!("{} erforscht: {}!", ps.name, upg.label_de()),
                        );
                    }
                }
            }
            PlayerCommand::RequisitionUnit {
                archetype_id,
                rally_xz,
            } => {
                if !self.uses_live_economy {
                    return;
                }
                let Some(ps) = self.player_state(sender).cloned() else {
                    return;
                };
                let cfg = self.nation_cfg(ps.nation);
                let Some(arch) = cfg.units.iter().find(|a| &a.id == archetype_id).cloned() else {
                    return;
                };
                if ps.tech.max_unlocked_tier() < arch.tech_tier || ps.cp < arch.cost_cp as f32 {
                    return;
                }
                if let Some(pm) = self.player_state_mut(sender) {
                    pm.cp -= arch.cost_cp as f32;
                }
                let spawn_xz = if arch.role.is_helicopter() {
                    ps.homebase.helipad
                } else if arch.role.is_aircraft() {
                    ps.homebase.runway_start
                } else {
                    self.safe_spawn_xz(map, ps.homebase.center, arch.role.is_infantry())
                };
                let yaw = yaw_from_dir(
                    map.town_center[0] - spawn_xz[0],
                    map.town_center[1] - spawn_xz[1],
                );
                let pid = self.alloc_platoon_id();
                let uid = self.spawn_unit_for_player(
                    map,
                    pid,
                    sender,
                    ps.nation,
                    arch.clone(),
                    format_callsign(ps.nation, arch.role, self.next_unit_id as usize),
                    spawn_xz,
                    yaw,
                );
                self.platoons.push(Platoon {
                    id: pid,
                    nation: ps.nation,
                    owner: sender,
                    name: "Verstärkung".to_string(),
                    role_summary: arch.role.short_tag_de().to_string(),
                    unit_ids: vec![uid],
                });
                if let Some(rally) = *rally_xz {
                    if arch.role.is_aircraft() {
                        let m = if arch.role.is_strike_aircraft() {
                            JetMission::CloseAirSupport
                        } else {
                            JetMission::AirSuperiority
                        };
                        self.issue_jet_mission(&[uid], m, Some(rally));
                    } else {
                        self.issue_move_formation(map, &[uid], rally, OrderMoveMode::AttackMove);
                    }
                }
            }
            PlayerCommand::CallAirstrike {
                archetype_id,
                target_xz,
            } => {
                let _ = self.call_airstrike_for_player(map, sender, sender_nation, archetype_id, *target_xz);
            }
            PlayerCommand::CallReconDrone { target_xz } => {
                if !self.is_multiplayer {
                    let _ = self.call_recon_drone(map, sender_nation, *target_xz);
                } else if let Some(ps) = self.player_state(sender).cloned() {
                    let has_active = self.drones.iter().any(|d| d.owner == sender);
                    if ps.tech.has_recon_drone()
                        && !has_active
                        && ps.drone_cooldown <= 0.0
                        && (!self.uses_live_economy || ps.cp >= 110.0)
                    {
                        let live_econ = self.uses_live_economy;
                        if let Some(pm) = self.player_state_mut(sender) {
                            if live_econ {
                                pm.cp -= 110.0;
                            }
                            pm.drone_cooldown = 95.0;
                        }
                        let center = [
                            target_xz[0].clamp(40.0, map.size_m - 40.0),
                            target_xz[1].clamp(40.0, map.size_m - 40.0),
                        ];
                        let orbit_r = 85.0;
                        let px = center[0] + orbit_r;
                        let pz = center[1];
                        let py = sample_walkable_y(map, px, pz) + 105.0;
                        let id = self.next_drone_id;
                        self.next_drone_id += 1;
                        self.drones.push(ReconDrone {
                            id,
                            nation: ps.nation,
                            owner: sender,
                            center,
                            pos: [px, py, pz],
                            yaw: 0.0,
                            orbit_angle: 0.0,
                            remaining_sec: 35.0,
                            hp: 28.0,
                            max_hp: 28.0,
                        });
                        self.log_event(
                            Some(ps.nation),
                            format!(
                                "{} startet Aufklärungsdrohne ({:.0}, {:.0}) — 35 s / 380 m Sektor!",
                                ps.name, center[0], center[1]
                            ),
                        );
                    }
                }
            }
            PlayerCommand::AssignTaskforce {
                slot,
                unit_ids,
                stance,
                objective_xz,
            } => {
                let owned = filter_owned(self, unit_ids);
                if !owned.is_empty() {
                    self.assign_to_taskforce(*slot, &owned, *stance, *objective_xz);
                }
            }
            PlayerCommand::SetTaskforceStance { tf_id, stance } => {
                if self
                    .taskforces
                    .iter()
                    .any(|t| t.id == *tf_id && t.owner == sender)
                {
                    self.set_taskforce_stance(*tf_id, *stance);
                }
            }
            PlayerCommand::SetTaskforceObjective {
                tf_id,
                objective_xz,
            } => {
                if self
                    .taskforces
                    .iter()
                    .any(|t| t.id == *tf_id && t.owner == sender)
                {
                    self.set_taskforce_objective(*tf_id, *objective_xz);
                }
            }
            PlayerCommand::RemoveUnitFromTaskforce(uid) => {
                if self.find_unit(*uid).is_some_and(|u| u.owner == sender) {
                    self.remove_unit_from_taskforce(*uid);
                }
            }
            PlayerCommand::AutoOrganizeTaskforces => {
                self.auto_organize_taskforces(map, sender_nation);
            }
            PlayerCommand::AssignUnassignedToTaskforces => {
                self.assign_unassigned_to_taskforces(map, sender_nation);
            }
            PlayerCommand::DisbandAllTaskforces => {
                self.disband_all_taskforces(sender_nation);
            }
            PlayerCommand::DisbandTaskforce(tf_id) => {
                if self
                    .taskforces
                    .iter()
                    .any(|t| t.id == *tf_id && t.owner == sender)
                {
                    self.disband_taskforce(*tf_id);
                }
            }
            PlayerCommand::SkipPrepTime => {
                self.skip_prep_time();
            }
            PlayerCommand::SetSimSpeed(_) => {
                // Host handles sim speed directly in the app loop.
            }
            PlayerCommand::DirectControlStep {
                unit_id,
                move_fwd,
                turn_right,
                climb,
                aim_yaw,
                aim_pitch,
                fire_primary,
                fire_secondary,
                dt,
            } => {
                if self.find_unit(*unit_id).is_some_and(|u| u.alive && u.owner == sender) {
                    self.direct_control_move(
                        map,
                        building_grid,
                        *unit_id,
                        *move_fwd,
                        *turn_right,
                        *climb,
                        *aim_yaw,
                        (*dt).clamp(0.0, 0.1),
                    );
                    if *fire_primary || *fire_secondary {
                        let cp = aim_pitch.cos();
                        let dir = [aim_yaw.sin() * cp, aim_pitch.sin(), aim_yaw.cos() * cp];
                        self.direct_control_fire(map, *unit_id, dir, *fire_secondary);
                    }
                }
            }
        }
    }

    pub fn capture_net_snapshot(&mut self, sim_speed: f32) -> NetWorldSnapshot {
        self.snapshot_seq = self.snapshot_seq.wrapping_add(1);
        let damaged_buildings: Vec<(u32, f32)> = self
            .building_hp
            .iter()
            .zip(self.building_max_hp.iter())
            .enumerate()
            .filter_map(|(i, (&hp, &max_hp))| {
                if hp < max_hp - 0.01 {
                    Some((i as u32, hp))
                } else {
                    None
                }
            })
            .collect();
        let units: Vec<NetUnit> = self
            .units
            .iter()
            .map(|u| NetUnit {
                id: u.id,
                platoon_id: u.platoon_id,
                nation: u.nation,
                owner: u.owner,
                archetype_id: u.archetype.id.clone(),
                callsign: u.callsign.clone(),
                pos: u.pos,
                vel: u.vel,
                hull_yaw: u.hull_yaw,
                turret_yaw: u.turret_yaw,
                hp: u.hp,
                max_hp: u.max_hp,
                morale: u.morale,
                ammo: u.ammo,
                atgm_ammo: u.atgm_ammo,
                fuel: u.fuel,
                smoke_charges: u.smoke_charges,
                recoil: u.recoil,
                hit_flash: u.hit_flash,
                alive: u.alive,
                wreck_smoke_timer: u.wreck_smoke_timer,
                garrisoned_building: u.garrisoned_building,
                loaded_in: u.loaded_in,
                passengers: u.passengers.clone(),
                order: u.order,
                waypoints: u.waypoints.clone(),
                current_target: u.current_target,
                spotted_by_player: u.spotted_by_player,
                spotted_by_enemy: u.spotted_by_enemy,
                spotted_mask: u.spotted_mask,
                firing_reveal_timer: u.firing_reveal_timer,
                last_known_pos: u.last_known_pos,
                last_known_timer: u.last_known_timer,
                kills: u.kills,
                altitude_m: u.altitude_m,
                rotor_angle: u.rotor_angle,
                flares: u.flares,
                supply_remaining: u.supply_remaining,
                taskforce_id: u.taskforce_id,
                airstrike_stage: u.airstrike_stage,
                airstrike_target: u.airstrike_target,
                fire_rule: u.fire_rule,
                stationary_sec: u.stationary_sec,
                concealed_level: u.concealed_level,
                aps_charges: u.aps_charges,
                mine_kits: u.mine_kits,
                bridge_kits: u.bridge_kits,
                pending_air_unload: u.pending_air_unload,
                cur_speed_mps: u.cur_speed_mps,
                jet_mission: u.jet_mission,
                bank_angle: u.bank_angle,
                afterburner: u.afterburner,
                player_override: u.player_override,
            })
            .collect();

        NetWorldSnapshot {
            tick_seq: self.snapshot_seq,
            sim_time_sec: self.sim_time_sec,
            match_duration_sec: self.match_duration_sec,
            prep_time_remaining: self.prep_time_remaining,
            defense_timer_sec: self.defense_timer_sec,
            vp_limit: self.vp_limit,
            team_vp: self.team_vp,
            outcome: self.outcome.clone(),
            stats: self.stats,
            weather: self.weather,
            weather_blend: self.weather_blend,
            fog_of_war_enabled: self.fog_of_war_enabled,
            uses_live_economy: self.uses_live_economy,
            sim_speed,
            players: self.players.clone(),
            units,
            platoons: self.platoons.clone(),
            taskforces: self.taskforces.clone(),
            zones: self.zones.clone(),
            projectiles: self.projectiles.clone(),
            smoke_clouds: self.smoke_clouds.clone(),
            explosions: self.explosions.clone(),
            minefields: self.minefields.clone(),
            temp_bridges: self.temp_bridges.clone(),
            drones: self.drones.clone(),
            counter_battery_pings: self.counter_battery_pings.clone(),
            damaged_buildings,
            combat_log: self.combat_log.clone(),
        }
    }

    pub fn apply_net_snapshot(&mut self, snap: NetWorldSnapshot, _map: &MapData) {
        self.snapshot_seq = snap.tick_seq;
        self.sim_time_sec = snap.sim_time_sec;
        self.match_duration_sec = snap.match_duration_sec;
        self.prep_time_remaining = snap.prep_time_remaining;
        self.defense_timer_sec = snap.defense_timer_sec;
        self.vp_limit = snap.vp_limit;
        self.team_vp = snap.team_vp;
        self.vp_deu = snap.team_vp[0];
        self.vp_rus = snap.team_vp[1];
        self.outcome = snap.outcome;
        self.stats = snap.stats;
        self.weather = snap.weather;
        self.weather_blend = snap.weather_blend;
        self.fog_of_war_enabled = snap.fog_of_war_enabled;
        self.uses_live_economy = snap.uses_live_economy;
        self.players = snap.players;
        self.platoons = snap.platoons;
        self.taskforces = snap.taskforces;
        self.zones = snap.zones;
        self.projectiles = snap.projectiles;
        self.smoke_clouds = snap.smoke_clouds;
        self.explosions = snap.explosions;
        self.minefields = snap.minefields;
        self.temp_bridges = snap.temp_bridges;
        self.drones = snap.drones;
        self.counter_battery_pings = snap.counter_battery_pings;
        self.combat_log = snap.combat_log;

        let mut bldg_changed = false;
        for (bi, hp) in snap.damaged_buildings {
            if let Some(slot) = self.building_hp.get_mut(bi as usize) {
                if (*slot - hp).abs() > 0.05 {
                    *slot = hp;
                    bldg_changed = true;
                }
            }
        }
        if bldg_changed {
            self.building_damage_version = self.building_damage_version.wrapping_add(1);
        }

        let mut rebuilt = Vec::with_capacity(snap.units.len());
        for nu in snap.units {
            let cfg = self.nation_cfg(nu.nation);
            let Some(arch) = cfg
                .units
                .iter()
                .find(|a| a.id == nu.archetype_id)
                .cloned()
            else {
                continue;
            };
            rebuilt.push(SimUnit {
                id: nu.id,
                platoon_id: nu.platoon_id,
                nation: nu.nation,
                owner: nu.owner,
                archetype: arch,
                callsign: nu.callsign,
                pos: nu.pos,
                vel: nu.vel,
                hull_yaw: nu.hull_yaw,
                turret_yaw: nu.turret_yaw,
                hp: nu.hp,
                max_hp: nu.max_hp,
                morale: nu.morale,
                ammo: nu.ammo,
                atgm_ammo: nu.atgm_ammo,
                fuel: nu.fuel,
                smoke_charges: nu.smoke_charges,
                reload_timer: 0.0,
                atgm_reload_timer: 0.0,
                aim_timer: 0.0,
                recoil: nu.recoil,
                hit_flash: nu.hit_flash,
                combat_repair_delay: 0.0,
                alive: nu.alive,
                wreck_smoke_timer: nu.wreck_smoke_timer,
                garrisoned_building: nu.garrisoned_building,
                loaded_in: nu.loaded_in,
                passengers: nu.passengers,
                order: nu.order,
                waypoints: nu.waypoints,
                current_target: nu.current_target,
                spotted_by_player: nu.spotted_by_player,
                spotted_by_enemy: nu.spotted_by_enemy,
                spotted_mask: nu.spotted_mask,
                firing_reveal_timer: nu.firing_reveal_timer,
                last_known_pos: nu.last_known_pos,
                last_known_timer: nu.last_known_timer,
                kills: nu.kills,
                altitude_m: nu.altitude_m,
                rotor_angle: nu.rotor_angle,
                flares: nu.flares,
                supply_remaining: nu.supply_remaining,
                taskforce_id: nu.taskforce_id,
                airstrike_stage: nu.airstrike_stage,
                airstrike_target: nu.airstrike_target,
                fire_rule: nu.fire_rule,
                stationary_sec: nu.stationary_sec,
                concealed_level: nu.concealed_level,
                aps_charges: nu.aps_charges,
                aps_cooldown: 0.0,
                auto_smoke_cooldown: 0.0,
                mine_kits: nu.mine_kits,
                mine_slow_timer: 0.0,
                repath_cooldown: 0.0,
                stuck_timer: 0.0,
                cur_speed_mps: nu.cur_speed_mps,
                bridge_kits: nu.bridge_kits,
                pending_air_unload: nu.pending_air_unload,
                jet_mission: nu.jet_mission,
                bank_angle: nu.bank_angle,
                afterburner: nu.afterburner,
                player_override: nu.player_override,
                spotted_timers: [0.0; MAX_PLAYERS],
            });
        }
        self.units = rebuilt;
    }

    /// Lightweight visual extrapolation between 15 Hz LAN snapshots for silky 60 FPS client motion.
    pub fn extrapolate_client_visuals(&mut self, dt: f32, map: &MapData) {
        let dt = dt.clamp(0.0, 0.06);
        for u in &mut self.units {
            if !u.alive || u.is_embarked() || u.garrisoned_building.is_some() {
                continue;
            }
            if u.archetype.role.is_helicopter() {
                u.rotor_angle = (u.rotor_angle + 18.0 * dt) % (2.0 * PI);
            }
            let spd2 = u.vel[0] * u.vel[0] + u.vel[2] * u.vel[2];
            if spd2 > 0.25 {
                u.pos[0] = (u.pos[0] + u.vel[0] * dt).clamp(4.0, map.size_m - 4.0);
                u.pos[2] = (u.pos[2] + u.vel[2] * dt).clamp(4.0, map.size_m - 4.0);
            }
            u.recoil = (u.recoil - 4.0 * dt).max(0.0);
            u.hit_flash = (u.hit_flash - 2.5 * dt).max(0.0);
        }
        for p in &mut self.projectiles {
            p.prev_pos = p.pos;
            p.pos[0] += p.vel[0] * dt;
            p.pos[1] += p.vel[1] * dt;
            p.pos[2] += p.vel[2] * dt;
            p.vel[1] -= p.gravity * dt;
            p.age += dt;
        }
        self.update_visual_fx(dt);
    }
}

#[inline]
pub(crate) fn default_owner_for_nation(nation: NationId) -> PlayerId {
    match nation {
        NationId::Germany | NationId::France | NationId::Britain => PlayerId(0),
        NationId::Russia | NationId::China => PlayerId(1),
    }
}

// ---------------------------------------------------------------------------
// Spawn & Tactical Terrain Search Helpers
// ---------------------------------------------------------------------------

struct PendingShot {
    shooter_idx: usize,
    target_idx: Option<usize>,
    target_pos: [f32; 3],
    kind: ProjectileKind,
    use_atgm: bool,
    morale_state: MoraleState,
    ambush_bonus: bool,
}

fn building_max_hp_for_kind(kind: BuildingKind) -> f32 {
    match kind {
        BuildingKind::HilltopRuin => 0.0,
        BuildingKind::SuburbanHouse | BuildingKind::FarmhouseBarn => 140.0,
        BuildingKind::AltstadtRowhouse
        | BuildingKind::FachwerkHouse
        | BuildingKind::CornerTownhouse => 200.0,
        BuildingKind::PlattenbauBlock
        | BuildingKind::IndustrialWarehouse
        | BuildingKind::Rathaus
        | BuildingKind::Church => 340.0,
    }
}

/// Two-step iterative predictive lead point for moving targets (AA flak & direct-fire guns).
fn compute_lead_pos(
    muzzle: [f32; 3],
    target_pos: [f32; 3],
    target_vel: [f32; 3],
    proj_speed: f32,
    lead_factor: f32,
) -> [f32; 3] {
    let spd = proj_speed.max(100.0);
    let mut lead = target_pos;
    for _ in 0..2 {
        let dx = lead[0] - muzzle[0];
        let dy = lead[1] - muzzle[1];
        let dz = lead[2] - muzzle[2];
        let dist = (dx * dx + dy * dy + dz * dz).sqrt();
        let t = (dist / spd).clamp(0.0, 4.5) * lead_factor;
        lead = [
            target_pos[0] + target_vel[0] * t,
            target_pos[1] + target_vel[1] * t,
            target_pos[2] + target_vel[2] * t,
        ];
    }
    lead
}

fn is_steep_cliff_only(map: &MapData, x: f32, z: f32) -> bool {
    let sidx = map.surface_index(x, z);
    let on_road = map.road_mask[sidx] > 24
        || matches!(
            map.terrain_kind[sidx],
            TerrainKind::AsphaltRoad | TerrainKind::DirtTrack | TerrainKind::BridgeDeck
        );
    let n = map.sample_normal(x, z);
    let ny = n[1].clamp(0.001, 1.0);
    let slope = (n[0] * n[0] + n[2] * n[2]).sqrt() / ny;
    slope > if on_road { 0.95 } else { 0.56 }
}

/// Finds the shortest valid bank-to-bank bridge span (`18..=135m` across water with gentle dry banks).
pub fn find_bridge_span(map: &MapData, click_xz: [f32; 2]) -> Option<([f32; 2], [f32; 2], f32)> {
    if !map.river_enabled {
        return None;
    }
    let water_y = map.water_level;
    // If the player clicked a riverbank, nudge the seed point into the nearest water cell within 35m.
    let mut seed = click_xz;
    if map.sample_height(seed[0], seed[1]) >= water_y + 0.25 {
        let mut best_d = f32::INFINITY;
        let mut found = None;
        for r in (4..=36).step_by(4) {
            for a_i in 0..16 {
                let a = (a_i as f32) * (std::f32::consts::TAU / 16.0);
                let px = (click_xz[0] + a.cos() * r as f32).clamp(6.0, map.size_m - 6.0);
                let pz = (click_xz[1] + a.sin() * r as f32).clamp(6.0, map.size_m - 6.0);
                if map.sample_height(px, pz) < water_y - 0.15 {
                    let d = r as f32;
                    if d < best_d {
                        best_d = d;
                        found = Some([px, pz]);
                    }
                }
            }
            if found.is_some() {
                break;
            }
        }
        seed = found?;
    }

    let is_dry_bank = |x: f32, z: f32| -> bool {
        if x < 6.0 || z < 6.0 || x > map.size_m - 6.0 || z > map.size_m - 6.0 {
            return false;
        }
        let h = map.sample_height(x, z);
        if h < water_y + 0.6 {
            return false;
        }
        let n = map.sample_normal(x, z);
        let slope_deg = n[1].clamp(-1.0, 1.0).acos().to_degrees();
        slope_deg <= 28.0
    };

    let mut best: Option<(f32, [f32; 2], [f32; 2], f32)> = None;
    for ai in 0..12 {
        let ang = (ai as f32) * (PI / 12.0);
        let dx = ang.cos();
        let dz = ang.sin();
        let mut d_pos = None;
        let mut d_neg = None;
        for step in (2..=90).step_by(2) {
            let s = step as f32;
            if d_pos.is_none() && is_dry_bank(seed[0] + dx * s, seed[1] + dz * s) {
                d_pos = Some(s);
            }
            if d_neg.is_none() && is_dry_bank(seed[0] - dx * s, seed[1] - dz * s) {
                d_neg = Some(s);
            }
            if d_pos.is_some() && d_neg.is_some() {
                break;
            }
        }
        let (Some(dp), Some(dn)) = (d_pos, d_neg) else {
            continue;
        };
        let raw_len = dp + dn;
        let total_len = raw_len + 8.0; // extend 4m onto each dry bank
        if !(18.0..=135.0).contains(&total_len) {
            continue;
        }
        let start = [
            (seed[0] - dx * (dn + 4.0)).clamp(4.0, map.size_m - 4.0),
            (seed[1] - dz * (dn + 4.0)).clamp(4.0, map.size_m - 4.0),
        ];
        let end = [
            (seed[0] + dx * (dp + 4.0)).clamp(4.0, map.size_m - 4.0),
            (seed[1] + dz * (dp + 4.0)).clamp(4.0, map.size_m - 4.0),
        ];
        let hs = map.sample_height(start[0], start[1]);
        let he = map.sample_height(end[0], end[1]);
        let deck_y = hs.max(he).max(water_y + 2.4);
        if best.map_or(true, |(bl, _, _, _)| total_len < bl) {
            best = Some((total_len, start, end, deck_y));
        }
    }
    best.map(|(_, s, e, y)| (s, e, y))
}

fn is_water_or_steep_cliff(map: &MapData, x: f32, z: f32) -> bool {
    if is_on_bridge_deck(map, x, z).is_some() {
        return false;
    }
    let h = map.sample_height(x, z);
    let sidx = map.surface_index(x, z);
    let terrain = map.terrain_kind[sidx];
    if h < map.water_level + 0.05
        || (terrain == TerrainKind::RiverBed && h < map.water_level + 0.12)
    {
        return true;
    }
    let n = map.sample_normal(x, z);
    let ny = n[1].clamp(0.001, 1.0);
    let slope = (n[0] * n[0] + n[2] * n[2]).sqrt() / ny;
    let on_road = map.road_mask[sidx] > 24
        || matches!(
            terrain,
            TerrainKind::AsphaltRoad | TerrainKind::DirtTrack | TerrainKind::BridgeDeck
        );
    slope > if on_road { 0.95 } else { 0.48 }
}

fn classify_primary_projectile(arch: &UnitArchetype) -> ProjectileKind {
    if arch.is_indirect {
        ProjectileKind::ArtilleryHe
    } else if arch.role == UnitRole::AirDefense || arch.role.is_interceptor() {
        ProjectileKind::AaTracer
    } else if arch.role.is_infantry() {
        ProjectileKind::SmallArms
    } else if arch.role == UnitRole::AtgmTeam {
        ProjectileKind::Atgm
    } else if arch.role == UnitRole::MainBattleTank
        || (arch.role == UnitRole::Recon && arch.penetration_mm >= 300.0)
    {
        ProjectileKind::Apfsds
    } else {
        ProjectileKind::Autocannon
    }
}

fn morale_reload_mult(state: MoraleState) -> f32 {
    match state {
        MoraleState::Steady => 1.0,
        MoraleState::Shaken => 1.15,
        MoraleState::Pinned => 1.80,
        MoraleState::Panicked => 2.50,
    }
}

pub(crate) fn format_callsign(nation: NationId, role: UnitRole, idx: usize) -> String {
    match (nation, role) {
        (NationId::Germany, UnitRole::MainBattleTank) => format!("Leo-{}", 11 + idx),
        (NationId::Germany, UnitRole::InfantryFightingVehicle) => format!("Puma-{}", 21 + idx),
        (NationId::Germany, UnitRole::LineInfantry) => format!("PzGren-{}", 21 + idx),
        (NationId::Germany, UnitRole::Recon) => format!("Fennek-{}", 31 + idx),
        (NationId::Germany, UnitRole::SelfPropelledArtillery) => format!("PzH-{}", 41 + idx),
        (NationId::Germany, UnitRole::AirDefense) => format!("Gepard-{}", 51 + idx),
        (NationId::Germany, UnitRole::AtgmTeam) => format!("Wiesel-{}", 61 + idx),
        (NationId::Germany, UnitRole::Logistics) => format!("KAT1-{}", 71 + idx),
        (NationId::Germany, UnitRole::BridgeLayer) => format!("Biber-{}", 75 + idx),
        (NationId::Germany, UnitRole::AttackHelicopter) => format!("Tiger-{}", 81 + idx),
        (NationId::Germany, UnitRole::TransportHelicopter) => format!("NH90-{}", 85 + idx),
        (NationId::Germany, UnitRole::StrikeAircraft) => format!("Tornado-{}", 91 + idx),
        (NationId::Germany, UnitRole::InterceptorAircraft) => format!("EF2000-{}", 95 + idx),
        (NationId::Russia, UnitRole::MainBattleTank) => format!("T90-{}", 11 + idx),
        (NationId::Russia, UnitRole::InfantryFightingVehicle) => format!("BMP-{}", 21 + idx),
        (NationId::Russia, UnitRole::LineInfantry) => format!("MotSch-{}", 21 + idx),
        (NationId::Russia, UnitRole::Recon) => format!("BRDM-{}", 31 + idx),
        (NationId::Russia, UnitRole::SelfPropelledArtillery) => format!("Msta-{}", 41 + idx),
        (NationId::Russia, UnitRole::AirDefense) => format!("Tunguska-{}", 51 + idx),
        (NationId::Russia, UnitRole::AtgmTeam) => format!("Shturm-{}", 61 + idx),
        (NationId::Russia, UnitRole::Logistics) => format!("Ural-{}", 71 + idx),
        (NationId::Russia, UnitRole::BridgeLayer) => format!("MTU-{}", 75 + idx),
        (NationId::Russia, UnitRole::AttackHelicopter) => format!("Ka52-{}", 81 + idx),
        (NationId::Russia, UnitRole::TransportHelicopter) => format!("Mi8-{}", 85 + idx),
        (NationId::Russia, UnitRole::StrikeAircraft) => format!("Su25-{}", 91 + idx),
        (NationId::Russia, UnitRole::InterceptorAircraft) => format!("Su27-{}", 95 + idx),
        (NationId::China, UnitRole::MainBattleTank) => format!("ZTZ99-{}", 11 + idx),
        (NationId::China, UnitRole::InfantryFightingVehicle) => format!("ZBD04-{}", 21 + idx),
        (NationId::China, UnitRole::LineInfantry) => format!("PLA-{}", 21 + idx),
        (NationId::China, UnitRole::Recon) => format!("ZBL08-{}", 31 + idx),
        (NationId::China, UnitRole::SelfPropelledArtillery) => format!("PLZ05-{}", 41 + idx),
        (NationId::China, UnitRole::AirDefense) => format!("PGZ09-{}", 51 + idx),
        (NationId::China, UnitRole::AtgmTeam) => format!("AFT10-{}", 61 + idx),
        (NationId::China, UnitRole::Logistics) => format!("SX21-{}", 71 + idx),
        (NationId::China, UnitRole::BridgeLayer) => format!("GQL11-{}", 75 + idx),
        (NationId::China, UnitRole::AttackHelicopter) => format!("WZ10-{}", 81 + idx),
        (NationId::China, UnitRole::TransportHelicopter) => format!("Z8-{}", 85 + idx),
        (NationId::China, UnitRole::StrikeAircraft) => format!("JH7-{}", 91 + idx),
        (NationId::China, UnitRole::InterceptorAircraft) => format!("J10C-{}", 95 + idx),
        (NationId::France, UnitRole::MainBattleTank) => format!("Leclerc-{}", 11 + idx),
        (NationId::France, UnitRole::InfantryFightingVehicle) => format!("VBCI-{}", 21 + idx),
        (NationId::France, UnitRole::LineInfantry) => format!("Chass-{}", 21 + idx),
        (NationId::France, UnitRole::Recon) => format!("AMX10-{}", 31 + idx),
        (NationId::France, UnitRole::SelfPropelledArtillery) => format!("CAESAR-{}", 41 + idx),
        (NationId::France, UnitRole::AirDefense) => format!("Crotale-{}", 51 + idx),
        (NationId::France, UnitRole::AtgmTeam) => format!("Meph-{}", 61 + idx),
        (NationId::France, UnitRole::Logistics) => format!("TRM-{}", 71 + idx),
        (NationId::France, UnitRole::BridgeLayer) => format!("SPRAT-{}", 75 + idx),
        (NationId::France, UnitRole::AttackHelicopter) => format!("Tigre-{}", 81 + idx),
        (NationId::France, UnitRole::TransportHelicopter) => format!("Caracal-{}", 85 + idx),
        (NationId::France, UnitRole::StrikeAircraft) => format!("M2000-{}", 91 + idx),
        (NationId::France, UnitRole::InterceptorAircraft) => format!("Rafale-{}", 95 + idx),
        (NationId::Britain, UnitRole::MainBattleTank) => format!("Chally-{}", 11 + idx),
        (NationId::Britain, UnitRole::InfantryFightingVehicle) => format!("Warrior-{}", 21 + idx),
        (NationId::Britain, UnitRole::LineInfantry) => format!("Rifles-{}", 21 + idx),
        (NationId::Britain, UnitRole::Recon) => format!("Scim-{}", 31 + idx),
        (NationId::Britain, UnitRole::SelfPropelledArtillery) => format!("AS90-{}", 41 + idx),
        (NationId::Britain, UnitRole::AirDefense) => format!("Stormer-{}", 51 + idx),
        (NationId::Britain, UnitRole::AtgmTeam) => format!("Striker-{}", 61 + idx),
        (NationId::Britain, UnitRole::Logistics) => format!("MANSV-{}", 71 + idx),
        (NationId::Britain, UnitRole::BridgeLayer) => format!("Titan-{}", 75 + idx),
        (NationId::Britain, UnitRole::AttackHelicopter) => format!("Apache-{}", 81 + idx),
        (NationId::Britain, UnitRole::TransportHelicopter) => format!("Merlin-{}", 85 + idx),
        (NationId::Britain, UnitRole::StrikeAircraft) => format!("Harrier-{}", 91 + idx),
        (NationId::Britain, UnitRole::InterceptorAircraft) => format!("Typhoon-{}", 95 + idx),
        _ => format!("{}-{}", nation_code(nation), 51 + idx),
    }
}

#[inline]
fn taskforce_slot_name(slot: usize) -> &'static str {
    match slot {
        0 => "KG Alpha",
        1 => "KG Bravo",
        2 => "KG Charlie",
        _ => "KG Delta",
    }
}

#[inline]
pub(crate) fn order_target_dist(order: UnitOrder, desired: [f32; 2]) -> f32 {
    match order {
        UnitOrder::MoveTo { target }
        | UnitOrder::AttackMove { target }
        | UnitOrder::ReverseTo { target }
        | UnitOrder::FirePosition { target, .. }
        | UnitOrder::LayMinefield { target }
        | UnitOrder::DeployBridge { target }
        | UnitOrder::AirPatrol { center: target } => dist_xz(target, desired),
        UnitOrder::Idle => f32::INFINITY,
        UnitOrder::AttackTarget { .. }
        | UnitOrder::GarrisonBuilding { .. }
        | UnitOrder::MountTransport { .. } => 0.0,
    }
}

pub(crate) fn nearest_point(origin: [f32; 2], points: &[[f32; 2]]) -> [f32; 2] {
    let mut best = points[0];
    let mut best_d = dist_xz(origin, best);
    for &p in &points[1..] {
        let d = dist_xz(origin, p);
        if d < best_d {
            best = p;
            best_d = d;
        }
    }
    best
}

fn find_spawn_axis(map: &MapData) -> [f32; 2] {
    if map.river_enabled && map.river_centerline.len() >= 2 {
        let tc = map.town_center;
        let mut best_i = 0usize;
        let mut best_d = f32::INFINITY;
        for (i, &pt) in map.river_centerline.iter().enumerate() {
            let d = dist_xz(tc, pt);
            if d < best_d {
                best_d = d;
                best_i = i;
            }
        }
        let i0 = best_i.saturating_sub(1);
        let i1 = (best_i + 1).min(map.river_centerline.len() - 1);
        let p0 = map.river_centerline[i0];
        let p1 = map.river_centerline[i1];
        let tx = p1[0] - p0[0];
        let tz = p1[1] - p0[1];
        let len = (tx * tx + tz * tz).sqrt();
        if len > 1.0 {
            let mut nx = -tz / len;
            let mut nz = tx / len;
            if nx < 0.0 || (nx.abs() < 1e-4 && nz < 0.0) {
                nx = -nx;
                nz = -nz;
            }
            return [nx, nz];
        }
    }
    [1.0, 0.0]
}

fn compute_exterior_connected(veh_cost: &[f32], res: usize) -> Vec<bool> {
    let count = res * res;
    let mut visited = vec![false; count];
    let mut queue = std::collections::VecDeque::new();
    for i in 0..res {
        for (cx, cz) in [(i, 0), (i, res - 1), (0, i), (res - 1, i)] {
            let idx = cz * res + cx;
            if veh_cost[idx].is_finite() && !visited[idx] {
                visited[idx] = true;
                queue.push_back((cx, cz));
            }
        }
    }
    while let Some((cx, cz)) = queue.pop_front() {
        for (dx, dz) in [(1i32, 0i32), (-1, 0), (0, 1), (0, -1)] {
            let nx = cx as i32 + dx;
            let nz = cz as i32 + dz;
            if nx < 0 || nz < 0 || nx >= res as i32 || nz >= res as i32 {
                continue;
            }
            let nux = nx as usize;
            let nuz = nz as usize;
            let nidx = nuz * res + nux;
            if !visited[nidx] && veh_cost[nidx].is_finite() {
                visited[nidx] = true;
                queue.push_back((nux, nuz));
            }
        }
    }
    visited
}

fn pick_fair_zone_center(
    map: &MapData,
    nav: &NavGrid,
    desired: [f32; 2],
    deu_anchor: [f32; 2],
    rus_anchor: [f32; 2],
    existing: &[[f32; 2]],
    is_landmark: bool,
) -> [f32; 2] {
    let margin = (map.size_m * 0.09).clamp(60.0, 180.0);
    let d_bases = dist_xz(deu_anchor, rus_anchor).max(200.0);
    let landmark_tol = (d_bases * 0.085).max(85.0);
    let bisector_tol = (d_bases * 0.06).max(65.0);

    let min_sep_ok = |p: [f32; 2]| existing.iter().all(|&e| dist_xz(p, e) >= 280.0);
    let skew_of = |p: [f32; 2]| (dist_xz(p, deu_anchor) - dist_xz(p, rus_anchor)).abs();

    if is_landmark
        && skew_of(desired) <= landmark_tol
        && min_sep_ok(desired)
        && nav.is_passable_xz(desired[0], desired[1], false)
    {
        return desired;
    }

    let mid = [
        0.5 * (deu_anchor[0] + rus_anchor[0]),
        0.5 * (deu_anchor[1] + rus_anchor[1]),
    ];
    let ax = rus_anchor[0] - deu_anchor[0];
    let az = rus_anchor[1] - deu_anchor[1];
    let alen = (ax * ax + az * az).sqrt().max(1.0);
    let px = -az / alen;
    let pz = ax / alen;

    // Sample perpendicular bisector points close to `desired` first, preferring open exterior terrain.
    let desired_proj = (desired[0] - mid[0]) * px + (desired[1] - mid[1]) * pz;
    let mut best: Option<([f32; 2], f32)> = None;
    let max_lat = (map.size_m * 0.34).min(950.0);
    for step in -24..=24 {
        let lat = step as f32 * (max_lat / 24.0);
        let base_x = (mid[0] + px * lat).clamp(margin, map.size_m - margin);
        let base_z = (mid[1] + pz * lat).clamp(margin, map.size_m - margin);
        for off_a in [0.0f32, -45.0, 45.0, -90.0, 90.0] {
            let cx = (base_x + (ax / alen) * off_a).clamp(margin, map.size_m - margin);
            let cz = (base_z + (az / alen) * off_a).clamp(margin, map.size_m - margin);
            let p = [cx, cz];
            if !nav.is_passable_xz(cx, cz, false) || !nav.is_exterior_connected(p) {
                continue;
            }
            if skew_of(p) > bisector_tol || !min_sep_ok(p) {
                continue;
            }
            let near_desired = (lat - desired_proj).abs() * 0.25 + off_a.abs() * 0.35;
            let b_pen = if is_point_near_any_building(map, cx, cz, 8.0) {
                160.0
            } else {
                0.0
            };
            let score = near_desired + skew_of(p) * 1.4 + b_pen;
            if best.map_or(true, |(_, bs)| score < bs) {
                best = Some((p, score));
            }
        }
    }
    if let Some((bp, _)) = best {
        return bp;
    }
    // Guaranteed fallback on bisector midpoint.
    let mut fallback = [
        (mid[0] + px * desired_proj.clamp(-max_lat * 0.7, max_lat * 0.7))
            .clamp(margin, map.size_m - margin),
        (mid[1] + pz * desired_proj.clamp(-max_lat * 0.7, max_lat * 0.7))
            .clamp(margin, map.size_m - margin),
    ];
    if !nav.is_passable_xz(fallback[0], fallback[1], false) {
        if let Some(np) = nav.nearest_passable_xz(fallback, false, 32) {
            fallback = np;
        }
    }
    fallback
}

fn find_exterior_defense_spawn(
    map: &MapData,
    nav: &NavGrid,
    tc: [f32; 2],
    attacker_anchor: [f32; 2],
) -> [f32; 2] {
    let dx = attacker_anchor[0] - tc[0];
    let dz = attacker_anchor[1] - tc[1];
    let dlen = (dx * dx + dz * dz).sqrt().max(1.0);
    let fx = dx / dlen;
    let fz = dz / dlen;
    let base_ang = fz.atan2(fx);
    let margin = (map.size_m * 0.06).clamp(32.0, 120.0);

    // Search open, exterior-connected perimeter clearings 110..210m outside the Altstadt courtyard core.
    for dist_r in [135.0f32, 165.0, 110.0, 195.0, 225.0, 260.0] {
        for ang_step in 0..16 {
            let signed = if ang_step == 0 {
                0.0
            } else if ang_step % 2 == 1 {
                ((ang_step + 1) / 2) as f32
            } else {
                -((ang_step / 2) as f32)
            };
            let a = base_ang + signed * (PI / 8.0);
            let p = [
                (tc[0] + a.cos() * dist_r).clamp(margin, map.size_m - margin),
                (tc[1] + a.sin() * dist_r).clamp(margin, map.size_m - margin),
            ];
            if nav.is_passable_xz(p[0], p[1], false)
                && nav.is_exterior_connected(p)
                && !is_point_near_any_building(map, p[0], p[1], 14.0)
            {
                let mut open_n = 0u8;
                for (ox, oz) in [(16.0f32, 0.0), (-16.0, 0.0), (0.0, 16.0), (0.0, -16.0)] {
                    let np = [
                        (p[0] + ox).clamp(16.0, map.size_m - 16.0),
                        (p[1] + oz).clamp(16.0, map.size_m - 16.0),
                    ];
                    if nav.is_passable_xz(np[0], np[1], false) && nav.is_exterior_connected(np) {
                        open_n += 1;
                    }
                }
                if open_n >= 4 {
                    return p;
                }
            }
        }
    }
    find_best_spawn_clearing(map, nav, tc, [fx, fz], 140.0, 80.0, 280.0)
}

fn find_high_ground_zone(
    map: &MapData,
    nav: &NavGrid,
    tc: [f32; 2],
    bridge: [f32; 2],
) -> [f32; 2] {
    let mut best = [
        (tc[0] - (map.size_m * 0.14).min(260.0)).clamp(80.0, map.size_m - 80.0),
        (tc[1] + (map.size_m * 0.14).min(260.0)).clamp(80.0, map.size_m - 80.0),
    ];
    let mut best_score = f32::NEG_INFINITY;
    let margin = (map.size_m * 0.10).clamp(40.0, 180.0);
    let max_r = (map.size_m * 0.36).min(780.0);
    let min_r = (map.size_m * 0.14).min(260.0);

    for ir in 0..5 {
        let r = min_r + (ir as f32 / 4.0) * (max_r - min_r);
        for ia in 0..16 {
            let a = (ia as f32 / 16.0) * 2.0 * PI;
            let x = tc[0] + a.cos() * r;
            let z = tc[1] + a.sin() * r;
            if x < margin || z < margin || x > map.size_m - margin || z > map.size_m - margin {
                continue;
            }
            if !nav.is_passable_xz(x, z, false) {
                continue;
            }
            if dist_xz([x, z], bridge) < 220.0 {
                continue;
            }
            let h = map.sample_height(x, z);
            let slope = map.sample_slope_deg(x, z);
            let score = h - slope * 0.6;
            if score > best_score {
                best_score = score;
                best = [x, z];
            }
        }
    }
    best
}

fn find_best_spawn_clearing(
    map: &MapData,
    nav: &NavGrid,
    center: [f32; 2],
    dir: [f32; 2],
    desired_dist: f32,
    min_dist: f32,
    max_dist: f32,
) -> [f32; 2] {
    let margin = (map.size_m * 0.08).clamp(40.0, 140.0);
    let base_angle = dir[1].atan2(dir[0]);
    let mut best = [
        (center[0] + dir[0] * desired_dist).clamp(margin, map.size_m - margin),
        (center[1] + dir[1] * desired_dist).clamp(margin, map.size_m - margin),
    ];
    let mut best_score = f32::NEG_INFINITY;

    let dist_steps = [desired_dist, min_dist, max_dist, 0.5 * (min_dist + max_dist)];
    for &r in &dist_steps {
        for da in -6i32..=6 {
            let a = base_angle + (da as f32) * 0.14;
            let x = center[0] + a.cos() * r;
            let z = center[1] + a.sin() * r;
            if x < margin || z < margin || x > map.size_m - margin || z > map.size_m - margin {
                continue;
            }
            if !nav.is_passable_xz(x, z, false) {
                continue;
            }
            let open_ok = [
                [x + 32.0, z],
                [x - 32.0, z],
                [x, z + 32.0],
                [x, z - 32.0],
            ]
            .iter()
            .filter(|p| nav.is_passable_xz(p[0], p[1], false) && !is_point_near_any_building(map, p[0], p[1], 6.0))
            .count();
            if open_ok < 3 {
                continue;
            }
            let slope = map.sample_slope_deg(x, z);
            let forest = map.sample_forest_density(x, z);
            let b_pen = if is_point_near_any_building(map, x, z, 28.0) {
                40.0
            } else {
                0.0
            };
            let score = (open_ok as f32) * 14.0
                - slope * 2.2
                - forest * 35.0
                - b_pen
                - (da.abs() as f32) * 4.5
                - (r - desired_dist).abs() * 0.02;
            if score > best_score {
                best_score = score;
                best = [x, z];
            }
        }
    }
    best
}

fn find_unit_showcase_meadow(map: &MapData, nav: &NavGrid, half_span: f32) -> [f32; 2] {
    let tc = map.town_center;
    let margin = (half_span + 24.0).min(map.size_m * 0.4);
    let mut best = [
        tc[0].clamp(margin, map.size_m - margin),
        (tc[1] + (map.size_m * 0.14).min(240.0)).clamp(margin, map.size_m - margin),
    ];
    let mut best_score = f32::NEG_INFINITY;

    let radii = [0.0f32, 140.0, 220.0, 320.0, 420.0];
    for &r in &radii {
        let ang_steps = if r < 1.0 { 1 } else { 16 };
        for ia in 0..ang_steps {
            let a = (ia as f32 / ang_steps as f32) * 2.0 * PI;
            let cx = tc[0] + a.cos() * r;
            let cz = tc[1] + a.sin() * r;
            if cx < margin || cz < margin || cx > map.size_m - margin || cz > map.size_m - margin {
                continue;
            }
            let mut valid = true;
            let mut max_slope = 0.0f32;
            let mut max_forest = 0.0f32;
            let mut tree_hits = 0usize;
            for sx_i in -3i32..=3 {
                let x = cx + (sx_i as f32 / 3.0) * half_span;
                if !nav.is_passable_xz(x, cz, false) {
                    valid = false;
                    break;
                }
                if is_point_near_any_building(map, x, cz, 22.0) {
                    valid = false;
                    break;
                }
                max_slope = max_slope.max(map.sample_slope_deg(x, cz));
                max_forest = max_forest.max(map.sample_forest_density(x, cz));
                if is_point_near_any_tree(map, x, cz, 12.0) {
                    tree_hits += 1;
                }
            }
            if !valid {
                continue;
            }
            let score = -max_slope * 4.0 - max_forest * 60.0 - (tree_hits as f32) * 25.0 - r * 0.02;
            if score > best_score {
                best_score = score;
                best = [cx, cz];
            }
        }
    }
    best
}

fn find_clear_los_corridor(
    map: &MapData,
    nav: &NavGrid,
    grid: &BuildingGrid,
    half_len: f32,
) -> ([f32; 2], [f32; 2]) {
    let tc = map.town_center;
    let margin = (half_len + 40.0).min(map.size_m * 0.45);
    let mut best = (
        [
            tc[0].clamp(margin, map.size_m - margin),
            tc[1].clamp(margin, map.size_m - margin),
        ],
        [1.0f32, 0.0f32],
    );
    let mut best_score = f32::NEG_INFINITY;

    let centers = [
        tc,
        [tc[0] + 240.0, tc[1] + 180.0],
        [tc[0] - 240.0, tc[1] + 180.0],
        [tc[0] + 240.0, tc[1] - 180.0],
        [tc[0] - 240.0, tc[1] - 180.0],
        [map.size_m * 0.5, map.size_m * 0.30],
        [map.size_m * 0.5, map.size_m * 0.70],
        [map.size_m * 0.30, map.size_m * 0.5],
        [map.size_m * 0.70, map.size_m * 0.5],
    ];

    for &c in &centers {
        if c[0] < 60.0 || c[1] < 60.0 || c[0] > map.size_m - 60.0 || c[1] > map.size_m - 60.0 {
            continue;
        }
        for ia in 0..8 {
            let a = (ia as f32 / 8.0) * PI;
            let dx = a.cos();
            let dz = a.sin();
            let rx = -dz;
            let rz = dx;
            let p0 = [c[0] - dx * half_len, c[1] - dz * half_len];
            let p1 = [c[0] + dx * half_len, c[1] + dz * half_len];
            if p0[0] < 50.0
                || p0[1] < 50.0
                || p0[0] > map.size_m - 50.0
                || p0[1] > map.size_m - 50.0
                || p1[0] < 50.0
                || p1[1] < 50.0
                || p1[0] > map.size_m - 50.0
                || p1[1] > map.size_m - 50.0
            {
                continue;
            }
            if !nav.is_passable_xz(p0[0], p0[1], false)
                || !nav.is_passable_xz(p1[0], p1[1], false)
                || !nav.is_passable_xz(c[0], c[1], false)
            {
                continue;
            }
            if is_point_near_any_building(map, p0[0], p0[1], 30.0)
                || is_point_near_any_building(map, p1[0], p1[1], 30.0)
            {
                continue;
            }

            let mut los_score = 0.0f32;
            for &lat in &[-24.0f32, 0.0, 24.0] {
                let a0 = [p0[0] + rx * lat, p0[1] + rz * lat];
                let a1 = [p1[0] + rx * lat, p1[1] + rz * lat];
                let y0 = sample_walkable_y(map, a0[0], a0[1]) + 2.5;
                let y1 = sample_walkable_y(map, a1[0], a1[1]) + 2.5;
                match check_los(map, grid, [a0[0], y0, a0[1]], [a1[0], y1, a1[1]]) {
                    LosResult::Clear => los_score += 50.0,
                    LosResult::Obscured(v) => los_score += 18.0 * v,
                    LosResult::Blocked => los_score -= 40.0,
                }
            }

            let slope_pen = map.sample_slope_deg(p0[0], p0[1]) + map.sample_slope_deg(p1[0], p1[1]);
            let forest_pen = (map.sample_forest_density(c[0], c[1])
                + map.sample_forest_density(p0[0], p0[1])
                + map.sample_forest_density(p1[0], p1[1]))
                * 25.0;
            let score = los_score - slope_pen * 1.2 - forest_pen;
            if score > best_score {
                best_score = score;
                best = (c, [dx, dz]);
            }
        }
    }

    best
}

// ---------------------------------------------------------------------------
// Unit Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::{Bridge, BuildingKind};
    use crate::nation::load_nation_from_file;
    use std::path::Path;

    fn load_test_nations() -> (NationConfig, NationConfig) {
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/nations");
        let de = load_nation_from_file(base.join("germany.ron")).expect("germany.ron");
        let ru = load_nation_from_file(base.join("russia.ron")).expect("russia.ron");
        (de, ru)
    }

    #[test]
    fn navgrid_routes_across_bridge() {
        let mut map = MapData::flat(1, 1024.0, 129, 128, 10.0);
        map.river_enabled = true;
        map.water_level = 9.0;
        // Cut a N-S river down X = 512m, width ~80m.
        for iz in 0..map.height_res {
            for ix in 0..map.height_res {
                let x = ix as f32 * map.height_spacing();
                if (x - 512.0).abs() <= 40.0 {
                    map.heights[(iz * map.height_res + ix) as usize] = 5.0;
                }
            }
        }
        // Single bridge far north at Z = 220m.
        map.bridges.push(Bridge {
            start: [460.0, 220.0],
            end: [564.0, 220.0],
            deck_y: 10.2,
            width: 14.0,
            piers: 2,
        });

        let nav = NavGrid::build(&map);
        let path = nav.find_path([250.0, 720.0], [760.0, 720.0], false);
        assert!(!path.is_empty(), "path across bridge must exist");

        // Ensure path stays passable and routes near the bridge Z=220m instead of straight through river.
        let mut min_z = f32::INFINITY;
        for &wp in &path {
            assert!(
                nav.is_passable_xz(wp[0], wp[1], false),
                "waypoint {wp:?} must be passable"
            );
            min_z = min_z.min(wp[1]);
        }
        assert!(
            min_z < 280.0,
            "expected path to detour over bridge near Z=220, got min_z={min_z}"
        );
    }

    #[test]
    fn directional_armor_front_resists_rear_penetrates() {
        let (de, ru) = load_test_nations();
        let map = MapData::flat(2, 1200.0, 65, 128, 10.0);
        let mut world = SimWorld::empty(&map, NationId::Germany, de, ru, 7, false, false);

        let leo_arch = find_archetype(&world.deu_cfg, UnitRole::MainBattleTank);
        let rus_arch = find_archetype(&world.rus_cfg, UnitRole::MainBattleTank);
        let target_id = world.spawn_unit(
            &map,
            PlatoonId(1),
            NationId::Germany,
            leo_arch,
            "Leo-T".to_string(),
            [600.0, 600.0],
            0.0, // Facing +Z
        );
        let shooter_id = world.spawn_unit(
            &map,
            PlatoonId(2),
            NationId::Russia,
            rus_arch,
            "T90-S".to_string(),
            [600.0, 900.0],
            PI,
        );

        let front_proj = Projectile {
            id: 1,
            pos: [600.0, 11.4, 600.0],
            prev_pos: [600.0, 11.4, 620.0],
            vel: [0.0, 0.0, -300.0], // Traveling toward -Z => hits target's +Z front arc
            gravity: 0.0,
            target_pos: [600.0, 11.4, 600.0],
            shooter_id,
            nation: NationId::Russia,
            owner: default_owner_for_nation(NationId::Russia),
            target_unit: Some(target_id),
            kind: ProjectileKind::Apfsds,
            pen_mm: 220.0, // Easily resisted by 850mm front, penetrates 55mm rear
            damage_ap: 45.0,
            damage_he: 0.0,
            he_radius_m: 0.0,
            suppression: 15.0,
            age: 0.1,
            max_age: 2.0,
        };
        world.resolve_impact(&front_proj, [600.0, 11.4, 600.0], Some(target_id), &map);
        let hp_after_front = world.find_unit(target_id).unwrap().hp;
        assert!(
            (hp_after_front - 100.0).abs() < 1e-4,
            "front armor should bounce 220mm pen, hp={hp_after_front}"
        );

        // Move shooter behind target (-Z) and hit from behind.
        world.find_unit_mut(shooter_id).unwrap().pos = [600.0, 10.0, 300.0];
        let rear_proj = Projectile {
            vel: [0.0, 0.0, 300.0], // Traveling toward +Z => hits target's -Z rear arc
            prev_pos: [600.0, 11.4, 580.0],
            ..front_proj
        };
        world.resolve_impact(&rear_proj, [600.0, 11.4, 600.0], Some(target_id), &map);
        let hp_after_rear = world.find_unit(target_id).unwrap().hp;
        assert!(
            hp_after_rear < 60.0,
            "rear armor should be penetrated by 220mm pen, hp={hp_after_rear}"
        );
    }

    #[test]
    fn smoke_cloud_blocks_spotting_los() {
        let (de, ru) = load_test_nations();
        let map = MapData::flat(3, 1200.0, 65, 128, 10.0);
        let grid = BuildingGrid::build(&map);
        let mut world = SimWorld::empty(&map, NationId::Germany, de, ru, 11, false, false);

        let leo_arch = find_archetype(&world.deu_cfg, UnitRole::MainBattleTank);
        let t90_arch = find_archetype(&world.rus_cfg, UnitRole::MainBattleTank);
        world.spawn_unit(
            &map,
            PlatoonId(1),
            NationId::Germany,
            leo_arch,
            "Leo-11".to_string(),
            [400.0, 600.0],
            PI * 0.5,
        );
        let rus_id = world.spawn_unit(
            &map,
            PlatoonId(2),
            NationId::Russia,
            t90_arch,
            "T90-11".to_string(),
            [900.0, 600.0],
            -PI * 0.5,
        );

        world.update_spotting(&map, &grid);
        assert!(
            world.find_unit(rus_id).unwrap().spotted_by_player > 0.0,
            "clear flat ground should allow spotting"
        );

        let cloud = SmokeCloud {
            pos: [650.0, 12.0, 600.0],
            radius_m: 35.0,
            max_radius_m: 35.0,
            age: 0.0,
            duration: 30.0,
        };
        assert!(segment_hits_smoke(
            [400.0, 12.4, 600.0],
            [900.0, 12.4, 600.0],
            &cloud
        ));
        world.smoke_clouds.push(cloud);

        // Reset timer and re-evaluate spotting through smoke.
        world.find_unit_mut(rus_id).unwrap().spotted_by_player = 0.0;
        world.update_spotting(&map, &grid);
        assert!(
            world.find_unit(rus_id).unwrap().spotted_by_player <= 0.0,
            "smoke cloud must block spotting LOS"
        );
    }

    #[test]
    fn garrisoned_infantry_takes_reduced_damage() {
        let (de, ru) = load_test_nations();
        let mut map = MapData::flat(4, 1000.0, 65, 128, 10.0);
        map.buildings.push(Building {
            pos: [500.0, 10.0, 500.0],
            size: [18.0, 12.0, 18.0],
            yaw: 0.0,
            kind: BuildingKind::CornerTownhouse,
            wall_color: [0.8, 0.8, 0.75],
            roof_color: [0.5, 0.25, 0.2],
            max_garrison_squads: 2,
        });
        let mut world = SimWorld::empty(&map, NationId::Germany, de, ru, 19, false, false);

        let inf_arch = find_archetype(&world.deu_cfg, UnitRole::LineInfantry);
        let open_id = world.spawn_unit(
            &map,
            PlatoonId(1),
            NationId::Germany,
            inf_arch.clone(),
            "Open-1".to_string(),
            [450.0, 500.0],
            0.0,
        );
        let gar_id = world.spawn_unit(
            &map,
            PlatoonId(1),
            NationId::Germany,
            inf_arch,
            "Gar-1".to_string(),
            [500.0, 500.0],
            0.0,
        );
        world.find_unit_mut(gar_id).unwrap().garrisoned_building = Some(0);

        let proj = Projectile {
            id: 1,
            pos: [0.0; 3],
            prev_pos: [0.0; 3],
            vel: [0.0, 0.0, -240.0],
            gravity: 0.0,
            target_pos: [0.0; 3],
            shooter_id: UnitId(999),
            nation: NationId::Russia,
            owner: default_owner_for_nation(NationId::Russia),
            target_unit: Some(open_id),
            kind: ProjectileKind::SmallArms,
            pen_mm: 5.0,
            damage_ap: 20.0,
            damage_he: 20.0,
            he_radius_m: 0.0,
            suppression: 18.0,
            age: 0.1,
            max_age: 2.0,
        };

        world.resolve_impact(&proj, [450.0, 11.4, 500.0], Some(open_id), &map);
        let proj_gar = Projectile {
            target_unit: Some(gar_id),
            ..proj
        };
        world.resolve_impact(&proj_gar, [500.0, 11.4, 500.0], Some(gar_id), &map);

        let dmg_open = 50.0 - world.find_unit(open_id).unwrap().hp;
        let dmg_gar = 50.0 - world.find_unit(gar_id).unwrap().hp;
        assert!(dmg_open > 15.0);
        assert!(
            (dmg_gar - dmg_open * 0.40).abs() < 1e-3,
            "expected garrisoned damage {} to be 40% of open damage {}",
            dmg_gar,
            dmg_open
        );
    }

    #[test]
    fn skirmish_runs_deterministically() {
        let (de, ru) = load_test_nations();
        let map = MapData::flat(5, 2200.0, 97, 128, 12.0);
        let grid = BuildingGrid::build(&map);

        let mut a = SimWorld::new_skirmish(
            &map,
            NationId::Germany,
            de.clone(),
            ru.clone(),
            BattleScale::Small,
            123456,
        );
        let mut b = SimWorld::new_skirmish(
            &map,
            NationId::Germany,
            de,
            ru,
            BattleScale::Small,
            123456,
        );

        for _ in 0..120 {
            a.step(0.05, &map, &grid);
            b.step(0.05, &map, &grid);
        }

        assert_eq!(a.rng.state(), b.rng.state());
        assert_eq!(a.stats.shots_fired, b.stats.shots_fired);
        assert_eq!(a.vp_deu.to_bits(), b.vp_deu.to_bits());
        assert_eq!(a.vp_rus.to_bits(), b.vp_rus.to_bits());
        assert_eq!(a.units.len(), b.units.len());
        for (ua, ub) in a.units.iter().zip(b.units.iter()) {
            assert_eq!(ua.pos[0].to_bits(), ub.pos[0].to_bits());
            assert_eq!(ua.pos[1].to_bits(), ub.pos[1].to_bits());
            assert_eq!(ua.pos[2].to_bits(), ub.pos[2].to_bits());
            assert_eq!(ua.hp.to_bits(), ub.hp.to_bits());
            assert_eq!(ua.morale.to_bits(), ub.morale.to_bits());
            assert_eq!(ua.turret_yaw.to_bits(), ub.turret_yaw.to_bits());
        }
        assert_eq!(a.projectiles.len(), b.projectiles.len());
    }

    #[test]
    fn action_showcase_produces_full_combined_arms_action() {
        let (de, ru) = load_test_nations();
        let map = MapData::flat(6, 2200.0, 97, 128, 12.0);
        let grid = BuildingGrid::build(&map);
        let mut world = SimWorld::new_action_showcase(&map, de, ru, 42);

        let initial_yaws: Vec<f32> = world.units.iter().map(|u| u.turret_yaw).collect();
        let mut saw_atgm = false;
        let mut saw_tracer = false;
        let mut saw_explosion = false;
        let mut saw_smoke = false;
        let mut saw_turret_slew = false;

        for _ in 0..240 {
            world.step(0.05, &map, &grid); // 12 seconds total
            for p in &world.projectiles {
                if p.kind == ProjectileKind::Atgm {
                    saw_atgm = true;
                }
                if matches!(
                    p.kind,
                    ProjectileKind::Apfsds | ProjectileKind::Autocannon | ProjectileKind::SmallArms
                ) {
                    saw_tracer = true;
                }
            }
            if world
                .explosions
                .iter()
                .any(|e| matches!(e.kind, ExplosionKind::HeBlast | ExplosionKind::ArmorPenetration | ExplosionKind::UnitDestroyed))
            {
                saw_explosion = true;
            }
            if !world.smoke_clouds.is_empty() {
                saw_smoke = true;
            }
            for (u, &y0) in world.units.iter().zip(initial_yaws.iter()) {
                if (u.turret_yaw - y0).abs() > 0.05 {
                    saw_turret_slew = true;
                }
            }
        }

        assert!(world.stats.shots_fired > 15, "expected heavy fire, got {}", world.stats.shots_fired);
        assert!(saw_tracer, "expected direct fire tracers");
        assert!(saw_atgm, "expected ATGM launch");
        assert!(saw_explosion, "expected HE/pen/kill explosion");
        assert!(saw_smoke, "expected smoke cloud within 12s");
        assert!(saw_turret_slew, "expected turret tracking slew");
    }

    #[test]
    fn navgrid_enters_altstadt_and_queues_waypoints() {
        let mut map = MapData::flat(1, 1200.0, 129, 128, 10.0);
        // Simulate a dense town square surrounded by narrow street access.
        map.town_center = [600.0, 600.0];
        map.roads.push(crate::map::RoadSegment {
            points: vec![[300.0, 600.0], [600.0, 600.0]],
            width: 8.0,
            is_asphalt: true,
        });
        map.plazas.push(crate::map::PlazaRect {
            center: [600.0, 600.0],
            half_extents: [28.0, 28.0],
            yaw: 0.0,
            surface: crate::map::PlazaSurface::Cobblestone,
        });
        // Flank buildings right beside the road entrance (previously blocked by padding!).
        for bz in [586.0f32, 614.0] {
            map.buildings.push(Building {
                pos: [520.0, 0.0, bz],
                size: [14.0, 10.0, 14.0],
                yaw: 0.0,
                kind: crate::map::BuildingKind::AltstadtRowhouse,
                wall_color: [0.8, 0.8, 0.8],
                roof_color: [0.5, 0.2, 0.1],
                max_garrison_squads: 2,
            });
        }
        let nav = NavGrid::build(&map);
        let path = nav.find_path([340.0, 600.0], [600.0, 600.0], false);
        assert!(!path.is_empty());
        assert!(dist_xz(*path.last().unwrap(), [600.0, 600.0]) < 12.0);

        let (deu, rus) = load_test_nations();
        let mut world = SimWorld::new_unit_showcase(&map, NationId::Germany, deu, rus);
        let uid = world.units[0].id;
        world.issue_move_formation_queued(&map, &[uid], [600.0, 600.0], OrderMoveMode::Move, false);
        let len1 = world.find_unit(uid).unwrap().waypoints.len();
        world.issue_move_formation_queued(&map, &[uid], [820.0, 640.0], OrderMoveMode::Move, true);
        let u = world.find_unit(uid).unwrap();
        assert!(u.waypoints.len() > len1, "expected Shift-queued second waypoint leg");
        assert!(dist_xz(*u.waypoints.last().unwrap(), [820.0, 640.0]) < 24.0);
    }

    #[test]
    fn vehicle_cannot_penetrate_building_obb() {
        let (deu, rus) = load_test_nations();
        let mut map = MapData::flat(10, 1200.0, 65, 128, 10.0);
        let b = Building {
            pos: [600.0, 10.0, 600.0],
            size: [20.0, 12.0, 20.0],
            yaw: 0.4,
            kind: BuildingKind::IndustrialWarehouse,
            wall_color: [0.7, 0.7, 0.7],
            roof_color: [0.35, 0.35, 0.35],
            max_garrison_squads: 2,
        };
        map.buildings.push(b.clone());
        let grid = BuildingGrid::build(&map);
        let mut world = SimWorld::empty(&map, NationId::Germany, deu, rus, 77, false, false);

        let leo_arch = find_archetype(&world.deu_cfg, UnitRole::MainBattleTank);
        let uid = world.spawn_unit(
            &map,
            PlatoonId(1),
            NationId::Germany,
            leo_arch,
            "Leo-1".to_string(),
            [570.0, 600.0],
            PI * 0.5, // Facing +X straight into building center
        );

        // Drive straight into building via direct_control_move.
        for _ in 0..80 {
            world.direct_control_move(&map, &grid, uid, 1.0, 0.0, 0.0, PI * 0.5, 0.05);
            let u = world.find_unit(uid).unwrap();
            assert!(
                !point_in_building_xz(&b, u.pos[0], u.pos[2], VEHICLE_BUILDING_PAD_M - 0.05),
                "direct_control_move penetrated building OBB at ({}, {})",
                u.pos[0],
                u.pos[2]
            );
        }

        // Also test autonomous movement trying to cross through the building.
        world.find_unit_mut(uid).unwrap().pos = [570.0, 10.0, 600.0];
        world.find_unit_mut(uid).unwrap().waypoints = vec![[640.0, 600.0]];
        world.find_unit_mut(uid).unwrap().order = UnitOrder::MoveTo {
            target: [640.0, 600.0],
        };
        for _ in 0..120 {
            world.step(0.05, &map, &grid);
            let u = world.find_unit(uid).unwrap();
            assert!(
                !point_in_building_xz(&b, u.pos[0], u.pos[2], VEHICLE_BUILDING_PAD_M - 0.05),
                "autonomous movement penetrated building OBB at ({}, {})",
                u.pos[0],
                u.pos[2]
            );
        }
    }

    #[test]
    fn skirmish_spawns_far_apart() {
        let (deu, rus) = load_test_nations();
        let map4 = MapData::flat(11, 4096.0, 65, 128, 10.0);
        let w4 = SimWorld::new_skirmish(
            &map4,
            NationId::Germany,
            deu.clone(),
            rus.clone(),
            BattleScale::Medium,
            101,
        );
        let d4 = dist_xz(
            w4.center_of_faction(NationId::Germany),
            w4.center_of_faction(NationId::Russia),
        );
        assert!(d4 >= 2600.0, "expected >= 2600m separation on 4km map, got {d4}");
        assert!(
            w4.units.iter().any(|u| u.archetype.role == UnitRole::Logistics),
            "expected starter Logistics truck"
        );
        assert!(
            w4.units.iter().any(|u| u.archetype.role == UnitRole::AtgmTeam),
            "expected starter AtgmTeam"
        );
        assert!(
            w4.units.iter().any(|u| u.archetype.role == UnitRole::AirDefense),
            "expected starter AirDefense on Medium"
        );

        let map6 = MapData::flat(12, 6144.0, 65, 128, 10.0);
        let w6 = SimWorld::new_skirmish(
            &map6,
            NationId::Germany,
            deu,
            rus,
            BattleScale::Small,
            102,
        );
        let d6 = dist_xz(
            w6.center_of_faction(NationId::Germany),
            w6.center_of_faction(NationId::Russia),
        );
        assert!(d6 >= 4000.0, "expected >= 4000m separation on 6km map, got {d6}");

        // Annihilation mode creates 0 capture zones.
        let (deu2, rus2) = load_test_nations();
        let wa = SimWorld::new_battle(
            &map4,
            NationId::Germany,
            deu2,
            rus2,
            BattleScale::Small,
            MissionMode::Annihilation,
            103,
        );
        assert!(wa.zones.is_empty(), "Annihilation must have no zones");
    }

    #[test]
    fn defense_prep_time_and_skip() {
        let (deu, rus) = load_test_nations();
        let map = MapData::flat(13, 4096.0, 65, 128, 10.0);
        let grid = BuildingGrid::build(&map);
        let mut w = SimWorld::new_battle(
            &map,
            NationId::Germany,
            deu,
            rus,
            BattleScale::Small,
            MissionMode::Defense,
            202,
        );
        assert!((w.prep_time_remaining - 90.0).abs() < 1e-3);
        let enemy_start = w.center_of_faction(NationId::Russia);

        // During prep time, enemy stays staged at homebase and does not fire.
        for _ in 0..80 {
            w.step(0.05, &map, &grid);
        }
        assert!(w.prep_time_remaining < 87.0 && w.prep_time_remaining > 84.0);
        let enemy_during = w.center_of_faction(NationId::Russia);
        assert!(
            dist_xz(enemy_start, enemy_during) < 1.0,
            "enemy must remain staged during prep time"
        );
        assert_eq!(w.stats.shots_fired, 0);

        // Skipping prep time wakes up enemy assault AI immediately.
        w.skip_prep_time();
        assert_eq!(w.prep_time_remaining, 0.0);
        for _ in 0..40 {
            w.step(0.05, &map, &grid);
        }
        let enemy_after = w.center_of_faction(NationId::Russia);
        assert!(
            dist_xz(enemy_start, enemy_after) > 5.0,
            "enemy must begin advancing after skip_prep_time"
        );
    }

    #[test]
    fn logistics_truck_resupplies_and_repairs() {
        let (deu, rus) = load_test_nations();
        let map = MapData::flat(14, 1200.0, 65, 128, 10.0);
        let grid = BuildingGrid::build(&map);
        let mut w = SimWorld::empty(&map, NationId::Germany, deu, rus, 303, false, false);

        let leo_arch = find_archetype(&w.deu_cfg, UnitRole::MainBattleTank);
        let log_arch = find_archetype(&w.deu_cfg, UnitRole::Logistics);
        let tank_id = w.spawn_unit(
            &map,
            PlatoonId(1),
            NationId::Germany,
            leo_arch,
            "Leo-11".to_string(),
            [500.0, 500.0],
            0.0,
        );
        let truck_id = w.spawn_unit(
            &map,
            PlatoonId(1),
            NationId::Germany,
            log_arch,
            "KAT1-71".to_string(),
            [520.0, 500.0],
            0.0,
        );

        {
            let t = w.find_unit_mut(tank_id).unwrap();
            t.hp = 50.0;
            t.ammo = 10;
            t.fuel = 100.0;
            t.smoke_charges = 0;
        }
        let initial_supply = w.find_unit(truck_id).unwrap().supply_remaining;
        assert!(initial_supply > 500.0);

        for _ in 0..40 {
            w.step(0.05, &map, &grid); // 2.0s => 4 supply ticks
        }

        let t = w.find_unit(tank_id).unwrap();
        let truck = w.find_unit(truck_id).unwrap();
        assert!(t.hp > 55.0, "expected tank repaired, hp={}", t.hp);
        assert!(t.ammo > 10, "expected tank rearmed, ammo={}", t.ammo);
        assert!(t.fuel > 120.0, "expected tank refueled, fuel={}", t.fuel);
        assert!(t.smoke_charges >= 1, "expected smoke replenished");
        assert!(
            truck.supply_remaining < initial_supply,
            "expected truck supply consumed"
        );
    }

    #[test]
    fn techtree_upgrade_heli_requisition_and_commander() {
        let (deu, rus) = load_test_nations();
        let mut map = MapData::flat(15, 4096.0, 65, 128, 10.0);
        map.homebases.push(HomebaseSite {
            side: 0,
            center: [480.0, 2048.0],
            yaw: PI * 0.5,
            helipad: [420.0, 2120.0],
            runway_start: [260.0, 1940.0],
            runway_end: [620.0, 1940.0],
        });
        let grid = BuildingGrid::build(&map);
        let mut w = SimWorld::new_battle(
            &map,
            NationId::Germany,
            deu,
            rus,
            BattleScale::Small,
            MissionMode::Conquest,
            404,
        );
        // Conquest base CP = 250.
        assert!(w.cp_deu >= 250.0);

        // Tier 3 cannot be bought before Tier 2.
        assert!(!w.buy_upgrade(NationId::Germany, TechUpgradeId::UnlockTier3));
        w.cp_deu = 1500.0;
        assert!(w.buy_upgrade(NationId::Germany, TechUpgradeId::UnlockTier2));
        assert!(w.buy_upgrade(NationId::Germany, TechUpgradeId::UnlockTier3));
        assert!(w.buy_upgrade(NationId::Germany, TechUpgradeId::DoctrineArmorAps));
        assert_eq!(w.tech_deu.max_unlocked_tier(), 2);

        // Requisition Attack Helicopter at Homebase helipad.
        let heli_id = w
            .requisition_unit(&map, NationId::Germany, "deu_tiger", Some([1200.0, 2048.0]))
            .expect("should requisition Tiger helicopter");
        let h0 = w.find_unit(heli_id).unwrap();
        assert!(h0.archetype.role.is_helicopter());
        assert!(h0.altitude_m >= 30.0);

        // Call CAS airstrike jet.
        assert!(w.call_airstrike(&map, NationId::Germany, "deu_tornado", [2048.0, 2048.0]));
        assert!(w.units.iter().any(|u| u.archetype.role.is_strike_aircraft() && u.airstrike_stage == 1));

        // Assign Kampfgruppe Alpha and verify combined-arms execution & HUD sync.
        let squad: Vec<UnitId> = w
            .units
            .iter()
            .filter(|u| u.nation == NationId::Germany && !u.archetype.role.is_strike_aircraft())
            .take(3)
            .map(|u| u.id)
            .collect();
        w.assign_to_taskforce(0, &squad, CommanderStance::Assault, [2048.0, 2048.0]);
        assert_eq!(w.taskforces.len(), 1);
        assert_eq!(w.taskforces[0].name, "KG Alpha");
        w.set_taskforce_stance(w.taskforces[0].id, CommanderStance::Defend);

        for _ in 0..40 {
            w.step(0.05, &map, &grid);
        }

        let h1 = w.find_unit(heli_id).unwrap();
        assert!(h1.rotor_angle.abs() > 0.01, "helicopter rotor must spin");
        let hud = w.hud_view();
        assert_eq!(hud.mission_mode, MissionMode::Conquest);
        assert_eq!(hud.taskforces.len(), 1);
        assert!(hud.strength_deu_pct > 50.0);
        w.disband_taskforce(hud.taskforces[0].id);
        assert!(w.taskforces.is_empty());
    }

    #[test]
    fn assault_and_defense_fixed_force_timers_and_victory() {
        let (deu, rus) = load_test_nations();
        let mut map = MapData::flat(40, 4096.0, 65, 128, 10.0);
        map.homebases.push(HomebaseSite {
            side: 0,
            center: [480.0, 2048.0],
            yaw: PI * 0.5,
            helipad: [420.0, 2120.0],
            runway_start: [260.0, 1940.0],
            runway_end: [620.0, 1940.0],
        });
        let grid = BuildingGrid::build(&map);
        let presets = crate::roster::builtin_presets_for(
            &deu,
            BattleScale::Small,
            MissionMode::Assault,
        );
        let mut roster = presets[0].roster.clone();
        roster.airstrike_sorties = 2;
        if !roster.doctrines.contains(&TechUpgradeId::DoctrineReconDrone) {
            roster.toggle_doctrine(TechUpgradeId::DoctrineReconDrone);
        }

        // --- ASSAULT ---
        let mut wa = SimWorld::new_battle_with_roster(
            &map,
            NationId::Germany,
            deu.clone(),
            rus.clone(),
            BattleScale::Small,
            MissionMode::Assault,
            601,
            Some(&roster),
        );
        assert!(!wa.hud_view().uses_live_economy);
        assert_eq!(wa.cp_income_for(NationId::Germany), 0.0);
        assert_eq!(wa.airstrike_charges_for(NationId::Germany), 2);
        assert!(!wa.buy_upgrade(NationId::Germany, TechUpgradeId::UnlockTier2));
        assert!(wa.requisition_unit(&map, NationId::Germany, "deu_leopard_2a6", None).is_none());
        // CAS airstrike works WITHOUT BP or Tier 3!
        assert!(wa.call_airstrike(&map, NationId::Germany, "deu_tornado", [2048.0, 2048.0]));
        assert_eq!(wa.airstrike_charges_for(NationId::Germany), 1);
        // Recon drone works with 0 BP!
        assert!(wa.call_recon_drone(&map, NationId::Germany, [2048.0, 2048.0]));
        // Capturing all 3 zones wins Assault immediately.
        for z in &mut wa.zones {
            z.owner = Some(NationId::Germany);
            z.capture_progress = 1.0;
        }
        wa.update_zones_and_vp(0.05);
        assert_eq!(wa.outcome, BattleOutcome::Victory(NationId::Germany));

        // Time expiry loses Assault.
        let mut wa_timeout = SimWorld::new_battle_with_roster(
            &map,
            NationId::Germany,
            deu.clone(),
            rus.clone(),
            BattleScale::Small,
            MissionMode::Assault,
            602,
            Some(&roster),
        );
        wa_timeout.sim_time_sec = wa_timeout.match_duration_sec + 1.0;
        wa_timeout.update_zones_and_vp(0.05);
        assert_eq!(wa_timeout.outcome, BattleOutcome::Victory(NationId::Russia));

        // --- DEFENSE ---
        let mut wd = SimWorld::new_battle_with_roster(
            &map,
            NationId::Germany,
            deu,
            rus,
            BattleScale::Small,
            MissionMode::Defense,
            603,
            Some(&roster),
        );
        assert!((wd.prep_time_remaining - 90.0).abs() < 1e-3);
        assert_eq!(wd.defense_timer_sec, 0.0);
        // During prep time, defense_timer_sec must stay at 0!
        for _ in 0..20 {
            wd.step(0.05, &map, &grid);
        }
        assert_eq!(wd.defense_timer_sec, 0.0);
        // After skipping prep time, defense timer advances toward match_duration_sec.
        wd.skip_prep_time();
        for _ in 0..20 {
            wd.step(0.05, &map, &grid);
        }
        assert!(wd.defense_timer_sec > 0.5);
        // Surviving until time expiry wins Defense.
        wd.defense_timer_sec = wd.match_duration_sec + 0.1;
        wd.update_zones_and_vp(0.05);
        assert_eq!(wd.outcome, BattleOutcome::Victory(NationId::Germany));
    }

    #[test]
    fn bridge_crossing_multi_vehicle_succeeds() {
        let (deu, rus) = load_test_nations();
        let mut map = MapData::flat(21, 1024.0, 129, 256, 10.0);
        map.river_enabled = true;
        map.water_level = 9.0;
        for iz in 0..map.height_res {
            for ix in 0..map.height_res {
                let x = ix as f32 * map.height_spacing();
                if (x - 512.0).abs() <= 36.0 {
                    map.heights[(iz * map.height_res + ix) as usize] = 4.5;
                }
            }
        }
        map.bridges.push(Bridge {
            start: [468.0, 512.0],
            end: [556.0, 512.0],
            deck_y: 10.2,
            width: 14.0,
            piers: 2,
        });
        let grid = BuildingGrid::build(&map);
        let mut w = SimWorld::empty(&map, NationId::Germany, deu, rus, 501, false, false);
        let leo_arch = find_archetype(&w.deu_cfg, UnitRole::MainBattleTank);
        let mut ids = Vec::new();
        for i in 0..4 {
            let z = 485.0 + i as f32 * 18.0;
            ids.push(w.spawn_unit(
                &map,
                PlatoonId(1),
                NationId::Germany,
                leo_arch.clone(),
                format!("Leo-{}", i + 1),
                [360.0, z],
                PI * 0.5,
            ));
        }
        w.issue_move_formation(&map, &ids, [680.0, 512.0], OrderMoveMode::Move);
        for _ in 0..1400 {
            w.step(0.05, &map, &grid);
        }
        for id in ids {
            let u = w.find_unit(id).unwrap();
            assert!(
                u.pos[0] > 580.0,
                "expected vehicle {} to cross bridge past x=580, got x={:.1}, z={:.1}, fuel={:.1}, order={:?}, wp={:?}, vel={:?}, passable={}",
                u.callsign,
                u.pos[0],
                u.pos[2],
                u.fuel,
                u.order,
                u.waypoints.first(),
                u.vel,
                w.nav.is_passable_xz(u.pos[0], u.pos[2], false)
            );
        }
    }

    #[test]
    fn flak_lead_hits_moving_helicopter() {
        let (deu, rus) = load_test_nations();
        let map = MapData::flat(22, 2000.0, 65, 128, 10.0);
        let grid = BuildingGrid::build(&map);
        let mut w = SimWorld::empty(&map, NationId::Germany, deu, rus, 502, false, false);
        let gepard_arch = find_archetype(&w.deu_cfg, UnitRole::AirDefense);
        let ka52_arch = find_archetype(&w.rus_cfg, UnitRole::AttackHelicopter);

        let aa_id = w.spawn_unit(
            &map,
            PlatoonId(1),
            NationId::Germany,
            gepard_arch,
            "Gepard-51".to_string(),
            [1000.0, 1000.0],
            0.0,
        );
        let heli_id = w.spawn_unit(
            &map,
            PlatoonId(2),
            NationId::Russia,
            ka52_arch,
            "Ka52-81".to_string(),
            [400.0, 1450.0],
            PI * 0.5,
        );
        {
            let h = w.find_unit_mut(heli_id).unwrap();
            h.waypoints = vec![[1700.0, 1450.0]];
            h.order = UnitOrder::MoveTo {
                target: [1700.0, 1450.0],
            };
            h.spotted_by_player = 10.0;
        }
        w.find_unit_mut(aa_id).unwrap().fire_rule = FireRule::FireAtWill;
        let initial_hp = w.find_unit(heli_id).unwrap().hp;
        for _ in 0..320 {
            w.step(0.05, &map, &grid);
        }
        let h_after = w.find_unit(heli_id).unwrap();
        assert!(
            !h_after.alive || h_after.hp < initial_hp - 15.0,
            "expected Gepard lead fire to heavily damage/destroy moving Ka-52, alive={} hp={:.1}/{:.1}",
            h_after.alive,
            h_after.hp,
            initial_hp
        );
    }

    #[test]
    fn asymmetric_stealth_wiesel_spots_tank_first() {
        let (deu, rus) = load_test_nations();
        let mut map = MapData::flat(23, 3000.0, 65, 300, 10.0);
        // Forest patch around the Wiesel position (600, 1500) so it gets cover without blocking thin edge LOS.
        for iz in 147..153 {
            for ix in 58..63 {
                let idx = (iz * map.surface_res + ix) as usize;
                map.terrain_kind[idx] = TerrainKind::ForestFloor;
                map.forest_density[idx] = 200;
            }
        }
        let grid = BuildingGrid::build(&map);
        let mut w = SimWorld::empty(&map, NationId::Germany, deu, rus, 503, false, false);
        let wiesel_arch = find_archetype(&w.deu_cfg, UnitRole::AtgmTeam);
        let t90_arch = find_archetype(&w.rus_cfg, UnitRole::MainBattleTank);

        let wiesel_id = w.spawn_unit(
            &map,
            PlatoonId(1),
            NationId::Germany,
            wiesel_arch,
            "Wiesel-61".to_string(),
            [600.0, 1500.0],
            PI * 0.5,
        );
        let t90_id = w.spawn_unit(
            &map,
            PlatoonId(2),
            NationId::Russia,
            t90_arch,
            "T90-11".to_string(),
            [1400.0, 1500.0], // 800m away
            -PI * 0.5,
        );
        w.find_unit_mut(wiesel_id).unwrap().fire_rule = FireRule::HoldFire;
        w.find_unit_mut(wiesel_id).unwrap().stationary_sec = 6.0;
        w.update_spotting(&map, &grid);

        let wiesel = w.find_unit(wiesel_id).unwrap();
        let t90 = w.find_unit(t90_id).unwrap();
        assert!(
            t90.spotted_by_player > 0.0,
            "Wiesel must spot T-90A at 800m"
        );
        assert_eq!(
            wiesel.spotted_by_enemy, 0.0,
            "Hidden stationary Wiesel in forest must NOT be spotted by T-90A at 800m"
        );
    }

    #[test]
    fn branching_doctrine_exclusive_and_aps_intercept() {
        let (deu, rus) = load_test_nations();
        let map = MapData::flat(24, 1500.0, 65, 128, 10.0);
        let grid = BuildingGrid::build(&map);
        let mut w = SimWorld::empty(&map, NationId::Germany, deu, rus, 504, false, false);
        w.cp_deu = 1000.0;

        let leo_arch = find_archetype(&w.deu_cfg, UnitRole::MainBattleTank);
        let tank_id = w.spawn_unit(
            &map,
            PlatoonId(1),
            NationId::Germany,
            leo_arch,
            "Leo-11".to_string(),
            [700.0, 750.0],
            PI * 0.5,
        );
        assert!(w.buy_upgrade(NationId::Germany, TechUpgradeId::DoctrineArmorAps));
        assert!(
            !w.buy_upgrade(NationId::Germany, TechUpgradeId::DoctrineAmbushCamo),
            "sibling doctrine must be locked"
        );
        assert_eq!(w.find_unit(tank_id).unwrap().aps_charges, 3);

        // Fire an enemy ATGM directly at the tank.
        w.projectiles.push(Projectile {
            id: 99,
            pos: [714.0, 11.8, 750.0],
            prev_pos: [730.0, 11.8, 750.0],
            vel: [-165.0, 0.0, 0.0],
            gravity: 0.0,
            target_pos: [700.0, 11.8, 750.0],
            shooter_id: UnitId(999),
            nation: NationId::Russia,
            owner: default_owner_for_nation(NationId::Russia),
            target_unit: Some(tank_id),
            kind: ProjectileKind::Atgm,
            pen_mm: 850.0,
            damage_ap: 48.0,
            damage_he: 12.0,
            he_radius_m: 4.0,
            suppression: 20.0,
            age: 0.5,
            max_age: 5.0,
        });
        w.update_projectiles(0.05, &map);
        let _ = &grid;
        let t = w.find_unit(tank_id).unwrap();
        assert_eq!(t.aps_charges, 2, "APS must consume 1 charge intercepting ATGM");
        assert!((t.hp - t.max_hp).abs() < 1e-4, "APS must protect tank from ATGM hit");
        assert!(
            w.explosions.iter().any(|e| e.kind == ExplosionKind::ApsIntercept),
            "expected ApsIntercept explosion event"
        );
    }

    #[test]
    fn destructible_building_collapses_and_ejects_garrison() {
        let (deu, rus) = load_test_nations();
        let mut map = MapData::flat(25, 1000.0, 65, 128, 10.0);
        map.buildings.push(Building {
            pos: [500.0, 10.0, 500.0],
            size: [20.0, 14.0, 20.0],
            yaw: 0.0,
            kind: BuildingKind::SuburbanHouse,
            wall_color: [0.8, 0.8, 0.75],
            roof_color: [0.5, 0.25, 0.2],
            max_garrison_squads: 2,
        });
        let grid = BuildingGrid::build(&map);
        let mut w = SimWorld::empty(&map, NationId::Germany, deu, rus, 505, false, false);
        let inf_arch = find_archetype(&w.deu_cfg, UnitRole::LineInfantry);
        let inf_id = w.spawn_unit(
            &map,
            PlatoonId(1),
            NationId::Germany,
            inf_arch,
            "PzGren-21".to_string(),
            [500.0, 500.0],
            0.0,
        );
        w.find_unit_mut(inf_id).unwrap().garrisoned_building = Some(0);

        // Intact building blocks elevated eye-level LOS at y=16.
        assert_eq!(
            check_los_damaged(&map, &grid, &w.building_hp, [440.0, 16.0, 500.0], [560.0, 16.0, 500.0]),
            LosResult::Blocked
        );
        w.damage_building(0, 500.0, &map);
        assert_eq!(w.building_hp[0], 0.0);
        assert!(w.building_damage_version >= 1);
        let inf = w.find_unit(inf_id).unwrap();
        assert_eq!(inf.garrisoned_building, None, "collapse must eject garrisoned squad");
        assert!(inf.hp < inf.max_hp, "collapse must injure garrisoned squad");
        // Collapsed rubble no longer blocks y=16 LOS.
        assert_eq!(
            check_los_damaged(&map, &grid, &w.building_hp, [440.0, 16.0, 500.0], [560.0, 16.0, 500.0]),
            LosResult::Clear
        );
    }

    #[test]
    fn minefield_lay_and_detonate_enemy_vehicle() {
        let (deu, rus) = load_test_nations();
        let map = MapData::flat(26, 1200.0, 65, 128, 10.0);
        let grid = BuildingGrid::build(&map);
        let mut w = SimWorld::empty(&map, NationId::Germany, deu, rus, 506, false, false);
        let inf_arch = find_archetype(&w.deu_cfg, UnitRole::LineInfantry);
        let t90_arch = find_archetype(&w.rus_cfg, UnitRole::MainBattleTank);

        let inf_id = w.spawn_unit(
            &map,
            PlatoonId(1),
            NationId::Germany,
            inf_arch,
            "PzGren-21".to_string(),
            [500.0, 500.0],
            0.0,
        );
        assert!(w.issue_lay_minefield(&map, &[inf_id], [510.0, 500.0]));
        for _ in 0..10 {
            w.step(0.05, &map, &grid);
        }
        assert_eq!(w.minefields.len(), 1, "infantry must lay minefield");

        let t90_id = w.spawn_unit(
            &map,
            PlatoonId(2),
            NationId::Russia,
            t90_arch,
            "T90-11".to_string(),
            [510.0, 500.0],
            0.0,
        );
        w.find_unit_mut(t90_id).unwrap().vel = [10.0, 0.0, 0.0];
        let before_hp = w.find_unit(t90_id).unwrap().hp;
        w.update_minefields(0.05, &map);
        let after = w.find_unit(t90_id).unwrap();
        assert!(after.hp < before_hp, "moving enemy tank must hit mine");
        assert!(after.mine_slow_timer > 0.0, "mine must apply slow debuff");
        assert_eq!(w.minefields[0].charges, 3);
    }

    #[test]
    fn ai_difficulty_scales_economy_and_cadence() {
        let (deu, rus) = load_test_nations();
        let map = MapData::flat(31, 4096.0, 65, 128, 10.0);
        let mut w = SimWorld::new_battle(
            &map,
            NationId::Germany,
            deu,
            rus,
            BattleScale::Medium,
            MissionMode::Conquest,
            31,
        );
        let base_player_cp = w.cp_deu;
        let base_player_inc = w.cp_income_for(NationId::Germany);
        let base_ai_cp = w.cp_rus;

        let mut prev_cadence = f32::INFINITY;
        for &diff in AiDifficulty::all() {
            w.set_ai_difficulty(diff);
            let ai_inc = w.cp_income_for(NationId::Russia);
            if diff == AiDifficulty::Easy {
                assert!(ai_inc < base_player_inc, "Easy AI should have mild beginner handicap");
                assert!(diff.unit_cap_mult() < 1.0);
            } else {
                // Zero money-cheating on Medium, Hard, Extreme, Hardcore!
                assert!(
                    (ai_inc - base_player_inc).abs() < 1e-3,
                    "AI income must be fair 1.0x for {:?}: got {ai_inc} vs {base_player_inc}",
                    diff
                );
                assert!(
                    (diff.unit_cap_mult() - 1.0).abs() < 1e-3,
                    "AI unit cap must be fair 1.0x for {:?}",
                    diff
                );
            }
            assert_eq!(diff.start_cp_bonus(), 0.0, "No free start BP cheat for {:?}", diff);
            assert!(
                diff.ai_interval_sec() < prev_cadence,
                "AI think interval must tighten across difficulties: {:?}",
                diff
            );
            prev_cadence = diff.ai_interval_sec();
            assert!((w.cp_deu - base_player_cp).abs() < 1e-3);
            assert!((w.cp_rus - base_ai_cp).abs() < 1e-3);
        }
        assert!(!AiDifficulty::Easy.uses_airstrikes());
        assert!(AiDifficulty::Hard.uses_drones());
        assert!(AiDifficulty::Hard.uses_counter_buying());
        assert!(AiDifficulty::Hard.uses_counter_battery());
        assert!(AiDifficulty::Extreme.uses_staged_waves());
        assert!(AiDifficulty::Extreme.uses_shoot_and_scoot());
        assert!(AiDifficulty::Extreme.uses_smoke_barrage());
        assert!(AiDifficulty::Extreme.uses_stealth_scouting());
        assert!(AiDifficulty::Hardcore.uses_threat_avoidance());
        assert!(AiDifficulty::Hardcore.uses_mines());
        assert_eq!(w.hud_view().ai_difficulty, AiDifficulty::Hardcore);
    }

    #[test]
    fn commander_auto_organize_and_combined_arms_roles() {
        let (deu, rus) = load_test_nations();
        let map = MapData::flat(32, 4096.0, 65, 128, 10.0);
        let grid = BuildingGrid::build(&map);
        let mut w = SimWorld::new_battle(
            &map,
            NationId::Germany,
            deu,
            rus,
            BattleScale::Medium,
            MissionMode::Conquest,
            32,
        );

        w.auto_organize_taskforces(&map, NationId::Germany);
        let deu_tfs: Vec<_> = w
            .taskforces
            .iter()
            .filter(|t| t.nation == NationId::Germany)
            .collect();
        assert!(
            deu_tfs.len() >= 2,
            "auto-organize should create multiple balanced Kampfgruppen, got {}",
            deu_tfs.len()
        );
        assert!(
            deu_tfs.iter().all(|t| !t.unit_ids.is_empty() && !t.role_label.is_empty()),
            "every KG must have units and a role label"
        );

        // Verify removing a unit & re-assigning unassigned reserves.
        let sample_uid = deu_tfs[0].unit_ids[0];
        let sample_tf = deu_tfs[0].id;
        w.remove_unit_from_taskforce(sample_uid);
        assert_eq!(w.find_unit(sample_uid).unwrap().taskforce_id, None);
        let reassigned = w.assign_unassigned_to_taskforces(&map, NationId::Germany);
        assert!(reassigned >= 1, "expected removed unit to be reassigned");
        assert!(w.find_unit(sample_uid).unwrap().taskforce_id.is_some());

        // 1-click zone objective lock.
        let z1 = w.zones[0].id;
        let z1_center = w.zones[0].center;
        w.set_taskforce_zone_objective(sample_tf, z1);
        let tf_after = w.taskforces.iter().find(|t| t.id == sample_tf).unwrap();
        assert_eq!(tf_after.target_zone, Some(z1));
        assert_eq!(tf_after.objective_xz, z1_center);

        // Step simulation and verify combined-arms execution (no panics, recon ambush ROE, AA/LOG move).
        let recon_id = w
            .units
            .iter()
            .find(|u| u.nation == NationId::Germany && u.archetype.role == UnitRole::Recon)
            .map(|u| u.id);
        let damaged_uid = w
            .units
            .iter()
            .find(|u| {
                u.nation == NationId::Germany
                    && u.alive
                    && u.taskforce_id.is_some()
                    && u.archetype.role == UnitRole::MainBattleTank
            })
            .map(|u| u.id);
        if let Some(id) = damaged_uid {
            let max_hp = w.find_unit(id).unwrap().max_hp;
            w.find_unit_mut(id).unwrap().hp = max_hp * 0.6;
        }
        for _ in 0..35 {
            w.step(0.05, &map, &grid);
        }
        if let Some(rid) = recon_id {
            let r = w.find_unit(rid).unwrap();
            assert_eq!(
                r.fire_rule,
                FireRule::Ambush,
                "KG recon must stay on Ambush ROE during ReconScreen/Defend"
            );
        }
        // Check a logistics unit in a KG received a move order when its KG member was damaged.
        if let Some(log_u) = w.units.iter().find(|u| {
            u.nation == NationId::Germany && u.archetype.role.is_logistics() && u.taskforce_id.is_some()
        }) {
            assert!(
                !matches!(log_u.order, UnitOrder::Idle) || log_u.supply_remaining > 0.0,
                "KG logistics must remain operational"
            );
        }
    }

    #[test]
    fn recon_drone_nerf_cover_and_aa_shootdown() {
        let map = MapData::flat(42, 2048.0, 65, 128, 10.0);
        let grid = BuildingGrid::build(&map);
        let deu = load_nation_from_file("../../data/nations/germany.ron").unwrap();
        let rus = load_nation_from_file("../../data/nations/russia.ron").unwrap();
        let mut w = SimWorld::empty(&map, NationId::Germany, deu.clone(), rus.clone(), 42, false, false);
        w.cp_deu = 500.0;
        w.tech_deu.unlocked = vec![TechUpgradeId::UnlockTier2, TechUpgradeId::DoctrineReconDrone];

        // Launching costs 110 BP, sets 95s cooldown, 35s duration, 28 HP, and blocks a second concurrent drone.
        let drone_center = [1024.0, 1024.0];
        assert!(w.call_recon_drone(&map, NationId::Germany, drone_center));
        assert!((w.cp_deu - 390.0).abs() < 1e-2);
        assert!((w.drone_cooldown_deu - 95.0).abs() < 1e-2);
        assert_eq!(w.drones.len(), 1);
        assert!((w.drones[0].remaining_sec - 35.0).abs() < 1e-2);
        assert!((w.drones[0].hp - 28.0).abs() < 1e-2);
        // Second drone denied even if cooldown reset while first is active.
        w.drone_cooldown_deu = 0.0;
        assert!(!w.call_recon_drone(&map, NationId::Germany, [800.0, 800.0]));

        // Enemy MBT at 600m away from drone position must NOT be spotted (nerfed 380m sector).
        let rus_arch = rus.units.iter().find(|a| a.id == "rus_t90a").unwrap().clone();
        let far_id = w.spawn_unit(
            &map,
            PlatoonId(1),
            NationId::Russia,
            rus_arch.clone(),
            "T-72 Far".into(),
            [1624.0, 1024.0],
            0.0,
        );
        w.update_spotting(&map, &grid);
        assert!(w.find_unit(far_id).unwrap().spotted_by_player <= 0.0);

        // Smoke blocks drone optics even inside 380m.
        let close_id = w.spawn_unit(
            &map,
            PlatoonId(1),
            NationId::Russia,
            rus_arch,
            "T-72 Close".into(),
            [1200.0, 1024.0],
            0.0,
        );
        let dpos = w.drones[0].pos;
        w.smoke_clouds.push(SmokeCloud {
            pos: [0.5 * (dpos[0] + 1200.0), 0.5 * (dpos[1] + 2.0), 1024.0],
            radius_m: 120.0,
            max_radius_m: 120.0,
            age: 0.0,
            duration: 30.0,
        });
        w.update_spotting(&map, &grid);
        assert!(w.find_unit(close_id).unwrap().spotted_by_player <= 0.0);

        // Enemy Gepard AA shoots down a hostile Russian drone inside range!
        w.smoke_clouds.clear();
        w.drones.clear();
        w.sandbox_spawn_drone(&map, NationId::Russia, [1024.0, 1024.0]);
        let gepard = deu.units.iter().find(|a| a.id == "deu_gepard").unwrap().clone();
        w.spawn_unit(
            &map,
            PlatoonId(2),
            NationId::Germany,
            gepard,
            "Gepard Test".into(),
            [624.0, 1024.0],
            std::f32::consts::FRAC_PI_2,
        );
        for _ in 0..300 {
            w.step(0.05, &map, &grid);
            if w.drones.is_empty() {
                break;
            }
        }
        assert!(
            w.drones.is_empty(),
            "Enemy Gepard AA must shoot down orbiting recon drone inside range!"
        );
    }

    #[test]
    fn sandbox_mode_spawn_ai_heal_clear_and_doctrines() {
        let map = MapData::flat(777, 2048.0, 65, 128, 10.0);
        let grid = BuildingGrid::build(&map);
        let deu = load_nation_from_file("../../data/nations/germany.ron").unwrap();
        let rus = load_nation_from_file("../../data/nations/russia.ron").unwrap();
        let mut w = SimWorld::new_sandbox(&map, NationId::Germany, deu, rus, 777);

        assert!(w.sandbox_mode);
        assert!(!w.fog_of_war_enabled);
        assert!(!w.ai_enabled_deu && !w.ai_enabled_rus);
        assert_eq!(w.tech_deu.max_unlocked_tier(), 2);
        assert_eq!(w.tech_rus.max_unlocked_tier(), 2);

        let mbts = w.sandbox_spawn_units(&map, NationId::Germany, "deu_leopard_2a6", [800.0, 1024.0], 2);
        let helis = w.sandbox_spawn_units(&map, NationId::Russia, "rus_ka52", [1200.0, 1024.0], 1);
        assert_eq!(mbts.len(), 2);
        assert_eq!(helis.len(), 1);

        // Toggle doctrines freely & refresh APS.
        w.sandbox_toggle_doctrine(NationId::Germany, TechUpgradeId::DoctrineArmorAps);
        assert!(w.tech_deu.has_aps());
        assert_eq!(w.find_unit(mbts[0]).unwrap().aps_charges, 3);
        w.sandbox_toggle_doctrine(NationId::Russia, TechUpgradeId::DoctrinePrecisionArty);
        assert!(w.tech_rus.has_precision_arty());

        // Damage & drain ammo, then heal & rearm all.
        let u = w.find_unit_mut(mbts[0]).unwrap();
        u.hp = 12.0;
        u.ammo = 0;
        u.aps_charges = 0;
        w.sandbox_heal_rearm_all();
        let u = w.find_unit(mbts[0]).unwrap();
        assert_eq!(u.hp, u.max_hp);
        assert_eq!(u.ammo, u.archetype.ammo_capacity);
        assert_eq!(u.aps_charges, 3);

        // Weather & AI toggles + continuous stepping never ends the sandbox.
        w.sandbox_set_weather(WeatherKind::Storm);
        assert_eq!(w.weather, WeatherKind::Storm);
        w.sandbox_set_ai(NationId::Germany, true);
        w.sandbox_set_ai(NationId::Russia, true);
        w.set_ai_difficulty(AiDifficulty::Extreme);
        assert_eq!(w.effective_ai_difficulty(), AiDifficulty::Extreme);
        for _ in 0..40 {
            w.step(0.05, &map, &grid);
        }
        assert_eq!(w.outcome, BattleOutcome::Ongoing);

        // Delete near & clear.
        let removed = w.sandbox_delete_near(
            [w.find_unit(helis[0]).unwrap().pos[0], w.find_unit(helis[0]).unwrap().pos[2]],
            25.0,
        );
        assert_eq!(removed, 1);
        w.sandbox_clear_units(None);
        assert!(w.units.is_empty());
    }

    #[test]
    fn vehicle_smooth_kinematics_and_bidirectional_bridge_crossing() {
        let map = MapData::flat(91, 2048.0, 65, 128, 10.0);
        let grid = BuildingGrid::build(&map);
        let deu = load_nation_from_file("../../data/nations/germany.ron").unwrap();
        let rus = load_nation_from_file("../../data/nations/russia.ron").unwrap();
        let leo_arch = deu.units.iter().find(|a| a.id == "deu_leopard_2a6").unwrap().clone();

        // 1. Inertia & pivot check: MBT ordered 180 deg behind facing ramps smoothly instead of snapping.
        let mut w = SimWorld::empty(&map, NationId::Germany, deu.clone(), rus.clone(), 91, false, false);
        let tank_id = w.spawn_unit(
            &map,
            PlatoonId(1),
            NationId::Germany,
            leo_arch.clone(),
            "Leo Inertia".into(),
            [1024.0, 1024.0],
            0.0, // Facing +Z
        );
        w.issue_move_formation(&map, &[tank_id], [1024.0, 700.0], OrderMoveMode::Move); // Behind (-Z)
        for _ in 0..3 {
            w.step(0.05, &map, &grid); // 0.15s
        }
        let max_mps = leo_arch.max_speed_kmh / 3.6;
        let t_early = w.find_unit(tank_id).unwrap();
        assert!(
            t_early.cur_speed_mps > 0.5 && t_early.cur_speed_mps < max_mps * 0.85,
            "Heavy MBT must ramp speed responsively (got {:.2} vs max {:.2})",
            t_early.cur_speed_mps,
            max_mps
        );
        for _ in 0..30 {
            w.step(0.05, &map, &grid); // +1.5s
        }
        let t_fast = w.find_unit(tank_id).unwrap();
        assert!(
            t_fast.cur_speed_mps > max_mps * 0.70,
            "Heavy MBT must reach snappy cruise speed quickly (got {:.2} vs max {:.2})",
            t_fast.cur_speed_mps,
            max_mps
        );

        // 2. Bidirectional bridge crossing: DEU and RUS MBTs cross a river bridge from opposite banks.
        let mut bmap = MapData::flat(92, 1200.0, 65, 128, 14.0);
        bmap.river_enabled = true;
        bmap.water_level = 10.0;
        let sr = bmap.surface_res as usize;
        let hr = bmap.height_res as usize;
        let h_step = bmap.size_m / (hr - 1) as f32;
        for iz in 0..hr {
            for ix in 0..hr {
                let x = ix as f32 * h_step;
                let y = if (x - 600.0).abs() < 28.0 { 6.0 } else { 14.0 };
                bmap.heights[iz * hr + ix] = y;
            }
        }
        let s_step = bmap.size_m / sr as f32;
        for iz in 0..sr {
            for ix in 0..sr {
                let x = (ix as f32 + 0.5) * s_step;
                if (x - 600.0).abs() < 28.0 {
                    bmap.terrain_kind[iz * sr + ix] = TerrainKind::RiverBed;
                }
            }
        }
        bmap.bridges.push(crate::map::Bridge {
            start: [565.0, 600.0],
            end: [635.0, 600.0],
            width: 12.0,
            deck_y: 14.2,
            piers: 2,
        });
        let bgrid = BuildingGrid::build(&bmap);
        let mut wb = SimWorld::empty(&bmap, NationId::Germany, deu, rus, 92, false, false);
        let west_id = wb.spawn_unit(
            &bmap,
            PlatoonId(1),
            NationId::Germany,
            leo_arch.clone(),
            "West Leo".into(),
            [490.0, 600.0],
            std::f32::consts::FRAC_PI_2,
        );
        let east_id = wb.spawn_unit(
            &bmap,
            PlatoonId(2),
            NationId::Russia,
            leo_arch,
            "East Tank".into(),
            [710.0, 600.0],
            -std::f32::consts::FRAC_PI_2,
        );
        wb.issue_move_formation(&bmap, &[west_id], [720.0, 600.0], OrderMoveMode::Move);
        wb.issue_move_formation(&bmap, &[east_id], [480.0, 600.0], OrderMoveMode::Move);
        for _ in 0..800 {
            wb.step(0.05, &bmap, &bgrid);
            let wx = wb.find_unit(west_id).unwrap().pos[0];
            let ex = wb.find_unit(east_id).unwrap().pos[0];
            if wx > 660.0 && ex < 540.0 {
                break;
            }
        }
        let wx = wb.find_unit(west_id).unwrap().pos[0];
        let ex = wb.find_unit(east_id).unwrap().pos[0];
        assert!(
            wx > 660.0,
            "West MBT failed to cross bridge eastward (stopped at x={wx:.1})"
        );
        assert!(
            ex < 540.0,
            "East MBT failed to cross bridge westward (stopped at x={ex:.1})"
        );
    }

    fn make_unbridged_river_map() -> MapData {
        let mut rmap = MapData::flat(101, 1200.0, 121, 128, 14.0);
        rmap.river_enabled = true;
        rmap.water_level = 10.0;
        let hr = rmap.height_res as usize;
        let h_step = rmap.size_m / (hr - 1) as f32;
        for iz in 0..hr {
            for ix in 0..hr {
                let x = ix as f32 * h_step;
                let dist = (x - 600.0).abs();
                let y = if dist < 24.0 {
                    6.5
                } else if dist < 44.0 {
                    let t = (dist - 24.0) / 20.0;
                    6.5 + t * (14.0 - 6.5)
                } else {
                    14.0
                };
                rmap.heights[iz * hr + ix] = y;
            }
        }
        let sr = rmap.surface_res as usize;
        let s_step = rmap.size_m / sr as f32;
        for iz in 0..sr {
            for ix in 0..sr {
                let x = (ix as f32 + 0.5) * s_step;
                if (x - 600.0).abs() < 30.0 {
                    rmap.terrain_kind[iz * sr + ix] = TerrainKind::RiverBed;
                }
            }
        }
        // Add one permanent bridge far south to confirm permanent bridges are untouched when temp bridge collapses.
        rmap.bridges.push(crate::map::Bridge {
            start: [555.0, 1080.0],
            end: [645.0, 1080.0],
            width: 12.0,
            deck_y: 14.2,
            piers: 2,
        });
        rmap
    }

    #[test]
    fn bridge_layer_deploy_crossing_and_destructible_temp_bridge() {
        let rmap = make_unbridged_river_map();
        let grid = BuildingGrid::build(&rmap);
        let deu = load_nation_from_file("../../data/nations/germany.ron").unwrap();
        let rus = load_nation_from_file("../../data/nations/russia.ron").unwrap();
        let biber = deu.units.iter().find(|a| a.id == "deu_biber").unwrap().clone();
        let leo = deu.units.iter().find(|a| a.id == "deu_leopard_2a6").unwrap().clone();

        let mut w = SimWorld::empty(&rmap, NationId::Germany, deu, rus, 101, false, false);
        let biber_id = w.spawn_unit(
            &rmap,
            PlatoonId(1),
            NationId::Germany,
            biber,
            "Biber-1".into(),
            [525.0, 500.0],
            std::f32::consts::FRAC_PI_2,
        );
        let leo_id = w.spawn_unit(
            &rmap,
            PlatoonId(1),
            NationId::Germany,
            leo,
            "Leo-1".into(),
            [490.0, 500.0],
            std::f32::consts::FRAC_PI_2,
        );
        assert_eq!(w.find_unit(biber_id).unwrap().bridge_kits, 1);

        // Deploy temporary bridge over the unbridged northern river crossing.
        assert!(w.issue_deploy_bridge(&rmap, &[biber_id], [600.0, 500.0]));
        for _ in 0..450 {
            w.step(0.05, &rmap, &grid);
            if !w.temp_bridges.is_empty() {
                break;
            }
        }
        assert_eq!(w.temp_bridges.len(), 1, "Biber should deploy 1 temporary bridge");
        assert_eq!(w.find_unit(biber_id).unwrap().bridge_kits, 0);

        // Non-amphibious MBT paths and crosses eastward across the newly deployed temp bridge.
        w.issue_move_formation(&rmap, &[leo_id], [700.0, 500.0], OrderMoveMode::Move);
        for _ in 0..800 {
            w.step(0.05, &rmap, &grid);
            if w.find_unit(leo_id).unwrap().pos[0] > 665.0 {
                break;
            }
        }
        assert!(
            w.find_unit(leo_id).unwrap().pos[0] > 665.0,
            "Leo must cross deployed temp bridge (stopped at x={:.1})",
            w.find_unit(leo_id).unwrap().pos[0]
        );

        // Destroy temp bridge; permanent map bridge remains intact.
        let perm_count_before = rmap.bridges.len();
        let tb_id = w.temp_bridges[0].id;
        w.damage_temp_bridge(tb_id, 500.0, &rmap);
        assert!(w.temp_bridges.is_empty(), "Destroyed temp bridge must be removed");
        assert_eq!(rmap.bridges.len(), perm_count_before);
    }

    #[test]
    fn amphibious_unit_swims_river_at_reduced_speed() {
        let mut rmap = MapData::flat(102, 1200.0, 121, 128, 14.0);
        rmap.river_enabled = true;
        rmap.water_level = 10.0;
        let hr = rmap.height_res as usize;
        let h_step = rmap.size_m / (hr - 1) as f32;
        for iz in 0..hr {
            for ix in 0..hr {
                let x = ix as f32 * h_step;
                let dist = (x - 600.0).abs();
                let y = if dist < 24.0 {
                    7.0
                } else if dist < 44.0 {
                    7.0 + ((dist - 24.0) / 20.0) * 7.0
                } else {
                    14.0
                };
                rmap.heights[iz * hr + ix] = y;
            }
        }
        let grid = BuildingGrid::build(&rmap);
        let deu = load_nation_from_file("../../data/nations/germany.ron").unwrap();
        let rus = load_nation_from_file("../../data/nations/russia.ron").unwrap();
        let fennek = deu.units.iter().find(|a| a.id == "deu_fennek").unwrap().clone();
        let leo = deu.units.iter().find(|a| a.id == "deu_leopard_2a6").unwrap().clone();
        assert!(fennek.is_amphibious);
        assert!(!leo.is_amphibious);

        let mut w = SimWorld::empty(&rmap, NationId::Germany, deu, rus, 102, false, false);
        let amph_id = w.spawn_unit(
            &rmap,
            PlatoonId(1),
            NationId::Germany,
            fennek.clone(),
            "Fennek-Amph".into(),
            [520.0, 600.0],
            std::f32::consts::FRAC_PI_2,
        );
        let mbt_id = w.spawn_unit(
            &rmap,
            PlatoonId(1),
            NationId::Germany,
            leo,
            "Leo-Land".into(),
            [520.0, 560.0],
            std::f32::consts::FRAC_PI_2,
        );
        w.issue_move_formation(&rmap, &[amph_id], [690.0, 600.0], OrderMoveMode::Move);
        w.issue_move_formation(&rmap, &[mbt_id], [690.0, 560.0], OrderMoveMode::Move);

        let mut saw_reduced_swim_speed = false;
        let max_mps = fennek.max_speed_kmh / 3.6;
        for _ in 0..900 {
            w.step(0.05, &rmap, &grid);
            let a = w.find_unit(amph_id).unwrap();
            if rmap.sample_height(a.pos[0], a.pos[2]) < rmap.water_level - 0.1
                && a.cur_speed_mps > 0.5
                && a.cur_speed_mps < max_mps * 0.55
            {
                saw_reduced_swim_speed = true;
            }
            if a.pos[0] > 655.0 {
                break;
            }
        }
        assert!(
            w.find_unit(amph_id).unwrap().pos[0] > 655.0,
            "Amphibious Fennek must swim across unbridged river (stopped at x={:.1})",
            w.find_unit(amph_id).unwrap().pos[0]
        );
        assert!(
            saw_reduced_swim_speed,
            "Amphibious unit should swim at reduced water speed"
        );
        assert!(
            w.find_unit(mbt_id).unwrap().pos[0] < 590.0,
            "Non-amphibious MBT must NOT swim across unbridged river (got x={:.1})",
            w.find_unit(mbt_id).unwrap().pos[0]
        );
    }

    #[test]
    fn owned_interceptor_cap_patrol_and_transport_heli_single_squad_airdrop() {
        let map = MapData::flat(103, 4096.0, 65, 128, 25.0);
        let grid = BuildingGrid::build(&map);
        let deu = load_nation_from_file("../../data/nations/germany.ron").unwrap();
        let rus = load_nation_from_file("../../data/nations/russia.ron").unwrap();
        let ef = deu.units.iter().find(|a| a.id == "deu_eurofighter").unwrap().clone();
        let nh90 = deu.units.iter().find(|a| a.id == "deu_nh90").unwrap().clone();
        let inf = deu.units.iter().find(|a| a.role == UnitRole::LineInfantry).unwrap().clone();
        let ka52 = rus.units.iter().find(|a| a.id == "rus_ka52").unwrap().clone();
        assert_eq!(nh90.can_transport_squads, 1);

        let mut w = SimWorld::empty(&map, NationId::Germany, deu, rus, 103, false, false);
        let ef_id = w.spawn_unit(
            &map,
            PlatoonId(1),
            NationId::Germany,
            ef,
            "EF2000-1".into(),
            [1200.0, 2048.0],
            std::f32::consts::FRAC_PI_2,
        );
        w.find_unit_mut(ef_id).unwrap().order = UnitOrder::AirPatrol {
            center: [2048.0, 2048.0],
        };
        let enemy_heli = w.spawn_unit(
            &map,
            PlatoonId(2),
            NationId::Russia,
            ka52,
            "Ka52-Target".into(),
            [2048.0, 2048.0],
            -std::f32::consts::FRAC_PI_2,
        );

        // Owned interceptor orbits on CAP without despawning off-map and engages enemy air target.
        let mut fired_aam = false;
        for _ in 0..350 {
            w.step(0.05, &map, &grid);
            if w.projectiles.iter().any(|p| p.kind == ProjectileKind::AamMissile) {
                fired_aam = true;
            }
            if !w.find_unit(enemy_heli).unwrap().alive {
                break;
            }
        }
        assert!(w.find_unit(ef_id).is_some(), "Owned interceptor must NEVER despawn off-map");
        assert!(fired_aam || !w.find_unit(enemy_heli).unwrap().alive, "Interceptor must engage enemy air");

        // Transport helicopter carries max 1 squad and descends to unload cleanly on dry land.
        let deu2 = load_nation_from_file("../../data/nations/germany.ron").unwrap();
        let rus2 = load_nation_from_file("../../data/nations/russia.ron").unwrap();
        let mut wh = SimWorld::empty(&map, NationId::Germany, deu2, rus2, 104, false, false);
        let heli_id = wh.spawn_unit(
            &map,
            PlatoonId(1),
            NationId::Germany,
            nh90,
            "NH90-1".into(),
            [1400.0, 1400.0],
            0.0,
        );
        let inf1 = wh.spawn_unit(
            &map,
            PlatoonId(1),
            NationId::Germany,
            inf.clone(),
            "Squad-1".into(),
            [1400.0, 1405.0],
            0.0,
        );
        let inf2 = wh.spawn_unit(
            &map,
            PlatoonId(1),
            NationId::Germany,
            inf,
            "Squad-2".into(),
            [1408.0, 1405.0],
            0.0,
        );
        wh.find_unit_mut(heli_id).unwrap().altitude_m = 4.5;
        wh.issue_mount(&map, &[inf1, inf2], heli_id);
        for _ in 0..100 {
            wh.step(0.05, &map, &grid);
            if !wh.find_unit(heli_id).unwrap().passengers.is_empty() {
                break;
            }
        }
        assert_eq!(wh.find_unit(heli_id).unwrap().passengers.len(), 1, "NH90 limited to 1 infantry squad");
        assert!(wh.find_unit(inf2).unwrap().loaded_in.is_none());

        // Lift back to cruise alt, order unload, verify descent & clean dry-land drop.
        wh.find_unit_mut(heli_id).unwrap().altitude_m = 42.0;
        wh.issue_dismount_or_unload(&map, &[heli_id]);
        assert!(wh.find_unit(heli_id).unwrap().pending_air_unload);
        for _ in 0..100 {
            wh.step(0.05, &map, &grid);
            if wh.find_unit(heli_id).unwrap().passengers.is_empty() {
                break;
            }
        }
        assert!(wh.find_unit(heli_id).unwrap().passengers.is_empty());
        assert!(wh.find_unit(inf1).unwrap().loaded_in.is_none());
    }

    #[test]
    fn conquest_zones_are_fairly_balanced_between_sides() {
        let deu = load_nation_from_file("../../data/nations/germany.ron").unwrap();
        let rus = load_nation_from_file("../../data/nations/russia.ron").unwrap();

        for (seed, tc) in [(11u64, [1150.0, 2048.0]), (29u64, [2950.0, 1700.0]), (53u64, [1450.0, 2600.0])] {
            let mut map = MapData::flat(seed, 4096.0, 65, 128, 10.0);
            map.town_center = tc;
            map.landmark_ruin = Some([(tc[0] - 420.0).clamp(240.0, 3850.0), (tc[1] + 240.0).clamp(240.0, 3850.0)]);
            map.homebases = vec![
                HomebaseSite {
                    side: 0,
                    center: [560.0, 2048.0],
                    yaw: 0.0,
                    runway_start: [420.0, 1900.0],
                    runway_end: [700.0, 1900.0],
                    helipad: [520.0, 2200.0],
                },
                HomebaseSite {
                    side: 1,
                    center: [3536.0, 2048.0],
                    yaw: PI,
                    runway_start: [3676.0, 1900.0],
                    runway_end: [3396.0, 1900.0],
                    helipad: [3576.0, 2200.0],
                },
            ];
            let deu_anchor = [560.0, 2048.0];
            let rus_anchor = [3536.0, 2048.0];
            let d_bases = dist_xz(deu_anchor, rus_anchor);
            let max_skew = (d_bases * 0.12).max(120.0);

            let w = SimWorld::new_battle(
                &map,
                NationId::Germany,
                deu.clone(),
                rus.clone(),
                BattleScale::Small,
                MissionMode::Conquest,
                seed,
            );
            assert_eq!(w.zones.len(), 3, "Conquest must create 3 zones");
            for i in 0..w.zones.len() {
                let z = &w.zones[i];
                let skew = (dist_xz(z.center, deu_anchor) - dist_xz(z.center, rus_anchor)).abs();
                assert!(
                    skew <= max_skew,
                    "seed {seed} zone {} ({:?}) skew {skew:.1}m exceeds {max_skew:.1}m",
                    z.name,
                    z.center
                );
                for j in (i + 1)..w.zones.len() {
                    let sep = dist_xz(z.center, w.zones[j].center);
                    assert!(
                        sep >= 250.0,
                        "seed {seed} zones {} and {} too close ({sep:.1}m)",
                        z.name,
                        w.zones[j].name
                    );
                }
            }
        }
    }

    #[test]
    fn defense_and_assault_spawns_never_trapped_in_courtyard() {
        let deu = load_nation_from_file("../../data/nations/germany.ron").unwrap();
        let rus = load_nation_from_file("../../data/nations/russia.ron").unwrap();

        let mut map = MapData::flat(71, 4096.0, 65, 128, 10.0);
        let tc = [2048.0f32, 2048.0f32];
        map.town_center = tc;
        // Build a sealed 4-wall Altstadt courtyard ring completely enclosing `town_center`.
        let r = 36.0f32;
        for (ox, oz, sx, sz) in [
            (0.0, -r, 84.0, 14.0),
            (0.0, r, 84.0, 14.0),
            (-r, 0.0, 14.0, 84.0),
            (r, 0.0, 14.0, 84.0),
        ] {
            map.buildings.push(Building {
                pos: [tc[0] + ox, 10.0, tc[1] + oz],
                size: [sx, 12.0, sz],
                yaw: 0.0,
                kind: BuildingKind::AltstadtRowhouse,
                wall_color: [0.75, 0.72, 0.66],
                roof_color: [0.55, 0.28, 0.22],
                max_garrison_squads: 2,
            });
        }

        let nav_check = NavGrid::build(&map);
        assert!(
            !nav_check.is_exterior_connected(tc),
            "Courtyard center must be detected as disconnected pocket"
        );

        for mode in [MissionMode::Defense, MissionMode::Assault] {
            let w = SimWorld::new_battle(
                &map,
                NationId::Germany,
                deu.clone(),
                rus.clone(),
                BattleScale::Medium,
                mode,
                71,
            );
            let mut veh_checked = 0usize;
            for u in &w.units {
                if !u.alive || u.is_embarked() || u.archetype.role.is_air() || u.archetype.role.is_infantry() {
                    continue;
                }
                let xz = [u.pos[0], u.pos[2]];
                assert!(
                    w.nav.is_exterior_connected(xz),
                    "{mode:?}: vehicle {} spawned disconnected from exterior at {xz:?}",
                    u.callsign
                );
                assert!(
                    !is_point_near_any_building(&map, xz[0], xz[1], 1.5),
                    "{mode:?}: vehicle {} spawned overlapping building at {xz:?}",
                    u.callsign
                );
                veh_checked += 1;
            }
            assert!(veh_checked > 4, "{mode:?}: expected spawned ground vehicles");
        }
    }

    #[test]
    fn formations_wedge_column_and_ctrl_point_converge() {
        let deu = load_nation_from_file("../../data/nations/germany.ron").unwrap();
        let rus = load_nation_from_file("../../data/nations/russia.ron").unwrap();
        let map = MapData::flat(83, 4096.0, 65, 128, 10.0);
        let mbt = deu.units.iter().find(|u| u.role == UnitRole::MainBattleTank).unwrap().clone();
        let mut w = SimWorld::empty(&map, NationId::Germany, deu, rus, 83, false, false);

        let mut ids = Vec::new();
        for i in 0..4 {
            ids.push(w.spawn_unit(
                &map,
                PlatoonId(1),
                NationId::Germany,
                mbt.clone(),
                format!("Leo-{i}"),
                [1000.0 + i as f32 * 16.0, 1000.0],
                0.0,
            ));
        }
        let target = [1024.0, 1500.0]; // Moving roughly along +Z.

        // 1. Wedge: leader ahead at target, wingmen offset laterally and behind.
        w.issue_move_formation_ex(&map, &ids, target, OrderMoveMode::Move, false, false, FormationKind::Wedge);
        let goals_wedge: Vec<[f32; 2]> = ids
            .iter()
            .map(|&id| match w.find_unit(id).unwrap().order {
                UnitOrder::MoveTo { target } => target,
                other => panic!("expected MoveTo, got {other:?}"),
            })
            .collect();
        assert!(dist_xz(goals_wedge[0], target) < 6.0, "Wedge leader at apex");
        assert!(goals_wedge[1][1] < goals_wedge[0][1] - 8.0, "Wingman 1 behind apex");
        assert!(goals_wedge[2][1] < goals_wedge[0][1] - 8.0, "Wingman 2 behind apex");
        assert!((goals_wedge[1][0] - goals_wedge[2][0]).abs() > 20.0, "Wingmen spread laterally");

        // 2. Column: all units trailing behind leader along travel axis.
        w.issue_move_formation_ex(&map, &ids, target, OrderMoveMode::Move, false, false, FormationKind::Column);
        let goals_col: Vec<[f32; 2]> = ids
            .iter()
            .map(|&id| match w.find_unit(id).unwrap().order {
                UnitOrder::MoveTo { target } => target,
                other => panic!("expected MoveTo, got {other:?}"),
            })
            .collect();
        for k in 1..4 {
            assert!(
                goals_col[k][1] < goals_col[k - 1][1] - 8.0,
                "Column slot {k} must trail behind slot {}",
                k - 1
            );
            assert!(
                (goals_col[k][0] - goals_col[0][0]).abs() < 8.5,
                "Column slot {k} must stay aligned laterally"
            );
        }

        // 3. Ctrl+Right-Click exact point converge: all units receive the exact same target.
        w.issue_move_formation_ex(&map, &ids, target, OrderMoveMode::Move, false, true, FormationKind::Wedge);
        let goals_pt: Vec<[f32; 2]> = ids
            .iter()
            .map(|&id| match w.find_unit(id).unwrap().order {
                UnitOrder::MoveTo { target } => target,
                other => panic!("expected MoveTo, got {other:?}"),
            })
            .collect();
        for k in 0..4 {
            assert!(
                dist_xz(goals_pt[k], target) < 6.0,
                "Converge slot {k} must target exact point, got {:?}",
                goals_pt[k]
            );
        }
    }

    #[test]
    fn player_override_pauses_commander_until_arrival_or_stop() {
        let deu = load_nation_from_file("../../data/nations/germany.ron").unwrap();
        let rus = load_nation_from_file("../../data/nations/russia.ron").unwrap();
        let map = MapData::flat(91, 4096.0, 65, 128, 10.0);
        let grid = BuildingGrid::build(&map);
        let mbt = deu.units.iter().find(|u| u.role == UnitRole::MainBattleTank).unwrap().clone();
        let mut w = SimWorld::empty(&map, NationId::Germany, deu, rus, 91, false, false);

        let uid = w.spawn_unit(
            &map,
            PlatoonId(1),
            NationId::Germany,
            mbt,
            "Leo-OV".into(),
            [1000.0, 1000.0],
            0.0,
        );
        let tf_obj = [2200.0, 2200.0];
        w.assign_to_taskforce(0, &[uid], CommanderStance::Assault, tf_obj);

        // Manual player order overrides Commander until arrival.
        let manual_dest = [1040.0, 1000.0];
        w.issue_move_formation_ex(&map, &[uid], manual_dest, OrderMoveMode::Move, false, false, FormationKind::Line);
        w.mark_player_override(&[uid]);
        assert!(w.find_unit(uid).unwrap().player_override);

        // Step past COMMANDER_INTERVAL_SEC while still moving — commander must NOT overwrite manual destination.
        w.commander_timer = 0.0;
        w.step(0.05, &map, &grid);
        assert!(w.find_unit(uid).unwrap().player_override);
        match w.find_unit(uid).unwrap().order {
            UnitOrder::MoveTo { target } => assert!(dist_xz(target, manual_dest) < 8.0),
            other => panic!("Commander unexpectedly overrode manual order: {other:?}"),
        }

        // Advance until arrival: player_override clears automatically.
        for _ in 0..160 {
            w.step(0.05, &map, &grid);
            if !w.find_unit(uid).unwrap().player_override {
                break;
            }
        }
        assert!(
            !w.find_unit(uid).unwrap().player_override,
            "player_override must clear once unit reaches manual destination"
        );

        // Test manual stop ([X]) immediately clearing override & waking commander.
        let far_manual = [800.0, 800.0];
        w.issue_move_formation_ex(&map, &[uid], far_manual, OrderMoveMode::Move, false, false, FormationKind::Line);
        w.mark_player_override(&[uid]);
        assert!(w.find_unit(uid).unwrap().player_override);
        w.issue_stop(&[uid]);
        assert!(!w.find_unit(uid).unwrap().player_override, "issue_stop must clear player_override");
        assert!(w.commander_timer <= 0.001, "issue_stop must trigger immediate commander recalculation");
        w.step(0.05, &map, &grid);
        assert!(
            !matches!(w.find_unit(uid).unwrap().order, UnitOrder::Idle),
            "Commander must resume taskforce order immediately after stop"
        );
    }

    #[test]
    fn supersonic_owned_jets_accelerate_and_execute_cas_and_recon() {
        let deu = load_nation_from_file("../../data/nations/germany.ron").unwrap();
        let rus = load_nation_from_file("../../data/nations/russia.ron").unwrap();
        let mut map = MapData::flat(107, 4096.0, 65, 128, 10.0);
        map.homebases = vec![HomebaseSite {
            side: 0,
            center: [500.0, 2048.0],
            yaw: 0.0,
            runway_start: [350.0, 2048.0],
            runway_end: [650.0, 2048.0],
            helipad: [500.0, 2220.0],
        }];
        let grid = BuildingGrid::build(&map);
        let t90 = rus.units.iter().find(|u| u.role == UnitRole::MainBattleTank).unwrap().clone();
        let mut w = SimWorld::empty(&map, NationId::Germany, deu, rus, 107, false, false);
        w.cp_deu = 5000.0;
        w.tech_deu.unlocked.push(TechUpgradeId::UnlockTier2);
        w.tech_deu.unlocked.push(TechUpgradeId::UnlockTier3);

        let ef_id = w
            .requisition_unit(&map, NationId::Germany, "deu_eurofighter", Some([2000.0, 2048.0]))
            .expect("Eurofighter requisition");
        let cas_id = w
            .requisition_unit(&map, NationId::Germany, "deu_tornado", Some([2000.0, 2048.0]))
            .expect("Tornado permanent CAS requisition");
        let enemy_tank = w.spawn_unit(
            &map,
            PlatoonId(2),
            NationId::Russia,
            t90,
            "T90-TGT".into(),
            [1850.0, 2048.0],
            0.0,
        );
        w.find_unit_mut(enemy_tank).unwrap().spotted_by_player = 30.0;

        // Switch Eurofighter to ReconSweep and keep Tornado on CloseAirSupport.
        w.issue_jet_mission(&[ef_id], JetMission::ReconSweep, Some([2000.0, 2048.0]));
        w.issue_jet_mission(&[cas_id], JetMission::CloseAirSupport, Some([1850.0, 2048.0]));
        assert_eq!(w.find_unit(ef_id).unwrap().jet_mission, JetMission::ReconSweep);
        assert_eq!(w.find_unit(cas_id).unwrap().jet_mission, JetMission::CloseAirSupport);
        assert_eq!(w.find_unit(cas_id).unwrap().airstrike_stage, 0);

        let mut cas_engaged = false;
        for _ in 0..220 {
            w.step(0.05, &map, &grid);
            if let Some(t) = w.find_unit(enemy_tank) {
                if !t.alive || t.hp < t.max_hp - 1.0 {
                    cas_engaged = true;
                }
            }
            if w.projectiles.iter().any(|p| p.nation == NationId::Germany) {
                cas_engaged = true;
            }
        }
        let ef = w.find_unit(ef_id).expect("Owned Eurofighter must persist");
        let cas = w.find_unit(cas_id).expect("Owned Tornado must persist");
        assert!(ef.cur_speed_mps > 200.0, "Eurofighter must fly at high speed, got {}", ef.cur_speed_mps);
        assert!(ef.afterburner >= 0.25, "Afterburner must stay active");
        assert!(cas.cur_speed_mps > 170.0, "Tornado must accelerate fast, got {}", cas.cur_speed_mps);
        assert!(cas_engaged, "Permanent CAS Tornado must engage spotted ground target");
    }

    #[test]
    fn three_player_ffa_spawns_capture_combat_and_victory() {
        let deu = load_nation_from_file("../../data/nations/germany.ron").unwrap();
        let rus = load_nation_from_file("../../data/nations/russia.ron").unwrap();
        let map = MapData::flat(201, 4096.0, 65, 128, 10.0);
        let grid = BuildingGrid::build(&map);

        let mut rules = MatchRules::default();
        rules.mission_mode = MissionMode::Conquest;
        rules.scale = BattleScale::Tiny;
        rules.vp_limit = 100.0;
        rules.enable_bp_economy = true;

        let mut s0 = PlayerSlotConfig::empty(PlayerId(0), NationId::Germany, 0);
        s0.active = true;
        s0.name = "Alpha".to_string();
        let mut s1 = PlayerSlotConfig::empty(PlayerId(1), NationId::Russia, 1);
        s1.active = true;
        s1.name = "Bravo".to_string();
        let mut s2 = PlayerSlotConfig::empty(PlayerId(2), NationId::Germany, 2);
        s2.active = true;
        s2.name = "Charlie".to_string();
        let s3 = PlayerSlotConfig::empty(PlayerId(3), NationId::Russia, 3);

        let mut w = SimWorld::new_multiplayer_battle(
            &map,
            PlayerId(0),
            deu,
            rus,
            rules,
            &[s0, s1, s2, s3],
        );
        assert!(w.is_multiplayer);
        assert_eq!(w.players.len(), 3);
        for p in [PlayerId(0), PlayerId(1), PlayerId(2)] {
            assert!(
                w.units.iter().any(|u| u.alive && u.owner == p),
                "Player {:?} must spawn units",
                p
            );
        }
        assert!(w.are_enemies(PlayerId(0), PlayerId(1)));
        assert!(w.are_enemies(PlayerId(0), PlayerId(2)));
        assert!(w.are_enemies(PlayerId(1), PlayerId(2)));

        // Non-overlapping homebases for all 3 players.
        let hb0 = w.players[0].homebase.center;
        let hb1 = w.players[1].homebase.center;
        let hb2 = w.players[2].homebase.center;
        assert!(dist_xz(hb0, hb1) > 800.0);
        assert!(dist_xz(hb0, hb2) > 800.0);
        assert!(dist_xz(hb1, hb2) > 800.0);

        // Place a P2 unit directly inside zone 0 and clear nearby rivals so P2 captures & wins.
        let zone_c = w.zones[0].center;
        for u in &mut w.units {
            if u.owner != PlayerId(2) {
                u.pos[0] = 200.0;
                u.pos[2] = 200.0;
                u.waypoints.clear();
                u.order = UnitOrder::Idle;
            }
        }
        let p2_uid = w.units.iter().find(|u| u.alive && u.owner == PlayerId(2)).unwrap().id;
        if let Some(u) = w.find_unit_mut(p2_uid) {
            u.pos[0] = zone_c[0];
            u.pos[2] = zone_c[1];
            u.waypoints.clear();
            u.order = UnitOrder::Idle;
        }
        let mut won_by_team2 = false;
        for _ in 0..400 {
            w.step(0.2, &map, &grid);
            if matches!(w.outcome, BattleOutcome::TeamVictory { team: 2, .. }) {
                won_by_team2 = true;
                break;
            }
        }
        assert!(
            won_by_team2,
            "Team 2 should capture zone 0 and reach TeamVictory, got outcome={:?}, team_vp={:?}",
            w.outcome, w.team_vp
        );
    }

    #[test]
    fn two_vs_two_allies_share_vision_never_friendly_fire_and_bp_toggle_works() {
        let deu = load_nation_from_file("../../data/nations/germany.ron").unwrap();
        let rus = load_nation_from_file("../../data/nations/russia.ron").unwrap();
        let map = MapData::flat(202, 4096.0, 65, 128, 10.0);
        let grid = BuildingGrid::build(&map);

        let mut rules = MatchRules::default();
        rules.mission_mode = MissionMode::Conquest;
        rules.scale = BattleScale::Tiny;
        rules.enable_bp_economy = false;
        rules.starting_cp = 500.0;
        rules.fog_of_war = true;

        let mut slots = [
            PlayerSlotConfig::empty(PlayerId(0), NationId::Germany, 0),
            PlayerSlotConfig::empty(PlayerId(1), NationId::Russia, 1),
            PlayerSlotConfig::empty(PlayerId(2), NationId::Germany, 0),
            PlayerSlotConfig::empty(PlayerId(3), NationId::Russia, 1),
        ];
        for s in &mut slots {
            s.active = true;
        }
        let mut w = SimWorld::new_multiplayer_battle(
            &map,
            PlayerId(0),
            deu.clone(),
            rus,
            rules,
            &slots,
        );
        assert!(w.are_allies(PlayerId(0), PlayerId(2)));
        assert!(w.are_allies(PlayerId(1), PlayerId(3)));
        assert!(w.are_enemies(PlayerId(0), PlayerId(1)));
        assert!(w.are_enemies(PlayerId(2), PlayerId(3)));

        // Position P2 right next to P1 (far from P0) so P2 spots P1 and shares vision with ally P0.
        let u0 = w.units.iter().find(|u| u.alive && u.owner == PlayerId(0)).unwrap().id;
        let u1 = w.units.iter().find(|u| u.alive && u.owner == PlayerId(1)).unwrap().id;
        let u2 = w.units.iter().find(|u| u.alive && u.owner == PlayerId(2)).unwrap().id;
        for u in &mut w.units {
            u.pos = [300.0, 10.0, 300.0];
            u.waypoints.clear();
            u.order = UnitOrder::Idle;
        }
        if let Some(a) = w.find_unit_mut(u0) {
            a.pos = [400.0, 10.0, 400.0];
        }
        if let Some(b) = w.find_unit_mut(u2) {
            b.pos = [2000.0, 10.0, 2000.0];
        }
        if let Some(e) = w.find_unit_mut(u1) {
            e.pos = [2120.0, 10.0, 2000.0];
        }
        w.step(0.1, &map, &grid);
        let enemy_unit = w.find_unit(u1).unwrap();
        assert!(
            w.is_unit_visible_to(enemy_unit, PlayerId(0)),
            "Ally P0 must see enemy spotted by teammate P2 via shared spotted_mask"
        );

        // Friendly fire check: move P0 and P2 right next to each other and try AttackTarget.
        let u2_hp_before = w.find_unit(u2).unwrap().hp;
        if let Some(a) = w.find_unit_mut(u0) {
            a.pos = [1200.0, 10.0, 1200.0];
        }
        if let Some(b) = w.find_unit_mut(u2) {
            b.pos = [1280.0, 10.0, 1200.0];
        }
        w.apply_player_command(
            &map,
            &grid,
            PlayerId(0),
            &PlayerCommand::AttackTarget {
                unit_ids: vec![u0],
                target_id: u2,
            },
        );
        for _ in 0..40 {
            w.step(0.05, &map, &grid);
        }
        assert!(
            (w.find_unit(u2).unwrap().hp - u2_hp_before).abs() < 0.01,
            "Allies P0 and P2 must never deal friendly fire"
        );

        // BP disabled: CP must not rise, and BuyUpgrade / RequisitionUnit must be ignored.
        let cp_before = w.player_state(PlayerId(0)).unwrap().cp;
        let units_before = w.units.len();
        let req_id = deu.units[0].id.clone();
        w.apply_player_command(
            &map,
            &grid,
            PlayerId(0),
            &PlayerCommand::BuyUpgrade(TechUpgradeId::DoctrineArmorAps),
        );
        w.apply_player_command(
            &map,
            &grid,
            PlayerId(0),
            &PlayerCommand::RequisitionUnit {
                archetype_id: req_id,
                rally_xz: None,
            },
        );
        w.step(2.0, &map, &grid);
        assert!(
            (w.player_state(PlayerId(0)).unwrap().cp - cp_before).abs() < 0.01,
            "CP must stay unchanged when enable_bp_economy = false"
        );
        assert_eq!(w.units.len(), units_before, "RequisitionUnit must be blocked without BP");
        assert!(w.player_state(PlayerId(0)).unwrap().tech.unlocked.is_empty());
    }

    #[test]
    fn player_command_validates_ownership_and_snapshot_roundtrip_preserves_world() {
        let deu = load_nation_from_file("../../data/nations/germany.ron").unwrap();
        let rus = load_nation_from_file("../../data/nations/russia.ron").unwrap();
        let map = MapData::flat(203, 4096.0, 65, 128, 10.0);
        let grid = BuildingGrid::build(&map);

        let rules = MatchRules {
            scale: BattleScale::Tiny,
            ..MatchRules::default()
        };
        let mut s0 = PlayerSlotConfig::empty(PlayerId(0), NationId::Germany, 0);
        s0.active = true;
        let mut s1 = PlayerSlotConfig::empty(PlayerId(1), NationId::Russia, 1);
        s1.active = true;
        let slots = [s0, s1];

        let mut host = SimWorld::new_multiplayer_battle(
            &map,
            PlayerId(0),
            deu.clone(),
            rus.clone(),
            rules.clone(),
            &slots,
        );
        let mut client = SimWorld::new_multiplayer_battle(
            &map,
            PlayerId(1),
            deu,
            rus,
            rules,
            &slots,
        );

        let p0_uid = host.units.iter().find(|u| u.alive && u.owner == PlayerId(0)).unwrap().id;
        let orig_order = host.find_unit(p0_uid).unwrap().order;

        // P1 attempting to move P0's unit must be rejected!
        host.apply_player_command(
            &map,
            &grid,
            PlayerId(1),
            &PlayerCommand::MoveFormation {
                unit_ids: vec![p0_uid],
                target_xz: [1900.0, 1900.0],
                mode: OrderMoveMode::Move,
                append: false,
                converge_on_point: false,
                formation: FormationKind::Line,
            },
        );
        assert_eq!(host.find_unit(p0_uid).unwrap().order, orig_order);

        // P0 moving P0's own unit must succeed!
        let dest = [1800.0, 2100.0];
        host.apply_player_command(
            &map,
            &grid,
            PlayerId(0),
            &PlayerCommand::MoveFormation {
                unit_ids: vec![p0_uid],
                target_xz: dest,
                mode: OrderMoveMode::Move,
                append: false,
                converge_on_point: false,
                formation: FormationKind::Wedge,
            },
        );
        assert!(matches!(host.find_unit(p0_uid).unwrap().order, UnitOrder::MoveTo { .. }));

        host.team_vp[0] = 240.5;
        host.team_vp[1] = 115.25;
        let snap = host.capture_net_snapshot(1.0);
        client.apply_net_snapshot(snap, &map);

        assert_eq!(client.units.len(), host.units.len());
        assert_eq!(client.zones.len(), host.zones.len());
        assert!((client.team_vp[0] - 240.5).abs() < 0.01);
        assert!((client.team_vp[1] - 115.25).abs() < 0.01);
        let hu = host.find_unit(p0_uid).unwrap();
        let cu = client.find_unit(p0_uid).unwrap();
        assert_eq!(cu.owner, hu.owner);
        assert!((cu.hp - hu.hp).abs() < 0.01);
        assert!(dist_xz([cu.pos[0], cu.pos[2]], [hu.pos[0], hu.pos[2]]) < 0.01);
        assert_eq!(cu.order, hu.order);
    }

    #[test]
    fn five_nations_sp_cross_matchup_and_4p_ffa() {
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/nations");
        let nations = NationCatalog::load_from_dir(&base).expect("load all 5 nations");
        let map = MapData::flat(505, 4096.0, 65, 128, 10.0);
        let grid = BuildingGrid::build(&map);

        // 1. Cross-nation SP battle: France vs China.
        let mut sp = SimWorld::new_battle_full(
            &map,
            NationId::France,
            NationId::China,
            nations.clone(),
            BattleScale::Small,
            MissionMode::Conquest,
            505,
            None,
        );
        assert_eq!(sp.side_nations, [NationId::France, NationId::China]);
        assert!(sp.units.iter().any(|u| u.alive && u.nation == NationId::France));
        assert!(sp.units.iter().any(|u| u.alive && u.nation == NationId::China));
        for _ in 0..60 {
            sp.step(1.0 / 30.0, &map, &grid);
        }

        // AMX-10RC (wheeled 105mm recon cannon) must fire APFSDS, not autocannon.
        let amx = nations
            .get(NationId::France)
            .units
            .iter()
            .find(|u| u.id == "fra_amx10rc")
            .expect("fra_amx10rc");
        assert_eq!(classify_primary_projectile(amx), ProjectileKind::Apfsds);

        // Britain Challenger 2 must be the toughest MBT.
        let ch2 = nations
            .get(NationId::Britain)
            .units
            .iter()
            .find(|u| u.id == "gbr_challenger2")
            .expect("gbr_challenger2");
        assert!(ch2.hp >= 115.0, "Challenger 2 HP: {}", ch2.hp);
        assert!(
            ch2.armor.front_mm >= 900.0,
            "Challenger 2 front armor: {}",
            ch2.armor.front_mm
        );

        // 2. 4-player FFA: DEU vs CHN vs FRA vs GBR.
        let rules = MatchRules {
            scale: BattleScale::Tiny,
            mission_mode: MissionMode::Conquest,
            ..MatchRules::default()
        };
        let ffa_nations = [
            NationId::Germany,
            NationId::China,
            NationId::France,
            NationId::Britain,
        ];
        let mut slots = Vec::new();
        for (i, &nat) in ffa_nations.iter().enumerate() {
            let mut s = PlayerSlotConfig::empty(PlayerId(i as u8), nat, i as u8);
            s.active = true;
            s.is_ai = i > 0;
            s.name = format!("P{}-{}", i + 1, nat.short_code());
            let pr = crate::roster::builtin_presets_for(
                nations.get(nat),
                rules.scale,
                rules.mission_mode,
            )
            .into_iter()
            .next()
            .expect("preset");
            s.roster = pr.roster;
            s.roster_name = pr.name;
            slots.push(s);
        }
        let mut ffa = SimWorld::new_multiplayer_battle_full(
            &map,
            PlayerId(0),
            nations,
            rules,
            &slots,
        );
        for &nat in &ffa_nations {
            assert!(
                ffa.units.iter().any(|u| u.alive && u.nation == nat),
                "Expected spawned units for {nat:?} in 4p FFA"
            );
        }
        for _ in 0..60 {
            ffa.step(1.0 / 30.0, &map, &grid);
        }
    }

    #[test]
    fn six_slot_3v3_3v1_and_defense_multi_faction() {
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/nations");
        let nations = NationCatalog::load_from_dir(&base).expect("load all 5 nations");
        let map = MapData::flat(606, 4096.0, 65, 128, 10.0);
        let grid = BuildingGrid::build(&map);

        let make_slot = |idx: u8, nat: NationId, team: u8, mode: MissionMode, scale: BattleScale| {
            let mut s = PlayerSlotConfig::empty(PlayerId(idx), nat, team);
            s.active = true;
            s.is_ai = idx > 0;
            s.name = format!("P{}", idx + 1);
            let pr = crate::roster::builtin_presets_for(nations.get(nat), scale, mode)
                .into_iter()
                .next()
                .expect("preset");
            s.roster = pr.roster;
            s.roster_name = pr.name;
            s
        };

        // 1. 3v3: DEU + FRA + GBR (Team 0) vs RUS + CHN + RUS (Team 1).
        let rules_3v3 = MatchRules {
            scale: BattleScale::Tiny,
            mission_mode: MissionMode::Conquest,
            fog_of_war: true,
            ..MatchRules::default()
        };
        let slots_3v3 = [
            make_slot(0, NationId::Germany, 0, rules_3v3.mission_mode, rules_3v3.scale),
            make_slot(1, NationId::France, 0, rules_3v3.mission_mode, rules_3v3.scale),
            make_slot(2, NationId::Britain, 0, rules_3v3.mission_mode, rules_3v3.scale),
            make_slot(3, NationId::Russia, 1, rules_3v3.mission_mode, rules_3v3.scale),
            make_slot(4, NationId::China, 1, rules_3v3.mission_mode, rules_3v3.scale),
            make_slot(5, NationId::Russia, 1, rules_3v3.mission_mode, rules_3v3.scale),
        ];
        let mut w3v3 = SimWorld::new_multiplayer_battle_full(
            &map,
            PlayerId(0),
            nations.clone(),
            rules_3v3,
            &slots_3v3,
        );
        assert_eq!(w3v3.players.len(), 6);
        for i in 0u8..6 {
            assert!(
                w3v3.units.iter().any(|u| u.alive && u.owner == PlayerId(i)),
                "Expected units for slot P{}",
                i + 1
            );
        }
        // Teammates on Team 0 must be allies & grouped closer to each other than to Team 1.
        assert!(w3v3.are_allies(PlayerId(0), PlayerId(1)));
        assert!(w3v3.are_allies(PlayerId(0), PlayerId(2)));
        assert!(w3v3.are_enemies(PlayerId(0), PlayerId(3)));
        let hb0 = w3v3.players[0].homebase.center;
        let hb1 = w3v3.players[1].homebase.center;
        let hb4 = w3v3.players[4].homebase.center;
        assert!(
            dist_xz(hb0, hb1) < dist_xz(hb0, hb4),
            "Teammates hb0-hb1 ({:.0}) should spawn closer than opposing hb0-hb4 ({:.0})",
            dist_xz(hb0, hb1),
            dist_xz(hb0, hb4)
        );
        for i in 0..6 {
            for j in (i + 1)..6 {
                assert!(
                    dist_xz(w3v3.players[i].homebase.center, w3v3.players[j].homebase.center) > 200.0,
                    "Homebases P{} and P{} must remain separated",
                    i + 1,
                    j + 1
                );
            }
        }
        // Verify zero friendly fire between P0 and ally P2.
        let u0 = w3v3.units.iter().find(|u| u.alive && u.owner == PlayerId(0)).unwrap().id;
        let u2 = w3v3.units.iter().find(|u| u.alive && u.owner == PlayerId(2)).unwrap().id;
        let u2_hp = w3v3.find_unit(u2).unwrap().hp;
        if let Some(a) = w3v3.find_unit_mut(u0) {
            a.pos = [1600.0, 10.0, 1600.0];
        }
        if let Some(b) = w3v3.find_unit_mut(u2) {
            b.pos = [1660.0, 10.0, 1600.0];
        }
        w3v3.apply_player_command(
            &map,
            &grid,
            PlayerId(0),
            &PlayerCommand::AttackTarget {
                unit_ids: vec![u0],
                target_id: u2,
            },
        );
        for _ in 0..45 {
            w3v3.step(1.0 / 30.0, &map, &grid);
        }
        assert!(
            (w3v3.find_unit(u2).unwrap().hp - u2_hp).abs() < 0.01,
            "Allies in 3v3 must never deal friendly fire"
        );

        // 2. 1v3 Defense: GBR solo (Team 0) vs RUS + CHN + FRA (Team 1).
        let rules_def = MatchRules {
            scale: BattleScale::Tiny,
            mission_mode: MissionMode::Defense,
            enable_bp_economy: false,
            ..MatchRules::default()
        };
        let slots_def = [
            make_slot(0, NationId::Britain, 0, rules_def.mission_mode, rules_def.scale),
            make_slot(1, NationId::Russia, 1, rules_def.mission_mode, rules_def.scale),
            make_slot(2, NationId::China, 1, rules_def.mission_mode, rules_def.scale),
            make_slot(3, NationId::France, 1, rules_def.mission_mode, rules_def.scale),
        ];
        let mut wdef = SimWorld::new_multiplayer_battle_full(
            &map,
            PlayerId(0),
            nations,
            rules_def,
            &slots_def,
        );
        assert!(wdef.defense_wave_spawned);
        assert!(wdef.prep_time_remaining > 0.0);
        assert!(
            wdef.zones.iter().all(|z| z.owner_team == Some(0)),
            "In 1v3 Defense, Team 0 must start owning all capture zones"
        );
        for _ in 0..45 {
            wdef.step(1.0 / 30.0, &map, &grid);
        }
        assert_eq!(wdef.outcome, BattleOutcome::Ongoing);
    }

    #[test]
    fn multi_slot_live_economy_fair_no_free_doctrines_and_1v1_new_nation_income() {
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/nations");
        let nations = NationCatalog::load_from_dir(&base).expect("load all 5 nations");
        let map = MapData::flat(708, 4096.0, 65, 128, 10.0);

        // 1. 1v1v1 live economy: ZERO free doctrines, ZERO free airstrike charges, equal CP & income.
        let rules = MatchRules {
            scale: BattleScale::Small,
            mission_mode: MissionMode::Conquest,
            enable_bp_economy: true,
            starting_cp: 250.0,
            cp_income_mult: 1.0,
            ..MatchRules::default()
        };
        let mut slots = Vec::new();
        for (idx, nat, diff) in [
            (0u8, NationId::Germany, AiDifficulty::Medium),
            (1u8, NationId::China, AiDifficulty::Hardcore),
            (2u8, NationId::France, AiDifficulty::Hardcore),
        ] {
            let mut s = PlayerSlotConfig::empty(PlayerId(idx), nat, idx);
            s.active = true;
            s.is_ai = idx > 0;
            s.ai_difficulty = diff;
            let pr = crate::roster::builtin_presets_for(nations.get(nat), rules.scale, rules.mission_mode)
                .into_iter()
                .next()
                .expect("preset");
            assert!(!pr.roster.doctrines.is_empty(), "Preset carries doctrines for fixed-force modes");
            s.roster = pr.roster;
            s.roster_name = pr.name;
            slots.push(s);
        }
        let w = SimWorld::new_multiplayer_battle_full(&map, PlayerId(0), nations.clone(), rules, &slots);
        for p in &w.players {
            assert!(
                p.tech.unlocked.is_empty(),
                "Live-economy player {:?} must NOT receive free doctrines, got {:?}",
                p.id,
                p.tech.unlocked
            );
            assert_eq!(p.airstrike_charges, 0, "No free off-map airstrikes in live economy");
            assert!((p.cp - 250.0).abs() < 0.01);
        }
        let inc0 = w.cp_income_for_player(PlayerId(0));
        let inc1 = w.cp_income_for_player(PlayerId(1));
        let inc2 = w.cp_income_for_player(PlayerId(2));
        assert!((inc0 - inc1).abs() < 0.01 && (inc1 - inc2).abs() < 0.01);

        // 2. Classic 1v1 SP with non-DEU/RUS nations (France vs China) earns zone BP income.
        let mut sp = SimWorld::new_battle_full(
            &map,
            NationId::France,
            NationId::China,
            nations,
            BattleScale::Small,
            MissionMode::Conquest,
            709,
            None,
        );
        sp.set_ai_difficulty(AiDifficulty::Hardcore);
        let inc_before = sp.cp_income_for(NationId::France);
        sp.zones[0].owner = Some(NationId::France);
        let inc_after = sp.cp_income_for(NationId::France);
        assert!(
            (inc_after - inc_before - 3.0).abs() < 0.01,
            "France must gain +3.0 BP/s from owned zone in 1v1 SP: before={inc_before}, after={inc_after}"
        );
        // Hardcore AI China gets exact same base income as player France (no income cheat).
        sp.zones[0].owner = None;
        let inc_fra = sp.cp_income_for(NationId::France);
        let inc_chn = sp.cp_income_for(NationId::China);
        assert!((inc_fra - inc_chn).abs() < 0.01);
    }

    #[test]
    fn logistics_combat_repair_pauses_under_fire_and_resumes_out_of_combat() {
        let (deu, rus) = load_test_nations();
        let map = MapData::flat(19, 1200.0, 65, 128, 10.0);
        let grid = BuildingGrid::build(&map);
        let mut w = SimWorld::empty(&map, NationId::Germany, deu, rus, 309, false, false);

        let leo_arch = find_archetype(&w.deu_cfg, UnitRole::MainBattleTank);
        let log_arch = find_archetype(&w.deu_cfg, UnitRole::Logistics);
        let tank_id = w.spawn_unit(
            &map,
            PlatoonId(1),
            NationId::Germany,
            leo_arch,
            "Leo-C1".to_string(),
            [500.0, 500.0],
            0.0,
        );
        let _truck_id = w.spawn_unit(
            &map,
            PlatoonId(1),
            NationId::Germany,
            log_arch,
            "KAT1-C1".to_string(),
            [520.0, 500.0],
            0.0,
        );
        {
            let t = w.find_unit_mut(tank_id).unwrap();
            t.hp = 50.0;
            t.ammo = 10;
            t.combat_repair_delay = 8.0;
        }
        // During first 2.0 s under recent fire: HP must NOT repair, ammo still resupplies.
        for _ in 0..40 {
            w.step(0.05, &map, &grid);
        }
        let t_mid = w.find_unit(tank_id).unwrap();
        assert!(
            (t_mid.hp - 50.0).abs() < 0.01,
            "tank under recent fire must not be repaired mid-combat, hp={}",
            t_mid.hp
        );
        assert!(
            t_mid.ammo > 10,
            "ammo resupply should still work while repair is paused, ammo={}",
            t_mid.ammo
        );

        // Wait past the 8 s combat delay (another 8.0 s) and verify HP repair resumes.
        for _ in 0..160 {
            w.step(0.05, &map, &grid);
        }
        let t_after = w.find_unit(tank_id).unwrap();
        assert!(
            t_after.hp > 52.0,
            "tank should resume repairs once out of combat, hp={}",
            t_after.hp
        );
    }

    #[test]
    fn multiplayer_tech_and_airstrike_use_per_player_state() {
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/nations");
        let nations = NationCatalog::load_from_dir(&base).expect("5 nations");
        let map = MapData::flat(711, 4096.0, 65, 128, 10.0);

        let rules = MatchRules {
            scale: BattleScale::Small,
            mission_mode: MissionMode::Conquest,
            enable_bp_economy: true,
            ..Default::default()
        };
        let mut s0 = PlayerSlotConfig::empty(PlayerId(0), NationId::Britain, 0);
        s0.active = true;
        s0.is_ai = false;
        let mut s1 = PlayerSlotConfig::empty(PlayerId(1), NationId::Germany, 1);
        s1.active = true;
        s1.is_ai = true;
        s1.ai_difficulty = AiDifficulty::Hardcore;
        let mut s2 = PlayerSlotConfig::empty(PlayerId(2), NationId::Russia, 2);
        s2.active = true;
        s2.is_ai = true;
        s2.ai_difficulty = AiDifficulty::Hardcore;

        let mut w = SimWorld::new_multiplayer_battle_full(&map, PlayerId(0), nations.clone(), rules, &[s0, s1, s2]);
        assert_eq!(
            w.ai_difficulty,
            AiDifficulty::Hardcore,
            "world.ai_difficulty must reflect active AI slots in multi-slot matches"
        );

        // Give ONLY P1 Tier 3 (max_unlocked_tier == 2) + PrecisionArty; legacy tech_deu/tech_rus remain completely empty!
        assert!(w.tech_deu.unlocked.is_empty() && w.tech_rus.unlocked.is_empty());
        w.players[1].tech.unlocked.push(TechUpgradeId::UnlockTier2);
        w.players[1].tech.unlocked.push(TechUpgradeId::UnlockTier3);
        w.players[1].tech.unlocked.push(TechUpgradeId::DoctrinePrecisionArty);
        w.players[1].cp = 500.0;

        let jet_id = nations
            .get(NationId::Germany)
            .units
            .iter()
            .find(|a| a.role.is_strike_aircraft())
            .unwrap()
            .id
            .clone();
        assert!(
            w.call_airstrike_for_player(&map, PlayerId(1), NationId::Germany, &jet_id, [2048.0, 2048.0]),
            "P1 with Tier 2 and BP must be able to call multi-slot airstrike"
        );
        assert!(w.players[1].cp < 500.0, "P1 BP must be deducted");
        assert!(
            w.units.iter().any(|u| u.alive && u.owner == PlayerId(1) && u.archetype.role.is_strike_aircraft() && u.airstrike_stage == 1),
            "spawned strike aircraft must belong to PlayerId(1)"
        );

        // Verify P1's PrecisionArty SMArt-155 top-attack bonus triggers on an enemy spotted tank!
        let chal = nations
            .get(NationId::Britain)
            .units
            .iter()
            .find(|a| a.role == UnitRole::MainBattleTank)
            .unwrap()
            .clone();
        let target_id = w.spawn_unit_for_player(
            &map,
            PlatoonId(99),
            PlayerId(0),
            NationId::Britain,
            chal,
            "Chal-T".to_string(),
            [2000.0, 2000.0],
            0.0,
        );
        if let Some(t) = w.find_unit_mut(target_id) {
            t.spotted_mask = 0xFF;
            t.hp = 115.0;
        }
        let proj = Projectile {
            id: 9999,
            pos: [2012.0, 10.0, 2000.0],
            prev_pos: [2012.0, 12.0, 2000.0],
            vel: [0.0, -50.0, 0.0],
            gravity: 9.81,
            target_pos: [2012.0, 10.0, 2000.0],
            shooter_id: UnitId(1),
            nation: NationId::Germany,
            owner: PlayerId(1),
            target_unit: None,
            kind: ProjectileKind::ArtilleryHe,
            pen_mm: 0.0,
            damage_ap: 0.0,
            damage_he: 1.0, // tiny HE so the -20 SMArt-155 hit is unmistakable
            he_radius_m: 15.0,
            suppression: 10.0,
            age: 1.0,
            max_age: 10.0,
        };
        w.resolve_impact(&proj, [2012.0, 10.0, 2000.0], None, &map);
        let hp_after = w.find_unit(target_id).unwrap().hp;
        assert!(
            hp_after <= 96.0,
            "P1's per-player PrecisionArty SMArt-155 top-attack must trigger (-20 HP), hp_after={hp_after}"
        );
    }

    #[test]
    fn atgm_team_fires_guided_atgm_and_direct_fire_reveals_shooter_without_breaking_silent_stealth() {
        let (deu, rus) = load_test_nations();
        let mut map = MapData::flat(77, 3000.0, 65, 300, 10.0);
        // Thick forest strip between (1000, 1500) and (1100, 1500) for LOS obscurity check.
        for iz in 147..153 {
            for ix in 100..110 {
                let idx = (iz * map.surface_res + ix) as usize;
                map.terrain_kind[idx] = TerrainKind::ForestFloor;
                map.forest_density[idx] = 250;
            }
        }
        let grid = BuildingGrid::build(&map);
        let mut w = SimWorld::empty(&map, NationId::Germany, deu, rus, 770, false, false);

        // 1. AtgmTeam must fire guided ATGMs, not Autocannon.
        let wiesel_arch = find_archetype(&w.deu_cfg, UnitRole::AtgmTeam);
        assert_eq!(
            classify_primary_projectile(&wiesel_arch),
            ProjectileKind::Atgm,
            "AtgmTeam primary projectile must be ProjectileKind::Atgm"
        );

        // 2. Direct-fire muzzle flash reveals unspotted enemy shooter to victim's team.
        let leo_arch = find_archetype(&w.deu_cfg, UnitRole::MainBattleTank);
        let t90_arch = find_archetype(&w.rus_cfg, UnitRole::MainBattleTank);
        let leo_id = w.spawn_unit(
            &map,
            PlatoonId(1),
            NationId::Germany,
            leo_arch,
            "Leo-1".to_string(),
            [1500.0, 2200.0],
            PI * 0.5,
        );
        let t90_id = w.spawn_unit(
            &map,
            PlatoonId(2),
            NationId::Russia,
            t90_arch,
            "T90-1".to_string(),
            [2400.0, 2200.0],
            -PI * 0.5,
        );
        let ti = w.find_unit_idx(leo_id).unwrap();
        let si = w.find_unit_idx(t90_id).unwrap();
        let target_pos = w.units[ti].pos;
        w.spawn_projectile(
            PendingShot {
                shooter_idx: si,
                target_idx: Some(ti),
                target_pos: [target_pos[0], target_pos[1] + 1.4, target_pos[2]],
                kind: ProjectileKind::Apfsds,
                use_atgm: false,
                morale_state: MoraleState::Steady,
                ambush_bonus: false,
            },
            &map,
        );
        let shooter_after = w.find_unit(t90_id).unwrap();
        assert!(
            shooter_after.spotted_by_player >= 2.0,
            "Direct-fire muzzle flash must reveal enemy shooter to player (got {})",
            shooter_after.spotted_by_player
        );
        assert!(
            (shooter_after.spotted_mask & 1) != 0,
            "Direct-fire muzzle flash must set team 0 spotted_mask bit"
        );

        // 3. Silent unit in dense forest remains unspotted and cannot shoot through thick canopy (vis < 0.28).
        let stealth_w = w.spawn_unit(
            &map,
            PlatoonId(3),
            NationId::Germany,
            wiesel_arch,
            "Wiesel-S".to_string(),
            [950.0, 1500.0],
            PI * 0.5,
        );
        let probe_t90 = w.spawn_unit(
            &map,
            PlatoonId(4),
            NationId::Russia,
            find_archetype(&w.rus_cfg, UnitRole::MainBattleTank),
            "T90-P".to_string(),
            [1150.0, 1500.0],
            -PI * 0.5,
        );
        w.find_unit_mut(stealth_w).unwrap().fire_rule = FireRule::HoldFire;
        w.find_unit_mut(stealth_w).unwrap().stationary_sec = 6.0;
        w.find_unit_mut(probe_t90).unwrap().spotted_by_player = 5.0;
        w.find_unit_mut(probe_t90).unwrap().spotted_mask = 0x0F;
        w.update_spotting(&map, &grid);
        assert_eq!(
            w.find_unit(stealth_w).unwrap().spotted_by_enemy,
            0.0,
            "Silent unit behind thick forest must stay hidden"
        );
        let sw_idx = w.find_unit_idx(stealth_w).unwrap();
        let pt_idx = w.find_unit_idx(probe_t90).unwrap();
        assert!(
            w.can_engage(
                sw_idx,
                pt_idx,
                &map,
                &grid,
                NationId::Germany,
                NationId::Germany,
                true
            )
            .is_none(),
            "Thick forest canopy (100m, Blocked/Obscured < 0.28) must block direct-fire can_engage"
        );
    }

    #[test]
    fn vehicle_nav_traverses_steep_graded_road_and_unstucks_from_building_corner() {
        let (deu, rus) = load_test_nations();

        // (a) Graded road with slope ~0.65 (> off-road limit 0.48) must be passable for vehicles.
        let mut rmap = MapData::flat(91, 1024.0, 129, 256, 10.0);
        for iz in 0..rmap.height_res {
            for ix in 0..rmap.height_res {
                let x = ix as f32 * rmap.height_spacing();
                let y = if x <= 500.0 {
                    10.0
                } else if x >= 540.0 {
                    36.0
                } else {
                    10.0 + ((x - 500.0) / 40.0) * 26.0
                };
                rmap.heights[(iz * rmap.height_res + ix) as usize] = y;
            }
        }
        for iz in 0..rmap.surface_res {
            for ix in 0..rmap.surface_res {
                let z = (iz as f32 + 0.5) * (rmap.size_m / rmap.surface_res as f32);
                if (z - 512.0).abs() <= 24.0 {
                    let idx = (iz * rmap.surface_res + ix) as usize;
                    rmap.terrain_kind[idx] = TerrainKind::AsphaltRoad;
                    rmap.road_mask[idx] = 220;
                }
            }
        }
        assert!(
            !is_water_or_steep_cliff(&rmap, 520.0, 512.0),
            "Graded road with slope ~0.65 must be passable"
        );
        assert!(
            is_water_or_steep_cliff(&rmap, 520.0, 300.0),
            "Off-road cliff with slope ~0.65 must remain impassable"
        );
        let rgrid = BuildingGrid::build(&rmap);
        let mut rw = SimWorld::empty(&rmap, NationId::Germany, deu.clone(), rus.clone(), 910, false, false);
        let leo_arch = find_archetype(&rw.deu_cfg, UnitRole::MainBattleTank);
        let lid = rw.spawn_unit(
            &rmap,
            PlatoonId(1),
            NationId::Germany,
            leo_arch.clone(),
            "Leo-Road".to_string(),
            [470.0, 512.0],
            PI * 0.5,
        );
        rw.issue_move_formation(&rmap, &[lid], [585.0, 512.0], OrderMoveMode::Move);
        for _ in 0..220 {
            rw.step(0.1, &rmap, &rgrid);
        }
        let leo_road_x = rw.find_unit(lid).unwrap().pos[0];
        assert!(
            leo_road_x > 550.0,
            "Vehicle must traverse steep graded road without freezing (x={leo_road_x})"
        );

        // (b) Vehicle wedged next to rotated buildings must trigger escalating unstuck and never penetrate OBBs.
        let mut bmap = MapData::flat(92, 1024.0, 129, 256, 10.0);
        bmap.buildings.push(Building {
            pos: [512.0, 10.0, 504.0],
            size: [14.0, 12.0, 26.0],
            yaw: 0.35,
            kind: BuildingKind::AltstadtRowhouse,
            wall_color: [0.8, 0.78, 0.74],
            roof_color: [0.55, 0.25, 0.2],
            max_garrison_squads: 2,
        });
        bmap.buildings.push(Building {
            pos: [524.0, 10.0, 520.0],
            size: [22.0, 12.0, 12.0],
            yaw: -0.35,
            kind: BuildingKind::IndustrialWarehouse,
            wall_color: [0.7, 0.7, 0.7],
            roof_color: [0.35, 0.35, 0.35],
            max_garrison_squads: 2,
        });
        let bgrid = BuildingGrid::build(&bmap);
        let mut bw = SimWorld::empty(&bmap, NationId::Germany, deu, rus, 920, false, false);
        let wid = bw.spawn_unit(
            &bmap,
            PlatoonId(2),
            NationId::Germany,
            leo_arch,
            "Leo-Corner".to_string(),
            [498.0, 508.0],
            PI * 0.5,
        );
        // Force a bad initial waypoint directly inside the building so obstacle slide + unstuck must recover it.
        if let Some(u) = bw.find_unit_mut(wid) {
            u.order = UnitOrder::MoveTo {
                target: [580.0, 512.0],
            };
            u.waypoints = vec![[512.0, 504.0], [580.0, 512.0]];
        }
        let mut max_stuck = 0.0f32;
        for _ in 0..240 {
            bw.step(0.1, &bmap, &bgrid);
            let u = bw.find_unit(wid).unwrap();
            max_stuck = max_stuck.max(u.stuck_timer);
            assert!(
                !bw.nav.any_building_overlaps_xz(&bmap, u.pos[0], u.pos[2], 0.1),
                "Unstuck vehicle must never penetrate building OBB at ({:.1}, {:.1})",
                u.pos[0],
                u.pos[2]
            );
        }
        let final_u = bw.find_unit(wid).unwrap();
        assert!(
            max_stuck < 4.5,
            "Escalating unstuck must prevent stuck_timer from climbing indefinitely (max={max_stuck})"
        );
        assert!(
            final_u.pos[0] > 530.0,
            "Vehicle must escape building corner and reach destination side (x={:.1}, z={:.1}, wp={:?}, order={:?})",
            final_u.pos[0],
            final_u.pos[2],
            final_u.waypoints,
            final_u.order
        );
    }
}
