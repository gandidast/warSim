use crate::mesh::MeshData;
use crate::unit_mesh::{
    COL_ACCENT, COL_ACCENT_DARK, COL_ARMOR, COL_ARMOR_DARK, COL_ARMOR_HI, COL_ARMOR_MID,
    COL_EXHAUST, COL_GLASS, COL_GRILLE, COL_GUNMETAL, COL_GUNMETAL_LIGHT, COL_OPTIC_LENS,
    COL_RUBBER, COL_RUBBER_DARK, COL_SKIN, COL_TAILLIGHT, COL_WHEEL_HUB, MAT_GLASS, MAT_METAL,
    MAT_PAINT, MAT_RUBBER, ROLE_FIXED, ROLE_PRIMARY, ROLE_SECONDARY, UnitMeshPair, push_antenna,
    push_box, push_capped_cylinder, push_commander_mg, push_era_row, push_extruded_x_profile,
    push_extruded_z_profile, push_frustum_y_polygon, push_hatch, push_headlights_and_tails,
    push_radar_dish, push_rotated_box, push_rotor_blade, push_smoke_pod, push_track_assembly,
    push_wheel, push_wing_panel,
};
use glam::{Quat, Vec3};
use std::f32::consts::TAU;

// ============================================================================
// CHINA (People's Liberation Army)
// ============================================================================

pub(crate) fn build_ztz99a() -> UnitMeshPair {
    let mut hull = MeshData::new();

    // 6 large roadwheels per side + track runs (low Chinese MBT chassis, ~7.6m long, ~3.5m wide).
    for sx in [-1.0_f32, 1.0_f32] {
        push_track_assembly(
            &mut hull,
            sx * 1.44,
            0.58,
            -2.28,
            2.26,
            6,
            0.36,
            -2.96,
            0.66,
            0.32,
            2.94,
            0.70,
            0.30,
            0.08,
            true,
        );
    }

    // Low wide hull tub & upper deck.
    let tub_profile = [
        (-3.52, 0.42),
        (2.58, 0.42),
        (3.58, 0.84),
        (1.94, 1.28),
        (-3.56, 1.28),
        (-3.58, 0.88),
    ];
    push_extruded_x_profile(&mut hull, &tub_profile, -1.08, 1.08, COL_ARMOR_DARK, MAT_PAINT, ROLE_PRIMARY);

    let upper_profile = [
        (-3.58, 0.86),
        (3.58, 0.84),
        (1.96, 1.28),
        (-3.56, 1.28),
    ];
    push_extruded_x_profile(&mut hull, &upper_profile, -1.76, 1.76, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);

    // Side skirts with heavy forward FY-4 ERA flank armor panels & rubber lower flaps.
    for sx in [-1.0_f32, 1.0_f32] {
        for i in 0..4 {
            let pz = 0.28 + i as f32 * 0.72;
            push_box(
                &mut hull,
                Vec3::new(sx * 1.80, 0.86, pz),
                Vec3::new(0.11, 0.54, 0.64),
                COL_ACCENT,
                MAT_PAINT,
                ROLE_SECONDARY,
            );
        }
        push_box(
            &mut hull,
            Vec3::new(sx * 1.77, 0.84, -1.68),
            Vec3::new(0.08, 0.52, 3.05),
            COL_ARMOR_MID,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
        push_box(
            &mut hull,
            Vec3::new(sx * 1.77, 0.55, -0.45),
            Vec3::new(0.06, 0.14, 5.45),
            COL_RUBBER_DARK,
            MAT_RUBBER,
            ROLE_FIXED,
        );
    }

    // Sloped front glacis lined with FY-4 ERA blocks + splash guard.
    let glacis_pitch = (0.44_f32).atan2(1.62);
    let era_rot = Quat::from_rotation_x(glacis_pitch);
    push_era_row(&mut hull, Vec3::new(0.0, 1.00, 3.12), era_rot, 6, 0.35, 0.11, 0.44, 0.04);
    push_era_row(&mut hull, Vec3::new(0.0, 1.13, 2.64), era_rot, 6, 0.35, 0.11, 0.44, 0.04);
    push_box(
        &mut hull,
        Vec3::new(0.0, 1.22, 2.28),
        Vec3::new(1.56, 0.10, 0.08),
        COL_ARMOR_DARK,
        MAT_PAINT,
        ROLE_PRIMARY,
    );

    // Driver center hatch & periscopes.
    push_hatch(&mut hull, Vec3::new(0.0, 1.28, 1.76), 0.24, 0.05, ROLE_PRIMARY);
    push_box(&mut hull, Vec3::new(0.0, 1.32, 2.02), Vec3::new(0.30, 0.06, 0.08), COL_GLASS, MAT_GLASS, ROLE_FIXED);

    // Rear engine deck radiators + twin side exhaust grilles.
    push_box(
        &mut hull,
        Vec3::new(0.0, 1.30, -2.52),
        Vec3::new(2.24, 0.06, 1.76),
        COL_GRILLE,
        MAT_METAL,
        ROLE_FIXED,
    );
    for sx in [-1.0_f32, 1.0_f32] {
        push_box(
            &mut hull,
            Vec3::new(sx * 1.56, 1.12, -2.85),
            Vec3::new(0.24, 0.16, 0.88),
            COL_EXHAUST,
            MAT_METAL,
            ROLE_FIXED,
        );
    }

    // Twin rear external 200L fuel drums.
    for sx in [-1.0_f32, 1.0_f32] {
        let z_drum = -3.78;
        let y_drum = 1.02;
        push_capped_cylinder(
            &mut hull,
            Vec3::new(sx * 0.26, y_drum, z_drum),
            Vec3::new(sx * 1.14, y_drum, z_drum),
            0.24,
            0.24,
            12,
            COL_ACCENT,
            MAT_PAINT,
            ROLE_SECONDARY,
        );
        push_box(
            &mut hull,
            Vec3::new(sx * 0.68, 0.96, -3.56),
            Vec3::new(0.54, 0.12, 0.22),
            COL_GUNMETAL,
            MAT_METAL,
            ROLE_FIXED,
        );
    }

    push_headlights_and_tails(&mut hull, 1.46, 1.10, 3.44, 1.50, 1.12, -3.56);

    // Sleek arrowhead wedge-ERA ZTZ-99A turret (`turret_pivot = [0.0, 1.28, 0.14]`).
    let mut turret = MeshData::new();
    let t_bot = [
        (-1.12, -1.78),
        (1.12, -1.78),
        (1.48, -0.45),
        (1.36, 0.66),
        (0.42, 1.22),
        (-0.42, 1.22),
        (-1.36, 0.66),
        (-1.48, -0.45),
    ];
    let t_top = [
        (-0.96, -1.62),
        (0.96, -1.62),
        (1.26, -0.38),
        (1.16, 0.54),
        (0.38, 1.02),
        (-0.38, 1.02),
        (-1.16, 0.54),
        (-1.26, -0.38),
    ];
    push_frustum_y_polygon(&mut turret, &t_bot, &t_top, 0.0, 0.64, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);

    // Signature Chinese arrowhead wedge ERA turret cheeks & roof armor blocks.
    for sx in [-1.0_f32, 1.0_f32] {
        let wedge_rot = Quat::from_rotation_y(sx * 0.54) * Quat::from_rotation_x(-0.22);
        push_rotated_box(
            &mut turret,
            Vec3::new(sx * 0.88, 0.34, 1.06),
            Vec3::new(1.06, 0.44, 0.28),
            wedge_rot,
            COL_ACCENT,
            MAT_PAINT,
            ROLE_SECONDARY,
        );
        push_rotated_box(
            &mut turret,
            Vec3::new(sx * 1.28, 0.34, 0.32),
            Vec3::new(0.24, 0.42, 1.12),
            Quat::from_rotation_y(sx * 0.14),
            COL_ACCENT_DARK,
            MAT_PAINT,
            ROLE_SECONDARY,
        );
        push_box(
            &mut turret,
            Vec3::new(sx * 0.62, 0.67, 0.32),
            Vec3::new(0.56, 0.08, 0.88),
            COL_ACCENT,
            MAT_PAINT,
            ROLE_SECONDARY,
        );
    }

    // Gun mantlet recess.
    push_box(
        &mut turret,
        Vec3::new(0.0, 0.33, 1.16),
        Vec3::new(0.54, 0.40, 0.36),
        COL_ARMOR_DARK,
        MAT_PAINT,
        ROLE_PRIMARY,
    );

    // Signature JD-3 active laser dazzler / APS sensor mast on turret roof (+X side).
    push_box(
        &mut turret,
        Vec3::new(0.76, 0.78, -0.58),
        Vec3::new(0.24, 0.28, 0.32),
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );
    push_box(
        &mut turret,
        Vec3::new(0.76, 0.82, -0.40),
        Vec3::new(0.18, 0.16, 0.06),
        COL_OPTIC_LENS,
        MAT_GLASS,
        ROLE_FIXED,
    );

    // Gunner thermal sight (+X front) & commander panoramic sight + QJC-88 12.7mm MG.
    push_box(
        &mut turret,
        Vec3::new(0.64, 0.74, 0.64),
        Vec3::new(0.28, 0.22, 0.32),
        COL_ACCENT_DARK,
        MAT_PAINT,
        ROLE_SECONDARY,
    );
    push_box(
        &mut turret,
        Vec3::new(0.64, 0.74, 0.81),
        Vec3::new(0.18, 0.14, 0.04),
        COL_OPTIC_LENS,
        MAT_GLASS,
        ROLE_FIXED,
    );
    push_hatch(&mut turret, Vec3::new(-0.56, 0.64, -0.22), 0.30, 0.09, ROLE_PRIMARY);
    push_hatch(&mut turret, Vec3::new(0.56, 0.64, -0.16), 0.27, 0.06, ROLE_PRIMARY);
    push_commander_mg(&mut turret, Vec3::new(-0.56, 0.73, 0.08), 1.05);

    // Rear turret bustle storage rack.
    push_box(
        &mut turret,
        Vec3::new(0.0, 0.36, -1.94),
        Vec3::new(1.88, 0.40, 0.48),
        COL_ACCENT_DARK,
        MAT_PAINT,
        ROLE_SECONDARY,
    );
    push_smoke_pod(&mut turret, Vec3::new(1.38, 0.34, -0.34), 0.48, 0.40, 5, 1, ROLE_SECONDARY);
    push_smoke_pod(&mut turret, Vec3::new(-1.38, 0.34, -0.34), -0.48, 0.40, 5, 1, ROLE_SECONDARY);
    push_antenna(&mut turret, Vec3::new(-0.92, 0.64, -1.38), 1.62, -0.18);

    // ZPT-98 125mm smoothbore gun barrel with thermal sleeve & bore evacuator (to z = +5.95).
    let by = 0.33;
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.0, by, 1.24),
        Vec3::new(0.0, by, 3.22),
        0.106,
        0.092,
        12,
        COL_ARMOR_MID,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.0, by, 3.18),
        Vec3::new(0.0, by, 3.36),
        0.092,
        0.138,
        12,
        COL_ARMOR_MID,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.0, by, 3.36),
        Vec3::new(0.0, by, 3.92),
        0.138,
        0.138,
        12,
        COL_ARMOR_HI,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.0, by, 3.92),
        Vec3::new(0.0, by, 4.08),
        0.138,
        0.088,
        12,
        COL_ARMOR_MID,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.0, by, 4.06),
        Vec3::new(0.0, by, 5.88),
        0.086,
        0.076,
        12,
        COL_ARMOR,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    // Muzzle reference sensor mast & collar.
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.0, by, 5.82),
        Vec3::new(0.0, by, 5.95),
        0.090,
        0.084,
        10,
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );
    push_box(
        &mut turret,
        Vec3::new(0.0, by + 0.11, 5.86),
        Vec3::new(0.04, 0.08, 0.05),
        COL_GUNMETAL_LIGHT,
        MAT_METAL,
        ROLE_FIXED,
    );

    UnitMeshPair {
        hull,
        turret: Some(turret),
        turret_pivot: [0.0, 1.28, 0.14],
        muzzle_offset: [0.0, by, 5.97],
    }
}

