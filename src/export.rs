// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 EggFine. https://github.com/EggFine/neocraft-skin-render
//
// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at
// https://mozilla.org/MPL/2.0/.

//! High-resolution transparent PNG export renderers for the 3D/2D skin wardrobe stage:
//! - 3D portrait (`512` / `1024` / `2048` px tall, optional contact ground shadow),
//! - Crisp nearest-neighbor head avatar (`64` / `256` / `512` px square, honoring hat toggle),
//! - 2D flat unfolded sheet (`Both` / `Front` / `Back`, crisp nearest-neighbor scaling).

use std::path::Path;

use image::codecs::png::PngEncoder;
use image::{ExtendedColorType, ImageEncoder as _, RgbaImage};

use crate::canvas2d::{FlatPose, render_flat_sheet_rgba};
use crate::raster3d::{render_3d_player_rgba, render_3d_player_rgba_with_scratch};
use crate::scratch::RasterScratch;
use crate::types::{BackAccessoryMode, OuterLayerMask, Player3dParams};
use crate::{BlitSpec, blit_region};

/// Crisp nearest-neighbor block size (pixels per skin texel) for 2D flat PNG export.
/// Divisible by 1, 2, 3, 4, 6, 8, 12, and 24 so standard `64x64` and HD skins align cleanly.
pub const FLAT_EXPORT_BLOCK_PX: u32 = 24;

/// Which export output to generate from the wardrobe preview stage.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SkinExportKind {
    #[default]
    Portrait3d,
    AvatarHead,
    FlatSheet,
}

impl SkinExportKind {
    pub const fn as_index(self) -> usize {
        match self {
            Self::Portrait3d => 0,
            Self::AvatarHead => 1,
            Self::FlatSheet => 2,
        }
    }

    pub const fn from_index(ix: usize) -> Self {
        match ix {
            1 => Self::AvatarHead,
            2 => Self::FlatSheet,
            _ => Self::Portrait3d,
        }
    }
}

/// Selectable height presets for transparent 3D portrait PNG export (3:4 aspect ratio).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PortraitResolution {
    Px512,
    #[default]
    Px1024,
    Px2048,
}

impl PortraitResolution {
    pub const fn as_index(self) -> usize {
        match self {
            Self::Px512 => 0,
            Self::Px1024 => 1,
            Self::Px2048 => 2,
        }
    }

    pub const fn from_index(ix: usize) -> Self {
        match ix {
            0 => Self::Px512,
            2 => Self::Px2048,
            _ => Self::Px1024,
        }
    }

    pub const fn height(self) -> u32 {
        match self {
            Self::Px512 => 512,
            Self::Px1024 => 1024,
            Self::Px2048 => 2048,
        }
    }

    pub const fn dimensions(self) -> (u32, u32) {
        let h = self.height();
        ((h * 3) / 4, h)
    }
}

/// Selectable square size presets for crisp nearest-neighbor head avatar PNG export.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AvatarResolution {
    Px64,
    #[default]
    Px256,
    Px512,
}

impl AvatarResolution {
    pub const fn as_index(self) -> usize {
        match self {
            Self::Px64 => 0,
            Self::Px256 => 1,
            Self::Px512 => 2,
        }
    }

    pub const fn from_index(ix: usize) -> Self {
        match ix {
            0 => Self::Px64,
            2 => Self::Px512,
            _ => Self::Px256,
        }
    }

    pub const fn size(self) -> u32 {
        match self {
            Self::Px64 => 64,
            Self::Px256 => 256,
            Self::Px512 => 512,
        }
    }
}

/// Snapshot of 3D stage settings used for off-thread HD transparent portrait rendering.
pub struct PortraitExportParams<'a> {
    pub skin: &'a RgbaImage,
    pub cape: Option<&'a RgbaImage>,
    pub slim: bool,
    pub outer_mask: OuterLayerMask,
    pub show_cape: bool,
    pub back_accessory: BackAccessoryMode,
    pub yaw_deg: f32,
    pub pitch_deg: f32,
    pub arm_swing_deg: f32,
    pub leg_swing_deg: f32,
    pub cape_tilt_deg: f32,
    pub resolution: PortraitResolution,
    pub include_shadow: bool,
}

