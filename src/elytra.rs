// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 EggFine. https://github.com/EggFine/neocraft-skin-render
//
// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at
// https://mozilla.org/MPL/2.0/.

//! Procedural default Minecraft Java Edition 64x32 Elytra wing texture and UV detection.

use std::sync::OnceLock;

use image::{Rgba, RgbaImage};

/// Inclusive `[x_start, x_end]` silhouette span per row (`ly = 0..20`) for the
/// vanilla 10x20 Elytra wing outer panel (`u = 24..34, v = 2..22`), where `lx = 0`
/// is the outer shoulder edge and `lx = 9` is the inner spine edge.
const ELYTRA_ROW_SPANS: [(u32, u32); 20] = [
    (2, 4), // ly = 0: rounded upper shoulder strap
    (1, 5), // ly = 1
    (1, 5), // ly = 2
    (0, 6), // ly = 3: outer edge reaches shoulder
    (0, 6), // ly = 4
    (0, 6), // ly = 5
    (0, 7), // ly = 6
    (0, 7), // ly = 7
    (0, 7), // ly = 8
    (0, 7), // ly = 9
    (0, 7), // ly = 10
    (0, 8), // ly = 11
    (0, 8), // ly = 12
    (0, 8), // ly = 13
    (0, 8), // ly = 14
    (0, 9), // ly = 15: widest lower fan
    (0, 9), // ly = 16
    (1, 9), // ly = 17: outer tip curves inward
    (2, 8), // ly = 18: rounded lower wingtip
    (3, 7), // ly = 19: tapered wingtip
];

#[inline]
fn elytra_mask_contains(lx: i32, ly: i32) -> bool {
    if !(0..10).contains(&lx) || !(0..20).contains(&ly) {
        return false;
    }
    let (x0, x1) = ELYTRA_ROW_SPANS[ly as usize];
    (lx as u32) >= x0 && (lx as u32) <= x1
}

/// Procedurally generated authentic Minecraft default gray 64x32 Elytra texture,
/// following the vanilla Java Edition UV layout `(u = 22, v = 0, w = 10, h = 20, d = 2)`.
pub(crate) fn default_elytra_texture() -> &'static RgbaImage {
    static DEFAULT_ELYTRA: OnceLock<RgbaImage> = OnceLock::new();
    DEFAULT_ELYTRA.get_or_init(|| {
        let mut img = RgbaImage::new(64, 32);

        for ly in 0..20u32 {
            let (x0, x1) = ELYTRA_ROW_SPANS[ly as usize];
            for lx in x0..=x1 {
                let ilx = lx as i32;
                let ily = ly as i32;
                let is_border = !elytra_mask_contains(ilx - 1, ily)
                    || !elytra_mask_contains(ilx + 1, ily)
                    || !elytra_mask_contains(ilx, ily - 1)
                    || !elytra_mask_contains(ilx, ily + 1);

                let color: [u8; 4] = if is_border {
                    if ly <= 2 {
                        [82, 82, 92, 255]
                    } else if lx == x0 || ly >= 17 {
                        [66, 66, 76, 255]
                    } else {
                        [74, 74, 84, 255]
                    }
                } else {
                    // Subtle chitin wing sheen: brighter along upper-outer ridge,
                    // gently shaded toward the inner lower membrane with pixel veins.
                    let span = (x1 - x0).max(1) as f32;
                    let rel_x = (lx - x0) as f32 / span;
                    let rel_y = ly as f32 / 19.0;
                    let ridge = (1.0 - rel_x * 0.65) * (1.0 - rel_y * 0.35);
                    let vein = if (lx + ly / 2).is_multiple_of(3) {
                        -6.0
                    } else if (lx * 3 + ly).is_multiple_of(5) {
                        5.0
                    } else {
                        0.0
                    };
                    let base = (98.0 + ridge * 64.0 + vein).clamp(84.0, 174.0);
                    let r = base.round() as u8;
                    let g = base.round() as u8;
                    let b = (base + 11.0).min(186.0).round() as u8;
                    [r, g, b, 255]
                };

                // Outer (back-facing) wing face at (24..34, 2..22).
                img.put_pixel(24 + lx, 2 + ly, Rgba(color));

                // Inner (torso-facing) lining at (36..46, 2..22), horizontally mirrored
                // to align with raw face 1's opposite U traversal.
                let inner = [
                    ((color[0] as u32 * 82) / 100) as u8,
                    ((color[1] as u32 * 82) / 100) as u8,
                    ((color[2] as u32 * 84) / 100) as u8,
                    255,
                ];
                img.put_pixel(36 + (9 - lx), 2 + ly, Rgba(inner));
            }

            // 2px side rim thickness along outer (x = 0) and inner (x = 9) boundaries
            // only where the wing silhouette reaches that boundary.
            if x0 == 0 {
                img.put_pixel(22, 2 + ly, Rgba([64, 64, 74, 255]));
                img.put_pixel(23, 2 + ly, Rgba([72, 72, 82, 255]));
            }
            if x1 == 9 {
                img.put_pixel(34, 2 + ly, Rgba([68, 68, 78, 255]));
                img.put_pixel(35, 2 + ly, Rgba([62, 62, 72, 255]));
            }
        }

        // Top shoulder edge (24..34, 0..2) and bottom wingtip edge (34..44, 0..2).
        let (top_x0, top_x1) = ELYTRA_ROW_SPANS[0];
        for lx in top_x0..=top_x1 {
            img.put_pixel(24 + lx, 0, Rgba([86, 86, 96, 255]));
            img.put_pixel(24 + lx, 1, Rgba([76, 76, 86, 255]));
        }
        let (bot_x0, bot_x1) = ELYTRA_ROW_SPANS[19];
        for lx in bot_x0..=bot_x1 {
            img.put_pixel(34 + lx, 0, Rgba([64, 64, 74, 255]));
            img.put_pixel(34 + lx, 1, Rgba([58, 58, 68, 255]));
        }

        img
    })
}

/// Returns `true` when `cape` contains non-transparent pixels in the vanilla Java Edition
/// Elytra wing UV region `(24..34, 2..22)` (scaled for HD capes).
pub(crate) fn cape_has_elytra_pixels(cape: &RgbaImage) -> bool {
    if cape.width() < 46 || cape.height() < 22 {
        return false;
    }
    let k = (cape.width() / 64).max(1);
    let x0 = 24 * k;
    let y0 = 2 * k;
    let x1 = (34 * k).min(cape.width());
    let y1 = (22 * k).min(cape.height());
    let raw = cape.as_raw();
    let stride = (cape.width() as usize) * 4;
    for y in y0..y1 {
        let row_off = (y as usize) * stride;
        for x in x0..x1 {
            if raw
                .get(row_off + (x as usize) * 4 + 3)
                .copied()
                .unwrap_or(0)
                != 0
            {
                return true;
            }
        }
    }
    false
}
