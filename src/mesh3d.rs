// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 EggFine. https://github.com/EggFine/neocraft-skin-render
//
// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at
// https://mozilla.org/MPL/2.0/.

//! 3D character cuboid geometry & UV atlas builder,
//! with per-part [`OuterLayerMask`] culling and Minecraft Java Edition 3D Elytra wings.

use std::f32::consts::PI;

use crate::elytra::cape_has_elytra_pixels;
use crate::types::{BackAccessoryMode, Player3dParams, Vec3};

#[derive(Clone, Copy)]
pub(crate) enum TextureSlot {
    Skin,
    Cape,
    DefaultElytra,
}

#[derive(Clone, Copy)]
pub(crate) struct Quad3d {
    pub verts: [Vec3; 4],
    pub atlas: (u32, u32, u32, u32),
    pub shade: f32,
    pub tex: TextureSlot,
    pub double_sided: bool,
    pub outer_layer: bool,
    pub flip_u: bool,
}

#[derive(Clone, Copy)]
struct CuboidSpec {
    left: f32,
    top: f32,
    z_offset: f32,
    w: u32,
    h: u32,
    d: u32,
    u: u32,
    v: u32,
    inflate: f32,
    mirror: bool,
    double_sided: bool,
    outer_layer: bool,
    swing_pivot_x: f32,
    swing_pivot_y: f32,
    swing_pivot_z: f32,
    swing_deg: f32,
    rot_y_deg: f32,
    rot_z_deg: f32,
    flip_cape_180_y: bool,
    tex: TextureSlot,
    tex_scale: u32,
}

fn push_cuboid_quads(out: &mut Vec<Quad3d>, spec: CuboidSpec) {
    let wf = spec.w as f32;
    let hf = spec.h as f32;
    let df = spec.d as f32;
    let inf = spec.inflate;

    let x0 = -inf;
    let x1 = wf + inf;
    let y0 = -inf;
    let y1 = hf + inf;
    let z0 = -df * 0.5 - inf;
    let z1 = df * 0.5 + inf;

    let k = spec.tex_scale.max(1);
    let (u, v, w, h, d) = (spec.u, spec.v, spec.w, spec.h, spec.d);

    type RawFace = ([Vec3; 4], (u32, u32, u32, u32), f32);
    let raw_faces: [RawFace; 6] = [
        (
            [
                Vec3::new(x0, y0, z1),
                Vec3::new(x1, y0, z1),
                Vec3::new(x1, y1, z1),
                Vec3::new(x0, y1, z1),
            ],
            ((u + d) * k, (v + d) * k, w * k, h * k),
            1.00,
        ),
        (
            [
                Vec3::new(x1, y0, z0),
                Vec3::new(x0, y0, z0),
                Vec3::new(x0, y1, z0),
                Vec3::new(x1, y1, z0),
            ],
            ((u + d + w + d) * k, (v + d) * k, w * k, h * k),
            0.80,
        ),
        (
            [
                Vec3::new(x0, y0, z0),
                Vec3::new(x0, y0, z1),
                Vec3::new(x0, y1, z1),
                Vec3::new(x0, y1, z0),
            ],
            (u * k, (v + d) * k, d * k, h * k),
            0.88,
        ),
        (
            [
                Vec3::new(x1, y0, z1),
                Vec3::new(x1, y0, z0),
                Vec3::new(x1, y1, z0),
                Vec3::new(x1, y1, z1),
            ],
            ((u + d + w) * k, (v + d) * k, d * k, h * k),
            0.88,
        ),
        (
            [
                Vec3::new(x0, y0, z0),
                Vec3::new(x1, y0, z0),
                Vec3::new(x1, y0, z1),
                Vec3::new(x0, y0, z1),
            ],
            ((u + d) * k, v * k, w * k, d * k),
            1.06,
        ),
        (
            [
                Vec3::new(x0, y1, z1),
                Vec3::new(x1, y1, z1),
                Vec3::new(x1, y1, z0),
                Vec3::new(x0, y1, z0),
            ],
            ((u + d + w) * k, v * k, w * k, d * k),
            0.62,
        ),
    ];

    let rx_rad = spec.swing_deg * (PI / 180.0);
    let ry_rad = spec.rot_y_deg * (PI / 180.0);
    let rz_rad = spec.rot_z_deg * (PI / 180.0);
    let has_rx = spec.swing_deg.abs() > 1e-4;
    let has_ry = spec.rot_y_deg.abs() > 1e-4;
    let has_rz = spec.rot_z_deg.abs() > 1e-4;
    let has_rot = has_rx || has_ry || has_rz;

    for (mut verts, atlas, shade) in raw_faces {
        let mut flip_u = false;
        if spec.mirror {
            for pt in &mut verts {
                pt.x = wf - pt.x;
            }
            verts.swap(0, 1);
            verts.swap(2, 3);
            flip_u = true;
        }
        if spec.flip_cape_180_y {
            for pt in &mut verts {
                pt.x = wf - pt.x;
                pt.z = -pt.z;
            }
        }

        for pt in &mut verts {
            let mut mx = spec.left + pt.x;
            let mut my = spec.top + pt.y;
            let mut mz = spec.z_offset + pt.z;
            if has_rot {
                let mut rel = Vec3::new(
                    mx - spec.swing_pivot_x,
                    my - spec.swing_pivot_y,
                    mz - spec.swing_pivot_z,
                );
                if has_rx {
                    rel = rel.rotate_x(rx_rad);
                }
                if has_ry {
                    rel = rel.rotate_y(ry_rad);
                }
                if has_rz {
                    rel = rel.rotate_z(rz_rad);
                }
                mx = spec.swing_pivot_x + rel.x;
                my = spec.swing_pivot_y + rel.y;
                mz = spec.swing_pivot_z + rel.z;
            }
            mx -= 8.0;
            my -= 16.0;
            *pt = Vec3::new(mx, my, mz);
        }

        out.push(Quad3d {
            verts,
            atlas,
            shade,
            tex: spec.tex,
            double_sided: spec.double_sided || spec.mirror,
            outer_layer: spec.outer_layer,
            flip_u,
        });
    }
}