pub(crate) fn build_zbd04a() -> UnitMeshPair {
    let mut hull = MeshData::new();

    // 6 roadwheels per side + track runs (amphibious IFV, ~7.2m long, ~3.3m wide).
    for sx in [-1.0_f32, 1.0_f32] {
        push_track_assembly(
            &mut hull,
            sx * 1.28,
            0.40,
            -2.20,
            2.20,
            6,
            0.30,
            -2.82,
            0.60,
            0.27,
            2.84,
            0.66,
            0.26,
            0.06,
            true,
        );
    }

    // Sloped amphibious boat nose hull.
    let lower_profile = [
        (-3.40, 0.42),
        (2.46, 0.42),
        (3.48, 0.94),
        (1.86, 1.54),
        (-3.36, 1.54),
        (-3.44, 0.92),
    ];
    push_extruded_x_profile(&mut hull, &lower_profile, -1.04, 1.04, COL_ARMOR_DARK, MAT_PAINT, ROLE_PRIMARY);

    let upper_profile = [
        (-3.42, 0.92),
        (3.48, 0.94),
        (1.86, 1.54),
        (-3.36, 1.54),
    ];
    push_extruded_x_profile(&mut hull, &upper_profile, -1.60, 1.60, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);

    // Side flotation skirts + add-on armor plates + rear twin waterjets.
    for sx in [-1.0_f32, 1.0_f32] {
        push_box(
            &mut hull,
            Vec3::new(sx * 1.61, 0.88, 0.0),
            Vec3::new(0.10, 0.42, 6.26),
            COL_ARMOR_MID,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
        for i in 0..4 {
            let pz = -1.75 + i as f32 * 1.15;
            push_box(
                &mut hull,
                Vec3::new(sx * 1.67, 0.92, pz),
                Vec3::new(0.06, 0.34, 0.96),
                COL_ACCENT_DARK,
                MAT_PAINT,
                ROLE_SECONDARY,
            );
        }
        // Rear waterjet propulsion shrouds.
        push_capped_cylinder(
            &mut hull,
            Vec3::new(sx * 0.72, 0.64, -3.26),
            Vec3::new(sx * 0.72, 0.64, -3.48),
            0.17,
            0.15,
            10,
            COL_GUNMETAL,
            MAT_METAL,
            ROLE_FIXED,
        );
    }

    // Folded front amphibious trim vane across the sloped bow.
    push_rotated_box(
        &mut hull,
        Vec3::new(0.0, 1.06, 3.26),
        Vec3::new(2.90, 0.08, 0.56),
        Quat::from_rotation_x(0.38),
        COL_ACCENT_DARK,
        MAT_PAINT,
        ROLE_SECONDARY,
    );

    // Driver hatch, vision periscopes, rear engine grille & troop roof hatches.
    push_hatch(&mut hull, Vec3::new(0.68, 1.54, 1.56), 0.24, 0.05, ROLE_PRIMARY);
    push_box(&mut hull, Vec3::new(0.68, 1.58, 1.84), Vec3::new(0.32, 0.06, 0.08), COL_GLASS, MAT_GLASS, ROLE_FIXED);
    push_box(&mut hull, Vec3::new(-0.56, 1.56, 1.62), Vec3::new(0.92, 0.06, 0.96), COL_GRILLE, MAT_METAL, ROLE_FIXED);
    push_hatch(&mut hull, Vec3::new(-0.54, 1.54, -2.28), 0.25, 0.05, ROLE_PRIMARY);
    push_hatch(&mut hull, Vec3::new(0.54, 1.54, -2.28), 0.25, 0.05, ROLE_PRIMARY);
    push_headlights_and_tails(&mut hull, 1.28, 1.12, 3.26, 1.32, 1.20, -3.40);

    // Wide ZBD-04A turret (`turret_pivot = [0.0, 1.54, 0.20]`).
    let mut turret = MeshData::new();
    let t_bot = [
        (-1.18, -1.24),
        (1.18, -1.24),
        (1.26, 0.42),
        (0.84, 1.06),
        (-0.84, 1.06),
        (-1.26, 0.42),
    ];
    let t_top = [
        (-0.96, -1.04),
        (0.96, -1.04),
        (1.02, 0.34),
        (0.68, 0.88),
        (-0.68, 0.88),
        (-1.02, 0.34),
    ];
    push_frustum_y_polygon(&mut turret, &t_bot, &t_top, 0.0, 0.62, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);

    // Gun mantlet housing.
    push_box(
        &mut turret,
        Vec3::new(-0.08, 0.27, 0.98),
        Vec3::new(0.62, 0.36, 0.44),
        COL_ARMOR_DARK,
        MAT_PAINT,
        ROLE_PRIMARY,
    );

    // Dual 100mm main cannon + longer slim coaxial 30mm autocannon + clamp collar.
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.0, 0.26, 1.14),
        Vec3::new(0.0, 0.26, 3.92),
        0.080,
        0.070,
        12,
        COL_ARMOR_MID,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.0, 0.26, 3.85),
        Vec3::new(0.0, 0.26, 3.96),
        0.078,
        0.074,
        10,
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );
    push_capped_cylinder(
        &mut turret,
        Vec3::new(-0.18, 0.28, 1.16),
        Vec3::new(-0.18, 0.28, 4.26),
        0.036,
        0.028,
        8,
        COL_GUNMETAL_LIGHT,
        MAT_METAL,
        ROLE_FIXED,
    );
    push_box(
        &mut turret,
        Vec3::new(-0.18, 0.28, 4.30),
        Vec3::new(0.07, 0.07, 0.12),
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );
    push_box(
        &mut turret,
        Vec3::new(-0.09, 0.27, 2.74),
        Vec3::new(0.25, 0.12, 0.10),
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );

    // Signature HJ-8 ATGM side pod mounted on right turret flank (-X).
    push_box(
        &mut turret,
        Vec3::new(-1.26, 0.34, 0.05),
        Vec3::new(0.22, 0.18, 0.34),
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );
    let hj_rot = Quat::from_rotation_x(-0.08);
    push_rotated_box(
        &mut turret,
        Vec3::new(-1.42, 0.42, 0.14),
        Vec3::new(0.22, 0.24, 1.24),
        hj_rot,
        COL_ACCENT,
        MAT_PAINT,
        ROLE_SECONDARY,
    );
    push_capped_cylinder(
        &mut turret,
        Vec3::new(-1.42, 0.42, 0.72),
        Vec3::new(-1.42, 0.42, 0.84),
        0.09,
        0.07,
        8,
        COL_OPTIC_LENS,
        MAT_GLASS,
        ROLE_FIXED,
    );

    // Turret hatches, sights, smoke pods, antenna.
    push_hatch(&mut turret, Vec3::new(-0.38, 0.62, -0.22), 0.25, 0.05, ROLE_PRIMARY);
    push_hatch(&mut turret, Vec3::new(0.38, 0.62, -0.22), 0.25, 0.05, ROLE_PRIMARY);
    push_box(&mut turret, Vec3::new(0.42, 0.70, 0.38), Vec3::new(0.24, 0.18, 0.26), COL_ACCENT_DARK, MAT_PAINT, ROLE_SECONDARY);
    push_box(&mut turret, Vec3::new(0.42, 0.70, 0.52), Vec3::new(0.15, 0.11, 0.03), COL_OPTIC_LENS, MAT_GLASS, ROLE_FIXED);
    push_smoke_pod(&mut turret, Vec3::new(1.12, 0.30, 0.36), 0.38, 0.36, 3, 1, ROLE_SECONDARY);
    push_antenna(&mut turret, Vec3::new(0.68, 0.62, -0.78), 1.48, -0.16);

    UnitMeshPair {
        hull,
        turret: Some(turret),
        turret_pivot: [0.0, 1.54, 0.20],
        muzzle_offset: [0.0, 0.26, 3.96],
    }
}

pub(crate) fn build_zbl08_rec() -> UnitMeshPair {
    let mut hull = MeshData::new();

    // 8x8 off-road tires grounded cleanly at y = 0.0 (length ~7.5m, width ~2.9m).
    let wheel_r = 0.56;
    for sx in [-1.0_f32, 1.0_f32] {
        for wz in [2.36_f32, 0.94, -0.82, -2.26] {
            push_wheel(
                &mut hull,
                Vec3::new(sx * 1.12, wheel_r, wz),
                wheel_r,
                0.38,
                14,
                true,
                COL_ARMOR_DARK,
                ROLE_PRIMARY,
            );
        }
    }

    // Boat-shaped watertight amphibious 8x8 hull with wedge nose.
    let low_bot = [
        (-0.92, -3.30),
        (0.92, -3.30),
        (0.98, 2.08),
        (0.46, 3.22),
        (-0.46, 3.22),
        (-0.98, 2.08),
    ];
    let waist = [
        (-1.42, -3.44),
        (1.42, -3.44),
        (1.44, 2.18),
        (0.88, 3.68),
        (-0.88, 3.68),
        (-1.44, 2.18),
    ];
    let roof = [
        (-1.14, -3.32),
        (1.14, -3.32),
        (1.16, 1.62),
        (0.84, 2.38),
        (-0.84, 2.38),
        (-1.16, 1.62),
    ];
    push_frustum_y_polygon(&mut hull, &low_bot, &waist, 0.54, 1.18, COL_ARMOR_DARK, MAT_PAINT, ROLE_PRIMARY);
    push_frustum_y_polygon(&mut hull, &waist, &roof, 1.18, 1.90, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);

    // Folded front trim vane on wedge bow.
    push_rotated_box(
        &mut hull,
        Vec3::new(0.0, 1.28, 3.38),
        Vec3::new(1.88, 0.08, 0.52),
        Quat::from_rotation_x(0.42),
        COL_ACCENT_DARK,
        MAT_PAINT,
        ROLE_SECONDARY,
    );

    // Armored windshield shutters / driver & commander periscopes.
    for sx in [-0.46_f32, 0.46] {
        push_rotated_box(
            &mut hull,
            Vec3::new(sx, 1.68, 2.28),
            Vec3::new(0.50, 0.22, 0.06),
            Quat::from_rotation_x(-1.05),
            COL_GLASS,
            MAT_GLASS,
            ROLE_FIXED,
        );
    }
    push_hatch(&mut hull, Vec3::new(0.52, 1.90, 1.72), 0.24, 0.05, ROLE_PRIMARY);
    push_hatch(&mut hull, Vec3::new(-0.52, 1.90, 1.72), 0.24, 0.05, ROLE_PRIMARY);

    // Twin shrouded rear water propellers for amphibious propulsion!
    for sx in [-0.74_f32, 0.74] {
        let p_center = Vec3::new(sx, 0.76, -3.52);
        push_capped_cylinder(
            &mut hull,
            p_center + Vec3::Z * 0.22,
            p_center - Vec3::Z * 0.22,
            0.28,
            0.26,
            12,
            COL_GUNMETAL,
            MAT_METAL,
            ROLE_FIXED,
        );
        push_capped_cylinder(
            &mut hull,
            p_center + Vec3::Z * 0.14,
            p_center - Vec3::Z * 0.16,
            0.08,
            0.06,
            8,
            COL_GUNMETAL_LIGHT,
            MAT_METAL,
            ROLE_FIXED,
        );
        // Propeller blades inside shroud.
        for b in 0..3 {
            let a = (b as f32) * (TAU / 3.0);
            push_rotated_box(
                &mut hull,
                p_center,
                Vec3::new(0.04, 0.42, 0.10),
                Quat::from_rotation_z(a) * Quat::from_rotation_y(0.45),
                COL_ACCENT,
                MAT_METAL,
                ROLE_SECONDARY,
            );
        }
    }

    // Side hull stowage bins, engine grille & exhaust.
    for sx in [-1.0_f32, 1.0_f32] {
        push_box(
            &mut hull,
            Vec3::new(sx * 1.32, 1.54, -1.15),
            Vec3::new(0.18, 0.34, 2.25),
            COL_ACCENT_DARK,
            MAT_PAINT,
            ROLE_SECONDARY,
        );
    }
    push_box(&mut hull, Vec3::new(0.0, 1.92, -2.35), Vec3::new(1.56, 0.06, 1.24), COL_GRILLE, MAT_METAL, ROLE_FIXED);
    push_headlights_and_tails(&mut hull, 0.92, 1.28, 3.22, 1.04, 1.32, -3.42);

    // Compact 30mm recon turret (`turret_pivot = [0.0, 1.90, 0.25]`).
    let mut turret = MeshData::new();
    let t_bot = [
        (-0.88, -1.12),
        (0.88, -1.12),
        (0.96, 0.38),
        (0.62, 0.88),
        (-0.62, 0.88),
        (-0.96, 0.38),
    ];
    let t_top = [
        (-0.70, -0.94),
        (0.70, -0.94),
        (0.76, 0.30),
        (0.48, 0.72),
        (-0.48, 0.72),
        (-0.76, 0.30),
    ];
    push_frustum_y_polygon(&mut turret, &t_bot, &t_top, 0.0, 0.62, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);

    // Gun mantlet + 30mm ZPT-99 autocannon + coaxial MG.
    push_box(&mut turret, Vec3::new(0.0, 0.30, 0.82), Vec3::new(0.42, 0.30, 0.36), COL_ARMOR_DARK, MAT_PAINT, ROLE_PRIMARY);
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.0, 0.30, 0.96),
        Vec3::new(0.0, 0.30, 2.86),
        0.044,
        0.032,
        10,
        COL_GUNMETAL_LIGHT,
        MAT_METAL,
        ROLE_FIXED,
    );
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.0, 0.30, 2.80),
        Vec3::new(0.0, 0.30, 2.94),
        0.056,
        0.048,
        8,
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );
    push_capped_cylinder(
        &mut turret,
        Vec3::new(-0.14, 0.28, 0.96),
        Vec3::new(-0.14, 0.28, 1.48),
        0.018,
        0.014,
        6,
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );

    // Side ATGM launcher pod + elevated recon mast sight.
    push_rotated_box(
        &mut turret,
        Vec3::new(-1.02, 0.38, 0.06),
        Vec3::new(0.20, 0.22, 1.12),
        Quat::from_rotation_x(-0.08),
        COL_ACCENT,
        MAT_PAINT,
        ROLE_SECONDARY,
    );
    push_capped_cylinder(&mut turret, Vec3::new(0.44, 0.62, -0.45), Vec3::new(0.44, 1.24, -0.45), 0.075, 0.065, 8, COL_GUNMETAL, MAT_METAL, ROLE_FIXED);
    push_box(&mut turret, Vec3::new(0.44, 1.32, -0.42), Vec3::new(0.32, 0.24, 0.34), COL_ACCENT, MAT_PAINT, ROLE_SECONDARY);
    push_box(&mut turret, Vec3::new(0.44, 1.32, -0.24), Vec3::new(0.22, 0.14, 0.04), COL_OPTIC_LENS, MAT_GLASS, ROLE_FIXED);

    push_hatch(&mut turret, Vec3::new(-0.34, 0.62, -0.18), 0.24, 0.05, ROLE_PRIMARY);
    push_smoke_pod(&mut turret, Vec3::new(0.86, 0.32, 0.42), 0.36, 0.36, 3, 1, ROLE_SECONDARY);
    push_antenna(&mut turret, Vec3::new(-0.56, 0.62, -0.78), 1.55, -0.16);

    UnitMeshPair {
        hull,
        turret: Some(turret),
        turret_pivot: [0.0, 1.90, 0.25],
        muzzle_offset: [0.0, 0.30, 2.96],
    }
}