fn portrait_to_player_params<'a>(params: &PortraitExportParams<'a>) -> Player3dParams<'a> {
    let (width, height) = params.resolution.dimensions();
    let scale_factor = (height as f32 / 420.0).max(1.0);
    Player3dParams {
        skin: params.skin,
        cape: params.cape,
        slim: params.slim,
        outer_mask: params.outer_mask,
        show_cape: params.show_cape,
        back_accessory: params.back_accessory,
        include_shadow: params.include_shadow,
        yaw_deg: params.yaw_deg,
        pitch_deg: params.pitch_deg,
        arm_swing_deg: params.arm_swing_deg,
        leg_swing_deg: params.leg_swing_deg,
        cape_tilt_deg: params.cape_tilt_deg,
        width,
        height,
        scale_factor,
        zoom: 1.0,
    }
}

/// Render a full-body transparent 3D portrait PNG reusing a caller-owned [`RasterScratch`].
pub fn render_export_portrait_3d_with_scratch(
    params: &PortraitExportParams<'_>,
    scratch: &mut RasterScratch,
) -> RgbaImage {
    render_3d_player_rgba_with_scratch(&portrait_to_player_params(params), scratch)
}

/// Render a full-body transparent 3D portrait PNG preserving stage framing & perspective.
pub fn render_export_portrait_3d(params: &PortraitExportParams<'_>) -> RgbaImage {
    render_3d_player_rgba(&portrait_to_player_params(params))
}

/// Render a crisp nearest-neighbor square head avatar (`side x side`),
/// optionally compositing the outer hat layer `(40, 8, 8, 8)`.
pub fn render_export_head_rgba(skin: &RgbaImage, show_hat: bool, side: u32) -> RgbaImage {
    let out_side = side.clamp(16, 2048);
    let mut out = RgbaImage::new(out_side, out_side);
    if skin.width() >= 64 && skin.height() >= 32 {
        let k = (skin.width() / 64).max(1);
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
        if show_hat {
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
        }
    } else if skin.width() > 0 && skin.height() > 0 {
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

/// Render a crisp nearest-neighbor 2D flat sheet PNG (`Both` / `Front` / `Back`).
pub fn render_export_flat_sheet_rgba(
    skin: &RgbaImage,
    cape: Option<&RgbaImage>,
    slim: bool,
    pose: FlatPose,
    outer_mask: OuterLayerMask,
    show_cape: bool,
) -> RgbaImage {
    render_flat_sheet_rgba(
        skin,
        cape,
        slim,
        pose,
        outer_mask,
        show_cape,
        FLAT_EXPORT_BLOCK_PX,
    )
}

/// Encode an `RgbaImage` into straight-alpha PNG bytes.
pub fn encode_png_rgba(img: &RgbaImage) -> Result<Vec<u8>, String> {
    let mut buf = Vec::new();
    let encoder = PngEncoder::new(&mut buf);
    encoder
        .write_image(
            img.as_raw(),
            img.width(),
            img.height(),
            ExtendedColorType::Rgba8,
        )
        .map_err(|err| err.to_string())?;
    Ok(buf)
}

/// Encode `img` as PNG and write it safely to `path` (creating parent directories if needed).
pub fn write_png_file(path: &Path, img: &RgbaImage) -> Result<(), String> {
    let bytes = encode_png_rgba(img)?;
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(|err| err.to_string())?;
    }
    std::fs::write(path, &bytes).map_err(|err| err.to_string())
}

fn sanitize_filename_stem(raw: Option<&str>) -> String {
    let Some(name) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return "skin".to_string();
    };
    let sanitized: String = name
        .chars()
        .map(|ch| match ch {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    let trimmed = sanitized.trim_matches([' ', '.', '_']);
    if trimmed.is_empty() {
        "skin".to_string()
    } else {
        trimmed.to_string()
    }
}

/// Build a descriptive, filesystem-safe default PNG filename for the Save As dialog.
pub fn suggested_export_filename(
    owner_name: Option<&str>,
    kind: SkinExportKind,
    portrait_res: PortraitResolution,
    avatar_res: AvatarResolution,
    pose: FlatPose,
) -> String {
    let stem = sanitize_filename_stem(owner_name);
    match kind {
        SkinExportKind::Portrait3d => format!("{stem}-3d-{}px.png", portrait_res.height()),
        SkinExportKind::AvatarHead => format!("{stem}-avatar-{}px.png", avatar_res.size()),
        SkinExportKind::FlatSheet => {
            let side = match pose {
                FlatPose::Both => "both",
                FlatPose::Front => "front",
                FlatPose::Back => "back",
            };
            format!("{stem}-flat-{side}.png")
        }
    }
}
