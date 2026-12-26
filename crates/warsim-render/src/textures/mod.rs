pub mod building_tex;
pub mod foliage_tex;
pub mod road_tex;
pub mod terrain_tex;

/// Seamless procedural PBR texture pair (albedo + tangent-space normal map).
#[derive(Clone, Debug)]
pub struct PbrTexture {
    pub width: u32,
    pub height: u32,
    /// RGBA8 albedo bytes (sRGB-like visual color; alpha holds roughness or road edge mask).
    pub albedo: Vec<u8>,
    /// Tangent-space RGBA8 normal bytes (`[nx*127.5+127.5, ny*127.5+127.5, nz*127.5+127.5, 255]`).
    pub normal: Vec<u8>,
}

/// Deterministic integer hash returning `[0.0, 1.0)`, periodically wrapped modulo `period`.
#[inline]
pub fn tile_hash(x: i32, y: i32, period: i32, seed: u64) -> f32 {
    let p = period.max(1);
    let wx = x.rem_euclid(p);
    let wy = y.rem_euclid(p);
    let mut h = (wx as i64 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (wy as i64 as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9)
        ^ seed.wrapping_mul(0x94D0_49BB_1331_11EB);
    h = (h ^ (h >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h = (h ^ (h >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    h ^= h >> 31;
    ((h >> 40) as f32) * (1.0 / (1u64 << 24) as f32)
}

#[inline]
fn fade(t: f32) -> f32 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

#[inline]
fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Seamless tileable 2D value noise on UV domain `[0, 1)` returning `[0.0, 1.0]`.
#[inline]
pub fn tile_value_noise(u: f32, v: f32, period: i32, seed: u64) -> f32 {
    let p = period.max(1);
    let pf = p as f32;
    let x = u.rem_euclid(1.0) * pf;
    let y = v.rem_euclid(1.0) * pf;
    let ix = x.floor() as i32;
    let iy = y.floor() as i32;
    let fx = fade(x - ix as f32);
    let fy = fade(y - iy as f32);

    let v00 = tile_hash(ix, iy, p, seed);
    let v10 = tile_hash(ix + 1, iy, p, seed);
    let v01 = tile_hash(ix, iy + 1, p, seed);
    let v11 = tile_hash(ix + 1, iy + 1, p, seed);
    lerp(lerp(v00, v10, fx), lerp(v01, v11, fx), fy)
}

/// Seamless tileable multi-octave fBm on UV domain `[0, 1)` returning `[0.0, 1.0]`.
pub fn tile_fbm(u: f32, v: f32, base_period: i32, octaves: u32, seed: u64) -> f32 {
    let mut sum = 0.0f32;
    let mut amp = 0.5f32;
    let mut norm = 0.0f32;
    let mut period = base_period.max(1);
    for i in 0..octaves {
        sum += amp * tile_value_noise(u, v, period, seed.wrapping_add(i as u64 * 7919));
        norm += amp;
        amp *= 0.5;
        period = (period * 2).min(512);
    }
    if norm > 0.0 { sum / norm } else { 0.0 }
}

/// Seamless tileable 2D Voronoi noise on UV domain `[0, 1)`.
/// Returns `(dist1, edge_dist, cell_hash)` where `edge_dist = dist2 - dist1`.
pub fn tile_voronoi(u: f32, v: f32, cells: i32, seed: u64) -> (f32, f32, f32) {
    let c = cells.max(1);
    let cf = c as f32;
    let x = u.rem_euclid(1.0) * cf;
    let y = v.rem_euclid(1.0) * cf;
    let ix = x.floor() as i32;
    let iy = y.floor() as i32;
    let fx = x - ix as f32;
    let fy = y - iy as f32;

    let mut d1 = f32::INFINITY;
    let mut d2 = f32::INFINITY;
    let mut best_hash = 0.0f32;

    for dy in -1..=1 {
        for dx in -1..=1 {
            let cx = ix + dx;
            let cy = iy + dy;
            let jx = tile_hash(cx, cy, c, seed ^ 0x1357_2468);
            let jy = tile_hash(cx, cy, c, seed ^ 0x8642_7531);
            let px = dx as f32 + jx * 0.84 + 0.08 - fx;
            let py = dy as f32 + jy * 0.84 + 0.08 - fy;
            let d = (px * px + py * py).sqrt();
            if d < d1 {
                d2 = d1;
                d1 = d;
                best_hash = tile_hash(cx, cy, c, seed ^ 0xCAFE_BABE);
            } else if d < d2 {
                d2 = d;
            }
        }
    }

    (d1, (d2 - d1).max(0.0), best_hash)
}

/// Converts a seamless scalar heightfield (`w × h`) into a tangent-space RGBA8 normal map
/// using a periodically wrapped Sobel filter.
pub fn height_to_normal_rgba(heights: &[f32], w: u32, h: u32, strength: f32) -> Vec<u8> {
    let wi = w as i32;
    let hi = h as i32;
    let sample = |x: i32, y: i32| -> f32 {
        let sx = x.rem_euclid(wi) as usize;
        let sy = y.rem_euclid(hi) as usize;
        heights[sy * (w as usize) + sx]
    };

    let mut out = vec![0u8; (w * h * 4) as usize];
    for y in 0..hi {
        for x in 0..wi {
            let tl = sample(x - 1, y - 1);
            let t = sample(x, y - 1);
            let tr = sample(x + 1, y - 1);
            let l = sample(x - 1, y);
            let r = sample(x + 1, y);
            let bl = sample(x - 1, y + 1);
            let b = sample(x, y + 1);
            let br = sample(x + 1, y + 1);

            let dx = (tr + 2.0 * r + br) - (tl + 2.0 * l + bl);
            let dy = (bl + 2.0 * b + br) - (tl + 2.0 * t + tr);
            let mut nx = -dx * strength;
            let mut ny = -dy * strength;
            let mut nz = 1.0f32;
            let inv_len = 1.0 / (nx * nx + ny * ny + nz * nz).sqrt().max(1e-6);
            nx *= inv_len;
            ny *= inv_len;
            nz *= inv_len;

            let idx = ((y as u32 * w + x as u32) * 4) as usize;
            out[idx] = ((nx * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
            out[idx + 1] = ((ny * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
            out[idx + 2] = ((nz * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
            out[idx + 3] = 255;
        }
    }
    out
}

/// Converts a seamless scalar heightfield (`w × h`) into a tangent-space RGBA8 normal map
/// using a periodically wrapped Sobel filter, storing the normalized scalar height `0..255`
/// in the alpha channel for height-based terrain texture blending.
pub fn height_to_normal_with_height_rgba(
    heights: &[f32],
    w: u32,
    h: u32,
    strength: f32,
) -> Vec<u8> {
    let wi = w as i32;
    let hi = h as i32;
    let sample = |x: i32, y: i32| -> f32 {
        let sx = x.rem_euclid(wi) as usize;
        let sy = y.rem_euclid(hi) as usize;
        heights[sy * (w as usize) + sx]
    };

    let mut out = vec![0u8; (w * h * 4) as usize];
    for y in 0..hi {
        for x in 0..wi {
            let tl = sample(x - 1, y - 1);
            let t = sample(x, y - 1);
            let tr = sample(x + 1, y - 1);
            let l = sample(x - 1, y);
            let r = sample(x + 1, y);
            let bl = sample(x - 1, y + 1);
            let b = sample(x, y + 1);
            let br = sample(x + 1, y + 1);

            let dx = (tr + 2.0 * r + br) - (tl + 2.0 * l + bl);
            let dy = (bl + 2.0 * b + br) - (tl + 2.0 * t + tr);
            let mut nx = -dx * strength;
            let mut ny = -dy * strength;
            let mut nz = 1.0f32;
            let inv_len = 1.0 / (nx * nx + ny * ny + nz * nz).sqrt().max(1e-6);
            nx *= inv_len;
            ny *= inv_len;
            nz *= inv_len;

            let idx = (y as u32 * w + x as u32) as usize;
            let out_i = idx * 4;
            out[out_i] = ((nx * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
            out[out_i + 1] = ((ny * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
            out[out_i + 2] = ((nz * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
            out[out_i + 3] = clamp_u8(heights[idx]);
        }
    }
    out
}

/// Generates a full mipmap chain down to `1×1` for an RGBA8 image.
/// When `is_normal` is true, vectors are renormalized after box averaging.
pub fn generate_mipmaps_rgba(base: &[u8], w: u32, h: u32, is_normal: bool) -> Vec<(u32, u32, Vec<u8>)> {
    let mut levels = Vec::new();
    levels.push((w, h, base.to_vec()));

    let mut cw = w;
    let mut ch = h;
    while cw > 1 || ch > 1 {
        let nw = (cw / 2).max(1);
        let nh = (ch / 2).max(1);
        let prev = &levels.last().unwrap().2;
        let mut next = vec![0u8; (nw * nh * 4) as usize];

        for y in 0..nh {
            for x in 0..nw {
                let mut acc = [0.0f32; 4];
                for dy in 0..2 {
                    for dx in 0..2 {
                        let sx = (x * 2 + dx).min(cw - 1) as usize;
                        let sy = (y * 2 + dy).min(ch - 1) as usize;
                        let si = (sy * cw as usize + sx) * 4;
                        if is_normal {
                            acc[0] += prev[si] as f32 / 127.5 - 1.0;
                            acc[1] += prev[si + 1] as f32 / 127.5 - 1.0;
                            acc[2] += prev[si + 2] as f32 / 127.5 - 1.0;
                            acc[3] += prev[si + 3] as f32;
                        } else {
                            acc[0] += prev[si] as f32;
                            acc[1] += prev[si + 1] as f32;
                            acc[2] += prev[si + 2] as f32;
                            acc[3] += prev[si + 3] as f32;
                        }
                    }
                }
                let di = (y * nw + x) as usize * 4;
                if is_normal {
                    let len = (acc[0] * acc[0] + acc[1] * acc[1] + acc[2] * acc[2])
                        .sqrt()
                        .max(1e-6);
                    next[di] = (((acc[0] / len) * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
                    next[di + 1] =
                        (((acc[1] / len) * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
                    next[di + 2] =
                        (((acc[2] / len) * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
                    next[di + 3] = (acc[3] * 0.25).round().clamp(0.0, 255.0) as u8;
                } else {
                    next[di] = (acc[0] * 0.25).round().clamp(0.0, 255.0) as u8;
                    next[di + 1] = (acc[1] * 0.25).round().clamp(0.0, 255.0) as u8;
                    next[di + 2] = (acc[2] * 0.25).round().clamp(0.0, 255.0) as u8;
                    next[di + 3] = (acc[3] * 0.25).round().clamp(0.0, 255.0) as u8;
                }
            }
        }
        levels.push((nw, nh, next));
        cw = nw;
        ch = nh;
    }

    levels
}

/// Uploads a stack of equal-sized RGBA8 images into a mipmapped `D2` Texture Array (`Rgba8Unorm`).
pub fn upload_texture_array(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    label: &str,
    layers: &[&[u8]],
    w: u32,
    h: u32,
    is_normal: bool,
) -> wgpu::Texture {
    let layer_count = layers.len().max(1) as u32;
    let mip_count = (w.max(h) as f32).log2().floor() as u32 + 1;

    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: layer_count,
        },
        mip_level_count: mip_count,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });

    for (li, layer_bytes) in layers.iter().enumerate() {
        let mips = generate_mipmaps_rgba(layer_bytes, w, h, is_normal);
        for (mip_idx, (mw, mh, bytes)) in mips.iter().enumerate() {
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &tex,
                    mip_level: mip_idx as u32,
                    origin: wgpu::Origin3d {
                        x: 0,
                        y: 0,
                        z: li as u32,
                    },
                    aspect: wgpu::TextureAspect::All,
                },
                bytes,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(mw * 4),
                    rows_per_image: Some(*mh),
                },
                wgpu::Extent3d {
                    width: *mw,
                    height: *mh,
                    depth_or_array_layers: 1,
                },
            );
        }
    }

    tex
}

#[inline]
pub fn clamp_u8(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// Applies non-destructive biome color grading to generated seamless PBR texture arrays.
pub fn apply_biome_to_textures(
    biome: warsim_core::Biome,
    terrain: &mut [PbrTexture],
    foliage: &mut [PbrTexture],
    building: &mut [PbrTexture],
) {
    use warsim_core::Biome;
    match biome {
        Biome::CentralEuropeSummer => {}
        Biome::EasternSteppeAutumn => {
            for (li, tex) in terrain.iter_mut().enumerate() {
                if li == 5 || li == 6 {
                    continue; // Keep pavement & river bed neutral
                }
                for px in tex.albedo.chunks_exact_mut(4) {
                    let r = px[0] as f32 / 255.0;
                    let g = px[1] as f32 / 255.0;
                    let b = px[2] as f32 / 255.0;
                    let nr = (r * 1.18 + g * 0.14).min(1.0);
                    let ng = (g * 0.90 + r * 0.06).min(1.0);
                    let nb = b * 0.62;
                    px[0] = clamp_u8(nr);
                    px[1] = clamp_u8(ng);
                    px[2] = clamp_u8(nb);
                }
            }
            // Shift deciduous leaf cards (0..3, 7) warm amber/gold; keep pines evergreen (4).
            for (li, tex) in foliage.iter_mut().enumerate() {
                if li == 4 || li == 5 || li == 6 {
                    continue;
                }
                for px in tex.albedo.chunks_exact_mut(4) {
                    if px[3] < 20 {
                        continue;
                    }
                    let r = px[0] as f32 / 255.0;
                    let g = px[1] as f32 / 255.0;
                    let b = px[2] as f32 / 255.0;
                    let nr = (r * 1.38 + g * 0.34).min(1.0);
                    let ng = (g * 0.94 + r * 0.14).min(1.0);
                    let nb = b * 0.50;
                    px[0] = clamp_u8(nr);
                    px[1] = clamp_u8(ng);
                    px[2] = clamp_u8(nb);
                }
            }
        }
        Biome::AlpineWinter => {
            for (li, tex) in terrain.iter_mut().enumerate() {
                let snow_mix = match li {
                    0 => 0.78, // GrassMeadow -> snowy meadow
                    1 => 0.74, // CropField -> winter field
                    2 => 0.42, // PlowedSoil -> frosty dark loam
                    3 => 0.58, // ForestFloor -> snow-dusted needles
                    4 => 0.36, // RockSlope -> alpine granite + snow
                    5 => 0.32, // UrbanPavement -> dusted cobblestone
                    _ => 0.18, // RiverBed -> cold icy bank
                };
                for px in tex.albedo.chunks_exact_mut(4) {
                    let r = px[0] as f32 / 255.0;
                    let g = px[1] as f32 / 255.0;
                    let b = px[2] as f32 / 255.0;
                    let lum = r * 0.30 + g * 0.59 + b * 0.11;
                    let snow_r = (0.78 + lum * 0.22).min(0.95);
                    let snow_g = (0.83 + lum * 0.18).min(0.97);
                    let snow_b = (0.90 + lum * 0.12).min(0.99);
                    px[0] = clamp_u8(lerp(r, snow_r, snow_mix));
                    px[1] = clamp_u8(lerp(g, snow_g, snow_mix));
                    px[2] = clamp_u8(lerp(b, snow_b, snow_mix));
                }
            }
            for (li, tex) in foliage.iter_mut().enumerate() {
                let frost = match li {
                    3 => 0.26, // Pine: dark evergreen with light snow tips
                    4 | 5 => 0.22, // Bark: lightly frosted
                    _ => 0.52, // Deciduous leaves / grass: frosty winter foliage
                };
                for px in tex.albedo.chunks_exact_mut(4) {
                    if px[3] < 20 {
                        continue;
                    }
                    let r = px[0] as f32 / 255.0;
                    let g = px[1] as f32 / 255.0;
                    let b = px[2] as f32 / 255.0;
                    let f_amt = frost * (0.6 + 0.6 * (g + r * 0.5).min(1.0));
                    px[0] = clamp_u8(lerp(r, 0.84, f_amt.min(0.68)));
                    px[1] = clamp_u8(lerp(g, 0.88, f_amt.min(0.70)));
                    px[2] = clamp_u8(lerp(b, 0.94, f_amt.min(0.74)));
                }
            }
            // Light snow dusting on roof layers (building tex layers 3 & 4).
            for (li, tex) in building.iter_mut().enumerate() {
                if li < 3 {
                    continue;
                }
                for px in tex.albedo.chunks_exact_mut(4) {
                    let r = px[0] as f32 / 255.0;
                    let g = px[1] as f32 / 255.0;
                    let b = px[2] as f32 / 255.0;
                    px[0] = clamp_u8(lerp(r, 0.84, 0.34));
                    px[1] = clamp_u8(lerp(g, 0.87, 0.34));
                    px[2] = clamp_u8(lerp(b, 0.92, 0.36));
                }
            }
        }
    }
}
