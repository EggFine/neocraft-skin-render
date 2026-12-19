// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 EggFine. https://github.com/EggFine/neocraft-skin-render
//
// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at
// https://mozilla.org/MPL/2.0/.

//! Render a skin into PNG files: a head avatar, a thumbnail, a flat sheet and a
//! 3D portrait.
//!
//! ```text
//! cargo run --example render -- <skin.png> [--slim] [--cape <cape.png>] [--out <folder>]
//! ```

use std::path::PathBuf;

use neocraft_skin_render::{
    BackAccessoryMode, DEFAULT_PITCH, DEFAULT_YAW, FlatPose, OuterLayerMask, PortraitExportParams,
    PortraitResolution, decode_png_bytes, render_export_portrait_3d, render_flat_sheet_rgba,
    render_head_rgba, render_skin_thumb_rgba, write_png_file,
};

const USAGE: &str = "usage: render <skin.png> [--slim] [--cape <cape.png>] [--out <folder>]";

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut skin_path = None;
    let mut cape_path = None;
    let mut slim = false;
    let mut out = PathBuf::from(".");

    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--slim" => slim = true,
            "--cape" => cape_path = Some(args.next().ok_or(USAGE)?),
            "--out" => out = args.next().map(PathBuf::from).ok_or(USAGE)?,
            _ => skin_path = Some(arg),
        }
    }

    let skin_path = skin_path.ok_or(USAGE)?;
    let skin = decode_png_bytes(&std::fs::read(&skin_path)?).ok_or("not a valid skin image")?;
    let cape = match cape_path {
        Some(path) => {
            Some(decode_png_bytes(&std::fs::read(&path)?).ok_or("not a valid cape image")?)
        }
        None => None,
    };
    std::fs::create_dir_all(&out)?;

    write_png_file(&out.join("head.png"), &render_head_rgba(&skin))?;
    write_png_file(&out.join("thumb.png"), &render_skin_thumb_rgba(&skin, slim))?;

    let flat = render_flat_sheet_rgba(
        &skin,
        cape.as_ref(),
        slim,
        FlatPose::Both,
        OuterLayerMask::all(),
        cape.is_some(),
        8,
    );
    write_png_file(&out.join("flat.png"), &flat)?;

    let portrait = render_export_portrait_3d(&PortraitExportParams {
        skin: &skin,
        cape: cape.as_ref(),
        slim,
        outer_mask: OuterLayerMask::all(),
        show_cape: cape.is_some(),
        back_accessory: BackAccessoryMode::Cape,
        yaw_deg: DEFAULT_YAW,
        pitch_deg: DEFAULT_PITCH,
        arm_swing_deg: 0.0,
        leg_swing_deg: 0.0,
        cape_tilt_deg: -8.0,
        resolution: PortraitResolution::Px1024,
        include_shadow: true,
    });
    write_png_file(&out.join("3d.png"), &portrait)?;

    println!(
        "wrote head.png, thumb.png, flat.png and 3d.png to {}",
        out.display()
    );
    Ok(())
}
