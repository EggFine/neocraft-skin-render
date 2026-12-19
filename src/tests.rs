// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 EggFine. https://github.com/EggFine/neocraft-skin-render
//
// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at
// https://mozilla.org/MPL/2.0/.

//! Unit tests for 2D/3D skin rendering, scratch buffer reuse, pool recycling, and PNG export.

use image::{Rgba, RgbaImage};

use crate::raster3d::rasterize_scene;
use crate::resolve::{resolve_samples, resolve_samples_cropped};
use crate::*;

fn fill_rect(img: &mut RgbaImage, x0: u32, y0: u32, w: u32, h: u32, color: [u8; 4]) {
    for y in y0..(y0 + h) {
        for x in x0..(x0 + w) {
            img.put_pixel(x, y, Rgba(color));
        }
    }
}

/// Build a 64x64 synthetic classic skin with distinct opaque inner regions (no duplicate PNG asset needed).
fn synthetic_classic_skin() -> RgbaImage {
    let mut skin = RgbaImage::new(64, 64);
    fill_rect(&mut skin, 0, 0, 32, 16, [215, 172, 136, 255]); // Head
    fill_rect(&mut skin, 0, 16, 16, 16, [55, 70, 155, 255]); // Right leg
    fill_rect(&mut skin, 16, 16, 24, 16, [30, 150, 175, 255]); // Torso (teal)
    fill_rect(&mut skin, 40, 16, 16, 16, [40, 145, 165, 255]); // Right arm
    fill_rect(&mut skin, 16, 48, 16, 16, [55, 70, 155, 255]); // Left leg
    fill_rect(&mut skin, 32, 48, 16, 16, [40, 145, 165, 255]); // Left arm
    skin
}

/// Build a 64x64 synthetic slim skin (3px arms).
fn synthetic_slim_skin() -> RgbaImage {
    let mut skin = RgbaImage::new(64, 64);
    fill_rect(&mut skin, 0, 0, 32, 16, [230, 190, 160, 255]);
    fill_rect(&mut skin, 0, 16, 16, 16, [95, 75, 55, 255]);
    fill_rect(&mut skin, 16, 16, 24, 16, [95, 165, 75, 255]);
    fill_rect(&mut skin, 40, 16, 14, 16, [110, 175, 85, 255]);
    fill_rect(&mut skin, 16, 48, 16, 16, [95, 75, 55, 255]);
    fill_rect(&mut skin, 32, 48, 14, 16, [110, 175, 85, 255]);
    skin
}

fn synthetic_outer_layer_skin() -> RgbaImage {
    let mut skin = RgbaImage::new(64, 64);
    let inner = [120, 120, 120, 255];
    fill_rect(&mut skin, 0, 0, 32, 16, inner);
    fill_rect(&mut skin, 0, 16, 64, 16, inner);
    fill_rect(&mut skin, 16, 48, 32, 16, inner);

    fill_rect(&mut skin, 32, 0, 32, 16, [240, 30, 30, 255]); // Hat
    fill_rect(&mut skin, 16, 32, 24, 16, [30, 230, 40, 255]); // Jacket
    fill_rect(&mut skin, 40, 32, 16, 16, [30, 80, 245, 255]); // Right Sleeve
    fill_rect(&mut skin, 48, 48, 16, 16, [245, 230, 20, 255]); // Left Sleeve
    fill_rect(&mut skin, 0, 32, 16, 16, [235, 30, 220, 255]); // Right Pant
    fill_rect(&mut skin, 0, 48, 16, 16, [20, 225, 235, 255]); // Left Pant
    skin
}

#[test]
fn head_and_thumb_renderers_produce_non_empty_pixel_art() {
    let steve = synthetic_classic_skin();
    let alex = synthetic_slim_skin();
    let head = render_head_rgba(&steve);
    assert_eq!((head.width(), head.height()), (64, 64));
    assert_eq!(head.get_pixel(32, 32).0[3], 255);

    let classic_thumb = render_skin_thumb_rgba(&steve, false);
    let slim_thumb = render_skin_thumb_rgba(&alex, true);
    assert_eq!((classic_thumb.width(), classic_thumb.height()), (96, 192));
    assert_eq!((slim_thumb.width(), slim_thumb.height()), (96, 192));
    assert_eq!(classic_thumb.get_pixel(2, 10 * 6).0[3], 255);
    assert_eq!(slim_thumb.get_pixel(2, 10 * 6).0[3], 0);
    assert_eq!(slim_thumb.get_pixel(8, 10 * 6).0[3], 255);
}

