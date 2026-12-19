// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 EggFine. https://github.com/EggFine/neocraft-skin-render
//
// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at
// https://mozilla.org/MPL/2.0/.

//! Perspective-projected 3D software triangle rasterizer
//! with 4x Rotated-Grid Supersampling (`RGSS 4x`) and premultiplied-alpha resolve.

use image::RgbaImage;

use crate::elytra::default_elytra_texture;
use crate::mesh3d::{Quad3d, TextureSlot, build_player_quads_into};
use crate::projection::{CameraProjection, expand_dirty, project_quads, rasterize_contact_shadow};
use crate::resolve::{resolve_samples, resolve_samples_cropped};
use crate::scratch::{ChannelOrder, CroppedFrame, RasterScratch, ScreenVert};
use crate::types::Player3dParams;

/// 4x Rotated-Grid Supersampling offsets within each physical pixel `[0, 1)^2`.
/// Evenly stratifies both X and Y axes (`1/8, 3/8, 5/8, 7/8`) for shallow edge angles.
const RGSS_OFFSETS: [(f32, f32); 4] = [
    (0.125, 0.375),
    (0.625, 0.125),
    (0.875, 0.625),
    (0.375, 0.875),
];

#[inline]
fn edge_fn(ax: f32, ay: f32, bx: f32, by: f32, px: f32, py: f32) -> f32 {
    (bx - ax) * (py - ay) - (by - ay) * (px - ax)
}

/// Exact rounded integer division by 255 for `0 <= x <= 65025`.
#[inline]
fn div_255_round(x: u32) -> u32 {
    (x + 128 + ((x + 128) >> 8)) >> 8
}

/// Straight-alpha `src` over premultiplied-alpha `dst` (returns premultiplied RGBA).
#[inline]
fn blend_straight_over_premul(dst: [u8; 4], src: [u8; 4]) -> [u8; 4] {
    let sa = src[3] as u32;
    if sa == 0 {
        return dst;
    }
    if sa == 255 {
        return src;
    }
    let spr = div_255_round(src[0] as u32 * sa);
    let spg = div_255_round(src[1] as u32 * sa);
    let spb = div_255_round(src[2] as u32 * sa);
    let inv_sa = 255 - sa;
    let out_a = (sa + div_255_round(dst[3] as u32 * inv_sa)).min(255);
    let out_r = (spr + div_255_round(dst[0] as u32 * inv_sa)).min(out_a);
    let out_g = (spg + div_255_round(dst[1] as u32 * inv_sa)).min(out_a);
    let out_b = (spb + div_255_round(dst[2] as u32 * inv_sa)).min(out_a);
    [out_r as u8, out_g as u8, out_b as u8, out_a as u8]
}

#[inline]
fn shade_rgba(raw: [u8; 4], shade_q12: u32) -> [u8; 4] {
    [
        ((raw[0] as u32 * shade_q12 + 2048) >> 12).min(255) as u8,
        ((raw[1] as u32 * shade_q12 + 2048) >> 12).min(255) as u8,
        ((raw[2] as u32 * shade_q12 + 2048) >> 12).min(255) as u8,
        raw[3],
    ]
}

#[inline]
fn sample_pixel(tex_pixels: &[[u8; 4]], tex_w: usize, tx: u32, ty: u32) -> [u8; 4] {
    tex_pixels
        .get((ty as usize) * tex_w + (tx as usize))
        .copied()
        .unwrap_or([0, 0, 0, 0])
}

#[inline]
fn min_max4(v: [f32; 4]) -> (f32, f32) {
    (
        v[0].min(v[1]).min(v[2]).min(v[3]),
        v[0].max(v[1]).max(v[2]).max(v[3]),
    )
}

struct RasterTarget<'a> {
    samples: &'a mut [[[u8; 4]; 4]],
    inv_z: &'a mut [[f32; 4]],
    dirty: &'a mut (u32, u32, u32, u32),
    buf_w: u32,
    buf_h: u32,
}