pub(crate) fn build_plz05() -> UnitMeshPair {
    let mut hull = MeshData::new();

    // 6 roadwheels per side + track runs (heavy tracked 155mm SPG, ~7.4m hull).
    for sx in [-1.0_f32, 1.0_f32] {
        push_track_assembly(
            &mut hull,
            sx * 1.36,
            0.55,
            -2.32,
            2.32,
            6,
            0.36,
            -2.98,
            0.64,
            0.32,
            2.98,
            0.68,
            0.30,
            0.08,
            true,
        );
    }

    let tub_profile = [
        (-3.58, 0.42),
        (2.64, 0.42),
        (3.64, 0.90),
        (2.22, 1.40),
        (-3.60, 1.40),
        (-3.64, 0.94),
    ];
    push_extruded_x_profile(&mut hull, &tub_profile, -1.04, 1.04, COL_ARMOR_DARK, MAT_PAINT, ROLE_PRIMARY);

    let upper_profile = [
        (-3.62, 0.92),
        (3.64, 0.90),
        (2.22, 1.40),
        (-3.60, 1.40),
    ];
    push_extruded_x_profile(&mut hull, &upper_profile, -1.68, 1.68, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);

    // Side skirts + rear recoil spade pads.
    for sx in [-1.0_f32, 1.0_f32] {
        push_box(&mut hull, Vec3::new(sx * 1.69, 0.90, 0.0), Vec3::new(0.08, 0.56, 6.65), COL_ARMOR_MID, MAT_PAINT, ROLE_PRIMARY);
        push_box(&mut hull, Vec3::new(sx * 1.69, 0.58, 0.0), Vec3::new(0.06, 0.14, 6.65), COL_RUBBER_DARK, MAT_RUBBER, ROLE_FIXED);
        push_box(&mut hull, Vec3::new(sx * 1.05, 0.62, -3.72), Vec3::new(0.62, 0.44, 0.18), COL_GUNMETAL, MAT_METAL, ROLE_FIXED);
    }

    // Driver hood + front A-frame barrel travel lock + engine deck grille.
    push_hatch(&mut hull, Vec3::new(0.66, 1.40, 2.02), 0.25, 0.05, ROLE_PRIMARY);
    for sx in [-1.0_f32, 1.0_f32] {
        push_capped_cylinder(
            &mut hull,
            Vec3::new(sx * 0.42, 1.38, 2.82),
            Vec3::new(sx * 0.16, 1.82, 2.66),
            0.048,
            0.044,
            6,
            COL_GUNMETAL,
            MAT_METAL,
            ROLE_FIXED,
        );
    }
    push_box(&mut hull, Vec3::new(-0.56, 1.42, 2.08), Vec3::new(1.18, 0.06, 1.12), COL_GRILLE, MAT_METAL, ROLE_FIXED);
    push_headlights_and_tails(&mut hull, 1.36, 1.14, 3.46, 1.38, 1.18, -3.60);

    // Large angular PLZ-05 155mm turret (`turret_pivot = [0.0, 1.40, -0.35]`).
    let mut turret = MeshData::new();
    let t_bot = [
        (-1.62, -2.55),
        (1.62, -2.55),
        (1.64, 1.35),
        (1.26, 2.12),
        (-1.26, 2.12),
        (-1.64, 1.35),
    ];
    let t_top = [
        (-1.46, -2.38),
        (1.46, -2.38),
        (1.46, 1.18),
        (1.08, 1.72),
        (-1.08, 1.72),
        (-1.46, 1.18),
    ];
    push_frustum_y_polygon(&mut turret, &t_bot, &t_top, 0.0, 1.58, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);

    // Side external stowage racks & large rear ammo bustle.
    for sx in [-1.0_f32, 1.0_f32] {
        push_box(
            &mut turret,
            Vec3::new(sx * 1.68, 0.66, -0.45),
            Vec3::new(0.22, 0.64, 3.02),
            COL_ACCENT,
            MAT_PAINT,
            ROLE_SECONDARY,
        );
    }
    push_box(
        &mut turret,
        Vec3::new(0.0, 0.88, -2.72),
        Vec3::new(2.72, 0.84, 0.46),
        COL_ACCENT_DARK,
        MAT_PAINT,
        ROLE_SECONDARY,
    );

    // Muzzle velocity radar housing above mantlet, hatches, QJC-88 12.7mm AA MG, smoke pods, antenna.
    push_box(&mut turret, Vec3::new(0.0, 1.44, 1.88), Vec3::new(0.42, 0.24, 0.28), COL_ACCENT, MAT_PAINT, ROLE_SECONDARY);
    push_hatch(&mut turret, Vec3::new(-0.74, 1.58, 0.36), 0.32, 0.08, ROLE_PRIMARY);
    push_hatch(&mut turret, Vec3::new(0.74, 1.58, 0.36), 0.32, 0.06, ROLE_PRIMARY);
    push_commander_mg(&mut turret, Vec3::new(-0.74, 1.66, 0.68), 1.02);
    push_smoke_pod(&mut turret, Vec3::new(1.48, 0.72, 1.68), 0.38, 0.38, 4, 1, ROLE_SECONDARY);
    push_smoke_pod(&mut turret, Vec3::new(-1.48, 0.72, 1.68), -0.38, 0.38, 4, 1, ROLE_SECONDARY);
    push_antenna(&mut turret, Vec3::new(1.22, 1.58, -2.18), 1.68, -0.18);

    // Very long 155mm L/52 howitzer barrel (elevated 11°) + large slotted muzzle brake!
    let elev = 11.0_f32.to_radians();
    let dir = Vec3::new(0.0, elev.sin(), elev.cos());
    let rot_g = Quat::from_rotation_x(-elev);
    let breech = Vec3::new(0.0, 0.76, 1.72);

    push_rotated_box(&mut turret, breech + dir * 0.28, Vec3::new(0.86, 0.66, 0.72), rot_g, COL_ARMOR_DARK, MAT_PAINT, ROLE_PRIMARY);
    push_capped_cylinder(&mut turret, breech + dir * 0.52, breech + dir * 2.18, 0.160, 0.128, 12, COL_ARMOR_MID, MAT_PAINT, ROLE_PRIMARY);
    push_capped_cylinder(&mut turret, breech + dir * 2.68, breech + dir * 3.74, 0.182, 0.182, 12, COL_ARMOR_HI, MAT_PAINT, ROLE_PRIMARY);
    push_capped_cylinder(&mut turret, breech + dir * 2.12, breech + dir * 6.56, 0.114, 0.098, 12, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);
    for baffle in 0..4 {
        let off = 6.60 + baffle as f32 * 0.18;
        push_rotated_box(&mut turret, breech + dir * off, Vec3::new(0.42, 0.28, 0.09), rot_g, COL_GUNMETAL, MAT_METAL, ROLE_FIXED);
    }
    push_capped_cylinder(&mut turret, breech + dir * 6.54, breech + dir * 7.18, 0.092, 0.092, 10, COL_GUNMETAL_LIGHT, MAT_METAL, ROLE_FIXED);
    let tip = breech + dir * 7.20;

    UnitMeshPair {
        hull,
        turret: Some(turret),
        turret_pivot: [0.0, 1.40, -0.35],
        muzzle_offset: tip.to_array(),
    }
}

