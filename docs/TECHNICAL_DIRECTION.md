# Technical Direction

Ulori should stay custom where the product is genuinely different, and borrow proven tooling where the work is commodity operating-system plumbing.

## Keep Custom

- PID 1 policy and service supervision shape.
- Capability model and audit trail.
- Agent runtime and permission prompts.
- Ulori desktop/session UX.
- Brokered access patterns for files, network, models, and agents.

## Borrow Aggressively

| Area | Preferred Direction | Why |
|------|---------------------|-----|
| Compositor | Smithay | Rust-native compositor/Wayland building blocks instead of hand-rolling every seat, output, and surface primitive. |
| UI toolkit | Slint or a narrow internal toolkit | Faster polished UI than manually painting every widget forever. |
| Wayland compatibility session | Sway first, Cosmic later | Sway is smaller and more practical for early real Linux GUI app compatibility; Cosmic is more Rust-friendly but much larger. |
| Networking | `rtnetlink`/netlink crates behind `ulori-net` | Replace shelling out to BusyBox while keeping a tested Linux networking path. |
| Device/hotplug | udev-compatible model or netlink monitoring | USB tethering and input devices need real runtime device events. |
| Browser | Ulori Reader now, Servo/WebKit compatibility later if needed | Keep the default private and lean, but do not hand-roll the entire modern web platform. |
| IPC/state | `serde`, `postcard`, or similar | Avoid custom serialization. |
| Async services | Tokio selectively | Useful for network/device/service daemons, not a blanket requirement. |

## Service Boundary Plan

The current initramfs prototype can keep booting with BusyBox helpers, but Rust service crates should own policy and shape:

- `ulori-net`: network discovery/configuration. Current backend uses BusyBox; future backend should use netlink.
- `ulori-file-broker`: root-limited file listing/preview. Future work connects it to capability tokens and audit events.
- `ulori-compositor`: surface/focus/damage model. Future work should evaluate Smithay before growing this by hand.
- `ulori-browser-engine`: compatibility browser engine boundary. Current pass probes candidate engines; future work launches one under brokered policy.
- `ulori-init`: PID 1 and supervisor. Current pass reads minimal service manifests from `/etc/ulori/services`. Keep small; do not grow it into a systemd clone.

## Graphical Session Position

The current initramfs-native desktop remains `ulori-gui`, because it is small, Rust-first, and useful for bootstrapping the trust model. For daily-driver progress, Ulori should add a fuller rootfs/disk-image path that can run a Wayland compatibility session.

Sway is the best first compatibility target. It is not Rust, but it is lean, mature, wlroots-based, and much easier to bring up than a full desktop environment. Cosmic remains interesting later because of its Rust direction, but it is a bigger dependency and product surface.

The repo now carries a disabled `wayland-session` service manifest. It should remain disabled until a fuller rootfs or installed image provides Sway and the supporting Wayland/Mesa/input/font stack.

## Browser Position

The current Browser app is a Rust-first private reader: DNS, TCP/TLS, HTTP(S), redirects, header stripping, title extraction, persisted history/bookmarks, saved web clips, and readable HTML rendering through `html2text`. It is valuable as a network proof, docs reader, and future agent-mediated browsing surface. It is not a full browser engine.

`ulori-browser-engine` now holds the compatibility-engine boundary. The boot image stages `/usr/bin/ulori-browser-engine`, the desktop has a Web Engine page, and the probe path reports whether Servo, WPE WebKit, or Chromium-class engines are present. No external engine is packaged yet.

The product direction should be two-lane:

1. Build the native Ulori Reader for private, lightweight browsing, docs, local files, agent-readable pages, saved sessions, and capability-aware downloads.
2. Use `ulori-browser-engine` for compatibility when users need arbitrary modern websites. Prefer Rust-native Servo if it becomes practical for our footprint; otherwise keep any heavier engine sandboxed behind a broker instead of making it the OS shell.

Next browser steps:

1. Harden HTTPS behavior against real-world servers.
2. Add error pages, loading state, and richer page layout.
3. Add forms, cookies/session storage, downloads, and privacy controls.
4. Package Servo or another sandboxed engine behind `ulori-browser-engine`.

## Rule Of Thumb

If a component expresses Ulori's trust model, agent model, or user experience, we design it. If it is a decades-old Linux plumbing problem, we put it behind a clean interface and use the best available Rust/Linux tooling.
