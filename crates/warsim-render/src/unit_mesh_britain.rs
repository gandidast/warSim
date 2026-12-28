use crate::mesh::MeshData;
use crate::unit_mesh::*;
use glam::{Quat, Vec3};
use std::f32::consts::{PI, TAU};

// ============================================================================
// GREAT BRITAIN (British Army & RAF)
// ============================================================================

/// Challenger 2 MBT: massive boxy-sloped hull, heavy Dorchester side skirts,
/// deep wedge turret cheeks, TOGS II sight, and long 120mm L30A1 rifled gun.
pub(crate) fn build_challenger2() -> UnitMeshPair {
    let mut hull = MeshData::new();

    // 6 heavy roadwheels per side grounded cleanly at y = 0.0.
    for sx in [-1.0_f32, 1.0_f32] {
        push_track_assembly(
            &mut hull,
            sx * 1.44,
            0.64,
            -2.42,
            2.38,
            6,
            0.37,
            -3.12,
            0.70,
            0.34,
            3.18,
            0.76,
            0.32,
            0.08,
            true,
        );
    }

    // Lower hull belly tub.
    let tub_profile = [
        (-3.72, 0.44),
        (2.88, 0.44),
        (3.86, 0.96),
        (2.14, 1.52),
        (-3.78, 1.52),
        (-3.78, 0.98),
    ];
    push_extruded_x_profile(&mut hull, &tub_profile, -1.12, 1.12, COL_ARMOR_DARK, MAT_PAINT, ROLE_PRIMARY);

    // Wide upper hull deck & sponsons spanning over tracks.
    let upper_profile = [
        (-3.86, 0.98),
        (3.88, 0.96),
        (2.18, 1.54),
        (-3.80, 1.54),
    ];
    push_extruded_x_profile(&mut hull, &upper_profile, -1.86, 1.86, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);

    // Heavy Dorchester reactive/composite lower glacis block.
    push_rotated_box(
        &mut hull,
        Vec3::new(0.0, 0.72, 3.64),
        Vec3::new(2.26, 0.42, 0.68),
        Quat::from_rotation_x(-0.36),
        COL_ACCENT_DARK,
        MAT_PAINT,
        ROLE_SECONDARY,
    );

    // Heavy thick segmented Dorchester side skirts + mudguards.
    for sx in [-1.0_f32, 1.0_f32] {
        // Thick forward Chobham skirt blocks.
        for i in 0..3 {
            let sz = 1.05 + i as f32 * 0.88;
            push_box(
                &mut hull,
                Vec3::new(sx * 1.88, 0.92, sz),
                Vec3::new(0.18, 0.74, 0.84),
                COL_ARMOR_MID,
                MAT_PAINT,
                ROLE_PRIMARY,
            );
        }
        // Rear segmented armor skirts.
        for i in 0..4 {
            let sz = -2.85 + i as f32 * 0.94;
            push_box(
                &mut hull,
                Vec3::new(sx * 1.86, 0.96, sz),
                Vec3::new(0.12, 0.60, 0.88),
                COL_ARMOR,
                MAT_PAINT,
                ROLE_PRIMARY,
            );
        }
        // Lower rubber skirt trim.
        push_box(
            &mut hull,
            Vec3::new(sx * 1.86, 0.60, -0.40),
            Vec3::new(0.06, 0.14, 5.75),
            COL_RUBBER_DARK,
            MAT_RUBBER,
            ROLE_FIXED,
        );
        // Boxy Challenger 2 front mudguards & rear mudflaps.
        push_rotated_box(
            &mut hull,
            Vec3::new(sx * 1.48, 0.92, 3.66),
            Vec3::new(0.76, 0.14, 0.64),
            Quat::from_rotation_x(0.40),
            COL_ARMOR_DARK,
            MAT_PAINT,
            ROLE_SECONDARY,
        );
        push_box(
            &mut hull,
            Vec3::new(sx * 1.48, 0.84, -3.84),
            Vec3::new(0.74, 0.34, 0.08),
            COL_RUBBER_DARK,
            MAT_RUBBER,
            ROLE_FIXED,
        );
    }

    // Driver central recessed hatch & triple periscopes + spare track links.
    push_hatch(&mut hull, Vec3::new(0.0, 1.54, 2.22), 0.28, 0.05, ROLE_PRIMARY);
    for px in [-0.22, 0.0, 0.22] {
        push_box(
            &mut hull,
            Vec3::new(px, 1.58, 2.54),
            Vec3::new(0.14, 0.06, 0.08),
            COL_GLASS,
            MAT_GLASS,
            ROLE_FIXED,
        );
    }
    push_box(
        &mut hull,
        Vec3::new(0.0, 1.24, 3.22),
        Vec3::new(1.56, 0.07, 0.42),
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );

    // Raised rear Perkins CV12 engine deck with cooling grilles + twin rear external fuel drums.
    push_box(
        &mut hull,
        Vec3::new(0.0, 1.59, -2.52),
        Vec3::new(2.76, 0.12, 2.26),
        COL_ARMOR_HI,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    for sx in [-1.0_f32, 1.0_f32] {
        push_box(
            &mut hull,
            Vec3::new(sx * 0.72, 1.65, -2.35),
            Vec3::new(1.06, 0.06, 1.18),
            COL_GRILLE,
            MAT_METAL,
            ROLE_FIXED,
        );
        push_box(
            &mut hull,
            Vec3::new(sx * 0.76, 1.63, -3.32),
            Vec3::new(0.96, 0.06, 0.42),
            COL_GRILLE,
            MAT_METAL,
            ROLE_FIXED,
        );
        // Rear exhaust manifolds & jettisonable external drum tanks.
        push_box(
            &mut hull,
            Vec3::new(sx * 1.12, 1.26, -3.86),
            Vec3::new(0.46, 0.30, 0.10),
            COL_EXHAUST,
            MAT_METAL,
            ROLE_FIXED,
        );
        push_capped_cylinder(
            &mut hull,
            Vec3::new(sx * 0.92, 1.30, -4.14),
            Vec3::new(sx * 0.28, 1.30, -4.14),
            0.24,
            0.24,
            10,
            COL_ACCENT_DARK,
            MAT_PAINT,
            ROLE_SECONDARY,
        );
        push_box(
            &mut hull,
            Vec3::new(sx * 0.60, 1.26, -3.96),
            Vec3::new(0.12, 0.28, 0.32),
            COL_GUNMETAL,
            MAT_METAL,
            ROLE_FIXED,
        );
    }

    push_headlights_and_tails(&mut hull, 1.50, 1.22, 3.74, 1.54, 1.26, -3.86);

    // Turret (`turret_pivot: [0.0, 1.54, 0.32]`).
    let mut turret = MeshData::new();

    // Main turret core & bustle.
    let core_bot = [
        (-1.32, -2.50),
        (1.32, -2.50),
        (1.42, 0.74),
        (0.50, 1.06),
        (-0.50, 1.06),
        (-1.42, 0.74),
    ];
    let core_top = [
        (-1.24, -2.42),
        (1.24, -2.42),
        (1.30, 0.66),
        (0.46, 0.94),
        (-0.46, 0.94),
        (-1.30, 0.66),
    ];
    push_frustum_y_polygon(&mut turret, &core_bot, &core_top, 0.0, 0.84, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);

    // Deep boxy-sloped Chobham/Dorchester turret cheeks & side armor slabs.
    for sx in [-1.0_f32, 1.0_f32] {
        let flank_bot = [
            (sx * 1.28, -1.78),
            (sx * 1.68, -0.45),
            (sx * 1.72, 0.68),
            (sx * 1.32, 0.82),
        ];
        let flank_top = [
            (sx * 1.22, -1.72),
            (sx * 1.54, -0.42),
            (sx * 1.58, 0.58),
            (sx * 1.22, 0.74),
        ];
        push_frustum_y_polygon(&mut turret, &flank_bot, &flank_top, 0.05, 0.78, COL_ARMOR_MID, MAT_PAINT, ROLE_PRIMARY);

        // Deep sloped Dorchester front cheek wedges flanking the mantlet.
        let cheek_bot = [
            (sx * 0.42, 1.02),
            (sx * 1.36, 0.62),
            (sx * 1.70, 0.68),
            (sx * 0.44, 1.54),
        ];
        let cheek_top = [
            (sx * 0.40, 0.94),
            (sx * 1.28, 0.58),
            (sx * 1.54, 0.64),
            (sx * 0.42, 1.32),
        ];
        push_frustum_y_polygon(&mut turret, &cheek_bot, &cheek_top, 0.06, 0.80, COL_ARMOR_HI, MAT_PAINT, ROLE_PRIMARY);
    }

    // Gun mantlet + iconic Challenger 2 TOGS II thermal sight housing mounted ABOVE gun.
    push_box(
        &mut turret,
        Vec3::new(0.0, 0.42, 1.12),
        Vec3::new(0.82, 0.58, 0.62),
        COL_ARMOR_DARK,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    push_box(
        &mut turret,
        Vec3::new(0.0, 0.82, 1.16),
        Vec3::new(0.46, 0.26, 0.56),
        COL_ACCENT,
        MAT_PAINT,
        ROLE_SECONDARY,
    );
    push_box(
        &mut turret,
        Vec3::new(0.0, 0.82, 1.45),
        Vec3::new(0.32, 0.16, 0.05),
        COL_OPTIC_LENS,
        MAT_GLASS,
        ROLE_FIXED,
    );

    // Commander's SFIM panoramic sight (-X) + commander hatch & loader hatch (+X) with L37A2 GPMG.
    push_hatch(&mut turret, Vec3::new(-0.62, 0.84, -0.28), 0.32, 0.07, ROLE_PRIMARY);
    push_hatch(&mut turret, Vec3::new(0.62, 0.84, -0.20), 0.32, 0.07, ROLE_PRIMARY);
    push_capped_cylinder(
        &mut turret,
        Vec3::new(-0.56, 0.84, 0.28),
        Vec3::new(-0.56, 1.14, 0.28),
        0.16,
        0.15,
        10,
        COL_ACCENT,
        MAT_PAINT,
        ROLE_SECONDARY,
    );
    push_box(
        &mut turret,
        Vec3::new(-0.56, 1.22, 0.30),
        Vec3::new(0.32, 0.22, 0.34),
        COL_ACCENT,
        MAT_PAINT,
        ROLE_SECONDARY,
    );
    push_box(
        &mut turret,
        Vec3::new(-0.56, 1.22, 0.47),
        Vec3::new(0.20, 0.14, 0.04),
        COL_OPTIC_LENS,
        MAT_GLASS,
        ROLE_FIXED,
    );
    push_commander_mg(&mut turret, Vec3::new(0.64, 0.90, 0.14), 0.85);

    // Rectangular rear turret stowage bin + mesh basket + twin antennas.
    push_box(
        &mut turret,
        Vec3::new(0.0, 0.46, -2.74),
        Vec3::new(2.38, 0.56, 0.52),
        COL_ACCENT_DARK,
        MAT_PAINT,
        ROLE_SECONDARY,
    );
    push_box(
        &mut turret,
        Vec3::new(0.0, 0.58, -3.02),
        Vec3::new(2.20, 0.28, 0.14),
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );
    push_antenna(&mut turret, Vec3::new(1.08, 0.84, -2.12), 1.65, -0.18);
    push_antenna(&mut turret, Vec3::new(-1.08, 0.84, -2.12), 1.50, -0.15);

    // Twin 5-tube smoke grenade discharger clusters.
    push_smoke_pod(&mut turret, Vec3::new(1.66, 0.42, 0.10), 0.34, 0.36, 5, 1, ROLE_SECONDARY);
    push_smoke_pod(&mut turret, Vec3::new(-1.66, 0.42, 0.10), -0.34, 0.36, 5, 1, ROLE_SECONDARY);

    // Long 120mm L30A1 rifled gun with segmented thermal sleeve, fume extractor & MRS tab.
    let by = 0.42;
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.0, by, 1.25),
        Vec3::new(0.0, by, 2.76),
        0.122,
        0.106,
        12,
        COL_ARMOR_MID,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    // Offset fume extractor.
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.0, by, 2.72),
        Vec3::new(0.0, by, 2.90),
        0.108,
        0.152,
        12,
        COL_ARMOR_MID,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.0, by, 2.90),
        Vec3::new(0.0, by, 3.52),
        0.152,
        0.152,
        12,
        COL_ARMOR_HI,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.0, by, 3.52),
        Vec3::new(0.0, by, 3.68),
        0.152,
        0.096,
        12,
        COL_ARMOR_MID,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    // Forward thermal sleeve & muzzle tip.
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.0, by, 3.66),
        Vec3::new(0.0, by, 6.62),
        0.094,
        0.082,
        12,
        COL_ARMOR,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    for cz in [2.10, 4.55, 5.65] {
        push_capped_cylinder(
            &mut turret,
            Vec3::new(0.0, by, cz - 0.04),
            Vec3::new(0.0, by, cz + 0.04),
            0.104,
            0.104,
            10,
            COL_GUNMETAL,
            MAT_METAL,
            ROLE_FIXED,
        );
    }
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.0, by, 6.56),
        Vec3::new(0.0, by, 6.72),
        0.092,
        0.086,
        10,
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );
    push_box(
        &mut turret,
        Vec3::new(0.0, by + 0.11, 6.60),
        Vec3::new(0.04, 0.09, 0.06),
        COL_GUNMETAL_LIGHT,
        MAT_METAL,
        ROLE_FIXED,
    );

    UnitMeshPair {
        hull,
        turret: Some(turret),
        turret_pivot: [0.0, 1.54, 0.32],
        muzzle_offset: [0.0, by, 6.74],
    }
}