struct TriSetup {
    a: ScreenVert,
    b: ScreenVert,
    c: ScreenVert,
    inv_area: f32,
    min_x: i32,
    max_x: i32,
    min_y: i32,
    max_y: i32,
    rx: u32,
    ry: u32,
    rwf: f32,
    rhf: f32,
    max_u: f32,
    max_v: f32,
    max_tx: u32,
    max_ty: u32,
    dw0_dx: f32,
    dw1_dx: f32,
    dw2_dx: f32,
    inv_dw0_dx: f32,
    inv_dw1_dx: f32,
    inv_dw2_dx: f32,
    tol0: f32,
    tol1: f32,
    tol2: f32,
    thr0: f32,
    thr1: f32,
    thr2: f32,
    a_uz: f32,
    b_uz: f32,
    c_uz: f32,
    a_vz: f32,
    b_vz: f32,
    c_vz: f32,
    dq_dx: f32,
    dq_dy: f32,
    duz_dx: f32,
    duz_dy: f32,
    dvz_dx: f32,
    dvz_dy: f32,
    off0: [f32; 4],
    off1: [f32; 4],
    off2: [f32; 4],
    q_off: [f32; 4],
    uz_off: [f32; 4],
    vz_off: [f32; 4],
    min_off0: f32,
    min_off1: f32,
    min_off2: f32,
    min_q_off: f32,
    max_q_off: f32,
    q_center_off: f32,
    uz_center_off: f32,
    vz_center_off: f32,
    shade_q12: u32,
    outer_layer: bool,
}

