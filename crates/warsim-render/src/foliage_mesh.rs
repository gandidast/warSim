use crate::mesh::{InstVertex, MeshData};
use glam::Vec3;
use std::f32::consts::{PI, TAU};

const MAT_OAK_LEAF: f32 = 0.0;
const MAT_BEECH_BIRCH_LEAF: f32 = 1.0;
const MAT_PINE_BOUGH: f32 = 2.0;
const MAT_SHRUB: f32 = 3.0;
const MAT_GRASS: f32 = 4.0;
const MAT_REED: f32 = 5.0;
const MAT_DARK_BARK: f32 = 6.0;
const MAT_BIRCH_BARK: f32 = 7.0;

const ROLE_BARK: f32 = 0.0;
const ROLE_FOLIAGE: f32 = 1.0;

/// Golden angle in radians for natural spiral phyllotaxis / pine whorls.
const GOLDEN_ANGLE: f32 = 2.399_963_2;

struct Rng(u32);

impl Rng {
    fn new(seed: u32) -> Self {
        Self(seed)
    }

    fn next_u32(&mut self) -> u32 {
        self.0 = self.0.wrapping_add(0x9E37_79B9);
        let mut z = self.0;
        z = (z ^ (z >> 16)).wrapping_mul(0x85EB_CA6B);
        z = (z ^ (z >> 13)).wrapping_mul(0xC2B2_AE35);
        z ^ (z >> 16)
    }

    fn next_f32(&mut self) -> f32 {
        (self.next_u32() >> 8) as f32 / ((1u32 << 24) as f32)
    }

    fn range(&mut self, min: f32, max: f32) -> f32 {
        min + (max - min) * self.next_f32()
    }

    fn coin(&mut self) -> bool {
        (self.next_u32() & 1) != 0
    }
}

/// Orthonormal frame for a foliage card aimed along horizontal `azimuth` and elevated by `pitch`.
/// `bend_dir` is guaranteed orthogonal to both `axis_v` and `flat_u`, with `bend_dir.y >= 0.0`.
fn oriented_frame(azimuth: f32, pitch: f32, roll: f32) -> (Vec3, Vec3, Vec3) {
    let horiz = Vec3::new(azimuth.cos(), 0.0, azimuth.sin());
    let axis_v = (horiz * pitch.cos() + Vec3::Y * pitch.sin()).normalize();
    let flat_u = Vec3::new(-azimuth.sin(), 0.0, azimuth.cos());
    let flat_n = flat_u.cross(axis_v).normalize_or(Vec3::Y);
    let axis_u = (flat_u * roll.cos() + flat_n * roll.sin()).normalize_or(flat_u);
    (axis_v, axis_u, flat_n)
}

/// Smooth outward radial crown normal with slight upward bias, paired with baked underside AO (`0.42..=1.04`).
fn crown_normal_and_ao(pos: Vec3, center: Vec3, radii: Vec3, up_bias: f32) -> ([f32; 3], f32) {
    let rel = pos - center;
    let scaled = Vec3::new(
        rel.x / radii.x.max(0.01),
        rel.y / radii.y.max(0.01),
        rel.z / radii.z.max(0.01),
    );
    let radial = scaled.normalize_or(Vec3::Y);
    let normal = (radial + Vec3::new(0.0, up_bias, 0.0))
        .normalize_or(Vec3::Y)
        .to_array();

    let shell = (scaled.length() / 1.05).clamp(0.0, 1.0);
    let height_t = ((pos.y - (center.y - radii.y)) / (2.0 * radii.y.max(0.01))).clamp(0.0, 1.0);
    let exposure = (height_t * 0.58 + shell * 0.42).clamp(0.0, 1.0);
    let ao = (0.42 + (1.04 - 0.42) * exposure.powf(0.85)).clamp(0.42, 1.04);
    (normal, ao)
}

/// Upward-biased normal blended with outward horizontal direction so grass/reeds match terrain shading.
fn ground_foliage_normal_and_ao(
    pos: Vec3,
    out_strength: f32,
    v: f32,
    ao_base: f32,
    ao_tip: f32,
) -> ([f32; 3], f32) {
    let horiz = Vec3::new(pos.x, 0.0, pos.z).normalize_or(Vec3::X);
    let normal = Vec3::new(horiz.x * out_strength, 1.0, horiz.z * out_strength)
        .normalize_or(Vec3::Y)
        .to_array();
    let ao = ao_base + (ao_tip - ao_base) * v.clamp(0.0, 1.0).powf(0.75);
    (normal, ao)
}

#[derive(Clone, Copy)]
struct CardSpec {
    origin: Vec3,
    axis_v: Vec3,
    axis_u: Vec3,
    bend_dir: Vec3,
    width: f32,
    length: f32,
    mid_offset: f32,
    tip_offset: f32,
    wind_base: f32,
    wind_tip: f32,
    mat_id: f32,
    u_flip: bool,
}