/// FV510 Warrior tracked IFV: flat vertical armor flanks, rear troop bay,
/// compact high turret & 40mm barrel.
pub(crate) fn build_warrior() -> UnitMeshPair {
    let mut hull = MeshData::new();

    // 6 roadwheels per side grounded at y = 0.0.
    for sx in [-1.0_f32, 1.0_f32] {
        push_track_assembly(
            &mut hull,
            sx * 1.26,
            0.48,
            -2.06,
            2.06,
            6,
            0.33,
            2.68,
            0.70,
            0.31,
            -2.64,
            0.66,
            0.29,
            0.075,
            false,
        );
    }

    // Sturdy Warrior hull with sloped glacis & tall flat rear troop compartment.
    let tub_profile = [
        (-3.16, 0.44),
        (2.42, 0.44),
        (3.18, 1.04),
        (2.58, 1.54),
        (1.18, 1.82),
        (-3.16, 1.82),
        (-3.16, 1.02),
    ];
    push_extruded_x_profile(&mut hull, &tub_profile, -1.00, 1.00, COL_ARMOR_DARK, MAT_PAINT, ROLE_PRIMARY);

    let upper_profile = [
        (-3.16, 0.96),
        (3.18, 1.04),
        (2.58, 1.54),
        (1.18, 1.82),
        (-3.16, 1.82),
    ];
    push_extruded_x_profile(&mut hull, &upper_profile, -1.52, 1.52, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);

    // Flat vertical armor flanks + applique Chobham flank panels & skirt strips.
    for sx in [-1.0_f32, 1.0_f32] {
        push_box(
            &mut hull,
            Vec3::new(sx * 1.56, 1.38, -0.35),
            Vec3::new(0.12, 0.84, 5.20),
            COL_ARMOR_MID,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
        for i in 0..4 {
            let sz = -2.25 + i as f32 * 1.25;
            push_box(
                &mut hull,
                Vec3::new(sx * 1.63, 1.32, sz),
                Vec3::new(0.06, 0.68, 1.12),
                COL_ACCENT_DARK,
                MAT_PAINT,
                ROLE_SECONDARY,
            );
        }
        push_box(
            &mut hull,
            Vec3::new(sx * 1.56, 0.68, 0.0),
            Vec3::new(0.06, 0.16, 5.60),
            COL_RUBBER_DARK,
            MAT_RUBBER,
            ROLE_FIXED,
        );
    }

    // Front-right (-X) Rolls-Royce Condor engine grille & front-left (+X) driver cupola + periscopes.
    push_box(
        &mut hull,
        Vec3::new(-0.74, 1.64, 2.02),
        Vec3::new(1.18, 0.07, 1.15),
        COL_GRILLE,
        MAT_METAL,
        ROLE_FIXED,
    );
    push_hatch(&mut hull, Vec3::new(0.76, 1.66, 2.02), 0.25, 0.05, ROLE_PRIMARY);
    for px in [0.58, 0.76, 0.94] {
        push_box(
            &mut hull,
            Vec3::new(px, 1.70, 2.34),
            Vec3::new(0.12, 0.06, 0.07),
            COL_GLASS,
            MAT_GLASS,
            ROLE_FIXED,
        );
    }

    // Rear troop compartment roof hatches & twin rear infantry doors + vision blocks.
    push_box(
        &mut hull,
        Vec3::new(0.0, 1.84, -2.22),
        Vec3::new(1.75, 0.08, 1.12),
        COL_ACCENT,
        MAT_PAINT,
        ROLE_SECONDARY,
    );
    for dx in [-0.46_f32, 0.46] {
        push_box(
            &mut hull,
            Vec3::new(dx, 1.24, -3.18),
            Vec3::new(0.84, 0.92, 0.08),
            COL_ARMOR_DARK,
            MAT_PAINT,
            ROLE_SECONDARY,
        );
        push_box(
            &mut hull,
            Vec3::new(dx, 1.48, -3.22),
            Vec3::new(0.16, 0.08, 0.04),
            COL_GLASS,
            MAT_GLASS,
            ROLE_FIXED,
        );
    }
    push_headlights_and_tails(&mut hull, 1.28, 1.24, 3.06, 1.28, 1.24, -3.18);

    // Compact high 2-man turret (`turret_pivot: [0.0, 1.82, 0.28]`).
    let mut turret = MeshData::new();
    let t_bot = [
        (-0.84, -0.96),
        (0.84, -0.96),
        (0.88, 0.48),
        (0.52, 0.84),
        (-0.52, 0.84),
        (-0.88, 0.48),
    ];
    let t_top = [
        (-0.68, -0.82),
        (0.68, -0.82),
        (0.72, 0.40),
        (0.42, 0.68),
        (-0.42, 0.68),
        (-0.72, 0.40),
    ];
    push_frustum_y_polygon(&mut turret, &t_bot, &t_top, 0.0, 0.78, COL_ARMOR_HI, MAT_PAINT, ROLE_PRIMARY);

    // Compact armored mantlet + BGTI thermal sight housing (+X) + commander cupola (-X).
    push_box(
        &mut turret,
        Vec3::new(0.0, 0.36, 0.80),
        Vec3::new(0.52, 0.42, 0.38),
        COL_ARMOR_DARK,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    push_box(
        &mut turret,
        Vec3::new(0.54, 0.56, 0.58),
        Vec3::new(0.32, 0.26, 0.44),
        COL_ACCENT,
        MAT_PAINT,
        ROLE_SECONDARY,
    );
    push_box(
        &mut turret,
        Vec3::new(0.54, 0.56, 0.81),
        Vec3::new(0.22, 0.16, 0.04),
        COL_OPTIC_LENS,
        MAT_GLASS,
        ROLE_FIXED,
    );
    push_hatch(&mut turret, Vec3::new(-0.32, 0.78, -0.18), 0.26, 0.08, ROLE_PRIMARY);
    push_hatch(&mut turret, Vec3::new(0.30, 0.78, -0.18), 0.24, 0.06, ROLE_PRIMARY);

    // Rear turret stowage box + twin 4-tube smoke dischargers + antennas.
    push_box(
        &mut turret,
        Vec3::new(0.0, 0.40, -1.06),
        Vec3::new(1.26, 0.38, 0.28),
        COL_ACCENT_DARK,
        MAT_PAINT,
        ROLE_SECONDARY,
    );
    push_smoke_pod(&mut turret, Vec3::new(0.86, 0.36, 0.22), 0.32, 0.35, 4, 1, ROLE_SECONDARY);
    push_smoke_pod(&mut turret, Vec3::new(-0.86, 0.36, 0.22), -0.32, 0.35, 4, 1, ROLE_SECONDARY);
    push_antenna(&mut turret, Vec3::new(0.56, 0.78, -0.68), 1.45, -0.14);
    push_antenna(&mut turret, Vec3::new(-0.56, 0.78, -0.68), 1.32, -0.12);

    // 40mm CTAS / RARDEN main barrel + coaxial MG sleeve.
    let by = 0.38;
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.0, by, 0.88),
        Vec3::new(0.0, by, 1.56),
        0.078,
        0.064,
        10,
        COL_ARMOR_MID,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.0, by, 1.54),
        Vec3::new(0.0, by, 2.74),
        0.056,
        0.044,
        10,
        COL_GUNMETAL_LIGHT,
        MAT_METAL,
        ROLE_FIXED,
    );
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.0, by, 2.72),
        Vec3::new(0.0, by, 2.92),
        0.062,
        0.058,
        8,
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );
    push_capped_cylinder(
        &mut turret,
        Vec3::new(-0.14, by - 0.02, 0.92),
        Vec3::new(-0.14, by - 0.02, 1.36),
        0.024,
        0.020,
        6,
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );

    UnitMeshPair {
        hull,
        turret: Some(turret),
        turret_pivot: [0.0, 1.82, 0.28],
        muzzle_offset: [0.0, by, 2.94],
    }
}

/// FV107 Scimitar CVR(T): compact low-profile tracked recon vehicle with
/// sloped front hood, tight turret & 30mm RARDEN autocannon.
pub(crate) fn build_scimitar() -> UnitMeshPair {
    let mut hull = MeshData::new();

    // 5 CVR(T) roadwheels per side grounded at y = 0.0 (front drive sprocket).
    for sx in [-1.0_f32, 1.0_f32] {
        push_track_assembly(
            &mut hull,
            sx * 0.92,
            0.38,
            -1.52,
            1.52,
            5,
            0.28,
            2.08,
            0.60,
            0.26,
            -2.04,
            0.54,
            0.24,
            0.065,
            false,
        );
    }

    // Compact low CVR(T) aluminum hull with sharply sloped front engine hood.
    let tub_profile = [
        (-2.34, 0.36),
        (1.88, 0.36),
        (2.42, 0.86),
        (1.42, 1.24),
        (-2.34, 1.24),
        (-2.34, 0.84),
    ];
    push_extruded_x_profile(&mut hull, &tub_profile, -0.72, 0.72, COL_ARMOR_DARK, MAT_PAINT, ROLE_PRIMARY);

    let upper_profile = [
        (-2.36, 0.82),
        (2.42, 0.86),
        (1.42, 1.24),
        (-2.36, 1.24),
    ];
    push_extruded_x_profile(&mut hull, &upper_profile, -1.12, 1.12, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);

    // Side track guards & stowage panniers.
    for sx in [-1.0_f32, 1.0_f32] {
        push_box(
            &mut hull,
            Vec3::new(sx * 1.13, 0.88, -0.15),
            Vec3::new(0.08, 0.28, 4.15),
            COL_ARMOR_MID,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
        push_box(
            &mut hull,
            Vec3::new(sx * 1.06, 1.12, -1.25),
            Vec3::new(0.24, 0.26, 1.55),
            COL_ACCENT_DARK,
            MAT_PAINT,
            ROLE_SECONDARY,
        );
    }

    // Sloped front hood radiator grilles (+X) & driver hatch (-X).
    push_rotated_box(
        &mut hull,
        Vec3::new(0.38, 1.06, 1.88),
        Vec3::new(0.84, 0.06, 0.78),
        Quat::from_rotation_x(-0.36),
        COL_GRILLE,
        MAT_METAL,
        ROLE_FIXED,
    );
    push_hatch(&mut hull, Vec3::new(-0.62, 1.24, 1.22), 0.22, 0.04, ROLE_PRIMARY);
    push_box(
        &mut hull,
        Vec3::new(-0.62, 1.28, 1.48),
        Vec3::new(0.18, 0.06, 0.08),
        COL_GLASS,
        MAT_GLASS,
        ROLE_FIXED,
    );
    push_headlights_and_tails(&mut hull, 0.92, 0.96, 2.34, 0.94, 0.98, -2.36);

    // Tight CVR(T) recon turret (`turret_pivot: [0.0, 1.24, -0.18]`).
    let mut turret = MeshData::new();
    let t_bot = [
        (-0.74, -0.78),
        (0.74, -0.78),
        (0.78, 0.36),
        (0.42, 0.68),
        (-0.42, 0.68),
        (-0.78, 0.36),
    ];
    let t_top = [
        (-0.56, -0.64),
        (0.56, -0.64),
        (0.58, 0.28),
        (0.30, 0.54),
        (-0.30, 0.54),
        (-0.58, 0.28),
    ];
    push_frustum_y_polygon(&mut turret, &t_bot, &t_top, 0.0, 0.58, COL_ARMOR_HI, MAT_PAINT, ROLE_PRIMARY);

    // Mantlet, commander cupola, searchlight box & rear bustle.
    push_box(
        &mut turret,
        Vec3::new(0.0, 0.28, 0.64),
        Vec3::new(0.44, 0.32, 0.30),
        COL_ARMOR_DARK,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    push_hatch(&mut turret, Vec3::new(-0.22, 0.58, -0.12), 0.24, 0.07, ROLE_PRIMARY);
    push_hatch(&mut turret, Vec3::new(0.24, 0.58, -0.16), 0.20, 0.05, ROLE_PRIMARY);
    push_box(
        &mut turret,
        Vec3::new(0.46, 0.38, 0.42),
        Vec3::new(0.26, 0.22, 0.28),
        COL_ACCENT,
        MAT_PAINT,
        ROLE_SECONDARY,
    );
    push_box(
        &mut turret,
        Vec3::new(0.46, 0.38, 0.57),
        Vec3::new(0.18, 0.14, 0.04),
        COL_OPTIC_LENS,
        MAT_GLASS,
        ROLE_FIXED,
    );
    push_box(
        &mut turret,
        Vec3::new(0.0, 0.30, -0.88),
        Vec3::new(1.06, 0.30, 0.26),
        COL_ACCENT_DARK,
        MAT_PAINT,
        ROLE_SECONDARY,
    );
    push_smoke_pod(&mut turret, Vec3::new(0.74, 0.26, 0.14), 0.30, 0.35, 4, 1, ROLE_SECONDARY);
    push_smoke_pod(&mut turret, Vec3::new(-0.74, 0.26, 0.14), -0.30, 0.35, 4, 1, ROLE_SECONDARY);
    push_antenna(&mut turret, Vec3::new(0.44, 0.58, -0.54), 1.35, -0.15);

    // Slender long 30mm L21 RARDEN autocannon.
    let by = 0.28;
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.0, by, 0.72),
        Vec3::new(0.0, by, 1.24),
        0.054,
        0.042,
        8,
        COL_ARMOR_MID,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.0, by, 1.22),
        Vec3::new(0.0, by, 2.48),
        0.032,
        0.025,
        8,
        COL_GUNMETAL_LIGHT,
        MAT_METAL,
        ROLE_FIXED,
    );
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.0, by, 2.46),
        Vec3::new(0.0, by, 2.60),
        0.038,
        0.034,
        8,
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );

    UnitMeshPair {
        hull,
        turret: Some(turret),
        turret_pivot: [0.0, 1.24, -0.18],
        muzzle_offset: [0.0, by, 2.62],
    }
}