fn push_back_accessory_quads(
    params: &Player3dParams<'_>,
    base_spec: CuboidSpec,
    quads: &mut Vec<Quad3d>,
) {
    if !params.show_cape {
        return;
    }
    match params.back_accessory {
        BackAccessoryMode::Cape => {
            if let Some(cape_img) = params.cape {
                let cape_scale = if cape_img.width() >= 64 {
                    (cape_img.width() / 64).max(1)
                } else {
                    1
                };
                push_cuboid_quads(
                    quads,
                    CuboidSpec {
                        left: 3.0,
                        top: 8.0,
                        z_offset: -2.6,
                        w: 10,
                        h: 16,
                        d: 1,
                        u: 0,
                        v: 0,
                        swing_pivot_y: 8.0,
                        swing_pivot_z: -2.6,
                        swing_deg: params.cape_tilt_deg,
                        flip_cape_180_y: true,
                        tex: TextureSlot::Cape,
                        tex_scale: cape_scale,
                        ..base_spec
                    },
                );
            }
        }
        BackAccessoryMode::Elytra => {
            let (tex, tex_scale) = match params.cape.filter(|c| cape_has_elytra_pixels(c)) {
                Some(cape_img) => {
                    let scale = if cape_img.width() >= 64 {
                        (cape_img.width() / 64).max(1)
                    } else {
                        1
                    };
                    (TextureSlot::Cape, scale)
                }
                None => (TextureSlot::DefaultElytra, 1),
            };

            let flutter = ((-params.cape_tilt_deg - 8.0) / 22.0).clamp(-0.2, 1.2);
            let wing_pitch_x = -15.0 - flutter * 9.5;
            let wing_spread_z = 15.0 + flutter * 7.5;
            let wing_yaw_y = 4.0 + flutter * 2.5;

            push_cuboid_quads(
                quads,
                CuboidSpec {
                    left: 3.0,
                    top: 8.0,
                    z_offset: -3.5,
                    w: 10,
                    h: 20,
                    d: 2,
                    u: 22,
                    v: 0,
                    mirror: false,
                    double_sided: true,
                    swing_pivot_x: 13.0,
                    swing_pivot_y: 8.0,
                    swing_pivot_z: -2.6,
                    swing_deg: wing_pitch_x,
                    rot_y_deg: -wing_yaw_y,
                    rot_z_deg: -wing_spread_z,
                    flip_cape_180_y: true,
                    tex,
                    tex_scale,
                    ..base_spec
                },
            );

            push_cuboid_quads(
                quads,
                CuboidSpec {
                    left: 3.0,
                    top: 8.0,
                    z_offset: -3.5,
                    w: 10,
                    h: 20,
                    d: 2,
                    u: 22,
                    v: 0,
                    mirror: true,
                    double_sided: true,
                    swing_pivot_x: 3.0,
                    swing_pivot_y: 8.0,
                    swing_pivot_z: -2.6,
                    swing_deg: wing_pitch_x,
                    rot_y_deg: wing_yaw_y,
                    rot_z_deg: wing_spread_z,
                    flip_cape_180_y: true,
                    tex,
                    tex_scale,
                    ..base_spec
                },
            );
        }
    }
}

