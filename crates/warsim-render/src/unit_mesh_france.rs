use crate::mesh::MeshData;
use crate::unit_mesh::*;
use glam::{Quat, Vec3};
use std::f32::consts::TAU;

// ============================================================================
// FRANCE (Armee de Terre / ALAT / Armee de l'Air)
// ============================================================================

pub(crate) fn build_leclerc() -> UnitMeshPair {
    let mut hull = MeshData::new();

    // 6 roadwheels per side (distinctive Leclerc 6-wheel suspension) grounded at y = 0.0.
    for sx in [-1.0_f32, 1.0_f32] {
        push_track_assembly(
            &mut hull,
            sx * 1.42,
            0.60,
            -2.18,
            2.18,
            6,
            0.36,
            -2.88,
            0.66,
            0.32,
            2.94,
            0.72,
            0.30,
            0.08,
            true,
        );
    }

    // Lower hull belly tub (~6.88m hull length).
    let tub_profile = [
        (-3.36, 0.42),
        (2.58, 0.42),
        (3.46, 0.90),
        (1.88, 1.44),
        (-3.40, 1.44),
        (-3.42, 0.94),
    ];
    push_extruded_x_profile(&mut hull, &tub_profile, -1.08, 1.08, COL_ARMOR_DARK, MAT_PAINT, ROLE_PRIMARY);

    // Wide upper hull deck spanning over tracks & sponsons.
    let upper_profile = [
        (-3.46, 0.94),
        (3.48, 0.90),
        (1.92, 1.45),
        (-3.42, 1.46),
    ];
    push_extruded_x_profile(&mut hull, &upper_profile, -1.80, 1.80, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);

    // Modular composite side skirts (thick forward armor + 6 segmented panels).
    for sx in [-1.0_f32, 1.0_f32] {
        push_box(
            &mut hull,
            Vec3::new(sx * 1.80, 0.88, 1.68),
            Vec3::new(0.11, 0.72, 2.04),
            COL_ARMOR_MID,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
        for i in 0..4 {
            let sz = -2.62 + i as f32 * 0.98;
            push_box(
                &mut hull,
                Vec3::new(sx * 1.795, 0.94, sz),
                Vec3::new(0.08, 0.56, 0.92),
                COL_ARMOR,
                MAT_PAINT,
                ROLE_PRIMARY,
            );
        }
        push_box(
            &mut hull,
            Vec3::new(sx * 1.795, 0.62, -0.52),
            Vec3::new(0.06, 0.14, 5.05),
            COL_RUBBER_DARK,
            MAT_RUBBER,
            ROLE_FIXED,
        );
        // Front mudguard fender & rear mudflap.
        push_rotated_box(
            &mut hull,
            Vec3::new(sx * 1.42, 0.86, 3.24),
            Vec3::new(0.74, 0.11, 0.58),
            Quat::from_rotation_x(0.42),
            COL_ARMOR_DARK,
            MAT_PAINT,
            ROLE_SECONDARY,
        );
        push_box(
            &mut hull,
            Vec3::new(sx * 1.42, 0.80, -3.44),
            Vec3::new(0.70, 0.32, 0.08),
            COL_RUBBER_DARK,
            MAT_RUBBER,
            ROLE_FIXED,
        );
    }

    // Front-left (+X) raised driver hood, hatch & 3 periscopes; spare track links on glacis.
    push_box(
        &mut hull,
        Vec3::new(0.68, 1.48, 2.05),
        Vec3::new(0.84, 0.14, 0.82),
        COL_ARMOR_HI,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    push_hatch(&mut hull, Vec3::new(0.68, 1.54, 1.92), 0.25, 0.05, ROLE_PRIMARY);
    for px in [0.48_f32, 0.68, 0.88] {
        push_box(
            &mut hull,
            Vec3::new(px, 1.58, 2.34),
            Vec3::new(0.13, 0.06, 0.08),
            COL_GLASS,
            MAT_GLASS,
            ROLE_FIXED,
        );
    }
    push_box(
        &mut hull,
        Vec3::new(-0.32, 1.15, 2.86),
        Vec3::new(1.10, 0.06, 0.38),
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );

    // Raised rear V8X engine deck with circular grille & side exhausts.
    push_box(
        &mut hull,
        Vec3::new(0.0, 1.52, -2.30),
        Vec3::new(2.58, 0.12, 2.05),
        COL_ARMOR_HI,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    for sx in [-1.0_f32, 1.0_f32] {
        push_capped_cylinder(
            &mut hull,
            Vec3::new(sx * 0.68, 1.57, -2.18),
            Vec3::new(sx * 0.68, 1.61, -2.18),
            0.46,
            0.44,
            12,
            COL_GRILLE,
            MAT_METAL,
            ROLE_FIXED,
        );
        push_box(
            &mut hull,
            Vec3::new(sx * 0.74, 1.56, -3.02),
            Vec3::new(0.88, 0.06, 0.36),
            COL_GRILLE,
            MAT_METAL,
            ROLE_FIXED,
        );
        push_box(
            &mut hull,
            Vec3::new(sx * 0.72, 1.22, -3.46),
            Vec3::new(0.82, 0.34, 0.08),
            COL_EXHAUST,
            MAT_METAL,
            ROLE_FIXED,
        );
        // Rear jettisonable external fuel drums.
        push_capped_cylinder(
            &mut hull,
            Vec3::new(sx * 0.72, 1.24, -3.72),
            Vec3::new(sx * 0.72, 1.24, -3.48),
            0.22,
            0.22,
            10,
            COL_ACCENT_DARK,
            MAT_PAINT,
            ROLE_SECONDARY,
        );
    }

    push_headlights_and_tails(&mut hull, 1.46, 1.15, 3.34, 1.46, 1.20, -3.46);

    // Leclerc angular boxy modular composite turret + rear bustle autoloader (`turret_pivot = [0.0, 1.46, 0.25]`).
    let mut turret = MeshData::new();

    // Central turret body + long boxy autoloader bustle.
    let core_bot = [
        (-1.18, -2.68),
        (1.18, -2.68),
        (1.36, 0.82),
        (0.44, 1.02),
        (-0.44, 1.02),
        (-1.36, 0.82),
    ];
    let core_top = [
        (-1.12, -2.62),
        (1.12, -2.62),
        (1.26, 0.74),
        (0.42, 0.94),
        (-0.42, 0.94),
        (-1.26, 0.74),
    ];
    push_frustum_y_polygon(&mut turret, &core_bot, &core_top, 0.0, 0.76, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);

    // Iconic boxy modular NERA cheek & flank armor blocks (distinctive Leclerc rectangular silhouette).
    for sx in [-1.0_f32, 1.0_f32] {
        // Thick boxy front composite cheek module.
        push_rotated_box(
            &mut turret,
            Vec3::new(sx * 0.94, 0.39, 1.04),
            Vec3::new(0.86, 0.70, 0.78),
            Quat::from_rotation_y(-sx * 0.20),
            COL_ARMOR_HI,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
        // Upper sloped cheek bevel cap.
        push_rotated_box(
            &mut turret,
            Vec3::new(sx * 0.92, 0.68, 0.92),
            Vec3::new(0.82, 0.16, 0.68),
            Quat::from_rotation_y(-sx * 0.20) * Quat::from_rotation_x(0.28),
            COL_ARMOR_MID,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
        // Modular side armor cassettes running along turret flanks.
        push_box(
            &mut turret,
            Vec3::new(sx * 1.46, 0.40, -0.35),
            Vec3::new(0.42, 0.66, 2.35),
            COL_ARMOR_MID,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
        // Side stowage boxes along rear bustle.
        push_box(
            &mut turret,
            Vec3::new(sx * 1.28, 0.42, -2.02),
            Vec3::new(0.30, 0.56, 1.08),
            COL_ACCENT_DARK,
            MAT_PAINT,
            ROLE_SECONDARY,
        );
    }

    // Armored gun mantlet block & coax housing.
    push_box(
        &mut turret,
        Vec3::new(0.0, 0.36, 1.08),
        Vec3::new(0.68, 0.52, 0.62),
        COL_ARMOR_DARK,
        MAT_PAINT,
        ROLE_PRIMARY,
    );

    // HL-60 gunner primary thermal sight recessed on right cheek (-X).
    push_box(
        &mut turret,
        Vec3::new(-0.78, 0.78, 0.78),
        Vec3::new(0.42, 0.30, 0.48),
        COL_ARMOR_MID,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    push_box(
        &mut turret,
        Vec3::new(-0.78, 0.78, 1.01),
        Vec3::new(0.28, 0.20, 0.05),
        COL_OPTIC_LENS,
        MAT_GLASS,
        ROLE_FIXED,
    );

    // Iconic tall HL-70 commander panoramic sight + hatches + autoloader roof blowout panels.
    push_hatch(&mut turret, Vec3::new(0.56, 0.76, -0.22), 0.30, 0.06, ROLE_PRIMARY);
    push_hatch(&mut turret, Vec3::new(-0.56, 0.76, -0.28), 0.30, 0.06, ROLE_PRIMARY);
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.48, 0.76, 0.36),
        Vec3::new(0.48, 1.08, 0.36),
        0.16,
        0.16,
        10,
        COL_ACCENT,
        MAT_PAINT,
        ROLE_SECONDARY,
    );
    push_box(
        &mut turret,
        Vec3::new(0.48, 1.15, 0.38),
        Vec3::new(0.32, 0.24, 0.34),
        COL_ACCENT,
        MAT_PAINT,
        ROLE_SECONDARY,
    );
    push_box(
        &mut turret,
        Vec3::new(0.48, 1.15, 0.55),
        Vec3::new(0.20, 0.14, 0.04),
        COL_OPTIC_LENS,
        MAT_GLASS,
        ROLE_FIXED,
    );
    // Autoloader bustle blowout panels & rear bustle rack.
    push_box(
        &mut turret,
        Vec3::new(0.0, 0.79, -1.78),
        Vec3::new(1.78, 0.06, 1.42),
        COL_ARMOR_DARK,
        MAT_PAINT,
        ROLE_SECONDARY,
    );
    push_box(
        &mut turret,
        Vec3::new(0.0, 0.36, -2.86),
        Vec3::new(2.05, 0.42, 0.36),
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );

    // 12.7mm / 7.62mm roof pintle MG & Galix smoke discharger pods & twin antennas.
    push_commander_mg(&mut turret, Vec3::new(-0.56, 0.82, 0.12), 0.86);
    push_smoke_pod(&mut turret, Vec3::new(1.66, 0.42, -1.25), 0.30, 0.38, 4, 2, ROLE_SECONDARY);
    push_smoke_pod(&mut turret, Vec3::new(-1.66, 0.42, -1.25), -0.30, 0.38, 4, 2, ROLE_SECONDARY);
    push_antenna(&mut turret, Vec3::new(1.02, 0.76, -2.42), 1.62, -0.18);
    push_antenna(&mut turret, Vec3::new(-1.02, 0.76, -2.42), 1.48, -0.15);

    // CN120-26 120mm L/52 smoothbore cannon with thermal sleeve & mid-barrel bore evacuator.
    let by = 0.36;
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.0, by, 1.20),
        Vec3::new(0.0, by, 2.85),
        0.120,
        0.102,
        12,
        COL_ARMOR_MID,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.0, by, 2.80),
        Vec3::new(0.0, by, 3.55),
        0.145,
        0.145,
        12,
        COL_ARMOR_HI,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.0, by, 3.55),
        Vec3::new(0.0, by, 6.26),
        0.092,
        0.078,
        12,
        COL_ARMOR,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    for cz in [2.15, 4.45, 5.45] {
        push_capped_cylinder(
            &mut turret,
            Vec3::new(0.0, by, cz - 0.04),
            Vec3::new(0.0, by, cz + 0.04),
            0.102,
            0.102,
            10,
            COL_GUNMETAL,
            MAT_METAL,
            ROLE_FIXED,
        );
    }
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.0, by, 6.20),
        Vec3::new(0.0, by, 6.38),
        0.088,
        0.084,
        10,
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );
    push_box(
        &mut turret,
        Vec3::new(0.0, by + 0.11, 6.26),
        Vec3::new(0.04, 0.09, 0.06),
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );

    UnitMeshPair {
        hull,
        turret: Some(turret),
        turret_pivot: [0.0, 1.46, 0.25],
        muzzle_offset: [0.0, by, 6.40],
    }
}

