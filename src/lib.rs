// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 EggFine. https://github.com/EggFine/neocraft-skin-render
//
// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at
// https://mozilla.org/MPL/2.0/.

#![forbid(unsafe_code)]
//! Render Minecraft: Java Edition player skins and capes on the CPU, in pure Rust.
//!
//! No GPU, no window and no `unsafe`: every function takes a skin texture as an
//! [`image::RgbaImage`] and returns pixels you can save, upload or draw.
//!
//! - **Head avatars**: the `8x8` face plus hat layer, scaled up ([`render_head_rgba`]).
//! - **Thumbnails**: a `16x32` front view of the whole player ([`render_skin_thumb_rgba`])
//!   and the front of a cape ([`render_cape_thumb_rgba`]).
//! - **Flat sheets**: front, back or both side by side, with the cape
//!   ([`render_flat_sheet_rgba`]).
//! - **3D**: a perspective view of the player with cape or elytra, directional
//!   lighting, a contact shadow, the outer skin layers and swing animation
//!   ([`render_3d_player_rgba`]), with 4x supersampled edges.
//!
//! Classic (4 px) and slim (3 px) arms, legacy `64x32` skins and HD skins
//! (`128x128` and up) are all handled.
//!
//! ```no_run
//! use neocraft_skin_render::{decode_png_bytes, render_head_rgba, write_png_file};
//!
//! let skin = decode_png_bytes(&std::fs::read("skin.png")?).ok_or("not a skin")?;
//! write_png_file("head.png".as_ref(), &render_head_rgba(&skin))?;
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```
//!
//! For interactive previews that redraw every frame, keep a [`RasterScratch`] (or
//! a [`RasterScratchPool`]) and call [`render_3d_player_cropped_with_scratch`],
//! which reuses its buffers and can write BGRA directly.

mod canvas2d;
mod elytra;
mod export;
mod mesh3d;
mod projection;
mod raster3d;
mod resolve;
mod scratch;
#[cfg(test)]
mod tests;
mod types;

use std::io::Cursor;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64_STANDARD;
use image::{ImageReader, Rgba, RgbaImage};

pub use canvas2d::{FlatPose, render_flat_sheet_rgba};
pub use export::{
    AvatarResolution, FLAT_EXPORT_BLOCK_PX, PortraitExportParams, PortraitResolution,
    SkinExportKind, encode_png_rgba, render_export_flat_sheet_rgba, render_export_head_rgba,
    render_export_portrait_3d, render_export_portrait_3d_with_scratch, suggested_export_filename,
    write_png_file,
};
pub use raster3d::{
    render_3d_player_cropped_with_scratch, render_3d_player_rgba,
    render_3d_player_rgba_with_scratch,
};
pub use scratch::{
    ChannelOrder, CroppedFrame, PooledRasterScratch, Raster3dScratch, RasterScratch,
    RasterScratchPool,
};
pub use types::{BackAccessoryMode, OuterLayerMask, Player3dParams};

/// Default 3D camera yaw in degrees.
pub const DEFAULT_YAW: f32 = -28.0;
/// Default 3D camera pitch in degrees.
pub const DEFAULT_PITCH: f32 = -10.0;

/// Maximum accepted skin/cape texture dimension to guard against corrupt/oversized PNGs.
const MAX_SKIN_DIMENSION: u32 = 4096;

/// Source and destination rectangle specification for [`blit_region`].
#[derive(Clone, Copy)]
pub(crate) struct BlitSpec {
    pub k: u32,
    pub sx: u32,
    pub sy: u32,
    pub sw: u32,
    pub sh: u32,
    pub dx: i32,
    pub dy: i32,
    pub dw: u32,
    pub dh: u32,
    pub flip_h: bool,
}

/// Decode PNG (or other valid image) bytes into an `RgbaImage`, rejecting
/// malformed headers, tiny (< 8x8), or oversized (> 4096x4096) textures.
pub fn decode_png_bytes(bytes: &[u8]) -> Option<RgbaImage> {
    if bytes.len() < 16 {
        return None;
    }
    let reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let (w, h) = reader.into_dimensions().ok()?;
    if !(8..=MAX_SKIN_DIMENSION).contains(&w) || !(8..=MAX_SKIN_DIMENSION).contains(&h) {
        return None;
    }
    let img = image::load_from_memory(bytes).ok()?.into_rgba8();
    Some(img)
}

/// Decode a `data:image/png;base64,...` data URL into an `RgbaImage`.
pub fn decode_data_url_png(data_url: &str) -> Option<RgbaImage> {
    let trimmed = data_url.trim();
    let (_, encoded) = trimmed.split_once("base64,")?;
    let bytes = BASE64_STANDARD.decode(encoded.trim()).ok()?;
    decode_png_bytes(&bytes)
}

/// Straight-alpha Porter-Duff `src over dst`.
#[inline]
pub(crate) fn blend_over(dst: [u8; 4], src: [u8; 4]) -> [u8; 4] {
    let sa = src[3] as u32;
    if sa == 0 {
        return dst;
    }
    if sa == 255 || dst[3] == 0 {
        return src;
    }
    let da = dst[3] as u32;
    let inv_sa = 255 - sa;
    let out_a_255 = sa * 255 + da * inv_sa;
    let out_a = (out_a_255 + 127) / 255;
    if out_a == 0 {
        return [0, 0, 0, 0];
    }
    let ch = |sc: u8, dc: u8| -> u8 {
        let num = (sc as u32) * sa * 255 + (dc as u32) * da * inv_sa;
        ((num + out_a_255 / 2) / out_a_255).min(255) as u8
    };
    [
        ch(src[0], dst[0]),
        ch(src[1], dst[1]),
        ch(src[2], dst[2]),
        out_a.min(255) as u8,
    ]
}

/// Blit a rectangular region `(sx, sy, sw, sh)` (in 64-wide skin coordinates, scaled by `k`)
/// onto `canvas` at `(dx, dy, dw, dh)` with nearest-neighbor sampling and optional horizontal flip.
pub(crate) fn blit_region(canvas: &mut RgbaImage, src: &RgbaImage, spec: BlitSpec) {
    if spec.dw == 0 || spec.dh == 0 || spec.sw == 0 || spec.sh == 0 {
        return;
    }
    let src_w = src.width();
    let src_h = src.height();
    let dst_w = canvas.width() as i32;
    let dst_h = canvas.height() as i32;

    let rx0 = spec.sx.saturating_mul(spec.k);
    let ry0 = spec.sy.saturating_mul(spec.k);
    let rw = spec.sw.saturating_mul(spec.k);
    let rh = spec.sh.saturating_mul(spec.k);

    for py in 0..spec.dh {
        let out_y = spec.dy + py as i32;
        if out_y < 0 || out_y >= dst_h {
            continue;
        }
        let ty = ry0 + (py * rh) / spec.dh;
        if ty >= src_h {
            continue;
        }
        for px in 0..spec.dw {
            let out_x = spec.dx + px as i32;
            if out_x < 0 || out_x >= dst_w {
                continue;
            }
            let sample_px = if spec.flip_h { spec.dw - 1 - px } else { px };
            let tx = rx0 + (sample_px * rw) / spec.dw;
            if tx >= src_w {
                continue;
            }
            let sp = src.get_pixel(tx, ty).0;
            if sp[3] == 0 {
                continue;
            }
            let dp = canvas.get_pixel(out_x as u32, out_y as u32).0;
            canvas.put_pixel(out_x as u32, out_y as u32, Rgba(blend_over(dp, sp)));
        }
    }
}

/// Crop the 8x8 face `(8, 8)` + hat layer `(40, 8)` from a full Minecraft skin
/// texture (`64x64`, `64x32`, or HD `64k x 64k` / `64k x 32k`) and upscale
/// nearest-neighbor to at least `64x64`.
///
/// For an image that is already a cropped head (for example a server-provided
/// avatar), use [`render_avatar_rgba`] instead so it is not cropped again.
pub fn render_head_rgba(skin: &RgbaImage) -> RgbaImage {
    let k = (skin.width() / 64).max(1);
    let out_side = (8 * k).max(64);
    let mut out = RgbaImage::new(out_side, out_side);
    if skin.width() >= 64 && skin.height() >= 32 {
        blit_region(
            &mut out,
            skin,
            BlitSpec {
                k,
                sx: 8,
                sy: 8,
                sw: 8,
                sh: 8,
                dx: 0,
                dy: 0,
                dw: out_side,
                dh: out_side,
                flip_h: false,
            },
        );
        blit_region(
            &mut out,
            skin,
            BlitSpec {
                k,
                sx: 40,
                sy: 8,
                sw: 8,
                sh: 8,
                dx: 0,
                dy: 0,
                dw: out_side,
                dh: out_side,
                flip_h: false,
            },
        );
    } else {
        blit_region(
            &mut out,
            skin,
            BlitSpec {
                k: 1,
                sx: 0,
                sy: 0,
                sw: skin.width(),
                sh: skin.height(),
                dx: 0,
                dy: 0,
                dw: out_side,
                dh: out_side,
                flip_h: false,
            },
        );
    }
    out
}

/// Scale an already-cropped square head avatar (`8x8`, `16x16`, `64x64`, `128x128`, ...)
/// nearest-neighbor to at least `64x64` without re-cropping skin UV coordinates.
pub fn render_avatar_rgba(avatar: &RgbaImage) -> RgbaImage {
    let w = avatar.width();
    let h = avatar.height();
    if w == 0 || h == 0 {
        return RgbaImage::new(64, 64);
    }
    let out_w = w.max(64);
    let out_h = h.max(64);
    if out_w == w && out_h == h {
        return avatar.clone();
    }
    let mut out = RgbaImage::new(out_w, out_h);
    blit_region(
        &mut out,
        avatar,
        BlitSpec {
            k: 1,
            sx: 0,
            sy: 0,
            sw: w,
            sh: h,
            dx: 0,
            dy: 0,
            dw: out_w,
            dh: out_h,
            flip_h: false,
        },
    );
    out
}

/// Render a `16x32` front view of the whole player, upscaled `6x` to `96x192`.
pub fn render_skin_thumb_rgba(skin: &RgbaImage, slim: bool) -> RgbaImage {
    let k = (skin.width() / 64).max(1);
    let legacy = skin.height() < skin.width();
    let arm: u32 = if slim && !legacy { 3 } else { 4 };
    let px: u32 = 6;
    let mut out = RgbaImage::new(16 * px, 32 * px);

    let mut part = |sx: u32, sy: u32, w: u32, h: u32, dx: u32, dy: u32, mirror: bool| {
        blit_region(
            &mut out,
            skin,
            BlitSpec {
                k,
                sx,
                sy,
                sw: w,
                sh: h,
                dx: (dx * px) as i32,
                dy: (dy * px) as i32,
                dw: w * px,
                dh: h * px,
                flip_h: mirror,
            },
        );
    };

    part(4, 20, 4, 12, 4, 20, false);
    if legacy {
        part(4, 20, 4, 12, 8, 20, true);
    } else {
        part(20, 52, 4, 12, 8, 20, false);
    }
    part(20, 20, 8, 12, 4, 8, false);
    part(44, 20, arm, 12, 4 - arm, 8, false);
    if legacy {
        part(44, 20, arm, 12, 12, 8, true);
    } else {
        part(36, 52, arm, 12, 12, 8, false);
    }
    part(8, 8, 8, 8, 4, 0, false);

    if !legacy {
        part(4, 36, 4, 12, 4, 20, false);
        part(4, 52, 4, 12, 8, 20, false);
        part(20, 36, 8, 12, 4, 8, false);
        part(44, 36, arm, 12, 4 - arm, 8, false);
        part(52, 52, arm, 12, 12, 8, false);
    }
    part(40, 8, 8, 8, 4, 0, false);

    out
}

/// Render the `10x16` front face of a cape, upscaled `6x` to `60x96`.
pub fn render_cape_thumb_rgba(cape: &RgbaImage) -> RgbaImage {
    let scale = if cape.width() >= 64 {
        (cape.width() / 64).max(1)
    } else {
        1
    };
    let out_w = 60;
    let out_h = 96;
    let mut out = RgbaImage::new(out_w, out_h);
    blit_region(
        &mut out,
        cape,
        BlitSpec {
            k: scale,
            sx: 1,
            sy: 1,
            sw: 10,
            sh: 16,
            dx: 0,
            dy: 0,
            dw: out_w,
            dh: out_h,
            flip_h: false,
        },
    );
    out
}
