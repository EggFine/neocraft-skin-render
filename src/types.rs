// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 EggFine. https://github.com/EggFine/neocraft-skin-render
//
// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at
// https://mozilla.org/MPL/2.0/.

//! Public 3D skin rendering parameters and lightweight vector math primitives.

use image::RgbaImage;

/// Per-part visibility toggles for the Minecraft skin outer (second) layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct OuterLayerMask {
    pub hat: bool,
    pub jacket: bool,
    pub left_sleeve: bool,
    pub right_sleeve: bool,
    pub left_pant: bool,
    pub right_pant: bool,
}

impl Default for OuterLayerMask {
    fn default() -> Self {
        Self::all()
    }
}

impl OuterLayerMask {
    pub const fn all() -> Self {
        Self {
            hat: true,
            jacket: true,
            left_sleeve: true,
            right_sleeve: true,
            left_pant: true,
            right_pant: true,
        }
    }

    pub const fn none() -> Self {
        Self {
            hat: false,
            jacket: false,
            left_sleeve: false,
            right_sleeve: false,
            left_pant: false,
            right_pant: false,
        }
    }

    pub const fn from_bool(enabled: bool) -> Self {
        if enabled { Self::all() } else { Self::none() }
    }

    pub const fn any(self) -> bool {
        self.hat
            || self.jacket
            || self.left_sleeve
            || self.right_sleeve
            || self.left_pant
            || self.right_pant
    }
}

/// Back accessory preview mode for the 3D character.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum BackAccessoryMode {
    #[default]
    Cape,
    Elytra,
}

/// Parameters for rendering a 3D Minecraft player frame.
pub struct Player3dParams<'a> {
    pub skin: &'a RgbaImage,
    pub cape: Option<&'a RgbaImage>,
    pub slim: bool,
    pub outer_mask: OuterLayerMask,
    pub show_cape: bool,
    pub back_accessory: BackAccessoryMode,
    /// Whether to draw the soft elliptical contact shadow under the character's feet.
    pub include_shadow: bool,
    pub yaw_deg: f32,
    pub pitch_deg: f32,
    /// Right-arm X rotation in degrees (left arm swings opposite).
    pub arm_swing_deg: f32,
    /// Left-leg X rotation in degrees (right leg swings opposite).
    pub leg_swing_deg: f32,
    /// Cape X rotation in degrees (`-8` at rest, `-12..-30` walking).
    pub cape_tilt_deg: f32,
    pub width: u32,
    pub height: u32,
    /// Display scale factor (for example `1.0`, `1.5` or `2.0`), so the camera
    /// perspective looks the same on every display.
    pub scale_factor: f32,
    /// Interactive camera zoom multiplier (`1.0` = default fit, clamped `0.65..=1.75`).
    pub zoom: f32,
}

#[derive(Clone, Copy)]
pub(crate) struct Vec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Vec3 {
    #[inline]
    pub fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    #[inline]
    pub fn sub(self, rhs: Self) -> Self {
        Self::new(self.x - rhs.x, self.y - rhs.y, self.z - rhs.z)
    }

    #[inline]
    pub fn cross(self, rhs: Self) -> Self {
        Self::new(
            self.y * rhs.z - self.z * rhs.y,
            self.z * rhs.x - self.x * rhs.z,
            self.x * rhs.y - self.y * rhs.x,
        )
    }

    /// CSS `rotateY(angle)`: `+X` right, `+Y` down, `+Z` toward viewer.
    #[inline]
    pub fn rotate_y(self, rad: f32) -> Self {
        let (s, c) = rad.sin_cos();
        Self::new(self.x * c + self.z * s, self.y, -self.x * s + self.z * c)
    }

    /// CSS `rotateX(angle)`: `+Y` down, `+Z` toward viewer.
    #[inline]
    pub fn rotate_x(self, rad: f32) -> Self {
        let (s, c) = rad.sin_cos();
        Self::new(self.x, self.y * c - self.z * s, self.y * s + self.z * c)
    }

    /// CSS `rotateZ(angle)`: `+X` right, `+Y` down.
    #[inline]
    pub fn rotate_z(self, rad: f32) -> Self {
        let (s, c) = rad.sin_cos();
        Self::new(self.x * c - self.y * s, self.x * s + self.y * c, self.z)
    }
}