/// Emits a 2-segment curved/bent foliage card (`v=0` attach -> `v=0.5` mid -> `v=1` tip).
fn push_curved_card<F>(mesh: &mut MeshData, spec: CardSpec, mut shade_fn: F)
where
    F: FnMut(Vec3, f32) -> ([f32; 3], f32),
{
    let hw = spec.width * 0.5;
    let c0 = spec.origin;
    let c1 = spec.origin + spec.axis_v * (spec.length * 0.5) + spec.bend_dir * spec.mid_offset;
    let c2 = spec.origin + spec.axis_v * spec.length + spec.bend_dir * spec.tip_offset;

    let (u0, u1) = if spec.u_flip { (1.0, 0.0) } else { (0.0, 1.0) };
    let wind_mid = spec.wind_base + (spec.wind_tip - spec.wind_base) * 0.45;

    let make_vert = |p: Vec3, u: f32, v: f32, wind: f32, shade: &mut F| {
        let (normal, ao) = shade(p, v);
        InstVertex {
            pos: p.to_array(),
            normal,
            color: [ao, ao, ao],
            uv: [u, v],
            wind_and_role: [wind, ROLE_FOLIAGE],
            mat_id: spec.mat_id,
        }
    };

    let v0l = make_vert(c0 - spec.axis_u * hw, u0, 0.0, spec.wind_base, &mut shade_fn);
    let v0r = make_vert(c0 + spec.axis_u * hw, u1, 0.0, spec.wind_base, &mut shade_fn);
    let v1l = make_vert(c1 - spec.axis_u * hw, u0, 0.5, wind_mid, &mut shade_fn);
    let v1r = make_vert(c1 + spec.axis_u * hw, u1, 0.5, wind_mid, &mut shade_fn);
    let v2l = make_vert(c2 - spec.axis_u * hw, u0, 1.0, spec.wind_tip, &mut shade_fn);
    let v2r = make_vert(c2 + spec.axis_u * hw, u1, 1.0, spec.wind_tip, &mut shade_fn);

    mesh.push_quad_custom([v0l, v0r, v1r, v1l]);
    mesh.push_quad_custom([v1l, v1r, v2r, v2l]);
}

#[allow(clippy::too_many_arguments)]
fn push_trunk_polyline(
    mesh: &mut MeshData,
    nodes: &[(Vec3, f32, f32, [f32; 3])],
    segments: u32,
    mat_id: f32,
    bark_tile_m: f32,
) {
    for i in 0..nodes.len().saturating_sub(1) {
        let (p0, r0, w0, c0) = nodes[i];
        let (p1, r1, w1, c1) = nodes[i + 1];
        let dir = (p1 - p0).normalize_or(Vec3::Y);
        // Slightly overlap consecutive segments so curved joints show zero cracks.
        let start = if i == 0 { p0 } else { p0 - dir * 0.10 };
        let r_start = if i == 0 { r0 } else { r0 * 1.03 };
        let len = (p1 - start).length();
        let uv_v = (len / bark_tile_m).max(0.5);
        let col = [
            (c0[0] + c1[0]) * 0.5,
            (c0[1] + c1[1]) * 0.5,
            (c0[2] + c1[2]) * 0.5,
        ];
        mesh.push_branch(start, p1, r_start, r1, segments, col, w0, w1, mat_id, uv_v);
    }
    let _ = ROLE_BARK;
}

/// Samples position and radius along a vertical-ish trunk polyline at height `y`.
fn sample_trunk_at_y(nodes: &[(Vec3, f32, f32, [f32; 3])], y: f32) -> (Vec3, f32) {
    for pair in nodes.windows(2) {
        let (p0, r0, _, _) = pair[0];
        let (p1, r1, _, _) = pair[1];
        if y <= p1.y || (p1.y - p0.y).abs() < 1e-4 {
            let t = ((y - p0.y) / (p1.y - p0.y).max(1e-4)).clamp(0.0, 1.0);
            return (p0.lerp(p1, t), r0 + (r1 - r0) * t);
        }
    }
    let last = nodes[nodes.len() - 1];
    (last.0, last.1)
}

