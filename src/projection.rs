// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 EggFine. https://github.com/EggFine/neocraft-skin-render
//
// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at
// https://mozilla.org/MPL/2.0/.

//! 3D perspective camera projection, frustum/backface culling, contact ground shadow,
//! and front-to-back / back-to-front quad sorting.

use std::f32::consts::PI;

use image::RgbaImage;

use crate::elytra::default_elytra_texture;
use crate::mesh3d::{Quad3d, TextureSlot};
use crate::scratch::{ProjectedQuad, ScreenVert};
use crate::types::{Player3dParams, Vec3};

pub(crate) struct CameraProjection {
    pub buf_w: u32,
    pub buf_h: u32,
    pub px_scale: f32,
    pub cam_dist: f32,
    pub cx_scr: f32,
    pub cy_scr: f32,
    pub yaw_rad: f32,
    pub pitch_rad: f32,
}

impl CameraProjection {
    pub(crate) fn from_params(params: &Player3dParams<'_>) -> Self {
        let buf_w = params.width.clamp(64, 2560);
        let buf_h = params.height.clamp(64, 2560);
        let dpr = if params.scale_factor.is_finite() {
            params.scale_factor.clamp(1.0, 8.0)
        } else {
            1.0
        };
        let zoom = if params.zoom.is_finite() && params.zoom > 0.0 {
            params.zoom.clamp(0.65, 1.75)
        } else {
            1.0
        };
        let px_scale = (((buf_h as f32 * 0.72) / 32.0).min((buf_w as f32 * 0.56) / 16.0) * zoom)
            .clamp(2.5, 128.0);
        Self {
            buf_w,
            buf_h,
            px_scale,
            cam_dist: (1100.0 * dpr / px_scale).max(48.0),
            cx_scr: buf_w as f32 * 0.5,
            cy_scr: buf_h as f32 * 0.49,
            yaw_rad: params.yaw_deg * (PI / 180.0),
            pitch_rad: params.pitch_deg * (PI / 180.0),
        }
    }
}

#[inline]
pub(crate) fn expand_dirty(dirty: &mut (u32, u32, u32, u32), x0: u32, y0: u32, x1: u32, y1: u32) {
    dirty.0 = dirty.0.min(x0);
    dirty.1 = dirty.1.min(y0);
    dirty.2 = dirty.2.max(x1);
    dirty.3 = dirty.3.max(y1);
}

/// Fast lossless cull for empty outer-layer atlas faces (all texels `alpha == 0`).
fn atlas_is_empty(tex: &RgbaImage, (rx, ry, rw, rh): (u32, u32, u32, u32)) -> bool {
    let (tw, th) = (tex.width(), tex.height());
    if rw == 0 || rh == 0 || rw.saturating_mul(rh) > 16384 || rx + rw > tw || ry + rh > th {
        return false;
    }
    let raw = tex.as_raw();
    let stride = (tw as usize) * 4;
    for y in ry..(ry + rh) {
        let row_off = (y as usize) * stride;
        for x in rx..(rx + rw) {
            if raw
                .get(row_off + (x as usize) * 4 + 3)
                .copied()
                .unwrap_or(0)
                != 0
            {
                return false;
            }
        }
    }
    true
}

pub(crate) fn rasterize_contact_shadow(
    cam: &CameraProjection,
    samples: &mut [[[u8; 4]; 4]],
    dirty: &mut (u32, u32, u32, u32),
) {
    let shadow_c = Vec3::new(0.0, 16.3, 0.0)
        .rotate_y(cam.yaw_rad)
        .rotate_x(cam.pitch_rad);
    let z_cam = (cam.cam_dist - shadow_c.z).max(8.0);
    let inv_w = cam.cam_dist / z_cam;
    let scx = cam.cx_scr + shadow_c.x * cam.px_scale * inv_w;
    let scy = cam.cy_scr + shadow_c.y * cam.px_scale * inv_w;
    let rx = 8.4 * cam.px_scale * inv_w;
    let ry = (8.4 * cam.pitch_rad.sin().abs().clamp(0.18, 0.85)) * cam.px_scale * inv_w;
    let x0 = (scx - rx - 1.0).floor().max(0.0) as i32;
    let x1 = (scx + rx + 1.0).ceil().min(cam.buf_w as f32 - 1.0) as i32;
    let y0 = (scy - ry - 1.0).floor().max(0.0) as i32;
    let y1 = (scy + ry + 1.0).ceil().min(cam.buf_h as f32 - 1.0) as i32;
    if x0 > x1 || y0 > y1 {
        return;
    }

    expand_dirty(dirty, x0 as u32, y0 as u32, x1 as u32, y1 as u32);
    let rx_safe = rx.max(1.0);
    let inv_rx = 1.0 / rx_safe;
    let inv_ry = 1.0 / ry.max(1.0);
    let buf_w_usize = cam.buf_w as usize;
    for py in y0..=y1 {
        let dy = (py as f32 + 0.5 - scy) * inv_ry;
        let dy2 = dy * dy;
        if dy2 >= 1.0 {
            continue;
        }
        let chord = (1.0 - dy2).sqrt() * rx_safe;
        let ex0 = ((scx - chord - 1.0).floor() as i32).max(x0);
        let ex1 = ((scx + chord + 1.0).ceil() as i32).min(x1);
        if ex0 > ex1 {
            continue;
        }
        let row = (py as usize) * buf_w_usize;
        let row_slice = &mut samples[row + ex0 as usize..=row + ex1 as usize];
        for (offset, dst) in row_slice.iter_mut().enumerate() {
            let dx = ((ex0 + offset as i32) as f32 + 0.5 - scx) * inv_rx;
            let d2 = dx * dx + dy2;
            if d2 < 1.0 {
                let t = 1.0 - d2.sqrt();
                let a = ((t * t * 72.0 + 0.5) as u8).min(72);
                if a > 0 {
                    *dst = [[0, 0, 0, a]; 4];
                }
            }
        }
    }
}