#[test]
fn player_3d_projection_draws_character_and_back_cape() {
    let steve = synthetic_classic_skin();
    let mut cape = RgbaImage::new(64, 32);
    fill_rect(&mut cape, 1, 1, 10, 16, [220, 30, 40, 255]);

    let front = render_3d_player_rgba(&Player3dParams {
        skin: &steve,
        cape: Some(&cape),
        slim: false,
        outer_mask: OuterLayerMask::all(),
        show_cape: true,
        back_accessory: BackAccessoryMode::Cape,
        include_shadow: true,
        yaw_deg: 0.0,
        pitch_deg: 0.0,
        arm_swing_deg: 0.0,
        leg_swing_deg: 0.0,
        cape_tilt_deg: -8.0,
        width: 200,
        height: 280,
        scale_factor: 1.0,
        zoom: 1.0,
    });
    let mid_front = front.get_pixel(100, 125).0;
    assert_eq!(mid_front[3], 255);
    assert!(
        mid_front[0] < 200 || mid_front[2] > 60,
        "front view should show torso, not red cape"
    );

    let back = render_3d_player_rgba(&Player3dParams {
        skin: &steve,
        cape: Some(&cape),
        slim: false,
        outer_mask: OuterLayerMask::all(),
        show_cape: true,
        back_accessory: BackAccessoryMode::Cape,
        include_shadow: true,
        yaw_deg: 180.0,
        pitch_deg: 0.0,
        arm_swing_deg: 0.0,
        leg_swing_deg: 0.0,
        cape_tilt_deg: -8.0,
        width: 200,
        height: 280,
        scale_factor: 1.0,
        zoom: 1.0,
    });
    let mid_back = back.get_pixel(100, 125).0;
    assert_eq!(mid_back[3], 255);
    assert!(
        mid_back[0] > 180 && mid_back[1] < 50,
        "back view should show cape pixel: {mid_back:?}"
    );
}

#[test]
fn flat_sheet_renders_both_front_and_back() {
    let steve = synthetic_classic_skin();
    let sheet = render_flat_sheet_rgba(
        &steve,
        None,
        false,
        FlatPose::Both,
        OuterLayerMask::all(),
        true,
        4,
    );
    assert_eq!((sheet.width(), sheet.height()), (41 * 4, 38 * 4));
    let non_transparent = sheet.pixels().filter(|p| p.0[3] > 0).count();
    assert!(non_transparent > 1000);
}

#[test]
fn corrupt_and_malformed_png_inputs_return_none_safely() {
    assert!(decode_png_bytes(&[]).is_none());
    assert!(decode_png_bytes(b"not a png at all!!").is_none());
    assert!(decode_png_bytes(b"\x89PNG\r\n\x1a\ntruncated").is_none());
    assert!(decode_data_url_png("").is_none());
    assert!(decode_data_url_png("data:image/png;base64,!!!invalid!!!").is_none());
    assert!(decode_data_url_png("data:image/png;base64,YWJjZA==").is_none());
}

#[test]
fn rgss_silhouette_edges_have_antialiased_intermediate_alpha() {
    let steve = synthetic_classic_skin();
    let img = render_3d_player_rgba(&Player3dParams {
        skin: &steve,
        cape: None,
        slim: false,
        outer_mask: OuterLayerMask::all(),
        show_cape: false,
        back_accessory: BackAccessoryMode::Cape,
        include_shadow: true,
        yaw_deg: DEFAULT_YAW,
        pitch_deg: DEFAULT_PITCH,
        arm_swing_deg: 0.0,
        leg_swing_deg: 0.0,
        cape_tilt_deg: -8.0,
        width: 450,
        height: 600,
        scale_factor: 1.5,
        zoom: 1.0,
    });

    let y_limit = (img.height() * 7) / 10;
    let mut partial_alpha = 0usize;
    let mut distinct_levels = [false; 256];
    let mut solid_pixels = 0usize;

    for y in 0..y_limit {
        for x in 0..img.width() {
            let a = img.get_pixel(x, y).0[3];
            if a == 255 {
                solid_pixels += 1;
            } else if a > 0 {
                partial_alpha += 1;
                distinct_levels[a as usize] = true;
            }
        }
    }

    let level_count = distinct_levels.iter().filter(|&&seen| seen).count();
    assert!(solid_pixels > 15_000);
    assert!(partial_alpha > 200);
    assert!(level_count >= 3);
}

