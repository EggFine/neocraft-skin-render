# neocraft-skin-render

[![crates.io](https://img.shields.io/crates/v/neocraft-skin-render.svg)](https://crates.io/crates/neocraft-skin-render)
[![docs.rs](https://img.shields.io/docsrs/neocraft-skin-render)](https://docs.rs/neocraft-skin-render)
[![CI](https://github.com/EggFine/neocraft-skin-render/actions/workflows/ci.yml/badge.svg)](https://github.com/EggFine/neocraft-skin-render/actions/workflows/ci.yml)
[![License: MPL-2.0](https://img.shields.io/badge/license-MPL--2.0-blue.svg)](LICENSE)

Render Minecraft: Java Edition player skins and capes on the CPU, in pure Rust.

No GPU, no window and no `unsafe`. Give it a skin texture, get back pixels you can save as a PNG, upload to a texture or draw in any UI toolkit. It is the renderer behind the account and wardrobe pages of the [NeoCraft](https://neomc.dev/launcher) launcher.

用纯 Rust 在 CPU 上渲染 Minecraft Java 版的皮肤和披风：头像、缩略图、平面图和 3D 人物。不需要显卡和窗口，也没有 `unsafe`。它是 [NeoCraft](https://neomc.dev/launcher) 启动器账号页和衣柜里用的渲染器。

## What it draws

| Function | Output |
| --- | --- |
| `render_head_rgba` | The `8x8` face with the hat layer, scaled up (at least `64x64`) |
| `render_export_head_rgba` | A head avatar at any size, with or without the hat |
| `render_skin_thumb_rgba` | A `96x192` front view of the whole player |
| `render_cape_thumb_rgba` | A `60x96` view of the front of a cape |
| `render_flat_sheet_rgba` | Front, back or both side by side, with the cape |
| `render_3d_player_rgba` | A perspective 3D view with cape or elytra, lighting and a ground shadow |
| `render_export_portrait_3d` | A transparent 3D portrait at 512, 1024 or 2048 px tall |

All of them handle:

- classic (4 px) and slim (3 px) arms;
- legacy `64x32` skins, mirrored the way the game does;
- HD skins (`128x128` and up);
- the outer layers (hat, jacket, sleeves, trousers), each of which can be hidden;
- arm, leg and cape swing angles, for animation.

The 3D view uses 4x rotated-grid supersampling for smooth edges.

## Usage

```toml
[dependencies]
neocraft-skin-render = "0.1"
```

```rust
use neocraft_skin_render::{
    BackAccessoryMode, DEFAULT_PITCH, DEFAULT_YAW, OuterLayerMask, PortraitExportParams,
    PortraitResolution, decode_png_bytes, render_export_portrait_3d, render_head_rgba,
    write_png_file,
};

let skin = decode_png_bytes(&std::fs::read("skin.png")?).ok_or("not a skin")?;

// A head avatar
write_png_file("head.png".as_ref(), &render_head_rgba(&skin))?;

// A 1024 px tall 3D portrait
let portrait = render_export_portrait_3d(&PortraitExportParams {
    skin: &skin,
    cape: None,
    slim: false,
    outer_mask: OuterLayerMask::all(),
    show_cape: false,
    back_accessory: BackAccessoryMode::Cape,
    yaw_deg: DEFAULT_YAW,
    pitch_deg: DEFAULT_PITCH,
    arm_swing_deg: 0.0,
    leg_swing_deg: 0.0,
    cape_tilt_deg: -8.0,
    resolution: PortraitResolution::Px1024,
    include_shadow: true,
});
write_png_file("3d.png".as_ref(), &portrait)?;
```

Everything takes and returns [`image::RgbaImage`](https://docs.rs/image/0.25/image/type.RgbaImage.html), so it fits with the rest of the `image` ecosystem.

To try it on your own skin:

```text
cargo run --example render -- skin.png --out renders
```

### Interactive previews

For a preview that redraws every frame (dragging to rotate, walking animation), keep a `RasterScratch`, or a `RasterScratchPool` shared between threads, and call `render_3d_player_cropped_with_scratch`. It reuses its buffers between frames, resolves only the area the character covers, and can write BGRA directly (`ChannelOrder::Bgra`) for GPU and window APIs that take that order.

## License

[MPL-2.0](LICENSE). You can use this crate in any project, open or closed source, commercial or not. If you change the files of this crate itself and distribute the result, you must make those changed files available under the MPL-2.0, and keep the copyright notices at the top of each file.

The NeoCraft launcher itself is licensed separately. This renderer is MPL-2.0 so that everyone can use it.

使用 [MPL-2.0](LICENSE) 许可证。任何项目都可以用这个 crate，开源或闭源、商用或非商用都行。如果你修改了这个 crate 本身的文件并分发，必须以 MPL-2.0 公开这些修改过的文件，并保留每个文件开头的版权声明。

NeoCraft 启动器本身另行授权。这个渲染器用 MPL-2.0，好让所有人都能用上。

Minecraft is a trademark of Mojang Synergies AB. This crate is not an official Minecraft product and is not approved by or associated with Mojang or Microsoft. It ships no Mojang textures; you supply the skins.