pub(crate) fn project_quads(
    params: &Player3dParams<'_>,
    cam: &CameraProjection,
    quads: &[Quad3d],
    inner_quads: &mut Vec<ProjectedQuad>,
    outer_quads: &mut Vec<ProjectedQuad>,
) {
    for &quad in quads {
        if quad.outer_layer {
            let tex = match quad.tex {
                TextureSlot::Skin => Some(params.skin),
                TextureSlot::Cape => params.cape,
                TextureSlot::DefaultElytra => Some(default_elytra_texture()),
            };
            if tex.is_none_or(|t| atlas_is_empty(t, quad.atlas)) {
                continue;
            }
        }
        let mut cam_pts = [Vec3::new(0.0, 0.0, 0.0); 4];
        let mut center_z_sum = 0.0f32;
        let mut behind = false;
        for (i, v) in quad.verts.iter().enumerate() {
            let cv = v.rotate_y(cam.yaw_rad).rotate_x(cam.pitch_rad);
            let zc = cam.cam_dist - cv.z;
            if zc <= 2.0 {
                behind = true;
                break;
            }
            cam_pts[i] = Vec3::new(cv.x, cv.y, zc);
            center_z_sum += zc;
        }
        if behind {
            continue;
        }

        if !quad.double_sided {
            let p0 = Vec3::new(cam_pts[0].x, cam_pts[0].y, cam.cam_dist - cam_pts[0].z);
            let p1 = Vec3::new(cam_pts[1].x, cam_pts[1].y, cam.cam_dist - cam_pts[1].z);
            let p3 = Vec3::new(cam_pts[3].x, cam_pts[3].y, cam.cam_dist - cam_pts[3].z);
            let normal = p1.sub(p0).cross(p3.sub(p0));
            let view_dot = -p0.x * normal.x - p0.y * normal.y + (cam.cam_dist - p0.z) * normal.z;
            if view_dot <= 0.0 {
                continue;
            }
        }

        let uvs: [(f32, f32); 4] = if quad.flip_u {
            [(1.0, 0.0), (0.0, 0.0), (0.0, 1.0), (1.0, 1.0)]
        } else {
            [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)]
        };

        let mut sverts = [ScreenVert {
            sx: 0.0,
            sy: 0.0,
            inv_z: 1.0,
            u_over_z: 0.0,
            v_over_z: 0.0,
        }; 4];

        for i in 0..4 {
            let zc = cam_pts[i].z;
            let inv_z_i = 1.0 / zc;
            let persp = cam.cam_dist * inv_z_i;
            sverts[i] = ScreenVert {
                sx: cam.cx_scr + cam_pts[i].x * cam.px_scale * persp,
                sy: cam.cy_scr + cam_pts[i].y * cam.px_scale * persp,
                inv_z: inv_z_i,
                u_over_z: uvs[i].0 * inv_z_i,
                v_over_z: uvs[i].1 * inv_z_i,
            };
        }

        let pq = ProjectedQuad {
            sverts,
            center_z_cam: center_z_sum * 0.25,
            quad,
        };
        if quad.outer_layer {
            outer_quads.push(pq);
        } else {
            inner_quads.push(pq);
        }
    }

    inner_quads.sort_by(|a, b| a.center_z_cam.total_cmp(&b.center_z_cam));
    outer_quads.sort_by(|a, b| b.center_z_cam.total_cmp(&a.center_z_cam));
}