pub(crate) fn build_vbci() -> UnitMeshPair {
    let mut hull = MeshData::new();

    // 8x8 large off-road tires grounded cleanly at y = 0.0 (length ~7.6m, width ~2.98m).
    let wheel_r = 0.54;
    let axle_z = [2.42_f32, 0.88, -0.82, -2.38];
    for &az in &axle_z {
        for sx in [-1.0_f32, 1.0_f32] {
            push_wheel(
                &mut hull,
                Vec3::new(sx * 1.24, wheel_r, az),
                wheel_r,
                0.42,
                14,
                true,
                COL_ARMOR_DARK,
                ROLE_PRIMARY,
            );
        }
        push_capped_cylinder(
            &mut hull,
            Vec3::new(-1.12, wheel_r, az),
            Vec3::new(1.12, wheel_r, az),
            0.09,
            0.09,
            8,
            COL_GUNMETAL,
            MAT_METAL,
            ROLE_FIXED,
        );
    }

    // Tall sloped VBCI armored lower hull + upper troop compartment.
    let lower_hull = [
        (-3.68, 0.58),
        (2.85, 0.58),
        (3.82, 1.18),
        (2.65, 1.62),
        (-3.72, 1.62),
    ];
    push_extruded_x_profile(&mut hull, &lower_hull, -1.04, 1.04, COL_ARMOR_DARK, MAT_PAINT, ROLE_PRIMARY);

    let upper_hull = [
        (-3.74, 1.40),
        (3.75, 1.18),
        (2.45, 2.18),
        (-3.68, 2.24),
    ];
    push_extruded_x_profile(&mut hull, &upper_hull, -1.46, 1.46, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);

    // Modular bolt-on flank armor skirts & wheel arch fenders.
    for sx in [-1.0_f32, 1.0_f32] {
        push_box(
            &mut hull,
            Vec3::new(sx * 1.48, 1.56, -0.05),
            Vec3::new(0.10, 0.78, 6.85),
            COL_ARMOR_MID,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
        for i in 0..5 {
            let pz = -2.45 + i as f32 * 1.20;
            push_box(
                &mut hull,
                Vec3::new(sx * 1.53, 1.62, pz),
                Vec3::new(0.06, 0.54, 1.06),
                COL_ACCENT_DARK,
                MAT_PAINT,
                ROLE_SECONDARY,
            );
        }
        // Heavy armored sponson brow over wheels.
        push_box(
            &mut hull,
            Vec3::new(sx * 1.28, 1.18, 0.02),
            Vec3::new(0.46, 0.14, 6.90),
            COL_ARMOR_DARK,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
    }

    // Front-left (+X) driver cupola/periscopes & front-right (-X) engine cooling grilles.
    push_hatch(&mut hull, Vec3::new(0.76, 2.12, 1.72), 0.28, 0.05, ROLE_PRIMARY);
    for px in [0.56_f32, 0.76, 0.96] {
        push_box(
            &mut hull,
            Vec3::new(px, 2.16, 2.06),
            Vec3::new(0.13, 0.06, 0.08),
            COL_GLASS,
            MAT_GLASS,
            ROLE_FIXED,
        );
    }
    push_box(
        &mut hull,
        Vec3::new(-0.72, 1.88, 2.35),
        Vec3::new(0.96, 0.10, 1.38),
        COL_GRILLE,
        MAT_METAL,
        ROLE_FIXED,
    );
    push_capped_cylinder(
        &mut hull,
        Vec3::new(-1.46, 1.78, 1.45),
        Vec3::new(-1.46, 1.78, -0.85),
        0.075,
        0.075,
        8,
        COL_EXHAUST,
        MAT_METAL,
        ROLE_FIXED,
    );

    // Rear hydraulic troop ramp & rear roof troop hatches + antennas.
    push_box(
        &mut hull,
        Vec3::new(0.0, 1.48, -3.72),
        Vec3::new(1.76, 1.18, 0.10),
        COL_ARMOR_DARK,
        MAT_PAINT,
        ROLE_SECONDARY,
    );
    push_hatch(&mut hull, Vec3::new(-0.56, 2.24, -2.25), 0.28, 0.05, ROLE_PRIMARY);
    push_hatch(&mut hull, Vec3::new(0.56, 2.24, -2.25), 0.28, 0.05, ROLE_PRIMARY);
    push_headlights_and_tails(&mut hull, 1.16, 1.28, 3.74, 1.22, 1.46, -3.74);
    push_antenna(&mut hull, Vec3::new(1.22, 2.24, -3.28), 1.55, -0.16);
    push_antenna(&mut hull, Vec3::new(-1.22, 2.24, -3.28), 1.45, -0.14);

    // Compact Dragar 25mm IFV turret (`turret_pivot = [0.0, 2.22, 0.25]`).
    let mut turret = MeshData::new();
    let t_bot = [
        (-0.84, -0.92),
        (0.84, -0.92),
        (0.92, 0.42),
        (0.46, 0.88),
        (-0.46, 0.88),
        (-0.92, 0.42),
    ];
    let t_top = [
        (-0.74, -0.84),
        (0.74, -0.84),
        (0.80, 0.36),
        (0.38, 0.72),
        (-0.38, 0.72),
        (-0.80, 0.36),
    ];
    push_frustum_y_polygon(&mut turret, &t_bot, &t_top, 0.0, 0.64, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);

    // Gun mantlet, 25mm M811 autocannon + coaxial 7.62mm barrel.
    push_box(
        &mut turret,
        Vec3::new(0.0, 0.30, 0.84),
        Vec3::new(0.42, 0.32, 0.38),
        COL_ARMOR_DARK,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.0, 0.30, 0.98),
        Vec3::new(0.0, 0.30, 1.56),
        0.068,
        0.056,
        10,
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.0, 0.30, 1.54),
        Vec3::new(0.0, 0.30, 2.38),
        0.036,
        0.028,
        10,
        COL_GUNMETAL_LIGHT,
        MAT_METAL,
        ROLE_FIXED,
    );
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.0, 0.30, 2.36),
        Vec3::new(0.0, 0.30, 2.52),
        0.044,
        0.040,
        8,
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.16, 0.28, 0.96),
        Vec3::new(0.16, 0.28, 1.48),
        0.018,
        0.015,
        6,
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );

    // Gunner thermal sight box & Galix smoke dischargers + commander hatch.
    push_box(
        &mut turret,
        Vec3::new(-0.56, 0.44, 0.62),
        Vec3::new(0.28, 0.26, 0.34),
        COL_ACCENT,
        MAT_PAINT,
        ROLE_SECONDARY,
    );
    push_box(
        &mut turret,
        Vec3::new(-0.56, 0.44, 0.80),
        Vec3::new(0.18, 0.16, 0.04),
        COL_OPTIC_LENS,
        MAT_GLASS,
        ROLE_FIXED,
    );
    push_hatch(&mut turret, Vec3::new(0.22, 0.64, -0.20), 0.26, 0.05, ROLE_PRIMARY);
    push_smoke_pod(&mut turret, Vec3::new(0.84, 0.34, -0.15), 0.42, 0.38, 3, 1, ROLE_SECONDARY);
    push_smoke_pod(&mut turret, Vec3::new(-0.84, 0.34, -0.15), -0.42, 0.38, 3, 1, ROLE_SECONDARY);

    UnitMeshPair {
        hull,
        turret: Some(turret),
        turret_pivot: [0.0, 2.22, 0.25],
        muzzle_offset: [0.0, 0.30, 2.54],
    }
}

pub(crate) fn build_amx10rc() -> UnitMeshPair {
    let mut hull = MeshData::new();

    // 6x6 large skid-steer tires grounded cleanly at y = 0.0 (~6.35m hull, ~2.95m wide).
    let wheel_r = 0.56;
    for &az in &[1.98_f32, 0.0, -1.98] {
        for sx in [-1.0_f32, 1.0_f32] {
            push_wheel(
                &mut hull,
                Vec3::new(sx * 1.24, wheel_r, az),
                wheel_r,
                0.42,
                14,
                true,
                COL_ARMOR_DARK,
                ROLE_PRIMARY,
            );
            // Trailing suspension swing arm.
            push_box(
                &mut hull,
                Vec3::new(sx * 0.96, 0.62, az - 0.16),
                Vec3::new(0.26, 0.18, 0.48),
                COL_GUNMETAL,
                MAT_METAL,
                ROLE_FIXED,
            );
        }
    }

    // Low sleek amphibious boat hull.
    let lower_body = [
        (-3.12, 0.46),
        (2.42, 0.46),
        (3.18, 0.98),
        (2.15, 1.46),
        (-3.16, 1.46),
    ];
    push_extruded_x_profile(&mut hull, &lower_body, -1.04, 1.04, COL_ARMOR_DARK, MAT_PAINT, ROLE_PRIMARY);

    let upper_deck = [
        (-3.16, 0.98),
        (3.18, 0.98),
        (2.15, 1.46),
        (-3.16, 1.46),
    ];
    push_extruded_x_profile(&mut hull, &upper_deck, -1.46, 1.46, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);

    // Front amphibious trim vane / wave deflector & rear twin hydrojets.
    push_rotated_box(
        &mut hull,
        Vec3::new(0.0, 1.12, 2.98),
        Vec3::new(2.58, 0.07, 0.42),
        Quat::from_rotation_x(0.46),
        COL_ACCENT_DARK,
        MAT_PAINT,
        ROLE_SECONDARY,
    );
    for sx in [-0.62_f32, 0.62] {
        push_capped_cylinder(
            &mut hull,
            Vec3::new(sx, 0.92, -3.14),
            Vec3::new(sx, 0.92, -3.28),
            0.22,
            0.18,
            10,
            COL_GUNMETAL,
            MAT_METAL,
            ROLE_FIXED,
        );
    }

    // Front-left (+X) driver hatch & periscopes, rear engine grille deck.
    push_hatch(&mut hull, Vec3::new(0.68, 1.46, 1.72), 0.25, 0.05, ROLE_PRIMARY);
    for px in [0.50_f32, 0.68, 0.86] {
        push_box(
            &mut hull,
            Vec3::new(px, 1.50, 2.04),
            Vec3::new(0.12, 0.06, 0.08),
            COL_GLASS,
            MAT_GLASS,
            ROLE_FIXED,
        );
    }
    push_box(
        &mut hull,
        Vec3::new(0.0, 1.48, -2.05),
        Vec3::new(2.12, 0.07, 1.55),
        COL_GRILLE,
        MAT_METAL,
        ROLE_FIXED,
    );
    push_headlights_and_tails(&mut hull, 1.18, 1.18, 3.04, 1.22, 1.18, -3.16);

    // Wide angular GIAT TK 105 turret with long 105mm F2 cannon (`turret_pivot = [0.0, 1.46, 0.12]`).
    let mut turret = MeshData::new();
    let t_bot = [
        (-1.12, -1.68),
        (1.12, -1.68),
        (1.42, 0.34),
        (0.56, 1.02),
        (-0.56, 1.02),
        (-1.42, 0.34),
    ];
    let t_top = [
        (-0.98, -1.58),
        (0.98, -1.58),
        (1.18, 0.30),
        (0.46, 0.84),
        (-0.46, 0.84),
        (-1.18, 0.30),
    ];
    push_frustum_y_polygon(&mut turret, &t_bot, &t_top, 0.0, 0.72, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);

    // Sloped RCR add-on armor plates on turret flanks & rear bustle stowage rack.
    for sx in [-1.0_f32, 1.0_f32] {
        push_rotated_box(
            &mut turret,
            Vec3::new(sx * 1.24, 0.36, -0.45),
            Vec3::new(0.12, 0.56, 1.85),
            Quat::from_rotation_z(-sx * 0.22),
            COL_ARMOR_MID,
            MAT_PAINT,
            ROLE_SECONDARY,
        );
    }
    push_box(
        &mut turret,
        Vec3::new(0.0, 0.34, -1.88),
        Vec3::new(1.88, 0.36, 0.44),
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );

    // Mantlet, commander cupola + AA MG, gunner sight, smoke pods, antennas.
    push_box(
        &mut turret,
        Vec3::new(0.0, 0.34, 1.02),
        Vec3::new(0.62, 0.44, 0.48),
        COL_ARMOR_DARK,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    push_hatch(&mut turret, Vec3::new(-0.54, 0.72, -0.22), 0.29, 0.06, ROLE_PRIMARY);
    push_hatch(&mut turret, Vec3::new(0.54, 0.72, -0.18), 0.28, 0.05, ROLE_PRIMARY);
    push_commander_mg(&mut turret, Vec3::new(-0.54, 0.78, 0.05), 0.80);
    push_box(
        &mut turret,
        Vec3::new(0.54, 0.84, 0.42),
        Vec3::new(0.32, 0.24, 0.36),
        COL_ACCENT,
        MAT_PAINT,
        ROLE_SECONDARY,
    );
    push_box(
        &mut turret,
        Vec3::new(0.54, 0.84, 0.61),
        Vec3::new(0.20, 0.15, 0.04),
        COL_OPTIC_LENS,
        MAT_GLASS,
        ROLE_FIXED,
    );
    push_smoke_pod(&mut turret, Vec3::new(1.26, 0.38, -0.82), 0.34, 0.36, 2, 2, ROLE_SECONDARY);
    push_smoke_pod(&mut turret, Vec3::new(-1.26, 0.38, -0.82), -0.34, 0.36, 2, 2, ROLE_SECONDARY);
    push_antenna(&mut turret, Vec3::new(0.92, 0.72, -1.42), 1.55, -0.16);
    push_antenna(&mut turret, Vec3::new(-0.92, 0.72, -1.42), 1.42, -0.14);

    // Long 105mm F2 rifled cannon with prominent slotted double-baffle muzzle brake.
    let by = 0.34;
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.0, by, 1.15),
        Vec3::new(0.0, by, 2.35),
        0.105,
        0.092,
        12,
        COL_ARMOR_MID,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.0, by, 2.30),
        Vec3::new(0.0, by, 4.65),
        0.078,
        0.068,
        12,
        COL_ARMOR,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    // Double-baffle muzzle brake.
    push_box(
        &mut turret,
        Vec3::new(0.0, by, 4.78),
        Vec3::new(0.24, 0.16, 0.30),
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.0, by, 4.62),
        Vec3::new(0.0, by, 4.96),
        0.088,
        0.084,
        10,
        COL_GUNMETAL_LIGHT,
        MAT_METAL,
        ROLE_FIXED,
    );

    UnitMeshPair {
        hull,
        turret: Some(turret),
        turret_pivot: [0.0, 1.46, 0.12],
        muzzle_offset: [0.0, by, 4.98],
    }
}