fn prepare_tri_setup(
    v0: ScreenVert,
    v1: ScreenVert,
    v2: ScreenVert,
    tex: &RgbaImage,
    quad: Quad3d,
    buf_w: u32,
    buf_h: u32,
) -> Option<TriSetup> {
    let mut area = edge_fn(v0.sx, v0.sy, v1.sx, v1.sy, v2.sx, v2.sy);
    let (a, b, c) = if area < 0.0 {
        if !quad.double_sided {
            return None;
        }
        area = -area;
        (v0, v2, v1)
    } else {
        (v0, v1, v2)
    };
    if area < 1e-4 {
        return None;
    }

    let min_x = a.sx.min(b.sx).min(c.sx).floor().max(0.0) as i32;
    let max_x = a.sx.max(b.sx).max(c.sx).ceil().min(buf_w as f32 - 1.0) as i32;
    let min_y = a.sy.min(b.sy).min(c.sy).floor().max(0.0) as i32;
    let max_y = a.sy.max(b.sy).max(c.sy).ceil().min(buf_h as f32 - 1.0) as i32;
    if min_x > max_x || min_y > max_y {
        return None;
    }

    let (rx, ry, rw, rh) = quad.atlas;
    let (tex_w, tex_h) = (tex.width(), tex.height());
    if rw == 0 || rh == 0 || tex_w == 0 || tex_h == 0 {
        return None;
    }

    let inv_area = 1.0 / area;
    let (rwf, rhf) = (rw as f32, rh as f32);
    let (dw0_dx, dw0_dy) = (b.sy - c.sy, c.sx - b.sx);
    let (dw1_dx, dw1_dy) = (c.sy - a.sy, a.sx - c.sx);
    let (dw2_dx, dw2_dy) = (a.sy - b.sy, b.sx - a.sx);

    let tol0 = -1e-5 * (dw0_dx.abs() + dw0_dy.abs());
    let tol1 = -1e-5 * (dw1_dx.abs() + dw1_dy.abs());
    let tol2 = -1e-5 * (dw2_dx.abs() + dw2_dy.abs());

    let (a_uz, b_uz, c_uz) = (a.u_over_z * rwf, b.u_over_z * rwf, c.u_over_z * rwf);
    let (a_vz, b_vz, c_vz) = (a.v_over_z * rhf, b.v_over_z * rhf, c.v_over_z * rhf);

    let dq_dx = (dw0_dx * a.inv_z + dw1_dx * b.inv_z + dw2_dx * c.inv_z) * inv_area;
    let dq_dy = (dw0_dy * a.inv_z + dw1_dy * b.inv_z + dw2_dy * c.inv_z) * inv_area;
    let duz_dx = (dw0_dx * a_uz + dw1_dx * b_uz + dw2_dx * c_uz) * inv_area;
    let duz_dy = (dw0_dy * a_uz + dw1_dy * b_uz + dw2_dy * c_uz) * inv_area;
    let dvz_dx = (dw0_dx * a_vz + dw1_dx * b_vz + dw2_dx * c_vz) * inv_area;
    let dvz_dy = (dw0_dy * a_vz + dw1_dy * b_vz + dw2_dy * c_vz) * inv_area;

    let (mut off0, mut off1, mut off2) = ([0.0f32; 4], [0.0f32; 4], [0.0f32; 4]);
    let (mut q_off, mut uz_off, mut vz_off) = ([0.0f32; 4], [0.0f32; 4], [0.0f32; 4]);
    for s in 0..4 {
        let (ox, oy) = RGSS_OFFSETS[s];
        off0[s] = ox * dw0_dx + oy * dw0_dy;
        off1[s] = ox * dw1_dx + oy * dw1_dy;
        off2[s] = ox * dw2_dx + oy * dw2_dy;
        q_off[s] = ox * dq_dx + oy * dq_dy;
        uz_off[s] = ox * duz_dx + oy * duz_dy;
        vz_off[s] = ox * dvz_dx + oy * dvz_dy;
    }

    let (min_off0, max_off0) = min_max4(off0);
    let (min_off1, max_off1) = min_max4(off1);
    let (min_off2, max_off2) = min_max4(off2);
    let (min_q_off, max_q_off) = min_max4(q_off);

    Some(TriSetup {
        a,
        b,
        c,
        inv_area,
        min_x,
        max_x,
        min_y,
        max_y,
        rx,
        ry,
        rwf,
        rhf,
        max_u: rwf - 1e-4,
        max_v: rhf - 1e-4,
        max_tx: tex_w - 1,
        max_ty: tex_h - 1,
        dw0_dx,
        dw1_dx,
        dw2_dx,
        inv_dw0_dx: if dw0_dx != 0.0 { 1.0 / dw0_dx } else { 0.0 },
        inv_dw1_dx: if dw1_dx != 0.0 { 1.0 / dw1_dx } else { 0.0 },
        inv_dw2_dx: if dw2_dx != 0.0 { 1.0 / dw2_dx } else { 0.0 },
        tol0,
        tol1,
        tol2,
        thr0: tol0 - max_off0,
        thr1: tol1 - max_off1,
        thr2: tol2 - max_off2,
        a_uz,
        b_uz,
        c_uz,
        a_vz,
        b_vz,
        c_vz,
        dq_dx,
        dq_dy,
        duz_dx,
        duz_dy,
        dvz_dx,
        dvz_dy,
        off0,
        off1,
        off2,
        q_off,
        uz_off,
        vz_off,
        min_off0,
        min_off1,
        min_off2,
        min_q_off,
        max_q_off,
        q_center_off: 0.5 * (dq_dx + dq_dy),
        uz_center_off: 0.5 * (duz_dx + duz_dy),
        vz_center_off: 0.5 * (dvz_dx + dvz_dy),
        shade_q12: (quad.shade * 4096.0).round().max(0.0) as u32,
        outer_layer: quad.outer_layer,
    })
}

