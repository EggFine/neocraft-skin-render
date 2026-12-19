// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 EggFine. https://github.com/EggFine/neocraft-skin-render
//
// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at
// https://mozilla.org/MPL/2.0/.

//! 2D flat character + cape sheet renderer.

use image::{Rgba, RgbaImage};

use crate::types::OuterLayerMask;
use crate::{BlitSpec, blend_over, blit_region};

/// Which side(s) the 2D flat preview sheet displays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlatPose {
    Both,
    Front,
    Back,
}

impl FlatPose {
    pub fn cycle(self) -> Self {
        match self {
            Self::Both => Self::Front,
            Self::Front => Self::Back,
            Self::Back => Self::Both,
        }
    }

    pub fn grid_size(self) -> (u32, u32) {
        match self {
            Self::Both => (41, 38),
            Self::Front | Self::Back => (22, 38),
        }
    }
}

struct FlatFigureParams<'a> {
    skin: &'a RgbaImage,
    slim: bool,
    front: bool,
    origin_x: i32,
    origin_y: i32,
    px: u32,
    outer_mask: OuterLayerMask,
    cape: Option<&'a RgbaImage>,
    show_cape: bool,
}

fn fill_ellipse_alpha(canvas: &mut RgbaImage, cx: f32, cy: f32, rx: f32, ry: f32, alpha: u8) {
    if rx <= 0.0 || ry <= 0.0 || canvas.width() == 0 || canvas.height() == 0 {
        return;
    }
    let x0 = (cx - rx - 1.0).floor().max(0.0) as u32;
    let x1 = (cx + rx + 1.0).ceil().min(canvas.width() as f32 - 1.0) as u32;
    let y0 = (cy - ry - 1.0).floor().max(0.0) as u32;
    let y1 = (cy + ry + 1.0).ceil().min(canvas.height() as f32 - 1.0) as u32;
    for y in y0..=y1 {
        let dy = (y as f32 + 0.5 - cy) / ry;
        for x in x0..=x1 {
            let dx = (x as f32 + 0.5 - cx) / rx;
            let d2 = dx * dx + dy * dy;
            if d2 <= 1.0 {
                let edge = ((1.0 - d2.sqrt()) * 3.0).clamp(0.0, 1.0);
                let a = ((alpha as f32) * edge).round() as u8;
                if a > 0 {
                    let dp = canvas.get_pixel(x, y).0;
                    canvas.put_pixel(x, y, Rgba(blend_over(dp, [0, 0, 0, a])));
                }
            }
        }
    }
}

fn fill_rect_alpha(canvas: &mut RgbaImage, x: i32, y: i32, w: u32, h: u32, color: [u8; 4]) {
    let cw = canvas.width() as i32;
    let ch = canvas.height() as i32;
    for py in 0..h as i32 {
        let oy = y + py;
        if oy < 0 || oy >= ch {
            continue;
        }
        for px in 0..w as i32 {
            let ox = x + px;
            if ox < 0 || ox >= cw {
                continue;
            }
            let dp = canvas.get_pixel(ox as u32, oy as u32).0;
            canvas.put_pixel(ox as u32, oy as u32, Rgba(blend_over(dp, color)));
        }
    }
}

fn blit_grid(
    canvas: &mut RgbaImage,
    src: &RgbaImage,
    k: u32,
    src_rect: (u32, u32, u32, u32),
    dst_rect: (i32, i32, u32, u32),
    flip_h: bool,
) {
    blit_region(
        canvas,
        src,
        BlitSpec {
            k,
            sx: src_rect.0,
            sy: src_rect.1,
            sw: src_rect.2,
            sh: src_rect.3,
            dx: dst_rect.0,
            dy: dst_rect.1,
            dw: dst_rect.2,
            dh: dst_rect.3,
            flip_h,
        },
    );
}

