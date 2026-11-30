# Patches to vendored egui-wgpu

This directory holds the exact crates.io package `egui-wgpu 0.36.2`
(<https://crates.io/crates/egui-wgpu/0.36.2>, `.crate` SHA-256
`5cef1f6d1bba40b09a4d0d62cb822b81030922cfbf65c5373398c3a3caafc5bd`, built from
<https://github.com/emilk/egui> commit
`49682f8baa058bf49e011035cfbd6e825f88a5ef`, path `crates/egui-wgpu`). The root
`Cargo.toml` routes every use of the crate, including eframe's, here through
`[patch.crates-io]`.

egui-wgpu is dual-licensed MIT OR Apache-2.0. The published package does not
include its licence files, so `LICENSE-MIT` and `LICENSE-APACHE` were copied
from the upstream repository at the same commit. Our changes are released under
the same terms as egui.

## Policy

The same as for `vendor/rascal`:

- Keep every patch **small and upstreamable**: one concern per patch, in egui's
  own style.
- Patches must be **additive**: with the new options left at their defaults the
  crate behaves exactly as upstream.
- **List each patch below**: what it changes, which files it touches and how it
  was checked.
- Do not reformat or reorganise upstream files. When upstream releases a
  version that covers a patch, replace this directory with the new package and
  drop the entry.

## 1. A sampler-free shader for software adapters

**Problem.** On WARP (Windows' software adapter, used by Al-Jazari's CPU mode),
a fragment shader that samples a texture costs about 120 ns a pixel: some
250 ms to fill a 1920 x 1017 window once, against about 4 ms for the same pass
with `textureLoad`. wgpu's DX12 backend binds every sampler through a global
sampler heap and an index buffer, and WARP takes a slow path for each sampled
pixel. The cost is the same for sRGB and linear textures, for nearest and
linear filtering, for `textureSample` and `textureSampleLevel`, and it is paid
even when the sampling branch is never taken: the sampler only has to appear in
the shader. With egui's shader the whole UI repainted at 3 frames a second.

egui already has a manual bilinear filter that only uses `textureLoad`
(`RendererOptions::predictable_texture_filtering`, made for snapshot tests),
but the shader keeps its `textureSample` branch, and eframe gives no way to
turn the option on.

**Change.**

- `src/renderer.rs`: the shader source comes from a new `shader_source`. With
  `predictable_texture_filtering` set, the never-taken hardware branch of
  `sample_texture` is replaced by a `textureLoad`, so the shader never touches
  the sampler. The sampler stays in the bind group layout, unused. A vertex
  whose UV is exactly `(0, 0)`, egui's white texel used by every untextured
  shape, now takes one `textureLoad` instead of the filter's four; the result
  is the same, since the four taps all clamp to that texel. A unit test checks
  that the patched source never mentions `textureSample`.
- `src/lib.rs`: `WgpuConfiguration` gains `predictable_texture_filtering`
  (default `false`), which forces the option on for the winit painter.
- `src/winit.rs`: `Painter::new` applies it to the `RendererOptions` that
  eframe passes in.

Al-Jazari sets it in CPU mode only (`crates/jazari-app/src/main.rs`). The
manual filter is always bilinear with clamp-to-edge addressing, so it ignores a
texture's nearest filtering, wrap mode and mipmaps; egui's own textures are
bilinear and clamped.

**How it was checked** (Windows 11, WARP, 2026-11-30): the app's idle repaint
of the default layout went from 183 ms to 33 ms a frame at 1280 x 800 and from
313 ms to 33 ms at 1920 x 1017 (vsync-bound; about 22 to 26 ms of rendering).
A frame counter captured from the screen once a second advanced by 31 frames a
second, against 3 or 4 before. Text and images look the same as with hardware
filtering.

**Not adopted.** Presenting frames through GDI instead of a WARP swapchain
(render to a texture, read it back, `StretchDIBits`) was tried first: it took
the same 300 ms until the shader was fixed, and about 30 ms afterwards, no
better than the swapchain, so it was dropped.
