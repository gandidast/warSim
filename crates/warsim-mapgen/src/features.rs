use crate::noise::smoothstep;
use crate::terrain::{RiverProfile, WATER_LEVEL, sample_height_raw};
use glam::Vec2;
use warsim_core::{Bridge, Building, BuildingKind, RoadSegment, SimRng};

/// Subdivides a control polyline with Catmull-Rom interpolation for smooth sweeping roads.
pub fn catmull_rom_chain(ctrl: &[[f32; 2]], samples_per_seg: usize) -> Vec<[f32; 2]> {
    if ctrl.len() < 2 {
        return ctrl.to_vec();
    }
    let mut out = Vec::with_capacity(ctrl.len() * samples_per_seg);
    let n = ctrl.len();
    for i in 0..(n - 1) {
        let p0 = Vec2::from_array(ctrl[i.saturating_sub(1)]);
        let p1 = Vec2::from_array(ctrl[i]);
        let p2 = Vec2::from_array(ctrl[i + 1]);
        let p3 = Vec2::from_array(ctrl[(i + 2).min(n - 1)]);
        for s in 0..samples_per_seg {
            let t = s as f32 / samples_per_seg as f32;
            let t2 = t * t;
            let t3 = t2 * t;
            let pt = 0.5
                * ((2.0 * p1)
                    + (-p0 + p2) * t
                    + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * t2
                    + (-p0 + 3.0 * p1 - 3.0 * p2 + p3) * t3);
            out.push(pt.to_array());
        }
    }
    out.push(*ctrl.last().unwrap());
    out
}

