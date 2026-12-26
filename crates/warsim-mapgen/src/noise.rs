/// Fast deterministic pure-Rust 2D noise helpers (value noise, fBm, ridged, Voronoi parcels).
#[inline]
pub fn hash2i(ix: i32, iz: i32, seed: u64) -> u64 {
    let mut h = (ix as i64 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (iz as i64 as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9)
        ^ seed.wrapping_mul(0x94D0_49BB_1331_11EB);
    h = (h ^ (h >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h = (h ^ (h >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    h ^ (h >> 31)
}

#[inline]
pub fn hash2f(ix: i32, iz: i32, seed: u64) -> f32 {
    ((hash2i(ix, iz, seed) >> 40) as f32) * (1.0 / (1u64 << 24) as f32)
}

#[inline]
fn fade(t: f32) -> f32 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

#[inline]
fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Smooth 2D value noise returning `[0.0, 1.0]`.
#[inline]
pub fn value_noise2(x: f32, z: f32, seed: u64) -> f32 {
    let ix = x.floor() as i32;
    let iz = z.floor() as i32;
    let fx = fade(x - ix as f32);
    let fz = fade(z - iz as f32);

    let v00 = hash2f(ix, iz, seed);
    let v10 = hash2f(ix + 1, iz, seed);
    let v01 = hash2f(ix, iz + 1, seed);
    let v11 = hash2f(ix + 1, iz + 1, seed);

    lerp(lerp(v00, v10, fx), lerp(v01, v11, fx), fz)
}

/// Multi-octave fractional Brownian motion returning `[0.0, 1.0]`.
pub fn fbm2(x: f32, z: f32, seed: u64, octaves: u32) -> f32 {
    let mut sum = 0.0;
    let mut amp = 0.5;
    let mut freq = 1.0;
    let mut norm = 0.0;
    for i in 0..octaves {
        // Rotate slightly per octave to avoid axis-aligned artifacts.
        let rx = x * freq * 0.8 - z * freq * 0.6;
        let rz = x * freq * 0.6 + z * freq * 0.8;
        sum += amp * value_noise2(rx, rz, seed.wrapping_add(i as u64 * 7919));
        norm += amp;
        amp *= 0.5;
        freq *= 2.03;
    }
    if norm > 0.0 { sum / norm } else { 0.0 }
}

/// Ridged multifractal noise returning roughly `[0.0, 1.0]` for natural European ridge crests.
pub fn ridged2(x: f32, z: f32, seed: u64, octaves: u32) -> f32 {
    let mut sum = 0.0;
    let mut amp = 0.5;
    let mut freq = 1.0;
    let mut norm = 0.0;
    for i in 0..octaves {
        let n = value_noise2(x * freq, z * freq, seed.wrapping_add(i as u64 * 4999));
        let ridge = 1.0 - (n * 2.0 - 1.0).abs();
        sum += amp * ridge * ridge;
        norm += amp;
        amp *= 0.5;
        freq *= 2.05;
    }
    if norm > 0.0 { sum / norm } else { 0.0 }
}

/// Result of a rotated/warped agricultural field parcel query.
#[derive(Clone, Copy, Debug)]
pub struct ParcelSample {
    pub cell_id: u16,
    /// Distance to nearest parcel boundary in normalized cell units (`0.0` at border).
    pub edge_dist: f32,
}

/// Generates realistic Central European patchwork farmland parcels:
/// oriented rectangular strips slightly perturbed by low-frequency domain warp.
pub fn sample_farmland_parcel(x: f32, z: f32, seed: u64) -> ParcelSample {
    // Macro region rotation so neighboring villages have different field orientations.
    let macro_x = x * 0.0006;
    let macro_z = z * 0.0006;
    let region_n = value_noise2(macro_x, macro_z, seed ^ 0xA1B2_C3D4);
    let angle = if region_n < 0.33 {
        0.22f32
    } else if region_n < 0.66 {
        -0.38f32
    } else {
        0.65f32
    };

    // Very gentle organic warp so fields feel surveyed yet lived-in.
    let wx = x + (value_noise2(x * 0.0018, z * 0.0018, seed ^ 0x1111) - 0.5) * 42.0;
    let wz = z + (value_noise2(x * 0.0018, z * 0.0018, seed ^ 0x2222) - 0.5) * 42.0;

    let ca = angle.cos();
    let sa = angle.sin();
    let rx = wx * ca - wz * sa;
    let rz = wx * sa + wz * ca;

    // Rectangular European farm strips (~220 m × 135 m).
    let cell_w = 220.0f32;
    let cell_h = 135.0f32;

    let row_i = (rz / cell_h).floor() as i32;
    let row_shift = hash2f(row_i, 17, seed ^ 0x5555) * cell_w;
    let gx = (rx + row_shift) / cell_w;
    let gz = rz / cell_h;

    let ix = gx.floor() as i32;
    let iz = gz.floor() as i32;
    let fx = gx - ix as f32;
    let fz = gz - iz as f32;

    // Compute edge distance in approximate meters (normalized to ~0..1 with 110m ref).
    let dx_m = fx.min(1.0 - fx) * cell_w;
    let dz_m = fz.min(1.0 - fz) * cell_h;
    let edge_m = dx_m.min(dz_m);

    // Combine with a secondary macro merge hash so occasional parcels merge into bigger fields.
    let raw_id = hash2i(ix, iz, seed ^ 0x7777);
    let cell_id = ((raw_id % 65530) as u16).max(1);

    ParcelSample {
        cell_id,
        edge_dist: edge_m,
    }
}

#[inline]
pub fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0).max(1e-5)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