fn draw_front_figure(canvas: &mut RgbaImage, fig: &FlatFigureParams<'_>, k: u32, legacy: bool) {
    let is_slim = fig.slim && !legacy;
    let arm_w: u32 = if is_slim { 3 } else { 4 };
    let px = fig.px;
    let pxi = px as i32;
    let (ox, oy) = (fig.origin_x, fig.origin_y);
    let out_pad = ((px as f32 * 0.22).round() as i32).max(1);

    blit_grid(
        canvas,
        fig.skin,
        k,
        (4, 20, 4, 12),
        (ox + 4 * pxi, oy + 20 * pxi, 4 * px, 12 * px),
        false,
    );
    if legacy {
        blit_grid(
            canvas,
            fig.skin,
            k,
            (4, 20, 4, 12),
            (ox + 8 * pxi, oy + 20 * pxi, 4 * px, 12 * px),
            true,
        );
    } else {
        blit_grid(
            canvas,
            fig.skin,
            k,
            (20, 52, 4, 12),
            (ox + 8 * pxi, oy + 20 * pxi, 4 * px, 12 * px),
            false,
        );
    }
    blit_grid(
        canvas,
        fig.skin,
        k,
        (20, 20, 8, 12),
        (ox + 4 * pxi, oy + 8 * pxi, 8 * px, 12 * px),
        false,
    );

    let right_arm_x = if is_slim { 1 } else { 0 };
    let left_arm_x = 12;
    blit_grid(
        canvas,
        fig.skin,
        k,
        (44, 20, arm_w, 12),
        (ox + right_arm_x * pxi, oy + 8 * pxi, arm_w * px, 12 * px),
        false,
    );
    if legacy {
        blit_grid(
            canvas,
            fig.skin,
            k,
            (44, 20, arm_w, 12),
            (ox + left_arm_x * pxi, oy + 8 * pxi, arm_w * px, 12 * px),
            true,
        );
    } else {
        blit_grid(
            canvas,
            fig.skin,
            k,
            (36, 52, arm_w, 12),
            (ox + left_arm_x * pxi, oy + 8 * pxi, arm_w * px, 12 * px),
            false,
        );
    }
    blit_grid(
        canvas,
        fig.skin,
        k,
        (8, 8, 8, 8),
        (ox + 4 * pxi, oy, 8 * px, 8 * px),
        false,
    );

    if fig.outer_mask.any() {
        let extra = (out_pad * 2) as u32;
        if !legacy {
            if fig.outer_mask.right_pant {
                blit_grid(
                    canvas,
                    fig.skin,
                    k,
                    (4, 36, 4, 12),
                    (
                        ox + 4 * pxi - out_pad,
                        oy + 20 * pxi - out_pad,
                        4 * px + extra,
                        12 * px + extra,
                    ),
                    false,
                );
            }
            if fig.outer_mask.left_pant {
                blit_grid(
                    canvas,
                    fig.skin,
                    k,
                    (4, 52, 4, 12),
                    (
                        ox + 8 * pxi - out_pad,
                        oy + 20 * pxi - out_pad,
                        4 * px + extra,
                        12 * px + extra,
                    ),
                    false,
                );
            }
            if fig.outer_mask.jacket {
                blit_grid(
                    canvas,
                    fig.skin,
                    k,
                    (20, 36, 8, 12),
                    (
                        ox + 4 * pxi - out_pad,
                        oy + 8 * pxi - out_pad,
                        8 * px + extra,
                        12 * px + extra,
                    ),
                    false,
                );
            }
            if fig.outer_mask.right_sleeve {
                blit_grid(
                    canvas,
                    fig.skin,
                    k,
                    (44, 36, arm_w, 12),
                    (
                        ox + right_arm_x * pxi - out_pad,
                        oy + 8 * pxi - out_pad,
                        arm_w * px + extra,
                        12 * px + extra,
                    ),
                    false,
                );
            }
            if fig.outer_mask.left_sleeve {
                blit_grid(
                    canvas,
                    fig.skin,
                    k,
                    (52, 52, arm_w, 12),
                    (
                        ox + left_arm_x * pxi - out_pad,
                        oy + 8 * pxi - out_pad,
                        arm_w * px + extra,
                        12 * px + extra,
                    ),
                    false,
                );
            }
        }
        if fig.outer_mask.hat {
            blit_grid(
                canvas,
                fig.skin,
                k,
                (40, 8, 8, 8),
                (
                    ox + 4 * pxi - out_pad,
                    oy - out_pad,
                    8 * px + extra,
                    8 * px + extra,
                ),
                false,
            );
        }
    }
}