pub(crate) fn build_pgz09() -> UnitMeshPair {
    let mut hull = MeshData::new();

    // 6-roadwheel tracked SPAAG chassis (~7.6m long, ~3.25m wide).
    for sx in [-1.0_f32, 1.0_f32] {
        push_track_assembly(
            &mut hull,
            sx * 1.30,
            0.54,
            -2.42,
            2.42,
            6,
            0.35,
            -3.14,
            0.66,
            0.32,
            3.16,
            0.70,
            0.30,
            0.08,
            true,
        );
    }

    let tub_profile = [
        (-3.72, 0.42),
        (2.82, 0.42),
        (3.82, 0.90),
        (2.30, 1.44),
        (-3.76, 1.44),
        (-3.80, 0.96),
    ];
    push_extruded_x_profile(&mut hull, &tub_profile, -1.00, 1.00, COL_ARMOR_DARK, MAT_PAINT, ROLE_PRIMARY);

    let upper_profile = [
        (-3.80, 0.94),
        (3.82, 0.90),
        (2.30, 1.44),
        (-3.76, 1.44),
    ];
    push_extruded_x_profile(&mut hull, &upper_profile, -1.60, 1.60, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);

    for sx in [-1.0_f32, 1.0_f32] {
        push_box(&mut hull, Vec3::new(sx * 1.61, 0.94, 0.0), Vec3::new(0.08, 0.54, 6.85), COL_ARMOR_MID, MAT_PAINT, ROLE_PRIMARY);
        push_box(&mut hull, Vec3::new(sx * 1.61, 0.62, 0.0), Vec3::new(0.06, 0.14, 6.85), COL_RUBBER_DARK, MAT_RUBBER, ROLE_FIXED);
        push_box(&mut hull, Vec3::new(sx * 0.72, 1.48, -2.80), Vec3::new(0.96, 0.08, 1.38), COL_GRILLE, MAT_METAL, ROLE_FIXED);
        push_box(&mut hull, Vec3::new(sx * 1.36, 1.22, -2.72), Vec3::new(0.14, 0.26, 1.16), COL_EXHAUST, MAT_METAL, ROLE_FIXED);
    }

    push_hatch(&mut hull, Vec3::new(0.0, 1.44, 2.02), 0.26, 0.05, ROLE_PRIMARY);
    push_box(&mut hull, Vec3::new(0.0, 1.49, 2.34), Vec3::new(0.36, 0.06, 0.08), COL_GLASS, MAT_GLASS, ROLE_FIXED);
    push_headlights_and_tails(&mut hull, 1.32, 1.16, 3.64, 1.36, 1.20, -3.78);

    // Angular PGZ-09 SPAAG turret (`turret_pivot = [0.0, 1.44, -0.05]`).
    let mut turret = MeshData::new();
    let t_bot = [
        (-1.20, -1.62),
        (1.20, -1.62),
        (1.24, 0.96),
        (0.88, 1.36),
        (-0.88, 1.36),
        (-1.24, 0.96),
    ];
    let t_top = [
        (-1.08, -1.50),
        (1.08, -1.50),
        (1.12, 0.84),
        (0.78, 1.18),
        (-0.78, 1.18),
        (-1.12, 0.84),
    ];
    push_frustum_y_polygon(&mut turret, &t_bot, &t_top, 0.0, 1.16, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);

    // Roof hatches, EO/IR optical tracker ball, smoke pods, antenna.
    push_hatch(&mut turret, Vec3::new(-0.54, 1.16, 0.14), 0.27, 0.06, ROLE_PRIMARY);
    push_hatch(&mut turret, Vec3::new(0.54, 1.16, 0.14), 0.27, 0.06, ROLE_PRIMARY);
    push_box(&mut turret, Vec3::new(-0.52, 1.34, 0.78), Vec3::new(0.32, 0.30, 0.34), COL_ACCENT, MAT_PAINT, ROLE_SECONDARY);
    push_box(&mut turret, Vec3::new(-0.52, 1.34, 0.96), Vec3::new(0.20, 0.16, 0.04), COL_OPTIC_LENS, MAT_GLASS, ROLE_FIXED);
    push_smoke_pod(&mut turret, Vec3::new(1.12, 0.34, 1.08), 0.42, 0.38, 4, 1, ROLE_SECONDARY);
    push_smoke_pod(&mut turret, Vec3::new(-1.12, 0.34, 1.08), -0.42, 0.38, 4, 1, ROLE_SECONDARY);
    push_antenna(&mut turret, Vec3::new(0.92, 1.16, -1.36), 1.48, -0.15);

    // Twin 35mm autocannons (elevated 16°) + outer twin FN-6 missile pods!
    let elev = 16.0_f32.to_radians();
    let dir = Vec3::new(0.0, elev.sin(), elev.cos());
    let rot_g = Quat::from_rotation_x(-elev);
    let mut tip = Vec3::new(0.0, 0.65, 2.5);

    for sx in [-1.0_f32, 1.0_f32] {
        let gun_base = Vec3::new(sx * 1.38, 0.56, 0.18);
        push_rotated_box(
            &mut turret,
            gun_base + dir * 0.12,
            Vec3::new(0.28, 0.42, 0.96),
            rot_g,
            COL_ARMOR_DARK,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
        // 35mm barrel + cooling jacket + muzzle velocity radar collar.
        push_capped_cylinder(
            &mut turret,
            gun_base + dir * 0.54,
            gun_base + dir * 1.48,
            0.072,
            0.064,
            10,
            COL_ARMOR_MID,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
        push_capped_cylinder(
            &mut turret,
            gun_base + dir * 1.46,
            gun_base + dir * 2.86,
            0.048,
            0.040,
            10,
            COL_GUNMETAL_LIGHT,
            MAT_METAL,
            ROLE_FIXED,
        );
        push_capped_cylinder(
            &mut turret,
            gun_base + dir * 2.78,
            gun_base + dir * 3.02,
            0.064,
            0.054,
            8,
            COL_GUNMETAL,
            MAT_METAL,
            ROLE_FIXED,
        );
        tip = Vec3::new(0.0, (gun_base + dir * 3.04).y, (gun_base + dir * 3.04).z);

        // Outboard twin-tube FN-6 SAM pods (`ROLE_SECONDARY`).
        push_box(
            &mut turret,
            Vec3::new(sx * 1.56, 0.56, -0.18),
            Vec3::new(0.22, 0.16, 0.34),
            COL_GUNMETAL,
            MAT_METAL,
            ROLE_FIXED,
        );
        let sam_base = Vec3::new(sx * 1.76, 0.62, -0.16);
        for oy in [-0.14_f32, 0.14_f32] {
            let off = Vec3::new(0.0, oy * elev.cos(), -oy * elev.sin());
            let p_rear = sam_base + off - dir * 0.88;
            let p_front = sam_base + off + dir * 0.98;
            push_capped_cylinder(&mut turret, p_rear, p_front, 0.105, 0.105, 10, COL_ACCENT, MAT_PAINT, ROLE_SECONDARY);
            push_capped_cylinder(&mut turret, p_front - dir * 0.03, p_front + dir * 0.04, 0.114, 0.110, 10, COL_GUNMETAL, MAT_METAL, ROLE_FIXED);
            push_capped_cylinder(&mut turret, p_rear - dir * 0.04, p_rear + dir * 0.03, 0.114, 0.110, 10, COL_GUNMETAL, MAT_METAL, ROLE_FIXED);
        }
    }

    // Front circular tracking radar dish.
    push_radar_dish(
        &mut turret,
        Vec3::new(0.0, 0.70, 1.38),
        Vec3::new(0.0, 0.15, 0.99).normalize(),
        0.40,
        0.18,
        14,
        ROLE_SECONDARY,
    );

    // Top rear folding search radar dish on elevating mast.
    push_box(&mut turret, Vec3::new(0.0, 1.26, -0.92), Vec3::new(0.54, 0.22, 0.48), COL_ARMOR_DARK, MAT_PAINT, ROLE_PRIMARY);
    push_capped_cylinder(&mut turret, Vec3::new(0.0, 1.36, -0.94), Vec3::new(0.0, 2.04, -0.94), 0.11, 0.095, 8, COL_GUNMETAL, MAT_METAL, ROLE_FIXED);
    push_box(&mut turret, Vec3::new(0.0, 2.24, -0.82), Vec3::new(1.18, 0.56, 0.12), COL_ACCENT, MAT_PAINT, ROLE_SECONDARY);
    push_box(&mut turret, Vec3::new(0.0, 2.24, -0.75), Vec3::new(1.06, 0.42, 0.03), COL_GRILLE, MAT_METAL, ROLE_FIXED);
    for sx in [-1.0_f32, 1.0_f32] {
        let wr = Quat::from_rotation_y(-sx * 0.24);
        push_rotated_box(&mut turret, Vec3::new(sx * 0.80, 2.24, -0.74), Vec3::new(0.50, 0.48, 0.10), wr, COL_ACCENT, MAT_PAINT, ROLE_SECONDARY);
        push_rotated_box(&mut turret, Vec3::new(sx * 0.80, 2.24, -0.68), Vec3::new(0.42, 0.36, 0.03), wr, COL_GRILLE, MAT_METAL, ROLE_FIXED);
    }

    UnitMeshPair {
        hull,
        turret: Some(turret),
        turret_pivot: [0.0, 1.44, -0.05],
        muzzle_offset: tip.to_array(),
    }
}

pub(crate) fn build_aft10() -> UnitMeshPair {
    let mut hull = MeshData::new();

    // ZBD-04A tracked amphibious chassis (~7.2m long, ~3.3m wide).
    for sx in [-1.0_f32, 1.0_f32] {
        push_track_assembly(
            &mut hull,
            sx * 1.28,
            0.40,
            -2.20,
            2.20,
            6,
            0.30,
            -2.82,
            0.60,
            0.27,
            2.84,
            0.66,
            0.26,
            0.06,
            true,
        );
    }

    let lower_profile = [
        (-3.40, 0.42),
        (2.46, 0.42),
        (3.48, 0.94),
        (1.86, 1.54),
        (-3.36, 1.54),
        (-3.44, 0.92),
    ];
    push_extruded_x_profile(&mut hull, &lower_profile, -1.04, 1.04, COL_ARMOR_DARK, MAT_PAINT, ROLE_PRIMARY);

    let upper_profile = [
        (-3.42, 0.92),
        (3.48, 0.94),
        (1.86, 1.54),
        (-3.36, 1.54),
    ];
    push_extruded_x_profile(&mut hull, &upper_profile, -1.60, 1.60, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);

    for sx in [-1.0_f32, 1.0_f32] {
        push_box(&mut hull, Vec3::new(sx * 1.61, 0.88, 0.0), Vec3::new(0.10, 0.42, 6.26), COL_ARMOR_MID, MAT_PAINT, ROLE_PRIMARY);
        push_capped_cylinder(&mut hull, Vec3::new(sx * 0.72, 0.64, -3.26), Vec3::new(sx * 0.72, 0.64, -3.48), 0.17, 0.15, 10, COL_GUNMETAL, MAT_METAL, ROLE_FIXED);
    }

    push_rotated_box(&mut hull, Vec3::new(0.0, 1.06, 3.26), Vec3::new(2.90, 0.08, 0.56), Quat::from_rotation_x(0.38), COL_ACCENT_DARK, MAT_PAINT, ROLE_SECONDARY);
    push_hatch(&mut hull, Vec3::new(0.68, 1.54, 1.56), 0.24, 0.05, ROLE_PRIMARY);
    push_hatch(&mut hull, Vec3::new(-0.68, 1.54, 1.56), 0.24, 0.05, ROLE_PRIMARY);
    push_box(&mut hull, Vec3::new(0.68, 1.58, 1.84), Vec3::new(0.32, 0.06, 0.08), COL_GLASS, MAT_GLASS, ROLE_FIXED);
    push_box(&mut hull, Vec3::new(0.0, 1.56, 0.58), Vec3::new(1.72, 0.06, 1.18), COL_GRILLE, MAT_METAL, ROLE_FIXED);
    push_headlights_and_tails(&mut hull, 1.28, 1.12, 3.26, 1.32, 1.20, -3.40);
    push_antenna(&mut hull, Vec3::new(1.18, 1.54, -2.96), 1.50, -0.16);

    // Raised rectangular 8-tube HJ-10 missile launcher box turret (`turret_pivot = [0.0, 1.54, -0.62]`).
    let mut turret = MeshData::new();
    push_capped_cylinder(&mut turret, Vec3::ZERO, Vec3::Y * 0.26, 0.68, 0.62, 12, COL_ARMOR_DARK, MAT_PAINT, ROLE_PRIMARY);

    // Elevating twin-arm hydraulic trunnion cradle.
    for sx in [-0.46_f32, 0.46] {
        push_box(&mut turret, Vec3::new(sx, 0.48, -0.08), Vec3::new(0.22, 0.52, 0.54), COL_GUNMETAL, MAT_METAL, ROLE_FIXED);
    }

    let elev = 12.0_f32.to_radians();
    let dir = Vec3::new(0.0, elev.sin(), elev.cos());
    let rot_box = Quat::from_rotation_x(-elev);
    let box_center = Vec3::new(0.0, 1.06, 0.02);

    // Large rectangular armored 8-tube HJ-10 missile box (split into two 4-tube banks + central mast).
    push_rotated_box(
        &mut turret,
        box_center,
        Vec3::new(2.26, 0.82, 2.08),
        rot_box,
        COL_ACCENT,
        MAT_PAINT,
        ROLE_SECONDARY,
    );
    // Armor rib bands around launcher box.
    for off in [-0.72_f32, 0.0, 0.72] {
        push_rotated_box(
            &mut turret,
            box_center + dir * off,
            Vec3::new(2.32, 0.88, 0.10),
            rot_box,
            COL_ARMOR_DARK,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
    }

    // 8 prominent circular HJ-10 missile tubes (4 cols x 2 rows) protruding from front & rear faces!
    let cols = [-0.82_f32, -0.34, 0.34, 0.82];
    let rows = [-0.19_f32, 0.19];
    for &ox in &cols {
        for &oy in &rows {
            let offset = Vec3::new(ox, oy * elev.cos(), -oy * elev.sin());
            let p_rear = box_center + offset - dir * 1.12;
            let p_front = box_center + offset + dir * 1.14;
            push_capped_cylinder(&mut turret, p_rear, p_front, 0.135, 0.135, 10, COL_GUNMETAL, MAT_METAL, ROLE_FIXED);
            push_capped_cylinder(&mut turret, p_front - dir * 0.04, p_front + dir * 0.04, 0.112, 0.108, 10, COL_RUBBER_DARK, MAT_RUBBER, ROLE_FIXED);
        }
    }

    // Central raised EO/IR guidance & laser designator turret above the 8-tube launcher box.
    push_capped_cylinder(&mut turret, Vec3::new(0.0, 1.46, 0.10), Vec3::new(0.0, 1.92, 0.10), 0.10, 0.09, 8, COL_GUNMETAL, MAT_METAL, ROLE_FIXED);
    push_box(&mut turret, Vec3::new(0.0, 2.02, 0.14), Vec3::new(0.36, 0.28, 0.38), COL_ACCENT_DARK, MAT_PAINT, ROLE_SECONDARY);
    push_box(&mut turret, Vec3::new(0.0, 2.02, 0.34), Vec3::new(0.24, 0.18, 0.04), COL_OPTIC_LENS, MAT_GLASS, ROLE_FIXED);

    let tip = box_center + dir * 1.18;

    UnitMeshPair {
        hull,
        turret: Some(turret),
        turret_pivot: [0.0, 1.54, -0.62],
        muzzle_offset: tip.to_array(),
    }
}

pub(crate) fn build_sx2190() -> UnitMeshPair {
    let mut hull = MeshData::new();

    // 6x6 heavy off-road wheels grounded strictly at y = 0.0 (~7.5m long, ~2.5m wide).
    let wheel_r = 0.56;
    for &az in &[2.46_f32, -1.26, -2.62] {
        for sx in [-1.0_f32, 1.0_f32] {
            push_wheel(&mut hull, Vec3::new(sx * 1.05, wheel_r, az), wheel_r, 0.38, 14, true, COL_ARMOR_DARK, ROLE_PRIMARY);
        }
        push_capped_cylinder(&mut hull, Vec3::new(-0.94, wheel_r, az), Vec3::new(0.94, wheel_r, az), 0.08, 0.08, 8, COL_GUNMETAL, MAT_METAL, ROLE_FIXED);
        push_box(&mut hull, Vec3::new(0.0, wheel_r, az), Vec3::new(0.26, 0.26, 0.24), COL_GUNMETAL, MAT_METAL, ROLE_FIXED);
    }

    // Twin ladder frame rails, fuel tanks & rear spare wheel.
    for sx in [-1.0_f32, 1.0_f32] {
        push_box(&mut hull, Vec3::new(sx * 0.46, 1.04, 0.0), Vec3::new(0.14, 0.24, 7.28), COL_GUNMETAL, MAT_METAL, ROLE_FIXED);
    }
    push_capped_cylinder(&mut hull, Vec3::new(0.98, 0.88, -0.16), Vec3::new(0.98, 0.88, 0.96), 0.26, 0.26, 10, COL_ACCENT_DARK, MAT_PAINT, ROLE_SECONDARY);
    push_box(&mut hull, Vec3::new(-0.96, 0.88, 0.26), Vec3::new(0.42, 0.40, 0.88), COL_ARMOR_DARK, MAT_PAINT, ROLE_PRIMARY);
    push_capped_cylinder(&mut hull, Vec3::new(0.0, 1.56, 1.38), Vec3::new(0.0, 1.56, 1.70), 0.50, 0.50, 12, COL_RUBBER, MAT_RUBBER, ROLE_FIXED);

    // Heavy flat steel front bumper & mudguards.
    push_box(&mut hull, Vec3::new(0.0, 0.90, 3.66), Vec3::new(2.44, 0.30, 0.22), COL_GUNMETAL, MAT_METAL, ROLE_FIXED);
    for sx in [-1.0_f32, 1.0_f32] {
        push_box(&mut hull, Vec3::new(sx * 1.06, 1.24, 2.46), Vec3::new(0.44, 0.10, 1.28), COL_ARMOR_DARK, MAT_PAINT, ROLE_PRIMARY);
        push_box(&mut hull, Vec3::new(sx * 1.08, 1.18, -1.94), Vec3::new(0.32, 0.08, 2.78), COL_ARMOR_DARK, MAT_PAINT, ROLE_PRIMARY);
    }

    // Flat-front (Cab-Over-Engine) SX2190 military cab (z = 1.80..3.58).
    let cab_profile = [
        (1.80, 1.18),
        (3.58, 1.18),
        (3.58, 2.04),
        (3.44, 2.76),
        (1.80, 2.78),
    ];
    push_extruded_x_profile(&mut hull, &cab_profile, -1.20, 1.20, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);

    // Front grille + split flat windshield + side windows + mirrors + roof hatch.
    push_box(&mut hull, Vec3::new(0.0, 1.58, 3.59), Vec3::new(1.76, 0.50, 0.05), COL_GRILLE, MAT_METAL, ROLE_FIXED);
    let ws_rot = Quat::from_rotation_x(-0.18);
    push_rotated_box(&mut hull, Vec3::new(0.0, 2.38, 3.50), Vec3::new(2.04, 0.54, 0.06), ws_rot, COL_GLASS, MAT_GLASS, ROLE_FIXED);
    for px in [-1.02, 0.0, 1.02] {
        push_rotated_box(&mut hull, Vec3::new(px, 2.38, 3.52), Vec3::new(0.08, 0.58, 0.08), ws_rot, COL_ARMOR_DARK, MAT_PAINT, ROLE_PRIMARY);
    }
    for sx in [-1.0_f32, 1.0_f32] {
        push_box(&mut hull, Vec3::new(sx * 1.21, 2.34, 2.68), Vec3::new(0.04, 0.48, 0.96), COL_GLASS, MAT_GLASS, ROLE_FIXED);
        push_box(&mut hull, Vec3::new(sx * 1.35, 2.34, 3.24), Vec3::new(0.28, 0.04, 0.04), COL_GUNMETAL, MAT_METAL, ROLE_FIXED);
        push_box(&mut hull, Vec3::new(sx * 1.47, 2.26, 3.24), Vec3::new(0.05, 0.30, 0.14), COL_GUNMETAL, MAT_METAL, ROLE_FIXED);
    }
    push_hatch(&mut hull, Vec3::new(-0.48, 2.78, 2.52), 0.26, 0.06, ROLE_PRIMARY);
    push_capped_cylinder(&mut hull, Vec3::new(-1.22, 1.60, 1.84), Vec3::new(-1.22, 2.98, 1.84), 0.055, 0.055, 8, COL_EXHAUST, MAT_METAL, ROLE_FIXED);

    // Long cargo flatbed + drop sides + arched canvas canopy (`ROLE_SECONDARY`).
    push_box(&mut hull, Vec3::new(0.0, 1.26, -1.26), Vec3::new(2.46, 0.20, 4.72), COL_ARMOR_DARK, MAT_PAINT, ROLE_PRIMARY);
    for sx in [-1.0_f32, 1.0_f32] {
        push_box(&mut hull, Vec3::new(sx * 1.19, 1.64, -1.26), Vec3::new(0.08, 0.56, 4.70), COL_ARMOR_MID, MAT_PAINT, ROLE_PRIMARY);
        for i in 0..6 {
            let rz = -3.38 + i as f32 * 0.85;
            push_box(&mut hull, Vec3::new(sx * 1.24, 1.64, rz), Vec3::new(0.04, 0.54, 0.08), COL_GUNMETAL, MAT_METAL, ROLE_FIXED);
        }
    }
    push_box(&mut hull, Vec3::new(0.0, 1.64, -3.60), Vec3::new(2.38, 0.56, 0.08), COL_ARMOR_DARK, MAT_PAINT, ROLE_PRIMARY);

    let tarp_xy = [
        (-1.20, 1.90),
        (1.20, 1.90),
        (1.18, 2.66),
        (0.90, 2.96),
        (0.36, 3.08),
        (-0.36, 3.08),
        (-0.90, 2.96),
        (-1.18, 2.66),
    ];
    push_extruded_z_profile(&mut hull, &tarp_xy, -3.60, 1.10, COL_ACCENT, MAT_PAINT, ROLE_SECONDARY);
    for i in 0..6 {
        let hz = -3.32 + i as f32 * 0.84;
        push_extruded_z_profile(&mut hull, &tarp_xy, hz - 0.04, hz + 0.04, COL_ACCENT_DARK, MAT_PAINT, ROLE_SECONDARY);
    }
    push_box(&mut hull, Vec3::new(0.0, 2.48, -3.62), Vec3::new(1.52, 0.96, 0.05), COL_ACCENT_DARK, MAT_PAINT, ROLE_SECONDARY);
    push_headlights_and_tails(&mut hull, 0.98, 1.16, 3.56, 1.04, 1.20, -3.62);

    UnitMeshPair {
        hull,
        turret: None,
        turret_pivot: [0.0, 0.0, 0.0],
        muzzle_offset: [0.0, 2.1, 3.65],
    }
}

pub(crate) fn build_z10_heli() -> UnitMeshPair {
    let mut hull = MeshData::new();

    // 3-point taildragger landing gear grounded strictly at y = 0.0.
    for sx in [-1.0_f32, 1.0_f32] {
        push_wheel(&mut hull, Vec3::new(sx * 1.04, 0.32, 1.68), 0.32, 0.22, 12, false, COL_GUNMETAL_LIGHT, ROLE_FIXED);
        push_capped_cylinder(&mut hull, Vec3::new(sx * 1.00, 0.32, 1.68), Vec3::new(sx * 0.60, 1.30, 1.36), 0.075, 0.088, 8, COL_GUNMETAL, MAT_METAL, ROLE_FIXED);
    }
    push_wheel(&mut hull, Vec3::new(0.0, 0.22, -6.78), 0.22, 0.16, 10, false, COL_GUNMETAL_LIGHT, ROLE_FIXED);
    push_capped_cylinder(&mut hull, Vec3::new(0.0, 0.22, -6.78), Vec3::new(0.0, 1.92, -6.62), 0.048, 0.062, 6, COL_GUNMETAL, MAT_METAL, ROLE_FIXED);

    // Sleek faceted narrow tandem-cockpit WZ-10 fuselage (~14.2m overall).
    let fuse_profile = [
        (-1.85, 1.38),
        (1.62, 1.16),
        (4.12, 1.22),
        (5.68, 1.48),
        (5.96, 1.66),
        (4.82, 1.96),
        (3.12, 2.28),
        (1.62, 2.74),
        (-1.35, 2.74),
        (-1.95, 2.38),
    ];
    push_extruded_x_profile(&mut hull, &fuse_profile, -0.64, 0.64, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);

    // Chined nose EO/FLIR ball & chin-mounted 23mm chain gun turret.
    push_capped_cylinder(&mut hull, Vec3::new(0.0, 1.50, 5.45), Vec3::new(0.0, 1.50, 5.96), 0.24, 0.18, 10, COL_GUNMETAL, MAT_METAL, ROLE_FIXED);
    push_box(&mut hull, Vec3::new(0.0, 1.50, 5.96), Vec3::new(0.22, 0.16, 0.06), COL_OPTIC_LENS, MAT_GLASS, ROLE_FIXED);
    // Chin 23mm cannon turret.
    push_capped_cylinder(&mut hull, Vec3::new(0.0, 0.96, 4.32), Vec3::new(0.0, 1.20, 4.32), 0.20, 0.22, 10, COL_GUNMETAL, MAT_METAL, ROLE_FIXED);
    push_capped_cylinder(&mut hull, Vec3::new(0.0, 1.04, 4.32), Vec3::new(0.0, 1.04, 5.56), 0.036, 0.026, 8, COL_GUNMETAL_LIGHT, MAT_METAL, ROLE_FIXED);

    // Tandem flat-pane armored glass cockpit canopy (`MAT_GLASS`).
    let canopy_profile = [
        (1.26, 2.22),
        (4.38, 1.92),
        (3.56, 2.54),
        (2.32, 2.86),
        (1.42, 2.78),
    ];
    push_extruded_x_profile(&mut hull, &canopy_profile, -0.54, 0.54, COL_GLASS, MAT_GLASS, ROLE_FIXED);
    push_rotated_box(&mut hull, Vec3::new(0.0, 2.50, 2.94), Vec3::new(1.12, 0.08, 0.10), Quat::from_rotation_x(-0.32), COL_ARMOR_DARK, MAT_PAINT, ROLE_PRIMARY);
    push_box(&mut hull, Vec3::new(0.0, 2.96, 2.50), Vec3::new(0.04, 0.24, 0.14), COL_GUNMETAL, MAT_METAL, ROLE_FIXED);

    // Twin engine pods + side intakes + upturned IR-suppressing exhausts.
    for sx in [-1.0_f32, 1.0_f32] {
        push_capped_cylinder(&mut hull, Vec3::new(sx * 0.62, 2.48, -1.62), Vec3::new(sx * 0.62, 2.48, 1.38), 0.34, 0.30, 10, COL_ARMOR_MID, MAT_PAINT, ROLE_PRIMARY);
        push_capped_cylinder(&mut hull, Vec3::new(sx * 0.62, 2.48, 1.34), Vec3::new(sx * 0.62, 2.48, 1.44), 0.24, 0.24, 10, COL_RUBBER_DARK, MAT_RUBBER, ROLE_FIXED);
        push_box(&mut hull, Vec3::new(sx * 0.72, 2.56, -1.78), Vec3::new(0.28, 0.32, 0.68), COL_EXHAUST, MAT_METAL, ROLE_FIXED);
        push_box(&mut hull, Vec3::new(sx * 0.72, 1.48, 0.85), Vec3::new(0.26, 0.40, 2.32), COL_ACCENT_DARK, MAT_PAINT, ROLE_SECONDARY);
    }

    // Stub weapon wings with anhedral tips + 4-tube AKD-10 ATGM pods + outer TY-90/rocket pods.
    for sx in [-1.0_f32, 1.0_f32] {
        push_wing_panel(
            &mut hull,
            Vec3::new(sx * 0.60, 1.82, 1.12),
            Vec3::new(sx * 0.60, 1.82, -0.18),
            Vec3::new(sx * 2.46, 1.62, 0.76),
            Vec3::new(sx * 2.46, 1.62, -0.14),
            0.18,
            0.11,
            COL_ARMOR_MID,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
        // Inner 4-tube AKD-10 ATGM launcher pod.
        push_box(&mut hull, Vec3::new(sx * 1.48, 1.56, 0.42), Vec3::new(0.10, 0.24, 0.62), COL_GUNMETAL, MAT_METAL, ROLE_FIXED);
        push_box(&mut hull, Vec3::new(sx * 1.48, 1.32, 0.44), Vec3::new(0.42, 0.36, 1.58), COL_ACCENT, MAT_PAINT, ROLE_SECONDARY);
        for (ox, oy) in [(-0.10, -0.08), (0.10, -0.08), (-0.10, 0.08), (0.10, 0.08)] {
            push_capped_cylinder(
                &mut hull,
                Vec3::new(sx * 1.48 + ox, 1.32 + oy, 1.18),
                Vec3::new(sx * 1.48 + ox, 1.32 + oy, 1.30),
                0.072,
                0.068,
                8,
                COL_RUBBER_DARK,
                MAT_RUBBER,
                ROLE_FIXED,
            );
        }
        // Outer rocket / TY-90 AA pod.
        push_box(&mut hull, Vec3::new(sx * 2.20, 1.48, 0.34), Vec3::new(0.08, 0.22, 0.48), COL_GUNMETAL, MAT_METAL, ROLE_FIXED);
        push_capped_cylinder(&mut hull, Vec3::new(sx * 2.20, 1.30, -0.42), Vec3::new(sx * 2.20, 1.30, 1.14), 0.14, 0.14, 10, COL_ACCENT_DARK, MAT_PAINT, ROLE_SECONDARY);
    }

    // Slender tail boom, vertical tail fin, horizontal stabilizer & 4-blade X-pattern tail rotor.
    let boom_bot = [(-0.32, -1.78), (0.32, -1.78), (0.16, -6.92), (-0.16, -6.92)];
    let boom_top = [(-0.24, -1.78), (0.24, -1.78), (0.12, -6.92), (-0.12, -6.92)];
    push_frustum_y_polygon(&mut hull, &boom_bot, &boom_top, 1.94, 2.48, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);

    push_wing_panel(&mut hull, Vec3::new(0.0, 2.02, -5.82), Vec3::new(0.0, 2.02, -7.24), Vec3::new(0.0, 3.74, -6.76), Vec3::new(0.0, 3.74, -7.70), 0.22, 0.10, COL_ARMOR_HI, MAT_PAINT, ROLE_PRIMARY);
    push_box(&mut hull, Vec3::new(0.0, 3.76, -7.24), Vec3::new(0.12, 0.14, 0.88), COL_TAILLIGHT, MAT_GLASS, ROLE_FIXED);
    for sx in [-1.0_f32, 1.0_f32] {
        push_wing_panel(&mut hull, Vec3::new(sx * 0.16, 2.24, -5.80), Vec3::new(sx * 0.16, 2.24, -6.46), Vec3::new(sx * 1.34, 2.24, -6.16), Vec3::new(sx * 1.34, 2.24, -6.66), 0.09, 0.06, COL_ARMOR_MID, MAT_PAINT, ROLE_PRIMARY);
    }
    let tr_hub = Vec3::new(-0.24, 2.98, -7.08);
    push_capped_cylinder(&mut hull, Vec3::new(-0.08, 2.98, -7.08), Vec3::new(-0.34, 2.98, -7.08), 0.11, 0.09, 8, COL_GUNMETAL, MAT_METAL, ROLE_FIXED);
    for a in [0.45_f32, 1.95, 3.59, 5.09] {
        push_rotated_box(&mut hull, tr_hub + Vec3::new(-0.06, a.cos() * 0.56, a.sin() * 0.56), Vec3::new(0.03, 1.08, 0.14), Quat::from_rotation_x(-a), COL_RUBBER_DARK, MAT_RUBBER, ROLE_FIXED);
    }

    // Mast shaft housing.
    push_capped_cylinder(&mut hull, Vec3::new(0.0, 2.66, 0.35), Vec3::new(0.0, 3.16, 0.35), 0.24, 0.16, 10, COL_GUNMETAL, MAT_METAL, ROLE_FIXED);

    // `turret` = 5-blade main rotor spinning around Y (`span > 11.4m` in X & Z).
    let mut turret = MeshData::new();
    push_capped_cylinder(&mut turret, Vec3::new(0.0, -0.04, 0.0), Vec3::new(0.0, 0.44, 0.0), 0.32, 0.28, 12, COL_GUNMETAL, MAT_METAL, ROLE_FIXED);
    for b in 0..5 {
        let yaw = (b as f32) * (TAU / 5.0);
        push_rotor_blade(&mut turret, Vec3::new(0.0, 0.22, 0.0), yaw, 0.36, 6.45, 0.36, 0.055, 0.07);
    }

    UnitMeshPair {
        hull,
        turret: Some(turret),
        turret_pivot: [0.0, 3.15, 0.35],
        muzzle_offset: [0.0, 1.04, 5.58],
    }
}

pub(crate) fn build_z8_heli() -> UnitMeshPair {
    let mut hull = MeshData::new();

    // Heavy tricycle wheeled gear grounded strictly at y = 0.0.
    for sx in [-1.52_f32, 1.52] {
        push_rotated_box(&mut hull, Vec3::new(sx * 0.78, 0.62, -0.55), Vec3::new(0.14, 0.92, 0.14), Quat::from_rotation_z(sx.signum() * 0.42), COL_GUNMETAL, MAT_METAL, ROLE_FIXED);
        push_wheel(&mut hull, Vec3::new(sx, 0.30, -0.55), 0.30, 0.24, 12, false, COL_WHEEL_HUB, ROLE_FIXED);
    }
    push_box(&mut hull, Vec3::new(0.0, 0.48, 3.55), Vec3::new(0.16, 0.64, 0.16), COL_GUNMETAL, MAT_METAL, ROLE_FIXED);
    for sx in [-0.18_f32, 0.18] {
        push_wheel(&mut hull, Vec3::new(sx, 0.24, 3.55), 0.24, 0.16, 10, false, COL_WHEEL_HUB, ROLE_FIXED);
    }

    // Wide boat-bottom transport fuselage (~18m overall with tail boom).
    push_capped_cylinder(&mut hull, Vec3::new(0.0, 1.88, -2.95), Vec3::new(0.0, 1.88, 3.10), 1.24, 1.24, 12, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);
    push_box(&mut hull, Vec3::new(0.0, 1.40, 0.10), Vec3::new(2.38, 0.98, 5.75), COL_ARMOR_DARK, MAT_PAINT, ROLE_PRIMARY);

    // Wide side sponsons / fuel pods (`ROLE_SECONDARY`).
    for sx in [-1.42_f32, 1.42] {
        push_capped_cylinder(&mut hull, Vec3::new(sx, 1.18, -1.85), Vec3::new(sx, 1.18, 1.45), 0.40, 0.38, 10, COL_ARMOR_MID, MAT_PAINT, ROLE_SECONDARY);
    }

    // Rounded glazed cockpit nose.
    push_capped_cylinder(&mut hull, Vec3::new(0.0, 1.78, 3.10), Vec3::new(0.0, 1.48, 4.65), 0.98, 0.56, 12, COL_ARMOR_HI, MAT_PAINT, ROLE_PRIMARY);
    push_box(&mut hull, Vec3::new(0.0, 2.08, 3.55), Vec3::new(1.62, 0.58, 1.35), COL_GLASS, MAT_GLASS, ROLE_FIXED);

    // Rear loading ramp & stepped cargo bay fairing.
    push_capped_cylinder(&mut hull, Vec3::new(0.0, 1.94, -2.95), Vec3::new(0.0, 2.26, -4.55), 1.04, 0.52, 10, COL_ARMOR_MID, MAT_PAINT, ROLE_PRIMARY);
    push_rotated_box(&mut hull, Vec3::new(0.0, 1.42, -3.72), Vec3::new(1.56, 0.16, 1.65), Quat::from_rotation_x(-0.42), COL_ACCENT_DARK, MAT_PAINT, ROLE_SECONDARY);

    // Tri-turbine top engine cowling: 2 forward intakes + 1 rear-center 3rd turbine intake + 3 exhausts!
    push_box(&mut hull, Vec3::new(0.0, 3.16, 0.25), Vec3::new(1.56, 0.72, 3.85), COL_ARMOR_HI, MAT_PAINT, ROLE_PRIMARY);
    for sx in [-0.48_f32, 0.48] {
        push_capped_cylinder(&mut hull, Vec3::new(sx, 3.18, 2.15), Vec3::new(sx, 3.18, 2.38), 0.26, 0.22, 10, COL_GRILLE, MAT_METAL, ROLE_FIXED);
        push_capped_cylinder(&mut hull, Vec3::new(sx, 3.18, -1.65), Vec3::new(sx, 3.18, -1.96), 0.22, 0.20, 10, COL_EXHAUST, MAT_METAL, ROLE_FIXED);
    }
    // 3rd upper-rear turbine pod.
    push_capped_cylinder(&mut hull, Vec3::new(0.0, 3.68, -1.55), Vec3::new(0.0, 3.68, -0.35), 0.28, 0.24, 10, COL_ARMOR_MID, MAT_PAINT, ROLE_PRIMARY);
    push_capped_cylinder(&mut hull, Vec3::new(0.0, 3.68, -0.35), Vec3::new(0.0, 3.68, -0.18), 0.20, 0.18, 10, COL_GRILLE, MAT_METAL, ROLE_FIXED);
    push_capped_cylinder(&mut hull, Vec3::new(0.0, 3.68, -1.55), Vec3::new(0.0, 3.68, -1.86), 0.22, 0.20, 10, COL_EXHAUST, MAT_METAL, ROLE_FIXED);

    // Long Z-8G tail boom, swept vertical fin + horizontal stabilizer + tail rotor.
    push_capped_cylinder(&mut hull, Vec3::new(0.0, 2.32, -4.15), Vec3::new(0.0, 2.58, -9.85), 0.50, 0.28, 10, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);
    push_wing_panel(&mut hull, Vec3::new(0.0, 2.55, -8.85), Vec3::new(0.0, 2.55, -10.15), Vec3::new(0.0, 4.65, -9.95), Vec3::new(0.0, 4.65, -10.65), 0.20, 0.10, COL_ARMOR_HI, MAT_PAINT, ROLE_SECONDARY);
    push_wing_panel(&mut hull, Vec3::new(-1.72, 2.58, -8.25), Vec3::new(-1.72, 2.58, -8.95), Vec3::new(1.72, 2.58, -8.25), Vec3::new(1.72, 2.58, -8.95), 0.12, 0.12, COL_ARMOR_MID, MAT_PAINT, ROLE_PRIMARY);
    let tr_hub = Vec3::new(-0.26, 4.28, -10.22);
    push_capped_cylinder(&mut hull, Vec3::new(-0.08, 4.28, -10.22), Vec3::new(-0.34, 4.28, -10.22), 0.12, 0.10, 8, COL_GUNMETAL, MAT_METAL, ROLE_FIXED);
    for i in 0..4 {
        let a = (i as f32) * (TAU / 4.0);
        push_rotated_box(&mut hull, tr_hub + Vec3::new(-0.06, a.cos() * 0.62, a.sin() * 0.62), Vec3::new(0.03, 1.18, 0.15), Quat::from_rotation_x(-a), COL_RUBBER_DARK, MAT_RUBBER, ROLE_FIXED);
    }

    push_capped_cylinder(&mut hull, Vec3::new(0.0, 3.28, 0.25), Vec3::new(0.0, 3.96, 0.25), 0.24, 0.20, 10, COL_GUNMETAL, MAT_METAL, ROLE_FIXED);

    // 6-blade main rotor (span > 14m in X & Z).
    let mut turret = MeshData::new();
    push_capped_cylinder(&mut turret, Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.0, 0.48, 0.0), 0.50, 0.42, 12, COL_GUNMETAL, MAT_METAL, ROLE_FIXED);
    for b in 0..6 {
        let ang = (b as f32) * (TAU / 6.0);
        push_rotor_blade(&mut turret, Vec3::new(0.0, 0.30, 0.0), ang, 0.44, 8.20, 0.44, 0.06, 0.08);
    }

    UnitMeshPair {
        hull,
        turret: Some(turret),
        turret_pivot: [0.0, 3.85, 0.25],
        muzzle_offset: [0.0, 1.48, 4.85],
    }
}

pub(crate) fn build_jh7_jet() -> UnitMeshPair {
    let mut hull = MeshData::new();

    // Tricycle landing gear grounded strictly at y = 0.0 (~18m long, ~12.8m span).
    push_wheel(&mut hull, Vec3::new(0.0, 0.26, 4.88), 0.26, 0.18, 12, false, COL_GUNMETAL_LIGHT, ROLE_FIXED);
    push_capped_cylinder(&mut hull, Vec3::new(0.0, 0.26, 4.88), Vec3::new(0.0, 1.62, 4.78), 0.075, 0.090, 8, COL_GUNMETAL, MAT_METAL, ROLE_FIXED);
    for sx in [-1.0_f32, 1.0_f32] {
        push_wheel(&mut hull, Vec3::new(sx * 1.56, 0.42, -1.12), 0.42, 0.26, 12, false, COL_GUNMETAL_LIGHT, ROLE_FIXED);
        push_capped_cylinder(&mut hull, Vec3::new(sx * 1.48, 0.42, -1.12), Vec3::new(sx * 0.92, 1.68, -1.00), 0.090, 0.105, 8, COL_GUNMETAL, MAT_METAL, ROLE_FIXED);
    }

    // Long twin-engine JH-7A strike fighter-bomber fuselage.
    let fuse_profile = [
        (-7.35, 1.62),
        (5.45, 1.58),
        (5.45, 2.72),
        (2.45, 2.94),
        (-5.85, 2.90),
        (-7.35, 2.74),
    ];
    push_extruded_x_profile(&mut hull, &fuse_profile, -0.92, 0.92, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);

    // Pointed radome nose & pitot probe.
    push_capped_cylinder(&mut hull, Vec3::new(0.0, 2.22, 5.40), Vec3::new(0.0, 2.16, 7.05), 0.72, 0.44, 12, COL_ARMOR_HI, MAT_PAINT, ROLE_PRIMARY);
    push_capped_cylinder(&mut hull, Vec3::new(0.0, 2.16, 7.00), Vec3::new(0.0, 2.12, 8.45), 0.44, 0.05, 12, COL_RUBBER_DARK, MAT_RUBBER, ROLE_FIXED);
    push_capped_cylinder(&mut hull, Vec3::new(0.0, 2.12, 8.40), Vec3::new(0.0, 2.12, 8.95), 0.026, 0.010, 6, COL_GUNMETAL_LIGHT, MAT_METAL, ROLE_FIXED);

    // Tandem raised dark glass canopy (`MAT_GLASS`).
    let canopy_profile = [
        (1.85, 2.86),
        (5.05, 2.66),
        (4.25, 3.26),
        (3.05, 3.44),
        (2.05, 3.24),
    ];
    push_extruded_x_profile(&mut hull, &canopy_profile, -0.46, 0.46, COL_GLASS, MAT_GLASS, ROLE_FIXED);
    push_box(&mut hull, Vec3::new(0.0, 3.20, 3.32), Vec3::new(0.94, 0.14, 0.12), COL_ARMOR_DARK, MAT_PAINT, ROLE_PRIMARY);

    // Twin side intakes + twin rear exhaust nozzles.
    for sx in [-1.0_f32, 1.0_f32] {
        push_box(&mut hull, Vec3::new(sx * 1.12, 2.18, -1.65), Vec3::new(0.64, 0.96, 7.45), COL_ARMOR_MID, MAT_PAINT, ROLE_PRIMARY);
        push_box(&mut hull, Vec3::new(sx * 1.12, 2.18, 2.08), Vec3::new(0.52, 0.80, 0.14), COL_GRILLE, MAT_METAL, ROLE_FIXED);
        push_capped_cylinder(&mut hull, Vec3::new(sx * 0.46, 2.18, -7.30), Vec3::new(sx * 0.46, 2.18, -8.15), 0.38, 0.34, 10, COL_EXHAUST, MAT_METAL, ROLE_FIXED);
    }

    // High-mounted swept wings + wingtip PL-5 rails + 6 bomb/missile pylons + twin tails!
    for sx in [-1.0_f32, 1.0_f32] {
        push_wing_panel(
            &mut hull,
            Vec3::new(sx * 0.82, 2.74, 1.65),
            Vec3::new(sx * 0.82, 2.74, -2.15),
            Vec3::new(sx * 6.45, 2.48, -2.15),
            Vec3::new(sx * 6.45, 2.48, -3.55),
            0.26,
            0.10,
            COL_ARMOR_HI,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
        // Wingtip PL-5 AAMs.
        push_capped_cylinder(&mut hull, Vec3::new(sx * 6.48, 2.48, -3.95), Vec3::new(sx * 6.48, 2.48, -1.45), 0.09, 0.05, 8, COL_ACCENT, MAT_PAINT, ROLE_FIXED);

        // 3 underwing bomb/missile pylons per wing (6 total).
        for (px, py, pz, is_tank) in [(2.35_f32, 2.66_f32, -0.85_f32, true), (3.85, 2.58, -1.55, false), (5.20, 2.52, -2.25, false)] {
            push_box(&mut hull, Vec3::new(sx * px, py - 0.24, pz), Vec3::new(0.09, 0.42, 1.05), COL_GUNMETAL, MAT_METAL, ROLE_FIXED);
            if is_tank {
                push_capped_cylinder(&mut hull, Vec3::new(sx * px, py - 0.56, pz - 1.35), Vec3::new(sx * px, py - 0.56, pz + 1.25), 0.24, 0.24, 10, COL_ACCENT, MAT_PAINT, ROLE_SECONDARY);
                push_capped_cylinder(&mut hull, Vec3::new(sx * px, py - 0.56, pz + 1.23), Vec3::new(sx * px, py - 0.56, pz + 1.72), 0.24, 0.05, 10, COL_ACCENT, MAT_PAINT, ROLE_SECONDARY);
            } else {
                push_capped_cylinder(&mut hull, Vec3::new(sx * px, py - 0.50, pz - 0.92), Vec3::new(sx * px, py - 0.50, pz + 0.92), 0.14, 0.10, 8, COL_ACCENT_DARK, MAT_PAINT, ROLE_SECONDARY);
            }
        }

        // Low all-moving horizontal tailplanes.
        push_wing_panel(
            &mut hull,
            Vec3::new(sx * 0.90, 2.22, -5.25),
            Vec3::new(sx * 0.90, 2.22, -7.15),
            Vec3::new(sx * 3.85, 2.08, -6.75),
            Vec3::new(sx * 3.85, 2.08, -7.65),
            0.14,
            0.07,
            COL_ARMOR_MID,
            MAT_PAINT,
            ROLE_PRIMARY,
        );

        // Twin outward-canted vertical tails (`ROLE_SECONDARY`).
        push_wing_panel(
            &mut hull,
            Vec3::new(sx * 0.72, 2.74, -4.65),
            Vec3::new(sx * 0.72, 2.74, -7.25),
            Vec3::new(sx * 1.18, 5.12, -6.55),
            Vec3::new(sx * 1.18, 5.12, -7.65),
            0.18,
            0.09,
            COL_ARMOR_HI,
            MAT_PAINT,
            ROLE_SECONDARY,
        );
    }

    UnitMeshPair {
        hull,
        turret: None,
        turret_pivot: [0.0, 0.0, 0.0],
        muzzle_offset: [0.0, 2.12, 8.48],
    }
}

pub(crate) fn build_j10c_jet() -> UnitMeshPair {
    let mut hull = MeshData::new();

    // Tricycle landing gear grounded strictly at y = 0.0.
    push_wheel(&mut hull, Vec3::new(0.0, 0.25, 3.82), 0.25, 0.18, 12, false, COL_GUNMETAL_LIGHT, ROLE_FIXED);
    push_capped_cylinder(&mut hull, Vec3::new(0.0, 0.25, 3.82), Vec3::new(0.0, 1.38, 3.74), 0.07, 0.085, 8, COL_GUNMETAL, MAT_METAL, ROLE_FIXED);
    for sx in [-1.0_f32, 1.0_f32] {
        push_wheel(&mut hull, Vec3::new(sx * 1.34, 0.36, -1.45), 0.36, 0.22, 12, false, COL_GUNMETAL_LIGHT, ROLE_FIXED);
        push_capped_cylinder(&mut hull, Vec3::new(sx * 1.28, 0.36, -1.45), Vec3::new(sx * 0.78, 1.44, -1.35), 0.085, 0.10, 8, COL_GUNMETAL, MAT_METAL, ROLE_FIXED);
    }

    // Sleek area-ruled single-engine J-10C fuselage.
    push_capped_cylinder(&mut hull, Vec3::new(0.0, 1.62, -5.65), Vec3::new(0.0, 1.62, 4.95), 0.84, 0.72, 14, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);
    // Pointed radome nose cone & pitot probe.
    push_capped_cylinder(&mut hull, Vec3::new(0.0, 1.62, 4.90), Vec3::new(0.0, 1.54, 7.95), 0.72, 0.05, 14, COL_ARMOR_HI, MAT_PAINT, ROLE_PRIMARY);
    push_capped_cylinder(&mut hull, Vec3::new(0.0, 1.54, 7.90), Vec3::new(0.0, 1.54, 8.48), 0.024, 0.010, 6, COL_GUNMETAL_LIGHT, MAT_METAL, ROLE_FIXED);

    // Frameless bubble canopy (`MAT_GLASS`) + dorsal avionics spine.
    push_capped_cylinder(&mut hull, Vec3::new(0.0, 2.26, 2.75), Vec3::new(0.0, 2.12, 4.95), 0.44, 0.15, 12, COL_GLASS, MAT_GLASS, ROLE_FIXED);
    push_box(&mut hull, Vec3::new(0.0, 2.34, -0.65), Vec3::new(0.48, 0.34, 6.20), COL_ARMOR_MID, MAT_PAINT, ROLE_PRIMARY);

    // Signature ventral chin DSI intake under forward fuselage.
    push_box(&mut hull, Vec3::new(0.0, 1.02, 1.95), Vec3::new(1.06, 0.56, 3.85), COL_ARMOR_DARK, MAT_PAINT, ROLE_PRIMARY);
    push_box(&mut hull, Vec3::new(0.0, 1.02, 3.92), Vec3::new(0.92, 0.44, 0.16), COL_GRILLE, MAT_METAL, ROLE_FIXED);

    // Single WS-10B afterburner exhaust nozzle.
    push_capped_cylinder(&mut hull, Vec3::new(0.0, 1.62, -5.60), Vec3::new(0.0, 1.62, -6.52), 0.52, 0.44, 14, COL_EXHAUST, MAT_METAL, ROLE_FIXED);

    // Close-coupled forward canards & large cropped delta main wings + PL-15/PL-10 missiles.
    for sx in [-1.0_f32, 1.0_f32] {
        push_wing_panel(
            &mut hull,
            Vec3::new(sx * 0.58, 1.82, 4.15),
            Vec3::new(sx * 0.58, 1.82, 2.95),
            Vec3::new(sx * 2.18, 1.86, 3.22),
            Vec3::new(sx * 2.18, 1.86, 2.68),
            0.10,
            0.06,
            COL_ARMOR_HI,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
        push_wing_panel(
            &mut hull,
            Vec3::new(sx * 0.68, 1.54, 1.35),
            Vec3::new(sx * 0.68, 1.54, -3.75),
            Vec3::new(sx * 5.15, 1.44, -2.55),
            Vec3::new(sx * 5.15, 1.44, -3.95),
            0.18,
            0.09,
            COL_ARMOR,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
        // Underwing drop tank + PL-15 / PL-10 AAMs.
        push_capped_cylinder(&mut hull, Vec3::new(sx * 1.95, 1.18, -2.35), Vec3::new(sx * 1.95, 1.18, 0.65), 0.22, 0.08, 10, COL_ACCENT, MAT_PAINT, ROLE_SECONDARY);
        push_capped_cylinder(&mut hull, Vec3::new(sx * 3.45, 1.28, -2.85), Vec3::new(sx * 3.45, 1.28, 0.25), 0.10, 0.05, 8, COL_ARMOR_HI, MAT_PAINT, ROLE_FIXED);
        push_capped_cylinder(&mut hull, Vec3::new(sx * 5.18, 1.44, -4.15), Vec3::new(sx * 5.18, 1.44, -1.65), 0.09, 0.05, 8, COL_ARMOR_HI, MAT_PAINT, ROLE_FIXED);
    }

    // Single tall swept J-10C vertical tail fin + ventral strakes.
    push_wing_panel(
        &mut hull,
        Vec3::new(0.0, 2.32, -2.55),
        Vec3::new(0.0, 2.32, -5.55),
        Vec3::new(0.0, 5.15, -4.85),
        Vec3::new(0.0, 5.15, -5.85),
        0.18,
        0.09,
        COL_ARMOR_HI,
        MAT_PAINT,
        ROLE_SECONDARY,
    );

    UnitMeshPair {
        hull,
        turret: None,
        turret_pivot: [0.0, 0.0, 0.0],
        muzzle_offset: [0.0, 1.54, 7.98],
    }
}

pub(crate) fn build_gql111_avlb() -> UnitMeshPair {
    let mut hull = MeshData::new();

    // Heavy tracked chassis grounded strictly at y = 0.0.
    for sx in [-1.0_f32, 1.0_f32] {
        push_track_assembly(&mut hull, sx * 1.28, 0.58, -2.35, 2.35, 6, 0.36, -2.96, 0.62, 0.34, 2.96, 0.66, 0.32, 0.10, true);
    }
    push_box(&mut hull, Vec3::new(0.0, 0.74, 0.0), Vec3::new(2.24, 0.68, 6.15), COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);
    push_rotated_box(&mut hull, Vec3::new(0.0, 0.88, 2.98), Vec3::new(2.18, 0.40, 1.20), Quat::from_rotation_x(0.46), COL_ARMOR_HI, MAT_PAINT, ROLE_PRIMARY);
    push_box(&mut hull, Vec3::new(0.0, 1.16, 0.18), Vec3::new(3.04, 0.16, 6.10), COL_ARMOR_DARK, MAT_PAINT, ROLE_PRIMARY);

    // Hydraulic front launch jib & rear bridge support cradle.
    push_box(&mut hull, Vec3::new(0.0, 1.54, 2.52), Vec3::new(1.82, 0.58, 0.84), COL_GUNMETAL, MAT_METAL, ROLE_FIXED);
    push_rotated_box(&mut hull, Vec3::new(0.0, 1.48, 3.22), Vec3::new(0.44, 0.44, 1.38), Quat::from_rotation_x(-0.35), COL_GUNMETAL_LIGHT, MAT_METAL, ROLE_FIXED);
    for sx in [-0.95_f32, 0.95] {
        push_box(&mut hull, Vec3::new(sx, 1.60, -2.12), Vec3::new(0.28, 0.76, 0.55), COL_GUNMETAL, MAT_METAL, ROLE_FIXED);
    }

    // Folded 2-part horizontal scissor bridge stack riding above the hull.
    for side in [-0.96_f32, 0.96] {
        push_box(&mut hull, Vec3::new(side, 2.00, 0.10), Vec3::new(0.86, 0.42, 8.65), COL_ARMOR_MID, MAT_METAL, ROLE_SECONDARY);
        push_box(&mut hull, Vec3::new(side, 2.48, 0.10), Vec3::new(0.86, 0.42, 8.65), COL_ARMOR_HI, MAT_METAL, ROLE_SECONDARY);
        for k in -3..=3 {
            let z = (k as f32) * 1.15;
            push_box(&mut hull, Vec3::new(side + side.signum() * 0.44, 2.24, z), Vec3::new(0.08, 0.92, 0.14), COL_GUNMETAL, MAT_METAL, ROLE_FIXED);
        }
    }
    push_headlights_and_tails(&mut hull, 1.10, 1.12, 3.12, 1.12, 1.12, -3.10);

    UnitMeshPair {
        hull,
        turret: None,
        turret_pivot: [0.0, 0.0, 0.0],
        muzzle_offset: [0.0, 2.2, 4.45],
    }
}

fn push_pla_soldier(m: &mut MeshData, offset: Vec3, yaw: f32, has_pf98: bool) {
    let rot = Quat::from_rotation_y(yaw);
    let pt = |v: Vec3| offset + rot * v;

    // Boots grounded strictly at y = 0.0.
    let l_foot = Vec3::new(0.14, 0.0, 0.09);
    let r_foot = Vec3::new(-0.14, 0.0, -0.09);
    push_rotated_box(m, pt(l_foot + Vec3::new(0.0, 0.055, 0.04)), Vec3::new(0.11, 0.11, 0.27), rot, COL_RUBBER_DARK, MAT_RUBBER, ROLE_FIXED);
    push_rotated_box(m, pt(r_foot + Vec3::new(0.0, 0.055, 0.04)), Vec3::new(0.11, 0.11, 0.27), rot, COL_RUBBER_DARK, MAT_RUBBER, ROLE_FIXED);

    // Legs & kneepads.
    let l_knee = Vec3::new(0.14, 0.48, 0.07);
    let r_knee = Vec3::new(-0.14, 0.47, -0.02);
    let l_hip = Vec3::new(0.12, 0.89, 0.0);
    let r_hip = Vec3::new(-0.12, 0.89, 0.0);
    push_capped_cylinder(m, pt(l_foot + Vec3::Y * 0.09), pt(l_knee), 0.074, 0.084, 8, COL_ARMOR_MID, MAT_PAINT, ROLE_PRIMARY);
    push_capped_cylinder(m, pt(l_knee), pt(l_hip), 0.088, 0.100, 8, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);
    push_capped_cylinder(m, pt(r_foot + Vec3::Y * 0.09), pt(r_knee), 0.074, 0.084, 8, COL_ARMOR_MID, MAT_PAINT, ROLE_PRIMARY);
    push_capped_cylinder(m, pt(r_knee), pt(r_hip), 0.088, 0.100, 8, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);
    push_rotated_box(m, pt(l_knee + Vec3::new(0.0, 0.0, 0.08)), Vec3::new(0.095, 0.11, 0.045), rot, COL_ACCENT_DARK, MAT_RUBBER, ROLE_SECONDARY);
    push_rotated_box(m, pt(r_knee + Vec3::new(0.0, 0.0, 0.08)), Vec3::new(0.095, 0.11, 0.045), rot, COL_ACCENT_DARK, MAT_RUBBER, ROLE_SECONDARY);

    // Pelvis, Type-21 armored vest & chest mag pouches + tactical backpack.
    push_rotated_box(m, pt(Vec3::new(0.0, 0.93, 0.0)), Vec3::new(0.36, 0.18, 0.24), rot, COL_ARMOR_DARK, MAT_PAINT, ROLE_PRIMARY);
    push_rotated_box(m, pt(Vec3::new(0.0, 1.23, 0.0)), Vec3::new(0.42, 0.46, 0.26), rot, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);
    push_rotated_box(m, pt(Vec3::new(0.0, 1.22, 0.02)), Vec3::new(0.40, 0.39, 0.30), rot, COL_ACCENT, MAT_PAINT, ROLE_SECONDARY);
    for px in [-0.11_f32, 0.0, 0.11] {
        push_rotated_box(m, pt(Vec3::new(px, 1.13, 0.18)), Vec3::new(0.082, 0.14, 0.065), rot, COL_ACCENT_DARK, MAT_PAINT, ROLE_SECONDARY);
    }
    push_rotated_box(m, pt(Vec3::new(0.0, 1.23, -0.22)), Vec3::new(0.32, 0.38, 0.18), rot, COL_ACCENT_DARK, MAT_PAINT, ROLE_SECONDARY);

    // Neck, head (skin), PLA Type-19 helmet + tactical goggles.
    push_capped_cylinder(m, pt(Vec3::new(0.0, 1.46, 0.0)), pt(Vec3::new(0.0, 1.55, 0.01)), 0.062, 0.058, 8, COL_SKIN, MAT_PAINT, ROLE_FIXED);
    push_capped_cylinder(m, pt(Vec3::new(0.0, 1.54, 0.02)), pt(Vec3::new(0.0, 1.70, 0.02)), 0.098, 0.092, 10, COL_SKIN, MAT_PAINT, ROLE_FIXED);
    push_capped_cylinder(m, pt(Vec3::new(0.0, 1.62, 0.0)), pt(Vec3::new(0.0, 1.74, 0.0)), 0.145, 0.138, 12, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);
    push_capped_cylinder(m, pt(Vec3::new(0.0, 1.74, 0.0)), pt(Vec3::new(0.0, 1.81, 0.0)), 0.136, 0.072, 10, COL_ARMOR_HI, MAT_PAINT, ROLE_PRIMARY);
    push_rotated_box(m, pt(Vec3::new(0.0, 1.69, 0.146)), Vec3::new(0.17, 0.062, 0.045), rot, COL_GLASS, MAT_GLASS, ROLE_FIXED);

    if has_pf98 {
        // Arms gripping shoulder-mounted PF-98 120mm anti-tank rocket launcher (-X shoulder).
        let l_shoulder = Vec3::new(0.24, 1.38, 0.0);
        let r_shoulder = Vec3::new(-0.24, 1.38, 0.0);
        let l_elbow = Vec3::new(0.12, 1.24, 0.24);
        let r_elbow = Vec3::new(-0.30, 1.26, 0.14);
        let l_hand = Vec3::new(-0.18, 1.44, 0.36);
        let r_hand = Vec3::new(-0.24, 1.42, 0.14);
        push_capped_cylinder(m, pt(l_shoulder), pt(l_elbow), 0.066, 0.056, 8, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);
        push_capped_cylinder(m, pt(l_elbow), pt(l_hand), 0.054, 0.044, 8, COL_ARMOR_MID, MAT_PAINT, ROLE_PRIMARY);
        push_capped_cylinder(m, pt(r_shoulder), pt(r_elbow), 0.066, 0.056, 8, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);
        push_capped_cylinder(m, pt(r_elbow), pt(r_hand), 0.054, 0.044, 8, COL_ARMOR_MID, MAT_PAINT, ROLE_PRIMARY);

        // PF-98 120mm shoulder-fired rocket launcher tube + flared venturi + optic.
        let lx = -0.22;
        let ly = 1.50;
        push_capped_cylinder(m, pt(Vec3::new(lx, ly, -0.58)), pt(Vec3::new(lx, ly, 0.88)), 0.072, 0.072, 10, COL_ACCENT, MAT_PAINT, ROLE_SECONDARY);
        push_capped_cylinder(m, pt(Vec3::new(lx, ly, -0.72)), pt(Vec3::new(lx, ly, -0.58)), 0.095, 0.072, 10, COL_GUNMETAL, MAT_METAL, ROLE_FIXED);
        push_capped_cylinder(m, pt(Vec3::new(lx, ly, 0.86)), pt(Vec3::new(lx, ly, 0.98)), 0.082, 0.078, 10, COL_GUNMETAL, MAT_METAL, ROLE_FIXED);
        push_rotated_box(m, pt(Vec3::new(lx + 0.09, ly + 0.04, 0.24)), Vec3::new(0.08, 0.09, 0.18), rot, COL_GUNMETAL_LIGHT, MAT_METAL, ROLE_FIXED);
    } else {
        // Arms in low-ready aiming stance gripping bullpup QBZ-95 rifle.
        let l_shoulder = Vec3::new(0.24, 1.38, 0.0);
        let r_shoulder = Vec3::new(-0.24, 1.38, 0.0);
        let l_elbow = Vec3::new(0.18, 1.20, 0.24);
        let r_elbow = Vec3::new(-0.24, 1.17, 0.10);
        let l_hand = Vec3::new(-0.04, 1.27, 0.44);
        let r_hand = Vec3::new(-0.10, 1.23, 0.24);
        push_capped_cylinder(m, pt(l_shoulder), pt(l_elbow), 0.066, 0.056, 8, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);
        push_capped_cylinder(m, pt(l_elbow), pt(l_hand), 0.054, 0.044, 8, COL_ARMOR_MID, MAT_PAINT, ROLE_PRIMARY);
        push_capped_cylinder(m, pt(r_shoulder), pt(r_elbow), 0.066, 0.056, 8, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);
        push_capped_cylinder(m, pt(r_elbow), pt(r_hand), 0.054, 0.044, 8, COL_ARMOR_MID, MAT_PAINT, ROLE_PRIMARY);

        // Bullpup QBZ-95 rifle with signature raised carry handle & rear curved mag.
        let gx = -0.08;
        let gy = 1.29;
        push_rotated_box(m, pt(Vec3::new(gx, gy, 0.28)), Vec3::new(0.050, 0.085, 0.54), rot, COL_GUNMETAL, MAT_METAL, ROLE_FIXED);
        push_rotated_box(m, pt(Vec3::new(gx, gy + 0.08, 0.30)), Vec3::new(0.034, 0.034, 0.32), rot, COL_GUNMETAL, MAT_METAL, ROLE_FIXED);
        push_rotated_box(
            m,
            pt(Vec3::new(gx, gy - 0.09, 0.12)),
            Vec3::new(0.030, 0.15, 0.064),
            rot * Quat::from_rotation_x(-0.22),
            COL_RUBBER_DARK,
            MAT_RUBBER,
            ROLE_FIXED,
        );
        push_capped_cylinder(m, pt(Vec3::new(gx, gy + 0.01, 0.54)), pt(Vec3::new(gx, gy + 0.01, 0.84)), 0.014, 0.012, 6, COL_GUNMETAL_LIGHT, MAT_METAL, ROLE_FIXED);
    }
}

pub(crate) fn build_infantry_chn() -> UnitMeshPair {
    let mut m = MeshData::new();

    // 3-soldier PLA rifle & PF-98 anti-tank squad grounded strictly at y = 0.0.
    push_pla_soldier(&mut m, Vec3::new(0.0, 0.0, 0.24), 0.0, false);
    push_pla_soldier(&mut m, Vec3::new(0.74, 0.0, -0.28), 0.08, false);
    push_pla_soldier(&mut m, Vec3::new(-0.74, 0.0, -0.24), -0.06, true);

    UnitMeshPair {
        hull: m,
        turret: None,
        turret_pivot: [0.0, 0.0, 0.0],
        muzzle_offset: [-0.08, 1.30, 1.08],
    }
}