#[inline(always)]
fn try_shade_interior_pixel(
    s: &TriSetup,
    tex_pixels: &[[u8; 4]],
    tex_w: usize,
    attr: [f32; 3],
    pix_z: &mut [f32; 4],
    pix_c: &mut [[u8; 4]; 4],
) -> bool {
    let [q_px, uz_px, vz_px] = attr;
    let q_min = q_px + s.min_q_off;
    if q_min <= 1e-6 {
        return false;
    }
    let zc = 1.0 / (q_px + s.q_center_off);
    let uc = (uz_px + s.uz_center_off) * zc;
    let vc = (vz_px + s.vz_center_off) * zc;
    if !(uc >= 0.0 && uc < s.rwf && vc >= 0.0 && vc < s.rhf) {
        return false;
    }
    let du_num = 0.375 * ((s.duz_dx - uc * s.dq_dx).abs() + (s.duz_dy - uc * s.dq_dy).abs());
    let dv_num = 0.375 * ((s.dvz_dx - vc * s.dq_dx).abs() + (s.dvz_dy - vc * s.dq_dy).abs());
    let (u_idx, v_idx) = (uc as u32, vc as u32);
    let (frac_u, frac_v) = (uc - u_idx as f32, vc - v_idx as f32);
    if !(frac_u * q_min > du_num
        && (1.0 - frac_u) * q_min > du_num
        && frac_v * q_min > dv_num
        && (1.0 - frac_v) * q_min > dv_num)
    {
        return false;
    }

    let tx = (s.rx + u_idx).min(s.max_tx);
    let ty = (s.ry + v_idx).min(s.max_ty);
    let raw = sample_pixel(tex_pixels, tex_w, tx, ty);
    if raw[3] == 0 {
        return true;
    }
    let shaded = shade_rgba(raw, s.shade_q12);
    if raw[3] == 255 || !s.outer_layer {
        let opaque = [shaded[0], shaded[1], shaded[2], 255];
        let max_z = pix_z[0].max(pix_z[1]).max(pix_z[2]).max(pix_z[3]);
        if q_min >= max_z {
            *pix_z = [
                q_px + s.q_off[0],
                q_px + s.q_off[1],
                q_px + s.q_off[2],
                q_px + s.q_off[3],
            ];
            *pix_c = [opaque; 4];
        } else {
            for k in 0..4 {
                let qs = q_px + s.q_off[k];
                if qs >= pix_z[k] {
                    pix_z[k] = qs;
                    pix_c[k] = opaque;
                }
            }
        }
    } else {
        for k in 0..4 {
            let qs = q_px + s.q_off[k];
            if qs >= pix_z[k] {
                pix_c[k] = blend_straight_over_premul(pix_c[k], shaded);
            }
        }
    }
    true
}

#[inline(always)]
fn shade_pixel_subsamples(
    s: &TriSetup,
    tex_pixels: &[[u8; 4]],
    tex_w: usize,
    w: [f32; 3],
    attr: [f32; 3],
    pix_z: &mut [f32; 4],
    pix_c: &mut [[u8; 4]; 4],
) {
    let [w0, w1, w2] = w;
    let [q_px, uz_px, vz_px] = attr;
    for k in 0..4 {
        if w0 + s.off0[k] < s.tol0 || w1 + s.off1[k] < s.tol1 || w2 + s.off2[k] < s.tol2 {
            continue;
        }
        let qs = q_px + s.q_off[k];
        if qs <= 1e-6 || qs < pix_z[k] {
            continue;
        }
        let zs = 1.0 / qs;
        let uf = ((uz_px + s.uz_off[k]) * zs).clamp(0.0, s.max_u);
        let vf = ((vz_px + s.vz_off[k]) * zs).clamp(0.0, s.max_v);
        let tx = (s.rx + uf as u32).min(s.max_tx);
        let ty = (s.ry + vf as u32).min(s.max_ty);
        let raw = sample_pixel(tex_pixels, tex_w, tx, ty);
        if raw[3] == 0 {
            continue;
        }
        let shaded = shade_rgba(raw, s.shade_q12);
        if raw[3] == 255 || !s.outer_layer {
            pix_z[k] = qs;
            pix_c[k] = [shaded[0], shaded[1], shaded[2], 255];
        } else {
            pix_c[k] = blend_straight_over_premul(pix_c[k], shaded);
        }
    }
}

