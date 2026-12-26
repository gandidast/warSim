use std::f32::consts::{PI, TAU};

use rayon::prelude::*;

use crate::textures::{
    PbrTexture, clamp_u8, height_to_normal_rgba, tile_fbm, tile_value_noise, tile_voronoi,
};

const TEX_SIZE: usize = 512;
const TEX_U32: u32 = TEX_SIZE as u32;
const TEX_F: f32 = TEX_SIZE as f32;
const PIXELS: usize = TEX_SIZE * TEX_SIZE;
/// Half-width of the smooth anti-aliased cutout transition (~1.25 px) for 4x MSAA Alpha-to-Coverage.
const AA_WIDTH: f32 = 1.25 / TEX_F;

#[inline]
const fn hex(rgb: u32) -> [f32; 3] {
    [
        ((rgb >> 16) & 0xFF) as f32 / 255.0,
        ((rgb >> 8) & 0xFF) as f32 / 255.0,
        (rgb & 0xFF) as f32 / 255.0,
    ]
}

#[inline]
fn clamp01(x: f32) -> f32 {
    x.clamp(0.0, 1.0)
}

#[inline]
fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

#[inline]
fn lerp3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let k = clamp01(t);
    [
        lerp(a[0], b[0], k),
        lerp(a[1], b[1], k),
        lerp(a[2], b[2], k),
    ]
}

#[inline]
fn mul3(a: [f32; 3], s: f32) -> [f32; 3] {
    [a[0] * s, a[1] * s, a[2] * s]
}

#[inline]
fn fade(t: f32) -> f32 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

#[inline]
fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let denom = edge1 - edge0;
    let t = if denom.abs() < 1e-8 {
        if x >= edge0 { 1.0 } else { 0.0 }
    } else {
        clamp01((x - edge0) / denom)
    };
    t * t * (3.0 - 2.0 * t)
}

/// Shortest signed toroidal delta `(a - b)` wrapped into `[-0.5, 0.5)`.
#[inline]
fn wrap_delta(a: f32, b: f32) -> f32 {
    (a - b + 0.5).rem_euclid(1.0) - 0.5
}

/// Deterministic SplitMix64 PRNG for procedural botanical variation.
#[derive(Clone, Copy)]
struct Rng(u64);

impl Rng {
    #[inline]
    fn new(seed: u64) -> Self {
        Self(seed)
    }

    #[inline]
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    #[inline]
    fn f32(&mut self) -> f32 {
        ((self.next_u64() >> 40) as f32) * (1.0 / (1u64 << 24) as f32)
    }

    #[inline]
    fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lerp(lo, hi, self.f32())
    }
}