fn draw_back_figure(canvas: &mut RgbaImage, fig: &FlatFigureParams<'_>, k: u32, legacy: bool) {
    let is_slim = fig.slim && !legacy;
    let arm_w: u32 = if is_slim { 3 } else { 4 };
    let right_arm_back_u: u32 = if is_slim { 51 } else { 52 };
    let left_arm_back_u: u32 = if is_slim { 43 } else { 44 };
    let left_sleeve_back_u: u32 = if is_slim { 59 } else { 60 };
    let px = fig.px;
    let pxi = px as i32;
    let (ox, oy) = (fig.origin_x, fig.origin_y);
    let out_pad = ((px as f32 * 0.22).round() as i32).max(1);

    if legacy {
        blit_grid(
            canvas,
            fig.skin,
            k,
            (12, 20, 4, 12),
            (ox + 4 * pxi, oy + 20 * pxi, 4 * px, 12 * px),
            true,
        );
    } else {
        blit_grid(
            canvas,
            fig.skin,
            k,
            (28, 52, 4, 12),
            (ox + 4 * pxi, oy + 20 * pxi, 4 * px, 12 * px),
            false,
        );
    }
    blit_grid(
        canvas,
        fig.skin,
        k,
        (12, 20, 4, 12),
        (ox + 8 * pxi, oy + 20 * pxi, 4 * px, 12 * px),
        false,
    );
    blit_grid(
        canvas,
        fig.skin,
        k,
        (32, 20, 8, 12),
        (ox + 4 * pxi, oy + 8 * pxi, 8 * px, 12 * px),
        false,
    );

    let left_back_x = if is_slim { 1 } else { 0 };
    let right_back_x = 12;
    if legacy {
        blit_grid(
            canvas,
            fig.skin,
            k,
            (right_arm_back_u, 20, arm_w, 12),
            (ox + left_back_x * pxi, oy + 8 * pxi, arm_w * px, 12 * px),
            true,
        );
    } else {
        blit_grid(
            canvas,
            fig.skin,
            k,
            (left_arm_back_u, 52, arm_w, 12),
            (ox + left_back_x * pxi, oy + 8 * pxi, arm_w * px, 12 * px),
            false,
        );
    }
    blit_grid(
        canvas,
        fig.skin,
        k,
        (right_arm_back_u, 20, arm_w, 12),
        (ox + right_back_x * pxi, oy + 8 * pxi, arm_w * px, 12 * px),
        false,
    );
    blit_grid(
        canvas,
        fig.skin,
        k,
        (24, 8, 8, 8),
        (ox + 4 * pxi, oy, 8 * px, 8 * px),
        false,
    );

    if fig.outer_mask.any() {
        let extra = (out_pad * 2) as u32;
        if !legacy {
            if fig.outer_mask.left_pant {
                blit_grid(
                    canvas,
                    fig.skin,
                    k,
                    (12, 52, 4, 12),
                    (
                        ox + 4 * pxi - out_pad,
                        oy + 20 * pxi - out_pad,
                        4 * px + extra,
                        12 * px + extra,
                    ),
                    false,
                );
            }
            if fig.outer_mask.right_pant {
                blit_grid(
                    canvas,
                    fig.skin,
                    k,
                    (12, 36, 4, 12),
                    (
                        ox + 8 * pxi - out_pad,
                        oy + 20 * pxi - out_pad,
                        4 * px + extra,
                        12 * px + extra,
                    ),
                    false,
                );
            }
            if fig.outer_mask.jacket {
                blit_grid(
                    canvas,
                    fig.skin,
                    k,
                    (32, 36, 8, 12),
                    (
                        ox + 4 * pxi - out_pad,
                        oy + 8 * pxi - out_pad,
                        8 * px + extra,
                        12 * px + extra,
                    ),
                    false,
                );
            }
            if fig.outer_mask.left_sleeve {
                blit_grid(
                    canvas,
                    fig.skin,
                    k,
                    (left_sleeve_back_u, 52, arm_w, 12),
                    (
                        ox + left_back_x * pxi - out_pad,
                        oy + 8 * pxi - out_pad,
                        arm_w * px + extra,
                        12 * px + extra,
                    ),
                    false,
                );
            }
            if fig.outer_mask.right_sleeve {
                blit_grid(
                    canvas,
                    fig.skin,
                    k,
                    (right_arm_back_u, 36, arm_w, 12),
                    (
                        ox + right_back_x * pxi - out_pad,
                        oy + 8 * pxi - out_pad,
                        arm_w * px + extra,
                        12 * px + extra,
                    ),
                    false,
                );
            }
        }
        if fig.outer_mask.hat {
            blit_grid(
                canvas,
                fig.skin,
                k,
                (56, 8, 8, 8),
                (
                    ox + 4 * pxi - out_pad,
                    oy - out_pad,
                    8 * px + extra,
                    8 * px + extra,
                ),
                false,
            );
        }
    }

    if let Some(cape_img) = fig.cape.filter(|_| fig.show_cape) {
        let cape_scale = if cape_img.width() >= 64 {
            (cape_img.width() / 64).max(1)
        } else {
            1
        };
        let shadow = ((px as f32 / 3.0).round() as i32).max(1);
        fill_rect_alpha(
            canvas,
            ox + 3 * pxi + shadow,
            oy + 8 * pxi + shadow,
            10 * px,
            16 * px,
            [0, 0, 0, 89],
        );
        blit_grid(
            canvas,
            cape_img,
            cape_scale,
            (1, 1, 10, 16),
            (ox + 3 * pxi, oy + 8 * pxi, 10 * px, 16 * px),
            false,
        );
    }
}