/// AS-90 Braveheart 155mm SPG: bulky heavy tracked chassis with tall squared turret,
/// long L/39 barrel, prominent fume extractor & multi-baffle muzzle brake.
pub(crate) fn build_as90() -> UnitMeshPair {
    let mut hull = MeshData::new();

    // 6 heavy roadwheels per side grounded at y = 0.0.
    for sx in [-1.0_f32, 1.0_f32] {
        push_track_assembly(
            &mut hull,
            sx * 1.40,
            0.56,
            -2.42,
            2.42,
            6,
            0.35,
            3.12,
            0.72,
            0.32,
            -3.12,
            0.70,
            0.30,
            0.08,
            false,
        );
    }

    // Long heavy AS-90 chassis.
    let tub_profile = [
        (-3.60, 0.46),
        (2.90, 0.46),
        (3.64, 0.98),
        (2.85, 1.54),
        (-3.62, 1.54),
        (-3.62, 1.00),
    ];
    push_extruded_x_profile(&mut hull, &tub_profile, -1.10, 1.10, COL_ARMOR_DARK, MAT_PAINT, ROLE_PRIMARY);

    let upper_profile = [
        (-3.62, 1.00),
        (3.64, 0.98),
        (2.85, 1.54),
        (-3.62, 1.54),
    ];
    push_extruded_x_profile(&mut hull, &upper_profile, -1.72, 1.72, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);

    // Side skirts.
    for sx in [-1.0_f32, 1.0_f32] {
        push_box(
            &mut hull,
            Vec3::new(sx * 1.74, 0.96, 0.0),
            Vec3::new(0.08, 0.62, 6.75),
            COL_ARMOR_MID,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
        push_box(
            &mut hull,
            Vec3::new(sx * 1.74, 0.64, 0.0),
            Vec3::new(0.06, 0.14, 6.75),
            COL_RUBBER_DARK,
            MAT_RUBBER,
            ROLE_FIXED,
        );
    }

    // Front-right (-X) Cummins V8 engine deck louvers & front-left (+X) driver cab.
    push_box(
        &mut hull,
        Vec3::new(-0.74, 1.56, 2.24),
        Vec3::new(1.22, 0.07, 1.42),
        COL_GRILLE,
        MAT_METAL,
        ROLE_FIXED,
    );
    push_hatch(&mut hull, Vec3::new(0.78, 1.54, 2.08), 0.27, 0.05, ROLE_PRIMARY);
    for px in [0.60, 0.78, 0.96] {
        push_box(
            &mut hull,
            Vec3::new(px, 1.58, 2.42),
            Vec3::new(0.12, 0.06, 0.07),
            COL_GLASS,
            MAT_GLASS,
            ROLE_FIXED,
        );
    }

    // Folded front barrel travel lock A-frame.
    for sx in [-1.0_f32, 1.0_f32] {
        push_capped_cylinder(
            &mut hull,
            Vec3::new(sx * 0.38, 1.52, 2.98),
            Vec3::new(sx * 0.14, 1.94, 2.82),
            0.045,
            0.042,
            6,
            COL_GUNMETAL,
            MAT_METAL,
            ROLE_FIXED,
        );
    }
    push_box(
        &mut hull,
        Vec3::new(0.0, 1.94, 2.82),
        Vec3::new(0.38, 0.12, 0.16),
        COL_GUNMETAL_LIGHT,
        MAT_METAL,
        ROLE_FIXED,
    );

    // Rear hull doors & stowage boxes.
    push_box(
        &mut hull,
        Vec3::new(0.0, 1.18, -3.64),
        Vec3::new(1.52, 0.64, 0.08),
        COL_ARMOR_DARK,
        MAT_PAINT,
        ROLE_SECONDARY,
    );
    push_headlights_and_tails(&mut hull, 1.40, 1.18, 3.52, 1.42, 1.18, -3.64);

    // Tall squared AS-90 turret (`turret_pivot: [0.0, 1.54, -0.70]`).
    let mut turret = MeshData::new();
    let t_bot = [
        (-1.58, -2.42),
        (1.58, -2.42),
        (1.58, 1.18),
        (1.18, 1.46),
        (-1.18, 1.46),
        (-1.58, 1.18),
    ];
    let t_top = [
        (-1.44, -2.28),
        (1.44, -2.28),
        (1.44, 0.96),
        (1.06, 1.22),
        (-1.06, 1.22),
        (-1.44, 0.96),
    ];
    push_frustum_y_polygon(&mut turret, &t_bot, &t_top, 0.0, 1.38, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);

    // Side turret stowage baskets & bustle racks.
    for sx in [-1.0_f32, 1.0_f32] {
        push_box(
            &mut turret,
            Vec3::new(sx * 1.62, 0.68, -0.65),
            Vec3::new(0.18, 0.48, 2.45),
            COL_ACCENT_DARK,
            MAT_PAINT,
            ROLE_SECONDARY,
        );
    }
    push_box(
        &mut turret,
        Vec3::new(0.0, 0.78, -2.56),
        Vec3::new(2.74, 0.72, 0.34),
        COL_ACCENT,
        MAT_PAINT,
        ROLE_SECONDARY,
    );

    // Roof hatches, commander cupola + GPMG, direct-fire sight hood, twin antennas.
    push_hatch(&mut turret, Vec3::new(-0.72, 1.38, 0.25), 0.30, 0.08, ROLE_PRIMARY);
    push_hatch(&mut turret, Vec3::new(0.72, 1.38, 0.25), 0.30, 0.08, ROLE_PRIMARY);
    push_commander_mg(&mut turret, Vec3::new(-0.72, 1.46, 0.56), 0.90);
    push_box(
        &mut turret,
        Vec3::new(0.78, 1.12, 1.18),
        Vec3::new(0.32, 0.26, 0.38),
        COL_ACCENT,
        MAT_PAINT,
        ROLE_SECONDARY,
    );
    push_box(
        &mut turret,
        Vec3::new(0.78, 1.12, 1.38),
        Vec3::new(0.20, 0.16, 0.04),
        COL_OPTIC_LENS,
        MAT_GLASS,
        ROLE_FIXED,
    );
    push_smoke_pod(&mut turret, Vec3::new(1.56, 0.68, 0.92), 0.26, 0.35, 5, 1, ROLE_SECONDARY);
    push_smoke_pod(&mut turret, Vec3::new(-1.56, 0.68, 0.92), -0.26, 0.35, 5, 1, ROLE_SECONDARY);
    push_antenna(&mut turret, Vec3::new(1.22, 1.38, -2.05), 1.60, -0.15);
    push_antenna(&mut turret, Vec3::new(-1.22, 1.38, -2.05), 1.45, -0.15);

    // Massive trunnion mantlet & long 155mm L/39 barrel + bore evacuator + slotted muzzle brake.
    let by = 0.72;
    push_box(
        &mut turret,
        Vec3::new(0.0, by, 1.36),
        Vec3::new(0.72, 0.62, 0.64),
        COL_ARMOR_DARK,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.0, by, 1.56),
        Vec3::new(0.0, by, 3.22),
        0.145,
        0.125,
        12,
        COL_ARMOR_MID,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    // Prominent 155mm fume extractor.
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.0, by, 3.18),
        Vec3::new(0.0, by, 3.36),
        0.125,
        0.195,
        12,
        COL_ARMOR_HI,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.0, by, 3.36),
        Vec3::new(0.0, by, 4.02),
        0.195,
        0.195,
        12,
        COL_ARMOR_HI,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.0, by, 4.02),
        Vec3::new(0.0, by, 4.18),
        0.195,
        0.110,
        12,
        COL_ARMOR_MID,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    // Forward rifled tube + slotted double-baffle muzzle brake.
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.0, by, 4.16),
        Vec3::new(0.0, by, 5.88),
        0.106,
        0.098,
        12,
        COL_ARMOR,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    push_box(
        &mut turret,
        Vec3::new(0.0, by, 6.06),
        Vec3::new(0.42, 0.24, 0.40),
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );
    push_box(
        &mut turret,
        Vec3::new(0.0, by, 6.06),
        Vec3::new(0.44, 0.14, 0.14),
        COL_GUNMETAL_LIGHT,
        MAT_METAL,
        ROLE_FIXED,
    );

    UnitMeshPair {
        hull,
        turret: Some(turret),
        turret_pivot: [0.0, 1.54, -0.70],
        muzzle_offset: [0.0, by, 6.26],
    }
}