/// 1. Broad, asymmetric European oak: gnarled trunk (`mat 6.0`) splitting into 4 angled main limbs
///    plus 24 overlapping arched leaf-cluster cards (`mat 0.0`), ~13 m tall, ~10.5 m wide.
pub fn build_realistic_oak_mesh() -> MeshData {
    let mut mesh = MeshData::new();
    let mut rng = Rng::new(0x0A1C_7E51);

    let trunk_nodes = [
        (Vec3::new(0.00, -1.50, 0.00), 0.72, 0.00, [0.56, 0.54, 0.52]),
        (Vec3::new(0.04, 0.55, -0.02), 0.50, 0.00, [0.76, 0.74, 0.71]),
        (Vec3::new(-0.14, 2.45, 0.11), 0.42, 0.02, [0.90, 0.87, 0.84]),
        (Vec3::new(0.11, 4.20, -0.08), 0.36, 0.05, [0.84, 0.81, 0.78]),
        (Vec3::new(0.02, 5.20, 0.04), 0.31, 0.08, [0.74, 0.71, 0.68]),
    ];
    push_trunk_polyline(&mut mesh, &trunk_nodes, 8, MAT_DARK_BARK, 2.5);

    // Subtle root buttresses anchored well below terrain for slopes.
    for i in 0..3 {
        let a = (i as f32 / 3.0) * TAU + 0.42;
        let base = Vec3::new(a.cos() * 0.62, -1.50, a.sin() * 0.62);
        let top = Vec3::new(a.cos() * 0.24, 0.75, a.sin() * 0.24);
        mesh.push_branch(
            base,
            top,
            0.30,
            0.16,
            6,
            [0.60, 0.58, 0.55],
            0.0,
            0.0,
            MAT_DARK_BARK,
            1.1,
        );
    }

    // 4 angled main limbs with crooked secondary extensions reaching into the crown volume.
    let fork_base = Vec3::new(0.02, 4.85, 0.04);
    let limbs: [(f32, f32, f32, f32, f32); 4] = [
        (0.32, 2.15, 6.95, 3.55, 8.20),  // Broad east-southeast lower limb
        (1.88, 1.85, 7.65, 2.95, 9.70),  // Tall north-west limb
        (3.58, 2.25, 7.10, 3.60, 8.55),  // Wide south-west limb
        (5.12, 1.55, 7.90, 2.45, 10.25), // High north-east crown limb
    ];
    for (idx, (az, r1, y1, r2, y2)) in limbs.iter().enumerate() {
        let mid = Vec3::new(az.cos() * *r1, *y1, az.sin() * *r1);
        let tip = Vec3::new((az + 0.14).cos() * *r2, *y2, (az + 0.14).sin() * *r2);
        let start = fork_base + Vec3::new(az.cos() * 0.12, (idx as f32) * 0.08, az.sin() * 0.12);
        let side_az = az - 0.52;
        let sub_tip = Vec3::new(
            side_az.cos() * (*r1 * 0.85),
            *y1 + 1.55,
            side_az.sin() * (*r1 * 0.85),
        );
        mesh.push_branch(
            start,
            mid,
            0.25,
            0.15,
            6,
            [0.74, 0.71, 0.68],
            0.08,
            0.14,
            MAT_DARK_BARK,
            1.6,
        );
        mesh.push_branch(
            mid - (mid - start).normalize_or(Vec3::Y) * 0.08,
            tip,
            0.155,
            0.075,
            5,
            [0.64, 0.61, 0.58],
            0.14,
            0.22,
            MAT_DARK_BARK,
            1.2,
        );
        mesh.push_branch(
            mid,
            sub_tip,
            0.11,
            0.055,
            5,
            [0.62, 0.59, 0.56],
            0.14,
            0.21,
            MAT_DARK_BARK,
            1.0,
        );
    }

    let crown_center = Vec3::new(0.0, 8.25, 0.0);
    let crown_radii = Vec3::new(5.25, 4.40, 5.25);
    let up_bias = 0.32;

    // 8 lower broad skirt cards (~10.5 m total crown diameter).
    for i in 0..8 {
        let az = (i as f32 / 8.0) * TAU + rng.range(-0.18, 0.18);
        let r_orig = rng.range(1.05, 1.48);
        let y_orig = rng.range(5.65, 6.85);
        let origin = Vec3::new(az.cos() * r_orig, y_orig, az.sin() * r_orig);
        let pitch = rng.range(0.20, 0.44);
        let roll = if i % 2 == 0 { 1.0 } else { -1.0 } * rng.range(0.20, 0.48);
        let (axis_v, axis_u, bend_dir) = oriented_frame(az + rng.range(-0.15, 0.15), pitch, roll);
        push_curved_card(
            &mut mesh,
            CardSpec {
                origin,
                axis_v,
                axis_u,
                bend_dir,
                width: rng.range(3.9, 4.6),
                length: rng.range(3.75, 4.25),
                mid_offset: rng.range(0.45, 0.65),
                tip_offset: rng.range(-0.55, -0.28),
                wind_base: rng.range(0.25, 0.32),
                wind_tip: rng.range(0.66, 0.84),
                mat_id: MAT_OAK_LEAF,
                u_flip: rng.coin(),
            },
            |p, _| crown_normal_and_ao(p, crown_center, crown_radii, up_bias),
        );
    }

    // 8 mid-crown layered billowing cards.
    for i in 0..8 {
        let az = (i as f32 / 8.0) * TAU + PI / 8.0 + rng.range(-0.20, 0.20);
        let r_orig = rng.range(0.65, 1.18);
        let y_orig = rng.range(7.05, 8.65);
        let origin = Vec3::new(az.cos() * r_orig, y_orig, az.sin() * r_orig);
        let pitch = rng.range(0.42, 0.78);
        let roll = if i % 2 == 0 { -1.0 } else { 1.0 } * rng.range(0.26, 0.62);
        let (axis_v, axis_u, bend_dir) = oriented_frame(az + rng.range(-0.18, 0.18), pitch, roll);
        push_curved_card(
            &mut mesh,
            CardSpec {
                origin,
                axis_v,
                axis_u,
                bend_dir,
                width: rng.range(3.85, 4.55),
                length: rng.range(3.65, 4.20),
                mid_offset: rng.range(0.38, 0.56),
                tip_offset: rng.range(-0.32, -0.10),
                wind_base: rng.range(0.28, 0.36),
                wind_tip: rng.range(0.72, 0.88),
                mat_id: MAT_OAK_LEAF,
                u_flip: rng.coin(),
            },
            |p, _| crown_normal_and_ao(p, crown_center, crown_radii, up_bias),
        );
    }

    // 5 upper shoulder dome cards.
    for i in 0..5 {
        let az = (i as f32 / 5.0) * TAU + 0.35 + rng.range(-0.22, 0.22);
        let r_orig = rng.range(0.32, 0.76);
        let y_orig = rng.range(8.65, 9.85);
        let origin = Vec3::new(az.cos() * r_orig, y_orig, az.sin() * r_orig);
        let pitch = rng.range(0.78, 1.12);
        let roll = rng.range(-0.45, 0.45);
        let (axis_v, axis_u, bend_dir) = oriented_frame(az, pitch, roll);
        push_curved_card(
            &mut mesh,
            CardSpec {
                origin,
                axis_v,
                axis_u,
                bend_dir,
                width: rng.range(3.4, 4.15),
                length: rng.range(3.25, 3.80),
                mid_offset: rng.range(0.30, 0.48),
                tip_offset: rng.range(-0.18, 0.02),
                wind_base: rng.range(0.32, 0.40),
                wind_tip: rng.range(0.78, 0.92),
                mat_id: MAT_OAK_LEAF,
                u_flip: rng.coin(),
            },
            |p, _| crown_normal_and_ao(p, crown_center, crown_radii, up_bias),
        );
    }

    // 3 steep crown-core cards filling the interior and crowning the irregular ~13 m peak.
    for i in 0..3 {
        let az = (i as f32 / 3.0) * PI + rng.range(-0.18, 0.18);
        let r_orig = rng.range(0.08, 0.36);
        let y_orig = rng.range(7.90, 8.90);
        let origin = Vec3::new(az.cos() * r_orig, y_orig, az.sin() * r_orig);
        let pitch = rng.range(1.18, 1.42);
        let (axis_v, axis_u, bend_dir) = oriented_frame(az, pitch, rng.range(-0.22, 0.22));
        push_curved_card(
            &mut mesh,
            CardSpec {
                origin,
                axis_v,
                axis_u,
                bend_dir,
                width: rng.range(3.85, 4.45),
                length: rng.range(4.05, 4.50),
                mid_offset: rng.range(0.22, 0.36),
                tip_offset: rng.range(-0.10, 0.08),
                wind_base: rng.range(0.30, 0.38),
                wind_tip: rng.range(0.80, 0.94),
                mat_id: MAT_OAK_LEAF,
                u_flip: rng.coin(),
            },
            |p, _| crown_normal_and_ao(p, crown_center, crown_radii, up_bias),
        );
    }

    mesh
}