/// Deterministic integer hash wrapped independently modulo `px` and `py`.
#[inline]
fn tile_hash_xy(x: i32, y: i32, px: i32, py: i32, seed: u64) -> f32 {
    let wx = x.rem_euclid(px.max(1));
    let wy = y.rem_euclid(py.max(1));
    let mut h = (wx as i64 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (wy as i64 as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9)
        ^ seed.wrapping_mul(0x94D0_49BB_1331_11EB);
    h = (h ^ (h >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h = (h ^ (h >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    h ^= h >> 31;
    ((h >> 40) as f32) * (1.0 / (1u64 << 24) as f32)
}

/// Seamless anisotropic 2D value noise on UV domain `[0, 1)`.
#[inline]
fn tile_noise_xy(u: f32, v: f32, px: i32, py: i32, seed: u64) -> f32 {
    let mx = px.max(1);
    let my = py.max(1);
    let x = u.rem_euclid(1.0) * mx as f32;
    let y = v.rem_euclid(1.0) * my as f32;
    let ix = x.floor() as i32;
    let iy = y.floor() as i32;
    let fx = fade(x - ix as f32);
    let fy = fade(y - iy as f32);

    let v00 = tile_hash_xy(ix, iy, mx, my, seed);
    let v10 = tile_hash_xy(ix + 1, iy, mx, my, seed);
    let v01 = tile_hash_xy(ix, iy + 1, mx, my, seed);
    let v11 = tile_hash_xy(ix + 1, iy + 1, mx, my, seed);
    lerp(lerp(v00, v10, fx), lerp(v01, v11, fx), fy)
}

/// Seamless anisotropic multi-octave fBm on UV domain `[0, 1)`.
fn tile_fbm_xy(u: f32, v: f32, base_px: i32, base_py: i32, octaves: u32, seed: u64) -> f32 {
    let mut sum = 0.0f32;
    let mut amp = 0.5f32;
    let mut norm = 0.0f32;
    let mut px = base_px.max(1);
    let mut py = base_py.max(1);
    for i in 0..octaves {
        sum += amp * tile_noise_xy(u, v, px, py, seed.wrapping_add(i as u64 * 7919));
        norm += amp;
        amp *= 0.5;
        px = (px * 2).min(TEX_SIZE as i32);
        py = (py * 2).min(TEX_SIZE as i32);
    }
    if norm > 0.0 { sum / norm } else { 0.0 }
}

/// Seamless anisotropic 2D Voronoi returning `(edge_dist, cell_hash)` for elongated bark plates.
fn tile_voronoi_xy(u: f32, v: f32, cx: i32, cy: i32, seed: u64) -> (f32, f32) {
    let mx = cx.max(1);
    let my = cy.max(1);
    let x = u.rem_euclid(1.0) * mx as f32;
    let y = v.rem_euclid(1.0) * my as f32;
    let ix = x.floor() as i32;
    let iy = y.floor() as i32;
    let fx = x - ix as f32;
    let fy = y - iy as f32;

    let mut d1 = f32::INFINITY;
    let mut d2 = f32::INFINITY;
    let mut best_hash = 0.0f32;

    for dy in -1..=1 {
        for dx in -1..=1 {
            let nx = ix + dx;
            let ny = iy + dy;
            let jx = tile_hash_xy(nx, ny, mx, my, seed ^ 0x1357_2468);
            let jy = tile_hash_xy(nx, ny, mx, my, seed ^ 0x8642_7531);
            let px = dx as f32 + jx * 0.80 + 0.10 - fx;
            let py = dy as f32 + jy * 0.80 + 0.10 - fy;
            let d = (px * px + py * py).sqrt();
            if d < d1 {
                d2 = d1;
                d1 = d;
                best_hash = tile_hash_xy(nx, ny, mx, my, seed ^ 0xCAFE_BABE);
            } else if d < d2 {
                d2 = d;
            }
        }
    }

    ((d2 - d1).max(0.0), best_hash)
}

#[inline]
fn eval_quad(p0: [f32; 2], p1: [f32; 2], p2: [f32; 2], t: f32) -> [f32; 2] {
    let it = 1.0 - t;
    [
        it * it * p0[0] + 2.0 * it * t * p1[0] + t * t * p2[0],
        it * it * p0[1] + 2.0 * it * t * p1[1] + t * t * p2[1],
    ]
}

/// Straight-alpha cutout canvas with seam-free polyline stroke staging and Euclidean RGB/height dilation.
struct Canvas {
    rgb: Vec<[f32; 3]>,
    alpha: Vec<f32>,
    height: Vec<f32>,
    fallback_rgb: [f32; 3],
    fallback_h: f32,
    // Reusable scratch buffer preventing overlap seams across curved multi-segment strokes.
    stroke_cov: Vec<f32>,
    stroke_rgb: Vec<[f32; 3]>,
    stroke_h: Vec<f32>,
    touched: Vec<usize>,
}

impl Canvas {
    fn new(fallback_rgb: [f32; 3], fallback_h: f32) -> Self {
        Self {
            rgb: vec![fallback_rgb; PIXELS],
            alpha: vec![0.0; PIXELS],
            height: vec![fallback_h; PIXELS],
            fallback_rgb,
            fallback_h,
            stroke_cov: vec![0.0; PIXELS],
            stroke_rgb: vec![fallback_rgb; PIXELS],
            stroke_h: vec![fallback_h; PIXELS],
            touched: Vec::with_capacity(4096),
        }
    }

    #[inline]
    fn blend_idx(&mut self, i: usize, cov: f32, src_rgb: [f32; 3], src_h: f32) {
        let c = clamp01(cov);
        if c <= 1e-4 {
            return;
        }
        let da = self.alpha[i];
        if da <= 1e-4 {
            self.rgb[i] = src_rgb;
            self.height[i] = src_h;
            self.alpha[i] = c;
            return;
        }
        let w_dst = da * (1.0 - c);
        let out_a = c + w_dst;
        let inv_a = 1.0 / out_a.max(1e-6);
        let drgb = self.rgb[i];
        self.rgb[i] = [
            (src_rgb[0] * c + drgb[0] * w_dst) * inv_a,
            (src_rgb[1] * c + drgb[1] * w_dst) * inv_a,
            (src_rgb[2] * c + drgb[2] * w_dst) * inv_a,
        ];
        self.height[i] = (src_h * c + self.height[i] * w_dst) * inv_a;
        self.alpha[i] = out_a;
    }

    #[inline]
    fn bbox_px(u0: f32, v0: f32, u1: f32, v1: f32) -> Option<(usize, usize, usize, usize)> {
        let max_i = TEX_SIZE as i32 - 1;
        let x0 = ((u0 * TEX_F).floor() as i32).clamp(0, max_i);
        let x1 = ((u1 * TEX_F).ceil() as i32).clamp(0, max_i);
        let y0 = ((v0 * TEX_F).floor() as i32).clamp(0, max_i);
        let y1 = ((v1 * TEX_F).ceil() as i32).clamp(0, max_i);
        if x0 > x1 || y0 > y1 {
            None
        } else {
            Some((x0 as usize, x1 as usize, y0 as usize, y1 as usize))
        }
    }

    fn blit_bbox(
        &mut self,
        u0: f32,
        v0: f32,
        u1: f32,
        v1: f32,
        mut eval: impl FnMut(f32, f32) -> (f32, [f32; 3], f32),
    ) {
        let Some((x0, x1, y0, y1)) = Self::bbox_px(u0, v0, u1, v1) else {
            return;
        };
        for y in y0..=y1 {
            let v = (y as f32 + 0.5) / TEX_F;
            let row = y * TEX_SIZE;
            for x in x0..=x1 {
                let u = (x as f32 + 0.5) / TEX_F;
                let (cov, rgb, h) = eval(u, v);
                if cov > 1e-4 {
                    self.blend_idx(row + x, cov, rgb, h);
                }
            }
        }
    }

    /// Rasterizes a tapered quadratic Bezier stroke with zero segment-joint seams.
    fn draw_curve(
        &mut self,
        p0: [f32; 2],
        p1: [f32; 2],
        p2: [f32; 2],
        r0: f32,
        r1: f32,
        segs: usize,
        mut shade: impl FnMut(f32, f32, f32, f32) -> ([f32; 3], f32),
    ) {
        let steps = segs.max(1);
        let mut prev = p0;
        let mut prev_t = 0.0f32;
        let mut prev_r = r0;
        let pad = AA_WIDTH + 2.0 / TEX_F;

        for s in 1..=steps {
            let cur_t = s as f32 / steps as f32;
            let cur = eval_quad(p0, p1, p2, cur_t);
            let cur_r = lerp(r0, r1, cur_t);
            let max_r = prev_r.max(cur_r) + pad;
            let u0 = prev[0].min(cur[0]) - max_r;
            let u1 = prev[0].max(cur[0]) + max_r;
            let v0 = prev[1].min(cur[1]) - max_r;
            let v1 = prev[1].max(cur[1]) + max_r;

            if let Some((x0, x1, y0, y1)) = Self::bbox_px(u0, v0, u1, v1) {
                let sx = cur[0] - prev[0];
                let sy = cur[1] - prev[1];
                let seg_len_sq = sx * sx + sy * sy;
                for y in y0..=y1 {
                    let v = (y as f32 + 0.5) / TEX_F;
                    let row = y * TEX_SIZE;
                    for x in x0..=x1 {
                        let u = (x as f32 + 0.5) / TEX_F;
                        let frac = if seg_len_sq > 1e-10 {
                            clamp01(((u - prev[0]) * sx + (v - prev[1]) * sy) / seg_len_sq)
                        } else {
                            0.0
                        };
                        let cx = prev[0] + sx * frac;
                        let cy = prev[1] + sy * frac;
                        let dx = u - cx;
                        let dy = v - cy;
                        let dist = (dx * dx + dy * dy).sqrt();
                        let r = lerp(prev_r, cur_r, frac);
                        let cov = smoothstep(AA_WIDTH, -AA_WIDTH, dist - r);
                        if cov <= 1e-4 {
                            continue;
                        }
                        let i = row + x;
                        let prev_cov = self.stroke_cov[i];
                        if cov > prev_cov {
                            if prev_cov == 0.0 {
                                self.touched.push(i);
                            }
                            let t = lerp(prev_t, cur_t, frac);
                            let side_sign = if dx * (-sy) + dy * sx >= 0.0 {
                                1.0
                            } else {
                                -1.0
                            };
                            let across = if r > 1e-6 {
                                (dist / r).clamp(0.0, 1.0) * side_sign
                            } else {
                                0.0
                            };
                            let (rgb, h) = shade(u, v, t, across);
                            self.stroke_cov[i] = cov;
                            self.stroke_rgb[i] = rgb;
                            self.stroke_h[i] = h;
                        }
                    }
                }
            }

            prev = cur;
            prev_t = cur_t;
            prev_r = cur_r;
        }

        let count = self.touched.len();
        for idx in 0..count {
            let i = self.touched[idx];
            let cov = self.stroke_cov[i];
            let rgb = self.stroke_rgb[i];
            let h = self.stroke_h[i];
            self.stroke_cov[i] = 0.0;
            self.blend_idx(i, cov, rgb, h);
        }
        self.touched.clear();
    }

    fn draw_twig(
        &mut self,
        p0: [f32; 2],
        p1: [f32; 2],
        p2: [f32; 2],
        r0: f32,
        r1: f32,
        segs: usize,
        bark_dark: [f32; 3],
        bark_light: [f32; 3],
        base_h: f32,
        seed: u64,
    ) {
        self.draw_curve(p0, p1, p2, r0, r1, segs, |u, v, t, across| {
            let cyl = (1.0 - across * across).max(0.0).sqrt();
            let grain = tile_value_noise(u, v, 96, seed);
            let streak = tile_fbm(u, v, 24, 3, seed.wrapping_add(17));
            let sun = clamp01(0.45 - across * 0.35 + cyl * 0.25 + (streak - 0.5) * 0.25);
            let rgb = lerp3(bark_dark, bark_light, sun);
            let h = clamp01(base_h + cyl * 0.14 + (grain - 0.5) * 0.05 + (1.0 - t) * 0.03);
            (rgb, h)
        });
    }

    /// Dilates nearest opaque foliage RGB and edge height into all transparent pixels to prevent
    /// black mipmap halos and cutout-border normal ringing, then builds the RGBA8 PBR texture.
    fn finalize(self, normal_strength: f32) -> PbrTexture {
        let mut seed_x = vec![-1i16; PIXELS];
        let mut seed_y = vec![-1i16; PIXELS];
        let mut dist_sq = vec![f32::INFINITY; PIXELS];

        for y in 0..TEX_SIZE {
            let row = y * TEX_SIZE;
            for x in 0..TEX_SIZE {
                let i = row + x;
                if self.alpha[i] >= 0.45 {
                    seed_x[i] = x as i16;
                    seed_y[i] = y as i16;
                    dist_sq[i] = 0.0;
                }
            }
        }

        let relax = |x: usize,
                     y: usize,
                     nx: usize,
                     ny: usize,
                     sx: &mut [i16],
                     sy: &mut [i16],
                     d2_buf: &mut [f32]| {
            let ni = ny * TEX_SIZE + nx;
            let nsx = sx[ni];
            if nsx >= 0 {
                let nsy = sy[ni];
                let dx = x as f32 - nsx as f32;
                let dy = y as f32 - nsy as f32;
                let d2 = dx * dx + dy * dy;
                let i = y * TEX_SIZE + x;
                if d2 < d2_buf[i] {
                    d2_buf[i] = d2;
                    sx[i] = nsx;
                    sy[i] = nsy;
                }
            }
        };

        // 4-sweep Euclidean propagation (exact nearest seed across practically the entire canvas).
        for y in 0..TEX_SIZE {
            for x in 0..TEX_SIZE {
                if x > 0 {
                    relax(x, y, x - 1, y, &mut seed_x, &mut seed_y, &mut dist_sq);
                }
                if y > 0 {
                    relax(x, y, x, y - 1, &mut seed_x, &mut seed_y, &mut dist_sq);
                    if x > 0 {
                        relax(x, y, x - 1, y - 1, &mut seed_x, &mut seed_y, &mut dist_sq);
                    }
                    if x + 1 < TEX_SIZE {
                        relax(x, y, x + 1, y - 1, &mut seed_x, &mut seed_y, &mut dist_sq);
                    }
                }
            }
        }
        for y in (0..TEX_SIZE).rev() {
            for x in (0..TEX_SIZE).rev() {
                if x + 1 < TEX_SIZE {
                    relax(x, y, x + 1, y, &mut seed_x, &mut seed_y, &mut dist_sq);
                }
                if y + 1 < TEX_SIZE {
                    relax(x, y, x, y + 1, &mut seed_x, &mut seed_y, &mut dist_sq);
                    if x + 1 < TEX_SIZE {
                        relax(x, y, x + 1, y + 1, &mut seed_x, &mut seed_y, &mut dist_sq);
                    }
                    if x > 0 {
                        relax(x, y, x - 1, y + 1, &mut seed_x, &mut seed_y, &mut dist_sq);
                    }
                }
            }
        }
        for y in 0..TEX_SIZE {
            for x in (0..TEX_SIZE).rev() {
                if x + 1 < TEX_SIZE {
                    relax(x, y, x + 1, y, &mut seed_x, &mut seed_y, &mut dist_sq);
                }
                if y > 0 {
                    relax(x, y, x, y - 1, &mut seed_x, &mut seed_y, &mut dist_sq);
                    if x + 1 < TEX_SIZE {
                        relax(x, y, x + 1, y - 1, &mut seed_x, &mut seed_y, &mut dist_sq);
                    }
                    if x > 0 {
                        relax(x, y, x - 1, y - 1, &mut seed_x, &mut seed_y, &mut dist_sq);
                    }
                }
            }
        }
        for y in (0..TEX_SIZE).rev() {
            for x in 0..TEX_SIZE {
                if x > 0 {
                    relax(x, y, x - 1, y, &mut seed_x, &mut seed_y, &mut dist_sq);
                }
                if y + 1 < TEX_SIZE {
                    relax(x, y, x, y + 1, &mut seed_x, &mut seed_y, &mut dist_sq);
                    if x > 0 {
                        relax(x, y, x - 1, y + 1, &mut seed_x, &mut seed_y, &mut dist_sq);
                    }
                    if x + 1 < TEX_SIZE {
                        relax(x, y, x + 1, y + 1, &mut seed_x, &mut seed_y, &mut dist_sq);
                    }
                }
            }
        }

        let mut albedo = vec![0u8; PIXELS * 4];
        let mut final_h = self.height.clone();

        for i in 0..PIXELS {
            let a = self.alpha[i];
            let rgb = if a <= 0.001 {
                let sx = seed_x[i];
                if sx >= 0 {
                    let si = seed_y[i] as usize * TEX_SIZE + sx as usize;
                    final_h[i] = self.height[si];
                    self.rgb[si]
                } else {
                    final_h[i] = self.fallback_h;
                    self.fallback_rgb
                }
            } else {
                self.rgb[i]
            };

            let o = i * 4;
            albedo[o] = clamp_u8(rgb[0]);
            albedo[o + 1] = clamp_u8(rgb[1]);
            albedo[o + 2] = clamp_u8(rgb[2]);
            albedo[o + 3] = if a <= 0.001 {
                0
            } else if a >= 0.999 {
                255
            } else {
                clamp_u8(a)
            };
        }

        let normal = height_to_normal_rgba(&final_h, TEX_U32, TEX_U32, normal_strength);
        PbrTexture {
            width: TEX_U32,
            height: TEX_U32,
            albedo,
            normal,
        }
    }
}

#[derive(Clone, Copy)]
struct LeafParams {
    base: [f32; 2],
    angle: f32,
    len: f32,
    width_mul: f32,
    curve: f32,
    dark: [f32; 3],
    mid: [f32; 3],
    light: [f32; 3],
    vein_col: [f32; 3],
    petiole_col: [f32; 3],
    base_h: f32,
    seed: u64,
}

#[inline]
fn leaf_bbox(p: &LeafParams, max_half_w_ratio: f32) -> (f32, f32, f32, f32) {
    let pad = p.len * max_half_w_ratio + p.curve.abs() * p.len + 0.16 * p.len + 0.015;
    let dx = p.angle.cos() * p.len;
    let dy = p.angle.sin() * p.len;
    let tip_x = p.base[0] + dx;
    let tip_y = p.base[1] + dy;
    (
        p.base[0].min(tip_x) - pad,
        p.base[1].min(tip_y) - pad,
        p.base[0].max(tip_x) + pad,
        p.base[1].max(tip_y) + pad,
    )
}

/// Evaluates an authentic rounded-lobed European oak leaf (`Quercus robur`).
fn draw_oak_leaf(canvas: &mut Canvas, p: LeafParams, lobes: f32, asym: f32) {
    let dir = [p.angle.cos(), p.angle.sin()];
    let perp = [-dir[1], dir[0]];
    let (u0, v0, u1, v1) = leaf_bbox(&p, 0.44 * p.width_mul);

    // Draw short woody petiole underneath the leaf blade.
    let pet_end = [p.base[0] + dir[0] * p.len * 0.10, p.base[1] + dir[1] * p.len * 0.10];
    let pet_start = [p.base[0] - dir[0] * p.len * 0.13, p.base[1] - dir[1] * p.len * 0.13];
    canvas.draw_twig(
        pet_start,
        p.base,
        pet_end,
        p.len * 0.019,
        p.len * 0.013,
        3,
        mul3(p.petiole_col, 0.78),
        p.petiole_col,
        p.base_h - 0.05,
        p.seed ^ 0x41F2,
    );

    let hw_fn = |t: f32, side: f32| -> f32 {
        if t <= 0.0 || t >= 1.0 {
            return 0.0;
        }
        // Obovate oak profile: narrow near base, widest near t ≈ 0.62, rounded terminal lobe.
        let env = 0.72 * p.width_mul * t.powf(0.76) * (1.0 - t).powf(0.45);
        let t_lobe = (t + side * asym * 0.045).clamp(0.0, 1.0);
        let phase = t_lobe * lobes * TAU - 1.45;
        let lobe_wave = 0.5 + 0.5 * phase.sin();
        let lobe_shape = lobe_wave.powf(0.72);
        let lobe_amp = smoothstep(0.07, 0.22, t) * (1.0 - smoothstep(0.84, 0.96, t));
        let lobe_mod = 1.0 - lobe_amp * 0.44 * (1.0 - lobe_shape);
        env * lobe_mod
    };

    canvas.blit_bbox(u0, v0, u1, v1, |u, v| {
        let rx = u - p.base[0];
        let ry = v - p.base[1];
        let t = (rx * dir[0] + ry * dir[1]) / p.len;
        if t < -0.05 || t > 1.05 {
            return (0.0, p.mid, p.base_h);
        }
        let s = (rx * perp[0] + ry * perp[1]) / p.len;
        let s_curved = s - p.curve * t * (t - 0.12);
        let abs_s = s_curved.abs();
        let side = if s_curved >= 0.0 { 1.0 } else { -1.0 };

        let tc = t.clamp(0.0, 1.0);
        let hw = hw_fn(tc, side);
        let dt = 0.008;
        let hw_p = hw_fn((tc + dt).min(1.0), side);
        let hw_m = hw_fn((tc - dt).max(0.0), side);
        let dhw = (hw_p - hw_m) / (2.0 * dt);
        let sd_side = ((abs_s - hw) / (1.0 + dhw * dhw).sqrt()) * p.len;
        let sd_end = (-t).max(t - 1.0) * p.len;
        let sd = if t < 0.0 || t > 1.0 {
            let outside_s = (abs_s - hw).max(0.0) * p.len;
            (sd_end * sd_end + outside_s * outside_s).sqrt()
        } else {
            sd_side.max(sd_end)
        };

        let cov = smoothstep(AA_WIDTH, -AA_WIDTH, sd);
        if cov <= 1e-4 {
            return (0.0, p.mid, p.base_h);
        }

        let s_norm = (abs_s / hw.max(0.03)).clamp(0.0, 1.0);
        let midrib_w = lerp(0.020, 0.0045, tc);
        let midrib = smoothstep(midrib_w, midrib_w * 0.25, abs_s) * (1.0 - smoothstep(0.92, 1.0, tc));

        // Lateral veins follow each lobe crest outward from the midrib.
        let t_vein = (tc + side * asym * 0.045 - abs_s * 0.56).clamp(0.0, 1.0);
        let v_phase = t_vein * lobes * TAU - 1.45 - PI * 0.5;
        let vein_line = 1.0 - smoothstep(0.0, 0.22, (v_phase * 0.5).sin().abs());
        let vein_mask = vein_line
            * smoothstep(0.012, 0.04, abs_s)
            * (1.0 - smoothstep(0.68, 0.96, s_norm))
            * smoothstep(0.09, 0.20, tc)
            * (1.0 - smoothstep(0.86, 0.97, tc));

        let tissue = tile_fbm(u, v, 20, 3, p.seed);
        let micro = tile_value_noise(u, v, 80, p.seed.wrapping_add(131));
        let bevel = smoothstep(0.0, 0.009, -sd);

        // Leaf blade curvature, cupped cross-section, lobe pillowing, and crisp veins.
        let arch = (tc * PI).sin() * 0.09;
        let cup = s_norm.powf(1.35) * 0.075;
        let lobe_pillow = (0.5 + 0.5 * ((tc + side * asym * 0.045) * lobes * TAU - 1.45).sin()) * 0.035;
        let h = clamp01(
            p.base_h
                + arch
                + cup
                + lobe_pillow
                + midrib * 0.075
                + vein_mask * 0.042
                + (tissue - 0.5) * 0.045
                + (micro - 0.5) * 0.018
                - (1.0 - bevel) * 0.055,
        );

        let tone = clamp01(tc * 0.62 + s_norm * 0.20 + (tissue - 0.5) * 0.28 + if side > 0.0 { 0.05 } else { -0.04 });
        let mut rgb = if tone < 0.5 {
            lerp3(p.dark, p.mid, tone * 2.0)
        } else {
            lerp3(p.mid, p.light, (tone - 0.5) * 2.0)
        };
        // Slight sunlit tip warmth and subtle dark shading along base sinus pockets.
        let base_ao = lerp(0.82, 1.0, smoothstep(0.0, 0.28, tc));
        rgb = mul3(rgb, base_ao);
        rgb = lerp3(rgb, p.vein_col, midrib * 0.68 + vein_mask * 0.34);

        (cov, rgb, h)
    });
}

/// Evaluates an ovate serrated leaf (used for Beech, Birch, and Hazel).
#[allow(clippy::too_many_arguments)]
fn draw_serrated_leaf(
    canvas: &mut Canvas,
    p: LeafParams,
    teeth: f32,
    pow_a: f32,
    pow_b: f32,
    vein_freq: f32,
    vein_slant: f32,
    tooth_amp: f32,
    double_tooth: bool,
) {
    let dir = [p.angle.cos(), p.angle.sin()];
    let perp = [-dir[1], dir[0]];
    let (u0, v0, u1, v1) = leaf_bbox(&p, 0.48 * p.width_mul);

    let pet_start = [p.base[0] - dir[0] * p.len * 0.14, p.base[1] - dir[1] * p.len * 0.14];
    let pet_end = [p.base[0] + dir[0] * p.len * 0.08, p.base[1] + dir[1] * p.len * 0.08];
    canvas.draw_twig(
        pet_start,
        p.base,
        pet_end,
        p.len * 0.017,
        p.len * 0.011,
        3,
        mul3(p.petiole_col, 0.80),
        p.petiole_col,
        p.base_h - 0.04,
        p.seed ^ 0x7712,
    );

    let hw_fn = |t: f32| -> f32 {
        if t <= 0.0 || t >= 1.0 {
            return 0.0;
        }
        let env = p.width_mul * t.powf(pow_a) * (1.0 - t).powf(pow_b);
        let mask = smoothstep(0.08, 0.20, t) * (1.0 - smoothstep(0.84, 0.96, t));
        let frac = (t * teeth).fract();
        // Forward-leaning botanical serration tooth.
        let saw = if frac < 0.72 {
            frac / 0.72
        } else {
            (1.0 - frac) / 0.28
        };
        let extra = if double_tooth {
            ((t * teeth * 2.0 * TAU).sin() * 0.5 + 0.5) * 0.35
        } else {
            0.0
        };
        let tooth = 1.0 - mask * tooth_amp * (1.0 - (saw + extra).clamp(0.0, 1.0));
        env * tooth
    };

    canvas.blit_bbox(u0, v0, u1, v1, |u, v| {
        let rx = u - p.base[0];
        let ry = v - p.base[1];
        let t = (rx * dir[0] + ry * dir[1]) / p.len;
        if t < -0.05 || t > 1.05 {
            return (0.0, p.mid, p.base_h);
        }
        let s = (rx * perp[0] + ry * perp[1]) / p.len;
        let s_curved = s - p.curve * t * (t - 0.10);
        let abs_s = s_curved.abs();

        let tc = t.clamp(0.0, 1.0);
        let hw = hw_fn(tc);
        let dt = 0.005;
        let dhw = (hw_fn((tc + dt).min(1.0)) - hw_fn((tc - dt).max(0.0))) / (2.0 * dt);
        let sd_side = ((abs_s - hw) / (1.0 + dhw * dhw).sqrt()) * p.len;
        let sd_end = (-t).max(t - 1.0) * p.len;
        let sd = if t < 0.0 || t > 1.0 {
            let outside_s = (abs_s - hw).max(0.0) * p.len;
            (sd_end * sd_end + outside_s * outside_s).sqrt()
        } else {
            sd_side.max(sd_end)
        };

        let cov = smoothstep(AA_WIDTH, -AA_WIDTH, sd);
        if cov <= 1e-4 {
            return (0.0, p.mid, p.base_h);
        }

        let s_norm = (abs_s / hw.max(0.03)).clamp(0.0, 1.0);
        let midrib_w = lerp(0.020, 0.004, tc);
        let midrib = smoothstep(midrib_w, midrib_w * 0.2, abs_s) * (1.0 - smoothstep(0.92, 1.0, tc));

        // Crisp parallel pinnate lateral veins angled cleanly toward marginal teeth.
        let vein_u = tc - abs_s * vein_slant;
        let vein_wave = (vein_u * vein_freq * PI).sin().abs();
        let vein_ridge = 1.0 - smoothstep(0.0, 0.20, vein_wave);
        let vein_mask = vein_ridge
            * smoothstep(0.010, 0.032, abs_s)
            * (1.0 - smoothstep(0.84, 0.99, s_norm))
            * smoothstep(0.06, 0.16, tc)
            * (1.0 - smoothstep(0.90, 0.99, tc));

        // Slight inter-vein corrugation typical of European beech leaves.
        let corrug = ((vein_u * vein_freq * PI).cos().abs()) * 0.028 * (1.0 - s_norm * 0.45);
        let tissue = tile_fbm(u, v, 24, 3, p.seed);
        let bevel = smoothstep(0.0, 0.008, -sd);
        let arch = (tc * PI).sin() * 0.085;
        let fold = s_norm * 0.06;

        let h = clamp01(
            p.base_h
                + arch
                + fold
                + midrib * 0.065
                + vein_mask * 0.038
                - corrug
                + (tissue - 0.5) * 0.035
                - (1.0 - bevel) * 0.05,
        );

        let side_sun = if s_curved >= 0.0 { 0.06 } else { -0.04 };
        let tone = clamp01(tc * 0.55 + s_norm * 0.18 + (tissue - 0.5) * 0.26 + side_sun);
        let mut rgb = if tone < 0.5 {
            lerp3(p.dark, p.mid, tone * 2.0)
        } else {
            lerp3(p.mid, p.light, (tone - 0.5) * 2.0)
        };
        let root_ao = lerp(0.84, 1.0, smoothstep(0.0, 0.24, tc));
        rgb = mul3(rgb, root_ao);
        rgb = lerp3(rgb, p.vein_col, midrib * 0.62 + vein_mask * 0.30);

        (cov, rgb, h)
    });
}

/// Evaluates a broad 5-lobed hawthorn hedgerow leaf (`Crataegus`).
fn draw_hawthorn_leaf(canvas: &mut Canvas, p: LeafParams) {
    let dir = [p.angle.cos(), p.angle.sin()];
    let perp = [-dir[1], dir[0]];
    let (u0, v0, u1, v1) = leaf_bbox(&p, 0.52 * p.width_mul);

    let pet_start = [p.base[0] - dir[0] * p.len * 0.16, p.base[1] - dir[1] * p.len * 0.16];
    let pet_end = [p.base[0] + dir[0] * p.len * 0.10, p.base[1] + dir[1] * p.len * 0.10];
    canvas.draw_twig(
        pet_start,
        p.base,
        pet_end,
        p.len * 0.017,
        p.len * 0.011,
        3,
        mul3(p.petiole_col, 0.80),
        p.petiole_col,
        p.base_h - 0.04,
        p.seed ^ 0x33A9,
    );

    let hw_fn = |t: f32| -> f32 {
        if t <= 0.0 || t >= 1.0 {
            return 0.0;
        }
        let env = 0.84 * p.width_mul * t.powf(0.62) * (1.0 - t).powf(0.64);
        let l1 = (-(t - 0.34).powi(2) / 0.012).exp() * 0.30;
        let l2 = (-(t - 0.64).powi(2) / 0.010).exp() * 0.24;
        let s1 = (-(t - 0.49).powi(2) / 0.005).exp() * 0.28;
        let s2 = (-(t - 0.78).powi(2) / 0.004).exp() * 0.20;
        env * (0.86 + l1 + l2 - s1 - s2).max(0.28)
    };

    canvas.blit_bbox(u0, v0, u1, v1, |u, v| {
        let rx = u - p.base[0];
        let ry = v - p.base[1];
        let t = (rx * dir[0] + ry * dir[1]) / p.len;
        if t < -0.05 || t > 1.05 {
            return (0.0, p.mid, p.base_h);
        }
        let s = (rx * perp[0] + ry * perp[1]) / p.len;
        let s_curved = s - p.curve * t * t;
        let abs_s = s_curved.abs();
        let tc = t.clamp(0.0, 1.0);
        let hw = hw_fn(tc);
        let dt = 0.006;
        let dhw = (hw_fn((tc + dt).min(1.0)) - hw_fn((tc - dt).max(0.0))) / (2.0 * dt);
        let sd_side = ((abs_s - hw) / (1.0 + dhw * dhw).sqrt()) * p.len;
        let sd_end = (-t).max(t - 1.0) * p.len;
        let sd = if t < 0.0 || t > 1.0 {
            let outside_s = (abs_s - hw).max(0.0) * p.len;
            (sd_end * sd_end + outside_s * outside_s).sqrt()
        } else {
            sd_side.max(sd_end)
        };

        let cov = smoothstep(AA_WIDTH, -AA_WIDTH, sd);
        if cov <= 1e-4 {
            return (0.0, p.mid, p.base_h);
        }
        let s_norm = (abs_s / hw.max(0.03)).clamp(0.0, 1.0);
        let midrib = smoothstep(0.020, 0.004, abs_s) * (1.0 - smoothstep(0.90, 1.0, tc));
        let v1_d = ((tc - 0.16) - abs_s * 0.60).abs();
        let v2_d = ((tc - 0.44) - abs_s * 0.72).abs();
        let vein = (smoothstep(0.022, 0.004, v1_d) + smoothstep(0.020, 0.004, v2_d)).min(1.0)
            * smoothstep(0.015, 0.05, abs_s)
            * (1.0 - smoothstep(0.75, 0.96, s_norm));
        let tissue = tile_fbm(u, v, 22, 3, p.seed);
        let bevel = smoothstep(0.0, 0.008, -sd);
        let h = clamp01(
            p.base_h
                + (tc * PI).sin() * 0.08
                + s_norm * 0.065
                + midrib * 0.065
                + vein * 0.038
                + (tissue - 0.5) * 0.04
                - (1.0 - bevel) * 0.05,
        );
        let tone = clamp01(tc * 0.55 + s_norm * 0.15 + (tissue - 0.5) * 0.30);
        let mut rgb = if tone < 0.5 {
            lerp3(p.dark, p.mid, tone * 2.0)
        } else {
            lerp3(p.mid, p.light, (tone - 0.5) * 2.0)
        };
        rgb = lerp3(rgb, p.vein_col, midrib * 0.62 + vein * 0.32);
        (cov, rgb, h)
    });
}

/// Layer 0: Oak Leaf Cluster Branch (~44 distinct lobed oak leaves in airy sub-clusters).
fn layer_oak_branch() -> PbrTexture {
    let dark_shade = hex(0x233815);
    let oak_dark = hex(0x2C451C);
    let oak_mid = hex(0x3B5722);
    let oak_light = hex(0x4B6829);
    let oak_sun = hex(0x567130);
    let vein_col = hex(0x586E34);
    let bark_dark = hex(0x362A1F);
    let bark_light = hex(0x504031);

    let mut canvas = Canvas::new(oak_mid, 0.44);
    let mut rng = Rng::new(0x0A4B_2026_0001);

    // Main central woody stem + lateral twigs branching cleanly outward with sky gaps.
    let main_p0 = [0.50, 0.03];
    let main_p1 = [0.47, 0.42];
    let main_p2 = [0.51, 0.80];

    let twigs: [([f32; 2], [f32; 2], [f32; 2], f32, f32); 6] = [
        // Lower-left airy cluster stem
        ([0.49, 0.22], [0.37, 0.30], [0.25, 0.38], 0.0068, 0.0022),
        // Lower-right cluster stem
        ([0.49, 0.27], [0.63, 0.33], [0.75, 0.42], 0.0066, 0.0022),
        // Mid-left cluster stem
        ([0.48, 0.44], [0.35, 0.52], [0.25, 0.63], 0.0060, 0.0020),
        // Mid-right cluster stem
        ([0.49, 0.49], [0.63, 0.56], [0.75, 0.65], 0.0058, 0.0020),
        // Upper-left fork
        ([0.49, 0.64], [0.40, 0.72], [0.34, 0.79], 0.0048, 0.0018),
        // Upper-right fork
        ([0.50, 0.68], [0.60, 0.74], [0.66, 0.80], 0.0046, 0.0018),
    ];

    struct SubCluster {
        center: [f32; 2],
        base_angle: f32,
        spread: f32,
        count: usize,
        depth_bias: f32,
        size_scale: f32,
    }

    // 7 distinct natural sub-clusters with visible sky gaps between clusters (44 leaves total).
    let clusters = [
        SubCluster { center: [0.25, 0.38], base_angle: 2.55, spread: 1.50, count: 6, depth_bias: 0.0, size_scale: 0.94 },
        SubCluster { center: [0.75, 0.42], base_angle: 0.52, spread: 1.50, count: 6, depth_bias: 0.05, size_scale: 0.96 },
        SubCluster { center: [0.49, 0.43], base_angle: 1.55, spread: 1.80, count: 6, depth_bias: -0.10, size_scale: 0.88 },
        SubCluster { center: [0.25, 0.63], base_angle: 2.22, spread: 1.40, count: 7, depth_bias: 0.12, size_scale: 0.96 },
        SubCluster { center: [0.75, 0.65], base_angle: 0.88, spread: 1.40, count: 7, depth_bias: 0.14, size_scale: 0.96 },
        SubCluster { center: [0.34, 0.79], base_angle: 1.98, spread: 1.25, count: 5, depth_bias: 0.22, size_scale: 0.90 },
        SubCluster { center: [0.66, 0.80], base_angle: 1.15, spread: 1.25, count: 7, depth_bias: 0.25, size_scale: 0.92 },
    ];

    let mut leaves: Vec<(f32, LeafParams, f32, f32)> = Vec::with_capacity(48);
    for (ci, cl) in clusters.iter().enumerate() {
        for li in 0..cl.count {
            let frac = if cl.count > 1 {
                li as f32 / (cl.count - 1) as f32 - 0.5
            } else {
                0.0
            };
            let is_back = (li % 2 == 0) as i32;
            let depth = clamp01(
                cl.depth_bias + if is_back == 1 { 0.12 } else { 0.52 } + rng.range(-0.10, 0.18),
            );
            let angle = cl.base_angle + frac * cl.spread + rng.range(-0.24, 0.24);
            let radial = rng.range(0.008, 0.042);
            let base = [
                (cl.center[0] + angle.cos() * radial * 0.50 + rng.range(-0.020, 0.020))
                    .clamp(0.18, 0.82),
                (cl.center[1] + angle.sin() * radial * 0.42 + rng.range(-0.020, 0.020))
                    .clamp(0.20, 0.82),
            ];
            let len = rng.range(0.118, 0.155) * cl.size_scale;
            let sun = clamp01(depth * 0.65 + (base[1] - 0.25) * 0.42 + rng.range(-0.10, 0.12));
            let dark = lerp3(dark_shade, oak_dark, sun * 0.85);
            let mid = lerp3(oak_dark, oak_mid, 0.35 + sun * 0.65);
            let light = lerp3(oak_light, oak_sun, clamp01(sun * 0.90));
            leaves.push((
                depth,
                LeafParams {
                    base,
                    angle,
                    len,
                    width_mul: rng.range(0.84, 1.00),
                    curve: rng.range(-0.14, 0.14),
                    dark,
                    mid,
                    light,
                    vein_col: lerp3(oak_mid, vein_col, 0.65 + sun * 0.30),
                    petiole_col: lerp3(bark_dark, bark_light, 0.55),
                    base_h: lerp(0.32, 0.68, depth),
                    seed: 0x0A4B_1000 + (ci as u64) * 97 + (li as u64) * 13,
                },
                rng.range(3.8, 4.7),
                rng.range(-1.0, 1.0),
            ));
        }
    }

    leaves.sort_by(|a, b| a.0.total_cmp(&b.0));
    let split = leaves.len() / 2;

    // Shaded back leaves behind woody stem.
    for (_, p, lobes, asym) in &leaves[..split] {
        draw_oak_leaf(&mut canvas, *p, *lobes, *asym);
    }

    // Woody central stem and primary branching twigs.
    canvas.draw_twig(main_p0, main_p1, main_p2, 0.0115, 0.0028, 12, bark_dark, bark_light, 0.44, 0x0A4B_77);
    for (ti, &(a, b, c, r0, r1)) in twigs.iter().enumerate() {
        canvas.draw_twig(a, b, c, r0, r1, 8, bark_dark, bark_light, 0.46, 0x0A4B_200 + ti as u64 * 31);
    }

    // Foreground sunlit oak leaves overlapping twigs.
    for (_, p, lobes, asym) in &leaves[split..] {
        draw_oak_leaf(&mut canvas, *p, *lobes, *asym);
    }

    canvas.finalize(3.8)
}

/// Layer 1: Beech / Birch Leaf Cluster Branch (~50 delicate ovate serrated leaves).
fn layer_beech_branch() -> PbrTexture {
    let b_shade = hex(0x2B4218);
    let b_dark = hex(0x375220);
    let b_mid = hex(0x496628);
    let b_light = hex(0x5E7830);
    let b_sun = hex(0x667E36);
    let vein_col = hex(0x657E3A);
    let twig_dark = hex(0x3F3328);
    let twig_light = hex(0x5B4B3D);

    let mut canvas = Canvas::new(b_mid, 0.44);
    let mut rng = Rng::new(0xBECA_2026_0002);

    let main_p0 = [0.50, 0.03];
    let main_p1 = [0.46, 0.44];
    let main_p2 = [0.52, 0.87];

    let twigs: [([f32; 2], [f32; 2], [f32; 2], f32, f32); 8] = [
        ([0.48, 0.18], [0.35, 0.28], [0.19, 0.35], 0.0046, 0.0014),
        ([0.49, 0.23], [0.64, 0.30], [0.80, 0.36], 0.0045, 0.0014),
        ([0.47, 0.36], [0.30, 0.47], [0.15, 0.56], 0.0042, 0.0013),
        ([0.48, 0.42], [0.66, 0.49], [0.83, 0.57], 0.0042, 0.0013),
        ([0.48, 0.55], [0.33, 0.65], [0.20, 0.74], 0.0038, 0.0012),
        ([0.49, 0.60], [0.64, 0.68], [0.78, 0.75], 0.0038, 0.0012),
        ([0.50, 0.72], [0.41, 0.79], [0.34, 0.85], 0.0030, 0.0011),
        ([0.51, 0.75], [0.61, 0.81], [0.67, 0.86], 0.0028, 0.0011),
    ];

    let mut leaves: Vec<(f32, LeafParams, f32)> = Vec::with_capacity(54);

    // Alternate ovate serrated leaves along all 8 delicate side twigs (46 lateral leaves).
    for (ti, &(a, b, c, _, _)) in twigs.iter().enumerate() {
        let count = if ti >= 6 { 5 } else { 6 };
        for li in 0..count {
            let t = lerp(0.24, 0.98, li as f32 / (count - 1).max(1) as f32);
            let pos = eval_quad(a, b, c, t);
            let prev = eval_quad(a, b, c, (t - 0.05).max(0.0));
            let next = eval_quad(a, b, c, (t + 0.05).min(1.0));
            let tang = (next[1] - prev[1]).atan2(next[0] - prev[0]);
            let side = if (li + ti) % 2 == 0 { 1.0 } else { -1.0 };
            let angle = if li == count - 1 {
                tang + rng.range(-0.18, 0.18)
            } else {
                tang + side * rng.range(0.55, 1.02)
            };
            let depth = clamp01(0.18 + t * 0.42 + (ti as f32) * 0.04 + rng.range(-0.18, 0.24));
            let len = rng.range(0.092, 0.128) * lerp(1.06, 0.86, t * 0.65);
            let sun = clamp01(depth * 0.6 + pos[1] * 0.42 - 0.10 + rng.range(-0.08, 0.10));

            leaves.push((
                depth,
                LeafParams {
                    base: [pos[0].clamp(0.10, 0.90), pos[1].clamp(0.15, 0.90)],
                    angle,
                    len,
                    width_mul: rng.range(0.84, 1.00),
                    curve: rng.range(-0.15, 0.15),
                    dark: lerp3(b_shade, b_dark, sun),
                    mid: lerp3(b_dark, b_mid, 0.30 + sun * 0.70),
                    light: lerp3(b_light, b_sun, sun * 0.80),
                    vein_col: lerp3(b_mid, vein_col, 0.68),
                    petiole_col: lerp3(twig_dark, twig_light, 0.55),
                    base_h: lerp(0.32, 0.68, depth),
                    seed: 0xBECA_1000 + (ti as u64) * 71 + (li as u64) * 19,
                },
                rng.range(9.5, 12.5),
            ));
        }
    }

    // Add 4 delicate apical leaves along the upper central leader (total = 50 leaves).
    for li in 0..4 {
        let t = lerp(0.68, 0.98, li as f32 / 3.0);
        let pos = eval_quad(main_p0, main_p1, main_p2, t);
        let side = if li % 2 == 0 { 1.0 } else { -1.0 };
        let angle = if li == 3 {
            PI * 0.5 + rng.range(-0.18, 0.18)
        } else {
            PI * 0.5 + side * rng.range(0.48, 0.88)
        };
        let depth = 0.72 + li as f32 * 0.07;
        leaves.push((
            depth.min(0.98),
            LeafParams {
                base: pos,
                angle,
                len: rng.range(0.080, 0.098),
                width_mul: rng.range(0.84, 0.98),
                curve: rng.range(-0.12, 0.12),
                dark: b_dark,
                mid: lerp3(b_mid, b_light, 0.35),
                light: b_sun,
                vein_col,
                petiole_col: twig_light,
                base_h: lerp(0.54, 0.72, t),
                seed: 0xBECA_9000 + li as u64 * 29,
            },
            10.5,
        ));
    }

    leaves.sort_by(|a, b| a.0.total_cmp(&b.0));
    let split = leaves.len() / 2;

    for (_, p, teeth) in &leaves[..split] {
        draw_serrated_leaf(&mut canvas, *p, *teeth, 0.65, 0.90, 8.2, 0.76, 0.10, false);
    }

    canvas.draw_twig(main_p0, main_p1, main_p2, 0.0072, 0.0018, 14, twig_dark, twig_light, 0.44, 0xBECA_41);
    for (ti, &(a, b, c, r0, r1)) in twigs.iter().enumerate() {
        canvas.draw_twig(a, b, c, r0, r1, 8, twig_dark, twig_light, 0.46, 0xBECA_300 + ti as u64 * 23);
    }

    for (_, p, teeth) in &leaves[split..] {
        draw_serrated_leaf(&mut canvas, *p, *teeth, 0.65, 0.90, 8.2, 0.76, 0.10, false);
    }

    canvas.finalize(3.5)
}

/// Draws a radiating feathery spray of individual spruce needles along a woody shoot.
#[allow(clippy::too_many_arguments)]
fn draw_needle_spray(
    canvas: &mut Canvas,
    p0: [f32; 2],
    p1: [f32; 2],
    p2: [f32; 2],
    pairs: usize,
    needle_len: f32,
    r_base: f32,
    col_core: [f32; 3],
    col_tip: [f32; 3],
    h_base: f32,
    angle_lo: f32,
    angle_hi: f32,
    rng: &mut Rng,
) {
    for i in 0..pairs {
        let t = lerp(0.05, 0.99, i as f32 / (pairs - 1).max(1) as f32);
        let pos = eval_quad(p0, p1, p2, t);
        let prev = eval_quad(p0, p1, p2, (t - 0.04).max(0.0));
        let next = eval_quad(p0, p1, p2, (t + 0.04).min(1.0));
        let tang = (next[1] - prev[1]).atan2(next[0] - prev[0]);

        // Needles taper gently shorter near the fresh tip of each shoot.
        let tip_taper = lerp(1.0, 0.56, t.powf(1.65));
        for side in [-1.0f32, 1.0f32] {
            let spread = rng.range(angle_lo, angle_hi) * lerp(1.0, 0.52, t);
            let n_ang = tang + side * spread;
            let len = needle_len * tip_taper * rng.range(0.84, 1.14);
            let bend = side * len * rng.range(-0.10, 0.16);
            let nx = n_ang.cos();
            let ny = n_ang.sin();
            let mid = [pos[0] + nx * len * 0.52 - ny * bend, pos[1] + ny * len * 0.52 + nx * bend];
            let tip = [pos[0] + nx * len, pos[1] + ny * len];
            let tint = rng.range(-0.08, 0.10);
            let c0 = mul3(col_core, 1.0 + tint * 0.5);
            let c1 = mul3(lerp3(col_core, col_tip, 0.75 + t * 0.25), 1.0 + tint);

            canvas.draw_curve(pos, mid, tip, r_base, 0.0008, 3, |_, _, nt, across| {
                // Sharp triangular needle keel ridge for crisp spruce specular sheen.
                let keel = (1.0 - across.abs()).clamp(0.0, 1.0);
                let rgb = lerp3(c0, c1, clamp01(nt * 0.85 + keel * 0.25));
                let h = clamp01(h_base + keel * 0.11 + nt * 0.05);
                (rgb, h)
            });
        }
    }

    // Small forward-pointing terminal needle tuft at the shoot apex.
    let tip_pos = p2;
    let prev = eval_quad(p0, p1, p2, 0.90);
    let tang = (p2[1] - prev[1]).atan2(p2[0] - prev[0]);
    for side in [-0.30f32, 0.0f32, 0.30f32] {
        let ang = tang + side + rng.range(-0.08, 0.08);
        let len = needle_len * 0.54 * rng.range(0.85, 1.12);
        let end = [tip_pos[0] + ang.cos() * len, tip_pos[1] + ang.sin() * len];
        let mid = [lerp(tip_pos[0], end[0], 0.5), lerp(tip_pos[1], end[1], 0.5)];
        canvas.draw_curve(tip_pos, mid, end, r_base * 0.9, 0.0008, 2, |_, _, nt, across| {
            let keel = (1.0 - across.abs()).clamp(0.0, 1.0);
            let rgb = lerp3(col_core, col_tip, clamp01(0.45 + nt * 0.55));
            let h = clamp01(h_base + 0.04 + keel * 0.10);
            (rgb, h)
        });
    }
}

/// Layer 2: Spruce / Pine Needle Bough (dense radiating feathery conifer needles tapering cleanly to tip).
fn layer_spruce_bough() -> PbrTexture {
    let rear_dark = hex(0x162918);
    let rear_mid = hex(0x1C321C);
    let front_mid = hex(0x243F22);
    let front_tip = hex(0x2E4C27);
    let growth_tip = hex(0x36552E);
    let bark_dark = hex(0x352417);
    let bark_light = hex(0x523925);

    let mut canvas = Canvas::new(rear_mid, 0.44);
    let mut rng = Rng::new(0x59EC_2026_0003);

    let stem_p0 = [0.50, 0.03];
    let stem_p1 = [0.494, 0.48];
    let stem_p2 = [0.506, 0.95];

    struct Shoot {
        p0: [f32; 2],
        p1: [f32; 2],
        p2: [f32; 2],
        pairs: usize,
        needle_len: f32,
        r0: f32,
        r1: f32,
        is_sub: bool,
    }

    let mut shoots: Vec<Shoot> = Vec::with_capacity(40);
    let tiers = 10usize;
    for ti in 0..tiers {
        let tf = ti as f32 / (tiers - 1) as f32;
        let v_attach = lerp(0.11, 0.86, tf);
        // Authentic conical taper toward tip with fuller skirt in lower-mid bough.
        let env = (1.0 - tf * 0.88).powf(0.82) * lerp(0.80, 1.0, smoothstep(0.0, 0.16, tf));
        for side in [-1.0f32, 1.0f32] {
            let v_off = if side > 0.0 { 0.014 * (1.0 - tf * 0.5) } else { 0.0 };
            let start = eval_quad(stem_p0, stem_p1, stem_p2, (v_attach + v_off).min(0.92));
            let length = lerp(0.075, 0.375, env) * rng.range(0.93, 1.06);
            let angle = PI * 0.5 - side * lerp(1.06, 0.56, tf.powf(0.9)) + rng.range(-0.07, 0.07);
            let dx = angle.cos() * length;
            let dy = angle.sin() * length;
            let mid = [
                start[0] + dx * 0.52,
                start[1] + dy * 0.44 - length * 0.045 * (1.0 - tf),
            ];
            let end = [
                (start[0] + dx).clamp(0.06, 0.94),
                (start[1] + dy).clamp(0.08, 0.95),
            ];
            let pairs = (lerp(6.0, 17.0, env)).round() as usize;
            let needle_len = lerp(0.040, 0.062, env * 0.8 + 0.1);
            let r0 = lerp(0.0028, 0.0068, env);
            shoots.push(Shoot {
                p0: start,
                p1: mid,
                p2: end,
                pairs,
                needle_len,
                r0,
                r1: 0.0014,
                is_sub: false,
            });

            // Secondary feathery sub-branchlets on lower & middle primary shoots.
            if ti < 6 {
                for &(sub_t, sub_side) in &[(0.36f32, 1.0f32), (0.58f32, -1.0f32)] {
                    let s0 = eval_quad(start, mid, end, sub_t);
                    let slen = length * lerp(0.42, 0.28, sub_t) * rng.range(0.88, 1.12);
                    let sang = angle + side * sub_side * rng.range(0.48, 0.68);
                    let s2 = [
                        (s0[0] + sang.cos() * slen).clamp(0.06, 0.94),
                        (s0[1] + sang.sin() * slen).clamp(0.09, 0.95),
                    ];
                    let s1 = [lerp(s0[0], s2[0], 0.5), lerp(s0[1], s2[1], 0.5) - slen * 0.05];
                    shoots.push(Shoot {
                        p0: s0,
                        p1: s1,
                        p2: s2,
                        pairs: 6,
                        needle_len: needle_len * 0.80,
                        r0: r0 * 0.62,
                        r1: 0.0011,
                        is_sub: true,
                    });
                }
            }
        }
    }

    // Pass 1: Rear dark shadow needles creating rich layered evergreen density.
    for sh in &shoots {
        draw_needle_spray(
            &mut canvas,
            sh.p0,
            sh.p1,
            sh.p2,
            sh.pairs,
            sh.needle_len * 1.05,
            0.0038,
            rear_dark,
            rear_mid,
            0.34,
            0.78,
            1.28,
            &mut rng,
        );
    }
    draw_needle_spray(
        &mut canvas,
        eval_quad(stem_p0, stem_p1, stem_p2, 0.14),
        eval_quad(stem_p0, stem_p1, stem_p2, 0.56),
        stem_p2,
        24,
        0.052,
        0.0038,
        rear_dark,
        rear_mid,
        0.38,
        0.66,
        1.15,
        &mut rng,
    );

    // Pass 2: Central woody stem and lateral russet-brown shoots.
    canvas.draw_twig(stem_p0, stem_p1, stem_p2, 0.0125, 0.0024, 14, bark_dark, bark_light, 0.48, 0x59EC_88);
    for (i, sh) in shoots.iter().enumerate() {
        canvas.draw_twig(
            sh.p0,
            sh.p1,
            sh.p2,
            sh.r0,
            sh.r1,
            if sh.is_sub { 4 } else { 7 },
            bark_dark,
            bark_light,
            0.50,
            0x59EC_400 + i as u64 * 17,
        );
    }

    // Pass 3: Front cool sunlit spruce needles angled crisply forward.
    for sh in &shoots {
        draw_needle_spray(
            &mut canvas,
            sh.p0,
            sh.p1,
            sh.p2,
            (sh.pairs as f32 * 0.90).round().max(4.0) as usize,
            sh.needle_len * 0.92,
            0.0034,
            front_mid,
            lerp3(front_tip, growth_tip, if sh.is_sub { 0.55 } else { 0.28 }),
            0.58,
            0.42,
            0.94,
            &mut rng,
        );
    }
    draw_needle_spray(
        &mut canvas,
        eval_quad(stem_p0, stem_p1, stem_p2, 0.22),
        eval_quad(stem_p0, stem_p1, stem_p2, 0.62),
        stem_p2,
        22,
        0.044,
        0.0033,
        front_mid,
        growth_tip,
        0.64,
        0.38,
        0.88,
        &mut rng,
    );

    canvas.finalize(4.2)
}

/// Layer 3: Hedgerow / Forest Shrub Branch (dense fuller lower-profile hazel & hawthorn leaves).
fn layer_hedgerow_branch() -> PbrTexture {
    let sh_shade = hex(0x1F3212);
    let sh_dark = hex(0x2B421A);
    let sh_mid = hex(0x395020);
    let sh_light = hex(0x465C26);
    let sh_sun = hex(0x4E642C);
    let vein_col = hex(0x52672D);
    let bark_dark = hex(0x362B1F);
    let bark_light = hex(0x504232);

    let mut canvas = Canvas::new(sh_mid, 0.44);
    let mut rng = Rng::new(0xC07E_2026_0004);

    // Multiple arching woody shrub stems anchored near bottom for a wide rounded bush silhouette.
    let stems: [([f32; 2], [f32; 2], [f32; 2], f32, f32); 5] = [
        ([0.50, 0.04], [0.49, 0.38], [0.50, 0.78], 0.0092, 0.0020),
        ([0.50, 0.06], [0.33, 0.26], [0.16, 0.48], 0.0074, 0.0018),
        ([0.50, 0.06], [0.67, 0.26], [0.84, 0.49], 0.0074, 0.0018),
        ([0.48, 0.19], [0.28, 0.43], [0.22, 0.70], 0.0056, 0.0016),
        ([0.52, 0.20], [0.72, 0.44], [0.78, 0.71], 0.0056, 0.0016),
    ];

    struct ShrubLeaf {
        depth: f32,
        params: LeafParams,
        is_hawthorn: bool,
    }

    // ~62 densely overlapping leaves biased into a fuller rounded lower-mid dome.
    let mut leaves: Vec<ShrubLeaf> = Vec::with_capacity(64);
    let total = 62usize;
    for i in 0..total {
        // Golden-angle disk distribution stretched horizontally and flattened slightly on top.
        let r = ((i as f32 + 0.5) / total as f32).sqrt();
        let theta = i as f32 * 2.399963 + rng.range(-0.18, 0.18);
        let cx = 0.50 + theta.cos() * r * 0.37 + rng.range(-0.025, 0.025);
        let cy = 0.44 + theta.sin() * r * 0.30 + rng.range(-0.025, 0.025);
        let base = [cx.clamp(0.17, 0.83), cy.clamp(0.15, 0.78)];

        // Leaves fan organically outward away from the root crown `(0.50, 0.06)`.
        let out_ang = (base[1] - 0.06).atan2(base[0] - 0.50);
        let angle = out_ang + rng.range(-0.68, 0.68);
        let is_back = r < 0.62 && (i % 3 != 0);
        let depth = clamp01(
            if is_back { 0.12 + rng.range(0.0, 0.28) } else { 0.38 + r * 0.34 + rng.range(-0.10, 0.22) },
        );
        let len = rng.range(0.095, 0.138) * lerp(1.08, 0.88, r * 0.5);
        let sun = clamp01(depth * 0.58 + (base[1] - 0.16) * 0.58 + rng.range(-0.10, 0.10));

        leaves.push(ShrubLeaf {
            depth,
            params: LeafParams {
                base,
                angle,
                len,
                width_mul: rng.range(0.95, 1.15),
                curve: rng.range(-0.14, 0.14),
                dark: lerp3(sh_shade, sh_dark, sun * 0.85),
                mid: lerp3(sh_dark, sh_mid, 0.32 + sun * 0.68),
                light: lerp3(sh_light, sh_sun, sun * 0.82),
                vein_col: lerp3(sh_mid, vein_col, 0.65),
                petiole_col: lerp3(bark_dark, bark_light, 0.5),
                base_h: lerp(0.28, 0.68, depth),
                seed: 0xC07E_5000 + i as u64 * 43,
            },
            is_hawthorn: i % 4 == 1,
        });
    }

    leaves.sort_by(|a, b| a.depth.total_cmp(&b.depth));
    let split = leaves.len() / 2;

    for lf in &leaves[..split] {
        if lf.is_hawthorn {
            draw_hawthorn_leaf(&mut canvas, lf.params);
        } else {
            draw_serrated_leaf(&mut canvas, lf.params, 9.5, 0.68, 0.62, 7.6, 0.68, 0.11, true);
        }
    }

    for (si, &(a, b, c, r0, r1)) in stems.iter().enumerate() {
        canvas.draw_twig(a, b, c, r0, r1, 10, bark_dark, bark_light, 0.44, 0xC07E_90 + si as u64 * 23);
    }

    for lf in &leaves[split..] {
        if lf.is_hawthorn {
            draw_hawthorn_leaf(&mut canvas, lf.params);
        } else {
            draw_serrated_leaf(&mut canvas, lf.params, 9.5, 0.68, 0.62, 7.6, 0.68, 0.11, true);
        }
    }

    canvas.finalize(3.6)
}

/// Layer 4: Meadow Grass & Wildflower Clump (~48 curving grass blades + 6 tiny pale wildflowers).
fn layer_meadow_grass() -> PbrTexture {
    let root_ao = hex(0x2B3A1B);
    let grass_dark = hex(0x425729);
    let grass_mid = hex(0x526732);
    let grass_light = hex(0x62753B);
    let straw_a = hex(0x8A8049);
    let straw_b = hex(0xA29258);
    let petal_a = hex(0xD8D4C5);
    let petal_b = hex(0xEAE6D8);
    let flower_center = hex(0x9C8641);

    let mut canvas = Canvas::new(grass_mid, 0.44);
    let mut rng = Rng::new(0x68A5_2026_0005);

    struct Blade {
        p0: [f32; 2],
        p1: [f32; 2],
        p2: [f32; 2],
        r0: f32,
        dark: [f32; 3],
        light: [f32; 3],
        straw_start: f32,
        straw_col: [f32; 3],
        h_base: f32,
        seed: u64,
    }

    let mut blades: Vec<Blade> = Vec::with_capacity(48);
    for i in 0..48usize {
        // Cluster naturally along bottom edge `v = 0.0..0.06` across `u = 0.09..0.91`.
        let u_lin = (i as f32 + rng.range(0.15, 0.85)) / 48.0;
        let x0 = lerp(0.11, 0.89, u_lin);
        let y0 = rng.range(-0.005, 0.045);
        let dist_center = (x0 - 0.5) * 2.0; // -1..1
        let height = rng.range(0.35, 0.94) * lerp(1.04, 0.80, dist_center.abs() * 0.55);
        // Outer blades splay naturally outward; inner blades arch gracefully left or right.
        let sway = dist_center * rng.range(0.06, 0.16) + rng.range(-0.11, 0.11);
        let p0 = [x0, y0];
        let p1 = [
            (x0 + sway * 0.34 + rng.range(-0.025, 0.025)).clamp(0.05, 0.95),
            y0 + height * rng.range(0.50, 0.62),
        ];
        let p2 = [
            (x0 + sway).clamp(0.03, 0.97),
            (y0 + height).clamp(0.35, 0.97),
        ];
        let is_back = i % 2 == 0;
        let warm = rng.f32();
        blades.push(Blade {
            p0,
            p1,
            p2,
            r0: rng.range(0.0062, 0.0108),
            dark: lerp3(root_ao, grass_dark, if is_back { 0.48 } else { 0.85 }),
            light: lerp3(grass_mid, grass_light, warm * if is_back { 0.45 } else { 0.95 }),
            straw_start: rng.range(0.62, 0.88),
            straw_col: lerp3(straw_a, straw_b, rng.f32()),
            h_base: if is_back { 0.34 } else { 0.54 } + rng.range(-0.04, 0.08),
            seed: 0x68A5_1000 + i as u64 * 37,
        });
    }

    // Draw back blades first, then stems/flowers tucked organically, then front blades.
    for (idx, b) in blades.iter().enumerate() {
        if idx % 2 == 0 {
            canvas.draw_curve(b.p0, b.p1, b.p2, b.r0, 0.0007, 12, |u, v, t, across| {
                let abs_a = across.abs();
                // Folded V-keel central crease so blades catch directional sunlight.
                let keel = (1.0 - abs_a).clamp(0.0, 1.0);
                let grain = tile_fbm(u, v, 24, 2, b.seed);
                let root = smoothstep(0.0, 0.14, t);
                let straw_k = smoothstep(b.straw_start, 0.99, t);
                let mut rgb = lerp3(b.dark, b.light, clamp01(t * 0.78 + (grain - 0.5) * 0.16));
                rgb = lerp3(root_ao, rgb, root);
                rgb = lerp3(rgb, b.straw_col, straw_k * 0.88);
                let h = clamp01(b.h_base + abs_a * 0.09 - keel * 0.04 + t * 0.05);
                (rgb, h)
            });
        }
    }

    // 6 delicate wildflowers (pale cream/white petals with muted ochre button centers).
    let flower_specs: [(f32, f32, f32, u64); 6] = [
        (0.24, 0.52, 0.022, 0xF101),
        (0.36, 0.70, 0.025, 0xF102),
        (0.47, 0.58, 0.021, 0xF103),
        (0.58, 0.76, 0.024, 0xF104),
        (0.69, 0.49, 0.020, 0xF105),
        (0.76, 0.65, 0.022, 0xF106),
    ];
    for &(fx, fy, radius, fseed) in &flower_specs {
        let mut fr = Rng::new(fseed);
        let root_x = (fx + fr.range(-0.04, 0.04)).clamp(0.16, 0.84);
        let mid_x = lerp(root_x, fx, 0.5) + fr.range(-0.03, 0.03);
        canvas.draw_curve(
            [root_x, 0.0],
            [mid_x, fy * 0.52],
            [fx, fy],
            0.0034,
            0.0016,
            10,
            |_, _, t, across| {
                let cyl = (1.0 - across * across).max(0.0).sqrt();
                let rgb = lerp3(grass_dark, grass_mid, clamp01(t * 0.75 + 0.15));
                (rgb, clamp01(0.48 + cyl * 0.08))
            },
        );

        let petals = 6usize;
        let rot0 = fr.range(0.0, TAU);
        for pi in 0..petals {
            let ang = rot0 + pi as f32 * (TAU / petals as f32) + fr.range(-0.10, 0.10);
            let px1 = fx + ang.cos() * radius * 0.36;
            let py1 = fy + ang.sin() * radius * 0.36;
            let px2 = fx + ang.cos() * radius;
            let py2 = fy + ang.sin() * radius;
            let pmid = [lerp(px1, px2, 0.5), lerp(py1, py2, 0.5)];
            canvas.draw_curve(
                [px1, py1],
                pmid,
                [px2, py2],
                radius * 0.25,
                radius * 0.18,
                3,
                |_, _, t, across| {
                    let dome = (1.0 - across * across).max(0.0).sqrt();
                    let rgb = lerp3(petal_a, petal_b, clamp01(t * 0.65 + dome * 0.35));
                    (rgb, clamp01(0.68 + dome * 0.08 + t * 0.04))
                },
            );
        }

        // Muted ochre center disc.
        let cr = radius * 0.34;
        canvas.blit_bbox(fx - cr - 0.005, fy - cr - 0.005, fx + cr + 0.005, fy + cr + 0.005, |u, v| {
            let dx = u - fx;
            let dy = v - fy;
            let d = (dx * dx + dy * dy).sqrt();
            let cov = smoothstep(AA_WIDTH, -AA_WIDTH, d - cr);
            if cov <= 1e-4 {
                return (0.0, flower_center, 0.72);
            }
            let dome = (1.0 - (d / cr).min(1.0).powi(2)).max(0.0).sqrt();
            let speck = tile_value_noise(u, v, 128, fseed.wrapping_add(9));
            let rgb = mul3(flower_center, 0.85 + dome * 0.22 + (speck - 0.5) * 0.16);
            (cov, rgb, clamp01(0.72 + dome * 0.10))
        });
    }

    for (idx, b) in blades.iter().enumerate() {
        if idx % 2 == 1 {
            canvas.draw_curve(b.p0, b.p1, b.p2, b.r0, 0.0007, 12, |u, v, t, across| {
                let abs_a = across.abs();
                let keel = (1.0 - abs_a).clamp(0.0, 1.0);
                let grain = tile_fbm(u, v, 24, 2, b.seed);
                let root = smoothstep(0.0, 0.14, t);
                let straw_k = smoothstep(b.straw_start, 0.99, t);
                let mut rgb = lerp3(b.dark, b.light, clamp01(t * 0.78 + (grain - 0.5) * 0.16));
                rgb = lerp3(root_ao, rgb, root);
                rgb = lerp3(rgb, b.straw_col, straw_k * 0.90);
                let h = clamp01(b.h_base + abs_a * 0.09 - keel * 0.04 + t * 0.05);
                (rgb, h)
            });
        }
    }

    canvas.finalize(2.8)
}

/// Draws a velvety cylindrical cattail (`Typha`) seed head plus slender dry male flower spike.
fn draw_cattail_head(
    canvas: &mut Canvas,
    base: [f32; 2],
    angle: f32,
    head_len: f32,
    radius: f32,
    spike_len: f32,
    seed: u64,
) {
    let dark_velvet = hex(0x362214);
    let mid_velvet = hex(0x49301D);
    let warm_velvet = hex(0x5C3E27);
    let russet_sheen = hex(0x6C4A2F);
    let spike_col = hex(0x786942);

    let dir = [angle.cos(), angle.sin()];
    let perp = [-dir[1], dir[0]];
    let tip = [base[0] + dir[0] * head_len, base[1] + dir[1] * head_len];

    // Slender dry upper male spike rising cleanly from the top of the brown cylinder.
    let spike_end = [tip[0] + dir[0] * spike_len, tip[1] + dir[1] * spike_len];
    let spike_mid = [lerp(tip[0], spike_end[0], 0.5) + perp[0] * 0.002, lerp(tip[1], spike_end[1], 0.5) + perp[1] * 0.002];
    canvas.draw_curve(tip, spike_mid, spike_end, 0.0038, 0.0011, 5, |u, v, t, across| {
        let grain = tile_value_noise(u, v, 96, seed ^ 0x5512);
        let rgb = mul3(spike_col, 0.85 + (grain - 0.5) * 0.22 - across.abs() * 0.14 + t * 0.08);
        (rgb, clamp01(0.56 + (1.0 - across.abs()) * 0.08))
    });

    // Plump velvety cylindrical head with subtle organic rounding at both ends.
    let pad = radius + 0.012;
    let u0 = base[0].min(tip[0]) - pad;
    let u1 = base[0].max(tip[0]) + pad;
    let v0 = base[1].min(tip[1]) - pad;
    let v1 = base[1].max(tip[1]) + pad;

    canvas.blit_bbox(u0, v0, u1, v1, |u, v| {
        let rx = u - base[0];
        let ry = v - base[1];
        let along = rx * dir[0] + ry * dir[1];
        let across = rx * perp[0] + ry * perp[1];
        let t = (along / head_len).clamp(0.0, 1.0);
        // Very slight barrel rounding and natural organic irregularity.
        let wob = (tile_fbm(u, v, 18, 2, seed) - 0.5) * 0.0024;
        let end_round = 1.0 - (1.0 - smoothstep(0.0, 0.11, t)) * 0.18 - smoothstep(0.89, 1.0, t) * 0.18;
        let local_r = radius * end_round + wob;
        let clamped_along = along.clamp(radius * 0.65, head_len - radius * 0.65);
        let dx = along - clamped_along;
        let d = (dx * dx + across * across).sqrt();
        let cov = smoothstep(AA_WIDTH, -AA_WIDTH, d - local_r);
        if cov <= 1e-4 {
            return (0.0, mid_velvet, 0.66);
        }

        let r_norm = (across.abs() / local_r.max(1e-4)).clamp(0.0, 1.0);
        let cyl = (1.0 - r_norm * r_norm).max(0.0).sqrt();
        let velvet = tile_value_noise(u, v, 140, seed.wrapping_add(5));
        let macro_v = tile_fbm(u, v, 20, 3, seed.wrapping_add(23));
        // Sunlit warm ridge along one cylindrical side.
        let side_lit = clamp01(0.55 - (across / local_r.max(1e-4)) * 0.34);
        let mut rgb = lerp3(dark_velvet, mid_velvet, clamp01(cyl * 0.72 + side_lit * 0.28));
        rgb = lerp3(rgb, warm_velvet, clamp01(cyl * side_lit * 0.85 + (macro_v - 0.5) * 0.22));
        rgb = lerp3(rgb, russet_sheen, smoothstep(0.68, 0.96, cyl * side_lit) * 0.45);
        rgb = mul3(rgb, 0.90 + velvet * 0.20);

        let h = clamp01(0.50 + cyl * 0.30 + (velvet - 0.5) * 0.055 + (macro_v - 0.5) * 0.03);
        (cov, rgb, h)
    });
}

/// Layer 5: Riverbank Reeds & Cattails (`Schilf`: ~30 tall slender stalks + 6 brown cattail heads).
fn layer_riverbank_reeds() -> PbrTexture {
    let root_wet = hex(0x283519);
    let reed_dark = hex(0x3D4E28);
    let reed_mid = hex(0x4B5A2E);
    let reed_light = hex(0x586634);
    let dry_tip = hex(0x6D693D);

    let mut canvas = Canvas::new(reed_mid, 0.44);
    let mut rng = Rng::new(0x5C1F_2026_0006);

    // 24 tall slender sword-like reed blades + 6 stiff cattail stems = 30 stalks total.
    let draw_reed = |canvas: &mut Canvas,
                     p0: [f32; 2],
                     p1: [f32; 2],
                     p2: [f32; 2],
                     r0: f32,
                     dark: [f32; 3],
                     light: [f32; 3],
                     dry_start: f32,
                     h_base: f32,
                     seed: u64| {
        canvas.draw_curve(p0, p1, p2, r0, 0.0010, 14, |u, v, t, across| {
            let abs_a = across.abs();
            let grain = tile_fbm(u, v, 20, 2, seed);
            let root = smoothstep(0.0, 0.16, t);
            let dry = smoothstep(dry_start, 1.0, t);
            let mut rgb = lerp3(dark, light, clamp01(t * 0.72 + (grain - 0.5) * 0.16));
            rgb = lerp3(root_wet, rgb, root);
            rgb = lerp3(rgb, dry_tip, dry * 0.72);
            let h = clamp01(h_base + abs_a * 0.08 + (1.0 - abs_a) * 0.02 + t * 0.04);
            (rgb, h)
        });
    };

    // Pass 1: Back reed blades (14 blades).
    for i in 0..14usize {
        let x0 = lerp(0.14, 0.86, (i as f32 + rng.range(0.1, 0.9)) / 14.0);
        let y0 = rng.range(-0.005, 0.035);
        let h = rng.range(0.46, 0.94);
        let lean = rng.range(-0.11, 0.11) + (x0 - 0.5) * 0.14;
        let p0 = [x0, y0];
        let p1 = [(x0 + lean * 0.25).clamp(0.09, 0.91), y0 + h * 0.62];
        let p2 = [(x0 + lean).clamp(0.05, 0.95), (y0 + h).clamp(0.45, 0.97)];
        let dry_s = if i % 3 == 0 { rng.range(0.74, 0.90) } else { 1.05 };
        draw_reed(
            &mut canvas,
            p0,
            p1,
            p2,
            rng.range(0.0080, 0.0122),
            lerp3(root_wet, reed_dark, 0.72),
            lerp3(reed_dark, reed_mid, rng.range(0.45, 0.95)),
            dry_s,
            0.35 + rng.range(-0.03, 0.06),
            0x5C1F_100 + i as u64 * 29,
        );
    }

    // Pass 2: 6 stiff vertical/slightly-leaning cattail stems + dark velvety brown cylindrical heads.
    let cattails: [(f32, f32, f32, f32, f32); 6] = [
        (0.22, 0.05, 0.62, 0.132, 0.019),
        (0.34, -0.03, 0.71, 0.148, 0.022),
        (0.46, 0.02, 0.66, 0.138, 0.020),
        (0.56, -0.02, 0.73, 0.150, 0.022),
        (0.67, 0.04, 0.59, 0.125, 0.019),
        (0.78, -0.04, 0.69, 0.140, 0.020),
    ];
    for (ci, &(x0, lean, head_v0, head_len, head_r)) in cattails.iter().enumerate() {
        let head_base = [(x0 + lean * 0.75).clamp(0.14, 0.86), head_v0];
        let mid = [x0 + lean * 0.25, head_v0 * 0.56];
        canvas.draw_curve(
            [x0, 0.0],
            mid,
            head_base,
            0.0058,
            0.0044,
            12,
            |u, v, t, across| {
                let cyl = (1.0 - across * across).max(0.0).sqrt();
                let grain = tile_value_noise(u, v, 64, 0x5C1F_700 + ci as u64 * 11);
                let root = smoothstep(0.0, 0.15, t);
                let rgb = lerp3(
                    root_wet,
                    lerp3(reed_dark, reed_mid, clamp01(0.45 + cyl * 0.45 + (grain - 0.5) * 0.16)),
                    root,
                );
                (rgb, clamp01(0.46 + cyl * 0.11))
            },
        );
        let head_ang = PI * 0.5 - lean * 1.15;
        let spike_len = rng.range(0.052, 0.072);
        draw_cattail_head(
            &mut canvas,
            head_base,
            head_ang,
            head_len,
            head_r,
            spike_len,
            0xCA77_2000 + ci as u64 * 53,
        );
    }

    // Pass 3: Front arching reed blades intertwined slightly in front of cattail stalks (10 blades).
    for i in 0..10usize {
        let x0 = lerp(0.16, 0.84, (i as f32 + rng.range(0.15, 0.85)) / 10.0);
        let y0 = rng.range(-0.005, 0.030);
        let h = rng.range(0.45, 0.86);
        let lean = rng.range(-0.14, 0.14) + (x0 - 0.5) * 0.16;
        let p0 = [x0, y0];
        let p1 = [(x0 + lean * 0.28).clamp(0.08, 0.92), y0 + h * 0.58];
        let p2 = [(x0 + lean).clamp(0.05, 0.95), (y0 + h).clamp(0.45, 0.94)];
        let dry_s = if i % 2 == 0 { rng.range(0.76, 0.93) } else { 1.05 };
        draw_reed(
            &mut canvas,
            p0,
            p1,
            p2,
            rng.range(0.0085, 0.0132),
            reed_dark,
            reed_light,
            dry_s,
            0.54 + rng.range(-0.04, 0.08),
            0x5C1F_300 + i as u64 * 41,
        );
    }

    canvas.finalize(3.2)
}

/// Layer 6: Seamless Rough Oak / Pine Bark (deep vertical fissures, rugged plates, subtle moss).
fn layer_oak_bark() -> PbrTexture {
    let fissure_col = hex(0x1C1712);
    let bark_deep = hex(0x2D261F);
    let bark_mid = hex(0x3A3229);
    let bark_ridge = hex(0x564A3E);
    let bark_dust = hex(0x62574B);
    let moss_dark = hex(0x2E3C20);
    let moss_light = hex(0x41502B);

    let mut albedo = vec![0u8; PIXELS * 4];
    let mut heights = vec![0.0f32; PIXELS];

    albedo
        .par_chunks_mut(TEX_SIZE * 4)
        .zip(heights.par_chunks_mut(TEX_SIZE))
        .enumerate()
        .for_each(|(y, (row_a, row_h))| {
            let v = (y as f32 + 0.5) / TEX_F;
            for x in 0..TEX_SIZE {
                let u = (x as f32 + 0.5) / TEX_F;

                // Seamless domain warp bending vertical fissures organically.
                let warp_u = (tile_fbm_xy(u, v, 4, 2, 3, 0xB4A1) - 0.5) * 0.082
                    + (tile_fbm_xy(u, v, 10, 4, 2, 0xB4A2) - 0.5) * 0.024;
                let warp_v = (tile_fbm_xy(u, v, 3, 5, 3, 0xB4A3) - 0.5) * 0.038;
                let wu = (u + warp_u).rem_euclid(1.0);
                let wv = (v + warp_v).rem_euclid(1.0);

                // Tall vertical Voronoi bark plates at two scales.
                let (e1, c1) = tile_voronoi_xy(wu, wv, 10, 3, 0xB4B1);
                let (e2, c2) = tile_voronoi_xy(wu, wv, 20, 6, 0xB4B2);
                let (_, fine_edge, _) = tile_voronoi(wu, wv, 44, 0xB4B3);

                let plate1 = smoothstep(0.02, 0.25, e1);
                let plate2 = smoothstep(0.03, 0.22, e2);
                let micro_flake = smoothstep(0.05, 0.30, fine_edge);

                // Transverse horizontal cracks breaking plates into chunky oak/pine bark scales.
                let cross = smoothstep(0.16, 0.44, tile_fbm_xy(wu, wv, 9, 24, 2, 0xB4C1));
                let fiber = tile_fbm_xy(wu, wv, 64, 12, 3, 0xB4C2);
                let coarse = tile_fbm(u, v, 12, 4, 0xB4C3);

                let base_ridge = (plate1 * 0.64 + plate2 * 0.28 + 0.08) * (0.76 + 0.24 * cross);
                let plate_var = (c1 - 0.5) * 0.16 + (c2 - 0.5) * 0.08;
                let h = clamp01(
                    base_ridge.powf(1.32) * (0.86 + 0.14 * micro_flake)
                        + plate_var * plate1
                        + (fiber - 0.5) * 0.11
                        + (coarse - 0.5) * 0.06,
                );

                let mut rgb = if h < 0.28 {
                    lerp3(fissure_col, bark_deep, h / 0.28)
                } else if h < 0.62 {
                    lerp3(bark_deep, bark_mid, (h - 0.28) / 0.34)
                } else {
                    lerp3(bark_mid, bark_ridge, (h - 0.62) / 0.38)
                };

                // Slight cool/warm plate tint and subtle dry weathered dust on highest ridge crowns.
                rgb = mul3(rgb, 0.91 + c1 * 0.18 + (fiber - 0.5) * 0.10);
                let dust = smoothstep(0.76, 0.95, h) * smoothstep(0.45, 0.78, coarse);
                rgb = lerp3(rgb, bark_dust, dust * 0.42);

                // Subtle muted moss flecks strictly inside deep vertical crevices.
                let moss_patch = smoothstep(0.56, 0.80, tile_fbm(u, v, 5, 3, 0xB4D1));
                let moss_speck = tile_value_noise(u, v, 36, 0xB4D2);
                let moss_mask = (1.0 - smoothstep(0.10, 0.36, h))
                    * moss_patch
                    * smoothstep(0.32, 0.75, moss_speck)
                    * 0.56;
                let moss_col = lerp3(moss_dark, moss_light, moss_speck);
                rgb = lerp3(rgb, moss_col, moss_mask);

                let o = x * 4;
                row_a[o] = clamp_u8(rgb[0]);
                row_a[o + 1] = clamp_u8(rgb[1]);
                row_a[o + 2] = clamp_u8(rgb[2]);
                row_a[o + 3] = 235;
                row_h[x] = h;
            }
        });

    let normal = height_to_normal_rgba(&heights, TEX_U32, TEX_U32, 6.5);
    PbrTexture {
        width: TEX_U32,
        height: TEX_U32,
        albedo,
        normal,
    }
}

#[derive(Clone, Copy)]
struct Lenticel {
    u: f32,
    v: f32,
    half_len: f32,
    half_thick: f32,
    tilt: f32,
    darkness: f32,
    seed: u64,
}

#[derive(Clone, Copy)]
struct BirchKnot {
    u: f32,
    v: f32,
    rx: f32,
    ry: f32,
    seed: u64,
}

/// Layer 7: Seamless Silver Birch Bark (creamy papery off-white with dark horizontal lenticels & knots).
fn layer_birch_bark() -> PbrTexture {
    let paper_low = hex(0xCEC9BF);
    let paper_high = hex(0xE2DDD3);
    let peel_tint = hex(0xC9BFB0);
    let weather_gray = hex(0xA6A198);
    let lenticel_dark = hex(0x282522);
    let lenticel_soft = hex(0x4A453F);
    let knot_core = hex(0x1E1B18);
    let knot_rim = hex(0x635D55);

    const BANDS: usize = 32;
    let mut rng = Rng::new(0xB18C_2026_0007);
    let mut lenticels: Vec<Lenticel> = Vec::with_capacity(240);
    let mut buckets: Vec<Vec<usize>> = vec![Vec::new(); BANDS];

    for i in 0..240usize {
        let is_wide = i >= 192;
        let l = Lenticel {
            u: rng.f32(),
            v: rng.f32(),
            half_len: if is_wide {
                rng.range(0.062, 0.145)
            } else {
                rng.range(0.016, 0.066)
            },
            half_thick: if is_wide {
                rng.range(0.0030, 0.0068)
            } else {
                rng.range(0.0014, 0.0036)
            },
            tilt: rng.range(-0.030, 0.030),
            darkness: rng.range(0.72, 1.0),
            seed: 0xB18C_1000 + i as u64 * 29,
        };
        let v_pad = l.half_thick + l.half_len * l.tilt.abs() + 0.006;
        let b0 = ((l.v - v_pad) * BANDS as f32).floor() as i32;
        let b1 = ((l.v + v_pad) * BANDS as f32).floor() as i32;
        let span = (b1 - b0 + 1).min(BANDS as i32);
        for k in 0..span {
            let bi = (b0 + k).rem_euclid(BANDS as i32) as usize;
            buckets[bi].push(i);
        }
        lenticels.push(l);
    }

    // Well-spaced signature diamond birch knots ("eyes"), wrapped seamlessly across `[0,1)^2`.
    let knots = [
        BirchKnot { u: 0.18 + rng.range(-0.03, 0.03), v: 0.14 + rng.range(-0.03, 0.03), rx: 0.058, ry: 0.028, seed: 0xB18C_701 },
        BirchKnot { u: 0.72 + rng.range(-0.03, 0.03), v: 0.30 + rng.range(-0.03, 0.03), rx: 0.066, ry: 0.030, seed: 0xB18C_702 },
        BirchKnot { u: 0.43 + rng.range(-0.03, 0.03), v: 0.54 + rng.range(-0.03, 0.03), rx: 0.052, ry: 0.025, seed: 0xB18C_703 },
        BirchKnot { u: 0.86 + rng.range(-0.03, 0.03), v: 0.73 + rng.range(-0.03, 0.03), rx: 0.060, ry: 0.028, seed: 0xB18C_704 },
        BirchKnot { u: 0.27 + rng.range(-0.03, 0.03), v: 0.87 + rng.range(-0.03, 0.03), rx: 0.050, ry: 0.024, seed: 0xB18C_705 },
    ];

    let mut albedo = vec![0u8; PIXELS * 4];
    let mut heights = vec![0.0f32; PIXELS];

    albedo
        .par_chunks_mut(TEX_SIZE * 4)
        .zip(heights.par_chunks_mut(TEX_SIZE))
        .enumerate()
        .for_each(|(y, (row_a, row_h))| {
            let v = (y as f32 + 0.5) / TEX_F;
            let bi = ((v * BANDS as f32).floor() as usize).min(BANDS - 1);
            let row_lenticels = &buckets[bi];

            for x in 0..TEX_SIZE {
                let u = (x as f32 + 0.5) / TEX_F;

                // Subtle horizontal papery stripping and broad faint weathered gray patches.
                let strip = tile_fbm_xy(u, v, 3, 22, 4, 0xB18C_01);
                let fine = tile_fbm_xy(u, v, 18, 52, 3, 0xB18C_02);
                let weather = tile_fbm(u, v, 4, 4, 0xB18C_03);
                let peel_band = tile_noise_xy(u, v, 2, 16, 0xB18C_04);
                let peel_lip = smoothstep(0.68, 0.73, peel_band) * (1.0 - smoothstep(0.73, 0.80, peel_band));
                let under_peel = smoothstep(0.72, 0.76, peel_band) * (1.0 - smoothstep(0.76, 0.86, peel_band));

                let mut rgb = lerp3(paper_low, paper_high, clamp01(strip * 0.70 + fine * 0.30));
                rgb = lerp3(rgb, weather_gray, smoothstep(0.58, 0.84, weather) * 0.42);
                rgb = lerp3(rgb, peel_tint, under_peel * 0.48);

                let mut h = 0.64 + (strip - 0.5) * 0.08 + (fine - 0.5) * 0.05 + peel_lip * 0.08 - under_peel * 0.05;

                // Scattered periodic horizontal dark charcoal lenticel streaks.
                let edge_jit = tile_value_noise(u, v, 64, 0xB18C_22) - 0.5;
                let mut l_mask = 0.0f32;
                let mut l_rim = 0.0f32;
                let mut l_shade = 0.0f32;
                for &li in row_lenticels {
                    let l = &lenticels[li];
                    let du = wrap_delta(u, l.u);
                    if du.abs() > l.half_len {
                        continue;
                    }
                    let dv = wrap_delta(v, l.v) - du * l.tilt;
                    let nu = (du / l.half_len).clamp(-1.0, 1.0);
                    let taper = (1.0 - nu * nu).max(0.0).sqrt();
                    let local_t = l.half_thick * taper * (0.85 + edge_jit * 0.35);
                    if local_t <= 1e-5 {
                        continue;
                    }
                    let dist = dv.abs() - local_t;
                    let m = smoothstep(0.0014, -0.0010, dist) * l.darkness;
                    if m > l_mask {
                        l_mask = m;
                        let flake = tile_value_noise(u, v, 96, l.seed);
                        l_shade = clamp01(0.20 + flake * 0.60 + (dv.abs() / local_t.max(1e-4)) * 0.35);
                    }
                    let rim = smoothstep(0.0032, 0.0010, dist) * (1.0 - smoothstep(0.0010, -0.0005, dist));
                    if rim > l_rim {
                        l_rim = rim;
                    }
                }
                if l_mask > 0.001 {
                    let lc = lerp3(lenticel_dark, lenticel_soft, l_shade);
                    rgb = lerp3(rgb, lc, l_mask);
                    h -= l_mask * 0.24;
                }
                h += l_rim * 0.04;

                // Signature craggy diamond birch knots with subtle raised pale cracked brows.
                for kn in &knots {
                    let du = wrap_delta(u, kn.u);
                    let dv = wrap_delta(v, kn.v);
                    if du.abs() > kn.rx * 1.45 || dv.abs() > kn.ry * 1.95 {
                        continue;
                    }
                    let warp = (tile_fbm(u, v, 16, 3, kn.seed) - 0.5) * 0.26;
                    let crag = tile_value_noise(u, v, 64, kn.seed.wrapping_add(7));
                    let d = (du / kn.rx).abs() + (dv / kn.ry).abs() + warp;
                    let core = smoothstep(0.95, 0.55, d);
                    let brow = smoothstep(1.32, 0.92, d) * (1.0 - core);
                    if brow > 0.001 {
                        rgb = lerp3(rgb, knot_rim, brow * (0.45 + 0.35 * crag));
                        h += brow * (0.10 + (crag - 0.5) * 0.06);
                    }
                    if core > 0.001 {
                        let kc = lerp3(knot_core, lenticel_soft, crag * 0.55);
                        rgb = lerp3(rgb, kc, core);
                        h -= core * (0.34 + (crag - 0.5) * 0.14);
                    }
                }

                let o = x * 4;
                row_a[o] = clamp_u8(rgb[0]);
                row_a[o + 1] = clamp_u8(rgb[1]);
                row_a[o + 2] = clamp_u8(rgb[2]);
                row_a[o + 3] = 235;
                row_h[x] = clamp01(h);
            }
        });

    let normal = height_to_normal_rgba(&heights, TEX_U32, TEX_U32, 4.5);
    PbrTexture {
        width: TEX_U32,
        height: TEX_U32,
        albedo,
        normal,
    }
}

/// Generates 8 procedural 512x512 RGBA8 PBR foliage and bark textures:
/// 0. Oak Leaf Cluster Branch (alpha-cutout)
/// 1. Beech / Birch Leaf Cluster Branch (alpha-cutout)
/// 2. Spruce / Pine Needle Bough (alpha-cutout)
/// 3. Hedgerow / Forest Shrub Branch (alpha-cutout)
/// 4. Meadow Grass & Wildflower Clump (alpha-cutout)
/// 5. Riverbank Reeds & Cattails (alpha-cutout)
/// 6. Rough Oak / Pine Bark (seamless tileable, alpha = 235)
/// 7. Silver Birch Bark (seamless tileable, alpha = 235)
pub fn generate_foliage_textures() -> Vec<PbrTexture> {
    (0usize..8)
        .into_par_iter()
        .map(|idx| match idx {
            0 => layer_oak_branch(),
            1 => layer_beech_branch(),
            2 => layer_spruce_bough(),
            3 => layer_hedgerow_branch(),
            4 => layer_meadow_grass(),
            5 => layer_riverbank_reeds(),
            6 => layer_oak_bark(),
            7 => layer_birch_bark(),
            _ => unreachable!(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn foliage_textures_dimensions_and_cutout_alpha() {
        let textures = generate_foliage_textures();
        assert_eq!(textures.len(), 8);

        let expected_len = 512 * 512 * 4;
        for (idx, tex) in textures.iter().enumerate() {
            assert_eq!(tex.width, 512, "layer {idx} width");
            assert_eq!(tex.height, 512, "layer {idx} height");
            assert_eq!(tex.albedo.len(), expected_len, "layer {idx} albedo bytes");
            assert_eq!(tex.normal.len(), expected_len, "layer {idx} normal bytes");

            if idx <= 5 {
                let mut has_transparent = false;
                let mut has_opaque = false;
                for px in tex.albedo.chunks_exact(4) {
                    if px[3] == 0 {
                        has_transparent = true;
                    } else if px[3] == 255 {
                        has_opaque = true;
                    }
                    if has_transparent && has_opaque {
                        break;
                    }
                }
                assert!(has_transparent, "cutout layer {idx} must have alpha == 0 pixels");
                assert!(has_opaque, "cutout layer {idx} must have alpha == 255 pixels");
            } else {
                assert!(
                    tex.albedo.chunks_exact(4).all(|px| px[3] == 235),
                    "bark layer {idx} must have matte alpha == 235"
                );
            }
        }
    }
}