#[test]
fn premultiplied_resolve_has_no_dark_fringe_on_bright_edges() {
    let mut white_skin = RgbaImage::new(64, 64);
    for px in white_skin.pixels_mut() {
        *px = Rgba([255, 255, 255, 255]);
    }

    let img = render_3d_player_rgba(&Player3dParams {
        skin: &white_skin,
        cape: None,
        slim: false,
        outer_mask: OuterLayerMask::none(),
        show_cape: false,
        back_accessory: BackAccessoryMode::Cape,
        include_shadow: true,
        yaw_deg: DEFAULT_YAW,
        pitch_deg: DEFAULT_PITCH,
        arm_swing_deg: 0.0,
        leg_swing_deg: 0.0,
        cape_tilt_deg: -8.0,
        width: 360,
        height: 480,
        scale_factor: 1.0,
        zoom: 1.0,
    });

    let y_limit = (img.height() * 65) / 100;
    let mut edge_pixels = 0usize;
    for y in 0..y_limit {
        for x in 0..img.width() {
            let [r, g, b, a] = img.get_pixel(x, y).0;
            if a > 0 && a < 255 {
                edge_pixels += 1;
                assert!(r >= 155 && g >= 155 && b >= 155);
            }
        }
    }
    assert!(edge_pixels > 100);
}

#[test]
fn raster_scratch_reuses_exact_heap_allocations_and_is_deterministic() {
    let steve = synthetic_classic_skin();
    let base = Player3dParams {
        skin: &steve,
        cape: None,
        slim: false,
        outer_mask: OuterLayerMask::all(),
        show_cape: false,
        back_accessory: BackAccessoryMode::Cape,
        include_shadow: true,
        yaw_deg: DEFAULT_YAW,
        pitch_deg: DEFAULT_PITCH,
        arm_swing_deg: 24.0,
        leg_swing_deg: 20.0,
        cape_tilt_deg: -18.0,
        width: 360,
        height: 480,
        scale_factor: 1.5,
        zoom: 1.0,
    };

    let mut scratch = RasterScratch::new();
    let frame1 = render_3d_player_rgba_with_scratch(&base, &mut scratch);
    let ptrs_after_first = scratch.buffer_addresses();
    let cap_after_first = scratch.capacity_pixels();
    assert!(cap_after_first >= 360 * 480);
    assert!(scratch.allocated_bytes() >= 360 * 480 * 32);

    // Same-size animated pose must reuse identical heap pointers with zero reallocations
    // and leave zero ghost pixels compared to a fresh render.
    let turned = Player3dParams {
        yaw_deg: 95.0,
        arm_swing_deg: -30.0,
        ..base
    };
    let turned_reused = render_3d_player_rgba_with_scratch(&turned, &mut scratch);
    let turned_fresh = render_3d_player_rgba(&turned);
    assert_eq!(turned_reused.as_raw(), turned_fresh.as_raw());
    assert_eq!(
        scratch.buffer_addresses(),
        ptrs_after_first,
        "same-size frame must reuse exact heap allocations"
    );

    // Smaller viewport resize must also reuse the already-allocated buffer capacity.
    let smaller = Player3dParams {
        width: 240,
        height: 320,
        ..base
    };
    let smaller_reused = render_3d_player_rgba_with_scratch(&smaller, &mut scratch);
    let smaller_fresh = render_3d_player_rgba(&smaller);
    assert_eq!(smaller_reused.as_raw(), smaller_fresh.as_raw());
    assert_eq!(
        scratch.buffer_addresses(),
        ptrs_after_first,
        "shrinking viewport must reuse retained scratch capacity without reallocating"
    );

    // Returning to initial pose must be bit-for-bit deterministic.
    let frame2 = render_3d_player_rgba_with_scratch(&base, &mut scratch);
    assert_eq!(frame1.as_raw(), frame2.as_raw());
    assert_eq!(scratch.buffer_addresses(), ptrs_after_first);

    scratch.shrink();
    assert_eq!(scratch.capacity_pixels(), 0);
    assert_eq!(scratch.allocated_bytes(), 0);
}