/// 2. Tall graceful European beech: straight smooth trunk (`mat 6.0`) with steep forked limbs
///    plus 22 layered oval crown cards (`mat 1.0`), ~15 m tall.
pub fn build_realistic_beech_mesh() -> MeshData {
    let mut mesh = MeshData::new();
    let mut rng = Rng::new(0xBEE5_2047);

    let trunk_nodes = [
        (Vec3::new(0.00, -1.50, 0.00), 0.56, 0.00, [0.62, 0.60, 0.58]),
        (Vec3::new(0.02, 1.20, 0.02), 0.40, 0.00, [0.84, 0.82, 0.80]),
        (Vec3::new(-0.08, 3.85, 0.07), 0.34, 0.02, [0.94, 0.92, 0.89]),
        (Vec3::new(0.04, 6.75, -0.04), 0.27, 0.06, [0.88, 0.86, 0.83]),
    ];
    push_trunk_polyline(&mut mesh, &trunk_nodes, 8, MAT_DARK_BARK, 2.4);

    // 3 steep ascending upper forked limbs forming the classic tall beech goblet skeleton.
    let fork_origin = Vec3::new(0.03, 6.40, -0.03);
    let forks: [(f32, f32, f32, f32, f32); 3] = [
        (0.55, 1.25, 9.10, 1.95, 11.45),
        (2.68, 1.38, 8.85, 2.15, 10.95),
        (4.78, 0.72, 9.55, 0.82, 12.10), // Central steeper leader
    ];
    for (az, r1, y1, r2, y2) in forks {
        let mid = Vec3::new(az.cos() * r1, y1, az.sin() * r1);
        let tip = Vec3::new((az - 0.16).cos() * r2, y2, (az - 0.16).sin() * r2);
        let twig_az = az + 0.62;
        let twig = Vec3::new(
            twig_az.cos() * (r1 + 0.95),
            y1 + 1.35,
            twig_az.sin() * (r1 + 0.95),
        );
        mesh.push_branch(
            fork_origin,
            mid,
            0.20,
            0.125,
            6,
            [0.80, 0.78, 0.75],
            0.06,
            0.13,
            MAT_DARK_BARK,
            1.6,
        );
        mesh.push_branch(
            mid - (mid - fork_origin).normalize_or(Vec3::Y) * 0.08,
            tip,
            0.13,
            0.055,
            5,
            [0.70, 0.68, 0.65],
            0.13,
            0.21,
            MAT_DARK_BARK,
            1.3,
        );
        mesh.push_branch(
            mid,
            twig,
            0.095,
            0.045,
            5,
            [0.68, 0.66, 0.63],
            0.13,
            0.20,
            MAT_DARK_BARK,
            1.0,
        );
    }

    let crown_center = Vec3::new(0.0, 9.65, 0.0);
    let crown_radii = Vec3::new(4.15, 5.25, 4.15);
    let up_bias = 0.30;

    // 6 lower ascending oval skirt cards.
    for i in 0..6 {
        let az = (i as f32 / 6.0) * TAU + rng.range(-0.18, 0.18);
        let r_orig = rng.range(0.68, 1.05);
        let y_orig = rng.range(6.25, 7.55);
        let origin = Vec3::new(az.cos() * r_orig, y_orig, az.sin() * r_orig);
        let pitch = rng.range(0.32, 0.56);
        let roll = if i % 2 == 0 { 1.0 } else { -1.0 } * rng.range(0.22, 0.46);
        let (axis_v, axis_u, bend_dir) = oriented_frame(az + rng.range(-0.14, 0.14), pitch, roll);
        push_curved_card(
            &mut mesh,
            CardSpec {
                origin,
                axis_v,
                axis_u,
                bend_dir,
                width: rng.range(3.25, 3.85),
                length: rng.range(3.40, 3.85),
                mid_offset: rng.range(0.32, 0.46),
                tip_offset: rng.range(-0.36, -0.18),
                wind_base: rng.range(0.25, 0.32),
                wind_tip: rng.range(0.68, 0.84),
                mat_id: MAT_BEECH_BIRCH_LEAF,
                u_flip: rng.coin(),
            },
            |p, _| crown_normal_and_ao(p, crown_center, crown_radii, up_bias),
        );
    }

    // 7 mid-crown layered oval cards.
    for i in 0..7 {
        let az = (i as f32 / 7.0) * TAU + 0.42 + rng.range(-0.18, 0.18);
        let r_orig = rng.range(0.45, 0.88);
        let y_orig = rng.range(7.90, 9.65);
        let origin = Vec3::new(az.cos() * r_orig, y_orig, az.sin() * r_orig);
        let pitch = rng.range(0.52, 0.84);
        let roll = if i % 2 == 0 { -1.0 } else { 1.0 } * rng.range(0.25, 0.56);
        let (axis_v, axis_u, bend_dir) = oriented_frame(az + rng.range(-0.16, 0.16), pitch, roll);
        push_curved_card(
            &mut mesh,
            CardSpec {
                origin,
                axis_v,
                axis_u,
                bend_dir,
                width: rng.range(3.40, 4.10),
                length: rng.range(3.40, 3.90),
                mid_offset: rng.range(0.32, 0.46),
                tip_offset: rng.range(-0.22, -0.05),
                wind_base: rng.range(0.28, 0.36),
                wind_tip: rng.range(0.72, 0.88),
                mat_id: MAT_BEECH_BIRCH_LEAF,
                u_flip: rng.coin(),
            },
            |p, _| crown_normal_and_ao(p, crown_center, crown_radii, up_bias),
        );
    }

    // 5 upper tapering oval shoulder cards.
    for i in 0..5 {
        let az = (i as f32 / 5.0) * TAU + 0.15 + rng.range(-0.20, 0.20);
        let r_orig = rng.range(0.24, 0.58);
        let y_orig = rng.range(9.80, 11.40);
        let origin = Vec3::new(az.cos() * r_orig, y_orig, az.sin() * r_orig);
        let pitch = rng.range(0.84, 1.12);
        let roll = rng.range(-0.40, 0.40);
        let (axis_v, axis_u, bend_dir) = oriented_frame(az, pitch, roll);
        push_curved_card(
            &mut mesh,
            CardSpec {
                origin,
                axis_v,
                axis_u,
                bend_dir,
                width: rng.range(3.00, 3.60),
                length: rng.range(3.05, 3.55),
                mid_offset: rng.range(0.26, 0.40),
                tip_offset: rng.range(-0.12, 0.04),
                wind_base: rng.range(0.32, 0.40),
                wind_tip: rng.range(0.78, 0.92),
                mat_id: MAT_BEECH_BIRCH_LEAF,
                u_flip: rng.coin(),
            },
            |p, _| crown_normal_and_ao(p, crown_center, crown_radii, up_bias),
        );
    }

    // 4 crossed steep core / crown-apex cards topping smoothly around ~15 m.
    for i in 0..4 {
        let az = (i as f32 / 4.0) * PI + rng.range(-0.15, 0.15);
        let r_orig = rng.range(0.08, 0.30);
        let y_orig = if i < 2 {
            rng.range(9.20, 10.10)
        } else {
            rng.range(11.15, 11.65)
        };
        let origin = Vec3::new(az.cos() * r_orig, y_orig, az.sin() * r_orig);
        let pitch = rng.range(1.20, 1.44);
        let (axis_v, axis_u, bend_dir) = oriented_frame(az, pitch, rng.range(-0.20, 0.20));
        push_curved_card(
            &mut mesh,
            CardSpec {
                origin,
                axis_v,
                axis_u,
                bend_dir,
                width: if i < 2 {
                    rng.range(3.35, 3.85)
                } else {
                    rng.range(2.65, 3.15)
                },
                length: rng.range(3.35, 3.65),
                mid_offset: rng.range(0.18, 0.30),
                tip_offset: rng.range(-0.08, 0.06),
                wind_base: rng.range(0.34, 0.42),
                wind_tip: rng.range(0.82, 0.95),
                mat_id: MAT_BEECH_BIRCH_LEAF,
                u_flip: rng.coin(),
            },
            |p, _| crown_normal_and_ao(p, crown_center, crown_radii, up_bias),
        );
    }

    mesh
}