fn compute_row_span(s: &TriSetup, w0_row: f32, w1_row: f32, w2_row: f32) -> Option<(i32, i32)> {
    let max_span = (s.max_x - s.min_x) as f32;
    let mut t_lo = 0.0f32;
    let mut t_hi = max_span;

    for (dw_dx, inv_dw_dx, w_row, thr) in [
        (s.dw0_dx, s.inv_dw0_dx, w0_row, s.thr0),
        (s.dw1_dx, s.inv_dw1_dx, w1_row, s.thr1),
        (s.dw2_dx, s.inv_dw2_dx, w2_row, s.thr2),
    ] {
        if dw_dx > 0.0 {
            t_lo = t_lo.max((thr - w_row) * inv_dw_dx);
        } else if dw_dx < 0.0 {
            t_hi = t_hi.min((thr - w_row) * inv_dw_dx);
        } else if w_row < thr {
            return None;
        }
    }
    if t_lo > t_hi + 1e-4 {
        return None;
    }

    let span_start = (t_lo as i32 - 1).max(0);
    let span_end = (t_hi as i32 + 2).min(s.max_x - s.min_x);
    (span_start <= span_end).then_some((span_start, span_end))
}

fn rasterize_tri(
    target: &mut RasterTarget<'_>,
    v0: ScreenVert,
    v1: ScreenVert,
    v2: ScreenVert,
    tex: &RgbaImage,
    quad: Quad3d,
) {
    let Some(s) = prepare_tri_setup(v0, v1, v2, tex, quad, target.buf_w, target.buf_h) else {
        return;
    };
    let (tex_pixels, _) = tex.as_raw().as_chunks::<4>();
    let tex_w = tex.width() as usize;
    if tex_pixels.len() < tex_w.saturating_mul(tex.height() as usize) {
        return;
    }

    expand_dirty(
        target.dirty,
        s.min_x as u32,
        s.min_y as u32,
        s.max_x as u32,
        s.max_y as u32,
    );
    let min_xf = s.min_x as f32;
    let buf_w_usize = target.buf_w as usize;

    for py in s.min_y..=s.max_y {
        let fy = py as f32;
        let w0_row = edge_fn(s.b.sx, s.b.sy, s.c.sx, s.c.sy, min_xf, fy);
        let w1_row = edge_fn(s.c.sx, s.c.sy, s.a.sx, s.a.sy, min_xf, fy);
        let w2_row = edge_fn(s.a.sx, s.a.sy, s.b.sx, s.b.sy, min_xf, fy);

        let Some((span_start, span_end)) = compute_row_span(&s, w0_row, w1_row, w2_row) else {
            continue;
        };

        let start_dx = span_start as f32;
        let mut w0 = w0_row + start_dx * s.dw0_dx;
        let mut w1 = w1_row + start_dx * s.dw1_dx;
        let mut w2 = w2_row + start_dx * s.dw2_dx;
        let mut q_px = (w0 * s.a.inv_z + w1 * s.b.inv_z + w2 * s.c.inv_z) * s.inv_area;
        let mut uz_px = (w0 * s.a_uz + w1 * s.b_uz + w2 * s.c_uz) * s.inv_area;
        let mut vz_px = (w0 * s.a_vz + w1 * s.b_vz + w2 * s.c_vz) * s.inv_area;

        let row_off = (py as usize) * buf_w_usize;
        let px0 = row_off + (s.min_x + span_start) as usize;
        let px1 = row_off + (s.min_x + span_end) as usize;
        let z_slice = &mut target.inv_z[px0..=px1];
        let c_slice = &mut target.samples[px0..=px1];

        for (pix_z, pix_c) in z_slice.iter_mut().zip(c_slice.iter_mut()) {
            if w0 >= s.thr0 && w1 >= s.thr1 && w2 >= s.thr2 {
                let q_max = q_px + s.max_q_off;
                let min_z = pix_z[0].min(pix_z[1]).min(pix_z[2]).min(pix_z[3]);
                if q_max > 1e-6 && q_max >= min_z {
                    let all_inside = w0 + s.min_off0 >= s.tol0
                        && w1 + s.min_off1 >= s.tol1
                        && w2 + s.min_off2 >= s.tol2;
                    let handled_fast = all_inside
                        && try_shade_interior_pixel(
                            &s,
                            tex_pixels,
                            tex_w,
                            [q_px, uz_px, vz_px],
                            pix_z,
                            pix_c,
                        );
                    if !handled_fast {
                        shade_pixel_subsamples(
                            &s,
                            tex_pixels,
                            tex_w,
                            [w0, w1, w2],
                            [q_px, uz_px, vz_px],
                            pix_z,
                            pix_c,
                        );
                    }
                }
            }
            w0 += s.dw0_dx;
            w1 += s.dw1_dx;
            w2 += s.dw2_dx;
            q_px += s.dq_dx;
            uz_px += s.duz_dx;
            vz_px += s.dvz_dx;
        }
    }
}

