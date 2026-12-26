# Changes from gpui_renderer_d3d11 0.3.0

This is a modified copy of the crate published on crates.io under Apache-2.0
(see LICENSE-APACHE). Kelpline added live backdrop blur:

- `src/backdrop.rs`: new. Shrinks the frame so far to a quarter size, blurs it
  in two passes and keeps only two quarter-size textures.
- `src/shaders.hlsl`, `build.rs`: three new shader modules, `backdrop_down`,
  `backdrop_blur` and `backdrop`.
- `src/directx_renderer.rs`: an inset shadow with a negative blur radius is drawn
  as frosted glass instead of a shadow. The swap chain can be read by shaders.

- `src/directx_devices.rs`: asks the driver not to use a helper thread, which cost
  about 6% of a CPU core at 90 frames a second.

The radius is how far the glass blurs, the shadow's colour is its tint, and the
colour's alpha is the strength of the tint.

Solid shapes are normally painted before everything else to save work. That put them
in the blur of the panels behind them, so it is off in windows that have glass.
