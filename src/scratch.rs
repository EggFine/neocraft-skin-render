// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 EggFine. https://github.com/EggFine/neocraft-skin-render
//
// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at
// https://mozilla.org/MPL/2.0/.

//! Reusable 4x RGSS frame scratch buffers and RAII buffer pool for 3D skin rasterization.
//!
//! At the `960x960` 3D preview cap, a single 4x RGSS frame requires ~29.5 MB of sub-sample
//! color (`samples`) and reciprocal depth (`inv_z`) storage. Keeping buffers inside a
//! caller-owned [`RasterScratch`] or thread-safe [`RasterScratchPool`] avoids reallocating
//! multi-megabyte heap buffers across consecutive animation frames and cancelled render tasks.

use std::ops::{Deref, DerefMut};
use std::sync::{Arc, Mutex};

use image::RgbaImage;

use crate::mesh3d::Quad3d;

#[derive(Clone, Copy)]
pub(crate) struct ScreenVert {
    pub sx: f32,
    pub sy: f32,
    pub inv_z: f32,
    pub u_over_z: f32,
    pub v_over_z: f32,
}

pub(crate) struct ProjectedQuad {
    pub sverts: [ScreenVert; 4],
    pub center_z_cam: f32,
    pub quad: Quad3d,
}

/// Byte order of the pixels in a [`CroppedFrame`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ChannelOrder {
    /// Red, green, blue, alpha: what the `image` crate and most encoders expect.
    #[default]
    Rgba,
    /// Blue, green, red, alpha: what many GPU texture and window APIs take directly.
    Bgra,
}

/// A 3D player frame cropped to the rendered character's bounding box (plus a 1 px
/// transparent border), so callers that upload every frame to a GPU skip the empty
/// margins of the viewport.
pub struct CroppedFrame {
    /// Straight-alpha pixels in [`CroppedFrame::order`]. The buffer type is
    /// `RgbaImage` either way; with [`ChannelOrder::Bgra`] each pixel holds
    /// `[b, g, r, a]`.
    pub pixels: RgbaImage,
    /// Byte order of [`CroppedFrame::pixels`].
    pub order: ChannelOrder,
    /// Position `(x, y)` of the crop inside the full viewport, in pixels.
    pub origin: (u32, u32),
    /// Size `(width, height)` of [`CroppedFrame::pixels`].
    pub size: (u32, u32),
}

/// Reusable frame scratch buffers for 3D software rasterization.
///
/// Retaining one instance per stage (or via [`RasterScratchPool`]) reuses backing `samples`
/// and `inv_z` heap allocations across frames and uses dirty-rect clearing to avoid touching
/// untouched transparent margins.
#[derive(Default)]
pub struct RasterScratch {
    /// Premultiplied RGBA `[pr, pg, pb, a]` for 4 RGSS sub-samples per pixel.
    pub(crate) samples: Vec<[[u8; 4]; 4]>,
    /// Reciprocal camera depth (`1 / z_cam`, `0.0` = infinity) for 4 sub-samples per pixel.
    pub(crate) inv_z: Vec<[f32; 4]>,
    pub(crate) prev_w: u32,
    pub(crate) prev_h: u32,
    /// Inclusive pixel bounds `(x0, y0, x1, y1)` touched on the previous frame.
    pub(crate) prev_dirty: (u32, u32, u32, u32),
    pub(crate) quads: Vec<Quad3d>,
    pub(crate) inner_quads: Vec<ProjectedQuad>,
    pub(crate) outer_quads: Vec<ProjectedQuad>,
}

/// Backward-compatible alias for [`RasterScratch`].
pub type Raster3dScratch = RasterScratch;

impl RasterScratch {
    /// Create a fresh empty scratch buffer.
    pub fn new() -> Self {
        Self::default()
    }

    /// Release backing heap buffers when leaving 3D mode or releasing stage resources.
    pub fn shrink(&mut self) {
        self.samples.clear();
        self.samples.shrink_to_fit();
        self.inv_z.clear();
        self.inv_z.shrink_to_fit();
        self.quads.clear();
        self.quads.shrink_to_fit();
        self.inner_quads.clear();
        self.inner_quads.shrink_to_fit();
        self.outer_quads.clear();
        self.outer_quads.shrink_to_fit();
        self.prev_w = 0;
        self.prev_h = 0;
        self.prev_dirty = (0, 0, 0, 0);
    }

    /// Number of pixels currently backed by retained heap capacity.
    pub fn capacity_pixels(&self) -> usize {
        self.samples.capacity().min(self.inv_z.capacity())
    }