#[test]
fn raster_scratch_pool_recycles_buffers_across_leases_and_drops() {
    let steve = synthetic_classic_skin();
    let params = Player3dParams {
        skin: &steve,
        cape: None,
        slim: false,
        outer_mask: OuterLayerMask::all(),
        show_cape: false,
        back_accessory: BackAccessoryMode::Cape,
        include_shadow: true,
        yaw_deg: DEFAULT_YAW,
        pitch_deg: DEFAULT_PITCH,
        arm_swing_deg: 0.0,
        leg_swing_deg: 0.0,
        cape_tilt_deg: -8.0,
        width: 200,
        height: 260,
        scale_factor: 1.0,
        zoom: 1.0,
    };

    let pool = RasterScratchPool::new(2);
    assert_eq!(pool.pooled_len(), 0);

    let first_ptrs = {
        let mut lease = pool.checkout();
        let _ = render_3d_player_rgba_with_scratch(&params, &mut lease);
        lease.buffer_addresses()
    };
    assert_eq!(pool.pooled_len(), 1);

    let second_ptrs = {
        let mut lease = pool.checkout();
        assert_eq!(pool.pooled_len(), 0);
        let _ = render_3d_player_rgba_with_scratch(&params, &mut lease);
        lease.buffer_addresses()
    };
    assert_eq!(pool.pooled_len(), 1);
    assert_eq!(
        first_ptrs, second_ptrs,
        "pool checkout must return the exact previously allocated scratch buffer"
    );

    pool.shrink_all();
    assert_eq!(pool.pooled_len(), 0);
}

#[test]
fn cropped_resolve_matches_full_frame_pixel_for_pixel() {
    let steve = synthetic_classic_skin();
    let params = Player3dParams {
        skin: &steve,
        cape: None,
        slim: false,
        outer_mask: OuterLayerMask::all(),
        show_cape: false,
        back_accessory: BackAccessoryMode::Cape,
        include_shadow: true,
        yaw_deg: DEFAULT_YAW,
        pitch_deg: DEFAULT_PITCH,
        arm_swing_deg: 24.0,
        leg_swing_deg: 20.0,
        cape_tilt_deg: -14.0,
        width: 320,
        height: 440,
        scale_factor: 1.5,
        zoom: 1.0,
    };
    let mut scratch = RasterScratch::default();
    let (buf_w, buf_h) = rasterize_scene(&params, &mut scratch);
    let full = resolve_samples::<false>(&scratch.samples, buf_w, buf_h, scratch.prev_dirty);
    let (cropped, (ox, oy), (cw, ch)) =
        resolve_samples_cropped::<false>(&scratch.samples, buf_w, buf_h, scratch.prev_dirty);

    assert_eq!((cropped.width(), cropped.height()), (cw, ch));
    assert!((cw * ch) < (buf_w * buf_h));
    for y in 0..buf_h {
        for x in 0..buf_w {
            let full_px = full.get_pixel(x, y).0;
            if x >= ox && x < ox + cw && y >= oy && y < oy + ch {
                assert_eq!(cropped.get_pixel(x - ox, y - oy).0, full_px);
            } else {
                assert_eq!(full_px, [0, 0, 0, 0]);
            }
        }
    }
}

