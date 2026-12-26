use crate::mesh::{InstVertex, MeshData};
use glam::{Vec2, Vec3};
use std::f32::consts::{PI, TAU};

// Linear-space architectural colors (`mat_id = -1.0` untextured faces and trim accents).
const STONE_PLINTH: [f32; 3] = [0.20, 0.19, 0.175];
const STONE_LIGHT: [f32; 3] = [0.44, 0.42, 0.37];
const STONE_DARK: [f32; 3] = [0.16, 0.155, 0.145];
const BRICK_RED: [f32; 3] = [0.26, 0.095, 0.058];
const DARK_WOOD: [f32; 3] = [0.072, 0.046, 0.028];
const MID_WOOD: [f32; 3] = [0.14, 0.092, 0.054];
const DARK_IRON: [f32; 3] = [0.032, 0.034, 0.039];
const STEEL_GALV: [f32; 3] = [0.34, 0.36, 0.39];
const COPPER_PATINA: [f32; 3] = [0.12, 0.29, 0.23];
const SLATE_COPPER: [f32; 3] = [0.10, 0.22, 0.19];
const ASPHALT: [f32; 3] = [0.052, 0.054, 0.058];
const ROAD_STRIPE: [f32; 3] = [0.62, 0.61, 0.56];
const CONCRETE: [f32; 3] = [0.36, 0.365, 0.355];
const CONCRETE_DARK: [f32; 3] = [0.18, 0.185, 0.19];
const ROOF_TAR: [f32; 3] = [0.078, 0.081, 0.086];
const GLASS_DARK: [f32; 3] = [0.035, 0.058, 0.095];
const TRIM_WHITE: [f32; 3] = [0.76, 0.74, 0.70];
const CLOCK_FACE: [f32; 3] = [0.78, 0.75, 0.66];
const GOLD_BRASS: [f32; 3] = [0.68, 0.49, 0.14];
const LANTERN_GLOW: [f32; 3] = [1.0, 0.80, 0.42];
const WATER_FOUNTAIN: [f32; 3] = [0.06, 0.21, 0.35];
const WATER_STREAM: [f32; 3] = [0.28, 0.48, 0.62];
const HEDGE_LEAF: [f32; 3] = [0.042, 0.082, 0.024];
const HAY_GOLD: [f32; 3] = [0.58, 0.41, 0.13];
const HAY_END: [f32; 3] = [0.43, 0.29, 0.09];
const HAY_TWINE: [f32; 3] = [0.16, 0.10, 0.042];
const WHITE_MUL: [f32; 3] = [1.0, 1.0, 1.0];

// Building PBR Texture2DArray layers.
const MAT_NONE: f32 = -1.0;
const MAT_PLASTER: f32 = 0.0;
const MAT_FACHWERK: f32 = 1.0;
const MAT_ROOF: f32 = 2.0;
const MAT_PLATTENBAU: f32 = 3.0;
const MAT_INDUSTRIAL: f32 = 4.0;

// Tint roles (`wind_and_role.y`).
const ROLE_FIXED: f32 = 0.0;
const ROLE_WALL: f32 = 1.0;
const ROLE_ROOF: f32 = 2.0;

// ---------------------------------------------------------------------------
// Geometry helpers
// ---------------------------------------------------------------------------

/// Deep stone foundation plinth extending from `y = -0.45` to `y_top` so buildings never float on slopes.
fn push_plinth(mesh: &mut MeshData, center_xz: Vec2, size_xz: Vec2, y_top: f32) {
    let y_bot = -0.45;
    let h = y_top - y_bot;
    mesh.push_box(
        Vec3::new(center_xz.x, y_bot + h * 0.5, center_xz.y),
        Vec3::new(size_xz.x, h, size_xz.y),
        STONE_PLINTH,
        1.05,
        0.58,
        0.0,
        ROLE_FIXED,
    );
}