    /// Approximate retained heap bytes across `samples` and `inv_z`.
    pub fn allocated_bytes(&self) -> usize {
        self.samples.capacity() * std::mem::size_of::<[[u8; 4]; 4]>()
            + self.inv_z.capacity() * std::mem::size_of::<[f32; 4]>()
    }

    /// Raw allocation base addresses of `(samples, inv_z)` for allocation-reuse verification.
    pub fn buffer_addresses(&self) -> (usize, usize) {
        (self.samples.as_ptr() as usize, self.inv_z.as_ptr() as usize)
    }

    pub(crate) fn prepare(&mut self, buf_w: u32, buf_h: u32) {
        let total_px = (buf_w as usize) * (buf_h as usize);
        if self.samples.len() == total_px && self.prev_w == buf_w && self.prev_h == buf_h {
            let (x0, y0, x1, y1) = self.prev_dirty;
            if x0 <= x1 && y0 <= y1 && x1 < buf_w && y1 < buf_h {
                let stride = buf_w as usize;
                let x0u = x0 as usize;
                let x1u = x1 as usize;
                for py in (y0 as usize)..=(y1 as usize) {
                    let row_start = py * stride + x0u;
                    let row_end = py * stride + x1u + 1;
                    self.samples[row_start..row_end].fill([[0u8; 4]; 4]);
                    self.inv_z[row_start..row_end].fill([0.0f32; 4]);
                }
            }
        } else {
            // Reuses existing Vec capacity whenever `total_px <= capacity`, zeroing only
            // the active `[0..total_px]` range without dropping the heap allocation.
            self.samples.clear();
            self.samples.resize(total_px, [[0u8; 4]; 4]);
            self.inv_z.clear();
            self.inv_z.resize(total_px, [0.0f32; 4]);
            self.prev_w = buf_w;
            self.prev_h = buf_h;
        }
        self.prev_dirty = (buf_w, buf_h, 0, 0);
        self.inner_quads.clear();
        self.outer_quads.clear();
    }
}

/// Bounded thread-safe pool of reusable [`RasterScratch`] buffers.
///
/// Using [`RasterScratchPool::checkout`] returns an RAII [`PooledRasterScratch`] guard whose
/// `Drop` implementation automatically returns the scratch buffer to the pool — even if a
/// background render task is cancelled or dropped mid-flight.
#[derive(Clone)]
pub struct RasterScratchPool {
    inner: Arc<Mutex<Vec<RasterScratch>>>,
    max_retained: usize,
}

impl Default for RasterScratchPool {
    fn default() -> Self {
        Self::new(2)
    }
}

impl RasterScratchPool {
    /// Create a pool retaining at most `max_retained` warm scratch buffers (minimum 1).
    pub fn new(max_retained: usize) -> Self {
        Self {
            inner: Arc::new(Mutex::new(Vec::with_capacity(max_retained.max(1)))),
            max_retained: max_retained.max(1),
        }
    }

    /// Check out a warm [`RasterScratch`] if available, or allocate a new empty one.
    pub fn checkout(&self) -> PooledRasterScratch {
        let scratch = self
            .inner
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .pop()
            .unwrap_or_default();
        PooledRasterScratch {
            pool: self.clone(),
            scratch: Some(scratch),
        }
    }

    /// Release all currently pooled scratch buffers and free their heap memory.
    pub fn shrink_all(&self) {
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        for scratch in guard.iter_mut() {
            scratch.shrink();
        }
        guard.clear();
    }

    /// Number of idle scratch buffers currently parked in the pool.
    pub fn pooled_len(&self) -> usize {
        self.inner
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .len()
    }

    fn return_buffer(&self, mut scratch: RasterScratch) {
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        if guard.len() < self.max_retained {
            guard.push(scratch);
        } else {
            scratch.shrink();
        }
    }
}

/// RAII lease for a [`RasterScratch`] checked out from a [`RasterScratchPool`].
pub struct PooledRasterScratch {
    pool: RasterScratchPool,
    scratch: Option<RasterScratch>,
}

impl Deref for PooledRasterScratch {
    type Target = RasterScratch;

    fn deref(&self) -> &Self::Target {
        match self.scratch.as_ref() {
            Some(scratch) => scratch,
            None => unreachable!("PooledRasterScratch always holds Some until Drop"),
        }
    }
}

impl DerefMut for PooledRasterScratch {
    fn deref_mut(&mut self) -> &mut Self::Target {
        match self.scratch.as_mut() {
            Some(scratch) => scratch,
            None => unreachable!("PooledRasterScratch always holds Some until Drop"),
        }
    }
}

impl Drop for PooledRasterScratch {
    fn drop(&mut self) {
        if let Some(scratch) = self.scratch.take() {
            self.pool.return_buffer(scratch);
        }
    }
}