fn push_body_part_with_optional_outer(
    quads: &mut Vec<Quad3d>,
    inner: CuboidSpec,
    outer_uv: Option<(u32, u32, f32)>,
) {
    push_cuboid_quads(quads, inner);
    if let Some((u, v, inflate)) = outer_uv {
        push_cuboid_quads(
            quads,
            CuboidSpec {
                u,
                v,
                inflate,
                mirror: false,
                double_sided: true,
                outer_layer: true,
                ..inner
            },
        );
    }
}

fn push_head_and_torso_quads(
    params: &Player3dParams<'_>,
    base_spec: CuboidSpec,
    is_legacy: bool,
    quads: &mut Vec<Quad3d>,
) {
    let mask = params.outer_mask;
    push_body_part_with_optional_outer(
        quads,
        CuboidSpec {
            left: 4.0,
            top: 0.0,
            w: 8,
            h: 8,
            d: 8,
            u: 0,
            v: 0,
            ..base_spec
        },
        mask.hat.then_some((32, 0, 0.5)),
    );
    push_body_part_with_optional_outer(
        quads,
        CuboidSpec {
            left: 4.0,
            top: 8.0,
            w: 8,
            h: 12,
            d: 4,
            u: 16,
            v: 16,
            ..base_spec
        },
        (mask.jacket && !is_legacy).then_some((16, 32, 0.25)),
    );
}

fn push_limb_quads(
    params: &Player3dParams<'_>,
    base_spec: CuboidSpec,
    is_legacy: bool,
    arm_w: u32,
    quads: &mut Vec<Quad3d>,
) {
    let mask = params.outer_mask;
    let r_arm_left = (4 - arm_w) as f32;

    push_body_part_with_optional_outer(
        quads,
        CuboidSpec {
            left: r_arm_left,
            top: 8.0,
            w: arm_w,
            h: 12,
            d: 4,
            u: 40,
            v: 16,
            swing_pivot_y: 10.0,
            swing_deg: params.arm_swing_deg,
            ..base_spec
        },
        (mask.right_sleeve && !is_legacy).then_some((40, 32, 0.25)),
    );
    push_body_part_with_optional_outer(
        quads,
        CuboidSpec {
            left: 12.0,
            top: 8.0,
            w: arm_w,
            h: 12,
            d: 4,
            u: if is_legacy { 40 } else { 32 },
            v: if is_legacy { 16 } else { 48 },
            mirror: is_legacy,
            swing_pivot_y: 10.0,
            swing_deg: -params.arm_swing_deg,
            ..base_spec
        },
        (mask.left_sleeve && !is_legacy).then_some((48, 48, 0.25)),
    );
    push_body_part_with_optional_outer(
        quads,
        CuboidSpec {
            left: 4.0,
            top: 20.0,
            w: 4,
            h: 12,
            d: 4,
            u: 0,
            v: 16,
            swing_pivot_y: 20.0,
            swing_deg: -params.leg_swing_deg,
            ..base_spec
        },
        (mask.right_pant && !is_legacy).then_some((0, 32, 0.25)),
    );
    push_body_part_with_optional_outer(
        quads,
        CuboidSpec {
            left: 8.0,
            top: 20.0,
            w: 4,
            h: 12,
            d: 4,
            u: if is_legacy { 0 } else { 16 },
            v: if is_legacy { 16 } else { 48 },
            mirror: is_legacy,
            swing_pivot_y: 20.0,
            swing_deg: params.leg_swing_deg,
            ..base_spec
        },
        (mask.left_pant && !is_legacy).then_some((0, 48, 0.25)),
    );
}

pub(crate) fn build_player_quads_into(params: &Player3dParams<'_>, quads: &mut Vec<Quad3d>) {
    let skin = params.skin;
    let skin_k = (skin.width() / 64).max(1);
    let is_legacy = skin.height() * 2 <= skin.width() || skin.height() < skin.width();
    let arm_w: u32 = if params.slim && !is_legacy { 3 } else { 4 };

    quads.clear();
    if quads.capacity() < 90 {
        quads.reserve(90 - quads.len());
    }
    let base_spec = CuboidSpec {
        left: 0.0,
        top: 0.0,
        z_offset: 0.0,
        w: 8,
        h: 8,
        d: 8,
        u: 0,
        v: 0,
        inflate: 0.0,
        mirror: false,
        double_sided: false,
        outer_layer: false,
        swing_pivot_x: 0.0,
        swing_pivot_y: 0.0,
        swing_pivot_z: 0.0,
        swing_deg: 0.0,
        rot_y_deg: 0.0,
        rot_z_deg: 0.0,
        flip_cape_180_y: false,
        tex: TextureSlot::Skin,
        tex_scale: skin_k,
    };

    push_head_and_torso_quads(params, base_spec, is_legacy, quads);
    push_limb_quads(params, base_spec, is_legacy, arm_w, quads);
    push_back_accessory_quads(params, base_spec, quads);
}