#[allow(clippy::too_many_arguments)]
fn push_disc(
    mesh: &mut MeshData,
    center: Vec3,
    radius: f32,
    segments: u32,
    up: bool,
    color: [f32; 3],
    role: f32,
    mat_id: f32,
) {
    for i in 0..segments {
        let a0 = (i as f32 / segments as f32) * TAU;
        let a1 = ((i + 1) as f32 / segments as f32) * TAU;
        let c0 = a0.cos();
        let s0 = a0.sin();
        let c1 = a1.cos();
        let s1 = a1.sin();
        let p0 = center + Vec3::new(c0 * radius, 0.0, s0 * radius);
        let p1 = center + Vec3::new(c1 * radius, 0.0, s1 * radius);
        let uv0 = [0.5 + 0.5 * c0, 0.5 + 0.5 * s0];
        let uv1 = [0.5 + 0.5 * c1, 0.5 + 0.5 * s1];
        if up {
            mesh.push_tri_uv(center, p1, p0, [0.5, 0.5], uv1, uv0, color, 0.0, role, mat_id);
        } else {
            mesh.push_tri_uv(center, p0, p1, [0.5, 0.5], uv0, uv1, color, 0.0, role, mat_id);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn push_capped_cylinder(
    mesh: &mut MeshData,
    base_center: Vec3,
    r_bot: f32,
    r_top: f32,
    height: f32,
    segments: u32,
    side_color: [f32; 3],
    cap_color: [f32; 3],
    role: f32,
    mat_id: f32,
    uv_v_scale: f32,
) {
    mesh.push_cylinder_mat(
        base_center,
        r_bot,
        r_top,
        height,
        segments,
        side_color,
        0.0,
        0.0,
        role,
        mat_id,
        uv_v_scale,
    );
    if r_top > 0.0005 {
        push_disc(
            mesh,
            base_center + Vec3::new(0.0, height, 0.0),
            r_top,
            segments,
            true,
            cap_color,
            role,
            MAT_NONE,
        );
    }
    if r_bot > 0.0005 {
        push_disc(mesh, base_center, r_bot, segments, false, cap_color, role, MAT_NONE);
    }
}

/// Horizontal cylinder aligned along local Z axis with smooth radial side normals and capped ends.
#[allow(clippy::too_many_arguments)]
fn push_cylinder_z(
    mesh: &mut MeshData,
    center: Vec3,
    radius: f32,
    length: f32,
    segments: u32,
    side_color: [f32; 3],
    end_color: [f32; 3],
    role: f32,
) {
    let z0 = center.z - length * 0.5;
    let z1 = center.z + length * 0.5;
    let cf = Vec3::new(center.x, center.y, z1);
    let cb = Vec3::new(center.x, center.y, z0);

    for i in 0..segments {
        let a0 = (i as f32 / segments as f32) * TAU;
        let a1 = ((i + 1) as f32 / segments as f32) * TAU;
        let u0 = i as f32 / segments as f32;
        let u1 = (i + 1) as f32 / segments as f32;
        let d0 = Vec3::new(a0.cos(), a0.sin(), 0.0);
        let d1 = Vec3::new(a1.cos(), a1.sin(), 0.0);
        let shade0 = 0.80 + 0.22 * (d0.y * 0.5 + 0.5);
        let shade1 = 0.80 + 0.22 * (d1.y * 0.5 + 0.5);
        let c0 = [side_color[0] * shade0, side_color[1] * shade0, side_color[2] * shade0];
        let c1 = [side_color[0] * shade1, side_color[1] * shade1, side_color[2] * shade1];

        let p0 = Vec3::new(center.x, center.y, z0) + d0 * radius;
        let p1 = Vec3::new(center.x, center.y, z0) + d1 * radius;
        let p2 = Vec3::new(center.x, center.y, z1) + d1 * radius;
        let p3 = Vec3::new(center.x, center.y, z1) + d0 * radius;

        mesh.push_quad_custom([
            InstVertex {
                pos: p0.to_array(),
                normal: d0.to_array(),
                color: c0,
                uv: [u0, 0.0],
                wind_and_role: [0.0, role],
                mat_id: MAT_NONE,
            },
            InstVertex {
                pos: p1.to_array(),
                normal: d1.to_array(),
                color: c1,
                uv: [u1, 0.0],
                wind_and_role: [0.0, role],
                mat_id: MAT_NONE,
            },
            InstVertex {
                pos: p2.to_array(),
                normal: d1.to_array(),
                color: c1,
                uv: [u1, 1.0],
                wind_and_role: [0.0, role],
                mat_id: MAT_NONE,
            },
            InstVertex {
                pos: p3.to_array(),
                normal: d0.to_array(),
                color: c0,
                uv: [u0, 1.0],
                wind_and_role: [0.0, role],
                mat_id: MAT_NONE,
            },
        ]);

        let q0_f = cf + d0 * radius;
        let q1_f = cf + d1 * radius;
        mesh.push_tri_uv(
            cf,
            q0_f,
            q1_f,
            [0.5, 0.5],
            [0.5 + 0.5 * d0.x, 0.5 + 0.5 * d0.y],
            [0.5 + 0.5 * d1.x, 0.5 + 0.5 * d1.y],
            end_color,
            0.0,
            role,
            MAT_NONE,
        );

        let q0_b = cb + d0 * radius;
        let q1_b = cb + d1 * radius;
        mesh.push_tri_uv(
            cb,
            q1_b,
            q0_b,
            [0.5, 0.5],
            [0.5 + 0.5 * d1.x, 0.5 + 0.5 * d1.y],
            [0.5 + 0.5 * d0.x, 0.5 + 0.5 * d0.y],
            end_color,
            0.0,
            role,
            MAT_NONE,
        );
    }
}

/// Tapered rectangular prism for bridge piers, buttresses, and stepped foundations.
#[allow(clippy::too_many_arguments)]
fn push_tapered_prism(
    mesh: &mut MeshData,
    center_xz: Vec2,
    y_bot: f32,
    y_top: f32,
    bot_size: Vec2,
    top_size: Vec2,
    color: [f32; 3],
    top_ao: f32,
    bot_ao: f32,
    role: f32,
) {
    let cx = center_xz.x;
    let cz = center_xz.y;
    let bhx = bot_size.x * 0.5;
    let bhz = bot_size.y * 0.5;
    let thx = top_size.x * 0.5;
    let thz = top_size.y * 0.5;

    let bfl = Vec3::new(cx - bhx, y_bot, cz + bhz);
    let bfr = Vec3::new(cx + bhx, y_bot, cz + bhz);
    let bbr = Vec3::new(cx + bhx, y_bot, cz - bhz);
    let bbl = Vec3::new(cx - bhx, y_bot, cz - bhz);

    let tfl = Vec3::new(cx - thx, y_top, cz + thz);
    let tfr = Vec3::new(cx + thx, y_top, cz + thz);
    let tbr = Vec3::new(cx + thx, y_top, cz - thz);
    let tbl = Vec3::new(cx - thx, y_top, cz - thz);

    let side_ao = (top_ao + bot_ao) * 0.5;
    let side_c = [color[0] * side_ao, color[1] * side_ao, color[2] * side_ao];
    let top_c = [color[0] * top_ao, color[1] * top_ao, color[2] * top_ao];
    let bot_c = [color[0] * bot_ao, color[1] * bot_ao, color[2] * bot_ao];

    mesh.push_quad_uv(bfl, bfr, tfr, tfl, [0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0], side_c, 0.0, role, MAT_NONE);
    mesh.push_quad_uv(bbr, bbl, tbl, tbr, [0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0], side_c, 0.0, role, MAT_NONE);
    mesh.push_quad_uv(bfr, bbr, tbr, tfr, [0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0], side_c, 0.0, role, MAT_NONE);
    mesh.push_quad_uv(bbl, bfl, tfl, tbl, [0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0], side_c, 0.0, role, MAT_NONE);
    mesh.push_quad_uv(tfl, tfr, tbr, tbl, [0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0], top_c, 0.0, role, MAT_NONE);
    mesh.push_quad_uv(bbl, bbr, bfr, bfl, [0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0], bot_c, 0.0, role, MAT_NONE);
}

/// Pitched tiled gable roof with ridge running along local X axis, plus ridge cap beam.
#[allow(clippy::too_many_arguments)]
fn push_gable_roof_x(
    mesh: &mut MeshData,
    center_xz: Vec2,
    y_eave: f32,
    y_ridge: f32,
    half_w: f32,
    half_d: f32,
    overhang_x: f32,
    overhang_z: f32,
    roof_color: [f32; 3],
    gable_color: [f32; 3],
    gable_mat_id: f32,
    uv_u: f32,
    uv_v: f32,
) {
    let cx = center_xz.x;
    let cz = center_xz.y;
    let ox = half_w + overhang_x;
    let oz = half_d + overhang_z;

    let f0 = Vec3::new(cx - ox, y_eave, cz + oz);
    let f1 = Vec3::new(cx + ox, y_eave, cz + oz);
    let b0 = Vec3::new(cx - ox, y_eave, cz - oz);
    let b1 = Vec3::new(cx + ox, y_eave, cz - oz);
    let t0 = Vec3::new(cx - ox, y_ridge, cz);
    let t1 = Vec3::new(cx + ox, y_ridge, cz);

    mesh.push_quad_uv(
        f0,
        f1,
        t1,
        t0,
        [0.0, 0.0],
        [uv_u, 0.0],
        [uv_u, uv_v],
        [0.0, uv_v],
        roof_color,
        0.0,
        ROLE_ROOF,
        MAT_ROOF,
    );
    mesh.push_quad_uv(
        b1,
        b0,
        t0,
        t1,
        [0.0, 0.0],
        [uv_u, 0.0],
        [uv_u, uv_v],
        [0.0, uv_v],
        roof_color,
        0.0,
        ROLE_ROOF,
        MAT_ROOF,
    );
    mesh.push_tri_uv(
        Vec3::new(cx + half_w, y_eave, cz + half_d),
        Vec3::new(cx + half_w, y_eave, cz - half_d),
        Vec3::new(cx + half_w, y_ridge - 0.008, cz),
        [0.0, 0.0],
        [1.0, 0.0],
        [0.5, 0.7],
        gable_color,
        0.0,
        ROLE_WALL,
        gable_mat_id,
    );
    mesh.push_tri_uv(
        Vec3::new(cx - half_w, y_eave, cz - half_d),
        Vec3::new(cx - half_w, y_eave, cz + half_d),
        Vec3::new(cx - half_w, y_ridge - 0.008, cz),
        [0.0, 0.0],
        [1.0, 0.0],
        [0.5, 0.7],
        gable_color,
        0.0,
        ROLE_WALL,
        gable_mat_id,
    );
    // Ceramic ridge cap beam.
    mesh.push_box(
        Vec3::new(cx, y_ridge + 0.012, cz),
        Vec3::new(ox * 2.0 + 0.01, 0.030, 0.044),
        [0.78, 0.76, 0.74],
        1.05,
        0.72,
        0.0,
        ROLE_ROOF,
    );
}

/// Pitched tiled gable roof with ridge running along local Z axis plus ceramic ridge cap.
#[allow(clippy::too_many_arguments)]
fn push_gable_roof_z_capped(
    mesh: &mut MeshData,
    center_xz: Vec2,
    y_eave: f32,
    y_ridge: f32,
    half_w: f32,
    half_d: f32,
    roof_color: [f32; 3],
    gable_color: [f32; 3],
    gable_mat_id: f32,
) {
    mesh.push_gable_roof(
        center_xz,
        y_eave,
        y_ridge,
        half_w,
        half_d,
        roof_color,
        gable_color,
        gable_mat_id,
    );
    mesh.push_box(
        Vec3::new(center_xz.x, y_ridge + 0.012, center_xz.y),
        Vec3::new(0.046, 0.030, (half_d + 0.048) * 2.0),
        [0.78, 0.76, 0.74],
        1.05,
        0.72,
        0.0,
        ROLE_ROOF,
    );
}

fn push_chimney(mesh: &mut MeshData, pos_xz: Vec2, y_bot: f32, y_top: f32, sx: f32, sz: f32) {
    let h = y_top - y_bot;
    mesh.push_box(
        Vec3::new(pos_xz.x, y_bot + h * 0.5, pos_xz.y),
        Vec3::new(sx, h, sz),
        BRICK_RED,
        1.02,
        0.78,
        0.0,
        ROLE_FIXED,
    );
    mesh.push_box(
        Vec3::new(pos_xz.x, y_top + 0.012, pos_xz.y),
        Vec3::new(sx + 0.026, 0.026, sz + 0.026),
        STONE_LIGHT,
        1.06,
        0.74,
        0.0,
        ROLE_FIXED,
    );
    mesh.push_box(
        Vec3::new(pos_xz.x, y_top + 0.034, pos_xz.y),
        Vec3::new(sx * 0.58, 0.022, sz * 0.58),
        DARK_IRON,
        0.85,
        0.65,
        0.0,
        ROLE_FIXED,
    );
}

/// Roof dormer (Gaube) facing `+X` (`face_sign = 1.0`) or `-X` (`face_sign = -1.0`).
#[allow(clippy::too_many_arguments)]
fn push_dormer_x(
    mesh: &mut MeshData,
    face_sign: f32,
    x_front: f32,
    z_center: f32,
    y_bot: f32,
    width_z: f32,
    height_y: f32,
    depth_x: f32,
) {
    let x_center = x_front - face_sign * depth_x * 0.5;
    let y_mid = y_bot + height_y * 0.5;
    mesh.push_box(
        Vec3::new(x_center, y_mid, z_center),
        Vec3::new(depth_x, height_y, width_z),
        [0.92, 0.90, 0.86],
        1.0,
        0.82,
        0.0,
        ROLE_WALL,
    );
    // Window frame & dark glass pane facing outward.
    let xf = x_front + face_sign * 0.004;
    let wg = x_front + face_sign * 0.007;
    let wf_z = width_z * 0.34;
    let wf_y0 = y_bot + height_y * 0.20;
    let wf_y1 = y_bot + height_y * 0.82;
    let (z0, z1) = if face_sign > 0.0 {
        (z_center + wf_z, z_center - wf_z)
    } else {
        (z_center - wf_z, z_center + wf_z)
    };
    mesh.push_quad_uv(
        Vec3::new(xf, wf_y0 - 0.012, z0 + face_sign * 0.014),
        Vec3::new(xf, wf_y0 - 0.012, z1 - face_sign * 0.014),
        Vec3::new(xf, wf_y1 + 0.012, z1 - face_sign * 0.014),
        Vec3::new(xf, wf_y1 + 0.012, z0 + face_sign * 0.014),
        [0.0, 0.0],
        [1.0, 0.0],
        [1.0, 1.0],
        [0.0, 1.0],
        TRIM_WHITE,
        0.0,
        ROLE_FIXED,
        MAT_NONE,
    );
    mesh.push_quad_uv(
        Vec3::new(wg, wf_y0, z0),
        Vec3::new(wg, wf_y0, z1),
        Vec3::new(wg, wf_y1, z1),
        Vec3::new(wg, wf_y1, z0),
        [0.0, 0.0],
        [1.0, 0.0],
        [1.0, 1.0],
        [0.0, 1.0],
        GLASS_DARK,
        0.0,
        ROLE_FIXED,
        MAT_NONE,
    );
    push_gable_roof_x(
        mesh,
        Vec2::new(x_center, z_center),
        y_bot + height_y - 0.008,
        y_bot + height_y + height_y * 0.56,
        depth_x * 0.5,
        width_z * 0.5,
        0.025,
        0.028,
        WHITE_MUL,
        [0.92, 0.90, 0.86],
        MAT_NONE,
        1.0,
        0.75,
    );
}

/// Roof dormer facing `+Z` (`face_sign = 1.0`) or `-Z` (`face_sign = -1.0`).
#[allow(clippy::too_many_arguments)]
fn push_dormer_z(
    mesh: &mut MeshData,
    face_sign: f32,
    z_front: f32,
    x_center: f32,
    y_bot: f32,
    width_x: f32,
    height_y: f32,
    depth_z: f32,
) {
    let z_center = z_front - face_sign * depth_z * 0.5;
    let y_mid = y_bot + height_y * 0.5;
    mesh.push_box(
        Vec3::new(x_center, y_mid, z_center),
        Vec3::new(width_x, height_y, depth_z),
        [0.92, 0.90, 0.86],
        1.0,
        0.82,
        0.0,
        ROLE_WALL,
    );
    let zf = z_front + face_sign * 0.004;
    let zg = z_front + face_sign * 0.007;
    let wf_x = width_x * 0.34;
    let wf_y0 = y_bot + height_y * 0.20;
    let wf_y1 = y_bot + height_y * 0.82;
    let (x0, x1) = if face_sign > 0.0 {
        (x_center - wf_x, x_center + wf_x)
    } else {
        (x_center + wf_x, x_center - wf_x)
    };
    mesh.push_quad_uv(
        Vec3::new(x0 - face_sign * 0.014, wf_y0 - 0.012, zf),
        Vec3::new(x1 + face_sign * 0.014, wf_y0 - 0.012, zf),
        Vec3::new(x1 + face_sign * 0.014, wf_y1 + 0.012, zf),
        Vec3::new(x0 - face_sign * 0.014, wf_y1 + 0.012, zf),
        [0.0, 0.0],
        [1.0, 0.0],
        [1.0, 1.0],
        [0.0, 1.0],
        TRIM_WHITE,
        0.0,
        ROLE_FIXED,
        MAT_NONE,
    );
    mesh.push_quad_uv(
        Vec3::new(x0, wf_y0, zg),
        Vec3::new(x1, wf_y0, zg),
        Vec3::new(x1, wf_y1, zg),
        Vec3::new(x0, wf_y1, zg),
        [0.0, 0.0],
        [1.0, 0.0],
        [1.0, 1.0],
        [0.0, 1.0],
        GLASS_DARK,
        0.0,
        ROLE_FIXED,
        MAT_NONE,
    );
    push_gable_roof_z_capped(
        mesh,
        Vec2::new(x_center, z_center),
        y_bot + height_y - 0.008,
        y_bot + height_y + height_y * 0.56,
        width_x * 0.5,
        depth_z * 0.5,
        WHITE_MUL,
        [0.92, 0.90, 0.86],
        MAT_NONE,
    );
}

/// Recessed door with stone surround facing `+X` (`face_sign = 1.0`) or `-X` (`face_sign = -1.0`).
fn push_door_x(
    mesh: &mut MeshData,
    face_sign: f32,
    x_wall: f32,
    z_center: f32,
    y_bot: f32,
    width_z: f32,
    height_y: f32,
) {
    mesh.push_box(
        Vec3::new(x_wall + face_sign * 0.012, y_bot + height_y * 0.5, z_center),
        Vec3::new(0.026, height_y + 0.022, width_z + 0.044),
        STONE_LIGHT,
        1.02,
        0.82,
        0.0,
        ROLE_FIXED,
    );
    mesh.push_box(
        Vec3::new(x_wall + face_sign * 0.018, y_bot + height_y * 0.48, z_center),
        Vec3::new(0.022, height_y, width_z),
        DARK_WOOD,
        0.95,
        0.72,
        0.0,
        ROLE_FIXED,
    );
    mesh.push_box(
        Vec3::new(x_wall + face_sign * 0.030, y_bot + 0.010, z_center),
        Vec3::new(0.048, 0.022, width_z + 0.056),
        STONE_LIGHT,
        1.04,
        0.80,
        0.0,
        ROLE_FIXED,
    );
}

/// Recessed door with stone surround facing `+Z` (`face_sign = 1.0`) or `-Z` (`face_sign = -1.0`).
fn push_door_z(
    mesh: &mut MeshData,
    face_sign: f32,
    z_wall: f32,
    x_center: f32,
    y_bot: f32,
    width_x: f32,
    height_y: f32,
) {
    mesh.push_box(
        Vec3::new(x_center, y_bot + height_y * 0.5, z_wall + face_sign * 0.012),
        Vec3::new(width_x + 0.044, height_y + 0.022, 0.026),
        STONE_LIGHT,
        1.02,
        0.82,
        0.0,
        ROLE_FIXED,
    );
    mesh.push_box(
        Vec3::new(x_center, y_bot + height_y * 0.48, z_wall + face_sign * 0.018),
        Vec3::new(width_x, height_y, 0.022),
        DARK_WOOD,
        0.95,
        0.72,
        0.0,
        ROLE_FIXED,
    );
    mesh.push_box(
        Vec3::new(x_center, y_bot + 0.010, z_wall + face_sign * 0.030),
        Vec3::new(width_x + 0.056, 0.022, 0.048),
        STONE_LIGHT,
        1.04,
        0.80,
        0.0,
        ROLE_FIXED,
    );
}

/// Clock dial facing along X (`axis_z = false`) or Z (`axis_z = true`).
fn push_clock_dial(mesh: &mut MeshData, center: Vec3, axis_z: bool, sign: f32, radius: f32) {
    let segs = 12u32;
    let frame_r = radius * 1.18;
    for i in 0..segs {
        let a0 = (i as f32 / segs as f32) * TAU;
        let a1 = ((i + 1) as f32 / segs as f32) * TAU;
        let (o0, o1, f0, f1) = if axis_z {
            (
                center + Vec3::new(a0.cos() * frame_r, a0.sin() * frame_r, 0.002 * sign),
                center + Vec3::new(a1.cos() * frame_r, a1.sin() * frame_r, 0.002 * sign),
                center + Vec3::new(a0.cos() * radius, a0.sin() * radius, 0.006 * sign),
                center + Vec3::new(a1.cos() * radius, a1.sin() * radius, 0.006 * sign),
            )
        } else {
            (
                center + Vec3::new(0.002 * sign, a0.sin() * frame_r, a0.cos() * frame_r),
                center + Vec3::new(0.002 * sign, a1.sin() * frame_r, a1.cos() * frame_r),
                center + Vec3::new(0.006 * sign, a0.sin() * radius, a0.cos() * radius),
                center + Vec3::new(0.006 * sign, a1.sin() * radius, a1.cos() * radius),
            )
        };
        let cf = if axis_z {
            center + Vec3::new(0.0, 0.0, 0.006 * sign)
        } else {
            center + Vec3::new(0.006 * sign, 0.0, 0.0)
        };
        let cb = if axis_z {
            center + Vec3::new(0.0, 0.0, 0.002 * sign)
        } else {
            center + Vec3::new(0.002 * sign, 0.0, 0.0)
        };
        if (axis_z && sign > 0.0) || (!axis_z && sign < 0.0) {
            mesh.push_tri_uv(cb, o0, o1, [0.5, 0.5], [0.0, 0.0], [1.0, 0.0], DARK_IRON, 0.0, ROLE_FIXED, MAT_NONE);
            mesh.push_tri_uv(cf, f0, f1, [0.5, 0.5], [0.0, 0.0], [1.0, 0.0], CLOCK_FACE, 0.0, ROLE_FIXED, MAT_NONE);
        } else {
            mesh.push_tri_uv(cb, o1, o0, [0.5, 0.5], [0.0, 0.0], [1.0, 0.0], DARK_IRON, 0.0, ROLE_FIXED, MAT_NONE);
            mesh.push_tri_uv(cf, f1, f0, [0.5, 0.5], [0.0, 0.0], [1.0, 0.0], CLOCK_FACE, 0.0, ROLE_FIXED, MAT_NONE);
        }
    }
    // Crisp vertical and diagonal clock hands.
    if axis_z {
        mesh.push_box(
            center + Vec3::new(0.0, radius * 0.25, 0.009 * sign),
            Vec3::new(radius * 0.12, radius * 0.56, 0.006),
            DARK_IRON,
            1.0,
            1.0,
            0.0,
            ROLE_FIXED,
        );
        mesh.push_box(
            center + Vec3::new(radius * 0.20, -radius * 0.06, 0.009 * sign),
            Vec3::new(radius * 0.44, radius * 0.11, 0.006),
            DARK_IRON,
            1.0,
            1.0,
            0.0,
            ROLE_FIXED,
        );
    } else {
        mesh.push_box(
            center + Vec3::new(0.009 * sign, radius * 0.25, 0.0),
            Vec3::new(0.006, radius * 0.56, radius * 0.12),
            DARK_IRON,
            1.0,
            1.0,
            0.0,
            ROLE_FIXED,
        );
        mesh.push_box(
            center + Vec3::new(0.009 * sign, -radius * 0.06, radius * 0.20),
            Vec3::new(0.006, radius * 0.11, radius * 0.44),
            DARK_IRON,
            1.0,
            1.0,
            0.0,
            ROLE_FIXED,
        );
    }
}

/// Stepped German Renaissance gable (`Treppengiebel`) placed along a `±Z` wall end.
#[allow(clippy::too_many_arguments)]
fn push_stepped_gable_z(
    mesh: &mut MeshData,
    z_pos: f32,
    y_eave: f32,
    y_peak: f32,
    half_w: f32,
    thickness: f32,
    steps: u32,
) {
    let total_h = y_peak - y_eave;
    let step_h = total_h / steps as f32;
    for i in 0..steps {
        let t = i as f32 / steps as f32;
        let w = half_w * 2.0 * (1.0 - t * 0.80);
        let y0 = y_eave + i as f32 * step_h;
        mesh.push_box(
            Vec3::new(0.0, y0 + step_h * 0.5, z_pos),
            Vec3::new(w, step_h + 0.004, thickness),
            [0.95, 0.93, 0.89],
            1.02,
            0.84,
            0.0,
            ROLE_WALL,
        );
        // Stone coping cap crowning every step tier.
        mesh.push_box(
            Vec3::new(0.0, y0 + step_h + 0.008, z_pos),
            Vec3::new(w + 0.024, 0.018, thickness + 0.022),
            STONE_LIGHT,
            1.06,
            0.78,
            0.0,
            ROLE_FIXED,
        );
    }
    // Pinnacle finial obelisk at apex.
    mesh.push_cone(
        Vec3::new(0.0, y_peak + 0.014, z_pos),
        0.032,
        0.078,
        6,
        STONE_LIGHT,
        0.0,
        0.0,
        ROLE_FIXED,
        MAT_NONE,
    );
    // Decorative recessed gable medallion window.
    let face_sign = if z_pos >= 0.0 { 1.0 } else { -1.0 };
    push_clock_dial_like_window(mesh, Vec3::new(0.0, y_eave + total_h * 0.36, z_pos + face_sign * (thickness * 0.5)), face_sign, half_w * 0.20);
}

fn push_clock_dial_like_window(mesh: &mut MeshData, center: Vec3, sign: f32, radius: f32) {
    let segs = 10u32;
    for i in 0..segs {
        let a0 = (i as f32 / segs as f32) * TAU;
        let a1 = ((i + 1) as f32 / segs as f32) * TAU;
        let rf = radius * 1.24;
        let o0 = center + Vec3::new(a0.cos() * rf, a0.sin() * rf, 0.003 * sign);
        let o1 = center + Vec3::new(a1.cos() * rf, a1.sin() * rf, 0.003 * sign);
        let f0 = center + Vec3::new(a0.cos() * radius, a0.sin() * radius, 0.007 * sign);
        let f1 = center + Vec3::new(a1.cos() * radius, a1.sin() * radius, 0.007 * sign);
        let cb = center + Vec3::new(0.0, 0.0, 0.003 * sign);
        let cf = center + Vec3::new(0.0, 0.0, 0.007 * sign);
        if sign > 0.0 {
            mesh.push_tri_uv(cb, o0, o1, [0.5, 0.5], [0.0, 0.0], [1.0, 0.0], STONE_LIGHT, 0.0, ROLE_FIXED, MAT_NONE);
            mesh.push_tri_uv(cf, f0, f1, [0.5, 0.5], [0.0, 0.0], [1.0, 0.0], GLASS_DARK, 0.0, ROLE_FIXED, MAT_NONE);
        } else {
            mesh.push_tri_uv(cb, o1, o0, [0.5, 0.5], [0.0, 0.0], [1.0, 0.0], STONE_LIGHT, 0.0, ROLE_FIXED, MAT_NONE);
            mesh.push_tri_uv(cf, f1, f0, [0.5, 0.5], [0.0, 0.0], [1.0, 0.0], GLASS_DARK, 0.0, ROLE_FIXED, MAT_NONE);
        }
    }
}

/// Multi-segment verdigris copper Baroque onion/bell cupola (`Welsche Haube`).
fn push_baroque_lantern_dome(mesh: &mut MeshData, base_center: Vec3, radius: f32, height: f32, color: [f32; 3]) {
    let profile: [(f32, f32); 6] = [
        (0.00, 1.00),
        (0.20, 1.18),
        (0.45, 1.06),
        (0.70, 0.68),
        (0.88, 0.34),
        (1.00, 0.24),
    ];
    for w in profile.windows(2) {
        let (t0, r0) = w[0];
        let (t1, r1) = w[1];
        mesh.push_cylinder(
            base_center + Vec3::new(0.0, t0 * height, 0.0),
            r0 * radius,
            r1 * radius,
            (t1 - t0) * height,
            8,
            color,
            0.0,
            0.0,
            ROLE_FIXED,
        );
    }
}

/// Narrow recessed Gothic lancet window facing `+X`/`-X` (`axis_z = false`) or `+Z`/`-Z` (`axis_z = true`).
fn push_lancet_window(
    mesh: &mut MeshData,
    pos: Vec3,
    axis_z: bool,
    sign: f32,
    width: f32,
    height: f32,
) {
    let frame_w = width + 0.022;
    let rect_h = height * 0.72;
    if axis_z {
        mesh.push_box(
            pos + Vec3::new(0.0, rect_h * 0.5, sign * 0.008),
            Vec3::new(frame_w, rect_h, 0.018),
            STONE_LIGHT,
            1.02,
            0.80,
            0.0,
            ROLE_FIXED,
        );
        mesh.push_box(
            pos + Vec3::new(0.0, rect_h * 0.5, sign * 0.014),
            Vec3::new(width, rect_h * 0.96, 0.014),
            GLASS_DARK,
            1.0,
            0.70,
            0.0,
            ROLE_FIXED,
        );
        // Pointed Gothic arch tip triangle.
        let zf = pos.z + sign * 0.022;
        let x0 = pos.x - width * 0.5;
        let x1 = pos.x + width * 0.5;
        let y0 = pos.y + rect_h * 0.96;
        let yt = pos.y + height;
        if sign > 0.0 {
            mesh.push_tri_uv(Vec3::new(x0, y0, zf), Vec3::new(x1, y0, zf), Vec3::new(pos.x, yt, zf), [0.0, 0.0], [1.0, 0.0], [0.5, 1.0], GLASS_DARK, 0.0, ROLE_FIXED, MAT_NONE);
        } else {
            mesh.push_tri_uv(Vec3::new(x1, y0, zf), Vec3::new(x0, y0, zf), Vec3::new(pos.x, yt, zf), [0.0, 0.0], [1.0, 0.0], [0.5, 1.0], GLASS_DARK, 0.0, ROLE_FIXED, MAT_NONE);
        }
    } else {
        mesh.push_box(
            pos + Vec3::new(sign * 0.008, rect_h * 0.5, 0.0),
            Vec3::new(0.018, rect_h, frame_w),
            STONE_LIGHT,
            1.02,
            0.80,
            0.0,
            ROLE_FIXED,
        );
        mesh.push_box(
            pos + Vec3::new(sign * 0.014, rect_h * 0.5, 0.0),
            Vec3::new(0.014, rect_h * 0.96, width),
            GLASS_DARK,
            1.0,
            0.70,
            0.0,
            ROLE_FIXED,
        );
        let xf = pos.x + sign * 0.022;
        let z0 = pos.z - width * 0.5;
        let z1 = pos.z + width * 0.5;
        let y0 = pos.y + rect_h * 0.96;
        let yt = pos.y + height;
        if sign > 0.0 {
            mesh.push_tri_uv(Vec3::new(xf, y0, z1), Vec3::new(xf, y0, z0), Vec3::new(xf, yt, pos.z), [0.0, 0.0], [1.0, 0.0], [0.5, 1.0], GLASS_DARK, 0.0, ROLE_FIXED, MAT_NONE);
        } else {
            mesh.push_tri_uv(Vec3::new(xf, y0, z0), Vec3::new(xf, y0, z1), Vec3::new(xf, yt, pos.z), [0.0, 0.0], [1.0, 0.0], [0.5, 1.0], GLASS_DARK, 0.0, ROLE_FIXED, MAT_NONE);
        }
    }
}

/// Projecting concrete balcony slab with dark side partitions and metal rail facing `±X`.
fn push_balcony_x(mesh: &mut MeshData, face_sign: f32, x_wall: f32, z_center: f32, y_floor: f32, width_z: f32) {
    let depth = 0.072;
    let xc = x_wall + face_sign * depth * 0.5;
    let x_out = x_wall + face_sign * depth;
    // Slab floor.
    mesh.push_box(
        Vec3::new(xc, y_floor + 0.012, z_center),
        Vec3::new(depth, 0.024, width_z),
        CONCRETE,
        1.04,
        0.72,
        0.0,
        ROLE_FIXED,
    );
    // Solid side privacy partitions.
    for side in [-1.0f32, 1.0f32] {
        mesh.push_box(
            Vec3::new(xc, y_floor + 0.072, z_center + side * (width_z * 0.5 - 0.006)),
            Vec3::new(depth * 0.94, 0.10, 0.012),
            CONCRETE,
            1.0,
            0.80,
            0.0,
            ROLE_FIXED,
        );
    }
    // Front railing top bar, mid bar, and posts.
    mesh.push_box(
        Vec3::new(x_out - face_sign * 0.006, y_floor + 0.108, z_center),
        Vec3::new(0.010, 0.014, width_z),
        DARK_IRON,
        1.0,
        0.8,
        0.0,
        ROLE_FIXED,
    );
    mesh.push_box(
        Vec3::new(x_out - face_sign * 0.006, y_floor + 0.064, z_center),
        Vec3::new(0.008, 0.056, width_z - 0.018),
        [0.24, 0.26, 0.28],
        0.96,
        0.78,
        0.0,
        ROLE_FIXED,
    );
}

// ---------------------------------------------------------------------------
// 1..10: Central European Buildings
// ---------------------------------------------------------------------------

/// 1. Altstadt Rowhouse: stone plinth, 3-story plaster, eaves trim, steep tiled gable roof, twin Gauben, ridge cap, brick chimney.
pub fn build_altstadt_rowhouse_mesh() -> MeshData {
    let mut m = MeshData::new();
    push_plinth(&mut m, Vec2::ZERO, Vec2::new(1.03, 1.03), 0.06);

    // 3-story classic plaster body (`mat 0`, 2 double-bay repeats x 3 floors).
    m.push_textured_box(
        Vec3::new(0.0, 0.345, 0.0),
        Vec3::new(1.0, 0.59, 1.0),
        WHITE_MUL,
        0.98,
        0.86,
        0.0,
        ROLE_WALL,
        MAT_PLASTER,
        2.0,
        3.0,
        2.0,
        MAT_NONE,
    );

    // Ground-floor stringcourse band & upper eaves cornice trim.
    m.push_box(
        Vec3::new(0.0, 0.248, 0.0),
        Vec3::new(1.028, 0.022, 1.028),
        STONE_LIGHT,
        1.04,
        0.76,
        0.0,
        ROLE_FIXED,
    );
    m.push_box(
        Vec3::new(0.0, 0.635, 0.0),
        Vec3::new(1.06, 0.032, 1.045),
        STONE_LIGHT,
        1.06,
        0.70,
        0.0,
        ROLE_FIXED,
    );

    // Street-facing entrance door on both eaves facades (`±X`).
    push_door_x(&mut m, 1.0, 0.50, 0.125, 0.04, 0.145, 0.19);
    push_door_x(&mut m, -1.0, -0.50, -0.125, 0.04, 0.145, 0.19);

    // Corner rainwater downspouts.
    for sx in [-1.0f32, 1.0f32] {
        for sz in [-1.0f32, 1.0f32] {
            m.push_box(
                Vec3::new(sx * 0.505, 0.34, sz * 0.495),
                Vec3::new(0.014, 0.60, 0.014),
                DARK_IRON,
                1.0,
                0.7,
                0.0,
                ROLE_FIXED,
            );
        }
    }

    // Steep tiled gable roof + ridge cap.
    push_gable_roof_z_capped(
        &mut m,
        Vec2::ZERO,
        0.64,
        1.02,
        0.50,
        0.50,
        WHITE_MUL,
        WHITE_MUL,
        MAT_PLASTER,
    );

    // Twin roof dormers (Gauben) on both slopes (`±X`).
    for &z in &[-0.24f32, 0.24] {
        push_dormer_x(&mut m, 1.0, 0.38, z, 0.72, 0.18, 0.135, 0.22);
        push_dormer_x(&mut m, -1.0, -0.38, z, 0.72, 0.18, 0.135, 0.22);
    }

    push_chimney(&mut m, Vec2::new(0.20, -0.22), 0.76, 1.15, 0.10, 0.12);
    m
}

/// 2. Fachwerk House: stone ground floor (`mat 0`), double overhanging jettied timbered upper stories (`mat 1`), steep tiled gable roof, chimney.
pub fn build_fachwerk_house_mesh() -> MeshData {
    let mut m = MeshData::new();
    push_plinth(&mut m, Vec2::ZERO, Vec2::new(0.96, 0.96), 0.06);

    // Ground floor (plaster/stone base).
    m.push_textured_box(
        Vec3::new(0.0, 0.165, 0.0),
        Vec3::new(0.94, 0.23, 0.94),
        [0.86, 0.84, 0.80],
        0.96,
        0.82,
        0.0,
        ROLE_WALL,
        MAT_PLASTER,
        1.0,
        1.0,
        2.0,
        MAT_NONE,
    );
    push_door_x(&mut m, 1.0, 0.47, 0.0, 0.04, 0.15, 0.19);

    // Oak jetty brackets under overhanging 1st floor.
    for i in -2..=2 {
        let off = i as f32 * 0.20;
        m.push_box(
            Vec3::new(0.49, 0.268, off),
            Vec3::new(0.065, 0.028, 0.028),
            DARK_WOOD,
            0.9,
            0.65,
            0.0,
            ROLE_FIXED,
        );
        m.push_box(
            Vec3::new(-0.49, 0.268, off),
            Vec3::new(0.065, 0.028, 0.028),
            DARK_WOOD,
            0.9,
            0.65,
            0.0,
            ROLE_FIXED,
        );
    }

    // Jettied 1st upper story (`mat 1`).
    m.push_box(
        Vec3::new(0.0, 0.285, 0.0),
        Vec3::new(1.025, 0.024, 1.025),
        DARK_WOOD,
        0.96,
        0.72,
        0.0,
        ROLE_FIXED,
    );
    m.push_textured_box(
        Vec3::new(0.0, 0.38, 0.0),
        Vec3::new(1.01, 0.19, 1.01),
        WHITE_MUL,
        1.0,
        0.88,
        0.0,
        ROLE_WALL,
        MAT_FACHWERK,
        1.0,
        1.0,
        2.0,
        MAT_NONE,
    );

    // Double-jettied 2nd upper story (`mat 1`).
    m.push_box(
        Vec3::new(0.0, 0.478, 0.0),
        Vec3::new(1.085, 0.024, 1.085),
        DARK_WOOD,
        0.96,
        0.72,
        0.0,
        ROLE_FIXED,
    );
    m.push_textured_box(
        Vec3::new(0.0, 0.57, 0.0),
        Vec3::new(1.07, 0.19, 1.07),
        WHITE_MUL,
        1.0,
        0.90,
        0.0,
        ROLE_WALL,
        MAT_FACHWERK,
        2.0,
        1.0,
        2.0,
        MAT_NONE,
    );

    // Dark timber eaves beam.
    m.push_box(
        Vec3::new(0.0, 0.665, 0.0),
        Vec3::new(1.10, 0.022, 1.10),
        DARK_WOOD,
        1.0,
        0.72,
        0.0,
        ROLE_FIXED,
    );

    // Steep tiled gable roof with authentic half-timbered gable triangles (`mat 1`).
    push_gable_roof_z_capped(
        &mut m,
        Vec2::ZERO,
        0.66,
        1.07,
        0.535,
        0.535,
        WHITE_MUL,
        WHITE_MUL,
        MAT_FACHWERK,
    );

    // Traditional central gable hoist beam & loft shutter at `+Z` peak.
    m.push_box(
        Vec3::new(0.0, 0.94, 0.585),
        Vec3::new(0.030, 0.030, 0.12),
        DARK_WOOD,
        1.0,
        0.75,
        0.0,
        ROLE_FIXED,
    );
    m.push_box(
        Vec3::new(0.0, 0.80, 0.54),
        Vec3::new(0.14, 0.16, 0.022),
        MID_WOOD,
        0.96,
        0.76,
        0.0,
        ROLE_FIXED,
    );

    // Side dormer on each slope.
    push_dormer_x(&mut m, 1.0, 0.40, -0.05, 0.74, 0.19, 0.13, 0.24);
    push_dormer_x(&mut m, -1.0, -0.40, 0.05, 0.74, 0.19, 0.13, 0.24);

    push_chimney(&mut m, Vec2::new(-0.20, 0.24), 0.80, 1.18, 0.10, 0.11);
    m
}

/// 3. Corner Townhouse: darker ground shopfront, 2 upper plastered floors, corner oriel, hipped tiled roof, corner dormers.
pub fn build_corner_townhouse_mesh() -> MeshData {
    let mut m = MeshData::new();
    push_plinth(&mut m, Vec2::ZERO, Vec2::new(1.03, 1.03), 0.06);

    // Darker stone-toned ground floor shopfront (`mat 0`).
    m.push_textured_box(
        Vec3::new(0.0, 0.16, 0.0),
        Vec3::new(1.01, 0.22, 1.01),
        [0.58, 0.56, 0.53],
        0.98,
        0.82,
        0.0,
        ROLE_WALL,
        MAT_PLASTER,
        2.0,
        1.0,
        2.0,
        MAT_NONE,
    );

    // Dark recessed corner shop display windows & fascia cornice.
    for &z in &[-0.22f32, 0.18] {
        m.push_box(
            Vec3::new(0.512, 0.14, z),
            Vec3::new(0.018, 0.145, 0.22),
            DARK_IRON,
            0.95,
            0.75,
            0.0,
            ROLE_FIXED,
        );
        m.push_box(
            Vec3::new(0.520, 0.14, z),
            Vec3::new(0.008, 0.125, 0.195),
            GLASS_DARK,
            1.0,
            0.75,
            0.0,
            ROLE_FIXED,
        );
    }
    m.push_box(
        Vec3::new(0.18, 0.14, 0.512),
        Vec3::new(0.24, 0.145, 0.018),
        DARK_IRON,
        0.95,
        0.75,
        0.0,
        ROLE_FIXED,
    );
    m.push_box(
        Vec3::new(0.18, 0.14, 0.520),
        Vec3::new(0.215, 0.125, 0.008),
        GLASS_DARK,
        1.0,
        0.75,
        0.0,
        ROLE_FIXED,
    );
    push_door_z(&mut m, 1.0, 0.505, -0.22, 0.04, 0.16, 0.185);

    // Ground-floor awning ledge / shopfront frieze.
    m.push_box(
        Vec3::new(0.0, 0.272, 0.0),
        Vec3::new(1.055, 0.028, 1.055),
        STONE_LIGHT,
        1.05,
        0.72,
        0.0,
        ROLE_FIXED,
    );

    // 2 upper plastered floors (`mat 0`).
    m.push_textured_box(
        Vec3::new(0.0, 0.48, 0.0),
        Vec3::new(1.0, 0.42, 1.0),
        WHITE_MUL,
        0.98,
        0.88,
        0.0,
        ROLE_WALL,
        MAT_PLASTER,
        2.0,
        2.0,
        2.0,
        MAT_NONE,
    );

    // Decorative corner Erker (bay turret) on `+X, +Z` corner with copper cone cap.
    let erker_c = Vec3::new(0.49, 0.49, 0.49);
    push_capped_cylinder(
        &mut m,
        Vec3::new(erker_c.x, 0.285, erker_c.z),
        0.135,
        0.140,
        0.415,
        8,
        [0.94, 0.92, 0.88],
        STONE_LIGHT,
        ROLE_WALL,
        MAT_NONE,
        1.0,
    );
    m.push_cone(
        Vec3::new(erker_c.x, 0.70, erker_c.z),
        0.165,
        0.24,
        8,
        COPPER_PATINA,
        0.0,
        0.0,
        ROLE_FIXED,
        MAT_NONE,
    );
    push_capped_cylinder(
        &mut m,
        Vec3::new(erker_c.x, 0.935, erker_c.z),
        0.014,
        0.004,
        0.06,
        6,
        GOLD_BRASS,
        GOLD_BRASS,
        ROLE_FIXED,
        MAT_NONE,
        1.0,
    );

    // Projecting eaves cornice.
    m.push_box(
        Vec3::new(0.0, 0.692, 0.0),
        Vec3::new(1.06, 0.032, 1.06),
        STONE_LIGHT,
        1.06,
        0.70,
        0.0,
        ROLE_FIXED,
    );

    // Hipped tiled roof + ridge cap.
    m.push_hipped_roof(Vec2::ZERO, 0.695, 0.99, 0.50, 0.50, 0.34, WHITE_MUL);
    m.push_box(
        Vec3::new(0.0, 0.998, 0.0),
        Vec3::new(0.044, 0.028, 0.36),
        [0.78, 0.76, 0.74],
        1.05,
        0.72,
        0.0,
        ROLE_ROOF,
    );

    // Corner & side dormers.
    push_dormer_z(&mut m, 1.0, 0.36, -0.02, 0.75, 0.22, 0.145, 0.24);
    push_dormer_x(&mut m, 1.0, 0.36, -0.06, 0.75, 0.20, 0.135, 0.24);
    push_dormer_x(&mut m, -1.0, -0.36, 0.0, 0.75, 0.20, 0.135, 0.24);

    push_chimney(&mut m, Vec2::new(-0.26, -0.22), 0.78, 1.08, 0.095, 0.105);
    push_chimney(&mut m, Vec2::new(0.22, 0.20), 0.78, 1.08, 0.09, 0.095);
    m
}

/// 4. Rathaus: grand Central European town hall with stone base & steps, 3-story ornate facade, stepped Renaissance gables, tiled roof, octagonal clock cupola + copper-green lantern spire.
pub fn build_rathaus_mesh() -> MeshData {
    let mut m = MeshData::new();
    push_plinth(&mut m, Vec2::ZERO, Vec2::new(1.06, 1.05), 0.07);

    // Broad front ceremonial stone entrance steps (`+Z`).
    for s in 0..3 {
        let sf = s as f32;
        m.push_box(
            Vec3::new(0.0, 0.055 - sf * 0.022, 0.545 + sf * 0.028),
            Vec3::new(0.36 + sf * 0.04, 0.040, 0.065),
            STONE_LIGHT,
            1.05,
            0.72,
            0.0,
            ROLE_FIXED,
        );
    }

    // Rusticated darker ground-floor base story (`mat 0`).
    m.push_textured_box(
        Vec3::new(0.0, 0.155, 0.0),
        Vec3::new(1.0, 0.18, 1.0),
        [0.74, 0.72, 0.68],
        0.98,
        0.84,
        0.0,
        ROLE_WALL,
        MAT_PLASTER,
        3.0,
        1.0,
        3.0,
        MAT_NONE,
    );
    // Horizontal belt cornice above ground floor.
    m.push_box(
        Vec3::new(0.0, 0.248, 0.0),
        Vec3::new(1.036, 0.024, 1.036),
        STONE_LIGHT,
        1.04,
        0.74,
        0.0,
        ROLE_FIXED,
    );

    // Grand central arched stone portal on `+Z`.
    push_door_z(&mut m, 1.0, 0.502, 0.0, 0.06, 0.19, 0.18);
    m.push_box(
        Vec3::new(0.0, 0.258, 0.525),
        Vec3::new(0.28, 0.028, 0.058),
        STONE_LIGHT,
        1.06,
        0.76,
        0.0,
        ROLE_FIXED,
    );
    // Side portal on `+X`.
    push_door_x(&mut m, 1.0, 0.502, 0.0, 0.06, 0.16, 0.17);

    // 2 upper ornate plastered stories (`mat 0`).
    m.push_textured_box(
        Vec3::new(0.0, 0.415, 0.0),
        Vec3::new(0.99, 0.34, 0.99),
        WHITE_MUL,
        1.0,
        0.88,
        0.0,
        ROLE_WALL,
        MAT_PLASTER,
        3.0,
        2.0,
        3.0,
        MAT_NONE,
    );

    // Stone corner quoins / pilasters framing all 4 corners.
    for sx in [-1.0f32, 1.0f32] {
        for sz in [-1.0f32, 1.0f32] {
            m.push_box(
                Vec3::new(sx * 0.495, 0.32, sz * 0.495),
                Vec3::new(0.055, 0.53, 0.055),
                STONE_LIGHT,
                1.04,
                0.78,
                0.0,
                ROLE_FIXED,
            );
        }
    }

    // Ornate projecting eaves cornice.
    m.push_box(
        Vec3::new(0.0, 0.585, 0.0),
        Vec3::new(1.06, 0.036, 1.06),
        STONE_LIGHT,
        1.08,
        0.68,
        0.0,
        ROLE_FIXED,
    );

    // Steep tiled main roof (`mat 2`).
    push_gable_roof_z_capped(
        &mut m,
        Vec2::ZERO,
        0.585,
        0.88,
        0.495,
        0.495,
        WHITE_MUL,
        WHITE_MUL,
        MAT_PLASTER,
    );

    // Grand stepped Renaissance gables (`Treppengiebel`) on front `+Z` and rear `-Z`, shielding the roof overhang.
    push_stepped_gable_z(&mut m, 0.518, 0.585, 0.94, 0.51, 0.072, 5);
    push_stepped_gable_z(&mut m, -0.518, 0.585, 0.94, 0.51, 0.072, 5);

    // Twin roof dormers flanking center on `±X` slopes.
    for &z in &[-0.28f32, 0.28] {
        push_dormer_x(&mut m, 1.0, 0.36, z, 0.65, 0.14, 0.115, 0.22);
        push_dormer_x(&mut m, -1.0, -0.36, z, 0.65, 0.14, 0.115, 0.22);
    }
    // Small side cross-gable frontispiece centered on `±X`.
    push_gable_roof_x(
        &mut m,
        Vec2::ZERO,
        0.585,
        0.84,
        0.515,
        0.16,
        0.02,
        0.03,
        WHITE_MUL,
        [0.95, 0.93, 0.89],
        MAT_NONE,
        1.0,
        1.0,
    );

    // Square clock tower base rising out of the central ridge.
    m.push_box(
        Vec3::new(0.0, 0.865, 0.0),
        Vec3::new(0.24, 0.22, 0.24),
        [0.94, 0.92, 0.88],
        1.02,
        0.80,
        0.0,
        ROLE_WALL,
    );
    m.push_box(
        Vec3::new(0.0, 0.980, 0.0),
        Vec3::new(0.275, 0.026, 0.275),
        STONE_LIGHT,
        1.08,
        0.72,
        0.0,
        ROLE_FIXED,
    );
    // 4 ivory clock dials.
    push_clock_dial(&mut m, Vec3::new(0.0, 0.915, 0.12), true, 1.0, 0.068);
    push_clock_dial(&mut m, Vec3::new(0.0, 0.915, -0.12), true, -1.0, 0.068);
    push_clock_dial(&mut m, Vec3::new(0.12, 0.915, 0.0), false, 1.0, 0.068);
    push_clock_dial(&mut m, Vec3::new(-0.12, 0.915, 0.0), false, -1.0, 0.068);

    // Octagonal cupola belfry lantern.
    push_capped_cylinder(
        &mut m,
        Vec3::new(0.0, 0.99, 0.0),
        0.105,
        0.102,
        0.125,
        8,
        STONE_LIGHT,
        STONE_LIGHT,
        ROLE_FIXED,
        MAT_NONE,
        1.0,
    );
    // Dark recessed acoustic belfry windows around octagon.
    for i in 0..8 {
        let a = (i as f32 / 8.0) * TAU + PI / 8.0;
        let p = Vec3::new(a.cos() * 0.098, 1.055, a.sin() * 0.098);
        m.push_box(p, Vec3::new(0.032, 0.072, 0.032), GLASS_DARK, 0.9, 0.7, 0.0, ROLE_FIXED);
    }
    push_capped_cylinder(
        &mut m,
        Vec3::new(0.0, 1.11, 0.0),
        0.122,
        0.128,
        0.020,
        8,
        STONE_LIGHT,
        STONE_LIGHT,
        ROLE_FIXED,
        MAT_NONE,
        1.0,
    );

    // Copper-green Baroque cupola + open upper lantern + spire needle!
    push_baroque_lantern_dome(&mut m, Vec3::new(0.0, 1.125, 0.0), 0.118, 0.145, COPPER_PATINA);
    push_capped_cylinder(
        &mut m,
        Vec3::new(0.0, 1.265, 0.0),
        0.038,
        0.036,
        0.055,
        8,
        DARK_IRON,
        COPPER_PATINA,
        ROLE_FIXED,
        MAT_NONE,
        1.0,
    );
    m.push_cone(
        Vec3::new(0.0, 1.318, 0.0),
        0.048,
        0.125,
        8,
        COPPER_PATINA,
        0.0,
        0.0,
        ROLE_FIXED,
        MAT_NONE,
    );
    push_capped_cylinder(
        &mut m,
        Vec3::new(0.0, 1.438, 0.0),
        0.015,
        0.004,
        0.052,
        6,
        GOLD_BRASS,
        GOLD_BRASS,
        ROLE_FIXED,
        MAT_NONE,
        1.0,
    );
    m
}

/// 5. Suburban House: L-shaped German Einfamilienhaus with 2-story gabled house, attached lower garage wing with dark door, porch overhang, chimney.
pub fn build_suburban_house_mesh() -> MeshData {
    let mut m = MeshData::new();
    // Deep stone plinths under both L-shaped footprint wings.
    push_plinth(&mut m, Vec2::new(-0.10, -0.06), Vec2::new(0.75, 0.89), 0.06);
    push_plinth(&mut m, Vec2::new(0.32, 0.18), Vec2::new(0.45, 0.44), 0.05);

    // Main 2-story gabled house (`mat 0`).
    m.push_textured_box(
        Vec3::new(-0.10, 0.325, -0.06),
        Vec3::new(0.72, 0.55, 0.86),
        WHITE_MUL,
        1.0,
        0.88,
        0.0,
        ROLE_WALL,
        MAT_PLASTER,
        1.0,
        2.0,
        2.0,
        MAT_NONE,
    );
    // Eaves trim strip.
    m.push_box(
        Vec3::new(-0.10, 0.595, -0.06),
        Vec3::new(0.755, 0.024, 0.895),
        TRIM_WHITE,
        1.04,
        0.78,
        0.0,
        ROLE_FIXED,
    );
    push_gable_roof_z_capped(
        &mut m,
        Vec2::new(-0.10, -0.06),
        0.60,
        1.00,
        0.36,
        0.43,
        WHITE_MUL,
        WHITE_MUL,
        MAT_PLASTER,
    );

    // Attached lower garage wing (`+X, +Z` side).
    m.push_box(
        Vec3::new(0.32, 0.22, 0.18),
        Vec3::new(0.42, 0.36, 0.42),
        [0.95, 0.94, 0.91],
        1.0,
        0.86,
        0.0,
        ROLE_WALL,
    );
    // Dark ribbed garage door facing `+X`.
    m.push_box(
        Vec3::new(0.532, 0.175, 0.18),
        Vec3::new(0.018, 0.27, 0.31),
        TRIM_WHITE,
        1.0,
        0.85,
        0.0,
        ROLE_FIXED,
    );
    m.push_box(
        Vec3::new(0.540, 0.17, 0.18),
        Vec3::new(0.012, 0.245, 0.275),
        [0.09, 0.095, 0.105],
        0.95,
        0.70,
        0.0,
        ROLE_FIXED,
    );
    for r in 0..4 {
        m.push_box(
            Vec3::new(0.547, 0.08 + r as f32 * 0.06, 0.18),
            Vec3::new(0.006, 0.010, 0.27),
            [0.045, 0.048, 0.055],
            1.0,
            1.0,
            0.0,
            ROLE_FIXED,
        );
    }

    // Sloped lean-to tiled roof over garage wing.
    let g0 = Vec3::new(0.24, 0.50, -0.05);
    let g1 = Vec3::new(0.24, 0.50, 0.43);
    let g2 = Vec3::new(0.57, 0.39, 0.43);
    let g3 = Vec3::new(0.57, 0.39, -0.05);
    m.push_quad_uv(g0, g1, g2, g3, [0.0, 1.0], [1.4, 1.0], [1.4, 0.0], [0.0, 0.0], WHITE_MUL, 0.0, ROLE_ROOF, MAT_ROOF);
    // Garage roof fascia lip & triangular side cheeks.
    m.push_box(
        Vec3::new(0.568, 0.382, 0.19),
        Vec3::new(0.022, 0.032, 0.49),
        TRIM_WHITE,
        1.0,
        0.72,
        0.0,
        ROLE_FIXED,
    );
    m.push_tri_uv(
        Vec3::new(0.26, 0.39, 0.39),
        Vec3::new(0.53, 0.39, 0.39),
        Vec3::new(0.26, 0.49, 0.39),
        [0.0, 0.0],
        [1.0, 0.0],
        [0.0, 1.0],
        [0.95, 0.94, 0.91],
        0.0,
        ROLE_WALL,
        MAT_NONE,
    );
    m.push_tri_uv(
        Vec3::new(0.53, 0.39, -0.03),
        Vec3::new(0.26, 0.39, -0.03),
        Vec3::new(0.26, 0.49, -0.03),
        [0.0, 0.0],
        [1.0, 0.0],
        [0.0, 1.0],
        [0.95, 0.94, 0.91],
        0.0,
        ROLE_WALL,
        MAT_NONE,
    );

    // Covered front porch overhang & entrance door in the inner L elbow (`+X, -Z`).
    push_door_x(&mut m, 1.0, 0.26, -0.24, 0.05, 0.145, 0.22);
    m.push_box(
        Vec3::new(0.35, 0.025, -0.24),
        Vec3::new(0.22, 0.075, 0.28),
        STONE_LIGHT,
        1.02,
        0.76,
        0.0,
        ROLE_FIXED,
    );
    for &pz in &[-0.36f32, -0.12] {
        m.push_box(
            Vec3::new(0.435, 0.185, pz),
            Vec3::new(0.028, 0.26, 0.028),
            DARK_WOOD,
            0.96,
            0.78,
            0.0,
            ROLE_FIXED,
        );
    }
    m.push_quad_uv(
        Vec3::new(0.25, 0.355, -0.39),
        Vec3::new(0.25, 0.355, -0.09),
        Vec3::new(0.47, 0.305, -0.09),
        Vec3::new(0.47, 0.305, -0.39),
        [0.0, 0.8],
        [1.0, 0.8],
        [1.0, 0.0],
        [0.0, 0.0],
        WHITE_MUL,
        0.0,
        ROLE_ROOF,
        MAT_ROOF,
    );
    m.push_box(
        Vec3::new(0.468, 0.30, -0.24),
        Vec3::new(0.018, 0.026, 0.30),
        DARK_WOOD,
        0.95,
        0.75,
        0.0,
        ROLE_FIXED,
    );

    push_chimney(&mut m, Vec2::new(-0.24, -0.26), 0.78, 1.11, 0.095, 0.105);
    m
}

/// 6. Plattenbau Block: 4-story elongated panel block (`mat 3`), recessed stairwell bay, projecting concrete balcony slabs, parapet lip, rooftop elevator penthouse.
pub fn build_plattenbau_mesh() -> MeshData {
    let mut m = MeshData::new();
    push_plinth(&mut m, Vec2::ZERO, Vec2::new(1.03, 1.01), 0.06);

    // Split into left & right 4-story apartment wings flanking a recessed central stairwell core!
    for &zc in &[-0.285f32, 0.285] {
        // Textured long sides (`±X`) use `mat 3`; ends use clean precast concrete to avoid stretched windows.
        let half_x = 0.50;
        let z0 = zc - 0.215;
        let z1 = zc + 0.215;
        let y0 = 0.05;
        let y1 = 0.93;

        // `+X` and `-X` facade panels (`mat 3`: 2 bay pairs x 4 stories per wing).
        m.push_quad_uv(
            Vec3::new(half_x, y0, z1),
            Vec3::new(half_x, y0, z0),
            Vec3::new(half_x, y1, z0),
            Vec3::new(half_x, y1, z1),
            [0.0, 0.0],
            [2.0, 0.0],
            [2.0, 4.0],
            [0.0, 4.0],
            WHITE_MUL,
            0.0,
            ROLE_WALL,
            MAT_PLATTENBAU,
        );
        m.push_quad_uv(
            Vec3::new(-half_x, y0, z0),
            Vec3::new(-half_x, y0, z1),
            Vec3::new(-half_x, y1, z1),
            Vec3::new(-half_x, y1, z0),
            [0.0, 0.0],
            [2.0, 0.0],
            [2.0, 4.0],
            [0.0, 4.0],
            WHITE_MUL,
            0.0,
            ROLE_WALL,
            MAT_PLATTENBAU,
        );
        // Inner stairwell-facing return cheeks & outer precast gable ends.
        let inner_z = if zc < 0.0 { z1 } else { z0 };
        let outer_z = if zc < 0.0 { z0 } else { z1 };
        let sign_out = if zc < 0.0 { -1.0 } else { 1.0 };
        m.push_box(
            Vec3::new(0.0, (y0 + y1) * 0.5, inner_z - sign_out * 0.002),
            Vec3::new(1.0, y1 - y0, 0.014),
            [0.72, 0.73, 0.72],
            0.94,
            0.78,
            0.0,
            ROLE_WALL,
        );
        m.push_box(
            Vec3::new(0.0, (y0 + y1) * 0.5, outer_z),
            Vec3::new(1.0, y1 - y0, 0.016),
            [0.78, 0.79, 0.78],
            0.98,
            0.80,
            0.0,
            ROLE_WALL,
        );
        // Precast concrete panel vertical expansion seams on blank end wall.
        for &sx in &[-0.25f32, 0.0, 0.25] {
            m.push_box(
                Vec3::new(sx, (y0 + y1) * 0.5, outer_z + sign_out * 0.009),
                Vec3::new(0.018, y1 - y0, 0.006),
                CONCRETE_DARK,
                1.0,
                1.0,
                0.0,
                ROLE_FIXED,
            );
        }
        // Horizontal floor-slab joint lines on end wall.
        for fl in 1..=3 {
            let fy = y0 + (fl as f32) * 0.22;
            m.push_box(
                Vec3::new(0.0, fy, outer_z + sign_out * 0.009),
                Vec3::new(1.0, 0.010, 0.006),
                CONCRETE_DARK,
                1.0,
                1.0,
                0.0,
                ROLE_FIXED,
            );
        }
    }

    // Recessed central stairwell bay (`z in [-0.07, 0.07]`).
    m.push_box(
        Vec3::new(0.0, 0.49, 0.0),
        Vec3::new(0.88, 0.88, 0.145),
        [0.64, 0.66, 0.68],
        0.96,
        0.74,
        0.0,
        ROLE_WALL,
    );
    for sign in [-1.0f32, 1.0f32] {
        // Vertical glazed stairwell window strip.
        m.push_box(
            Vec3::new(sign * 0.445, 0.54, 0.0),
            Vec3::new(0.014, 0.66, 0.088),
            GLASS_DARK,
            1.0,
            0.78,
            0.0,
            ROLE_FIXED,
        );
        // Horizontal floor landing bars crossing stairwell glass.
        for fl in 0..3 {
            m.push_box(
                Vec3::new(sign * 0.452, 0.30 + fl as f32 * 0.21, 0.0),
                Vec3::new(0.012, 0.022, 0.098),
                CONCRETE,
                1.0,
                0.8,
                0.0,
                ROLE_FIXED,
            );
        }
        // Entrance door & projecting concrete weather hood at ground level.
        m.push_box(
            Vec3::new(sign * 0.45, 0.125, 0.0),
            Vec3::new(0.022, 0.16, 0.09),
            DARK_IRON,
            0.9,
            0.7,
            0.0,
            ROLE_FIXED,
        );
        m.push_box(
            Vec3::new(sign * 0.51, 0.222, 0.0),
            Vec3::new(0.14, 0.020, 0.135),
            CONCRETE,
            1.05,
            0.72,
            0.0,
            ROLE_FIXED,
        );
    }

    // Projecting concrete balconies across floors 2, 3, 4 on both long facades (`±X`).
    for &bz in &[-0.36f32, -0.17, 0.17, 0.36] {
        for fl in 1..=3 {
            let fy = 0.05 + fl as f32 * 0.22;
            push_balcony_x(&mut m, 1.0, 0.50, bz, fy, 0.105);
            push_balcony_x(&mut m, -1.0, -0.50, bz, fy, 0.105);
        }
    }

    // Flat tar-gravel roof membrane + raised concrete parapet lip.
    m.push_box(
        Vec3::new(0.0, 0.925, 0.0),
        Vec3::new(0.98, 0.020, 0.98),
        ROOF_TAR,
        1.0,
        0.8,
        0.0,
        ROLE_ROOF,
    );
    // 4 parapet walls around roof perimeter.
    m.push_box(Vec3::new(0.485, 0.962, 0.0), Vec3::new(0.036, 0.068, 1.01), CONCRETE, 1.04, 0.78, 0.0, ROLE_FIXED);
    m.push_box(Vec3::new(-0.485, 0.962, 0.0), Vec3::new(0.036, 0.068, 1.01), CONCRETE, 1.04, 0.78, 0.0, ROLE_FIXED);
    m.push_box(Vec3::new(0.0, 0.962, 0.492), Vec3::new(1.01, 0.068, 0.024), CONCRETE, 1.04, 0.78, 0.0, ROLE_FIXED);
    m.push_box(Vec3::new(0.0, 0.962, -0.492), Vec3::new(1.01, 0.068, 0.024), CONCRETE, 1.04, 0.78, 0.0, ROLE_FIXED);

    // Rooftop elevator penthouse / stairwell bulkhead + twin vents.
    m.push_box(
        Vec3::new(0.0, 1.015, 0.0),
        Vec3::new(0.44, 0.17, 0.16),
        CONCRETE,
        1.0,
        0.80,
        0.0,
        ROLE_FIXED,
    );
    m.push_box(
        Vec3::new(0.0, 1.106, 0.0),
        Vec3::new(0.47, 0.018, 0.18),
        CONCRETE_DARK,
        1.02,
        0.75,
        0.0,
        ROLE_FIXED,
    );
    for &vz in &[-0.26f32, 0.26] {
        push_capped_cylinder(
            &mut m,
            Vec3::new(-0.18, 0.935, vz),
            0.032,
            0.032,
            0.065,
            8,
            STEEL_GALV,
            CONCRETE_DARK,
            ROLE_FIXED,
            MAT_NONE,
            1.0,
        );
    }
    m
}

/// 7. Farmhouse & Barn: L-shaped German Hof with half-timbered farmhouse, longer barn with wide dark double barn doors, pitched tiled roofs, small cylindrical feed silo.
pub fn build_farmhouse_barn_mesh() -> MeshData {
    let mut m = MeshData::new();
    // Deep stone plinths under barn wing and farmhouse wing.
    push_plinth(&mut m, Vec2::new(-0.20, 0.07), Vec2::new(0.50, 0.88), 0.06);
    push_plinth(&mut m, Vec2::new(0.14, -0.30), Vec2::new(0.68, 0.40), 0.06);

    // Longer Barn running along Z (`mat 1`).
    m.push_textured_box(
        Vec3::new(-0.20, 0.31, 0.07),
        Vec3::new(0.48, 0.52, 0.86),
        WHITE_MUL,
        1.0,
        0.86,
        0.0,
        ROLE_WALL,
        MAT_FACHWERK,
        1.0,
        1.0,
        3.0,
        MAT_NONE,
    );
    push_gable_roof_z_capped(
        &mut m,
        Vec2::new(-0.20, 0.07),
        0.56,
        0.96,
        0.24,
        0.43,
        WHITE_MUL,
        WHITE_MUL,
        MAT_FACHWERK,
    );

    // Wide dark timber double barn doors (Scheunentor) on courtyard-facing `+X` wall.
    m.push_box(
        Vec3::new(0.044, 0.25, 0.14),
        Vec3::new(0.022, 0.40, 0.30),
        MID_WOOD,
        0.96,
        0.74,
        0.0,
        ROLE_FIXED,
    );
    m.push_box(
        Vec3::new(0.052, 0.245, 0.14),
        Vec3::new(0.014, 0.37, 0.265),
        DARK_WOOD,
        0.95,
        0.72,
        0.0,
        ROLE_FIXED,
    );
    // Center seam + horizontal strap hinges.
    m.push_box(
        Vec3::new(0.061, 0.245, 0.14),
        Vec3::new(0.008, 0.37, 0.014),
        DARK_IRON,
        1.0,
        1.0,
        0.0,
        ROLE_FIXED,
    );
    for &hy in &[0.14f32, 0.34] {
        m.push_box(
            Vec3::new(0.060, hy, 0.14),
            Vec3::new(0.008, 0.018, 0.265),
            MID_WOOD,
            1.0,
            0.85,
            0.0,
            ROLE_FIXED,
        );
    }
    // Hayloft shutter door on `+Z` barn gable.
    m.push_box(
        Vec3::new(-0.20, 0.70, 0.506),
        Vec3::new(0.14, 0.18, 0.018),
        DARK_WOOD,
        0.95,
        0.75,
        0.0,
        ROLE_FIXED,
    );

    // Half-timbered 2-story Farmhouse wing running along X at `-Z` (`mat 1`).
    m.push_textured_box(
        Vec3::new(0.16, 0.33, -0.30),
        Vec3::new(0.64, 0.56, 0.38),
        WHITE_MUL,
        1.0,
        0.88,
        0.0,
        ROLE_WALL,
        MAT_FACHWERK,
        2.0,
        2.0,
        1.0,
        MAT_NONE,
    );
    push_gable_roof_x(
        &mut m,
        Vec2::new(0.16, -0.30),
        0.60,
        1.02,
        0.32,
        0.19,
        0.055,
        0.05,
        WHITE_MUL,
        WHITE_MUL,
        MAT_FACHWERK,
        2.0,
        1.4,
    );
    push_door_z(&mut m, 1.0, -0.11, 0.22, 0.05, 0.11, 0.20);
    push_chimney(&mut m, Vec2::new(0.28, -0.30), 0.84, 1.18, 0.085, 0.095);

    // Small cylindrical feed silo nestled in the inner corner of the L!
    push_plinth(&mut m, Vec2::new(0.25, 0.10), Vec2::new(0.24, 0.24), 0.06);
    push_capped_cylinder(
        &mut m,
        Vec3::new(0.25, 0.05, 0.10),
        0.115,
        0.115,
        0.94,
        12,
        CONCRETE,
        STEEL_GALV,
        ROLE_FIXED,
        MAT_NONE,
        1.0,
    );
    for ring in 0..4 {
        let ry = 0.24 + ring as f32 * 0.22;
        m.push_cylinder(
            Vec3::new(0.25, ry, 0.10),
            0.121,
            0.121,
            0.018,
            12,
            DARK_IRON,
            0.0,
            0.0,
            ROLE_FIXED,
        );
    }
    m.push_cone(
        Vec3::new(0.25, 0.99, 0.10),
        0.126,
        0.17,
        12,
        STEEL_GALV,
        0.0,
        0.0,
        ROLE_FIXED,
        MAT_NONE,
    );
    // Vertical silo chute pipe.
    m.push_box(
        Vec3::new(0.128, 0.50, 0.10),
        Vec3::new(0.036, 0.88, 0.044),
        STEEL_GALV,
        1.0,
        0.78,
        0.0,
        ROLE_FIXED,
    );
    m
}

/// 8. Church: Gothic nave, cross transept, polygonal apse, buttressed tall clocktower, slender octagonal slate/copper spire.
pub fn build_church_mesh() -> MeshData {
    let mut m = MeshData::new();
    // Foundations for nave, transept, tower, and apse.
    push_plinth(&mut m, Vec2::new(0.0, 0.02), Vec2::new(0.56, 0.66), 0.04);
    push_plinth(&mut m, Vec2::new(0.0, 0.12), Vec2::new(0.96, 0.28), 0.04);
    push_plinth(&mut m, Vec2::new(0.0, -0.34), Vec2::new(0.36, 0.34), 0.04);
    push_capped_cylinder(
        &mut m,
        Vec3::new(0.0, -0.45, 0.34),
        0.245,
        0.245,
        0.49,
        8,
        STONE_PLINTH,
        STONE_PLINTH,
        ROLE_FIXED,
        MAT_NONE,
        1.0,
    );

    // Main Gothic nave.
    m.push_box(
        Vec3::new(0.0, 0.155, 0.02),
        Vec3::new(0.52, 0.25, 0.64),
        [0.95, 0.93, 0.88],
        1.0,
        0.82,
        0.0,
        ROLE_WALL,
    );
    push_gable_roof_z_capped(
        &mut m,
        Vec2::new(0.0, 0.02),
        0.275,
        0.445,
        0.26,
        0.32,
        WHITE_MUL,
        [0.95, 0.93, 0.88],
        MAT_NONE,
    );

    // Stepped nave buttresses & tall lancet stained-glass windows along both `±X` walls.
    for &bz in &[-0.22f32, -0.06, 0.28] {
        for sign in [-1.0f32, 1.0f32] {
            push_tapered_prism(
                &mut m,
                Vec2::new(sign * 0.29, bz),
                -0.45,
                0.26,
                Vec2::new(0.095, 0.055),
                Vec2::new(0.045, 0.048),
                STONE_LIGHT,
                1.04,
                0.72,
                ROLE_FIXED,
            );
        }
    }
    for &wz in &[-0.14f32, -0.01, 0.22] {
        push_lancet_window(&mut m, Vec3::new(0.26, 0.08, wz), false, 1.0, 0.055, 0.155);
        push_lancet_window(&mut m, Vec3::new(-0.26, 0.08, wz), false, -1.0, 0.055, 0.155);
    }

    // Cross transept.
    m.push_box(
        Vec3::new(0.0, 0.15, 0.12),
        Vec3::new(0.94, 0.24, 0.25),
        [0.95, 0.93, 0.88],
        1.0,
        0.82,
        0.0,
        ROLE_WALL,
    );
    push_gable_roof_x(
        &mut m,
        Vec2::new(0.0, 0.12),
        0.265,
        0.425,
        0.47,
        0.125,
        0.03,
        0.04,
        WHITE_MUL,
        [0.95, 0.93, 0.88],
        MAT_NONE,
        2.0,
        1.4,
    );
    for sign in [-1.0f32, 1.0f32] {
        push_lancet_window(&mut m, Vec3::new(sign * 0.47, 0.08, 0.12), false, sign, 0.072, 0.165);
        for &cz in &[0.00f32, 0.24] {
            push_tapered_prism(
                &mut m,
                Vec2::new(sign * 0.48, cz),
                -0.45,
                0.255,
                Vec2::new(0.075, 0.055),
                Vec2::new(0.040, 0.045),
                STONE_LIGHT,
                1.04,
                0.72,
                ROLE_FIXED,
            );
        }
    }

    // Polygonal apse (chancel) at `+Z`.
    push_capped_cylinder(
        &mut m,
        Vec3::new(0.0, 0.03, 0.34),
        0.225,
        0.225,
        0.23,
        8,
        [0.95, 0.93, 0.88],
        STONE_LIGHT,
        ROLE_WALL,
        MAT_NONE,
        1.0,
    );
    m.push_cone(
        Vec3::new(0.0, 0.255, 0.34),
        0.255,
        0.165,
        8,
        WHITE_MUL,
        0.0,
        0.0,
        ROLE_ROOF,
        MAT_ROOF,
    );
    // Apse tall lancet windows.
    push_lancet_window(&mut m, Vec3::new(0.0, 0.08, 0.562), true, 1.0, 0.055, 0.145);

    // Tall buttressed clocktower at `-Z` front.
    m.push_box(
        Vec3::new(0.0, 0.335, -0.34),
        Vec3::new(0.32, 0.61, 0.30),
        [0.95, 0.93, 0.88],
        1.0,
        0.80,
        0.0,
        ROLE_WALL,
    );
    // 4 stepped corner tower buttresses.
    for sx in [-1.0f32, 1.0f32] {
        for sz in [-1.0f32, 1.0f32] {
            push_tapered_prism(
                &mut m,
                Vec2::new(sx * 0.165, -0.34 + sz * 0.155),
                -0.45,
                0.50,
                Vec2::new(0.095, 0.095),
                Vec2::new(0.045, 0.045),
                STONE_LIGHT,
                1.05,
                0.70,
                ROLE_FIXED,
            );
        }
    }
    // Tower horizontal stone stringcourses & crenellated cornice parapet.
    for &sy in &[0.27f32, 0.45] {
        m.push_box(
            Vec3::new(0.0, sy, -0.34),
            Vec3::new(0.355, 0.018, 0.335),
            STONE_LIGHT,
            1.05,
            0.78,
            0.0,
            ROLE_FIXED,
        );
    }
    m.push_box(
        Vec3::new(0.0, 0.635, -0.34),
        Vec3::new(0.37, 0.032, 0.35),
        STONE_LIGHT,
        1.08,
        0.70,
        0.0,
        ROLE_FIXED,
    );
    // Corner pinnacle spirelets at tower parapet.
    for sx in [-1.0f32, 1.0f32] {
        for sz in [-1.0f32, 1.0f32] {
            m.push_cone(
                Vec3::new(sx * 0.165, 0.65, -0.34 + sz * 0.155),
                0.026,
                0.095,
                4,
                STONE_LIGHT,
                0.0,
                0.0,
                ROLE_FIXED,
                MAT_NONE,
            );
        }
    }

    // West entrance portal & rose window (`-Z`).
    push_door_z(&mut m, -1.0, -0.492, 0.0, 0.035, 0.125, 0.145);
    push_clock_dial_like_window(&mut m, Vec3::new(0.0, 0.225, -0.492), -1.0, 0.048);

    // 4 ivory clock dials on the tower middle stage.
    push_clock_dial(&mut m, Vec3::new(0.0, 0.38, -0.492), true, -1.0, 0.068);
    push_clock_dial(&mut m, Vec3::new(0.0, 0.38, -0.188), true, 1.0, 0.068);
    push_clock_dial(&mut m, Vec3::new(0.162, 0.38, -0.34), false, 1.0, 0.068);
    push_clock_dial(&mut m, Vec3::new(-0.162, 0.38, -0.34), false, -1.0, 0.068);

    // Dark louvered belfry sound-arch openings near tower top.
    for sign in [-1.0f32, 1.0f32] {
        push_lancet_window(&mut m, Vec3::new(0.0, 0.48, -0.34 + sign * 0.152), true, sign, 0.088, 0.125);
        push_lancet_window(&mut m, Vec3::new(sign * 0.162, 0.48, -0.34), false, sign, 0.088, 0.125);
    }

    // Slender octagonal slate/copper spire + gilded cross finial.
    m.push_cone(
        Vec3::new(0.0, 0.645, -0.34),
        0.162,
        0.415,
        8,
        SLATE_COPPER,
        0.0,
        0.0,
        ROLE_FIXED,
        MAT_NONE,
    );
    // Spire finial cross.
    m.push_box(
        Vec3::new(0.0, 1.088, -0.34),
        Vec3::new(0.012, 0.072, 0.012),
        GOLD_BRASS,
        1.05,
        0.85,
        0.0,
        ROLE_FIXED,
    );
    m.push_box(
        Vec3::new(0.0, 1.098, -0.34),
        Vec3::new(0.044, 0.011, 0.011),
        GOLD_BRASS,
        1.05,
        0.85,
        0.0,
        ROLE_FIXED,
    );
    m
}

/// 9. Industrial Warehouse: multi-bay hall (`mat 4`), sawtooth north-light roof, loading dock canopy, twin silos, tall brick smokestack.
pub fn build_warehouse_mesh() -> MeshData {
    let mut m = MeshData::new();
    push_plinth(&mut m, Vec2::new(-0.04, 0.04), Vec2::new(0.84, 0.88), 0.06);

    // Main multi-bay industrial hall (`mat 4`, `uv_tile_y = 1.0` keeps concrete dado + clerestory window band aligned!).
    m.push_textured_box(
        Vec3::new(-0.04, 0.39, 0.04),
        Vec3::new(0.80, 0.68, 0.84),
        WHITE_MUL,
        0.96,
        0.82,
        0.0,
        ROLE_WALL,
        MAT_INDUSTRIAL,
        2.0,
        1.0,
        3.0,
        MAT_NONE,
    );

    // Sawtooth industrial roof (4 crisp bays running along Z with glazed clerestory skylights).
    let bay_count = 4u32;
    let z_start = -0.38;
    let bay_d = 0.84 / bay_count as f32;
    for i in 0..bay_count {
        let zb = z_start + i as f32 * bay_d;
        let zf = zb + bay_d;
        let z_peak = zb + bay_d * 0.82;
        let y_low = 0.725;
        let y_high = 0.90;
        // Gently pitched opaque metal roof slope (`role = 2.0`, outward `+Y, -Z` normal).
        m.push_quad_uv(
            Vec3::new(-0.44, y_low, zb),
            Vec3::new(-0.44, y_high, z_peak),
            Vec3::new(0.36, y_high, z_peak),
            Vec3::new(0.36, y_low, zb),
            [0.0, 0.0],
            [0.0, 1.0],
            [1.0, 1.0],
            [1.0, 0.0],
            [0.42, 0.44, 0.46],
            0.0,
            ROLE_ROOF,
            MAT_NONE,
        );
        // Steep glazed north-light skylight window strip facing `+Z` (`+Y, +Z` outward normal).
        m.push_quad_uv(
            Vec3::new(-0.44, y_low, zf),
            Vec3::new(0.36, y_low, zf),
            Vec3::new(0.36, y_high, z_peak),
            Vec3::new(-0.44, y_high, z_peak),
            [0.0, 0.0],
            [1.0, 0.0],
            [1.0, 1.0],
            [0.0, 1.0],
            GLASS_DARK,
            0.0,
            ROLE_FIXED,
            MAT_NONE,
        );
        // Triangular concrete/steel gable end caps on both `±X`.
        m.push_tri_uv(
            Vec3::new(0.36, y_low, zf),
            Vec3::new(0.36, y_low, zb),
            Vec3::new(0.36, y_high, z_peak),
            [0.0, 0.0],
            [1.0, 0.0],
            [0.82, 1.0],
            CONCRETE_DARK,
            0.0,
            ROLE_FIXED,
            MAT_NONE,
        );
        m.push_tri_uv(
            Vec3::new(-0.44, y_low, zb),
            Vec3::new(-0.44, y_low, zf),
            Vec3::new(-0.44, y_high, z_peak),
            [0.0, 0.0],
            [1.0, 0.0],
            [0.82, 1.0],
            CONCRETE_DARK,
            0.0,
            ROLE_FIXED,
            MAT_NONE,
        );
    }

    // Loading dock platform apron & roll-up cargo bay doors along `+X`.
    m.push_box(
        Vec3::new(0.43, -0.155, 0.06),
        Vec3::new(0.145, 0.59, 0.72),
        CONCRETE,
        1.02,
        0.64,
        0.0,
        ROLE_FIXED,
    );
    for &dz in &[-0.18f32, 0.06, 0.30] {
        m.push_box(
            Vec3::new(0.366, 0.31, dz),
            Vec3::new(0.018, 0.34, 0.165),
            [0.14, 0.15, 0.17],
            0.95,
            0.70,
            0.0,
            ROLE_FIXED,
        );
        // Horizontal roll-up door slats.
        for s in 0..4 {
            m.push_box(
                Vec3::new(0.376, 0.18 + s as f32 * 0.075, dz),
                Vec3::new(0.006, 0.012, 0.155),
                DARK_IRON,
                1.0,
                1.0,
                0.0,
                ROLE_FIXED,
            );
        }
    }
    // Cantilevered steel loading canopy & tie-rods.
    m.push_box(
        Vec3::new(0.46, 0.545, 0.06),
        Vec3::new(0.21, 0.030, 0.76),
        [0.18, 0.20, 0.22],
        1.02,
        0.72,
        0.0,
        ROLE_FIXED,
    );
    for &tz in &[-0.24f32, 0.06, 0.36] {
        m.push_branch(
            Vec3::new(0.36, 0.69, tz),
            Vec3::new(0.54, 0.555, tz),
            0.009,
            0.009,
            5,
            DARK_IRON,
            0.0,
            0.0,
            MAT_NONE,
            1.0,
        );
    }

    // Twin cylindrical silos tucked behind `-Z` end with connecting catwalk bridge.
    for &sx in &[-0.30f32, -0.06] {
        push_plinth(&mut m, Vec2::new(sx, -0.45), Vec2::new(0.20, 0.20), 0.06);
        push_capped_cylinder(
            &mut m,
            Vec3::new(sx, 0.05, -0.45),
            0.095,
            0.095,
            0.88,
            12,
            STEEL_GALV,
            CONCRETE,
            ROLE_FIXED,
            MAT_NONE,
            1.0,
        );
        m.push_cone(
            Vec3::new(sx, 0.93, -0.45),
            0.102,
            0.13,
            12,
            CONCRETE,
            0.0,
            0.0,
            ROLE_FIXED,
            MAT_NONE,
        );
    }
    m.push_box(
        Vec3::new(-0.18, 0.94, -0.45),
        Vec3::new(0.26, 0.025, 0.055),
        DARK_IRON,
        1.0,
        0.75,
        0.0,
        ROLE_FIXED,
    );

    // Tall tapered brick smokestack!
    push_capped_cylinder(
        &mut m,
        Vec3::new(0.26, -0.45, -0.45),
        0.068,
        0.040,
        1.96,
        12,
        BRICK_RED,
        DARK_IRON,
        ROLE_FIXED,
        MAT_NONE,
        1.0,
    );
    // Decorative stone bands & soot rim near top of smokestack.
    for &ry in &[1.28f32, 1.47] {
        m.push_cylinder(
            Vec3::new(0.26, ry, -0.45),
            0.048,
            0.050,
            0.032,
            12,
            STONE_LIGHT,
            0.0,
            0.0,
            ROLE_FIXED,
        );
    }
    m
}

/// 10. Hilltop Ruin: battered cylindrical crenellated stone keep + broken curtain walls + fallen rubble.
pub fn build_ruin_mesh() -> MeshData {
    let mut m = MeshData::new();
    // Deep rocky foundation disc so the hilltop ruin never floats on steep ridges.
    push_capped_cylinder(
        &mut m,
        Vec3::new(0.0, -0.45, 0.0),
        0.54,
        0.50,
        0.51,
        12,
        STONE_PLINTH,
        STONE_PLINTH,
        ROLE_FIXED,
        MAT_NONE,
        1.0,
    );

    // Cylindrical stone keep (Bergfried) offset to `(-0.14, -0.12)`.
    let kc = Vec2::new(-0.14, -0.12);
    push_capped_cylinder(
        &mut m,
        Vec3::new(kc.x, -0.45, kc.y),
        0.295,
        0.255,
        0.62,
        14,
        [0.86, 0.84, 0.80],
        STONE_DARK,
        ROLE_WALL,
        MAT_NONE,
        1.0,
    );
    push_capped_cylinder(
        &mut m,
        Vec3::new(kc.x, 0.16, kc.y),
        0.255,
        0.238,
        0.72,
        14,
        [0.92, 0.90, 0.86],
        STONE_DARK,
        ROLE_WALL,
        MAT_NONE,
        1.0,
    );

    // Recessed arrow slits around keep shaft.
    for i in 0..4 {
        let a = i as f32 * PI * 0.5 + 0.4;
        let p = Vec3::new(kc.x + a.cos() * 0.246, 0.56 + (i % 2) as f32 * 0.10, kc.y + a.sin() * 0.246);
        m.push_box(p, Vec3::new(0.032, 0.11, 0.032), [0.06, 0.055, 0.05], 0.9, 0.6, 0.0, ROLE_FIXED);
    }

    // Broken crenellated parapet merlons (intentionally leaving missing ruined gaps!).
    let merlon_count = 12u32;
    for i in 0..merlon_count {
        if i == 2 || i == 3 || i == 9 {
            continue; // Collapsed notches.
        }
        let a = (i as f32 / merlon_count as f32) * TAU;
        let mh = if i == 1 || i == 4 || i == 8 { 0.085 } else { 0.135 };
        let mp = Vec3::new(kc.x + a.cos() * 0.215, 0.87 + mh * 0.5, kc.y + a.sin() * 0.215);
        m.push_box(
            mp,
            Vec3::new(0.072, mh, 0.072),
            [0.90, 0.88, 0.84],
            1.02,
            0.76,
            0.0,
            ROLE_WALL,
        );
    }

    // Irregular broken curtain walls (all sunk deeply to `y = -0.45`).
    let wall_segs: [(f32, f32, f32, f32, f32); 9] = [
        // (cx, cz, sx, sz, y_top)
        (0.0, -0.42, 0.86, 0.105, 0.46),    // North curtain wall
        (0.30, -0.42, 0.26, 0.110, 0.55),   // NE wall peak
        (-0.42, -0.10, 0.105, 0.68, 0.40),  // West curtain wall
        (-0.42, 0.30, 0.105, 0.24, 0.25),   // SW broken stub
        (-0.22, 0.42, 0.36, 0.105, 0.30),   // South-left ruined wall
        (0.26, 0.42, 0.34, 0.105, 0.36),    // South-right ruined wall (breach gap at center!)
        (0.42, 0.16, 0.105, 0.44, 0.33),    // SE wall
        (0.42, -0.22, 0.105, 0.30, 0.44),   // East jagged section
        (0.38, 0.36, 0.19, 0.19, 0.58),     // SE square ruined corner bastion
    ];
    for &(cx, cz, sx, sz, y_top) in &wall_segs {
        let h = y_top + 0.45;
        m.push_box(
            Vec3::new(cx, -0.45 + h * 0.5, cz),
            Vec3::new(sx, h, sz),
            [0.88, 0.86, 0.82],
            0.98,
            0.66,
            0.0,
            ROLE_WALL,
        );
    }

    // Scattered fallen rubble blocks around courtyard breach.
    let rubble: [(f32, f32, f32, f32, f32); 6] = [
        (0.02, 0.44, 0.10, 0.08, 0.09),
        (-0.06, 0.36, 0.08, 0.06, 0.07),
        (0.22, 0.14, 0.11, 0.07, 0.08),
        (0.16, -0.18, 0.09, 0.07, 0.08),
        (-0.26, 0.28, 0.08, 0.06, 0.08),
        (0.32, 0.02, 0.09, 0.05, 0.09),
    ];
    for &(rx, rz, rw, rh, rd) in &rubble {
        m.push_box(
            Vec3::new(rx, rh * 0.42, rz),
            Vec3::new(rw, rh, rd),
            [0.82, 0.80, 0.76],
            0.98,
            0.68,
            0.0,
            ROLE_WALL,
        );
    }
    m
}

// ---------------------------------------------------------------------------
// 11: Bridge (local Z = length, X = width, deck top = y = 0.0)
// ---------------------------------------------------------------------------

/// 11. Bridge: local Z=length, X=width, deck at `y=0`, dark asphalt deck, raised concrete sidewalks & guardrails, tapered river piers deep to `y=-12.5`.
pub fn build_bridge_mesh() -> MeshData {
    let mut m = MeshData::new();

    // Asphalt roadway (`y = -0.18..0.00`, `x in [-0.36, 0.36]`).
    m.push_box(
        Vec3::new(0.0, -0.09, 0.0),
        Vec3::new(0.72, 0.18, 1.0),
        ASPHALT,
        1.04,
        0.72,
        0.0,
        ROLE_FIXED,
    );
    // Crisp road edge markings & dashed center lane stripe.
    for side in [-1.0f32, 1.0f32] {
        m.push_box(
            Vec3::new(side * 0.335, 0.006, 0.0),
            Vec3::new(0.015, 0.006, 1.0),
            ROAD_STRIPE,
            1.0,
            1.0,
            0.0,
            ROLE_FIXED,
        );
    }
    for d in 0..9 {
        let zc = -0.44 + d as f32 * 0.11;
        m.push_box(
            Vec3::new(0.0, 0.006, zc),
            Vec3::new(0.016, 0.006, 0.055),
            ROAD_STRIPE,
            1.0,
            1.0,
            0.0,
            ROLE_FIXED,
        );
    }

    // Structural reinforced concrete deck girder slab below roadway.
    m.push_box(
        Vec3::new(0.0, -0.53, 0.0),
        Vec3::new(0.98, 0.70, 1.0),
        CONCRETE,
        0.96,
        0.68,
        0.0,
        ROLE_FIXED,
    );
    m.push_box(
        Vec3::new(0.0, -0.92, 0.0),
        Vec3::new(0.84, 0.14, 1.0),
        CONCRETE_DARK,
        0.95,
        0.70,
        0.0,
        ROLE_FIXED,
    );

    // Raised concrete sidewalks, outer fascia curbs, stone end bollards, and steel guardrails.
    for side in [-1.0f32, 1.0f32] {
        m.push_box(
            Vec3::new(side * 0.43, 0.05, 0.0),
            Vec3::new(0.14, 0.46, 1.0),
            CONCRETE,
            1.04,
            0.72,
            0.0,
            ROLE_FIXED,
        );
        // Outer drip overhang lip.
        m.push_box(
            Vec3::new(side * 0.505, -0.14, 0.0),
            Vec3::new(0.032, 0.88, 1.0),
            CONCRETE,
            1.0,
            0.68,
            0.0,
            ROLE_FIXED,
        );
        // Guardrail upper & middle horizontal rails + low toe curb.
        m.push_box(
            Vec3::new(side * 0.48, 1.21, 0.0),
            Vec3::new(0.022, 0.068, 1.0),
            DARK_IRON,
            1.08,
            0.78,
            0.0,
            ROLE_FIXED,
        );
        m.push_box(
            Vec3::new(side * 0.48, 0.74, 0.0),
            Vec3::new(0.016, 0.048, 1.0),
            DARK_IRON,
            1.04,
            0.76,
            0.0,
            ROLE_FIXED,
        );
        m.push_box(
            Vec3::new(side * 0.48, 0.34, 0.0),
            Vec3::new(0.034, 0.12, 1.0),
            CONCRETE_DARK,
            1.0,
            0.78,
            0.0,
            ROLE_FIXED,
        );
        // Vertical guardrail posts (slim in local Z since `scale.z = bridge_len`!).
        for p in 0..13 {
            let zp = -0.46 + p as f32 * (0.92 / 12.0);
            m.push_box(
                Vec3::new(side * 0.48, 0.76, zp),
                Vec3::new(0.022, 0.94, 0.0045),
                DARK_IRON,
                1.0,
                0.76,
                0.0,
                ROLE_FIXED,
            );
        }
        // Stout stone abutment end bollards.
        for end_z in [-0.492f32, 0.492] {
            m.push_box(
                Vec3::new(side * 0.455, 0.82, end_z),
                Vec3::new(0.095, 1.10, 0.018),
                STONE_LIGHT,
                1.05,
                0.72,
                0.0,
                ROLE_FIXED,
            );
        }
    }

    // Tapered river piers reaching deep into riverbed (`y = -12.5`) with upstream/downstream cutwaters along `±X`.
    for &pz in &[-0.27f32, 0.0, 0.27] {
        // Wide submerged footing collar.
        push_tapered_prism(
            &mut m,
            Vec2::new(0.0, pz),
            -12.5,
            -8.8,
            Vec2::new(1.06, 0.068),
            Vec2::new(0.98, 0.056),
            CONCRETE_DARK,
            0.96,
            0.60,
            ROLE_FIXED,
        );
        // Tapered pier shaft up to girder soffit.
        push_tapered_prism(
            &mut m,
            Vec2::new(0.0, pz),
            -9.0,
            -0.95,
            Vec2::new(0.98, 0.054),
            Vec2::new(0.92, 0.040),
            CONCRETE,
            1.0,
            0.65,
            ROLE_FIXED,
        );
        // Pier cap beam supporting deck girders.
        push_tapered_prism(
            &mut m,
            Vec2::new(0.0, pz),
            -1.45,
            -0.86,
            Vec2::new(0.96, 0.044),
            Vec2::new(1.06, 0.058),
            CONCRETE,
            1.02,
            0.78,
            ROLE_FIXED,
        );
        // Pointed cutwater wedges on `±X` ends facing river flow!
        for side in [-1.0f32, 1.0f32] {
            let xb = side * 0.48;
            let xt = side * 0.62;
            let z0 = pz - 0.024;
            let z1 = pz + 0.024;
            let p_tip_b = Vec3::new(xt, -12.5, pz);
            let p_tip_t = Vec3::new(xt * 0.94, -1.45, pz);
            let p_l_b = Vec3::new(xb, -12.5, z0);
            let p_l_t = Vec3::new(xb * 0.96, -1.45, z0);
            let p_r_b = Vec3::new(xb, -12.5, z1);
            let p_r_t = Vec3::new(xb * 0.96, -1.45, z1);
            if side > 0.0 {
                m.push_quad_uv(p_r_b, p_tip_b, p_tip_t, p_r_t, [0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0], CONCRETE_DARK, 0.0, ROLE_FIXED, MAT_NONE);
                m.push_quad_uv(p_tip_b, p_l_b, p_l_t, p_tip_t, [0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0], CONCRETE_DARK, 0.0, ROLE_FIXED, MAT_NONE);
                m.push_tri_uv(p_r_t, p_tip_t, p_l_t, [0.0, 0.0], [0.5, 1.0], [1.0, 0.0], CONCRETE, 0.0, ROLE_FIXED, MAT_NONE);
            } else {
                m.push_quad_uv(p_l_b, p_tip_b, p_tip_t, p_l_t, [0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0], CONCRETE_DARK, 0.0, ROLE_FIXED, MAT_NONE);
                m.push_quad_uv(p_tip_b, p_r_b, p_r_t, p_tip_t, [0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0], CONCRETE_DARK, 0.0, ROLE_FIXED, MAT_NONE);
                m.push_tri_uv(p_l_t, p_tip_t, p_r_t, [0.0, 0.0], [0.5, 1.0], [1.0, 0.0], CONCRETE, 0.0, ROLE_FIXED, MAT_NONE);
            }
        }
    }

    // Deep bank abutment retaining walls tying both ends into terrain.
    for &az in &[-0.488f32, 0.488] {
        push_tapered_prism(
            &mut m,
            Vec2::new(0.0, az),
            -10.5,
            -0.86,
            Vec2::new(1.06, 0.040),
            Vec2::new(1.02, 0.028),
            CONCRETE_DARK,
            0.96,
            0.58,
            ROLE_FIXED,
        );
    }
    m
}

// ---------------------------------------------------------------------------
// 12..18: Urban & Rural Props
// ---------------------------------------------------------------------------

/// 12. Trimmed European garden hedge unit (`1×1×1`), rich dark leafy green `[0.042, 0.082, 0.024]`, darker base AO, `role=1.0`, `mat=-1.0`.
pub fn build_garden_hedge_mesh() -> MeshData {
    let mut m = MeshData::new();
    m.push_box(
        Vec3::new(0.0, 0.44, 0.0),
        Vec3::new(1.0, 0.96, 1.0),
        HEDGE_LEAF,
        1.06,
        0.58,
        0.0,
        ROLE_WALL,
    );
    // Subtle beveled crown cap catching top sunlight.
    m.push_box(
        Vec3::new(0.0, 0.96, 0.0),
        Vec3::new(0.94, 0.08, 0.92),
        HEDGE_LEAF,
        1.12,
        0.86,
        0.0,
        ROLE_WALL,
    );
    m
}

/// 13. Low weathered stone garden wall (`1×1×1`) with slightly wider coping cap.
pub fn build_stone_wall_mesh() -> MeshData {
    let mut m = MeshData::new();
    // Slight sunk base footing.
    m.push_box(
        Vec3::new(0.0, 0.0, 0.0),
        Vec3::new(1.0, 0.36, 0.94),
        [0.25, 0.24, 0.22],
        0.96,
        0.58,
        0.0,
        ROLE_WALL,
    );
    // Main stone body.
    m.push_box(
        Vec3::new(0.0, 0.52, 0.0),
        Vec3::new(1.0, 0.68, 0.82),
        [0.34, 0.32, 0.29],
        1.0,
        0.74,
        0.0,
        ROLE_WALL,
    );
    // Slightly wider coping cap & narrow weathered crest.
    m.push_box(
        Vec3::new(0.0, 0.92, 0.0),
        Vec3::new(1.02, 0.12, 1.04),
        [0.44, 0.42, 0.38],
        1.06,
        0.76,
        0.0,
        ROLE_WALL,
    );
    m.push_box(
        Vec3::new(0.0, 1.00, 0.0),
        Vec3::new(1.02, 0.04, 0.82),
        [0.48, 0.46, 0.42],
        1.08,
        0.86,
        0.0,
        ROLE_WALL,
    );
    m
}

/// 14. Slender dark-steel European street lamp post (`~5.8m` tall at scale 1), curved bracket arm, warm glowing glass lantern head.
pub fn build_street_lamp_mesh() -> MeshData {
    let mut m = MeshData::new();
    // Anchored base flange & stepped decorative cast-iron pedestal.
    push_capped_cylinder(&mut m, Vec3::new(0.0, -0.25, 0.0), 0.15, 0.15, 0.28, 8, DARK_IRON, DARK_IRON, ROLE_FIXED, MAT_NONE, 1.0);
    push_capped_cylinder(&mut m, Vec3::new(0.0, 0.03, 0.0), 0.135, 0.095, 0.36, 8, DARK_IRON, DARK_IRON, ROLE_FIXED, MAT_NONE, 1.0);
    push_capped_cylinder(&mut m, Vec3::new(0.0, 0.39, 0.0), 0.112, 0.105, 0.07, 8, DARK_IRON, DARK_IRON, ROLE_FIXED, MAT_NONE, 1.0);
    push_capped_cylinder(&mut m, Vec3::new(0.0, 0.46, 0.0), 0.088, 0.056, 0.72, 8, DARK_IRON, DARK_IRON, ROLE_FIXED, MAT_NONE, 1.0);

    // Slender tapered steel shaft up to `y = 5.05m`.
    push_capped_cylinder(&mut m, Vec3::new(0.0, 1.18, 0.0), 0.052, 0.036, 3.88, 8, DARK_IRON, DARK_IRON, ROLE_FIXED, MAT_NONE, 1.0);
    push_capped_cylinder(&mut m, Vec3::new(0.0, 5.00, 0.0), 0.056, 0.056, 0.08, 8, DARK_IRON, DARK_IRON, ROLE_FIXED, MAT_NONE, 1.0);

    // Curved arching bracket arm extending toward `+X` peaking at `~5.80m`.
    let arm_pts: [Vec3; 6] = [
        Vec3::new(0.0, 5.04, 0.0),
        Vec3::new(0.08, 5.38, 0.0),
        Vec3::new(0.24, 5.64, 0.0),
        Vec3::new(0.46, 5.77, 0.0),
        Vec3::new(0.70, 5.76, 0.0),
        Vec3::new(0.88, 5.60, 0.0),
    ];
    for seg in arm_pts.windows(2) {
        m.push_branch(seg[0], seg[1], 0.026, 0.022, 6, DARK_IRON, 0.0, 0.0, MAT_NONE, 1.0);
    }
    // Delicate diagonal scroll brace supporting bracket arch.
    m.push_branch(
        Vec3::new(0.02, 4.76, 0.0),
        Vec3::new(0.32, 5.62, 0.0),
        0.014,
        0.012,
        5,
        DARK_IRON,
        0.0,
        0.0,
        MAT_NONE,
        1.0,
    );

    // Suspended European hexagonal glass lantern head centered at `(0.88, 5.22, 0.0)`.
    let lx = 0.88;
    let lz = 0.0;
    m.push_branch(Vec3::new(lx, 5.62, lz), Vec3::new(lx, 5.48, lz), 0.014, 0.014, 6, DARK_IRON, 0.0, 0.0, MAT_NONE, 1.0);
    m.push_cone(Vec3::new(lx, 5.34, lz), 0.22, 0.16, 6, DARK_IRON, 0.0, 0.0, ROLE_FIXED, MAT_NONE);
    push_capped_cylinder(
        &mut m,
        Vec3::new(lx, 5.02, lz),
        0.105,
        0.155,
        0.32,
        6,
        LANTERN_GLOW,
        LANTERN_GLOW,
        ROLE_FIXED,
        MAT_NONE,
        1.0,
    );
    // Thin vertical lantern mullion bars & dark base reflector cup.
    for i in 0..6 {
        let a = (i as f32 / 6.0) * TAU;
        m.push_branch(
            Vec3::new(lx + a.cos() * 0.112, 5.02, lz + a.sin() * 0.112),
            Vec3::new(lx + a.cos() * 0.162, 5.34, lz + a.sin() * 0.162),
            0.008,
            0.008,
            4,
            DARK_IRON,
            0.0,
            0.0,
            MAT_NONE,
            1.0,
        );
    }
    push_capped_cylinder(&mut m, Vec3::new(lx, 4.95, lz), 0.045, 0.115, 0.075, 6, DARK_IRON, DARK_IRON, ROLE_FIXED, MAT_NONE, 1.0);
    m
}

/// 15. Small courtyard shed (`1×1×1`) with timber/plaster body and pitched tiled roof (`mat 2`).
pub fn build_courtyard_shed_mesh() -> MeshData {
    let mut m = MeshData::new();
    push_plinth(&mut m, Vec2::ZERO, Vec2::new(1.02, 1.02), 0.06);
    m.push_box(
        Vec3::new(0.0, 0.355, 0.0),
        Vec3::new(0.98, 0.61, 0.98),
        [0.86, 0.82, 0.76],
        1.0,
        0.82,
        0.0,
        ROLE_WALL,
    );
    // Vertical timber corner posts.
    for sx in [-1.0f32, 1.0f32] {
        for sz in [-1.0f32, 1.0f32] {
            m.push_box(
                Vec3::new(sx * 0.48, 0.355, sz * 0.48),
                Vec3::new(0.055, 0.62, 0.055),
                DARK_WOOD,
                0.96,
                0.76,
                0.0,
                ROLE_FIXED,
            );
        }
    }
    // Simple wooden plank door & small mullioned window on `+X`.
    push_door_x(&mut m, 1.0, 0.492, -0.14, 0.05, 0.28, 0.46);
    m.push_box(
        Vec3::new(0.495, 0.40, 0.24),
        Vec3::new(0.018, 0.20, 0.22),
        TRIM_WHITE,
        1.0,
        0.85,
        0.0,
        ROLE_FIXED,
    );
    m.push_box(
        Vec3::new(0.502, 0.40, 0.24),
        Vec3::new(0.010, 0.16, 0.18),
        GLASS_DARK,
        1.0,
        0.75,
        0.0,
        ROLE_FIXED,
    );

    // Pitched tiled gable roof (`mat 2`).
    push_gable_roof_z_capped(
        &mut m,
        Vec2::ZERO,
        0.65,
        1.02,
        0.49,
        0.49,
        WHITE_MUL,
        [0.86, 0.82, 0.76],
        MAT_NONE,
    );
    m
}

/// 16. Octagonal stone Marktplatz fountain basin (`~6m` wide at scale 1), calm blue water disc, carved central pillar & spout bowl.
pub fn build_fountain_mesh() -> MeshData {
    let mut m = MeshData::new();
    let segs = 8u32;

    // Stepped octagonal stone apron podium sunk below ground (`-0.35..0.08`).
    push_capped_cylinder(&mut m, Vec3::new(0.0, -0.35, 0.0), 3.30, 3.22, 0.43, segs, STONE_LIGHT, STONE_LIGHT, ROLE_FIXED, MAT_NONE, 1.0);

    // Outer octagonal curb wall built from 8 solid trapezoidal segments with beveled coping cap!
    let r_out = 2.86f32;
    let r_in = 2.42f32;
    let y0 = 0.08;
    let y1 = 0.84;
    for i in 0..segs {
        let a0 = (i as f32 / segs as f32) * TAU;
        let a1 = ((i + 1) as f32 / segs as f32) * TAU;
        let d0 = Vec3::new(a0.cos(), 0.0, a0.sin());
        let d1 = Vec3::new(a1.cos(), 0.0, a1.sin());

        let ob0 = d0 * r_out + Vec3::Y * y0;
        let ob1 = d1 * r_out + Vec3::Y * y0;
        let ot0 = d0 * r_out + Vec3::Y * y1;
        let ot1 = d1 * r_out + Vec3::Y * y1;
        let ib0 = d0 * r_in + Vec3::Y * y0;
        let ib1 = d1 * r_in + Vec3::Y * y0;
        let it0 = d0 * r_in + Vec3::Y * y1;
        let it1 = d1 * r_in + Vec3::Y * y1;

        // Outer face, inner basin face, and top stone rim.
        m.push_quad_uv(ob1, ob0, ot0, ot1, [0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0], STONE_LIGHT, 0.0, ROLE_FIXED, MAT_NONE);
        m.push_quad_uv(ib0, ib1, it1, it0, [0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0], STONE_DARK, 0.0, ROLE_FIXED, MAT_NONE);
        m.push_quad_uv(ot1, ot0, it0, it1, [0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0], [0.50, 0.48, 0.43], 0.0, ROLE_FIXED, MAT_NONE);

        // Slightly wider chamfered coping lip around top rim.
        let r_co = 2.98;
        let r_ci = 2.34;
        let cy0 = 0.84;
        let cy1 = 0.94;
        let cob0 = d0 * r_co + Vec3::Y * cy0;
        let cob1 = d1 * r_co + Vec3::Y * cy0;
        let cot0 = d0 * r_co + Vec3::Y * cy1;
        let cot1 = d1 * r_co + Vec3::Y * cy1;
        let cib0 = d0 * r_ci + Vec3::Y * cy0;
        let cib1 = d1 * r_ci + Vec3::Y * cy0;
        let cit0 = d0 * r_ci + Vec3::Y * cy1;
        let cit1 = d1 * r_ci + Vec3::Y * cy1;
        m.push_quad_uv(cob1, cob0, cot0, cot1, [0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0], [0.50, 0.48, 0.43], 0.0, ROLE_FIXED, MAT_NONE);
        m.push_quad_uv(cib0, cib1, cit1, cit0, [0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0], STONE_LIGHT, 0.0, ROLE_FIXED, MAT_NONE);
        m.push_quad_uv(cot1, cot0, cit0, cit1, [0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0], [0.55, 0.53, 0.48], 0.0, ROLE_FIXED, MAT_NONE);
    }

    // Wet inner stone basin floor & calm blue water disc.
    push_disc(&mut m, Vec3::new(0.0, 0.18, 0.0), r_in + 0.04, segs, true, STONE_DARK, ROLE_FIXED, MAT_NONE);
    push_disc(&mut m, Vec3::new(0.0, 0.68, 0.0), r_in + 0.04, segs, true, WATER_FOUNTAIN, ROLE_FIXED, MAT_NONE);

    // Carved central stone pillar, flared lower spout bowl, upper bowl, bronze finial.
    push_capped_cylinder(&mut m, Vec3::new(0.0, 0.16, 0.0), 0.72, 0.50, 0.80, segs, STONE_LIGHT, STONE_LIGHT, ROLE_FIXED, MAT_NONE, 1.0);
    push_capped_cylinder(&mut m, Vec3::new(0.0, 0.96, 0.0), 0.36, 0.28, 0.68, segs, STONE_LIGHT, STONE_LIGHT, ROLE_FIXED, MAT_NONE, 1.0);
    push_capped_cylinder(&mut m, Vec3::new(0.0, 1.62, 0.0), 0.34, 0.98, 0.28, segs, STONE_LIGHT, [0.52, 0.50, 0.45], ROLE_FIXED, MAT_NONE, 1.0);
    push_disc(&mut m, Vec3::new(0.0, 1.905, 0.0), 0.86, segs, true, WATER_FOUNTAIN, ROLE_FIXED, MAT_NONE);
    push_capped_cylinder(&mut m, Vec3::new(0.0, 1.88, 0.0), 0.22, 0.15, 0.48, segs, STONE_LIGHT, STONE_LIGHT, ROLE_FIXED, MAT_NONE, 1.0);
    push_capped_cylinder(&mut m, Vec3::new(0.0, 2.34, 0.0), 0.18, 0.46, 0.18, segs, STONE_LIGHT, [0.54, 0.52, 0.46], ROLE_FIXED, MAT_NONE, 1.0);
    push_disc(&mut m, Vec3::new(0.0, 2.525, 0.0), 0.38, segs, true, WATER_FOUNTAIN, ROLE_FIXED, MAT_NONE);
    m.push_cone(Vec3::new(0.0, 2.52, 0.0), 0.16, 0.34, 8, COPPER_PATINA, 0.0, 0.0, ROLE_FIXED, MAT_NONE);

    // 4 delicate falling water streams from lower bowl rim into main basin.
    for i in 0..4 {
        let a = i as f32 * PI * 0.5 + PI * 0.25;
        m.push_branch(
            Vec3::new(a.cos() * 0.96, 1.84, a.sin() * 0.96),
            Vec3::new(a.cos() * 1.38, 0.68, a.sin() * 1.38),
            0.025,
            0.042,
            5,
            WATER_STREAM,
            0.0,
            0.0,
            MAT_NONE,
            1.0,
        );
    }
    m
}

/// 17. Corrugated steel shipping container (`1×1×1`), `mat 4`, `role=1.0`, clean corrugated UV band + cargo door locking bars.
pub fn build_shipping_container_mesh() -> MeshData {
    let mut m = MeshData::new();
    // Sample `v in [0.47, 0.64]` on `mat 4` to show clean vertical corrugated sheet metal (skipping dado & factory windows!).
    let v0 = 0.47f32;
    let v1 = 0.64f32;
    let hx = 0.50f32;
    let hz = 0.50f32;
    let y0 = 0.0f32;
    let y1 = 1.0f32;

    // `+Z` cargo end.
    m.push_quad_uv(
        Vec3::new(-hx, y0, hz),
        Vec3::new(hx, y0, hz),
        Vec3::new(hx, y1, hz),
        Vec3::new(-hx, y1, hz),
        [0.0, v0],
        [0.45, v0],
        [0.45, v1],
        [0.0, v1],
        WHITE_MUL,
        0.0,
        ROLE_WALL,
        MAT_INDUSTRIAL,
    );
    // `-Z` solid end.
    m.push_quad_uv(
        Vec3::new(hx, y0, -hz),
        Vec3::new(-hx, y0, -hz),
        Vec3::new(-hx, y1, -hz),
        Vec3::new(hx, y1, -hz),
        [0.0, v0],
        [0.45, v0],
        [0.45, v1],
        [0.0, v1],
        WHITE_MUL,
        0.0,
        ROLE_WALL,
        MAT_INDUSTRIAL,
    );
    // `+X` and `-X` long corrugated sides.
    m.push_quad_uv(
        Vec3::new(hx, y0, hz),
        Vec3::new(hx, y0, -hz),
        Vec3::new(hx, y1, -hz),
        Vec3::new(hx, y1, hz),
        [0.0, v0],
        [1.0, v0],
        [1.0, v1],
        [0.0, v1],
        WHITE_MUL,
        0.0,
        ROLE_WALL,
        MAT_INDUSTRIAL,
    );
    m.push_quad_uv(
        Vec3::new(-hx, y0, -hz),
        Vec3::new(-hx, y0, hz),
        Vec3::new(-hx, y1, hz),
        Vec3::new(-hx, y1, -hz),
        [0.0, v0],
        [1.0, v0],
        [1.0, v1],
        [0.0, v1],
        WHITE_MUL,
        0.0,
        ROLE_WALL,
        MAT_INDUSTRIAL,
    );
    // Corrugated roof panel.
    m.push_quad_uv(
        Vec3::new(-hx, y1, hz),
        Vec3::new(hx, y1, hz),
        Vec3::new(hx, y1, -hz),
        Vec3::new(-hx, y1, -hz),
        [0.0, v0],
        [0.45, v0],
        [0.45, v1],
        [0.0, v1],
        [0.95, 0.95, 0.95],
        0.0,
        ROLE_WALL,
        MAT_INDUSTRIAL,
    );

    // Structural frame corner posts & ISO corner castings.
    for sx in [-1.0f32, 1.0f32] {
        for sz in [-1.0f32, 1.0f32] {
            m.push_box(
                Vec3::new(sx * 0.485, 0.50, sz * 0.485),
                Vec3::new(0.048, 1.0, 0.048),
                [0.84, 0.84, 0.84],
                1.0,
                0.76,
                0.0,
                ROLE_WALL,
            );
            for sy in [0.04f32, 0.96] {
                m.push_box(
                    Vec3::new(sx * 0.492, sy, sz * 0.492),
                    Vec3::new(0.056, 0.075, 0.056),
                    DARK_IRON,
                    1.0,
                    0.8,
                    0.0,
                    ROLE_FIXED,
                );
            }
        }
    }
    // Cargo door vertical center seam & 4 steel locking rods on `+Z` end.
    m.push_box(Vec3::new(0.0, 0.50, 0.505), Vec3::new(0.018, 0.92, 0.012), DARK_IRON, 1.0, 0.8, 0.0, ROLE_FIXED);
    for &lx in &[-0.28f32, -0.10, 0.10, 0.28] {
        m.push_box(
            Vec3::new(lx, 0.50, 0.508),
            Vec3::new(0.018, 0.88, 0.014),
            STEEL_GALV,
            1.05,
            0.78,
            0.0,
            ROLE_FIXED,
        );
    }
    m
}

/// 18. Golden cylindrical straw hay bale resting on its side (`~1.6m` diameter at scale 1).
pub fn build_hay_bale_mesh() -> MeshData {
    let mut m = MeshData::new();
    let radius = 0.80f32;
    let length = 1.32f32;
    let center = Vec3::new(0.0, 0.72, 0.0); // Slightly settled into soil so it never floats.

    push_cylinder_z(&mut m, center, radius, length, 14, HAY_GOLD, HAY_END, ROLE_WALL);

    // Concentric rolled-straw inner core ring details on both flat cut ends.
    for sign in [-1.0f32, 1.0f32] {
        let z_end = center.z + sign * (length * 0.5 + 0.004);
        let c_end = Vec3::new(center.x, center.y, z_end);
        let z_end2 = center.z + sign * (length * 0.5 + 0.007);
        let c_end2 = Vec3::new(center.x, center.y, z_end2);
        let segs = 12u32;
        for i in 0..segs {
            let a0 = (i as f32 / segs as f32) * TAU;
            let a1 = ((i + 1) as f32 / segs as f32) * TAU;
            let r1 = radius * 0.62;
            let r2 = radius * 0.28;
            let p0 = c_end + Vec3::new(a0.cos() * r1, a0.sin() * r1, 0.0);
            let p1 = c_end + Vec3::new(a1.cos() * r1, a1.sin() * r1, 0.0);
            let q0 = c_end2 + Vec3::new(a0.cos() * r2, a0.sin() * r2, 0.0);
            let q1 = c_end2 + Vec3::new(a1.cos() * r2, a1.sin() * r2, 0.0);
            if sign > 0.0 {
                m.push_tri_uv(c_end, p0, p1, [0.5, 0.5], [0.0, 0.0], [1.0, 0.0], [0.50, 0.35, 0.11], 0.0, ROLE_WALL, MAT_NONE);
                m.push_tri_uv(c_end2, q0, q1, [0.5, 0.5], [0.0, 0.0], [1.0, 0.0], [0.34, 0.22, 0.07], 0.0, ROLE_WALL, MAT_NONE);
            } else {
                m.push_tri_uv(c_end, p1, p0, [0.5, 0.5], [0.0, 0.0], [1.0, 0.0], [0.50, 0.35, 0.11], 0.0, ROLE_WALL, MAT_NONE);
                m.push_tri_uv(c_end2, q1, q0, [0.5, 0.5], [0.0, 0.0], [1.0, 0.0], [0.34, 0.22, 0.07], 0.0, ROLE_WALL, MAT_NONE);
            }
        }
    }

    // 3 sisal twine binding bands wrapping around the straw cylinder.
    for &bz in &[-0.38f32, 0.0, 0.38] {
        push_cylinder_z(
            &mut m,
            Vec3::new(0.0, center.y, bz),
            radius + 0.012,
            0.044,
            14,
            HAY_TWINE,
            HAY_TWINE,
            ROLE_FIXED,
        );
    }
    m
}