fn draw_flat_figure(canvas: &mut RgbaImage, fig: &FlatFigureParams<'_>) {
    let k = (fig.skin.width() / 64).max(1);
    let legacy = fig.skin.height() * 2 == fig.skin.width() || fig.skin.height() < fig.skin.width();

    fill_ellipse_alpha(
        canvas,
        fig.origin_x as f32 + 8.0 * fig.px as f32,
        fig.origin_y as f32 + 32.6 * fig.px as f32,
        6.8 * fig.px as f32,
        1.35 * fig.px as f32,
        56,
    );

    if fig.front {
        draw_front_figure(canvas, fig, k, legacy);
    } else {
        draw_back_figure(canvas, fig, k, legacy);
    }
}

/// Render the 2D flat sheet (`Both` / `Front` / `Back`) at `block_px` pixels per skin texel.
pub fn render_flat_sheet_rgba(
    skin: &RgbaImage,
    cape: Option<&RgbaImage>,
    slim: bool,
    pose: FlatPose,
    outer_mask: OuterLayerMask,
    show_cape: bool,
    block_px: u32,
) -> RgbaImage {
    let px = block_px.clamp(2, 36);
    let (cols, rows) = pose.grid_size();
    let width = cols * px;
    let height = rows * px;
    let mut canvas = RgbaImage::new(width, height);
    let fig_w = (16 * px) as i32;
    let start_y = (2 * px) as i32;

    match pose {
        FlatPose::Both => {
            let gap = (5 * px) as i32;
            let total_w = fig_w * 2 + gap;
            let start_x = (width as i32 - total_w) / 2;
            draw_flat_figure(
                &mut canvas,
                &FlatFigureParams {
                    skin,
                    slim,
                    front: true,
                    origin_x: start_x,
                    origin_y: start_y,
                    px,
                    outer_mask,
                    cape: None,
                    show_cape: false,
                },
            );
            draw_flat_figure(
                &mut canvas,
                &FlatFigureParams {
                    skin,
                    slim,
                    front: false,
                    origin_x: start_x + fig_w + gap,
                    origin_y: start_y,
                    px,
                    outer_mask,
                    cape,
                    show_cape,
                },
            );
        }
        FlatPose::Front => {
            let start_x = (width as i32 - fig_w) / 2;
            draw_flat_figure(
                &mut canvas,
                &FlatFigureParams {
                    skin,
                    slim,
                    front: true,
                    origin_x: start_x,
                    origin_y: start_y,
                    px,
                    outer_mask,
                    cape: None,
                    show_cape: false,
                },
            );
        }
        FlatPose::Back => {
            let start_x = (width as i32 - fig_w) / 2;
            draw_flat_figure(
                &mut canvas,
                &FlatFigureParams {
                    skin,
                    slim,
                    front: false,
                    origin_x: start_x,
                    origin_y: start_y,
                    px,
                    outer_mask,
                    cape,
                    show_cape,
                },
            );
        }
    }
    canvas
}