/// 3. Slender silver birch: slightly curving pale trunk (`mat 7.0`) with 3 delicate upper forks
///    plus 16 airy feathery leaf cards (`mat 1.0`), ~12.5 m tall.
pub fn build_realistic_birch_mesh() -> MeshData {
    let mut mesh = MeshData::new();
    let mut rng = Rng::new(0xB18C_4D09);

    let trunk_nodes = [
        (Vec3::new(0.00, -1.50, 0.00), 0.28, 0.00, [0.76, 0.75, 0.73]),
        (Vec3::new(0.06, 1.30, 0.04), 0.19, 0.00, [0.95, 0.95, 0.93]),
        (Vec3::new(0.28, 4.10, 0.18), 0.14, 0.04, [0.99, 0.99, 0.97]),
        (Vec3::new(0.08, 6.80, 0.05), 0.10, 0.10, [0.97, 0.97, 0.95]),
        (Vec3::new(-0.12, 9.55, -0.06), 0.05, 0.18, [0.90, 0.90, 0.88]),
    ];
    push_trunk_polyline(&mut mesh, &trunk_nodes, 7, MAT_BIRCH_BARK, 2.2);

    // 3 delicate upper ascending forks showing slender silver-birch bark inside the feathery crown.
    let fork_specs: [(f32, f32, f32, f32); 3] = [
        (5.45, 0.48, 1.18, 7.60),
        (6.65, 2.62, 1.05, 8.95),
        (7.95, 4.65, 0.82, 10.15),
    ];
    for (start_y, az, reach, tip_y) in fork_specs {
        let (start, r_trunk) = sample_trunk_at_y(&trunk_nodes, start_y);
        let tip = start + Vec3::new(az.cos() * reach, tip_y - start_y, az.sin() * reach);
        mesh.push_branch(
            start,
            tip,
            (r_trunk * 0.62).max(0.045),
            0.025,
            5,
            [0.92, 0.92, 0.90],
            0.09,
            0.22,
            MAT_BIRCH_BARK,
            1.4,
        );
    }

    let crown_center = Vec3::new(0.04, 8.60, 0.03);
    let crown_radii = Vec3::new(2.95, 3.95, 2.95);
    let up_bias = 0.34;

    // 5 lower wispy weeping sprays.
    for i in 0..5 {
        let az = (i as f32 / 5.0) * TAU + rng.range(-0.22, 0.22);
        let y_orig = rng.range(5.35, 6.75);
        let (stem, _) = sample_trunk_at_y(&trunk_nodes, y_orig);
        let r_orig = rng.range(0.32, 0.66);
        let origin = stem + Vec3::new(az.cos() * r_orig, 0.0, az.sin() * r_orig);
        let pitch = rng.range(0.10, 0.38);
        let roll = if i % 2 == 0 { 1.0 } else { -1.0 } * rng.range(0.24, 0.54);
        let (axis_v, axis_u, bend_dir) = oriented_frame(az, pitch, roll);
        push_curved_card(
            &mut mesh,
            CardSpec {
                origin,
                axis_v,
                axis_u,
                bend_dir,
                width: rng.range(2.15, 2.60),
                length: rng.range(2.45, 2.90),
                mid_offset: rng.range(0.22, 0.34),
                tip_offset: rng.range(-0.62, -0.40),
                wind_base: rng.range(0.28, 0.36),
                wind_tip: rng.range(0.78, 0.92),
                mat_id: MAT_BEECH_BIRCH_LEAF,
                u_flip: rng.coin(),
            },
            |p, _| crown_normal_and_ao(p, crown_center, crown_radii, up_bias),
        );
    }

    // 5 mid feathery leaf cards.
    for i in 0..5 {
        let az = (i as f32 / 5.0) * TAU + PI / 5.0 + rng.range(-0.22, 0.22);
        let y_orig = rng.range(7.10, 8.75);
        let (stem, _) = sample_trunk_at_y(&trunk_nodes, y_orig);
        let r_orig = rng.range(0.20, 0.52);
        let origin = stem + Vec3::new(az.cos() * r_orig, 0.0, az.sin() * r_orig);
        let pitch = rng.range(0.38, 0.72);
        let roll = if i % 2 == 0 { -1.0 } else { 1.0 } * rng.range(0.26, 0.52);
        let (axis_v, axis_u, bend_dir) = oriented_frame(az, pitch, roll);
        push_curved_card(
            &mut mesh,
            CardSpec {
                origin,
                axis_v,
                axis_u,
                bend_dir,
                width: rng.range(2.15, 2.65),
                length: rng.range(2.35, 2.80),
                mid_offset: rng.range(0.24, 0.34),
                tip_offset: rng.range(-0.44, -0.24),
                wind_base: rng.range(0.32, 0.40),
                wind_tip: rng.range(0.82, 0.94),
                mat_id: MAT_BEECH_BIRCH_LEAF,
                u_flip: rng.coin(),
            },
            |p, _| crown_normal_and_ao(p, crown_center, crown_radii, up_bias),
        );
    }

    // 4 upper airy dome cards.
    for i in 0..4 {
        let az = (i as f32 / 4.0) * TAU + 0.45 + rng.range(-0.20, 0.20);
        let y_orig = rng.range(8.90, 10.05);
        let (stem, _) = sample_trunk_at_y(&trunk_nodes, y_orig.min(9.55));
        let r_orig = rng.range(0.10, 0.32);
        let origin = Vec3::new(stem.x + az.cos() * r_orig, y_orig, stem.z + az.sin() * r_orig);
        let pitch = rng.range(0.76, 1.08);
        let roll = rng.range(-0.38, 0.38);
        let (axis_v, axis_u, bend_dir) = oriented_frame(az, pitch, roll);
        push_curved_card(
            &mut mesh,
            CardSpec {
                origin,
                axis_v,
                axis_u,
                bend_dir,
                width: rng.range(1.95, 2.45),
                length: rng.range(2.10, 2.50),
                mid_offset: rng.range(0.18, 0.30),
                tip_offset: rng.range(-0.26, -0.10),
                wind_base: rng.range(0.36, 0.44),
                wind_tip: rng.range(0.84, 0.95),
                mat_id: MAT_BEECH_BIRCH_LEAF,
                u_flip: rng.coin(),
            },
            |p, _| crown_normal_and_ao(p, crown_center, crown_radii, up_bias),
        );
    }

    // 2 delicate crossed apex cards reaching ~12.5 m.
    for i in 0..2 {
        let az = (i as f32) * (PI * 0.5) + 0.35 + rng.range(-0.14, 0.14);
        let y_orig = rng.range(9.90, 10.25);
        let origin = Vec3::new(-0.10 + az.cos() * 0.08, y_orig, -0.05 + az.sin() * 0.08);
        let pitch = rng.range(1.26, 1.42);
        let (axis_v, axis_u, bend_dir) = oriented_frame(az, pitch, rng.range(-0.18, 0.18));
        push_curved_card(
            &mut mesh,
            CardSpec {
                origin,
                axis_v,
                axis_u,
                bend_dir,
                width: rng.range(1.95, 2.25),
                length: rng.range(2.25, 2.50),
                mid_offset: rng.range(0.12, 0.22),
                tip_offset: rng.range(-0.14, 0.02),
                wind_base: 0.40,
                wind_tip: 0.95,
                mat_id: MAT_BEECH_BIRCH_LEAF,
                u_flip: rng.coin(),
            },
            |p, _| crown_normal_and_ao(p, crown_center, crown_radii, up_bias),
        );
    }

    mesh
}

