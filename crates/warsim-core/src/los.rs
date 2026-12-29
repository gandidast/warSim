use crate::map::{Building, MapData};
use rayon::prelude::*;

/// Visibility result along a 3D line of sight.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LosResult {
    Clear,
    /// Partially obscured by forest canopy; value is visibility factor in `(0.0, 1.0)`.
    Obscured(f32),
    Blocked,
}

/// Coarse 2D spatial grid indexing buildings for fast LOS queries.
#[derive(Clone, Debug)]
pub struct BuildingGrid {
    cell_size: f32,
    grid_dim: usize,
    cells: Vec<Vec<usize>>,
}

impl BuildingGrid {
    pub fn build(map: &MapData) -> Self {
        let grid_dim = 64usize;
        let cell_size = (map.size_m / grid_dim as f32).max(1.0);
        let mut cells = vec![Vec::new(); grid_dim * grid_dim];

        for (i, b) in map.buildings.iter().enumerate() {
            let half = b.aabb_half_extents_xz();
            let min_x = ((b.pos[0] - half[0]) / cell_size).floor().max(0.0) as usize;
            let max_x = ((b.pos[0] + half[0]) / cell_size)
                .floor()
                .min((grid_dim - 1) as f32) as usize;
            let min_z = ((b.pos[2] - half[1]) / cell_size).floor().max(0.0) as usize;
            let max_z = ((b.pos[2] + half[1]) / cell_size)
                .floor()
                .min((grid_dim - 1) as f32) as usize;
            for cz in min_z..=max_z {
                for cx in min_x..=max_x {
                    cells[cz * grid_dim + cx].push(i);
                }
            }
        }

        Self {
            cell_size,
            grid_dim,
            cells,
        }
    }

    #[inline]
    fn candidates(&self, x: f32, z: f32) -> &[usize] {
        if x < 0.0 || z < 0.0 {
            return &[];
        }
        let cx = (x / self.cell_size) as usize;
        let cz = (z / self.cell_size) as usize;
        if cx >= self.grid_dim || cz >= self.grid_dim {
            return &[];
        }
        &self.cells[cz * self.grid_dim + cx]
    }
}

/// Checks if a 3D point lies inside a rotated building box with an optional effective height override.
#[inline]
fn point_in_building_h(b: &Building, x: f32, y: f32, z: f32, height: f32) -> bool {
    if y < b.pos[1] - 0.5 || y > b.pos[1] + height {
        return false;
    }
    let dx = x - b.pos[0];
    let dz = z - b.pos[2];
    let c = b.yaw.cos();
    let s = b.yaw.sin();
    // Transform into building-local space (inverse Y rotation).
    let lx = dx * c - dz * s;
    let lz = dx * s + dz * c;
    lx.abs() <= b.size[0] * 0.5 && lz.abs() <= b.size[2] * 0.5
}

/// Evaluates 3D line of sight between `from` and `to`.
/// Checks terrain height, building geometry (via spatial grid), and cumulative forest canopy depth.
pub fn check_los(map: &MapData, grid: &BuildingGrid, from: [f32; 3], to: [f32; 3]) -> LosResult {
    check_los_damaged(map, grid, &[], from, to)
}

/// Damage-aware 3D line of sight: collapsed buildings (`building_hp[bi] <= 0.0`) only occlude
/// up to low rubble height (`2.2 m`), opening new firing lanes after heavy bombardment.
pub fn check_los_damaged(
    map: &MapData,
    grid: &BuildingGrid,
    building_hp: &[f32],
    from: [f32; 3],
    to: [f32; 3],
) -> LosResult {
    let dx = to[0] - from[0];
    let dy = to[1] - from[1];
    let dz = to[2] - from[2];
    let dist = (dx * dx + dy * dy + dz * dz).sqrt();
    if dist < 2.0 {
        return LosResult::Clear;
    }

    let step_m = 6.0f32;
    let steps = (dist / step_m).ceil() as usize;
    let inv_steps = 1.0 / steps as f32;

    // Dense forest blocks LOS after ~46m cumulative canopy depth with a smooth edge ramp.
    const MAX_FOREST_DEPTH: f32 = 46.0;
    const CANOPY_HEIGHT_M: f32 = 16.0;
    let mut forest_accum = 0.0f32;
    let seg_len = dist * inv_steps;

    // Skip very first/last step so an observer on a hill or next to a building edge doesn't self-occlude.
    for i in 1..steps {
        let t = i as f32 * inv_steps;
        let x = from[0] + dx * t;
        let y = from[1] + dy * t;
        let z = from[2] + dz * t;

        let ground_y = map.sample_height(x, z);
        if y <= ground_y + 0.15 {
            return LosResult::Blocked;
        }

        // Check nearby buildings (collapsed buildings only block up to rubble height 2.2 m).
        let cands = grid.candidates(x, z);
        for &bi in cands {
            let b = &map.buildings[bi];
            let eff_h = if building_hp.get(bi).copied().unwrap_or(1.0) <= 0.0 {
                2.2_f32.min(b.size[1])
            } else {
                b.size[1]
            };
            if point_in_building_h(b, x, y, z, eff_h) {
                return LosResult::Blocked;
            }
        }

        // Accumulate forest canopy attenuation if ray passes through tree crown height.
        if y <= ground_y + CANOPY_HEIGHT_M {
            let density = map.sample_forest_density(x, z);
            if density > 0.08 {
                let eff_d = ((density - 0.08) / 0.92).clamp(0.0, 1.0);
                // Stronger attenuation in lower-to-mid canopy.
                let height_above = (y - ground_y).max(0.0);
                let vertical_factor = if height_above < 11.0 {
                    1.0
                } else {
                    1.0 - (height_above - 11.0) / (CANOPY_HEIGHT_M - 11.0)
                };
                forest_accum += seg_len * eff_d * vertical_factor;
                if forest_accum >= MAX_FOREST_DEPTH {
                    return LosResult::Blocked;
                }
            }
        }
    }

    if forest_accum > 1.5 {
        let vis = (1.0 - (forest_accum / MAX_FOREST_DEPTH).powf(0.88)).clamp(0.10, 0.99);
        LosResult::Obscured(vis)
    } else {
        LosResult::Clear
    }
}