pub(crate) fn rasterize_scene(
    params: &Player3dParams<'_>,
    scratch: &mut RasterScratch,
) -> (u32, u32) {
    let cam = CameraProjection::from_params(params);
    let (buf_w, buf_h) = (cam.buf_w, cam.buf_h);

    scratch.prepare(buf_w, buf_h);
    build_player_quads_into(params, &mut scratch.quads);
    let mut dirty = (buf_w, buf_h, 0u32, 0u32);

    if params.include_shadow {
        rasterize_contact_shadow(&cam, &mut scratch.samples, &mut dirty);
    }

    let RasterScratch {
        samples,
        inv_z,
        prev_dirty,
        quads,
        inner_quads,
        outer_quads,
        ..
    } = scratch;

    project_quads(params, &cam, quads, inner_quads, outer_quads);

    let mut target = RasterTarget {
        samples,
        inv_z,
        dirty: &mut dirty,
        buf_w,
        buf_h,
    };

    for pq in inner_quads.iter().chain(outer_quads.iter()) {
        let tex = match pq.quad.tex {
            TextureSlot::Skin => params.skin,
            TextureSlot::Cape => match params.cape {
                Some(c) => c,
                None => continue,
            },
            TextureSlot::DefaultElytra => default_elytra_texture(),
        };
        let sv = pq.sverts;
        rasterize_tri(&mut target, sv[0], sv[1], sv[2], tex, pq.quad);
        rasterize_tri(&mut target, sv[0], sv[2], sv[3], tex, pq.quad);
    }

    *prev_dirty = dirty;
    (buf_w, buf_h)
}

/// Render the 3D character + cape/elytra into a straight-alpha `RgbaImage` reusing `scratch`.
pub fn render_3d_player_rgba_with_scratch(
    params: &Player3dParams<'_>,
    scratch: &mut RasterScratch,
) -> RgbaImage {
    let (buf_w, buf_h) = rasterize_scene(params, scratch);
    resolve_samples::<false>(&scratch.samples, buf_w, buf_h, scratch.prev_dirty)
}

/// Render the 3D character + cape/elytra into a straight-alpha `RgbaImage`.
pub fn render_3d_player_rgba(params: &Player3dParams<'_>) -> RgbaImage {
    let mut scratch = RasterScratch::default();
    render_3d_player_rgba_with_scratch(params, &mut scratch)
}

/// Render the 3D character + cape into a [`CroppedFrame`] in the requested byte
/// order, reusing `scratch`. This is the fast path for interactive previews: only
/// the character's bounding box is resolved, and [`ChannelOrder::Bgra`] avoids a
/// per-frame channel swap for APIs that upload BGRA.
pub fn render_3d_player_cropped_with_scratch(
    params: &Player3dParams<'_>,
    scratch: &mut RasterScratch,
    order: ChannelOrder,
) -> CroppedFrame {
    let (buf_w, buf_h) = rasterize_scene(params, scratch);
    let (pixels, origin, size) = match order {
        ChannelOrder::Rgba => {
            resolve_samples_cropped::<false>(&scratch.samples, buf_w, buf_h, scratch.prev_dirty)
        }
        ChannelOrder::Bgra => {
            resolve_samples_cropped::<true>(&scratch.samples, buf_w, buf_h, scratch.prev_dirty)
        }
    };
    CroppedFrame {
        pixels,
        order,
        origin,
        size,
    }
}
