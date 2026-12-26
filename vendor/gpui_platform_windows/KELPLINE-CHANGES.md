# Changes from gpui_platform_windows 0.3.0

This is a modified copy of the crate published on crates.io under Apache-2.0
(see LICENSE-APACHE). Kelpline changed:

- `src/vsync.rs`: added `note_frame_demand` and `rest_while_idle`.
- `src/platform.rs`: the vsync thread rests once no window has
  wanted a frame for 100 ms.
- `src/window.rs`: `schedule_frame` reports demand to the vsync thread.
- `src/events.rs`: window messages other than painting count as demand.

Reason: the original repaints every window on each monitor refresh, which used
about 4% of a CPU core while idle. Drop this copy if a release fixes that.