/// Stormer HVM: stretched CVR(T)-derived tracked AA vehicle with flat-roofed
/// 8-rail Starstreak pod & panoramic ADAD sight turret.
pub(crate) fn build_stormer_hvm() -> UnitMeshPair {
    let mut hull = MeshData::new();

    // 6 roadwheels per side (stretched CVR(T) chassis) grounded at y = 0.0.
    for sx in [-1.0_f32, 1.0_f32] {
        push_track_assembly(
            &mut hull,
            sx * 0.98,
            0.40,
            -1.86,
            1.86,
            6,
            0.28,
            2.42,
            0.62,
            0.26,
            -2.38,
            0.56,
            0.24,
            0.065,
            false,
        );
    }

    // Stretched Stormer hull with sloped front nose & flat-roofed rear missile crew deck.
    let tub_profile = [
        (-2.64, 0.38),
        (2.12, 0.38),
        (2.68, 0.88),
        (1.62, 1.38),
        (0.75, 1.66),
        (-2.64, 1.66),
        (-2.64, 0.86),
    ];
    push_extruded_x_profile(&mut hull, &tub_profile, -0.76, 0.76, COL_ARMOR_DARK, MAT_PAINT, ROLE_PRIMARY);

    let upper_profile = [
        (-2.64, 0.84),
        (2.68, 0.88),
        (1.62, 1.38),
        (0.75, 1.66),
        (-2.64, 1.66),
    ];
    push_extruded_x_profile(&mut hull, &upper_profile, -1.22, 1.22, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);

    // Side track skirts & reload missile stowage panniers.
    for sx in [-1.0_f32, 1.0_f32] {
        push_box(
            &mut hull,
            Vec3::new(sx * 1.24, 0.90, -0.10),
            Vec3::new(0.08, 0.34, 4.75),
            COL_ARMOR_MID,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
        push_box(
            &mut hull,
            Vec3::new(sx * 1.18, 1.34, -1.10),
            Vec3::new(0.24, 0.38, 2.25),
            COL_ACCENT_DARK,
            MAT_PAINT,
            ROLE_SECONDARY,
        );
    }

    // Front engine louver grille (+X) & driver hatch (-X) + rear crew door.
    push_rotated_box(
        &mut hull,
        Vec3::new(0.40, 1.16, 2.14),
        Vec3::new(0.92, 0.06, 0.88),
        Quat::from_rotation_x(-0.36),
        COL_GRILLE,
        MAT_METAL,
        ROLE_FIXED,
    );
    push_hatch(&mut hull, Vec3::new(-0.62, 1.38, 1.36), 0.23, 0.04, ROLE_PRIMARY);
    push_box(
        &mut hull,
        Vec3::new(-0.62, 1.42, 1.64),
        Vec3::new(0.18, 0.06, 0.08),
        COL_GLASS,
        MAT_GLASS,
        ROLE_FIXED,
    );
    push_box(
        &mut hull,
        Vec3::new(0.0, 1.20, -2.66),
        Vec3::new(1.06, 0.72, 0.08),
        COL_ARMOR_DARK,
        MAT_PAINT,
        ROLE_SECONDARY,
    );
    push_headlights_and_tails(&mut hull, 0.98, 1.02, 2.60, 0.98, 1.04, -2.66);

    // Flat-roofed 8-rail Starstreak HVM launcher & ADAD panoramic sight turret (`turret_pivot: [0.0, 1.66, -0.40]`).
    let mut turret = MeshData::new();
    // Low rotating turret ring & central mast housing.
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.0, 0.0, 0.0),
        Vec3::new(0.0, 0.26, 0.0),
        0.58,
        0.52,
        12,
        COL_ARMOR_MID,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    // Central panoramic sight & ADAD infrared search turret dome.
    push_box(
        &mut turret,
        Vec3::new(0.0, 0.56, 0.05),
        Vec3::new(0.44, 0.54, 0.52),
        COL_ACCENT,
        MAT_PAINT,
        ROLE_SECONDARY,
    );
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.0, 0.82, 0.08),
        Vec3::new(0.0, 1.12, 0.08),
        0.18,
        0.17,
        12,
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );
    push_box(
        &mut turret,
        Vec3::new(0.0, 0.58, 0.32),
        Vec3::new(0.28, 0.20, 0.05),
        COL_OPTIC_LENS,
        MAT_GLASS,
        ROLE_FIXED,
    );
    push_box(
        &mut turret,
        Vec3::new(0.0, 0.96, 0.25),
        Vec3::new(0.22, 0.14, 0.05),
        COL_OPTIC_LENS,
        MAT_GLASS,
        ROLE_FIXED,
    );

    // Crossbar mount + two 4-rail Starstreak HVM armored launch pods (8 missiles total).
    push_box(
        &mut turret,
        Vec3::new(0.0, 0.44, -0.04),
        Vec3::new(1.76, 0.14, 0.32),
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );
    let pod_pitch = Quat::from_rotation_x(-0.24);
    for sx in [-1.0_f32, 1.0_f32] {
        let pod_center = Vec3::new(sx * 0.72, 0.56, 0.08);
        push_rotated_box(
            &mut turret,
            pod_center,
            Vec3::new(0.54, 0.48, 1.48),
            pod_pitch,
            COL_ARMOR_HI,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
        // 4 Starstreak missile launch tubes per side (2x2 grid).
        for (ox, oy) in [(-0.12, -0.11), (0.12, -0.11), (-0.12, 0.11), (0.12, 0.11)] {
            let dir = pod_pitch * Vec3::Z;
            let start = pod_center + pod_pitch * Vec3::new(ox, oy, -0.72);
            let end = pod_center + pod_pitch * Vec3::new(ox, oy, 0.80);
            push_capped_cylinder(&mut turret, start, end, 0.072, 0.072, 8, COL_ACCENT_DARK, MAT_PAINT, ROLE_SECONDARY);
            push_capped_cylinder(
                &mut turret,
                end,
                end + dir * 0.08,
                0.056,
                0.024,
                8,
                COL_GUNMETAL_LIGHT,
                MAT_METAL,
                ROLE_FIXED,
            );
        }
    }
    push_antenna(&mut turret, Vec3::new(-0.22, 0.82, -0.22), 1.25, -0.12);

    UnitMeshPair {
        hull,
        turret: Some(turret),
        turret_pivot: [0.0, 1.66, -0.40],
        muzzle_offset: [0.0, 0.68, 1.25],
    }
}

/// FV102 Striker: low-profile CVR(T) tracked ATGM carrier with rear angled
/// 5-tube Swingfire launch bin turret.
pub(crate) fn build_fv102_striker() -> UnitMeshPair {
    let mut hull = MeshData::new();

    // 5 CVR(T) roadwheels per side grounded at y = 0.0.
    for sx in [-1.0_f32, 1.0_f32] {
        push_track_assembly(
            &mut hull,
            sx * 0.92,
            0.38,
            -1.52,
            1.52,
            5,
            0.28,
            2.08,
            0.60,
            0.26,
            -2.04,
            0.54,
            0.24,
            0.065,
            false,
        );
    }

    // Low-profile CVR(T) hull.
    let tub_profile = [
        (-2.34, 0.36),
        (1.88, 0.36),
        (2.42, 0.86),
        (1.42, 1.24),
        (-2.34, 1.24),
        (-2.34, 0.84),
    ];
    push_extruded_x_profile(&mut hull, &tub_profile, -0.72, 0.72, COL_ARMOR_DARK, MAT_PAINT, ROLE_PRIMARY);

    let upper_profile = [
        (-2.36, 0.82),
        (2.42, 0.86),
        (1.42, 1.24),
        (-2.36, 1.24),
    ];
    push_extruded_x_profile(&mut hull, &upper_profile, -1.12, 1.12, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);

    for sx in [-1.0_f32, 1.0_f32] {
        push_box(
            &mut hull,
            Vec3::new(sx * 1.13, 0.88, -0.15),
            Vec3::new(0.08, 0.28, 4.15),
            COL_ARMOR_MID,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
    }

    // Front engine louver (+X), driver hatch (-X), commander cupola + periscopic sight mid-deck.
    push_rotated_box(
        &mut hull,
        Vec3::new(0.38, 1.06, 1.88),
        Vec3::new(0.84, 0.06, 0.78),
        Quat::from_rotation_x(-0.36),
        COL_GRILLE,
        MAT_METAL,
        ROLE_FIXED,
    );
    push_hatch(&mut hull, Vec3::new(-0.62, 1.24, 1.22), 0.22, 0.04, ROLE_PRIMARY);
    push_hatch(&mut hull, Vec3::new(0.0, 1.24, 0.42), 0.28, 0.14, ROLE_PRIMARY);
    push_box(
        &mut hull,
        Vec3::new(-0.32, 1.46, 0.46),
        Vec3::new(0.22, 0.18, 0.24),
        COL_ACCENT,
        MAT_PAINT,
        ROLE_SECONDARY,
    );
    push_box(
        &mut hull,
        Vec3::new(-0.32, 1.46, 0.59),
        Vec3::new(0.14, 0.12, 0.04),
        COL_OPTIC_LENS,
        MAT_GLASS,
        ROLE_FIXED,
    );
    push_commander_mg(&mut hull, Vec3::new(0.46, 1.26, 0.46), 0.72);
    push_smoke_pod(&mut hull, Vec3::new(0.92, 1.18, 1.02), 0.24, 0.35, 4, 1, ROLE_SECONDARY);
    push_smoke_pod(&mut hull, Vec3::new(-0.92, 1.18, 1.02), -0.24, 0.35, 4, 1, ROLE_SECONDARY);
    push_headlights_and_tails(&mut hull, 0.92, 0.96, 2.34, 0.94, 0.98, -2.36);

    // Rear angled 5-tube Swingfire launch bin turret (`turret_pivot: [0.0, 1.24, -1.05]`).
    let mut turret = MeshData::new();
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.0, 0.0, 0.0),
        Vec3::new(0.0, 0.24, 0.0),
        0.52,
        0.48,
        10,
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );
    for sx in [-0.62_f32, 0.62] {
        push_box(
            &mut turret,
            Vec3::new(sx, 0.32, 0.0),
            Vec3::new(0.14, 0.52, 0.46),
            COL_GUNMETAL,
            MAT_METAL,
            ROLE_FIXED,
        );
    }

    let bin_pitch = Quat::from_rotation_x(-0.46);
    let bin_center = Vec3::new(0.0, 0.62, 0.05);
    push_rotated_box(
        &mut turret,
        bin_center,
        Vec3::new(1.56, 0.44, 1.38),
        bin_pitch,
        COL_ARMOR_HI,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    // 5 Swingfire ATGM armored launch bins/doors across the rack.
    for i in 0..5 {
        let ox = (i as f32 - 2.0) * 0.29;
        let dir = bin_pitch * Vec3::Z;
        let start = bin_center + bin_pitch * Vec3::new(ox, 0.0, -0.68);
        let end = bin_center + bin_pitch * Vec3::new(ox, 0.0, 0.72);
        push_capped_cylinder(&mut turret, start, end, 0.11, 0.11, 8, COL_ACCENT_DARK, MAT_PAINT, ROLE_SECONDARY);
        push_capped_cylinder(
            &mut turret,
            end,
            end + dir * 0.06,
            0.095,
            0.095,
            8,
            COL_GUNMETAL_LIGHT,
            MAT_METAL,
            ROLE_FIXED,
        );
    }
    push_antenna(&mut turret, Vec3::new(0.68, 0.62, -0.35), 1.30, -0.15);

    UnitMeshPair {
        hull,
        turret: Some(turret),
        turret_pivot: [0.0, 1.24, -1.05],
        muzzle_offset: [0.0, 0.88, 1.18],
    }
}

