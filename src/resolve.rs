// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 EggFine. https://github.com/EggFine/neocraft-skin-render
//
// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at
// https://mozilla.org/MPL/2.0/.

//! 4x RGSS premultiplied-alpha resolve into full or tightly cropped RGBA/BGRA frames.

use image::RgbaImage;

#[inline]
fn resolve_pixel<const BGRA: bool>(s: &[[u8; 4]; 4]) -> Option<[u8; 4]> {
    let s0 = s[0];
    if s0[3] == 255 && s0 == s[1] && s0 == s[2] && s0 == s[3] {
        return Some(if BGRA { [s0[2], s0[1], s0[0], 255] } else { s0 });
    }
    if (s0[3] | s[1][3] | s[2][3] | s[3][3]) == 0 {
        return None;
    }
    let sum_a = s0[3] as u32 + s[1][3] as u32 + s[2][3] as u32 + s[3][3] as u32;
    if sum_a < 2 {
        return None;
    }
    let sum_r = s0[0] as u32 + s[1][0] as u32 + s[2][0] as u32 + s[3][0] as u32;
    let sum_g = s0[1] as u32 + s[1][1] as u32 + s[2][1] as u32 + s[3][1] as u32;
    let sum_b = s0[2] as u32 + s[1][2] as u32 + s[2][2] as u32 + s[3][2] as u32;

    let (r, g, b, a) = if sum_a == 1020 {
        (
            ((sum_r + 2) >> 2) as u8,
            ((sum_g + 2) >> 2) as u8,
            ((sum_b + 2) >> 2) as u8,
            255u8,
        )
    } else {
        let out_a = ((sum_a + 2) >> 2) as u8;
        let half = sum_a >> 1;
        (
            ((sum_r * 255 + half) / sum_a).min(255) as u8,
            ((sum_g * 255 + half) / sum_a).min(255) as u8,
            ((sum_b * 255 + half) / sum_a).min(255) as u8,
            out_a,
        )
    };
    Some(if BGRA { [b, g, r, a] } else { [r, g, b, a] })
}

/// Resolve 4 premultiplied sub-samples per pixel into straight-alpha RGBA (`BGRA = false`)
/// or straight-alpha BGRA (`BGRA = true`, the order many GPU upload APIs take).
pub(crate) fn resolve_samples<const BGRA: bool>(
    samples: &[[[u8; 4]; 4]],
    buf_w: u32,
    buf_h: u32,
    dirty: (u32, u32, u32, u32),
) -> RgbaImage {
    let mut raw = vec![0u8; samples.len() * 4];
    let (x0, y0, x1, y1) = dirty;
    if x0 <= x1 && y0 <= y1 && x1 < buf_w && y1 < buf_h {
        let (stride, x0u, x1u) = (buf_w as usize, x0 as usize, x1 as usize);
        for py in (y0 as usize)..=(y1 as usize) {
            let row_start = py * stride + x0u;
            let row_end = py * stride + x1u + 1;
            let s_row = &samples[row_start..row_end];
            let out_row = &mut raw[row_start * 4..row_end * 4];
            let (out_pixels, _) = out_row.as_chunks_mut::<4>();
            for (s, out) in s_row.iter().zip(out_pixels) {
                if let Some(px) = resolve_pixel::<BGRA>(s) {
                    *out = px;
                }
            }
        }
    }
    RgbaImage::from_raw(buf_w, buf_h, raw).unwrap_or_else(|| RgbaImage::new(buf_w, buf_h))
}

/// Resolve only the dirty bounding box (+1px transparent border) so GPU uploads skip empty margins.
pub(crate) fn resolve_samples_cropped<const BGRA: bool>(
    samples: &[[[u8; 4]; 4]],
    buf_w: u32,
    buf_h: u32,
    dirty: (u32, u32, u32, u32),
) -> (RgbaImage, (u32, u32), (u32, u32)) {
    let (x0, y0, x1, y1) = dirty;
    if !(x0 <= x1 && y0 <= y1 && x1 < buf_w && y1 < buf_h) {
        return (RgbaImage::new(1, 1), (0, 0), (1, 1));
    }
    let cx0 = x0.saturating_sub(1);
    let cy0 = y0.saturating_sub(1);
    let cx1 = (x1 + 1).min(buf_w - 1);
    let cy1 = (y1 + 1).min(buf_h - 1);
    let crop_w = cx1 - cx0 + 1;
    let crop_h = cy1 - cy0 + 1;

    let mut raw = vec![0u8; (crop_w as usize) * (crop_h as usize) * 4];
    let src_stride = buf_w as usize;
    let dst_stride = (crop_w as usize) * 4;
    let x0u = x0 as usize;
    let x1u = x1 as usize;
    let dst_x_off = ((x0 - cx0) as usize) * 4;
    let span_bytes = (x1u - x0u + 1) * 4;

    for py in (y0 as usize)..=(y1 as usize) {
        let s_start = py * src_stride + x0u;
        let s_end = py * src_stride + x1u + 1;
        let d_start = (py - cy0 as usize) * dst_stride + dst_x_off;
        let s_row = &samples[s_start..s_end];
        let out_row = &mut raw[d_start..d_start + span_bytes];
        let (out_pixels, _) = out_row.as_chunks_mut::<4>();
        for (s, out) in s_row.iter().zip(out_pixels) {
            if let Some(px) = resolve_pixel::<BGRA>(s) {
                *out = px;
            }
        }
    }

    let img =
        RgbaImage::from_raw(crop_w, crop_h, raw).unwrap_or_else(|| RgbaImage::new(crop_w, crop_h));
    (img, (cx0, cy0), (crop_w, crop_h))
}