/// GPU-ready 2D LOS visibility mask centered on `origin`.
#[derive(Clone, Debug)]
pub struct LosField {
    pub origin: [f32; 3],
    pub radius_m: f32,
    pub grid_res: u32,
    /// `255` = clear, `128..220` = obscured in forest, `0` = blocked / outside circle.
    pub values: Vec<u8>,
}

/// Computes a circular 3D LOS visibility field in parallel using `rayon`.
pub fn compute_los_field(
    map: &MapData,
    origin_xz: [f32; 2],
    eye_height_m: f32,
    radius_m: f32,
    grid_res: u32,
) -> LosField {
    let grid = BuildingGrid::build(map);
    let ox = origin_xz[0].clamp(0.0, map.size_m);
    let oz = origin_xz[1].clamp(0.0, map.size_m);
    let oy = map.sample_walkable_height(ox, oz) + eye_height_m;
    let origin = [ox, oy, oz];

    let res = grid_res.max(32);
    let diameter = radius_m * 2.0;
    let target_eye_h = 2.0f32; // Typical vehicle target height above ground.
    let r_sq = radius_m * radius_m;

    let rows: Vec<Vec<u8>> = (0..res)
        .into_par_iter()
        .map(|iz| {
            let mut row = vec![0u8; res as usize];
            let v = (iz as f32 + 0.5) / res as f32;
            let tz = oz - radius_m + v * diameter;
            if tz < 0.0 || tz > map.size_m {
                return row;
            }
            for ix in 0..res {
                let u = (ix as f32 + 0.5) / res as f32;
                let tx = ox - radius_m + u * diameter;
                if tx < 0.0 || tx > map.size_m {
                    continue;
                }
                let ddx = tx - ox;
                let ddz = tz - oz;
                if ddx * ddx + ddz * ddz > r_sq {
                    continue;
                }
                let ty = map.sample_walkable_height(tx, tz) + target_eye_h;
                row[ix as usize] = match check_los(map, &grid, origin, [tx, ty, tz]) {
                    LosResult::Clear => 255,
                    LosResult::Obscured(vis) => (135.0 + vis * 85.0).clamp(135.0, 220.0) as u8,
                    LosResult::Blocked => 20, // Distinct non-zero marker for "inside radius, blocked"
                };
            }
            row
        })
        .collect();

    let mut values = Vec::with_capacity((res * res) as usize);
    for r in rows {
        values.extend_from_slice(&r);
    }

    // Two passes of separable 3-tap spatial smoothing ([0.25, 0.5, 0.25]) strictly among
    // inside-circle pixels so ridge, forest & building LOS edges read softly and organically.
    let ri = res as usize;
    let mut tmp = values.clone();
    for _pass in 0..2 {
        for iz in 0..ri {
            let row_off = iz * ri;
            for ix in 1..(ri - 1) {
                let c = values[row_off + ix];
                if c == 0 {
                    continue;
                }
                let l = values[row_off + ix - 1];
                let r = values[row_off + ix + 1];
                let lv = if l == 0 { c as f32 } else { l as f32 };
                let rv = if r == 0 { c as f32 } else { r as f32 };
                tmp[row_off + ix] = (lv * 0.25 + c as f32 * 0.5 + rv * 0.25).round() as u8;
            }
        }
        for iz in 1..(ri - 1) {
            let row_off = iz * ri;
            for ix in 0..ri {
                let c = tmp[row_off + ix];
                if c == 0 {
                    continue;
                }
                let u = tmp[(iz - 1) * ri + ix];
                let d = tmp[(iz + 1) * ri + ix];
                let uv = if u == 0 { c as f32 } else { u as f32 };
                let dv = if d == 0 { c as f32 } else { d as f32 };
                values[row_off + ix] = (uv * 0.25 + c as f32 * 0.5 + dv * 0.25).round() as u8;
            }
        }
    }

    LosField {
        origin,
        radius_m,
        grid_res: res,
        values,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::{BuildingKind, TerrainKind};

    #[test]
    fn clear_los_over_flat_ground() {
        let map = MapData::flat(1, 500.0, 51, 100, 10.0);
        let grid = BuildingGrid::build(&map);
        let res = check_los(&map, &grid, [50.0, 12.5, 250.0], [450.0, 12.5, 250.0]);
        assert_eq!(res, LosResult::Clear);
    }

    #[test]
    fn blocked_by_intervening_hill() {
        let mut map = MapData::flat(1, 500.0, 101, 100, 10.0);
        for iz in 0..map.height_res {
            for ix in 0..map.height_res {
                let x = ix as f32 * map.height_spacing();
                let dist = (x - 250.0).abs();
                if dist < 40.0 {
                    map.heights[(iz * map.height_res + ix) as usize] = 10.0 + (40.0 - dist) * 0.7;
                }
            }
        }
        let grid = BuildingGrid::build(&map);
        let res = check_los(&map, &grid, [50.0, 12.5, 250.0], [450.0, 12.5, 250.0]);
        assert_eq!(res, LosResult::Blocked);
    }

    #[test]
    fn blocked_by_building() {
        let mut map = MapData::flat(1, 500.0, 51, 100, 10.0);
        map.buildings.push(Building {
            pos: [250.0, 10.0, 250.0],
            size: [30.0, 15.0, 30.0],
            yaw: 0.0,
            kind: BuildingKind::CornerTownhouse,
            wall_color: [0.8, 0.8, 0.75],
            roof_color: [0.5, 0.25, 0.2],
            max_garrison_squads: 2,
        });
        let grid = BuildingGrid::build(&map);
        let res = check_los(&map, &grid, [50.0, 12.5, 250.0], [450.0, 12.5, 250.0]);
        assert_eq!(res, LosResult::Blocked);
        // Elevated line of sight clears the roof.
        let high_res = check_los(&map, &grid, [50.0, 40.0, 250.0], [450.0, 40.0, 250.0]);
        assert_eq!(high_res, LosResult::Clear);
    }

    #[test]
    fn attenuated_and_blocked_by_dense_forest() {
        let mut map = MapData::flat(1, 500.0, 51, 500, 10.0);
        for iz in 0..map.surface_res {
            for ix in 200..220 {
                let idx = (iz * map.surface_res + ix) as usize;
                map.terrain_kind[idx] = TerrainKind::ForestFloor;
                map.forest_density[idx] = 240;
            }
        }
        let grid = BuildingGrid::build(&map);
        // 20m of dense forest -> obscured, not completely blocked.
        let res_thin = check_los(&map, &grid, [100.0, 12.5, 250.0], [350.0, 12.5, 250.0]);
        assert!(matches!(res_thin, LosResult::Obscured(_)));

        // Widen forest to 90m -> fully blocked.
        for iz in 0..map.surface_res {
            for ix in 220..290 {
                let idx = (iz * map.surface_res + ix) as usize;
                map.terrain_kind[idx] = TerrainKind::ForestFloor;
                map.forest_density[idx] = 240;
            }
        }
        let res_thick = check_los(&map, &grid, [100.0, 12.5, 250.0], [350.0, 12.5, 250.0]);
        assert_eq!(res_thick, LosResult::Blocked);
    }

    #[test]
    fn compute_los_field_parallel() {
        let mut map = MapData::flat(1, 500.0, 51, 100, 10.0);
        map.buildings.push(Building {
            pos: [280.0, 10.0, 250.0],
            size: [18.0, 18.0, 40.0],
            yaw: 0.0,
            kind: BuildingKind::IndustrialWarehouse,
            wall_color: [0.6, 0.6, 0.6],
            roof_color: [0.3, 0.3, 0.35],
            max_garrison_squads: 3,
        });
        let field = compute_los_field(&map, [250.0, 250.0], 2.5, 150.0, 64);
        assert_eq!(field.values.len(), 64 * 64);
        // Directly west of origin should be clear (255).
        let west_val = field.values[32 * 64 + 16];
        assert_eq!(west_val, 255);
        // Behind the warehouse to the east should be blocked (low smoothed value < 50).
        let east_val = field.values[32 * 64 + 54];
        assert!(east_val > 0 && east_val < 50, "expected blocked east_val, got {east_val}");
    }
}