#[test]
fn outer_layer_mask_culls_individual_parts_in_3d_and_2d() {
    assert!(OuterLayerMask::all().any());
    assert!(!OuterLayerMask::none().any());
    assert_eq!(OuterLayerMask::from_bool(true), OuterLayerMask::all());
    assert_eq!(OuterLayerMask::from_bool(false), OuterLayerMask::none());

    let skin = synthetic_outer_layer_skin();
    let render_3d = |mask: OuterLayerMask| {
        render_3d_player_rgba(&Player3dParams {
            skin: &skin,
            cape: None,
            slim: false,
            outer_mask: mask,
            show_cape: false,
            back_accessory: BackAccessoryMode::Cape,
            include_shadow: false,
            yaw_deg: 0.0,
            pitch_deg: 0.0,
            arm_swing_deg: 0.0,
            leg_swing_deg: 0.0,
            cape_tilt_deg: -8.0,
            width: 240,
            height: 320,
            scale_factor: 1.0,
            zoom: 1.0,
        })
    };

    type Sample3d = (&'static str, OuterLayerMask, (u32, u32), [u8; 3]);
    let samples_3d: [Sample3d; 6] = [
        (
            "hat",
            OuterLayerMask {
                hat: true,
                ..OuterLayerMask::none()
            },
            (120, 68),
            [240, 30, 30],
        ),
        (
            "jacket",
            OuterLayerMask {
                jacket: true,
                ..OuterLayerMask::none()
            },
            (120, 142),
            [30, 230, 40],
        ),
        (
            "right_sleeve",
            OuterLayerMask {
                right_sleeve: true,
                ..OuterLayerMask::none()
            },
            (76, 142),
            [30, 80, 245],
        ),
        (
            "left_sleeve",
            OuterLayerMask {
                left_sleeve: true,
                ..OuterLayerMask::none()
            },
            (164, 142),
            [245, 230, 20],
        ),
        (
            "right_pant",
            OuterLayerMask {
                right_pant: true,
                ..OuterLayerMask::none()
            },
            (105, 228),
            [235, 30, 220],
        ),
        (
            "left_pant",
            OuterLayerMask {
                left_pant: true,
                ..OuterLayerMask::none()
            },
            (135, 228),
            [20, 225, 235],
        ),
    ];

    let none_3d = render_3d(OuterLayerMask::none());
    for (_, _, (sx, sy), _) in samples_3d {
        let px = none_3d.get_pixel(sx, sy).0;
        assert_eq!(px[3], 255);
        assert!((px[0] as i32 - px[1] as i32).abs() <= 4);
    }

    for (active_idx, &(_, mask, _, expected_rgb)) in samples_3d.iter().enumerate() {
        let frame = render_3d(mask);
        for (i, &(_, _, (sx, sy), _)) in samples_3d.iter().enumerate() {
            let px = frame.get_pixel(sx, sy).0;
            if i == active_idx {
                assert!((px[0] as i32 - expected_rgb[0] as i32).abs() <= 10);
                assert!((px[1] as i32 - expected_rgb[1] as i32).abs() <= 10);
                assert!((px[2] as i32 - expected_rgb[2] as i32).abs() <= 10);
            } else {
                assert!((px[0] as i32 - px[1] as i32).abs() <= 4);
            }
        }
    }
}

#[test]
fn elytra_renders_with_default_fallback_and_equipped_cape_texture() {
    let steve = synthetic_classic_skin();
    let render_with = |cape: Option<&RgbaImage>, show_cape: bool, tilt: f32| {
        render_3d_player_rgba(&Player3dParams {
            skin: &steve,
            cape,
            slim: false,
            outer_mask: OuterLayerMask::all(),
            show_cape,
            back_accessory: BackAccessoryMode::Elytra,
            include_shadow: false,
            yaw_deg: 180.0,
            pitch_deg: 0.0,
            arm_swing_deg: 0.0,
            leg_swing_deg: 0.0,
            cape_tilt_deg: tilt,
            width: 240,
            height: 320,
            scale_factor: 1.0,
            zoom: 1.0,
        })
    };

    let no_wings = render_with(None, false, -8.0);
    let default_wings = render_with(None, true, -8.0);
    let walking_wings = render_with(None, true, -28.0);

    let count_diff = |a: &RgbaImage, b: &RgbaImage| -> usize {
        a.pixels()
            .zip(b.pixels())
            .filter(|(pa, pb)| pa.0 != pb.0)
            .count()
    };
    assert!(count_diff(&no_wings, &default_wings) > 1500);
    assert!(count_diff(&default_wings, &walking_wings) > 400);

    let mut custom_elytra_cape = RgbaImage::new(64, 32);
    fill_rect(&mut custom_elytra_cape, 24, 2, 10, 20, [20, 220, 60, 255]);
    let cape_wings = render_with(Some(&custom_elytra_cape), true, -8.0);
    let green_wing_pixels = cape_wings
        .pixels()
        .filter(|p| p.0[3] == 255 && p.0[1] > 170 && p.0[0] < 50 && p.0[2] < 90)
        .count();
    assert!(green_wing_pixels > 1000);
}

#[test]
fn portrait_avatar_and_flat_exports_roundtrip_cleanly() {
    let steve = synthetic_classic_skin();
    let mut scratch = RasterScratch::new();
    let with_shadow = render_export_portrait_3d_with_scratch(
        &PortraitExportParams {
            skin: &steve,
            cape: None,
            slim: false,
            outer_mask: OuterLayerMask::all(),
            show_cape: true,
            back_accessory: BackAccessoryMode::Elytra,
            yaw_deg: DEFAULT_YAW,
            pitch_deg: DEFAULT_PITCH,
            arm_swing_deg: 0.0,
            leg_swing_deg: 0.0,
            cape_tilt_deg: -8.0,
            resolution: PortraitResolution::Px512,
            include_shadow: true,
        },
        &mut scratch,
    );
    assert_eq!((with_shadow.width(), with_shadow.height()), (384, 512));
    let png_bytes = encode_png_rgba(&with_shadow).expect("png encode succeeds");
    let decoded = decode_png_bytes(&png_bytes).expect("png decode succeeds");
    assert_eq!(decoded.as_raw(), with_shadow.as_raw());

    let head_256 = render_export_head_rgba(&steve, false, AvatarResolution::Px256.size());
    assert_eq!((head_256.width(), head_256.height()), (256, 256));

    let flat_front = render_export_flat_sheet_rgba(
        &steve,
        None,
        false,
        FlatPose::Front,
        OuterLayerMask::all(),
        false,
    );
    assert_eq!(
        (flat_front.width(), flat_front.height()),
        (22 * FLAT_EXPORT_BLOCK_PX, 38 * FLAT_EXPORT_BLOCK_PX)
    );

    assert_eq!(
        suggested_export_filename(
            Some("Player:One*"),
            SkinExportKind::Portrait3d,
            PortraitResolution::Px1024,
            AvatarResolution::Px256,
            FlatPose::Both,
        ),
        "Player_One-3d-1024px.png"
    );
}

#[test]
fn cropped_frame_matches_full_render_in_both_channel_orders() {
    let skin = synthetic_classic_skin();
    let params = Player3dParams {
        skin: &skin,
        cape: None,
        slim: false,
        outer_mask: OuterLayerMask::all(),
        show_cape: false,
        back_accessory: BackAccessoryMode::Cape,
        include_shadow: true,
        yaw_deg: DEFAULT_YAW,
        pitch_deg: DEFAULT_PITCH,
        arm_swing_deg: 0.0,
        leg_swing_deg: 0.0,
        cape_tilt_deg: -8.0,
        width: 200,
        height: 280,
        scale_factor: 1.0,
        zoom: 1.0,
    };
    let full = render_3d_player_rgba(&params);
    let mut scratch = RasterScratch::new();
    let rgba = render_3d_player_cropped_with_scratch(&params, &mut scratch, ChannelOrder::Rgba);
    let bgra = render_3d_player_cropped_with_scratch(&params, &mut scratch, ChannelOrder::Bgra);

    assert_eq!(rgba.order, ChannelOrder::Rgba);
    assert_eq!(bgra.order, ChannelOrder::Bgra);
    assert_eq!(rgba.size, (rgba.pixels.width(), rgba.pixels.height()));
    assert_eq!((rgba.origin, rgba.size), (bgra.origin, bgra.size));
    assert!(
        rgba.size.0 < full.width() && rgba.size.1 < full.height(),
        "crop should trim margins"
    );

    let mut opaque = 0;
    for (x, y, px) in rgba.pixels.enumerate_pixels() {
        let [r, g, b, a] = px.0;
        // The crop is a window onto the full frame...
        assert_eq!(
            full.get_pixel(rgba.origin.0 + x, rgba.origin.1 + y).0,
            [r, g, b, a]
        );
        // ...and the BGRA frame is the same pixels with red and blue swapped.
        assert_eq!(bgra.pixels.get_pixel(x, y).0, [b, g, r, a]);
        opaque += usize::from(a == 255);
    }
    assert!(
        opaque > 1_000,
        "the character should be drawn, got {opaque} opaque pixels"
    );
}
