use glam::Vec3;
use serde::{Deserialize, Serialize};

/// Surface classification used by simulation (passability, cover, LOS) and rendering.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum Biome {
    #[default]
    CentralEuropeSummer,
    EasternSteppeAutumn,
    AlpineWinter,
}

impl Biome {
    pub fn label_de(self) -> &'static str {
        match self {
            Self::CentralEuropeSummer => "Mitteleuropa (Sommer)",
            Self::EasternSteppeAutumn => "Osteuropa (Herbst-Steppe)",
            Self::AlpineWinter => "Alpenvorland (Winter)",
        }
    }

    pub fn from_name(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "summer" | "sommer" | "europe" | "central" => Some(Self::CentralEuropeSummer),
            "autumn" | "fall" | "herbst" | "steppe" => Some(Self::EasternSteppeAutumn),
            "winter" | "snow" | "alpine" | "alpen" => Some(Self::AlpineWinter),
            _ => None,
        }
    }

    pub fn all() -> &'static [Biome] {
        &[
            Self::CentralEuropeSummer,
            Self::EasternSteppeAutumn,
            Self::AlpineWinter,
        ]
    }
}

/// Macro battlefield topology preset (supports river valleys, multi-channel deltas, coastal seas, and highland passes).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum MapType {
    #[default]
    RiverValley,
    RiverDelta,
    CoastalPeninsula,
    HighlandPass,
}

impl MapType {
    pub fn all() -> &'static [MapType] {
        &[
            Self::RiverValley,
            Self::RiverDelta,
            Self::CoastalPeninsula,
            Self::HighlandPass,
        ]
    }

    pub fn label_de(self) -> &'static str {
        match self {
            Self::RiverValley => "Flusstal (Klassik)",
            Self::RiverDelta => "Flussdelta & Inseln",
            Self::CoastalPeninsula => "Küste & Meer",
            Self::HighlandPass => "Bergpass & Hochtal",
        }
    }

    pub fn short_de(self) -> &'static str {
        match self {
            Self::RiverValley => "Flusstal",
            Self::RiverDelta => "Flussdelta",
            Self::CoastalPeninsula => "Küste & Meer",
            Self::HighlandPass => "Bergpass",
        }
    }

    pub fn from_name(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "valley" | "river" | "flusstal" | "classic" => Some(Self::RiverValley),
            "delta" | "flussdelta" | "islands" | "inseln" => Some(Self::RiverDelta),
            "coast" | "coastal" | "sea" | "kueste" | "küste" | "meer" => Some(Self::CoastalPeninsula),
            "pass" | "highland" | "bergpass" | "mountain" => Some(Self::HighlandPass),
            _ => None,
        }
    }
}

/// Military homebase location with staging area, helipad, and airstrip runway.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HomebaseSite {
    /// `0` = West (Germany default), `1` = East (Russia default).
    pub side: u8,
    pub center: [f32; 2],
    pub yaw: f32,
    pub helipad: [f32; 2],
    pub runway_start: [f32; 2],
    pub runway_end: [f32; 2],
}

#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TerrainKind {
    GrassMeadow = 0,
    CropField = 1,
    PlowedSoil = 2,
    ForestFloor = 3,
    RockSlope = 4,
    AsphaltRoad = 5,
    DirtTrack = 6,
    RiverBed = 7,
    UrbanPavement = 8,
    BridgeDeck = 9,
}