pub(crate) fn build_caesar() -> UnitMeshPair {
    let mut hull = MeshData::new();

    // 6x6 Renault Sherpa 5 chassis grounded cleanly at y = 0.0 (~10.0m long, ~2.55m wide).
    let wheel_r = 0.58;
    for &az in &[2.95_f32, -1.25, -2.72] {
        for sx in [-1.0_f32, 1.0_f32] {
            push_wheel(
                &mut hull,
                Vec3::new(sx * 1.04, wheel_r, az),
                wheel_r,
                0.42,
                14,
                true,
                COL_ARMOR_DARK,
                ROLE_PRIMARY,
            );
        }
        push_capped_cylinder(
            &mut hull,
            Vec3::new(-0.96, wheel_r, az),
            Vec3::new(0.96, wheel_r, az),
            0.09,
            0.09,
            8,
            COL_GUNMETAL,
            MAT_METAL,
            ROLE_FIXED,
        );
    }

    // Twin ladder chassis rails & rear flatbed deck.
    for sx in [-0.52_f32, 0.52] {
        push_box(
            &mut hull,
            Vec3::new(sx, 1.14, 0.05),
            Vec3::new(0.18, 0.26, 9.25),
            COL_GUNMETAL,
            MAT_METAL,
            ROLE_FIXED,
        );
    }
    push_box(
        &mut hull,
        Vec3::new(0.0, 1.32, -1.55),
        Vec3::new(2.44, 0.16, 6.05),
        COL_ARMOR_DARK,
        MAT_PAINT,
        ROLE_PRIMARY,
    );

    // Armored forward crew cab (z = 1.85..4.55).
    let cab_profile = [
        (1.85, 1.24),
        (4.25, 1.24),
        (4.56, 1.46),
        (4.42, 2.02),
        (3.86, 2.84),
        (1.85, 2.84),
    ];
    push_extruded_x_profile(&mut hull, &cab_profile, -1.24, 1.24, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);

    // Armored windshield, cab side windows, radiator grille & front bumper.
    let ws_rot = Quat::from_rotation_x(-0.62);
    push_rotated_box(
        &mut hull,
        Vec3::new(0.0, 2.42, 4.16),
        Vec3::new(2.14, 0.72, 0.08),
        ws_rot,
        COL_GLASS,
        MAT_GLASS,
        ROLE_FIXED,
    );
    push_rotated_box(
        &mut hull,
        Vec3::new(0.0, 2.42, 4.19),
        Vec3::new(0.10, 0.74, 0.09),
        ws_rot,
        COL_ARMOR_DARK,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    for sx in [-1.25_f32, 1.25] {
        push_box(
            &mut hull,
            Vec3::new(sx, 2.38, 3.25),
            Vec3::new(0.05, 0.48, 0.92),
            COL_GLASS,
            MAT_GLASS,
            ROLE_FIXED,
        );
    }
    push_box(
        &mut hull,
        Vec3::new(0.0, 1.66, 4.54),
        Vec3::new(1.72, 0.48, 0.12),
        COL_GRILLE,
        MAT_METAL,
        ROLE_FIXED,
    );
    push_box(
        &mut hull,
        Vec3::new(0.0, 1.02, 4.46),
        Vec3::new(2.48, 0.34, 0.32),
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );
    push_hatch(&mut hull, Vec3::new(-0.55, 2.84, 2.68), 0.28, 0.05, ROLE_PRIMARY);

    // Mid-chassis 18-round ready ammo lockers behind cab.
    for sx in [-0.92_f32, 0.92] {
        push_box(
            &mut hull,
            Vec3::new(sx, 1.82, 0.55),
            Vec3::new(0.62, 0.88, 2.10),
            COL_ACCENT,
            MAT_PAINT,
            ROLE_SECONDARY,
        );
    }
    // Folded rear hydraulic recoil spade at tail.
    push_rotated_box(
        &mut hull,
        Vec3::new(0.0, 1.18, -4.72),
        Vec3::new(2.12, 0.72, 0.24),
        Quat::from_rotation_x(0.42),
        COL_GUNMETAL_LIGHT,
        MAT_METAL,
        ROLE_FIXED,
    );
    push_headlights_and_tails(&mut hull, 1.02, 1.04, 4.58, 1.06, 1.18, -4.60);

    // Exposed rear 155mm/52 howitzer gun carriage & long barrel (`turret_pivot = [0.0, 1.40, -2.55]`).
    let mut turret = MeshData::new();
    // Base traverse turntable & side trunnion cheeks.
    push_capped_cylinder(
        &mut turret,
        Vec3::ZERO,
        Vec3::Y * 0.22,
        0.78,
        0.72,
        14,
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );
    for sx in [-0.46_f32, 0.46] {
        push_box(
            &mut turret,
            Vec3::new(sx, 0.76, -0.08),
            Vec3::new(0.18, 1.10, 0.82),
            COL_ARMOR_MID,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
        // Hydropneumatic equilibrator cylinders.
        push_capped_cylinder(
            &mut turret,
            Vec3::new(sx * 0.72, 0.42, 0.15),
            Vec3::new(sx * 0.72, 1.18, 0.35),
            0.095,
            0.085,
            8,
            COL_GUNMETAL_LIGHT,
            MAT_METAL,
            ROLE_FIXED,
        );
    }
    // Breech housing, recoil cradle & semi-automatic loading tray.
    push_box(
        &mut turret,
        Vec3::new(0.0, 1.12, -0.32),
        Vec3::new(0.62, 0.44, 1.35),
        COL_ARMOR,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    push_box(
        &mut turret,
        Vec3::new(0.44, 1.02, -0.58),
        Vec3::new(0.24, 0.24, 1.10),
        COL_ACCENT,
        MAT_PAINT,
        ROLE_SECONDARY,
    );

    // Long 155mm/52 barrel elevated 16 deg pointing along +Z.
    let elev = 16.0_f32.to_radians();
    let dir = Vec3::new(0.0, elev.sin(), elev.cos());
    let origin = Vec3::new(0.0, 1.22, 0.30);
    push_capped_cylinder(
        &mut turret,
        origin,
        origin + dir * 2.10,
        0.138,
        0.118,
        12,
        COL_ARMOR_MID,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    push_capped_cylinder(
        &mut turret,
        origin + dir * 2.08,
        origin + dir * 6.85,
        0.096,
        0.086,
        12,
        COL_ARMOR,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    // Iconic CAESAR slotted baffle muzzle brake.
    let m_start = origin + dir * 6.80;
    let m_end = origin + dir * 7.26;
    push_capped_cylinder(
        &mut turret,
        m_start,
        m_end,
        0.135,
        0.125,
        10,
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );
    push_rotated_box(
        &mut turret,
        (m_start + m_end) * 0.5,
        Vec3::new(0.32, 0.20, 0.38),
        Quat::from_rotation_x(-elev),
        COL_GUNMETAL_LIGHT,
        MAT_METAL,
        ROLE_FIXED,
    );
    let tip = m_end + dir * 0.04;

    UnitMeshPair {
        hull,
        turret: Some(turret),
        turret_pivot: [0.0, 1.40, -2.55],
        muzzle_offset: tip.to_array(),
    }
}

pub(crate) fn build_crotale_ng() -> UnitMeshPair {
    let mut hull = MeshData::new();

    // 6x6 XA-181 / P4R armored SHORAD carrier grounded at y = 0.0.
    let wheel_r = 0.54;
    for &az in &[2.25_f32, -0.78, -2.18] {
        for sx in [-1.0_f32, 1.0_f32] {
            push_wheel(
                &mut hull,
                Vec3::new(sx * 1.18, wheel_r, az),
                wheel_r,
                0.38,
                14,
                true,
                COL_ARMOR_DARK,
                ROLE_PRIMARY,
            );
        }
        push_capped_cylinder(
            &mut hull,
            Vec3::new(-1.05, wheel_r, az),
            Vec3::new(1.05, wheel_r, az),
            0.08,
            0.08,
            8,
            COL_GUNMETAL,
            MAT_METAL,
            ROLE_FIXED,
        );
    }

    // Sloped armored P4R hull (~7.2m long).
    let lower_hull = [
        (-3.55, 0.54),
        (2.82, 0.54),
        (3.62, 1.18),
        (2.58, 1.60),
        (-3.58, 1.60),
    ];
    push_extruded_x_profile(&mut hull, &lower_hull, -1.04, 1.04, COL_ARMOR_DARK, MAT_PAINT, ROLE_PRIMARY);

    let upper_hull = [
        (-3.58, 1.24),
        (3.58, 1.18),
        (2.20, 2.04),
        (-3.52, 2.04),
    ];
    push_extruded_x_profile(&mut hull, &upper_hull, -1.40, 1.40, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);

    // Armored front twin windshields & cab side windows.
    let ws_rot = Quat::from_rotation_x(-0.98);
    push_rotated_box(
        &mut hull,
        Vec3::new(0.0, 1.72, 2.74),
        Vec3::new(1.88, 0.68, 0.06),
        ws_rot,
        COL_GLASS,
        MAT_GLASS,
        ROLE_FIXED,
    );
    push_rotated_box(
        &mut hull,
        Vec3::new(0.0, 1.72, 2.77),
        Vec3::new(0.10, 0.72, 0.08),
        ws_rot,
        COL_ARMOR_DARK,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    for sx in [-1.41_f32, 1.41] {
        push_box(
            &mut hull,
            Vec3::new(sx, 1.72, 1.75),
            Vec3::new(0.05, 0.34, 0.62),
            COL_GLASS,
            MAT_GLASS,
            ROLE_FIXED,
        );
        // Stowed hydraulic stabilizer outriggers.
        push_box(
            &mut hull,
            Vec3::new(sx * 0.98, 0.88, -3.28),
            Vec3::new(0.28, 0.62, 0.28),
            COL_GUNMETAL,
            MAT_METAL,
            ROLE_FIXED,
        );
    }
    push_box(
        &mut hull,
        Vec3::new(0.0, 2.06, 1.15),
        Vec3::new(1.65, 0.07, 0.95),
        COL_GRILLE,
        MAT_METAL,
        ROLE_FIXED,
    );
    push_headlights_and_tails(&mut hull, 1.12, 1.20, 3.58, 1.18, 1.28, -3.58);

    // Rotating Crotale NG 8-tube VT-1 SHORAD turret + radar suite (`turret_pivot = [0.0, 2.04, -0.55]`).
    let mut turret = MeshData::new();
    // Turret base ring & armored pedestal.
    push_capped_cylinder(
        &mut turret,
        Vec3::ZERO,
        Vec3::Y * 0.24,
        0.96,
        0.90,
        14,
        COL_ARMOR_DARK,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    push_box(
        &mut turret,
        Vec3::new(0.0, 0.68, -0.05),
        Vec3::new(1.18, 0.86, 1.38),
        COL_ARMOR,
        MAT_PAINT,
        ROLE_PRIMARY,
    );

    // Twin 4-tube VT-1 missile launch pods (8 tubes total!) elevated 15 deg.
    let elev = 15.0_f32.to_radians();
    let pod_rot = Quat::from_rotation_x(-elev);
    for sx in [-1.0_f32, 1.0_f32] {
        // Elevation trunnion arm.
        push_box(
            &mut turret,
            Vec3::new(sx * 0.72, 0.74, 0.0),
            Vec3::new(0.28, 0.26, 0.42),
            COL_GUNMETAL,
            MAT_METAL,
            ROLE_FIXED,
        );
        // 4-tube rectangular armored missile box.
        let pod_center = Vec3::new(sx * 1.12, 0.88, 0.14);
        push_rotated_box(
            &mut turret,
            pod_center,
            Vec3::new(0.62, 0.62, 2.42),
            pod_rot,
            COL_ACCENT,
            MAT_PAINT,
            ROLE_SECONDARY,
        );
        let dir = pod_rot * Vec3::Z;
        let right = pod_rot * Vec3::X;
        let up = pod_rot * Vec3::Y;
        for (ox, oy) in [(-0.14_f32, -0.14_f32), (0.14, -0.14), (-0.14, 0.14), (0.14, 0.14)] {
            let tc = pod_center + right * ox + up * oy;
            push_capped_cylinder(
                &mut turret,
                tc - dir * 1.24,
                tc + dir * 1.26,
                0.105,
                0.105,
                10,
                COL_GUNMETAL_LIGHT,
                MAT_METAL,
                ROLE_FIXED,
            );
        }
    }

    // Front Ku-band tracking radar dish & optical/IR tracker pod.
    push_radar_dish(&mut turret, Vec3::new(0.0, 0.86, 0.72), Vec3::new(0.0, 0.24, 1.0), 0.36, 0.18, 12, ROLE_SECONDARY);
    push_box(
        &mut turret,
        Vec3::new(0.0, 1.28, 0.44),
        Vec3::new(0.44, 0.30, 0.42),
        COL_ARMOR_MID,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    push_box(
        &mut turret,
        Vec3::new(0.0, 1.28, 0.66),
        Vec3::new(0.26, 0.18, 0.04),
        COL_OPTIC_LENS,
        MAT_GLASS,
        ROLE_FIXED,
    );

    // Top-rear TRS 2630 surveillance radar dome & rotating bar antenna.
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.0, 1.12, -0.38),
        Vec3::new(0.0, 1.48, -0.38),
        0.34,
        0.28,
        12,
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );
    push_box(
        &mut turret,
        Vec3::new(0.0, 1.68, -0.38),
        Vec3::new(1.78, 0.36, 0.42),
        COL_ACCENT,
        MAT_PAINT,
        ROLE_SECONDARY,
    );
    push_box(
        &mut turret,
        Vec3::new(0.0, 1.68, -0.16),
        Vec3::new(1.62, 0.26, 0.05),
        COL_GRILLE,
        MAT_METAL,
        ROLE_FIXED,
    );

    let tip = Vec3::new(1.12, 0.88, 0.14) + (pod_rot * Vec3::Z) * 1.28;

    UnitMeshPair {
        hull,
        turret: Some(turret),
        turret_pivot: [0.0, 2.04, -0.55],
        muzzle_offset: tip.to_array(),
    }
}

pub(crate) fn build_vab_mephisto() -> UnitMeshPair {
    let mut hull = MeshData::new();

    // 4x4 amphibious VAB wheels grounded cleanly at y = 0.0 (~6.0m long, ~2.49m wide).
    let wheel_r = 0.52;
    for &az in &[1.62_f32, -1.52] {
        for sx in [-1.0_f32, 1.0_f32] {
            push_wheel(
                &mut hull,
                Vec3::new(sx * 1.06, wheel_r, az),
                wheel_r,
                0.38,
                14,
                true,
                COL_ARMOR_DARK,
                ROLE_PRIMARY,
            );
        }
        push_capped_cylinder(
            &mut hull,
            Vec3::new(-0.94, wheel_r, az),
            Vec3::new(0.94, wheel_r, az),
            0.08,
            0.08,
            8,
            COL_GUNMETAL,
            MAT_METAL,
            ROLE_FIXED,
        );
    }

    // Sleek boat-nosed amphibious VAB hull.
    let lower_hull = [
        (-2.92, 0.52),
        (2.15, 0.52),
        (3.04, 1.12),
        (2.24, 1.48),
        (-2.96, 1.48),
    ];
    push_extruded_x_profile(&mut hull, &lower_hull, -0.94, 0.94, COL_ARMOR_DARK, MAT_PAINT, ROLE_PRIMARY);

    let upper_hull = [
        (-2.96, 1.14),
        (3.02, 1.12),
        (2.28, 1.56),
        (1.48, 2.02),
        (-2.92, 2.02),
    ];
    push_extruded_x_profile(&mut hull, &upper_hull, -1.24, 1.24, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);

    // Front amphibious wave trim vane & twin armored windshield panes.
    push_rotated_box(
        &mut hull,
        Vec3::new(0.0, 1.18, 2.94),
        Vec3::new(2.04, 0.06, 0.36),
        Quat::from_rotation_x(0.45),
        COL_ACCENT_DARK,
        MAT_PAINT,
        ROLE_SECONDARY,
    );
    let ws_rot = Quat::from_rotation_x(-1.02);
    for sx in [-0.52_f32, 0.52] {
        push_rotated_box(
            &mut hull,
            Vec3::new(sx, 1.78, 1.92),
            Vec3::new(0.76, 0.52, 0.06),
            ws_rot,
            COL_GLASS,
            MAT_GLASS,
            ROLE_FIXED,
        );
    }
    // Side windows, engine louver grille, rear waterjet ducts & rear doors.
    for sx in [-1.25_f32, 1.25] {
        push_box(
            &mut hull,
            Vec3::new(sx, 1.74, 0.95),
            Vec3::new(0.05, 0.28, 0.52),
            COL_GLASS,
            MAT_GLASS,
            ROLE_FIXED,
        );
        push_box(
            &mut hull,
            Vec3::new(sx, 1.48, -0.85),
            Vec3::new(0.06, 0.22, 1.25),
            COL_ACCENT_DARK,
            MAT_PAINT,
            ROLE_SECONDARY,
        );
    }
    push_box(
        &mut hull,
        Vec3::new(0.55, 2.04, 0.55),
        Vec3::new(0.88, 0.06, 0.95),
        COL_GRILLE,
        MAT_METAL,
        ROLE_FIXED,
    );
    for sx in [-0.55_f32, 0.55] {
        push_capped_cylinder(
            &mut hull,
            Vec3::new(sx, 0.88, -2.92),
            Vec3::new(sx, 0.88, -3.08),
            0.20,
            0.16,
            10,
            COL_GUNMETAL,
            MAT_METAL,
            ROLE_FIXED,
        );
    }
    push_headlights_and_tails(&mut hull, 0.96, 1.18, 2.96, 0.98, 1.28, -2.98);
    push_antenna(&mut hull, Vec3::new(0.98, 2.02, -2.55), 1.45, -0.15);

    // Pop-up rectangular 4-tube HOT-3 missile launcher turret (`turret_pivot = [0.0, 2.02, -0.45]`).
    let mut turret = MeshData::new();
    // Base ring & elevating mast pedestal.
    push_capped_cylinder(
        &mut turret,
        Vec3::ZERO,
        Vec3::Y * 0.16,
        0.58,
        0.52,
        12,
        COL_ARMOR_DARK,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.0, 0.14, 0.0),
        Vec3::new(0.0, 0.62, 0.0),
        0.22,
        0.20,
        10,
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );

    // Wide horizontal rectangular armored housing holding 4 HOT-3 launch tubes.
    let elev = 6.0_f32.to_radians();
    let box_rot = Quat::from_rotation_x(-elev);
    let pod_center = Vec3::new(0.0, 0.78, 0.22);
    push_rotated_box(
        &mut turret,
        pod_center,
        Vec3::new(1.56, 0.36, 1.66),
        box_rot,
        COL_ACCENT,
        MAT_PAINT,
        ROLE_SECONDARY,
    );
    let dir = box_rot * Vec3::Z;
    let right = box_rot * Vec3::X;
    for ox in [-0.56_f32, -0.22, 0.22, 0.56] {
        let tc = pod_center + right * ox;
        push_capped_cylinder(
            &mut turret,
            tc - dir * 0.86,
            tc + dir * 0.90,
            0.095,
            0.095,
            10,
            COL_GUNMETAL_LIGHT,
            MAT_METAL,
            ROLE_FIXED,
        );
    }

    // Central roof-mounted APX M509 optical guidance sight pod.
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.0, 0.94, 0.20),
        Vec3::new(0.0, 1.24, 0.20),
        0.18,
        0.16,
        10,
        COL_ARMOR_MID,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    push_box(
        &mut turret,
        Vec3::new(0.0, 1.12, 0.36),
        Vec3::new(0.20, 0.16, 0.05),
        COL_OPTIC_LENS,
        MAT_GLASS,
        ROLE_FIXED,
    );

    let tip = pod_center + dir * 0.94;

    UnitMeshPair {
        hull,
        turret: Some(turret),
        turret_pivot: [0.0, 2.02, -0.45],
        muzzle_offset: tip.to_array(),
    }
}

pub(crate) fn build_trm10000() -> UnitMeshPair {
    let mut hull = MeshData::new();

    // 6x6 heavy French Renault TRM 10000 wheels grounded cleanly at y = 0.0 (~9.2m long).
    let wheel_r = 0.58;
    for &az in &[2.85_f32, -1.45, -2.85] {
        for sx in [-1.0_f32, 1.0_f32] {
            push_wheel(
                &mut hull,
                Vec3::new(sx * 1.04, wheel_r, az),
                wheel_r,
                0.42,
                14,
                true,
                COL_ARMOR_DARK,
                ROLE_PRIMARY,
            );
        }
        push_capped_cylinder(
            &mut hull,
            Vec3::new(-0.96, wheel_r, az),
            Vec3::new(0.96, wheel_r, az),
            0.09,
            0.09,
            8,
            COL_GUNMETAL,
            MAT_METAL,
            ROLE_FIXED,
        );
    }

    // Heavy twin ladder chassis rails & fuel/battery lockers.
    for sx in [-0.52_f32, 0.52] {
        push_box(
            &mut hull,
            Vec3::new(sx, 1.14, 0.0),
            Vec3::new(0.18, 0.26, 8.80),
            COL_GUNMETAL,
            MAT_METAL,
            ROLE_FIXED,
        );
    }
    push_box(
        &mut hull,
        Vec3::new(0.96, 0.96, 0.45),
        Vec3::new(0.48, 0.46, 1.25),
        COL_ACCENT_DARK,
        MAT_PAINT,
        ROLE_SECONDARY,
    );
    push_box(
        &mut hull,
        Vec3::new(-0.96, 0.96, 0.45),
        Vec3::new(0.48, 0.44, 1.10),
        COL_ARMOR_DARK,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    // Vertical exhaust stack behind cab.
    push_capped_cylinder(
        &mut hull,
        Vec3::new(-1.14, 1.24, 1.78),
        Vec3::new(-1.14, 3.12, 1.78),
        0.068,
        0.060,
        8,
        COL_EXHAUST,
        MAT_METAL,
        ROLE_FIXED,
    );

    // Flat-nose Renault TRM 10000 forward cab (z = 2.02..4.48).
    let cab_profile = [
        (2.02, 1.26),
        (4.42, 1.26),
        (4.48, 1.98),
        (4.24, 2.86),
        (2.02, 2.86),
    ];
    push_extruded_x_profile(&mut hull, &cab_profile, -1.24, 1.24, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);

    // Front bumper, radiator grille, split windshield & cab side windows.
    push_box(
        &mut hull,
        Vec3::new(0.0, 0.98, 4.38),
        Vec3::new(2.48, 0.34, 0.28),
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );
    push_box(
        &mut hull,
        Vec3::new(0.0, 1.62, 4.46),
        Vec3::new(1.86, 0.46, 0.08),
        COL_GRILLE,
        MAT_METAL,
        ROLE_FIXED,
    );
    let ws_rot = Quat::from_rotation_x(-0.26);
    push_rotated_box(
        &mut hull,
        Vec3::new(0.0, 2.42, 4.35),
        Vec3::new(2.16, 0.66, 0.06),
        ws_rot,
        COL_GLASS,
        MAT_GLASS,
        ROLE_FIXED,
    );
    push_rotated_box(
        &mut hull,
        Vec3::new(0.0, 2.42, 4.37),
        Vec3::new(0.10, 0.68, 0.08),
        ws_rot,
        COL_ARMOR_DARK,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    for sx in [-1.25_f32, 1.25] {
        push_box(
            &mut hull,
            Vec3::new(sx, 2.40, 3.35),
            Vec3::new(0.05, 0.48, 0.96),
            COL_GLASS,
            MAT_GLASS,
            ROLE_FIXED,
        );
    }
    push_hatch(&mut hull, Vec3::new(-0.52, 2.86, 2.95), 0.28, 0.05, ROLE_PRIMARY);

    // Long rear cargo flatbed & tall canvas-tarped cargo cover (z = -4.38..1.65).
    push_box(
        &mut hull,
        Vec3::new(0.0, 1.54, -1.36),
        Vec3::new(2.48, 0.56, 6.02),
        COL_ARMOR_MID,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    let tarp_xy = [
        (-1.22, 1.82),
        (1.22, 1.82),
        (1.22, 2.76),
        (0.78, 3.22),
        (-0.78, 3.22),
        (-1.22, 2.76),
    ];
    push_extruded_z_profile(&mut hull, &tarp_xy, -4.36, 1.64, COL_ACCENT, MAT_PAINT, ROLE_SECONDARY);
    for i in 0..6 {
        let rz = -4.05 + i as f32 * 1.08;
        push_box(
            &mut hull,
            Vec3::new(0.0, 2.54, rz),
            Vec3::new(2.48, 1.40, 0.07),
            COL_ACCENT_DARK,
            MAT_PAINT,
            ROLE_SECONDARY,
        );
    }
    push_headlights_and_tails(&mut hull, 0.98, 1.00, 4.50, 1.04, 1.18, -4.40);

    UnitMeshPair {
        hull,
        turret: None,
        turret_pivot: [0.0, 0.0, 0.0],
        muzzle_offset: [0.0, 2.20, 4.52],
    }
}

pub(crate) fn build_tiger_had_heli() -> UnitMeshPair {
    let mut hull = MeshData::new();

    // 3-point wheeled landing gear strictly grounded at y = 0.0.
    for sx in [-1.0_f32, 1.0_f32] {
        push_wheel(
            &mut hull,
            Vec3::new(sx * 1.06, 0.34, 1.82),
            0.34,
            0.22,
            12,
            false,
            COL_GUNMETAL_LIGHT,
            ROLE_FIXED,
        );
        push_capped_cylinder(
            &mut hull,
            Vec3::new(sx * 1.02, 0.34, 1.82),
            Vec3::new(sx * 0.62, 1.32, 1.48),
            0.075,
            0.088,
            8,
            COL_GUNMETAL,
            MAT_METAL,
            ROLE_FIXED,
        );
    }
    push_wheel(
        &mut hull,
        Vec3::new(0.0, 0.22, -6.82),
        0.22,
        0.16,
        10,
        false,
        COL_GUNMETAL_LIGHT,
        ROLE_FIXED,
    );
    push_capped_cylinder(
        &mut hull,
        Vec3::new(0.0, 0.22, -6.82),
        Vec3::new(0.0, 1.92, -6.68),
        0.048,
        0.062,
        6,
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );

    // Sleek narrow tandem-seat Tiger HAD fuselage.
    let fuse_profile = [
        (-1.85, 1.42),
        (1.65, 1.18),
        (4.15, 1.24),
        (5.65, 1.48),
        (5.92, 1.66),
        (4.85, 1.96),
        (3.15, 2.28),
        (1.65, 2.74),
        (-1.35, 2.74),
        (-1.95, 2.38),
    ];
    push_extruded_x_profile(&mut hull, &fuse_profile, -0.68, 0.68, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);

    // Signature French Tiger HAD chin-mounted 30mm GIAT 30 M781 autocannon turret!
    push_capped_cylinder(
        &mut hull,
        Vec3::new(0.0, 1.12, 4.95),
        Vec3::new(0.0, 1.32, 4.95),
        0.24,
        0.26,
        10,
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );
    push_box(
        &mut hull,
        Vec3::new(0.0, 1.06, 5.10),
        Vec3::new(0.28, 0.24, 0.48),
        COL_GUNMETAL_LIGHT,
        MAT_METAL,
        ROLE_FIXED,
    );
    push_capped_cylinder(
        &mut hull,
        Vec3::new(0.0, 1.04, 5.30),
        Vec3::new(0.0, 1.02, 6.45),
        0.036,
        0.026,
        8,
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );
    push_capped_cylinder(
        &mut hull,
        Vec3::new(0.0, 1.02, 6.42),
        Vec3::new(0.0, 1.02, 6.58),
        0.045,
        0.040,
        8,
        COL_GUNMETAL_LIGHT,
        MAT_METAL,
        ROLE_FIXED,
    );

    // Nose pitot probe & tandem stepped dark glass canopy.
    push_capped_cylinder(
        &mut hull,
        Vec3::new(0.0, 1.62, 5.88),
        Vec3::new(0.0, 1.64, 6.45),
        0.022,
        0.010,
        6,
        COL_GUNMETAL_LIGHT,
        MAT_METAL,
        ROLE_FIXED,
    );
    let canopy_profile = [
        (1.30, 2.22),
        (4.40, 1.92),
        (3.60, 2.52),
        (2.35, 2.86),
        (1.45, 2.78),
    ];
    push_extruded_x_profile(&mut hull, &canopy_profile, -0.58, 0.58, COL_GLASS, MAT_GLASS, ROLE_FIXED);
    push_rotated_box(
        &mut hull,
        Vec3::new(0.0, 2.50, 2.95),
        Vec3::new(1.20, 0.08, 0.10),
        Quat::from_rotation_x(-0.32),
        COL_ARMOR_DARK,
        MAT_PAINT,
        ROLE_PRIMARY,
    );

    // Signature Tiger HAD roof-mounted Strix gyro-stabilized sight turret above cockpit.
    push_capped_cylinder(
        &mut hull,
        Vec3::new(0.0, 2.76, 1.95),
        Vec3::new(0.0, 3.04, 1.95),
        0.16,
        0.15,
        10,
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );
    push_box(
        &mut hull,
        Vec3::new(0.0, 3.16, 2.02),
        Vec3::new(0.36, 0.24, 0.36),
        COL_ACCENT,
        MAT_PAINT,
        ROLE_SECONDARY,
    );
    push_box(
        &mut hull,
        Vec3::new(0.0, 3.16, 2.21),
        Vec3::new(0.24, 0.16, 0.05),
        COL_OPTIC_LENS,
        MAT_GLASS,
        ROLE_FIXED,
    );

    // Twin MTR390 engine nacelles & upturned IR-suppressing exhausts + sponson fairings.
    for sx in [-1.0_f32, 1.0_f32] {
        push_capped_cylinder(
            &mut hull,
            Vec3::new(sx * 0.62, 2.48, -1.65),
            Vec3::new(sx * 0.62, 2.48, 1.38),
            0.34,
            0.30,
            10,
            COL_ARMOR_MID,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
        push_capped_cylinder(
            &mut hull,
            Vec3::new(sx * 0.62, 2.48, 1.34),
            Vec3::new(sx * 0.62, 2.48, 1.44),
            0.24,
            0.24,
            10,
            COL_RUBBER_DARK,
            MAT_RUBBER,
            ROLE_FIXED,
        );
        push_box(
            &mut hull,
            Vec3::new(sx * 0.72, 2.52, -1.78),
            Vec3::new(0.28, 0.30, 0.68),
            COL_EXHAUST,
            MAT_METAL,
            ROLE_FIXED,
        );
        push_box(
            &mut hull,
            Vec3::new(sx * 0.76, 1.48, 0.85),
            Vec3::new(0.28, 0.42, 2.35),
            COL_ACCENT_DARK,
            MAT_PAINT,
            ROLE_SECONDARY,
        );
    }

    // Stub weapon wings with Hellfire 4-rail ATGM pods & outer SNEB rocket / Mistral pods.
    for sx in [-1.0_f32, 1.0_f32] {
        push_wing_panel(
            &mut hull,
            Vec3::new(sx * 0.64, 1.82, 1.15),
            Vec3::new(sx * 0.64, 1.82, -0.15),
            Vec3::new(sx * 2.46, 1.62, 0.78),
            Vec3::new(sx * 2.46, 1.62, -0.10),
            0.18,
            0.12,
            COL_ARMOR_MID,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
        // Inner 4-missile Hellfire rack.
        push_box(
            &mut hull,
            Vec3::new(sx * 1.48, 1.54, 0.42),
            Vec3::new(0.10, 0.24, 0.68),
            COL_GUNMETAL,
            MAT_METAL,
            ROLE_FIXED,
        );
        for (ox, oy) in [(-0.14_f32, -0.12_f32), (0.14, -0.12), (-0.14, 0.12), (0.14, 0.12)] {
            push_capped_cylinder(
                &mut hull,
                Vec3::new(sx * 1.48 + ox, 1.30 + oy, -0.35),
                Vec3::new(sx * 1.48 + ox, 1.30 + oy, 1.25),
                0.068,
                0.048,
                8,
                COL_ACCENT,
                MAT_PAINT,
                ROLE_SECONDARY,
            );
        }
        // Outer SNEB rocket / Mistral pod.
        push_box(
            &mut hull,
            Vec3::new(sx * 2.18, 1.48, 0.34),
            Vec3::new(0.08, 0.22, 0.48),
            COL_GUNMETAL,
            MAT_METAL,
            ROLE_FIXED,
        );
        push_capped_cylinder(
            &mut hull,
            Vec3::new(sx * 2.18, 1.30, -0.45),
            Vec3::new(sx * 2.18, 1.30, 1.18),
            0.145,
            0.145,
            10,
            COL_ACCENT_DARK,
            MAT_PAINT,
            ROLE_SECONDARY,
        );
    }

    // Slender tail boom, swept fin, horizontal stabilizer & 3-blade tail rotor.
    let boom_bot = [
        (-0.34, -1.78),
        (0.34, -1.78),
        (0.18, -6.95),
        (-0.18, -6.95),
    ];
    let boom_top = [
        (-0.26, -1.78),
        (0.26, -1.78),
        (0.12, -6.95),
        (-0.12, -6.95),
    ];
    push_frustum_y_polygon(&mut hull, &boom_bot, &boom_top, 1.94, 2.48, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);

    push_wing_panel(
        &mut hull,
        Vec3::new(0.0, 2.02, -5.85),
        Vec3::new(0.0, 2.02, -7.28),
        Vec3::new(0.0, 3.72, -6.78),
        Vec3::new(0.0, 3.72, -7.72),
        0.22,
        0.10,
        COL_ARMOR_HI,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    for sx in [-1.0_f32, 1.0_f32] {
        push_wing_panel(
            &mut hull,
            Vec3::new(sx * 0.16, 2.24, -5.82),
            Vec3::new(sx * 0.16, 2.24, -6.48),
            Vec3::new(sx * 1.32, 2.24, -6.18),
            Vec3::new(sx * 1.32, 2.24, -6.68),
            0.09,
            0.06,
            COL_ARMOR_MID,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
    }
    let tr_hub = Vec3::new(-0.24, 2.98, -7.12);
    push_capped_cylinder(
        &mut hull,
        Vec3::new(-0.08, 2.98, -7.12),
        Vec3::new(-0.34, 2.98, -7.12),
        0.11,
        0.09,
        8,
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );
    for i in 0..3 {
        let a = i as f32 * (TAU / 3.0);
        push_rotated_box(
            &mut hull,
            tr_hub + Vec3::new(-0.06, a.cos() * 0.56, a.sin() * 0.56),
            Vec3::new(0.03, 1.08, 0.14),
            Quat::from_rotation_x(-a),
            COL_RUBBER_DARK,
            MAT_RUBBER,
            ROLE_FIXED,
        );
    }

    // Hull rotor drive mast housing.
    push_capped_cylinder(
        &mut hull,
        Vec3::new(0.0, 2.66, 0.40),
        Vec3::new(0.0, 3.15, 0.40),
        0.24,
        0.16,
        10,
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );

    // `turret` = 4-blade main rotor + aerodynamic hub dome pivoted at [0.0, 3.15, 0.40].
    let mut turret = MeshData::new();
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.0, -0.03, 0.0),
        Vec3::new(0.0, 0.36, 0.0),
        0.32,
        0.26,
        12,
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.0, 0.36, 0.0),
        Vec3::new(0.0, 0.48, 0.0),
        0.24,
        0.12,
        10,
        COL_ACCENT,
        MAT_PAINT,
        ROLE_SECONDARY,
    );
    for i in 0..4 {
        let yaw = i as f32 * (TAU / 4.0);
        push_rotor_blade(&mut turret, Vec3::new(0.0, 0.18, 0.0), yaw, 0.34, 6.45, 0.36, 0.055, 0.06);
    }

    UnitMeshPair {
        hull,
        turret: Some(turret),
        turret_pivot: [0.0, 3.15, 0.40],
        muzzle_offset: [0.0, -2.12, 6.18],
    }
}

pub(crate) fn build_caracal_heli() -> UnitMeshPair {
    let mut hull = MeshData::new();

    // Tricycle retractable gear deployed and grounded cleanly at y = 0.0.
    for sx in [-1.22_f32, 1.22] {
        push_box(
            &mut hull,
            Vec3::new(sx, 0.42, -0.78),
            Vec3::new(0.14, 0.62, 0.14),
            COL_GUNMETAL,
            MAT_METAL,
            ROLE_FIXED,
        );
        push_wheel(&mut hull, Vec3::new(sx, 0.24, -0.78), 0.24, 0.18, 10, false, COL_WHEEL_HUB, ROLE_FIXED);
        // Signature rounded EC725 side sponson fuel pods.
        push_capped_cylinder(
            &mut hull,
            Vec3::new(sx * 1.12, 1.04, -2.05),
            Vec3::new(sx * 1.12, 1.04, 0.72),
            0.34,
            0.32,
            10,
            COL_ACCENT_DARK,
            MAT_PAINT,
            ROLE_SECONDARY,
        );
    }
    push_box(
        &mut hull,
        Vec3::new(0.0, 0.42, 3.05),
        Vec3::new(0.14, 0.60, 0.14),
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );
    push_wheel(&mut hull, Vec3::new(0.0, 0.22, 3.05), 0.22, 0.16, 10, false, COL_WHEEL_HUB, ROLE_FIXED);

    // Rounded medium-heavy EC725 Caracal transport fuselage (~16.7m overall).
    push_capped_cylinder(
        &mut hull,
        Vec3::new(0.0, 1.72, -3.10),
        Vec3::new(0.0, 1.72, 2.80),
        1.08,
        1.08,
        14,
        COL_ARMOR,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    push_box(
        &mut hull,
        Vec3::new(0.0, 1.32, -0.10),
        Vec3::new(2.04, 0.96, 5.65),
        COL_ARMOR_DARK,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    // Sliding side cabin doors + windows.
    for sx in [-1.04_f32, 1.04] {
        push_box(
            &mut hull,
            Vec3::new(sx, 1.62, 0.15),
            Vec3::new(0.06, 1.04, 1.62),
            COL_ARMOR_MID,
            MAT_PAINT,
            ROLE_SECONDARY,
        );
        push_box(
            &mut hull,
            Vec3::new(sx, 1.82, 0.15),
            Vec3::new(0.07, 0.34, 0.68),
            COL_GLASS,
            MAT_GLASS,
            ROLE_FIXED,
        );
    }

    // Rounded Caracal cockpit nose, radar radome & aerial refueling probe!
    push_capped_cylinder(
        &mut hull,
        Vec3::new(0.0, 1.56, 2.75),
        Vec3::new(0.0, 1.36, 4.45),
        0.98,
        0.48,
        12,
        COL_ARMOR_HI,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    push_rotated_box(
        &mut hull,
        Vec3::new(0.0, 2.02, 3.12),
        Vec3::new(1.62, 0.56, 1.30),
        Quat::from_rotation_x(0.54),
        COL_GLASS,
        MAT_GLASS,
        ROLE_FIXED,
    );
    // Nose chin weather radar dome + starboard extendable refueling probe.
    push_capped_cylinder(
        &mut hull,
        Vec3::new(0.0, 1.24, 4.35),
        Vec3::new(0.0, 1.20, 4.82),
        0.34,
        0.16,
        10,
        COL_RUBBER_DARK,
        MAT_RUBBER,
        ROLE_FIXED,
    );
    push_capped_cylinder(
        &mut hull,
        Vec3::new(-0.62, 1.18, 3.25),
        Vec3::new(-0.62, 1.18, 5.85),
        0.045,
        0.030,
        8,
        COL_GUNMETAL_LIGHT,
        MAT_METAL,
        ROLE_FIXED,
    );

    // Rear cabin taper + twin top Makila 2A1 turbine nacelles.
    push_capped_cylinder(
        &mut hull,
        Vec3::new(0.0, 1.84, -3.05),
        Vec3::new(0.0, 2.18, -4.35),
        0.96,
        0.48,
        12,
        COL_ARMOR_MID,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    for sx in [-0.48_f32, 0.48] {
        push_box(
            &mut hull,
            Vec3::new(sx, 2.86, 0.15),
            Vec3::new(0.68, 0.58, 3.25),
            COL_ARMOR_HI,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
        push_capped_cylinder(
            &mut hull,
            Vec3::new(sx, 2.86, 1.78),
            Vec3::new(sx, 2.86, 1.98),
            0.24,
            0.22,
            10,
            COL_GRILLE,
            MAT_METAL,
            ROLE_FIXED,
        );
        push_capped_cylinder(
            &mut hull,
            Vec3::new(sx, 2.86, -1.52),
            Vec3::new(sx, 2.86, -1.96),
            0.22,
            0.20,
            10,
            COL_EXHAUST,
            MAT_METAL,
            ROLE_FIXED,
        );
    }

    // Tail boom, swept vertical fin, horizontal stabilizer & 4-blade tail rotor.
    push_capped_cylinder(
        &mut hull,
        Vec3::new(0.0, 2.24, -4.15),
        Vec3::new(0.0, 2.42, -9.45),
        0.44,
        0.24,
        10,
        COL_ARMOR,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    push_wing_panel(
        &mut hull,
        Vec3::new(0.0, 2.42, -8.20),
        Vec3::new(0.0, 2.42, -9.60),
        Vec3::new(0.0, 4.32, -9.35),
        Vec3::new(0.0, 4.32, -10.12),
        0.20,
        0.10,
        COL_ARMOR_HI,
        MAT_PAINT,
        ROLE_SECONDARY,
    );
    push_wing_panel(
        &mut hull,
        Vec3::new(0.24, 2.74, -8.60),
        Vec3::new(0.24, 2.74, -9.32),
        Vec3::new(1.75, 2.70, -8.95),
        Vec3::new(1.75, 2.70, -9.42),
        0.12,
        0.07,
        COL_ARMOR_MID,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    push_capped_cylinder(
        &mut hull,
        Vec3::new(0.0, 2.95, 0.15),
        Vec3::new(0.0, 3.60, 0.15),
        0.24,
        0.20,
        10,
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );

    // 5-blade Spheriflex main rotor (span > 13m in X & Z).
    let mut turret = MeshData::new();
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.0, -0.02, 0.0),
        Vec3::new(0.0, 0.44, 0.0),
        0.46,
        0.38,
        12,
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.0, 0.44, 0.0),
        Vec3::new(0.0, 0.56, 0.0),
        0.34,
        0.16,
        10,
        COL_ACCENT,
        MAT_PAINT,
        ROLE_SECONDARY,
    );
    for b in 0..5 {
        let ang = (b as f32) * (TAU / 5.0);
        push_rotor_blade(&mut turret, Vec3::new(0.0, 0.28, 0.0), ang, 0.40, 7.35, 0.40, 0.06, 0.08);
    }

    UnitMeshPair {
        hull,
        turret: Some(turret),
        turret_pivot: [0.0, 3.55, 0.15],
        muzzle_offset: [0.0, -2.05, 4.85],
    }
}

pub(crate) fn build_mirage2000d_jet() -> UnitMeshPair {
    let mut hull = MeshData::new();

    // Tricycle landing gear grounded cleanly at y = 0.0 (~14.36m long, ~9.2m wingspan).
    for sx in [-0.14_f32, 0.14] {
        push_wheel(&mut hull, Vec3::new(sx, 0.22, 4.15), 0.22, 0.12, 10, false, COL_GUNMETAL_LIGHT, ROLE_FIXED);
    }
    push_capped_cylinder(
        &mut hull,
        Vec3::new(0.0, 0.22, 4.15),
        Vec3::new(0.0, 1.38, 4.05),
        0.065,
        0.080,
        8,
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );
    for sx in [-1.0_f32, 1.0_f32] {
        push_wheel(&mut hull, Vec3::new(sx * 1.48, 0.36, -1.35), 0.36, 0.20, 12, false, COL_GUNMETAL_LIGHT, ROLE_FIXED);
        push_capped_cylinder(
            &mut hull,
            Vec3::new(sx * 1.44, 0.36, -1.35),
            Vec3::new(sx * 0.88, 1.44, -1.25),
            0.080,
            0.095,
            8,
            COL_GUNMETAL,
            MAT_METAL,
            ROLE_FIXED,
        );
    }

    // Sleek area-ruled Mirage 2000D central fuselage & sharp pointed radome nose.
    push_capped_cylinder(
        &mut hull,
        Vec3::new(0.0, 1.56, -5.85),
        Vec3::new(0.0, 1.56, 4.10),
        0.72,
        0.64,
        14,
        COL_ARMOR,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    push_capped_cylinder(
        &mut hull,
        Vec3::new(0.0, 1.56, 4.05),
        Vec3::new(0.0, 1.50, 7.35),
        0.64,
        0.05,
        14,
        COL_ARMOR_HI,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    push_capped_cylinder(
        &mut hull,
        Vec3::new(0.0, 1.50, 7.30),
        Vec3::new(0.0, 1.50, 7.82),
        0.024,
        0.008,
        6,
        COL_GUNMETAL_LIGHT,
        MAT_METAL,
        ROLE_FIXED,
    );

    // Tandem 2-seat dark glass canopy (`MAT_GLASS`) & dorsal spine.
    let canopy_profile = [
        (0.55, 2.08),
        (4.15, 1.88),
        (3.45, 2.48),
        (2.15, 2.66),
        (0.85, 2.42),
    ];
    push_extruded_x_profile(&mut hull, &canopy_profile, -0.40, 0.40, COL_GLASS, MAT_GLASS, ROLE_FIXED);
    push_box(
        &mut hull,
        Vec3::new(0.0, 2.42, 2.38),
        Vec3::new(0.82, 0.12, 0.10),
        COL_ARMOR_DARK,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    push_box(
        &mut hull,
        Vec3::new(0.0, 2.22, -2.55),
        Vec3::new(0.48, 0.36, 5.95),
        COL_ARMOR_MID,
        MAT_PAINT,
        ROLE_PRIMARY,
    );

    // Iconic semicircular side intakes with shock cones & single SNECMA M53 exhaust nozzle.
    for sx in [-1.0_f32, 1.0_f32] {
        push_capped_cylinder(
            &mut hull,
            Vec3::new(sx * 0.72, 1.54, -1.65),
            Vec3::new(sx * 0.72, 1.54, 2.15),
            0.38,
            0.38,
            10,
            COL_ARMOR_DARK,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
        push_capped_cylinder(
            &mut hull,
            Vec3::new(sx * 0.72, 1.54, 2.12),
            Vec3::new(sx * 0.72, 1.54, 2.22),
            0.30,
            0.30,
            10,
            COL_GRILLE,
            MAT_METAL,
            ROLE_FIXED,
        );
        push_capped_cylinder(
            &mut hull,
            Vec3::new(sx * 0.72, 1.54, 2.15),
            Vec3::new(sx * 0.72, 1.54, 2.48),
            0.22,
            0.03,
            8,
            COL_GUNMETAL_LIGHT,
            MAT_METAL,
            ROLE_FIXED,
        );
    }
    push_capped_cylinder(
        &mut hull,
        Vec3::new(0.0, 1.56, -5.80),
        Vec3::new(0.0, 1.56, -6.72),
        0.54,
        0.46,
        12,
        COL_EXHAUST,
        MAT_METAL,
        ROLE_FIXED,
    );

    // Iconic pure tailless cropped delta main wings (NO tailplanes, NO canards!) + strike ordinance.
    for sx in [-1.0_f32, 1.0_f32] {
        push_wing_panel(
            &mut hull,
            Vec3::new(sx * 0.68, 1.46, 1.65),
            Vec3::new(sx * 0.68, 1.46, -4.75),
            Vec3::new(sx * 4.78, 1.42, -3.55),
            Vec3::new(sx * 4.78, 1.42, -4.95),
            0.20,
            0.08,
            COL_ARMOR,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
        // Underwing strike fuel tank + guided bomb / SCALP pylon.
        push_box(
            &mut hull,
            Vec3::new(sx * 1.92, 1.24, -1.95),
            Vec3::new(0.10, 0.24, 1.45),
            COL_GUNMETAL,
            MAT_METAL,
            ROLE_FIXED,
        );
        push_capped_cylinder(
            &mut hull,
            Vec3::new(sx * 1.92, 0.96, -3.65),
            Vec3::new(sx * 1.92, 0.96, -0.05),
            0.24,
            0.12,
            10,
            COL_ACCENT_DARK,
            MAT_PAINT,
            ROLE_SECONDARY,
        );
        // Outer Magic II / MICA AAM on wing pylon.
        push_capped_cylinder(
            &mut hull,
            Vec3::new(sx * 3.45, 1.22, -4.15),
            Vec3::new(sx * 3.45, 1.22, -1.55),
            0.09,
            0.05,
            8,
            COL_ARMOR_HI,
            MAT_PAINT,
            ROLE_FIXED,
        );
    }

    // Single tall swept Mirage 2000 vertical tail fin.
    push_wing_panel(
        &mut hull,
        Vec3::new(0.0, 2.24, -2.55),
        Vec3::new(0.0, 2.24, -5.85),
        Vec3::new(0.0, 4.95, -5.05),
        Vec3::new(0.0, 4.95, -6.15),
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
        muzzle_offset: [0.0, 1.50, 7.82],
    }
}

pub(crate) fn build_rafale_jet() -> UnitMeshPair {
    let mut hull = MeshData::new();

    // Tricycle landing gear grounded cleanly at y = 0.0 (~15.27m long, ~10.8m wingspan).
    for sx in [-0.15_f32, 0.15] {
        push_wheel(&mut hull, Vec3::new(sx, 0.24, 4.35), 0.24, 0.13, 10, false, COL_GUNMETAL_LIGHT, ROLE_FIXED);
    }
    push_capped_cylinder(
        &mut hull,
        Vec3::new(0.0, 0.24, 4.35),
        Vec3::new(0.0, 1.38, 4.25),
        0.070,
        0.085,
        8,
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );
    for sx in [-1.0_f32, 1.0_f32] {
        push_wheel(&mut hull, Vec3::new(sx * 1.58, 0.38, -1.45), 0.38, 0.22, 12, false, COL_GUNMETAL_LIGHT, ROLE_FIXED);
        push_capped_cylinder(
            &mut hull,
            Vec3::new(sx * 1.54, 0.38, -1.45),
            Vec3::new(sx * 0.96, 1.44, -1.35),
            0.085,
            0.100,
            8,
            COL_GUNMETAL,
            MAT_METAL,
            ROLE_FIXED,
        );
    }

    // Blended twin-engine Rafale central fuselage + pointed radome + fixed refueling probe.
    push_box(
        &mut hull,
        Vec3::new(0.0, 1.48, -0.55),
        Vec3::new(1.72, 0.98, 9.80),
        COL_ARMOR,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    push_capped_cylinder(
        &mut hull,
        Vec3::new(0.0, 1.48, 4.30),
        Vec3::new(0.0, 1.42, 7.95),
        0.64,
        0.05,
        12,
        COL_ARMOR_HI,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    // Signature fixed aerial refueling probe right (-X) of cockpit + OSF IRST ball.
    push_capped_cylinder(
        &mut hull,
        Vec3::new(-0.34, 1.88, 4.45),
        Vec3::new(-0.42, 1.98, 5.55),
        0.042,
        0.024,
        8,
        COL_GUNMETAL_LIGHT,
        MAT_METAL,
        ROLE_FIXED,
    );
    push_capped_cylinder(
        &mut hull,
        Vec3::new(0.14, 1.84, 5.10),
        Vec3::new(0.14, 1.84, 5.36),
        0.09,
        0.06,
        8,
        COL_OPTIC_LENS,
        MAT_GLASS,
        ROLE_FIXED,
    );

    // Frameless gold/tinted bubble canopy (`MAT_GLASS`).
    push_capped_cylinder(
        &mut hull,
        Vec3::new(0.0, 2.08, 2.45),
        Vec3::new(0.0, 1.98, 4.78),
        0.46,
        0.16,
        12,
        COL_GLASS,
        MAT_GLASS,
        ROLE_FIXED,
    );

    // Iconic kidney-shaped semi-conformal side intakes + twin closely-spaced SNECMA M88 nozzles.
    for sx in [-1.0_f32, 1.0_f32] {
        push_box(
            &mut hull,
            Vec3::new(sx * 0.78, 1.24, 1.85),
            Vec3::new(0.54, 0.56, 3.10),
            COL_ARMOR_DARK,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
        push_box(
            &mut hull,
            Vec3::new(sx * 0.78, 1.24, 3.42),
            Vec3::new(0.46, 0.44, 0.14),
            COL_GRILLE,
            MAT_METAL,
            ROLE_FIXED,
        );
        push_capped_cylinder(
            &mut hull,
            Vec3::new(sx * 0.36, 1.46, -5.35),
            Vec3::new(sx * 0.36, 1.46, -6.28),
            0.34,
            0.30,
            10,
            COL_EXHAUST,
            MAT_METAL,
            ROLE_FIXED,
        );
    }

    // Close-coupled active canards + compound swept delta wings + wingtip MICA rails.
    for sx in [-1.0_f32, 1.0_f32] {
        push_wing_panel(
            &mut hull,
            Vec3::new(sx * 0.64, 1.72, 3.85),
            Vec3::new(sx * 0.64, 1.72, 2.65),
            Vec3::new(sx * 2.38, 1.74, 2.75),
            Vec3::new(sx * 2.38, 1.74, 2.15),
            0.10,
            0.06,
            COL_ARMOR_HI,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
        push_wing_panel(
            &mut hull,
            Vec3::new(sx * 0.78, 1.44, 1.45),
            Vec3::new(sx * 0.78, 1.44, -4.15),
            Vec3::new(sx * 5.45, 1.38, -3.05),
            Vec3::new(sx * 5.45, 1.38, -4.35),
            0.18,
            0.08,
            COL_ARMOR,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
        // Wingtip MICA AAM missiles.
        push_capped_cylinder(
            &mut hull,
            Vec3::new(sx * 5.45, 1.38, -4.75),
            Vec3::new(sx * 5.45, 1.38, -2.05),
            0.085,
            0.050,
            8,
            COL_ARMOR_HI,
            MAT_PAINT,
            ROLE_FIXED,
        );
        // Underwing Meteor / drop tank pylons.
        push_capped_cylinder(
            &mut hull,
            Vec3::new(sx * 2.45, 1.02, -3.35),
            Vec3::new(sx * 2.45, 1.02, 0.25),
            0.22,
            0.11,
            10,
            COL_ACCENT_DARK,
            MAT_PAINT,
            ROLE_SECONDARY,
        );
    }

    // Single tall swept Rafale vertical tail fin with Spectra EW top pod.
    push_wing_panel(
        &mut hull,
        Vec3::new(0.0, 1.96, -2.65),
        Vec3::new(0.0, 1.96, -5.55),
        Vec3::new(0.0, 4.92, -4.95),
        Vec3::new(0.0, 4.92, -5.92),
        0.18,
        0.09,
        COL_ARMOR_HI,
        MAT_PAINT,
        ROLE_SECONDARY,
    );
    push_box(
        &mut hull,
        Vec3::new(0.0, 4.92, -5.42),
        Vec3::new(0.14, 0.20, 1.10),
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );

    UnitMeshPair {
        hull,
        turret: None,
        turret_pivot: [0.0, 0.0, 0.0],
        muzzle_offset: [0.0, 1.44, 7.98],
    }
}

pub(crate) fn build_sprat_avlb() -> UnitMeshPair {
    let mut hull = MeshData::new();

    // Heavy French 10x10 wheeled SPRAT bridge layer grounded at y = 0.0 (~12.4m long, ~3.2m wide).
    let wheel_r = 0.56;
    for &az in &[4.15_f32, 2.25, -0.35, -2.25, -4.15] {
        for sx in [-1.0_f32, 1.0_f32] {
            push_wheel(
                &mut hull,
                Vec3::new(sx * 1.24, wheel_r, az),
                wheel_r,
                0.42,
                14,
                true,
                COL_ARMOR_DARK,
                ROLE_PRIMARY,
            );
        }
        push_capped_cylinder(
            &mut hull,
            Vec3::new(-1.12, wheel_r, az),
            Vec3::new(1.12, wheel_r, az),
            0.09,
            0.09,
            8,
            COL_GUNMETAL,
            MAT_METAL,
            ROLE_FIXED,
        );
    }

    // Twin massive chassis spine beams & rear stabilizer jacks.
    for sx in [-0.62_f32, 0.62] {
        push_box(
            &mut hull,
            Vec3::new(sx, 1.16, 0.0),
            Vec3::new(0.22, 0.30, 11.40),
            COL_GUNMETAL,
            MAT_METAL,
            ROLE_FIXED,
        );
    }
    push_box(
        &mut hull,
        Vec3::new(0.0, 1.38, -0.35),
        Vec3::new(2.74, 0.24, 10.60),
        COL_ARMOR_DARK,
        MAT_PAINT,
        ROLE_PRIMARY,
    );

    // Low-profile forward armored SPRAT cab (`z = 3.25..5.55`).
    let cab_profile = [
        (3.25, 1.38),
        (5.38, 1.38),
        (5.58, 1.88),
        (4.85, 2.38),
        (3.25, 2.38),
    ];
    push_extruded_x_profile(&mut hull, &cab_profile, -1.32, 1.32, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);
    let ws_rot = Quat::from_rotation_x(-0.76);
    push_rotated_box(
        &mut hull,
        Vec3::new(0.0, 2.12, 5.18),
        Vec3::new(2.24, 0.62, 0.06),
        ws_rot,
        COL_GLASS,
        MAT_GLASS,
        ROLE_FIXED,
    );
    push_box(
        &mut hull,
        Vec3::new(0.0, 1.02, 5.48),
        Vec3::new(2.68, 0.32, 0.30),
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );

    // Hydraulic launching gantry frame & twin rear stabilizing outriggers.
    push_box(
        &mut hull,
        Vec3::new(0.0, 1.72, 1.85),
        Vec3::new(1.86, 0.56, 1.45),
        COL_GUNMETAL_LIGHT,
        MAT_METAL,
        ROLE_FIXED,
    );
    for sx in [-1.18_f32, 1.18] {
        push_box(
            &mut hull,
            Vec3::new(sx, 1.18, -5.45),
            Vec3::new(0.32, 0.88, 0.36),
            COL_GUNMETAL,
            MAT_METAL,
            ROLE_FIXED,
        );
    }

    // Stacked modular MLC-70 bridge deck spans riding atop the 10x10 carrier.
    for tier_y in [2.14_f32, 2.68] {
        for sx in [-0.94_f32, 0.94] {
            push_box(
                &mut hull,
                Vec3::new(sx, tier_y, -0.45),
                Vec3::new(0.92, 0.42, 10.40),
                COL_ACCENT,
                MAT_METAL,
                ROLE_SECONDARY,
            );
        }
        push_box(
            &mut hull,
            Vec3::new(0.0, tier_y - 0.06, -0.45),
            Vec3::new(1.06, 0.24, 10.10),
            COL_GUNMETAL,
            MAT_METAL,
            ROLE_FIXED,
        );
    }
    for k in -4..=4 {
        let kz = -0.45 + k as f32 * 1.18;
        for sx in [-1.42_f32, 1.42] {
            push_box(
                &mut hull,
                Vec3::new(sx, 2.41, kz),
                Vec3::new(0.08, 0.96, 0.14),
                COL_GUNMETAL,
                MAT_METAL,
                ROLE_FIXED,
            );
        }
    }
    push_headlights_and_tails(&mut hull, 1.12, 1.06, 5.60, 1.18, 1.24, -5.65);

    UnitMeshPair {
        hull,
        turret: None,
        turret_pivot: [0.0, 0.0, 0.0],
        muzzle_offset: [0.0, 2.40, 5.65],
    }
}

fn push_french_soldier(m: &mut MeshData, offset: Vec3, with_eryx: bool, with_antenna: bool) {
    // Boots strictly grounded at y = 0.0.
    let l_foot = offset + Vec3::new(0.14, 0.0, 0.09);
    let r_foot = offset + Vec3::new(-0.14, 0.0, -0.10);
    push_box(m, l_foot + Vec3::new(0.0, 0.055, 0.04), Vec3::new(0.11, 0.11, 0.27), COL_RUBBER_DARK, MAT_RUBBER, ROLE_FIXED);
    push_box(m, r_foot + Vec3::new(0.0, 0.055, 0.04), Vec3::new(0.11, 0.11, 0.27), COL_RUBBER_DARK, MAT_RUBBER, ROLE_FIXED);

    // Legs & kneepads.
    let l_knee = offset + Vec3::new(0.14, 0.49, 0.07);
    let r_knee = offset + Vec3::new(-0.14, 0.48, -0.02);
    let l_hip = offset + Vec3::new(0.12, 0.90, 0.0);
    let r_hip = offset + Vec3::new(-0.12, 0.90, 0.0);
    push_capped_cylinder(m, l_foot + Vec3::Y * 0.09, l_knee, 0.072, 0.082, 8, COL_ARMOR_MID, MAT_PAINT, ROLE_PRIMARY);
    push_capped_cylinder(m, l_knee, l_hip, 0.086, 0.098, 8, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);
    push_capped_cylinder(m, r_foot + Vec3::Y * 0.09, r_knee, 0.072, 0.082, 8, COL_ARMOR_MID, MAT_PAINT, ROLE_PRIMARY);
    push_capped_cylinder(m, r_knee, r_hip, 0.086, 0.098, 8, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);
    push_box(m, l_knee + Vec3::new(0.0, 0.0, 0.082), Vec3::new(0.095, 0.11, 0.045), COL_ACCENT_DARK, MAT_RUBBER, ROLE_SECONDARY);
    push_box(m, r_knee + Vec3::new(0.0, 0.0, 0.082), Vec3::new(0.095, 0.11, 0.045), COL_ACCENT_DARK, MAT_RUBBER, ROLE_SECONDARY);

    // Pelvis, belt & FELIN armored plate carrier + chest mag pouches.
    push_box(m, offset + Vec3::new(0.0, 0.94, 0.0), Vec3::new(0.36, 0.18, 0.24), COL_ARMOR_DARK, MAT_PAINT, ROLE_PRIMARY);
    push_box(m, offset + Vec3::new(0.0, 1.24, 0.0), Vec3::new(0.42, 0.46, 0.26), COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);
    push_box(m, offset + Vec3::new(0.0, 1.24, 0.02), Vec3::new(0.39, 0.40, 0.30), COL_ACCENT, MAT_PAINT, ROLE_SECONDARY);
    for px in [-0.11_f32, 0.0, 0.11] {
        push_box(m, offset + Vec3::new(px, 1.15, 0.18), Vec3::new(0.082, 0.14, 0.065), COL_ACCENT_DARK, MAT_PAINT, ROLE_SECONDARY);
    }
    push_box(m, offset + Vec3::new(0.0, 1.24, -0.22), Vec3::new(0.32, 0.38, 0.18), COL_ACCENT_DARK, MAT_PAINT, ROLE_SECONDARY);
    if with_antenna {
        push_antenna(m, offset + Vec3::new(0.13, 1.40, -0.23), 0.42, -0.05);
    }

    // Neck, head (skin), French Spectra/F3 helmet + FELIN eye-pro visor.
    push_capped_cylinder(m, offset + Vec3::new(0.0, 1.46, 0.0), offset + Vec3::new(0.0, 1.56, 0.01), 0.062, 0.058, 8, COL_SKIN, MAT_PAINT, ROLE_FIXED);
    push_capped_cylinder(m, offset + Vec3::new(0.0, 1.55, 0.02), offset + Vec3::new(0.0, 1.71, 0.02), 0.098, 0.092, 10, COL_SKIN, MAT_PAINT, ROLE_FIXED);
    push_capped_cylinder(m, offset + Vec3::new(0.0, 1.63, 0.00), offset + Vec3::new(0.0, 1.75, 0.00), 0.145, 0.138, 12, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);
    push_capped_cylinder(m, offset + Vec3::new(0.0, 1.75, 0.00), offset + Vec3::new(0.0, 1.82, 0.00), 0.136, 0.075, 10, COL_ARMOR_HI, MAT_PAINT, ROLE_PRIMARY);
    push_box(m, offset + Vec3::new(0.0, 1.68, 0.135), Vec3::new(0.16, 0.055, 0.042), COL_GLASS, MAT_GLASS, ROLE_FIXED);

    if with_eryx {
        // Arms gripping shoulder-mounted MBDA Eryx ATGM launcher (-X right shoulder).
        let l_shoulder = offset + Vec3::new(0.24, 1.39, 0.0);
        let r_shoulder = offset + Vec3::new(-0.24, 1.39, 0.0);
        let l_elbow = offset + Vec3::new(0.12, 1.28, 0.24);
        let r_elbow = offset + Vec3::new(-0.28, 1.28, 0.12);
        let l_hand = offset + Vec3::new(-0.14, 1.44, 0.34);
        let r_hand = offset + Vec3::new(-0.22, 1.42, 0.14);
        push_capped_cylinder(m, l_shoulder, l_elbow, 0.068, 0.058, 8, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);
        push_capped_cylinder(m, l_elbow, l_hand, 0.055, 0.044, 8, COL_ARMOR_MID, MAT_PAINT, ROLE_PRIMARY);
        push_capped_cylinder(m, r_shoulder, r_elbow, 0.068, 0.058, 8, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);
        push_capped_cylinder(m, r_elbow, r_hand, 0.055, 0.044, 8, COL_ARMOR_MID, MAT_PAINT, ROLE_PRIMARY);

        // Eryx ATGM launcher tube + front flared bell + side firing unit optic.
        let ex = offset.x - 0.21;
        let ey = 1.54;
        push_capped_cylinder(
            m,
            Vec3::new(ex, ey, offset.z - 0.38),
            Vec3::new(ex, ey, offset.z + 0.56),
            0.078,
            0.078,
            10,
            COL_ACCENT_DARK,
            MAT_PAINT,
            ROLE_SECONDARY,
        );
        push_capped_cylinder(
            m,
            Vec3::new(ex, ey, offset.z + 0.52),
            Vec3::new(ex, ey, offset.z + 0.70),
            0.092,
            0.092,
            10,
            COL_RUBBER_DARK,
            MAT_RUBBER,
            ROLE_FIXED,
        );
        push_box(m, Vec3::new(ex + 0.09, ey - 0.02, offset.z + 0.16), Vec3::new(0.11, 0.14, 0.24), COL_GUNMETAL, MAT_METAL, ROLE_FIXED);
        push_box(m, Vec3::new(ex + 0.09, ey - 0.02, offset.z + 0.29), Vec3::new(0.06, 0.06, 0.03), COL_OPTIC_LENS, MAT_GLASS, ROLE_FIXED);
    } else {
        // Arms holding FAMAS bullpup assault rifle along +Z.
        let l_shoulder = offset + Vec3::new(0.24, 1.39, 0.0);
        let r_shoulder = offset + Vec3::new(-0.24, 1.39, 0.0);
        let l_elbow = offset + Vec3::new(0.18, 1.21, 0.24);
        let r_elbow = offset + Vec3::new(-0.24, 1.18, 0.10);
        let l_hand = offset + Vec3::new(-0.04, 1.28, 0.42);
        let r_hand = offset + Vec3::new(-0.10, 1.24, 0.22);
        push_capped_cylinder(m, l_shoulder, l_elbow, 0.068, 0.058, 8, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);
        push_capped_cylinder(m, l_elbow, l_hand, 0.055, 0.044, 8, COL_ARMOR_MID, MAT_PAINT, ROLE_PRIMARY);
        push_capped_cylinder(m, r_shoulder, r_elbow, 0.068, 0.058, 8, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);
        push_capped_cylinder(m, r_elbow, r_hand, 0.055, 0.044, 8, COL_ARMOR_MID, MAT_PAINT, ROLE_PRIMARY);
        push_box(m, l_hand, Vec3::new(0.07, 0.07, 0.08), COL_RUBBER, MAT_RUBBER, ROLE_FIXED);
        push_box(m, r_hand, Vec3::new(0.07, 0.07, 0.08), COL_RUBBER, MAT_RUBBER, ROLE_FIXED);

        // Iconic FAMAS bullpup silhouette: rear receiver/magazine, tall full-length carry handle ("clairon").
        let fx = offset.x - 0.08;
        let fy = 1.29;
        push_box(m, Vec3::new(fx, fy, offset.z + 0.18), Vec3::new(0.054, 0.10, 0.48), COL_GUNMETAL, MAT_METAL, ROLE_FIXED);
        push_box(m, Vec3::new(fx, fy + 0.085, offset.z + 0.22), Vec3::new(0.036, 0.045, 0.36), COL_GUNMETAL, MAT_METAL, ROLE_FIXED);
        push_box(m, Vec3::new(fx, fy - 0.09, offset.z + 0.06), Vec3::new(0.032, 0.14, 0.062), COL_RUBBER_DARK, MAT_RUBBER, ROLE_FIXED);
        push_capped_cylinder(
            m,
            Vec3::new(fx, fy + 0.015, offset.z + 0.40),
            Vec3::new(fx, fy + 0.015, offset.z + 0.78),
            0.014,
            0.012,
            6,
            COL_GUNMETAL_LIGHT,
            MAT_METAL,
            ROLE_FIXED,
        );
    }
}

pub(crate) fn build_infantry_fra() -> UnitMeshPair {
    let mut m = MeshData::new();

    // 3-soldier French FELIN squad grounded at y = 0.0:
    // Pointman / Squad Leader with FAMAS + radio, Eryx ATGM gunner, and rifleman with FAMAS.
    push_french_soldier(&mut m, Vec3::new(0.0, 0.0, 0.28), false, true);
    push_french_soldier(&mut m, Vec3::new(-0.78, 0.0, -0.22), true, false);
    push_french_soldier(&mut m, Vec3::new(0.78, 0.0, -0.20), false, false);

    UnitMeshPair {
        hull: m,
        turret: None,
        turret_pivot: [0.0, 0.0, 0.0],
        muzzle_offset: [-0.08, 1.305, 1.06],
    }
}