/// 4. Forest spruce/pine: tapered dark trunk (`mat 6.0`) plus 26 drooping arched radial needle-bough
///    cards (`mat 2.0`) in 7 irregular spiral whorls tapering to a feathery tip (~17.5 m tall).
///    Zero solid cones!
pub fn build_realistic_pine_mesh() -> MeshData {
    let mut mesh = MeshData::new();
    let mut rng = Rng::new(0x591C_E026);

    let trunk_nodes = [
        (Vec3::new(0.00, -1.50, 0.00), 0.48, 0.00, [0.56, 0.52, 0.49]),
        (Vec3::new(0.02, 2.20, -0.01), 0.34, 0.00, [0.80, 0.75, 0.70]),
        (Vec3::new(-0.04, 6.20, 0.03), 0.25, 0.02, [0.82, 0.77, 0.72]),
        (Vec3::new(0.03, 10.60, -0.02), 0.16, 0.06, [0.74, 0.69, 0.65]),
        (Vec3::new(-0.02, 14.20, 0.01), 0.08, 0.14, [0.66, 0.62, 0.58]),
        (Vec3::new(0.00, 16.55, 0.00), 0.025, 0.24, [0.62, 0.58, 0.54]),
    ];
    push_trunk_polyline(&mut mesh, &trunk_nodes, 7, MAT_DARK_BARK, 2.6);

    let crown_center = Vec3::new(0.0, 9.6, 0.0);
    let crown_radii = Vec3::new(4.35, 8.20, 4.35);
    let up_bias = 0.44;

    // 7 irregular spiral whorls totaling 5 + 5 + 4 + 4 + 3 + 3 + 2 = 26 bough cards.
    #[allow(clippy::type_complexity)]
    let whorls: [(usize, f32, (f32, f32), (f32, f32), (f32, f32), f32, f32); 7] = [
        // (count, base_y, len_range, width_range, pitch_range, mid_arch, tip_droop)
        (5, 4.10, (4.20, 4.65), (2.70, 3.10), (-0.32, -0.18), 0.28, -0.94),
        (5, 6.20, (3.70, 4.15), (2.45, 2.85), (-0.25, -0.12), 0.26, -0.80),
        (4, 8.20, (3.20, 3.60), (2.20, 2.55), (-0.18, -0.04), 0.24, -0.64),
        (4, 10.20, (2.65, 3.05), (1.90, 2.25), (-0.07, 0.08), 0.20, -0.48),
        (3, 12.10, (2.10, 2.45), (1.60, 1.90), (0.10, 0.24), 0.16, -0.32),
        (3, 13.90, (1.55, 1.88), (1.25, 1.52), (0.31, 0.49), 0.12, -0.18),
        (2, 15.45, (2.00, 2.18), (1.20, 1.38), (1.26, 1.36), 0.06, -0.05),
    ];

    for (w_idx, (count, base_y, len_r, wid_r, pitch_r, mid_arch, tip_droop)) in
        whorls.iter().enumerate()
    {
        let tier_t = w_idx as f32 / (whorls.len() - 1) as f32;
        let spiral_offset = w_idx as f32 * GOLDEN_ANGLE;
        let is_spire = w_idx == whorls.len() - 1;

        for i in 0..*count {
            let az = if is_spire {
                spiral_offset + (i as f32) * (PI * 0.5) + rng.range(-0.12, 0.12)
            } else {
                spiral_offset + (i as f32 / *count as f32) * TAU + rng.range(-0.24, 0.24)
            };
            let y_jitter = if is_spire {
                rng.range(-0.08, 0.08)
            } else {
                rng.range(-0.26, 0.26)
            };
            let y = base_y + y_jitter;
            let (trunk_p, trunk_r) = sample_trunk_at_y(&trunk_nodes, y);
            let origin = trunk_p + Vec3::new(az.cos() * trunk_r * 0.42, 0.0, az.sin() * trunk_r * 0.42);
            let pitch = rng.range(pitch_r.0, pitch_r.1);
            // Alternate banking around the bough spine so needles show volume from side AND top-down.
            let roll = if is_spire {
                rng.range(-0.12, 0.12)
            } else if i % 2 == 0 {
                rng.range(0.46, 0.72)
            } else {
                -rng.range(0.46, 0.72)
            };
            let (axis_v, axis_u, bend_dir) = oriented_frame(az, pitch, roll);

            push_curved_card(
                &mut mesh,
                CardSpec {
                    origin,
                    axis_v,
                    axis_u,
                    bend_dir,
                    width: rng.range(wid_r.0, wid_r.1),
                    length: rng.range(len_r.0, len_r.1),
                    mid_offset: mid_arch + rng.range(-0.04, 0.04),
                    tip_offset: tip_droop + rng.range(-0.08, 0.08),
                    wind_base: 0.25 + tier_t * 0.10,
                    wind_tip: (0.48 + tier_t * 0.40 + rng.range(-0.04, 0.04)).clamp(0.42, 0.92),
                    mat_id: MAT_PINE_BOUGH,
                    u_flip: rng.coin(),
                },
                |p, _| crown_normal_and_ao(p, crown_center, crown_radii, up_bias),
            );
        }
    }

    mesh
}