impl TerrainKind {
    pub fn display_name(self) -> &'static str {
        match self {
            TerrainKind::GrassMeadow => "Grass Meadow",
            TerrainKind::CropField => "Crop Field",
            TerrainKind::PlowedSoil => "Plowed Field",
            TerrainKind::ForestFloor => "Forest",
            TerrainKind::RockSlope => "Rocky Slope",
            TerrainKind::AsphaltRoad => "Asphalt Road",
            TerrainKind::DirtTrack => "Dirt Track",
            TerrainKind::RiverBed => "River / Bank",
            TerrainKind::UrbanPavement => "Urban Ground",
            TerrainKind::BridgeDeck => "Bridge Deck",
        }
    }

    pub fn from_u8(v: u8) -> Self {
        match v {
            0 => TerrainKind::GrassMeadow,
            1 => TerrainKind::CropField,
            2 => TerrainKind::PlowedSoil,
            3 => TerrainKind::ForestFloor,
            4 => TerrainKind::RockSlope,
            5 => TerrainKind::AsphaltRoad,
            6 => TerrainKind::DirtTrack,
            7 => TerrainKind::RiverBed,
            8 => TerrainKind::UrbanPavement,
            9 => TerrainKind::BridgeDeck,
            _ => TerrainKind::GrassMeadow,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BuildingKind {
    AltstadtRowhouse,
    FachwerkHouse,
    CornerTownhouse,
    Rathaus,
    SuburbanHouse,
    PlattenbauBlock,
    FarmhouseBarn,
    Church,
    IndustrialWarehouse,
    HilltopRuin,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TreeKind {
    Oak,
    Beech,
    Birch,
    Pine,
    HedgerowBush,
}

/// Decorative and tactical micro-props placed across towns, fields, and riverbanks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PropKind {
    GardenHedge,
    StoneWall,
    StreetLamp,
    CourtyardShed,
    Fountain,
    ShippingContainer,
    HayBale,
    GrassTuft,
    RiverReed,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PropInstance {
    pub pos: [f32; 3],
    pub scale: [f32; 3],
    pub yaw: f32,
    pub kind: PropKind,
    pub tint: [f32; 3],
}

/// Surface material for oriented rectangular paved plazas, yards, and driveways.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PlazaSurface {
    Cobblestone,
    ConcreteYard,
    GravelDrive,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PlazaRect {
    pub center: [f32; 2],
    pub half_extents: [f32; 2],
    pub yaw: f32,
    pub surface: PlazaSurface,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Building {
    /// Center of footprint on ground (`pos[1]` is ground elevation `y`).
    pub pos: [f32; 3],
    /// `[width_x, height_y, depth_z]` in meters.
    pub size: [f32; 3],
    /// Rotation around Y axis in radians.
    pub yaw: f32,
    pub kind: BuildingKind,
    pub wall_color: [f32; 3],
    pub roof_color: [f32; 3],
    pub max_garrison_squads: u8,
}

impl Building {
    /// Approximate axis-aligned XZ half-extents for fast spatial indexing.
    pub fn aabb_half_extents_xz(&self) -> [f32; 2] {
        let c = self.yaw.cos().abs();
        let s = self.yaw.sin().abs();
        let hx = self.size[0] * 0.5;
        let hz = self.size[2] * 0.5;
        [hx * c + hz * s, hx * s + hz * c]
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TreeInstance {
    pub pos: [f32; 3],
    pub scale: f32,
    pub yaw: f32,
    pub kind: TreeKind,
    pub tint: [f32; 3],
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Bridge {
    pub start: [f32; 2],
    pub end: [f32; 2],
    pub deck_y: f32,
    pub width: f32,
    pub piers: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RoadSegment {
    pub points: Vec<[f32; 2]>,
    pub width: f32,
    pub is_asphalt: bool,
}

/// Core tactical & geometric representation of a battlefield map.
/// Coordinate convention: Right-handed Y-up, 1 unit = 1 meter.
/// X = East (`0..size_m`), Y = Up, Z = South (`0..size_m`).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MapData {
    pub seed: u64,
    pub size_m: f32,
    pub height_res: u32,
    pub heights: Vec<f32>,
    pub surface_res: u32,
    pub terrain_kind: Vec<TerrainKind>,
    pub field_id: Vec<u16>,
    pub forest_density: Vec<u8>,
    pub road_mask: Vec<u8>,
    pub field_edge: Vec<u8>,
    pub water_level: f32,
    pub river_enabled: bool,
    pub river_centerline: Vec<[f32; 2]>,
    pub river_half_width: Vec<f32>,
    pub roads: Vec<RoadSegment>,
    pub bridges: Vec<Bridge>,
    pub buildings: Vec<Building>,
    pub trees: Vec<TreeInstance>,
    pub props: Vec<PropInstance>,
    pub plazas: Vec<PlazaRect>,
    /// Key camera/tactical landmarks: `[x, z]`.
    pub town_center: [f32; 2],
    pub landmark_ruin: Option<[f32; 2]>,
    #[serde(default)]
    pub biome: Biome,
    #[serde(default)]
    pub map_type: MapType,
    #[serde(default)]
    pub homebases: Vec<HomebaseSite>,
}

impl MapData {
    /// Creates a flat blank map of `size_m × size_m` (useful for unit tests and base builders).
    pub fn flat(seed: u64, size_m: f32, height_res: u32, surface_res: u32, base_height: f32) -> Self {
        let h_count = (height_res as usize) * (height_res as usize);
        let s_count = (surface_res as usize) * (surface_res as usize);
        Self {
            seed,
            size_m,
            height_res,
            heights: vec![base_height; h_count],
            surface_res,
            terrain_kind: vec![TerrainKind::GrassMeadow; s_count],
            field_id: vec![0; s_count],
            forest_density: vec![0; s_count],
            road_mask: vec![0; s_count],
            field_edge: vec![0; s_count],
            water_level: base_height - 100.0,
            river_enabled: false,
            river_centerline: Vec::new(),
            river_half_width: Vec::new(),
            roads: Vec::new(),
            bridges: Vec::new(),
            buildings: Vec::new(),
            trees: Vec::new(),
            props: Vec::new(),
            plazas: Vec::new(),
            town_center: [size_m * 0.5, size_m * 0.5],
            landmark_ruin: None,
            biome: Biome::CentralEuropeSummer,
            map_type: MapType::RiverValley,
            homebases: Vec::new(),
        }
    }

    #[inline]
    pub fn height_spacing(&self) -> f32 {
        self.size_m / (self.height_res.saturating_sub(1).max(1) as f32)
    }

    #[inline]
    pub fn surface_spacing(&self) -> f32 {
        self.size_m / (self.surface_res.max(1) as f32)
    }

    #[inline]
    pub fn in_bounds(&self, x: f32, z: f32) -> bool {
        x >= 0.0 && z >= 0.0 && x <= self.size_m && z <= self.size_m
    }

    /// Bilinearly interpolated height at world coordinates `(x, z)`.
    #[inline]
    pub fn sample_height(&self, x: f32, z: f32) -> f32 {
        let max_idx = (self.height_res - 1) as f32;
        let gx = (x / self.size_m * max_idx).clamp(0.0, max_idx);
        let gz = (z / self.size_m * max_idx).clamp(0.0, max_idx);

        let x0 = gx.floor() as u32;
        let z0 = gz.floor() as u32;
        let x1 = (x0 + 1).min(self.height_res - 1);
        let z1 = (z0 + 1).min(self.height_res - 1);

        let fx = gx - x0 as f32;
        let fz = gz - z0 as f32;

        let stride = self.height_res as usize;
        let h00 = self.heights[(z0 as usize) * stride + (x0 as usize)];
        let h10 = self.heights[(z0 as usize) * stride + (x1 as usize)];
        let h01 = self.heights[(z1 as usize) * stride + (x0 as usize)];
        let h11 = self.heights[(z1 as usize) * stride + (x1 as usize)];

        let hx0 = h00 + (h10 - h00) * fx;
        let hx1 = h01 + (h11 - h01) * fx;
        hx0 + (hx1 - hx0) * fz
    }

    /// Surface height including river water plane.
    #[inline]
    pub fn sample_walkable_height(&self, x: f32, z: f32) -> f32 {
        let h = self.sample_height(x, z);
        if self.river_enabled {
            h.max(self.water_level)
        } else {
            h
        }
    }

    /// Unit-length surface normal computed via central differences.
    #[inline]
    pub fn sample_normal(&self, x: f32, z: f32) -> [f32; 3] {
        let eps = self.height_spacing().max(1.0);
        let hl = self.sample_height(x - eps, z);
        let hr = self.sample_height(x + eps, z);
        let hd = self.sample_height(x, z - eps);
        let hu = self.sample_height(x, z + eps);
        let n = Vec3::new(hl - hr, 2.0 * eps, hd - hu).normalize_or_zero();
        if n.length_squared() < 1e-6 {
            [0.0, 1.0, 0.0]
        } else {
            n.to_array()
        }
    }

    /// Slope angle in degrees `[0, 90]`.
    #[inline]
    pub fn sample_slope_deg(&self, x: f32, z: f32) -> f32 {
        let n = self.sample_normal(x, z);
        n[1].clamp(-1.0, 1.0).acos().to_degrees()
    }

    #[inline]
    pub fn surface_index(&self, x: f32, z: f32) -> usize {
        let max_i = (self.surface_res - 1) as i32;
        let ix = ((x / self.size_m) * self.surface_res as f32)
            .floor()
            .clamp(0.0, max_i as f32) as usize;
        let iz = ((z / self.size_m) * self.surface_res as f32)
            .floor()
            .clamp(0.0, max_i as f32) as usize;
        iz * (self.surface_res as usize) + ix
    }

    #[inline]
    pub fn sample_terrain(&self, x: f32, z: f32) -> TerrainKind {
        self.terrain_kind[self.surface_index(x, z)]
    }

    /// Forest canopy density normalized to `[0.0, 1.0]`.
    #[inline]
    pub fn sample_forest_density(&self, x: f32, z: f32) -> f32 {
        self.forest_density[self.surface_index(x, z)] as f32 / 255.0
    }

    #[inline]
    pub fn sample_road_mask(&self, x: f32, z: f32) -> u8 {
        self.road_mask[self.surface_index(x, z)]
    }

    #[inline]
    pub fn is_on_bridge(&self, x: f32, z: f32) -> bool {
        for b in &self.bridges {
            let dx = b.end[0] - b.start[0];
            let dz = b.end[1] - b.start[1];
            let len_sq = dx * dx + dz * dz;
            if len_sq < 1e-4 {
                continue;
            }
            let t = ((x - b.start[0]) * dx + (z - b.start[1]) * dz) / len_sq;
            if (0.0..=1.0).contains(&t) {
                let px = b.start[0] + dx * t;
                let pz = b.start[1] + dz * t;
                let dist_sq = (x - px) * (x - px) + (z - pz) * (z - pz);
                let half_w = b.width * 0.55;
                if dist_sq <= half_w * half_w {
                    return true;
                }
            }
        }
        false
    }

    /// Normalized vehicle passability score `[0.0, 1.0]`.
    /// 0.0 = water / cliff / building, 1.0 = asphalt road / bridge.
    pub fn passability_score(&self, x: f32, z: f32) -> f32 {
        if self.is_on_bridge(x, z) {
            return 1.0;
        }
        let h = self.sample_height(x, z);
        if self.river_enabled && h < self.water_level - 0.15 {
            return 0.0;
        }
        let slope = self.sample_slope_deg(x, z);
        if slope >= 34.0 {
            return 0.0;
        }
        let slope_penalty = if slope > 16.0 {
            ((slope - 16.0) / 18.0) * 0.45
        } else {
            0.0
        };

        let idx = self.surface_index(x, z);
        let road = self.road_mask[idx];
        if road >= 128 {
            return (1.0 - slope_penalty * 0.3).clamp(0.0, 1.0);
        }
        if road > 24 {
            return (0.88 - slope_penalty * 0.4).clamp(0.0, 1.0);
        }

        let base = match self.terrain_kind[idx] {
            TerrainKind::AsphaltRoad | TerrainKind::BridgeDeck => 1.0,
            TerrainKind::DirtTrack => 0.88,
            TerrainKind::UrbanPavement => 0.72,
            TerrainKind::GrassMeadow => 0.78,
            TerrainKind::CropField => 0.72,
            TerrainKind::PlowedSoil => 0.62,
            TerrainKind::ForestFloor => 0.48 - (self.forest_density[idx] as f32 / 255.0) * 0.18,
            TerrainKind::RockSlope => 0.30,
            TerrainKind::RiverBed => {
                if self.river_enabled && h < self.water_level + 0.3 {
                    0.0
                } else {
                    0.50
                }
            }
        };

        (base - slope_penalty).clamp(0.0, 1.0)
    }

    /// Tactical cover & concealment score `[0.0, 1.0]`.
    pub fn cover_score(&self, x: f32, z: f32) -> f32 {
        let idx = self.surface_index(x, z);
        let forest = self.forest_density[idx] as f32 / 255.0;
        let kind_cover = match self.terrain_kind[idx] {
            TerrainKind::ForestFloor => 0.35 + forest * 0.55,
            TerrainKind::UrbanPavement => 0.42,
            TerrainKind::CropField => 0.14,
            TerrainKind::GrassMeadow => 0.08,
            TerrainKind::PlowedSoil => 0.06,
            TerrainKind::RockSlope => 0.25,
            TerrainKind::AsphaltRoad | TerrainKind::BridgeDeck | TerrainKind::DirtTrack => 0.0,
            TerrainKind::RiverBed => 0.05,
        };
        let hedge = if self.field_edge[idx] > 180 { 0.30 } else { 0.0 };
        kind_cover.max(hedge).clamp(0.0, 1.0)
    }

    /// Returns height bounds `(min_y, max_y)` across the entire map.
    pub fn height_bounds(&self) -> (f32, f32) {
        let mut min_h = f32::INFINITY;
        let mut max_h = f32::NEG_INFINITY;
        for &h in &self.heights {
            if h < min_h {
                min_h = h;
            }
            if h > max_h {
                max_h = h;
            }
        }
        (min_h, max_h)
    }

    /// Intersects a ray with the terrain heightmap using coarse marching + binary search.
    pub fn raycast_terrain(&self, origin: [f32; 3], dir: [f32; 3], max_dist: f32) -> Option<[f32; 3]> {
        let o = Vec3::from_array(origin);
        let d = Vec3::from_array(dir).normalize_or_zero();
        if d.length_squared() < 1e-6 {
            return None;
        }

        // Clip start to map horizontal bounding box with generous Y bounds.
        let (min_h, max_h) = self.height_bounds();
        let box_min = Vec3::new(0.0, min_h - 5.0, 0.0);
        let box_max = Vec3::new(self.size_m, max_h + 50.0, self.size_m);
        let (t_enter, t_exit) = intersect_aabb(o, d, box_min, box_max)?;
        let t_start = t_enter.max(0.0);
        let t_end = t_exit.min(max_dist);
        if t_end <= t_start {
            return None;
        }

        let step = (self.height_spacing() * 0.9).clamp(4.0, 12.0);
        let mut prev_t = t_start;
        let prev_p = o + d * prev_t;
        let mut prev_diff = prev_p.y - self.sample_walkable_height(prev_p.x, prev_p.z);
        if prev_diff <= 0.0 {
            return Some([prev_p.x, self.sample_walkable_height(prev_p.x, prev_p.z), prev_p.z]);
        }

        let mut t = t_start + step;
        while t <= t_end + step {
            let cur_t = t.min(t_end);
            let p = o + d * cur_t;
            let diff = p.y - self.sample_walkable_height(p.x, p.z);
            if diff <= 0.0 {
                // Binary search refinement for millimeter-level precision.
                let mut lo = prev_t;
                let mut hi = cur_t;
                let _ = prev_diff;
                for _ in 0..10 {
                    let mid = 0.5 * (lo + hi);
                    let mp = o + d * mid;
                    let md = mp.y - self.sample_walkable_height(mp.x, mp.z);
                    if md > 0.0 {
                        lo = mid;
                    } else {
                        hi = mid;
                    }
                }
                let hit = o + d * (0.5 * (lo + hi));
                let y = self.sample_walkable_height(hit.x, hit.z);
                return Some([hit.x, y, hit.z]);
            }
            if cur_t >= t_end {
                break;
            }
            prev_t = cur_t;
            prev_diff = diff;
            t += step;
        }
        None
    }
}

fn intersect_aabb(origin: Vec3, dir: Vec3, bmin: Vec3, bmax: Vec3) -> Option<(f32, f32)> {
    let mut tmin = f32::NEG_INFINITY;
    let mut tmax = f32::INFINITY;

    for i in 0..3 {
        let o = origin[i];
        let d = dir[i];
        let lo = bmin[i];
        let hi = bmax[i];
        if d.abs() < 1e-8 {
            if o < lo || o > hi {
                return None;
            }
        } else {
            let inv = 1.0 / d;
            let mut t0 = (lo - o) * inv;
            let mut t1 = (hi - o) * inv;
            if t0 > t1 {
                std::mem::swap(&mut t0, &mut t1);
            }
            tmin = tmin.max(t0);
            tmax = tmax.min(t1);
            if tmin > tmax {
                return None;
            }
        }
    }
    if tmax < 0.0 {
        None
    } else {
        Some((tmin, tmax))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn height_interpolation_and_normal() {
        let mut map = MapData::flat(1, 100.0, 11, 100, 10.0);
        // Make a linear ramp along X: h(x, z) = 10 + 0.1 * x
        for iz in 0..map.height_res {
            for ix in 0..map.height_res {
                let x = ix as f32 * map.height_spacing();
                map.heights[(iz * map.height_res + ix) as usize] = 10.0 + 0.1 * x;
            }
        }
        assert!((map.sample_height(25.0, 50.0) - 12.5).abs() < 1e-3);
        let n = map.sample_normal(50.0, 50.0);
        let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        assert!((len - 1.0).abs() < 1e-4);
        assert!(n[0] < -0.05 && n[1] > 0.9);
        assert!((map.sample_slope_deg(50.0, 50.0) - 0.1f32.atan().to_degrees()).abs() < 0.1);
    }

    #[test]
    fn raycast_hits_flat_terrain() {
        let map = MapData::flat(1, 1000.0, 65, 128, 25.0);
        let hit = map
            .raycast_terrain([500.0, 225.0, 500.0], [0.0, -1.0, 0.0], 1000.0)
            .expect("should hit terrain");
        assert!((hit[0] - 500.0).abs() < 0.1);
        assert!((hit[1] - 25.0).abs() < 0.25);
        assert!((hit[2] - 500.0).abs() < 0.1);

        let angled = map
            .raycast_terrain(
                [200.0, 125.0, 300.0],
                [std::f32::consts::FRAC_1_SQRT_2, -std::f32::consts::FRAC_1_SQRT_2, 0.0],
                1000.0,
            )
            .expect("angled ray should hit terrain");
        assert!((angled[0] - 300.0).abs() < 1.0);
        assert!((angled[1] - 25.0).abs() < 0.5);
    }
}