/// British armored-cab 6x6 MAN SV logistics truck with canvas cargo bay (no turret).
pub(crate) fn build_man_sv() -> UnitMeshPair {
    let mut hull = MeshData::new();

    // 6 heavy off-road tires grounded cleanly at y = 0.0.
    let wheel_r = 0.60;
    let wheel_z = [2.46_f32, -1.18, -2.56];
    for &az in &wheel_z {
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
            0.085,
            0.085,
            8,
            COL_GUNMETAL,
            MAT_METAL,
            ROLE_FIXED,
        );
        push_box(
            &mut hull,
            Vec3::new(0.0, wheel_r, az),
            Vec3::new(0.28, 0.28, 0.26),
            COL_GUNMETAL,
            MAT_METAL,
            ROLE_FIXED,
        );
    }

    // Ladder chassis rails & between-axle fuel/battery lockers.
    for sx in [-1.0_f32, 1.0_f32] {
        push_box(
            &mut hull,
            Vec3::new(sx * 0.52, 1.12, 0.0),
            Vec3::new(0.16, 0.26, 7.80),
            COL_GUNMETAL,
            MAT_METAL,
            ROLE_FIXED,
        );
    }
    push_box(
        &mut hull,
        Vec3::new(0.96, 0.94, 0.48),
        Vec3::new(0.46, 0.44, 1.14),
        COL_ACCENT_DARK,
        MAT_PAINT,
        ROLE_SECONDARY,
    );
    push_box(
        &mut hull,
        Vec3::new(-0.96, 0.94, 0.48),
        Vec3::new(0.46, 0.44, 1.04),
        COL_ARMOR_DARK,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    // Spare tire + vertical exhaust stack behind cab.
    push_capped_cylinder(
        &mut hull,
        Vec3::new(0.0, 1.70, 0.94),
        Vec3::new(0.0, 1.70, 1.32),
        0.56,
        0.56,
        12,
        COL_RUBBER,
        MAT_RUBBER,
        ROLE_FIXED,
    );
    push_capped_cylinder(
        &mut hull,
        Vec3::new(-1.14, 1.24, 1.22),
        Vec3::new(-1.14, 3.06, 1.22),
        0.068,
        0.062,
        8,
        COL_EXHAUST,
        MAT_METAL,
        ROLE_FIXED,
    );

    // British MAN HX/SX armored forward-control cab (z = 1.44..3.94).
    let cab_profile = [
        (1.44, 1.24),
        (3.64, 1.24),
        (3.94, 1.38),
        (3.92, 2.02),
        (3.66, 2.78),
        (3.22, 2.98),
        (1.44, 2.98),
    ];
    push_extruded_x_profile(&mut hull, &cab_profile, -1.24, 1.24, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);

    // Heavy front bumper + grille + armored split windshield + roof hatch ring.
    push_box(
        &mut hull,
        Vec3::new(0.0, 0.96, 3.86),
        Vec3::new(2.48, 0.34, 0.28),
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );
    push_box(
        &mut hull,
        Vec3::new(0.0, 1.62, 3.94),
        Vec3::new(1.88, 0.46, 0.06),
        COL_GRILLE,
        MAT_METAL,
        ROLE_FIXED,
    );
    let ws_rot = Quat::from_rotation_x(-0.31);
    push_rotated_box(
        &mut hull,
        Vec3::new(0.0, 2.38, 3.82),
        Vec3::new(2.14, 0.56, 0.06),
        ws_rot,
        COL_GLASS,
        MAT_GLASS,
        ROLE_FIXED,
    );
    for px in [-1.08, 0.0, 1.08] {
        push_rotated_box(
            &mut hull,
            Vec3::new(px, 2.38, 3.84),
            Vec3::new(0.10, 0.58, 0.08),
            ws_rot,
            COL_ARMOR_DARK,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
    }
    for sx in [-1.0_f32, 1.0_f32] {
        push_box(
            &mut hull,
            Vec3::new(sx * 1.24, 2.34, 2.98),
            Vec3::new(0.05, 0.52, 0.88),
            COL_GLASS,
            MAT_GLASS,
            ROLE_FIXED,
        );
        // Side mirrors.
        push_box(
            &mut hull,
            Vec3::new(sx * 1.40, 2.30, 3.48),
            Vec3::new(0.12, 0.36, 0.14),
            COL_GUNMETAL,
            MAT_METAL,
            ROLE_FIXED,
        );
    }
    push_hatch(&mut hull, Vec3::new(-0.48, 2.98, 2.28), 0.34, 0.10, ROLE_PRIMARY);

    // Rear flatbed & ribbed canvas cargo bay canopy (z = -3.86..0.76).
    push_box(
        &mut hull,
        Vec3::new(0.0, 1.32, -1.55),
        Vec3::new(2.50, 0.22, 4.62),
        COL_ARMOR_DARK,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    push_box(
        &mut hull,
        Vec3::new(0.0, 1.62, -1.55),
        Vec3::new(2.46, 0.44, 4.56),
        COL_ARMOR_MID,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    // Canvas cargo tilt canopy with chamfered upper roof & hoop ribs.
    let tarp_xy = [
        (-1.21, 1.82),
        (1.21, 1.82),
        (1.16, 2.92),
        (0.76, 3.22),
        (-0.76, 3.22),
        (-1.16, 2.92),
    ];
    push_extruded_z_profile(&mut hull, &tarp_xy, -3.82, 0.72, COL_ACCENT, MAT_PAINT, ROLE_SECONDARY);
    for i in 0..6 {
        let rz = -3.65 + i as f32 * 0.84;
        push_box(
            &mut hull,
            Vec3::new(0.0, 2.54, rz),
            Vec3::new(2.46, 1.40, 0.07),
            COL_ACCENT_DARK,
            MAT_PAINT,
            ROLE_SECONDARY,
        );
    }
    push_headlights_and_tails(&mut hull, 1.04, 0.98, 3.96, 1.04, 1.24, -3.88);

    UnitMeshPair {
        hull,
        turret: None,
        turret_pivot: [0.0, 0.0, 0.0],
        muzzle_offset: [0.0, 2.1, 4.02],
    }
}

/// AgustaWestland Apache AH Mk.1 attack helicopter:
/// wide robust fuselage with cheek avionics sponsons, stub wings & Brimstone racks,
/// 30mm M230 chin gun, and turret = 4-blade main rotor + Longbow mast radar.
pub(crate) fn build_apache_heli() -> UnitMeshPair {
    let mut hull = MeshData::new();

    // Fixed tailwheel landing gear strictly grounded at y = 0.0.
    for sx in [-1.0_f32, 1.0_f32] {
        push_wheel(
            &mut hull,
            Vec3::new(sx * 1.12, 0.34, 2.02),
            0.34,
            0.22,
            12,
            false,
            COL_GUNMETAL_LIGHT,
            ROLE_FIXED,
        );
        push_capped_cylinder(
            &mut hull,
            Vec3::new(sx * 1.08, 0.34, 2.02),
            Vec3::new(sx * 0.68, 1.38, 1.62),
            0.08,
            0.095,
            8,
            COL_GUNMETAL,
            MAT_METAL,
            ROLE_FIXED,
        );
    }
    push_wheel(
        &mut hull,
        Vec3::new(0.0, 0.22, -6.78),
        0.22,
        0.16,
        10,
        false,
        COL_GUNMETAL_LIGHT,
        ROLE_FIXED,
    );
    push_capped_cylinder(
        &mut hull,
        Vec3::new(0.0, 0.22, -6.78),
        Vec3::new(0.0, 1.98, -6.68),
        0.05,
        0.065,
        6,
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );

    // Robust Apache fuselage (~14.6m overall nose to tail fin).
    let fuse_profile = [
        (-1.85, 1.32),
        (1.95, 1.24),
        (4.25, 1.26),
        (5.45, 1.52),
        (5.65, 1.78),
        (4.65, 2.06),
        (3.15, 2.38),
        (1.65, 2.84),
        (-1.45, 2.84),
        (-2.00, 2.38),
    ];
    push_extruded_x_profile(&mut hull, &fuse_profile, -0.74, 0.74, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);

    // Iconic wide Apache boxy avionics cheek sponsons running along lower sides.
    for sx in [-1.0_f32, 1.0_f32] {
        push_box(
            &mut hull,
            Vec3::new(sx * 0.94, 1.48, 1.65),
            Vec3::new(0.46, 0.56, 3.85),
            COL_ARMOR_MID,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
        push_box(
            &mut hull,
            Vec3::new(sx * 0.98, 1.54, 3.62),
            Vec3::new(0.36, 0.42, 0.48),
            COL_ACCENT_DARK,
            MAT_PAINT,
            ROLE_SECONDARY,
        );
    }

    // Dual-tier TADS/PNVS nose sensor turret + under-chin 30mm M230 Chain Gun.
    push_capped_cylinder(
        &mut hull,
        Vec3::new(0.0, 1.54, 5.45),
        Vec3::new(0.0, 1.54, 5.98),
        0.34,
        0.26,
        10,
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );
    push_box(
        &mut hull,
        Vec3::new(0.0, 1.52, 5.98),
        Vec3::new(0.36, 0.24, 0.08),
        COL_OPTIC_LENS,
        MAT_GLASS,
        ROLE_FIXED,
    );
    push_capped_cylinder(
        &mut hull,
        Vec3::new(0.0, 1.88, 5.48),
        Vec3::new(0.0, 1.88, 5.84),
        0.16,
        0.14,
        8,
        COL_GUNMETAL_LIGHT,
        MAT_METAL,
        ROLE_FIXED,
    );
    // M230 30mm chain gun under forward belly.
    push_box(
        &mut hull,
        Vec3::new(0.0, 1.04, 3.10),
        Vec3::new(0.28, 0.28, 0.58),
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );
    push_capped_cylinder(
        &mut hull,
        Vec3::new(0.0, 0.98, 3.38),
        Vec3::new(0.0, 0.98, 4.48),
        0.042,
        0.032,
        8,
        COL_GUNMETAL_LIGHT,
        MAT_METAL,
        ROLE_FIXED,
    );

    // Tandem flat-panel armored glass canopy (`MAT_GLASS`).
    let canopy_profile = [
        (1.30, 2.28),
        (4.45, 1.98),
        (3.65, 2.62),
        (2.38, 2.94),
        (1.42, 2.86),
    ];
    push_extruded_x_profile(&mut hull, &canopy_profile, -0.62, 0.62, COL_GLASS, MAT_GLASS, ROLE_FIXED);
    push_rotated_box(
        &mut hull,
        Vec3::new(0.0, 2.58, 3.00),
        Vec3::new(1.28, 0.09, 0.12),
        Quat::from_rotation_x(-0.32),
        COL_ARMOR_DARK,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    push_box(
        &mut hull,
        Vec3::new(0.0, 3.02, 2.54),
        Vec3::new(0.04, 0.26, 0.14),
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );

    // Outrigger twin Rolls-Royce Turbomeca RTM322 nacelles + Black Hole IR exhausts.
    for sx in [-1.0_f32, 1.0_f32] {
        push_capped_cylinder(
            &mut hull,
            Vec3::new(sx * 0.98, 2.48, -1.65),
            Vec3::new(sx * 0.98, 2.48, 1.38),
            0.38,
            0.34,
            10,
            COL_ARMOR_MID,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
        push_capped_cylinder(
            &mut hull,
            Vec3::new(sx * 0.98, 2.48, 1.34),
            Vec3::new(sx * 0.98, 2.48, 1.46),
            0.28,
            0.28,
            10,
            COL_RUBBER_DARK,
            MAT_RUBBER,
            ROLE_FIXED,
        );
        push_box(
            &mut hull,
            Vec3::new(sx * 1.06, 2.50, -1.82),
            Vec3::new(0.32, 0.34, 0.72),
            COL_EXHAUST,
            MAT_METAL,
            ROLE_FIXED,
        );
    }

    // Broad stub wings with 4 pylons carrying Brimstone triple-racks & CRV7 rocket pods + wingtip HIDAS pods.
    for sx in [-1.0_f32, 1.0_f32] {
        push_wing_panel(
            &mut hull,
            Vec3::new(sx * 0.70, 1.84, 1.25),
            Vec3::new(sx * 0.70, 1.84, -0.25),
            Vec3::new(sx * 2.68, 1.72, 0.88),
            Vec3::new(sx * 2.68, 1.72, -0.18),
            0.20,
            0.14,
            COL_ARMOR_MID,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
        // Wingtip HIDAS defensive aids pod.
        push_box(
            &mut hull,
            Vec3::new(sx * 2.74, 1.74, 0.35),
            Vec3::new(0.18, 0.22, 1.32),
            COL_ACCENT_DARK,
            MAT_PAINT,
            ROLE_SECONDARY,
        );
        // Inner pylon: Brimstone 3-missile rack.
        push_box(
            &mut hull,
            Vec3::new(sx * 1.42, 1.56, 0.44),
            Vec3::new(0.10, 0.26, 0.68),
            COL_GUNMETAL,
            MAT_METAL,
            ROLE_FIXED,
        );
        push_box(
            &mut hull,
            Vec3::new(sx * 1.42, 1.38, 0.44),
            Vec3::new(0.42, 0.14, 0.64),
            COL_GUNMETAL_LIGHT,
            MAT_METAL,
            ROLE_FIXED,
        );
        for ox in [-0.14_f32, 0.0, 0.14] {
            push_capped_cylinder(
                &mut hull,
                Vec3::new(sx * 1.42 + ox, 1.26, -0.35),
                Vec3::new(sx * 1.42 + ox, 1.26, 1.24),
                0.068,
                0.068,
                8,
                COL_ACCENT,
                MAT_PAINT,
                ROLE_SECONDARY,
            );
            push_capped_cylinder(
                &mut hull,
                Vec3::new(sx * 1.42 + ox, 1.26, 1.24),
                Vec3::new(sx * 1.42 + ox, 1.26, 1.36),
                0.066,
                0.015,
                8,
                COL_GUNMETAL,
                MAT_METAL,
                ROLE_FIXED,
            );
        }
        // Outer pylon: CRV7 19-tube cylindrical rocket pod.
        push_box(
            &mut hull,
            Vec3::new(sx * 2.18, 1.50, 0.36),
            Vec3::new(0.10, 0.24, 0.56),
            COL_GUNMETAL,
            MAT_METAL,
            ROLE_FIXED,
        );
        push_capped_cylinder(
            &mut hull,
            Vec3::new(sx * 2.18, 1.26, -0.52),
            Vec3::new(sx * 2.18, 1.26, 1.22),
            0.18,
            0.18,
            10,
            COL_ACCENT_DARK,
            MAT_PAINT,
            ROLE_SECONDARY,
        );
    }

    // Tapered tail boom, swept fin, low horizontal stabilator & 4-blade scissor tail rotor.
    let boom_bot = [
        (-0.38, -1.78),
        (0.38, -1.78),
        (0.20, -6.95),
        (-0.20, -6.95),
    ];
    let boom_top = [
        (-0.28, -1.78),
        (0.28, -1.78),
        (0.14, -6.95),
        (-0.14, -6.95),
    ];
    push_frustum_y_polygon(&mut hull, &boom_bot, &boom_top, 1.96, 2.52, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);

    push_wing_panel(
        &mut hull,
        Vec3::new(0.0, 2.04, -5.82),
        Vec3::new(0.0, 2.04, -7.24),
        Vec3::new(0.0, 3.82, -6.82),
        Vec3::new(0.0, 3.82, -7.76),
        0.24,
        0.12,
        COL_ARMOR_HI,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    // Low stabilator near base of fin.
    for sx in [-1.0_f32, 1.0_f32] {
        push_wing_panel(
            &mut hull,
            Vec3::new(sx * 0.16, 2.16, -6.48),
            Vec3::new(sx * 0.16, 2.16, -7.22),
            Vec3::new(sx * 1.48, 2.14, -6.68),
            Vec3::new(sx * 1.48, 2.14, -7.32),
            0.10,
            0.06,
            COL_ARMOR_MID,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
    }
    let tr_hub = Vec3::new(-0.26, 3.06, -7.14);
    push_capped_cylinder(
        &mut hull,
        Vec3::new(-0.08, 3.06, -7.14),
        Vec3::new(-0.36, 3.06, -7.14),
        0.12,
        0.10,
        8,
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );
    for i in 0..4 {
        let a = i as f32 * (PI * 0.5) + 0.25;
        push_rotated_box(
            &mut hull,
            tr_hub + Vec3::new(-0.06, a.cos() * 0.58, a.sin() * 0.58),
            Vec3::new(0.03, 1.12, 0.15),
            Quat::from_rotation_x(-a),
            COL_RUBBER_DARK,
            MAT_RUBBER,
            ROLE_FIXED,
        );
    }

    // Rotor drive mast reaching pivot [0.0, 3.18, 0.35].
    push_capped_cylinder(
        &mut hull,
        Vec3::new(0.0, 2.74, 0.35),
        Vec3::new(0.0, 3.18, 0.35),
        0.26,
        0.18,
        10,
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );

    // `turret` = 4-blade main rotor + signature Longbow AN/APG-78 mast radar radome!
    let mut turret = MeshData::new();
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.0, -0.02, 0.0),
        Vec3::new(0.0, 0.28, 0.0),
        0.32,
        0.28,
        12,
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );
    for i in 0..4 {
        let yaw = i as f32 * (PI * 0.5);
        push_rotor_blade(&mut turret, Vec3::new(0.0, 0.14, 0.0), yaw, 0.38, 7.20, 0.42, 0.06, 0.06);
    }
    // Mast pedestal + flattened cheese-wheel Longbow millimeter-wave radar dome.
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.0, 0.26, 0.0),
        Vec3::new(0.0, 0.60, 0.0),
        0.13,
        0.12,
        10,
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.0, 0.58, 0.0),
        Vec3::new(0.0, 0.78, 0.0),
        0.64,
        0.68,
        16,
        COL_ACCENT,
        MAT_PAINT,
        ROLE_SECONDARY,
    );
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.0, 0.78, 0.0),
        Vec3::new(0.0, 0.94, 0.0),
        0.68,
        0.44,
        16,
        COL_ARMOR_HI,
        MAT_PAINT,
        ROLE_PRIMARY,
    );

    UnitMeshPair {
        hull,
        turret: Some(turret),
        turret_pivot: [0.0, 3.18, 0.35],
        muzzle_offset: [0.0, 1.00, 4.48],
    }
}

/// AgustaWestland Merlin HC.4 transport helicopter: large 3-engine angular fuselage,
/// side landing gear sponsons, high tail boom, and turret = 5-blade main rotor.
pub(crate) fn build_merlin_heli() -> UnitMeshPair {
    let mut hull = MeshData::new();

    // Heavy tricycle wheeled landing gear grounded at y = 0.0.
    for sx in [-1.0_f32, 1.0_f32] {
        push_wheel(
            &mut hull,
            Vec3::new(sx * 1.66, 0.34, -0.58),
            0.34,
            0.24,
            12,
            false,
            COL_WHEEL_HUB,
            ROLE_FIXED,
        );
        push_capped_cylinder(
            &mut hull,
            Vec3::new(sx * 1.60, 0.34, -0.58),
            Vec3::new(sx * 1.48, 1.12, -0.58),
            0.09,
            0.10,
            8,
            COL_GUNMETAL,
            MAT_METAL,
            ROLE_FIXED,
        );
    }
    push_wheel(
        &mut hull,
        Vec3::new(0.0, 0.26, 4.18),
        0.26,
        0.20,
        10,
        false,
        COL_WHEEL_HUB,
        ROLE_FIXED,
    );
    push_capped_cylinder(
        &mut hull,
        Vec3::new(0.0, 0.26, 4.18),
        Vec3::new(0.0, 1.18, 4.08),
        0.075,
        0.085,
        8,
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );

    // Broad angular Merlin cabin fuselage (~19m long).
    let fuse_profile = [
        (-4.35, 1.48),
        (-3.15, 0.94),
        (3.25, 0.94),
        (5.45, 1.24),
        (5.65, 1.62),
        (4.25, 2.28),
        (2.85, 3.04),
        (-3.65, 3.04),
        (-4.45, 2.38),
    ];
    push_extruded_x_profile(&mut hull, &fuse_profile, -1.28, 1.28, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);

    // Iconic wide side fuel/gear sponsons.
    for sx in [-1.0_f32, 1.0_f32] {
        push_box(
            &mut hull,
            Vec3::new(sx * 1.54, 1.32, -0.35),
            Vec3::new(0.62, 0.68, 4.85),
            COL_ARMOR_MID,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
        // Cabin windows.
        for wz in [-1.45_f32, -0.25, 0.95, 2.05] {
            push_box(
                &mut hull,
                Vec3::new(sx * 1.29, 2.24, wz),
                Vec3::new(0.04, 0.42, 0.56),
                COL_GLASS,
                MAT_GLASS,
                ROLE_FIXED,
            );
        }
    }

    // Stepped cockpit windshield + nose radar blister.
    let ws_profile = [
        (2.90, 2.22),
        (4.55, 1.98),
        (3.85, 2.86),
        (2.90, 2.98),
    ];
    push_extruded_x_profile(&mut hull, &ws_profile, -1.04, 1.04, COL_GLASS, MAT_GLASS, ROLE_FIXED);
    push_box(
        &mut hull,
        Vec3::new(0.0, 1.52, 5.66),
        Vec3::new(0.86, 0.44, 0.48),
        COL_ACCENT_DARK,
        MAT_PAINT,
        ROLE_SECONDARY,
    );

    // Iconic 3-engine dorsal turbine housing (twin forward side intakes + central rear 3rd engine!).
    push_box(
        &mut hull,
        Vec3::new(0.0, 3.36, 0.15),
        Vec3::new(1.56, 0.76, 4.85),
        COL_ARMOR_HI,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    for sx in [-0.48_f32, 0.48] {
        push_capped_cylinder(
            &mut hull,
            Vec3::new(sx, 3.38, 2.52),
            Vec3::new(sx, 3.38, 2.66),
            0.26,
            0.24,
            10,
            COL_GRILLE,
            MAT_METAL,
            ROLE_FIXED,
        );
        push_box(
            &mut hull,
            Vec3::new(sx, 3.38, -2.28),
            Vec3::new(0.30, 0.28, 0.34),
            COL_EXHAUST,
            MAT_METAL,
            ROLE_FIXED,
        );
    }
    // 3rd central rear engine intake & exhaust.
    push_box(
        &mut hull,
        Vec3::new(0.0, 3.82, -1.15),
        Vec3::new(0.56, 0.38, 2.15),
        COL_ARMOR_MID,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    push_box(
        &mut hull,
        Vec3::new(0.0, 3.82, -2.26),
        Vec3::new(0.32, 0.28, 0.32),
        COL_EXHAUST,
        MAT_METAL,
        ROLE_FIXED,
    );

    // Rear loading ramp fairing + high angular tail boom.
    let boom_bot = [
        (-0.46, -3.55),
        (0.46, -3.55),
        (0.24, -10.35),
        (-0.24, -10.35),
    ];
    let boom_top = [
        (-0.36, -3.55),
        (0.36, -3.55),
        (0.18, -10.35),
        (-0.18, -10.35),
    ];
    push_frustum_y_polygon(&mut hull, &boom_bot, &boom_top, 2.28, 2.98, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);

    // Swept vertical tail fin + asymmetric single-side horizontal stabilizer + 4-blade tail rotor.
    push_wing_panel(
        &mut hull,
        Vec3::new(0.0, 2.42, -8.85),
        Vec3::new(0.0, 2.42, -10.65),
        Vec3::new(0.0, 5.25, -10.15),
        Vec3::new(0.0, 5.25, -11.35),
        0.26,
        0.14,
        COL_ARMOR_HI,
        MAT_PAINT,
        ROLE_SECONDARY,
    );
    push_wing_panel(
        &mut hull,
        Vec3::new(0.18, 4.72, -9.95),
        Vec3::new(0.18, 4.72, -10.85),
        Vec3::new(2.15, 4.72, -10.35),
        Vec3::new(2.15, 4.72, -11.05),
        0.12,
        0.07,
        COL_ARMOR_MID,
        MAT_PAINT,
        ROLE_PRIMARY,
    );
    let tr_hub = Vec3::new(-0.30, 4.85, -10.68);
    push_capped_cylinder(
        &mut hull,
        Vec3::new(-0.08, 4.85, -10.68),
        Vec3::new(-0.42, 4.85, -10.68),
        0.14,
        0.12,
        8,
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );
    for i in 0..4 {
        let a = i as f32 * (PI * 0.5);
        push_rotated_box(
            &mut hull,
            tr_hub + Vec3::new(-0.06, a.cos() * 0.88, a.sin() * 0.88),
            Vec3::new(0.03, 1.70, 0.16),
            Quat::from_rotation_x(-a),
            COL_RUBBER_DARK,
            MAT_RUBBER,
            ROLE_FIXED,
        );
    }

    // Rotor drive mast reaching pivot [0.0, 3.82, 0.35].
    push_capped_cylinder(
        &mut hull,
        Vec3::new(0.0, 3.35, 0.35),
        Vec3::new(0.0, 3.82, 0.35),
        0.28,
        0.22,
        10,
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );

    // `turret` = 5-blade main rotor (span > 14m in X & Z, tmax_y > 0.3).
    let mut turret = MeshData::new();
    push_capped_cylinder(
        &mut turret,
        Vec3::new(0.0, 0.0, 0.0),
        Vec3::new(0.0, 0.48, 0.0),
        0.48,
        0.38,
        12,
        COL_GUNMETAL,
        MAT_METAL,
        ROLE_FIXED,
    );
    for b in 0..5 {
        let ang = (b as f32) * (TAU / 5.0);
        push_rotor_blade(&mut turret, Vec3::new(0.0, 0.30, 0.0), ang, 0.44, 8.35, 0.46, 0.065, 0.07);
    }

    UnitMeshPair {
        hull,
        turret: Some(turret),
        turret_pivot: [0.0, 3.82, 0.35],
        muzzle_offset: [0.0, 1.35, 5.15],
    }
}

/// BAE Harrier GR.9 V/STOL strike jet: huge shoulder intakes, drooping high wings,
/// vectored-thrust nozzles, outrigger gear & Paveway pods (no turret).
pub(crate) fn build_harrier_jet() -> UnitMeshPair {
    let mut hull = MeshData::new();

    // Bicycle landing gear + wingtip outrigger wheels grounded at y = 0.0.
    push_wheel(&mut hull, Vec3::new(0.0, 0.24, 2.85), 0.24, 0.16, 10, false, COL_GUNMETAL_LIGHT, ROLE_FIXED);
    push_capped_cylinder(&mut hull, Vec3::new(0.0, 0.24, 2.85), Vec3::new(0.0, 1.38, 2.75), 0.07, 0.08, 8, COL_GUNMETAL, MAT_METAL, ROLE_FIXED);
    for oz in [-1.52_f32, -1.98] {
        push_wheel(&mut hull, Vec3::new(0.0, 0.28, oz), 0.28, 0.20, 10, false, COL_GUNMETAL_LIGHT, ROLE_FIXED);
    }
    push_capped_cylinder(&mut hull, Vec3::new(0.0, 0.28, -1.75), Vec3::new(0.0, 1.44, -1.70), 0.09, 0.10, 8, COL_GUNMETAL, MAT_METAL, ROLE_FIXED);
    for sx in [-1.0_f32, 1.0_f32] {
        push_wheel(&mut hull, Vec3::new(sx * 3.85, 0.18, -1.25), 0.18, 0.12, 8, false, COL_GUNMETAL_LIGHT, ROLE_FIXED);
        push_capped_cylinder(&mut hull, Vec3::new(sx * 3.85, 0.18, -1.25), Vec3::new(sx * 3.85, 1.62, -1.15), 0.055, 0.065, 6, COL_GUNMETAL, MAT_METAL, ROLE_FIXED);
    }

    // Compact Harrier fuselage (~14.1m long).
    let fuse_profile = [
        (-6.25, 1.56),
        (4.15, 1.32),
        (5.55, 1.52),
        (4.35, 2.26),
        (2.45, 2.52),
        (-5.45, 2.48),
        (-6.25, 2.24),
    ];
    push_extruded_x_profile(&mut hull, &fuse_profile, -0.74, 0.74, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);

    // Chisel LRMTS nose + pitot probe + raised bubble canopy.
    push_capped_cylinder(&mut hull, Vec3::new(0.0, 1.72, 4.15), Vec3::new(0.0, 1.56, 6.75), 0.62, 0.06, 12, COL_ARMOR_HI, MAT_PAINT, ROLE_PRIMARY);
    push_capped_cylinder(&mut hull, Vec3::new(0.0, 1.56, 6.70), Vec3::new(0.0, 1.56, 7.20), 0.024, 0.010, 6, COL_GUNMETAL_LIGHT, MAT_METAL, ROLE_FIXED);
    push_capped_cylinder(&mut hull, Vec3::new(0.0, 2.38, 2.45), Vec3::new(0.0, 2.18, 4.65), 0.48, 0.16, 10, COL_GLASS, MAT_GLASS, ROLE_FIXED);

    // Huge Harrier shoulder intakes + 4 Pegasus vectored-thrust exhaust nozzles.
    for sx in [-1.0_f32, 1.0_f32] {
        push_capped_cylinder(
            &mut hull,
            Vec3::new(sx * 0.96, 1.98, 0.75),
            Vec3::new(sx * 0.96, 1.98, 2.95),
            0.54,
            0.50,
            12,
            COL_ARMOR_MID,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
        push_capped_cylinder(
            &mut hull,
            Vec3::new(sx * 0.96, 1.98, 2.92),
            Vec3::new(sx * 0.96, 1.98, 3.06),
            0.44,
            0.42,
            12,
            COL_GRILLE,
            MAT_METAL,
            ROLE_FIXED,
        );
        // Forward & aft Pegasus vectoring nozzles.
        for nz in [0.25_f32, -1.35] {
            push_capped_cylinder(
                &mut hull,
                Vec3::new(sx * 0.72, 1.62, nz),
                Vec3::new(sx * 1.04, 1.46, nz - 0.34),
                0.22,
                0.18,
                8,
                COL_EXHAUST,
                MAT_METAL,
                ROLE_FIXED,
            );
        }
    }

    // High-mounted sharply drooping anhedral wings + tailplanes + Paveway IV laser-guided bombs.
    for sx in [-1.0_f32, 1.0_f32] {
        // Wing root LERX strake.
        push_wing_panel(
            &mut hull,
            Vec3::new(sx * 0.70, 2.38, 2.25),
            Vec3::new(sx * 0.70, 2.38, -0.65),
            Vec3::new(sx * 1.38, 2.30, 0.85),
            Vec3::new(sx * 1.38, 2.30, -1.15),
            0.24,
            0.18,
            COL_ARMOR_MID,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
        // Main high-mounted drooping anhedral wing (~9.2m span).
        push_wing_panel(
            &mut hull,
            Vec3::new(sx * 0.74, 2.42, 0.65),
            Vec3::new(sx * 0.74, 2.42, -2.15),
            Vec3::new(sx * 4.62, 1.54, -1.55),
            Vec3::new(sx * 4.62, 1.54, -2.55),
            0.24,
            0.10,
            COL_ARMOR_HI,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
        // Swept anhedral horizontal tailplane.
        push_wing_panel(
            &mut hull,
            Vec3::new(sx * 0.44, 1.88, -4.45),
            Vec3::new(sx * 0.44, 1.88, -6.15),
            Vec3::new(sx * 2.18, 1.52, -5.55),
            Vec3::new(sx * 2.18, 1.52, -6.38),
            0.12,
            0.06,
            COL_ARMOR_MID,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
        // Underwing pylons & Paveway IV laser-guided bombs.
        for px in [1.75_f32, 2.85] {
            push_box(&mut hull, Vec3::new(sx * px, 1.90, -0.78), Vec3::new(0.08, 0.42, 1.05), COL_GUNMETAL, MAT_METAL, ROLE_FIXED);
            push_capped_cylinder(&mut hull, Vec3::new(sx * px, 1.60, -1.85), Vec3::new(sx * px, 1.60, 0.25), 0.14, 0.14, 8, COL_ACCENT, MAT_PAINT, ROLE_SECONDARY);
            push_capped_cylinder(&mut hull, Vec3::new(sx * px, 1.60, 0.25), Vec3::new(sx * px, 1.60, 0.56), 0.14, 0.04, 8, COL_GUNMETAL_LIGHT, MAT_METAL, ROLE_FIXED);
        }
    }

    // Centerline Sniper targeting pod / gun strake + tall swept Harrier vertical fin.
    push_box(&mut hull, Vec3::new(0.0, 1.18, -0.35), Vec3::new(0.32, 0.26, 2.35), COL_GUNMETAL, MAT_METAL, ROLE_FIXED);
    push_wing_panel(
        &mut hull,
        Vec3::new(0.0, 2.32, -3.55),
        Vec3::new(0.0, 2.32, -6.15),
        Vec3::new(0.0, 4.46, -5.25),
        Vec3::new(0.0, 4.46, -6.45),
        0.20,
        0.10,
        COL_ARMOR_HI,
        MAT_PAINT,
        ROLE_SECONDARY,
    );

    UnitMeshPair {
        hull,
        turret: None,
        turret_pivot: [0.0, 0.0, 0.0],
        muzzle_offset: [0.0, 1.56, 7.15],
    }
}

/// RAF Typhoon FGR.4 delta-canard interceptor: boxy split ventral intake,
/// long forward canards, cropped delta wings, twin EJ200 nozzles & Storm Shadow/Meteor load (no turret).
pub(crate) fn build_typhoon_gbr_jet() -> UnitMeshPair {
    let mut hull = MeshData::new();

    // Tricycle landing gear grounded at y = 0.0.
    push_box(&mut hull, Vec3::new(0.0, 0.25, 3.22), Vec3::new(0.18, 0.50, 0.22), COL_GUNMETAL, MAT_METAL, ROLE_FIXED);
    for sx in [-1.32_f32, 1.32] {
        push_box(&mut hull, Vec3::new(sx, 0.32, -1.72), Vec3::new(0.22, 0.64, 0.28), COL_GUNMETAL, MAT_METAL, ROLE_FIXED);
    }

    // Sleek Typhoon fuselage & pointed radome nose + PIRATE IRST blister.
    push_box(&mut hull, Vec3::new(0.0, 1.48, -0.45), Vec3::new(1.58, 1.12, 9.95), COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);
    push_capped_cylinder(&mut hull, Vec3::new(0.0, 1.46, 4.48), Vec3::new(0.0, 1.38, 7.75), 0.70, 0.06, 12, COL_ARMOR_HI, MAT_PAINT, ROLE_PRIMARY);
    push_capped_cylinder(&mut hull, Vec3::new(0.0, 2.16, 2.65), Vec3::new(0.0, 2.04, 4.82), 0.48, 0.16, 10, COL_GLASS, MAT_GLASS, ROLE_FIXED);
    push_box(&mut hull, Vec3::new(0.26, 1.96, 4.95), Vec3::new(0.12, 0.12, 0.24), COL_OPTIC_LENS, MAT_GLASS, ROLE_FIXED);

    // Iconic boxy twin ventral chin intake + splitter lip.
    push_box(&mut hull, Vec3::new(0.0, 0.88, 2.28), Vec3::new(1.24, 0.50, 2.55), COL_GRILLE, MAT_METAL, ROLE_FIXED);
    push_box(&mut hull, Vec3::new(0.0, 1.12, 2.38), Vec3::new(1.30, 0.08, 2.62), COL_ARMOR_MID, MAT_PAINT, ROLE_PRIMARY);
    push_box(&mut hull, Vec3::new(0.0, 0.88, 2.34), Vec3::new(0.10, 0.48, 2.48), COL_ARMOR_DARK, MAT_PAINT, ROLE_PRIMARY);

    // Twin EJ200 exhaust nozzles.
    for sx in [-0.36_f32, 0.36] {
        push_capped_cylinder(&mut hull, Vec3::new(sx, 1.46, -5.35), Vec3::new(sx, 1.46, -6.22), 0.35, 0.30, 10, COL_EXHAUST, MAT_METAL, ROLE_FIXED);
    }

    // Long forward canards + huge cropped delta main wings + Storm Shadow / Meteor missiles + tip EW pods.
    for sx in [-1.0_f32, 1.0_f32] {
        push_wing_panel(
            &mut hull,
            Vec3::new(sx * 0.65, 1.62, 4.65),
            Vec3::new(sx * 0.65, 1.62, 3.45),
            Vec3::new(sx * 2.42, 1.60, 3.65),
            Vec3::new(sx * 2.42, 1.60, 3.05),
            0.10,
            0.06,
            COL_ARMOR_HI,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
        push_wing_panel(
            &mut hull,
            Vec3::new(sx * 0.74, 1.42, 1.18),
            Vec3::new(sx * 0.74, 1.42, -3.55),
            Vec3::new(sx * 5.78, 1.36, -2.58),
            Vec3::new(sx * 5.78, 1.36, -3.76),
            0.18,
            0.09,
            COL_ARMOR,
            MAT_PAINT,
            ROLE_PRIMARY,
        );
        // Wingtip Praetorian DASS ECM pods.
        push_box(&mut hull, Vec3::new(sx * 5.82, 1.36, -3.15), Vec3::new(0.16, 0.16, 2.45), COL_ACCENT_DARK, MAT_PAINT, ROLE_SECONDARY);
        // Underwing Storm Shadow cruise missile & Meteor BVRAAMs.
        push_box(&mut hull, Vec3::new(sx * 2.45, 1.10, -0.85), Vec3::new(0.32, 0.30, 3.45), COL_ACCENT, MAT_PAINT, ROLE_SECONDARY);
        push_capped_cylinder(&mut hull, Vec3::new(sx * 3.85, 1.16, -2.65), Vec3::new(sx * 3.85, 1.16, 0.45), 0.10, 0.05, 8, COL_ARMOR_HI, MAT_PAINT, ROLE_FIXED);
    }

    // Centerline supersonic fuel drop tank + tall single swept fin.
    push_capped_cylinder(&mut hull, Vec3::new(0.0, 0.86, -2.45), Vec3::new(0.0, 0.86, 0.65), 0.24, 0.22, 10, COL_ACCENT_DARK, MAT_PAINT, ROLE_SECONDARY);
    push_wing_panel(
        &mut hull,
        Vec3::new(0.0, 2.02, -2.68),
        Vec3::new(0.0, 2.02, -5.28),
        Vec3::new(0.0, 4.94, -4.80),
        Vec3::new(0.0, 4.94, -5.62),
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
        muzzle_offset: [0.0, 1.46, 7.82],
    }
}

/// Titan AVLB: heavy Challenger 2 chassis armored bridge layer carrying folded steel bridge (no turret).
pub(crate) fn build_titan_avlb() -> UnitMeshPair {
    let mut hull = MeshData::new();

    // Challenger 2 6-roadwheel chassis grounded at y = 0.0.
    for sx in [-1.0_f32, 1.0_f32] {
        push_track_assembly(
            &mut hull,
            sx * 1.44,
            0.64,
            -2.42,
            2.38,
            6,
            0.37,
            -3.12,
            0.70,
            0.34,
            3.18,
            0.76,
            0.32,
            0.08,
            true,
        );
    }

    push_box(&mut hull, Vec3::new(0.0, 0.86, 0.0), Vec3::new(2.26, 0.82, 6.75), COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);
    push_rotated_box(&mut hull, Vec3::new(0.0, 0.96, 3.25), Vec3::new(2.24, 0.44, 1.28), Quat::from_rotation_x(0.45), COL_ARMOR_HI, MAT_PAINT, ROLE_PRIMARY);
    push_box(&mut hull, Vec3::new(0.0, 1.32, 0.10), Vec3::new(3.64, 0.18, 6.85), COL_ARMOR_DARK, MAT_PAINT, ROLE_PRIMARY);

    // Heavy Challenger Dorchester side skirts.
    for sx in [-1.0_f32, 1.0_f32] {
        push_box(&mut hull, Vec3::new(sx * 1.84, 0.92, 0.10), Vec3::new(0.14, 0.66, 6.20), COL_ARMOR_MID, MAT_PAINT, ROLE_PRIMARY);
    }

    // Front hydraulic bridge launch jib, stabilizer dozer blade & rear cradle arms.
    push_box(&mut hull, Vec3::new(0.0, 0.72, 3.84), Vec3::new(3.24, 0.56, 0.24), COL_GUNMETAL, MAT_METAL, ROLE_FIXED);
    push_box(&mut hull, Vec3::new(0.0, 1.66, 2.75), Vec3::new(2.15, 0.64, 0.92), COL_GUNMETAL, MAT_METAL, ROLE_FIXED);
    push_rotated_box(&mut hull, Vec3::new(0.0, 1.62, 3.48), Vec3::new(0.48, 0.44, 1.48), Quat::from_rotation_x(-0.34), COL_GUNMETAL_LIGHT, MAT_METAL, ROLE_FIXED);
    for sx in [-0.98_f32, 0.98] {
        push_box(&mut hull, Vec3::new(sx, 1.68, -2.25), Vec3::new(0.32, 0.78, 0.62), COL_GUNMETAL, MAT_METAL, ROLE_FIXED);
    }

    // Folded No.10 / No.12 Close Support Bridge twin girder stack riding above the hull.
    for side in [-0.98_f32, 0.98] {
        push_box(&mut hull, Vec3::new(side, 2.12, 0.10), Vec3::new(0.92, 0.44, 8.95), COL_ARMOR_MID, MAT_METAL, ROLE_SECONDARY);
        push_box(&mut hull, Vec3::new(side, 2.62, 0.10), Vec3::new(0.92, 0.44, 8.95), COL_ARMOR_HI, MAT_METAL, ROLE_SECONDARY);
        for k in -3..=3 {
            let z = (k as f32) * 1.22;
            push_box(&mut hull, Vec3::new(side + side.signum() * 0.46, 2.37, z), Vec3::new(0.09, 0.96, 0.16), COL_GUNMETAL, MAT_METAL, ROLE_FIXED);
        }
    }
    push_box(&mut hull, Vec3::new(0.0, 2.10, 0.10), Vec3::new(1.06, 0.24, 7.80), COL_GUNMETAL, MAT_METAL, ROLE_FIXED);
    push_headlights_and_tails(&mut hull, 1.48, 1.26, 3.50, 1.48, 1.26, -3.45);

    UnitMeshPair {
        hull,
        turret: None,
        turret_pivot: [0.0, 0.0, 0.0],
        muzzle_offset: [0.0, 2.3, 4.65],
    }
}

/// Shared helper to construct one grounded British Virtus-armored soldier at `offset`.
fn push_gbr_soldier(m: &mut MeshData, offset: Vec3, with_nlaw: bool, with_radio: bool) {
    let l_foot = offset + Vec3::new(0.14, 0.0, 0.09);
    let r_foot = offset + Vec3::new(-0.14, 0.0, -0.09);
    push_box(m, l_foot + Vec3::new(0.0, 0.055, 0.04), Vec3::new(0.11, 0.11, 0.27), COL_RUBBER_DARK, MAT_RUBBER, ROLE_FIXED);
    push_box(m, r_foot + Vec3::new(0.0, 0.055, 0.04), Vec3::new(0.11, 0.11, 0.27), COL_RUBBER_DARK, MAT_RUBBER, ROLE_FIXED);

    // Legs & kneepads.
    let l_knee = offset + Vec3::new(0.14, 0.48, 0.07);
    let r_knee = offset + Vec3::new(-0.14, 0.47, -0.01);
    let l_hip = offset + Vec3::new(0.12, 0.89, 0.0);
    let r_hip = offset + Vec3::new(-0.12, 0.89, 0.0);
    push_capped_cylinder(m, l_foot + Vec3::Y * 0.09, l_knee, 0.074, 0.084, 8, COL_ARMOR_MID, MAT_PAINT, ROLE_PRIMARY);
    push_capped_cylinder(m, l_knee, l_hip, 0.088, 0.100, 8, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);
    push_capped_cylinder(m, r_foot + Vec3::Y * 0.09, r_knee, 0.074, 0.084, 8, COL_ARMOR_MID, MAT_PAINT, ROLE_PRIMARY);
    push_capped_cylinder(m, r_knee, r_hip, 0.088, 0.100, 8, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);
    push_box(m, l_knee + Vec3::new(0.0, 0.0, 0.082), Vec3::new(0.095, 0.11, 0.045), COL_ACCENT_DARK, MAT_RUBBER, ROLE_SECONDARY);
    push_box(m, r_knee + Vec3::new(0.0, 0.0, 0.082), Vec3::new(0.095, 0.11, 0.045), COL_ACCENT_DARK, MAT_RUBBER, ROLE_SECONDARY);

    // Pelvis, Virtus plate carrier vest & chest pouches.
    push_box(m, offset + Vec3::new(0.0, 0.93, 0.0), Vec3::new(0.36, 0.18, 0.24), COL_ARMOR_DARK, MAT_PAINT, ROLE_PRIMARY);
    push_box(m, offset + Vec3::new(0.0, 1.23, 0.0), Vec3::new(0.42, 0.46, 0.26), COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);
    push_box(m, offset + Vec3::new(0.0, 1.23, 0.02), Vec3::new(0.39, 0.40, 0.30), COL_ACCENT, MAT_PAINT, ROLE_SECONDARY);
    for px in [-0.11, 0.0, 0.11] {
        push_box(m, offset + Vec3::new(px, 1.14, 0.18), Vec3::new(0.085, 0.14, 0.065), COL_ACCENT_DARK, MAT_PAINT, ROLE_SECONDARY);
    }

    // Bergen / Virtus daypack (+ optional Bowman radio antenna).
    push_box(m, offset + Vec3::new(0.0, 1.23, -0.22), Vec3::new(0.32, 0.38, 0.18), COL_ACCENT_DARK, MAT_PAINT, ROLE_SECONDARY);
    if with_radio {
        push_antenna(m, offset + Vec3::new(0.13, 1.40, -0.23), 0.44, -0.05);
    }

    // Neck, head (skin) & British Virtus / Mk.7 helmet.
    push_capped_cylinder(m, offset + Vec3::new(0.0, 1.45, 0.0), offset + Vec3::new(0.0, 1.55, 0.01), 0.062, 0.058, 8, COL_SKIN, MAT_PAINT, ROLE_FIXED);
    push_capped_cylinder(m, offset + Vec3::new(0.0, 1.54, 0.02), offset + Vec3::new(0.0, 1.70, 0.02), 0.098, 0.092, 10, COL_SKIN, MAT_PAINT, ROLE_FIXED);
    push_capped_cylinder(m, offset + Vec3::new(0.0, 1.62, 0.0), offset + Vec3::new(0.0, 1.74, 0.0), 0.146, 0.138, 12, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);
    push_capped_cylinder(m, offset + Vec3::new(0.0, 1.74, 0.0), offset + Vec3::new(0.0, 1.81, 0.0), 0.138, 0.074, 10, COL_ARMOR_HI, MAT_PAINT, ROLE_PRIMARY);
    push_box(m, offset + Vec3::new(0.0, 1.71, 0.144), Vec3::new(0.070, 0.062, 0.036), COL_GUNMETAL, MAT_METAL, ROLE_FIXED);

    if with_nlaw {
        // Soldier holding shoulder-fired NLAW ATGM launcher aimed along +Z.
        let l_shoulder = offset + Vec3::new(0.24, 1.38, 0.0);
        let r_shoulder = offset + Vec3::new(-0.24, 1.38, 0.0);
        let l_hand = offset + Vec3::new(-0.08, 1.40, 0.34);
        let r_hand = offset + Vec3::new(-0.18, 1.36, 0.18);
        push_capped_cylinder(m, l_shoulder, offset + Vec3::new(0.16, 1.24, 0.22), 0.066, 0.056, 8, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);
        push_capped_cylinder(m, offset + Vec3::new(0.16, 1.24, 0.22), l_hand, 0.054, 0.044, 8, COL_ARMOR_MID, MAT_PAINT, ROLE_PRIMARY);
        push_capped_cylinder(m, r_shoulder, offset + Vec3::new(-0.26, 1.22, 0.08), 0.066, 0.056, 8, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);
        push_capped_cylinder(m, offset + Vec3::new(-0.26, 1.22, 0.08), r_hand, 0.054, 0.044, 8, COL_ARMOR_MID, MAT_PAINT, ROLE_PRIMARY);

        // NLAW launch tube + front rubber endcap + Trijicon ACOG/CLU optic block.
        let nx = offset.x - 0.16;
        let ny = offset.y + 1.54;
        let nz = offset.z;
        push_capped_cylinder(m, Vec3::new(nx, ny, nz - 0.48), Vec3::new(nx, ny, nz + 0.56), 0.082, 0.082, 10, COL_ACCENT_DARK, MAT_PAINT, ROLE_SECONDARY);
        push_capped_cylinder(m, Vec3::new(nx, ny, nz + 0.54), Vec3::new(nx, ny, nz + 0.64), 0.098, 0.094, 10, COL_RUBBER_DARK, MAT_RUBBER, ROLE_FIXED);
        push_capped_cylinder(m, Vec3::new(nx, ny, nz - 0.56), Vec3::new(nx, ny, nz - 0.46), 0.095, 0.088, 10, COL_RUBBER_DARK, MAT_RUBBER, ROLE_FIXED);
        push_box(m, Vec3::new(nx + 0.06, ny + 0.04, nz + 0.18), Vec3::new(0.08, 0.12, 0.22), COL_GUNMETAL, MAT_METAL, ROLE_FIXED);
    } else {
        // Rifleman aiming SA80A2 (L85A2) bullpup assault rifle along +Z.
        let l_shoulder = offset + Vec3::new(0.24, 1.38, 0.0);
        let r_shoulder = offset + Vec3::new(-0.24, 1.38, 0.0);
        let l_hand = offset + Vec3::new(-0.04, 1.27, 0.42);
        let r_hand = offset + Vec3::new(-0.10, 1.23, 0.22);
        push_capped_cylinder(m, l_shoulder, offset + Vec3::new(0.18, 1.20, 0.23), 0.066, 0.056, 8, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);
        push_capped_cylinder(m, offset + Vec3::new(0.18, 1.20, 0.23), l_hand, 0.054, 0.044, 8, COL_ARMOR_MID, MAT_PAINT, ROLE_PRIMARY);
        push_capped_cylinder(m, r_shoulder, offset + Vec3::new(-0.24, 1.17, 0.10), 0.066, 0.056, 8, COL_ARMOR, MAT_PAINT, ROLE_PRIMARY);
        push_capped_cylinder(m, offset + Vec3::new(-0.24, 1.17, 0.10), r_hand, 0.054, 0.044, 8, COL_ARMOR_MID, MAT_PAINT, ROLE_PRIMARY);
        push_box(m, l_hand, Vec3::new(0.07, 0.07, 0.08), COL_RUBBER, MAT_RUBBER, ROLE_FIXED);
        push_box(m, r_hand, Vec3::new(0.07, 0.07, 0.08), COL_RUBBER, MAT_RUBBER, ROLE_FIXED);

        // Bullpup SA80A2 (magazine behind pistol grip, green polymer foregrip, SUSAT/ELCAN optic).
        let gx = offset.x - 0.08;
        let gy = offset.y + 1.29;
        let gz = offset.z;
        push_box(m, Vec3::new(gx, gy, gz + 0.26), Vec3::new(0.052, 0.095, 0.50), COL_GUNMETAL, MAT_METAL, ROLE_FIXED);
        push_box(m, Vec3::new(gx, gy, gz + 0.44), Vec3::new(0.056, 0.085, 0.20), COL_ACCENT_DARK, MAT_PAINT, ROLE_SECONDARY);
        push_box(m, Vec3::new(gx, gy + 0.075, gz + 0.24), Vec3::new(0.044, 0.056, 0.16), COL_GUNMETAL_LIGHT, MAT_METAL, ROLE_FIXED);
        push_rotated_box(
            m,
            Vec3::new(gx, gy - 0.095, gz + 0.12),
            Vec3::new(0.032, 0.15, 0.065),
            Quat::from_rotation_x(-0.14),
            COL_RUBBER_DARK,
            MAT_RUBBER,
            ROLE_FIXED,
        );
        push_capped_cylinder(m, Vec3::new(gx, gy + 0.01, gz + 0.50), Vec3::new(gx, gy + 0.01, gz + 0.72), 0.015, 0.013, 6, COL_GUNMETAL_LIGHT, MAT_METAL, ROLE_FIXED);
    }
}

/// British 3-soldier infantry fireteam grounded at y = 0.0 with SA80A2 rifles & NLAW launcher.
pub(crate) fn build_infantry_gbr() -> UnitMeshPair {
    let mut hull = MeshData::new();

    // 3-soldier British fireteam wedge: point SA80A2 rifleman, Bowman radio rifleman, NLAW AT specialist.
    push_gbr_soldier(&mut hull, Vec3::new(0.0, 0.0, 0.28), false, false);
    push_gbr_soldier(&mut hull, Vec3::new(-0.66, 0.0, -0.22), false, true);
    push_gbr_soldier(&mut hull, Vec3::new(0.66, 0.0, -0.18), true, false);

    UnitMeshPair {
        hull,
        turret: None,
        turret_pivot: [0.0, 0.0, 0.0],
        muzzle_offset: [-0.08, 1.30, 1.00],
    }
}