/// Closest distance and interpolated parameter `t` from point `p` to polyline `pts`.
pub fn distance_to_polyline(pts: &[[f32; 2]], p: Vec2) -> (f32, f32) {
    let mut best_d2 = f32::INFINITY;
    let mut best_t = 0.0f32;
    let segs = pts.len().saturating_sub(1);
    for i in 0..segs {
        let a = Vec2::from_array(pts[i]);
        let b = Vec2::from_array(pts[i + 1]);
        let ab = b - a;
        let len2 = ab.length_squared();
        let u = if len2 > 1e-6 {
            ((p - a).dot(ab) / len2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let d2 = p.distance_squared(a + ab * u);
        if d2 < best_d2 {
            best_d2 = d2;
            best_t = (i as f32 + u) / segs as f32;
        }
    }
    (best_d2.sqrt(), best_t)
}

/// Finds crossing points where a road polyline crosses a river profile and constructs flush bridges.
pub fn build_bridges_for_road(
    road: &RoadSegment,
    river: &RiverProfile,
    heights: &[f32],
    height_res: u32,
    size_m: f32,
) -> Vec<Bridge> {
    let mut bridges = Vec::new();
    let mut in_water = false;
    let mut enter_idx = 0usize;

    for (i, &pt) in road.points.iter().enumerate() {
        let (sb, _, _, _) = river.query(pt[0], pt[1]);
        let inside = sb < 14.0;
        if inside && !in_water {
            in_water = true;
            enter_idx = i.saturating_sub(2);
        } else if !inside && in_water {
            in_water = false;
            let exit_idx = (i + 2).min(road.points.len() - 1);
            let raw_start = Vec2::from_array(road.points[enter_idx]);
            let raw_end = Vec2::from_array(road.points[exit_idx]);
            let dir = (raw_end - raw_start).normalize_or(Vec2::X);
            // Extend bridge 10m into both banks so bridge-to-road transition is completely flush.
            let start = (raw_start - dir * 10.0).to_array();
            let end = (raw_end + dir * 10.0).to_array();
            let hs = sample_height_raw(heights, height_res, size_m, start[0], start[1]);
            let he = sample_height_raw(heights, height_res, size_m, end[0], end[1]);
            let deck_y = hs.max(he).clamp(WATER_LEVEL + 3.8, WATER_LEVEL + 8.0);
            let len = Vec2::from_array(start).distance(Vec2::from_array(end));
            if len > 25.0 {
                let piers = (len / 28.0).floor().clamp(1.0, 5.0) as u32;
                bridges.push(Bridge {
                    start,
                    end,
                    deck_y,
                    width: road.width + 2.8,
                    piers,
                });
            }
        }
    }
    bridges
}

/// Grades a road corridor smoothly into the heightmap with seamless river-bank fading (zero cliffs!).
pub fn grade_road_into_heightmap(
    heights: &mut [f32],
    height_res: u32,
    size_m: f32,
    road: &RoadSegment,
    river: Option<&RiverProfile>,
    bridges: &[Bridge],
) {
    if road.points.len() < 2 {
        return;
    }

    let mut target_h: Vec<f32> = road
        .points
        .iter()
        .map(|pt| {
            let h = sample_height_raw(heights, height_res, size_m, pt[0], pt[1]);
            if river.is_some() {
                h.max(WATER_LEVEL + 3.8)
            } else {
                h
            }
        })
        .collect();

    // Multi-pass smoothing eliminates sudden bumps.
    let mut tmp = target_h.clone();
    for _ in 0..6 {
        for i in 1..(target_h.len() - 1) {
            tmp[i] = target_h[i - 1] * 0.25 + target_h[i] * 0.5 + target_h[i + 1] * 0.25;
        }
        target_h.copy_from_slice(&tmp);
    }

    // Smooth 85m approach ramp at bridge abutments so roads meet bridge decks completely flush.
    for b in bridges {
        for (i, pt) in road.points.iter().enumerate() {
            let p = Vec2::from_array(*pt);
            let ds = p.distance(Vec2::from_array(b.start));
            let de = p.distance(Vec2::from_array(b.end));
            let d = ds.min(de);
            if d < 85.0 {
                let w = 1.0 - smoothstep(6.0, 85.0, d);
                target_h[i] = target_h[i] + (b.deck_y - target_h[i]) * w;
            }
        }
    }

    let spacing = size_m / (height_res - 1) as f32;
    let half_flat = road.width * 0.72 + 2.5;
    let outer_blend = half_flat + if road.is_asphalt { 20.0 } else { 11.0 };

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
    let ix0 = ((min_x - outer_blend) / spacing).floor().max(0.0) as u32;
    let ix1 = ((max_x + outer_blend) / spacing)
        .ceil()
        .min((height_res - 1) as f32) as u32;
    let iz0 = ((min_z - outer_blend) / spacing).floor().max(0.0) as u32;
    let iz1 = ((max_z + outer_blend) / spacing)
        .ceil()
        .min((height_res - 1) as f32) as u32;

    for iz in iz0..=iz1 {
        let z = iz as f32 * spacing;
        for ix in ix0..=ix1 {
            let x = ix as f32 * spacing;
            // Smoothly fade grading out toward the river water (never a hard cliff!).
            let bank_fade = river
                .map(|rv| smoothstep(2.0, 22.0, rv.query(x, z).0))
                .unwrap_or(1.0);
            if bank_fade < 1e-4 {
                continue;
            }
            let (dist, t) = distance_to_polyline(&road.points, Vec2::new(x, z));
            if dist >= outer_blend {
                continue;
            }
            let ft = t * (target_h.len() - 1) as f32;
            let k0 = ft.floor() as usize;
            let k1 = (k0 + 1).min(target_h.len() - 1);
            let u = ft - k0 as f32;
            let rh = target_h[k0] + (target_h[k1] - target_h[k0]) * u;
            let w = (1.0 - smoothstep(half_flat, outer_blend, dist)) * bank_fade;
            let idx = (iz * height_res + ix) as usize;
            heights[idx] = heights[idx] + (rh - heights[idx]) * w;
        }
    }
}

/// Checks if a proposed building footprint overlaps roads, river, steep slopes, or existing buildings.
fn can_place_building(
    pos: Vec2,
    radius: f32,
    roads: &[RoadSegment],
    river: Option<&RiverProfile>,
    existing: &[Building],
    heights: &[f32],
    height_res: u32,
    size_m: f32,
    extra_gap: f32,
) -> bool {
    if pos.x < 90.0 || pos.y < 90.0 || pos.x > size_m - 90.0 || pos.y > size_m - 90.0 {
        return false;
    }
    if let Some(rv) = river {
        let (sb, _, _, _) = rv.query(pos.x, pos.y);
        if sb < radius + 36.0 {
            return false;
        }
    }
    let ground_y = sample_height_raw(heights, height_res, size_m, pos.x, pos.y);
    if river.is_some() && ground_y < WATER_LEVEL + 3.0 {
        return false;
    }
    let e = 8.0f32;
    let hx = (sample_height_raw(heights, height_res, size_m, pos.x + e, pos.y)
        - sample_height_raw(heights, height_res, size_m, pos.x - e, pos.y))
        / (2.0 * e);
    let hz = (sample_height_raw(heights, height_res, size_m, pos.x, pos.y + e)
        - sample_height_raw(heights, height_res, size_m, pos.x, pos.y - e))
        / (2.0 * e);
    if (hx * hx + hz * hz).sqrt() > 0.22 {
        return false;
    }

    for r in roads {
        let (d, _) = distance_to_polyline(&r.points, pos);
        if d < r.width * 0.5 + radius + 2.8 {
            return false;
        }
    }
    for b in existing {
        let bp = Vec2::new(b.pos[0], b.pos[2]);
        let br = b.size[0].max(b.size[2]) * 0.48;
        if pos.distance(bp) < br + radius + extra_gap {
            return false;
        }
    }
    true
}

/// Clips a street polyline so every point stays safely clear of the river (`sb >= min_bank_dist`).
fn clip_street_away_from_river(
    pts: Vec<[f32; 2]>,
    river: Option<&RiverProfile>,
    min_bank_dist: f32,
) -> Vec<Vec<[f32; 2]>> {
    let Some(rv) = river else {
        return vec![pts];
    };
    let mut result = Vec::new();
    let mut cur: Vec<[f32; 2]> = Vec::new();
    for pt in pts {
        let (sb, _, _, _) = rv.query(pt[0], pt[1]);
        if sb >= min_bank_dist {
            cur.push(pt);
        } else if !cur.is_empty() {
            if polyline_length(&cur) >= 45.0 {
                result.push(std::mem::take(&mut cur));
            } else {
                cur.clear();
            }
        }
    }
    if cur.len() >= 2 && polyline_length(&cur) >= 45.0 {
        result.push(cur);
    }
    result
}

fn polyline_length(pts: &[[f32; 2]]) -> f32 {
    pts.windows(2)
        .map(|w| Vec2::from_array(w[0]).distance(Vec2::from_array(w[1])))
        .sum()
}

/// Generates an authentic Central European small town:
/// - Central cobblestone Kirchplatz with historic Church
/// - Tight street-aligned rows of AltstadtRowhouse, FachwerkHouse & CornerTownhouse
/// - Modern PlattenbauBlock residential quarter on one outer sector
/// - Detached SuburbanHouse outer ring
/// - IndustrialWarehouse factory zone on the outskirts
/// - Zero streets plunging into the river!
#[allow(clippy::too_many_arguments)]
pub fn generate_town_buildings(
    town_center: [f32; 2],
    town_size: f32,
    town_angle: f32,
    roads: &[RoadSegment],
    river: Option<&RiverProfile>,
    heights: &[f32],
    height_res: u32,
    size_m: f32,
    rng: &mut SimRng,
) -> (Vec<Building>, Vec<RoadSegment>) {
    let mut buildings = Vec::new();
    let mut town_streets = Vec::new();
    let tc = Vec2::from_array(town_center);
    let scale = town_size.clamp(0.4, 1.8);
    let radius = 290.0 * scale;

    let fwd = Vec2::new(town_angle.cos(), town_angle.sin());
    let right = Vec2::new(-fwd.y, fwd.x);

    // Authentic Central European plaster palettes (multiplied against bright neutral PBR stucco/Fachwerk).
    let wall_palettes: &[[f32; 3]] = &[
        [0.92, 0.88, 0.78], // Warm cream
        [0.89, 0.82, 0.69], // Ochre sandstone
        [0.84, 0.83, 0.80], // Light stone gray
        [0.93, 0.84, 0.72], // Soft apricot plaster
        [0.82, 0.86, 0.78], // Muted sage stucco
        [0.95, 0.93, 0.89], // Whitewashed stucco
        [0.87, 0.79, 0.72], // Warm rose-taupe
    ];
    let roof_palettes: &[[f32; 3]] = &[
        [0.62, 0.24, 0.16], // Classic terracotta red
        [0.52, 0.20, 0.14], // Deep clay tile
        [0.68, 0.30, 0.18], // Warm Bavarian tile
        [0.26, 0.28, 0.32], // Dark slate
        [0.34, 0.29, 0.26], // Weathered brown-slate
    ];

    // Add internal town streets, CLIPPED safely away from the river bank (>= 58 m).
    let street_offsets: [f32; 4] = [-145.0, -56.0, 56.0, 145.0];
    let half_len = (radius * 0.92 * scale.min(1.25)).max(130.0);
    for &off in &street_offsets {
        if off.abs() > radius * 0.85 {
            continue;
        }
        let line_a = catmull_rom_chain(
            &[
                (tc + right * off - fwd * half_len).to_array(),
                (tc + right * off + fwd * half_len).to_array(),
            ],
            24,
        );
        for seg in clip_street_away_from_river(line_a, river, 58.0) {
            town_streets.push(RoadSegment {
                points: seg,
                width: 8.2,
                is_asphalt: true,
            });
        }
        let line_b = catmull_rom_chain(
            &[
                (tc + fwd * off - right * half_len).to_array(),
                (tc + fwd * off + right * half_len).to_array(),
            ],
            24,
        );
        for seg in clip_street_away_from_river(line_b, river, 58.0) {
            town_streets.push(RoadSegment {
                points: seg,
                width: 8.0,
                is_asphalt: true,
            });
        }
    }

    let mut all_roads: Vec<RoadSegment> = roads.to_vec();
    all_roads.extend(town_streets.iter().cloned());

    // 1. Place the historic landmark Church at the heart of the Kirchplatz.
    let church_pos = tc + right * 20.0 - fwd * 18.0;
    if can_place_building(
        church_pos,
        15.0,
        roads,
        river,
        &buildings,
        heights,
        height_res,
        size_m,
        5.0,
    ) {
        let cy = sample_height_raw(heights, height_res, size_m, church_pos.x, church_pos.y);
        buildings.push(Building {
            pos: [church_pos.x, cy, church_pos.y],
            size: [18.0, 38.0, 30.0],
            yaw: town_angle,
            kind: BuildingKind::Church,
            wall_color: [0.88, 0.84, 0.76],
            roof_color: [0.24, 0.27, 0.30],
            max_garrison_squads: 3,
        });
    }

    // 2. Dense street-aligned Altstadt rows along inner streets (tight frontage spacing = real town!).
    for street in &town_streets {
        let mut accum = 12.0f32;
        for seg in street.points.windows(2) {
            let a = Vec2::from_array(seg[0]);
            let b = Vec2::from_array(seg[1]);
            let seg_dir = (b - a).normalize_or(Vec2::X);
            let seg_nrm = Vec2::new(-seg_dir.y, seg_dir.x);
            let seg_len = a.distance(b);
            let street_yaw = seg_dir.x.atan2(seg_dir.y);

            let mut s = accum;
            while s < seg_len {
                let pt = a + seg_dir * s;
                let dist_tc = pt.distance(tc);
                let is_core = dist_tc < radius * 0.56;
                for side in [-1.0f32, 1.0f32] {
                    if !rng.chance(if is_core { 0.84 } else { 0.52 }) {
                        continue;
                    }
                    let (kind, w, h, d, gap, garrison) = if is_core {
                        let roll = rng.next_f32();
                        if roll < 0.42 {
                            (
                                BuildingKind::AltstadtRowhouse,
                                rng.range_f32(11.0, 14.0),
                                rng.range_f32(10.0, 14.0),
                                rng.range_f32(10.5, 13.5),
                                rng.range_f32(1.4, 3.2),
                                2,
                            )
                        } else if roll < 0.76 {
                            (
                                BuildingKind::FachwerkHouse,
                                rng.range_f32(10.0, 13.5),
                                rng.range_f32(9.5, 12.8),
                                rng.range_f32(10.5, 13.0),
                                rng.range_f32(1.5, 3.4),
                                2,
                            )
                        } else {
                            (
                                BuildingKind::CornerTownhouse,
                                rng.range_f32(13.0, 16.5),
                                rng.range_f32(13.0, 16.5),
                                rng.range_f32(14.0, 18.0),
                                rng.range_f32(2.0, 3.8),
                                3,
                            )
                        }
                    } else {
                        (
                            BuildingKind::SuburbanHouse,
                            rng.range_f32(10.0, 13.5),
                            rng.range_f32(7.0, 9.2),
                            rng.range_f32(12.0, 15.5),
                            rng.range_f32(5.5, 9.0),
                            1,
                        )
                    };

                    // Place building facing strictly parallel to the street edge!
                    let setback = street.width * 0.5 + w * 0.5 + rng.range_f32(3.2, 5.2);
                    let pos = pt + seg_nrm * (side * setback);
                    let fp_r = w.max(d) * 0.48;
                    if can_place_building(
                        pos,
                        fp_r,
                        &all_roads,
                        river,
                        &buildings,
                        heights,
                        height_res,
                        size_m,
                        gap,
                    ) {
                        let by = sample_height_raw(heights, height_res, size_m, pos.x, pos.y);
                        let wall_color = if kind == BuildingKind::FachwerkHouse {
                            [0.95, 0.93, 0.88]
                        } else {
                            wall_palettes[rng.range_usize(wall_palettes.len())]
                        };
                        let roof_color = roof_palettes[rng.range_usize(roof_palettes.len())];
                        buildings.push(Building {
                            pos: [pos.x, by, pos.y],
                            size: [w, h, d],
                            yaw: street_yaw + if side > 0.0 { 0.0 } else { std::f32::consts::PI },
                            kind,
                            wall_color,
                            roof_color,
                            max_garrison_squads: garrison,
                        });
                    }
                }
                s += if is_core {
                    rng.range_f32(13.5, 17.5)
                } else {
                    rng.range_f32(22.0, 29.0)
                };
            }
            accum = (s - seg_len).max(0.0);
        }
    }

    // 3. Modern Plattenbau apartment quarter on the north-west or north-east outer edge.
    let plat_side = if rng.chance(0.5) { 1.0 } else { -1.0 };
    let plat_base = tc + right * (plat_side * (radius * 0.78)) - fwd * (radius * 0.25);
    let plat_colors: &[[f32; 3]] = &[
        [0.82, 0.83, 0.84],
        [0.86, 0.84, 0.78],
        [0.78, 0.82, 0.80],
    ];
    for i in 0..5 {
        let row = (i / 2) as f32;
        let col = (i % 2) as f32;
        let pos = plat_base + fwd * (row * 34.0 - 34.0) + right * (col * 56.0 - 28.0);
        if can_place_building(
            pos,
            24.0,
            &all_roads,
            river,
            &buildings,
            heights,
            height_res,
            size_m,
            8.0,
        ) {
            let by = sample_height_raw(heights, height_res, size_m, pos.x, pos.y);
            buildings.push(Building {
                pos: [pos.x, by, pos.y],
                size: [14.0, rng.range_f32(14.5, 17.5), rng.range_f32(36.0, 44.0)],
                yaw: town_angle + if i % 2 == 0 { 0.0 } else { 0.14 },
                kind: BuildingKind::PlattenbauBlock,
                wall_color: plat_colors[i % plat_colors.len()],
                roof_color: [0.30, 0.31, 0.33],
                max_garrison_squads: 3,
            });
        }
    }

    // 4. Industrial / Factory complex on the eastern outskirts (future capture objective).
    let ind_center = tc + fwd * (radius * 0.96 + 75.0) + right * rng.range_f32(-60.0, 60.0);
    for i in 0..6 {
        let off_f = (i % 3) as f32 * 44.0 - 44.0;
        let off_r = (i / 3) as f32 * 38.0 - 19.0;
        let pos = ind_center + fwd * off_f + right * off_r;
        if can_place_building(
            pos,
            22.0,
            &all_roads,
            river,
            &buildings,
            heights,
            height_res,
            size_m,
            6.0,
        ) {
            let by = sample_height_raw(heights, height_res, size_m, pos.x, pos.y);
            buildings.push(Building {
                pos: [pos.x, by, pos.y],
                size: [
                    rng.range_f32(22.0, 32.0),
                    rng.range_f32(10.0, 13.5),
                    rng.range_f32(34.0, 48.0),
                ],
                yaw: town_angle + rng.range_f32(-0.04, 0.04),
                kind: BuildingKind::IndustrialWarehouse,
                wall_color: [0.76, 0.78, 0.80],
                roof_color: [0.28, 0.31, 0.34],
                max_garrison_squads: 3,
            });
        }
    }

    // 5. Rural Farmhouse + Barn complexes scattered out in the countryside near farmland & roads.
    for _ in 0..40 {
        if buildings.iter().filter(|b| b.kind == BuildingKind::FarmhouseBarn).count() >= 4 {
            break;
        }
        let fx = rng.range_f32(size_m * 0.14, size_m * 0.86);
        let fz = rng.range_f32(size_m * 0.14, size_m * 0.86);
        let pos = Vec2::new(fx, fz);
        if pos.distance(tc) < radius * 1.45 {
            continue;
        }
        if can_place_building(
            pos,
            18.0,
            &all_roads,
            river,
            &buildings,
            heights,
            height_res,
            size_m,
            14.0,
        ) {
            let by = sample_height_raw(heights, height_res, size_m, pos.x, pos.y);
            buildings.push(Building {
                pos: [pos.x, by, pos.y],
                size: [18.0, 8.8, 26.0],
                yaw: rng.range_f32(0.0, std::f32::consts::TAU),
                kind: BuildingKind::FarmhouseBarn,
                wall_color: wall_palettes[rng.range_usize(wall_palettes.len())],
                roof_color: roof_palettes[rng.range_usize(3)], // Warm terracotta tiles
                max_garrison_squads: 2,
            });
        }
    }

    (buildings, town_streets)
}

/// Finds the highest scenic hill away from the town and places a weathered stone hilltop ruin.
pub fn find_and_place_hilltop_ruin(
    heights: &[f32],
    height_res: u32,
    size_m: f32,
    town_center: [f32; 2],
    river: Option<&RiverProfile>,
    rng: &mut SimRng,
) -> Option<Building> {
    let spacing = size_m / (height_res - 1) as f32;
    let tc = Vec2::from_array(town_center);
    let mut best_h = f32::NEG_INFINITY;
    let mut best_pos = [size_m * 0.25, size_m * 0.25];

    let margin = (height_res / 10).max(8);
    for iz in margin..(height_res - margin) {
        let z = iz as f32 * spacing;
        for ix in margin..(height_res - margin) {
            let x = ix as f32 * spacing;
            if Vec2::new(x, z).distance(tc) < 650.0 {
                continue;
            }
            if let Some(rv) = river {
                let (sb, _, _, _) = rv.query(x, z);
                if sb < 160.0 {
                    continue;
                }
            }
            let h = heights[(iz * height_res + ix) as usize];
            if h > best_h {
                best_h = h;
                best_pos = [x, z];
            }
        }
    }

    if best_h > WATER_LEVEL + 28.0 {
        Some(Building {
            pos: [best_pos[0], best_h, best_pos[1]],
            size: [18.0, 20.0, 18.0],
            yaw: rng.range_f32(0.0, std::f32::consts::TAU),
            kind: BuildingKind::HilltopRuin,
            wall_color: [0.64, 0.62, 0.56],
            roof_color: [0.46, 0.44, 0.40],
            max_garrison_squads: 2,
        })
    } else {
        None
    }
}