/// 5. Hedgerow shrub: 8 intersecting curved leafy shrub cards (`mat 3.0`) anchored `-0.3 m`
///    below ground, ~3.2 m tall, ~4.6 m wide.
pub fn build_realistic_bush_mesh() -> MeshData {
    let mut mesh = MeshData::new();
    let mut rng = Rng::new(0xB054_8812);

    let crown_center = Vec3::new(0.0, 1.35, 0.0);
    let crown_radii = Vec3::new(2.35, 1.85, 2.35);
    let up_bias = 0.36;

    // 4 broad upright crossing cards establishing the grounded ~4.6 m width and ~3.2 m height.
    for i in 0..4 {
        let az = (i as f32 / 4.0) * PI + rng.range(-0.14, 0.14);
        let r_orig = rng.range(0.05, 0.26);
        let origin = Vec3::new(az.cos() * r_orig, -0.30, az.sin() * r_orig);
        let pitch = rng.range(1.42, 1.52);
        // Zero roll keeps the entire buried bottom edge cleanly below terrain.
        let (axis_v, axis_u, bend_dir) = oriented_frame(az, pitch, 0.0);
        push_curved_card(
            &mut mesh,
            CardSpec {
                origin,
                axis_v,
                axis_u,
                bend_dir,
                width: rng.range(4.15, 4.65),
                length: rng.range(3.38, 3.60),
                mid_offset: rng.range(-0.28, -0.14),
                tip_offset: rng.range(-0.56, -0.34),
                wind_base: 0.0,
                wind_tip: rng.range(0.56, 0.72),
                mat_id: MAT_SHRUB,
                u_flip: rng.coin(),
            },
            |p, _| crown_normal_and_ao(p, crown_center, crown_radii, up_bias),
        );
    }

    // 4 outward-arching skirt cards rounding the silhouette for both eye-level and top-down views.
    for i in 0..4 {
        let az = (i as f32 / 4.0) * TAU + PI * 0.25 + rng.range(-0.20, 0.20);
        let r_orig = rng.range(0.18, 0.42);
        let origin = Vec3::new(az.cos() * r_orig, -0.30, az.sin() * r_orig);
        let pitch = rng.range(0.80, 1.00);
        let (axis_v, axis_u, bend_dir) = oriented_frame(az, pitch, 0.0);
        push_curved_card(
            &mut mesh,
            CardSpec {
                origin,
                axis_v,
                axis_u,
                bend_dir,
                width: rng.range(3.25, 3.75),
                length: rng.range(2.90, 3.28),
                mid_offset: rng.range(0.28, 0.42),
                tip_offset: rng.range(-0.30, -0.14),
                wind_base: 0.0,
                wind_tip: rng.range(0.52, 0.68),
                mat_id: MAT_SHRUB,
                u_flip: rng.coin(),
            },
            |p, _| crown_normal_and_ao(p, crown_center, crown_radii, up_bias),
        );
    }

    mesh
}

/// 6. Meadow grass & wildflower tuft: 3 crossed gently bent clump cards (`mat 4.0`) anchored `-0.1 m`,
///    ~1.1 m tall, ~1.8 m wide, with terrain-matched upward-biased normals.
pub fn build_grass_tuft_mesh() -> MeshData {
    let mut mesh = MeshData::new();
    let mut rng = Rng::new(0x68A5_5301);

    for i in 0..3 {
        let az = (i as f32 / 3.0) * PI + rng.range(-0.10, 0.10);
        let origin = Vec3::new(rng.range(-0.04, 0.04), -0.10, rng.range(-0.04, 0.04));
        let pitch = rng.range(1.46, 1.54);
        let (axis_v, axis_u, bend_dir) = oriented_frame(az, pitch, 0.0);
        let curve_sign = if i == 1 { 1.0 } else { -1.0 };
        push_curved_card(
            &mut mesh,
            CardSpec {
                origin,
                axis_v,
                axis_u,
                bend_dir,
                width: rng.range(1.72, 1.88),
                length: rng.range(1.18, 1.24),
                mid_offset: curve_sign * rng.range(0.07, 0.12),
                tip_offset: curve_sign * rng.range(0.20, 0.28),
                wind_base: 0.0,
                wind_tip: rng.range(0.70, 0.85),
                mat_id: MAT_GRASS,
                u_flip: rng.coin(),
            },
            |p, v| ground_foliage_normal_and_ao(p, 0.24, v, 0.54, 1.02),
        );
    }

    mesh
}

/// 7. River reed & cattail clump: 4 crossed tall reed cards (`mat 5.0`) anchored `-0.4 m`,
///    ~2.4 m tall, ~2.0 m wide.
pub fn build_river_reed_mesh() -> MeshData {
    let mut mesh = MeshData::new();
    let mut rng = Rng::new(0x8EE0_4040);

    for i in 0..4 {
        let az = (i as f32 / 4.0) * PI + rng.range(-0.12, 0.12);
        let r_orig = rng.range(0.04, 0.14);
        let origin = Vec3::new(az.cos() * r_orig, -0.40, az.sin() * r_orig);
        let pitch = rng.range(1.41, 1.52);
        let (axis_v, axis_u, bend_dir) = oriented_frame(az, pitch, 0.0);
        let sway_sign = if i % 2 == 0 { -1.0 } else { 1.0 };
        push_curved_card(
            &mut mesh,
            CardSpec {
                origin,
                axis_v,
                axis_u,
                bend_dir,
                width: rng.range(1.88, 2.10),
                length: rng.range(2.70, 2.92),
                mid_offset: sway_sign * rng.range(0.11, 0.18),
                tip_offset: sway_sign * rng.range(0.32, 0.46),
                wind_base: 0.0,
                wind_tip: rng.range(0.84, 0.95),
                mat_id: MAT_REED,
                u_flip: rng.coin(),
            },
            |p, v| ground_foliage_normal_and_ao(p, 0.34, v, 0.42, 1.02),
        );
    }

    mesh
}
