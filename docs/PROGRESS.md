# Ulori Progress Log

## Foundation Proven

- Built a Linux-kernel-based, Rust-first userspace prototype.
- Created a Rust workspace with `ulori-core`, `ulori-agent-runtime`, `ulori-shell`, `ulori-gui`, `ulori-init`, `ulori-compositor`, `ulori-file-broker`, `ulori-net`, and `ulori-browser-engine`.
- Built a bootable ISO at `dist/ulori-dev.iso` through `scripts/build-iso.sh`.
- Added static musl release builds for the initramfs userspace binaries.
- Booted successfully in VirtualBox.
- Booted successfully on bare metal: Lenovo IdeaPad Yoga 2-11 / Pentium N-series class hardware.

## Boot And Hardware

- GRUB boot menu cleaned to:
  - `Ulori`
  - `Ulori (fbdev fallback)`
  - `Ulori (debug)`
- KMS is now the default renderer when `/dev/dri/card0` is available.
- fbdev fallback remains available and still matters for older or awkward hardware.
- Confirmed DRM/KMS works in VirtualBox.
- Confirmed DRM/KMS now works on the Yoga 2-11 hardware.
- Replaced the early KMS color-strip test with a neutral prepaint frame.
- Added an organized kernel module manifest at `os/initramfs/modules.list`.
- Added live persistence detection for a writable partition labeled `ULORI_STATE`.
- Added storage/filesystem module staging needed for USB/disk persistence.
- Build now emits `dist/ulori-state.img` for VirtualBox writable-state testing.
- Added `scripts/prepare-persistent-usb.sh` for creating a same-drive USB layout: ISO plus remaining-space `ULORI_STATE` partition.
- Added a Persistence desktop page showing active/inactive state, mount status, free space, block devices, and boot logs.

## Input

- Added evdev input discovery.
- Added `/dev/input/mice` and `/dev/psaux` fallback support.
- Fixed VirtualBox mouse capture/event behavior.
- Added click handling for primary buttons.
- Added mouse wheel scrolling through evdev `REL_WHEEL`.
- Added scrollable Audit/Input/Display/Browser/Network-style pages.
- Added pointer device classification:
  - relative mouse
  - touchpad
  - absolute tablet/touchscreen
- Changed touchpads to relative delta movement instead of absolute coordinate warping.
- Removed `BTN_TOUCH` as a primary click source for touchpads.
- Added touch-state reset and delta damping for jumpy laptop touchpads.
- Increased touchpad pointer speed after bare-metal feedback.
- Added simple tap detection separate from continuous touch/movement.
- Increased touchpad movement speed again after continued bare-metal feedback.
- Relaxed tap detection thresholds so short low-motion taps become clicks more reliably.
- Added two-finger touchpad scroll detection through `BTN_TOOL_DOUBLETAP`.
- Added natural-scroll support, enabled by default and toggleable from Input.
- Added direct evdev keyboard input with `EVIOCGRAB` so the GUI can receive physical keys without relying on tty/stdin capture.
- Reduced evdev diagnostic sampling so raw input logging does not flood the UI loop during pointer movement.
- Added `BTN_TOOL_FINGER` touch transitions to improve tap detection on more laptop touchpads.
- Increased touchpad delta response for less sluggish bare-metal movement.

## Desktop UI

- Replaced the old horizontal debug toolbar with a left rail and top status bar.
- Added responsive shell layout calculated from framebuffer dimensions.
- Replaced fake desktop window previews with app icons.
- Current app surfaces:
  - Desktop
  - Files
  - Browser
  - Network
  - Agents
  - Audit
  - Input
  - Display
- Cursor is a dot/cross-style pointer and reacts visually to primary button state.

## Files

- Added native Rust Files view.
- Files tracks current directory state.
- Files now reads directory data through `ulori-file-broker`.
- `ulori-file-broker` constrains list/read preview operations to its configured root.
- Folder click opens folders.
- Back button opens the parent under `/home/ulori`.
- File rows are selectable.
- Small text files can be previewed.
- Files now supports real create folder, rename, copy, move-to-agent-workspace, delete, and open/preview actions.
- ISO stages sample document content under `/home/ulori/Documents`.

## Networking

- Added Ethernet and USB Ethernet module staging:
  - VirtualBox/VM: `e1000`, `virtio_net`, `vmxnet3`, `pcnet32`
  - Common Ethernet: `e1000e`, `igb`, `igc`, `r8169`, `alx`, `atl1c`
  - USB tethering/adapters: `usbnet`, `cdc_ether`, `cdc_ncm`, `cdc_subset`, `cdc_mbim`, `rndis_host`, `rndis_wlan`, `r8152`, `asix`, `ax88179_178a`, `qmi_wwan`
- Added BusyBox `ip`, `ifconfig`, `route`, `udhcpc`, and `ping` applet links.
- Added DHCP through BusyBox `udhcpc`.
- Fixed DHCP netmask handling for real tethering devices.
- Added boot-time network setup in `/init`.
- Added runtime network supervisor in `ulori-init` for hotplug USB tethering after boot.
- Reworked runtime hotplug into a manifest-supervised `network-hotplug` service.
- Added `/etc/ulori/services/*.service` support to `ulori-init`.
- Added service logs under `/var/lib/ulori/services`.
- Added `browser-engine-probe` as a one-shot supervised service.
- Added a Services desktop page for service manifests and logs.
- Added a disabled `wayland-session` service manifest as the Sway compatibility-session hook.
- Moved GUI/shell session selection into foreground service manifests.
- Fixed side rail overflow by making navigation row height responsive to display height.
- Added build documentation for Windows/WSL, Debian/Ubuntu, and Arch Linux.
- Added `ulori-net` as a replaceable Rust network-management boundary.
- `ulori-net` currently uses a BusyBox backend; future backend should use netlink/rtnetlink.
- Network page now shows the runtime hotplug log for USB tethering and late interface detection.
- Confirmed internet works in the virtual device.
- Current real-device note: Android USB tethering works when connected/enabled before boot; runtime hotplug support has now been added for the next ISO test.

## Browser

- Added a Browser page.
- Browser performs real plain-HTTP requests from Rust.
- Browser now tracks URL/title/status state.
- Browser strips HTTP headers, extracts the page title, and renders simple readable text from HTML.
- Browser now has dark app chrome, Home/Reload buttons, clickable bookmarks, a focusable address bar, and physical URL typing.
- Browser now has in-session Back/Forward history.
- Removed the on-screen address typing pad after direct evdev keyboard capture landed.
- Browser now supports `https://` with Rust-native TLS via `rustls` and `webpki-roots`.
- Browser follows basic HTTP redirects.
- Browser tolerates servers that close TLS without `close_notify` after sending a response.
- Browser now uses a Rust HTML reader renderer through `html2text`, improving heading, paragraph, list, link, and table-like text formatting for documentation sites.
- Browser reader output now strips noisy unknown-node/question-mark placeholders from converted pages.
- Browser extracts image/video/embed URLs into a clean Media section instead of rendering them as stray placeholder glyphs.
- Browser history persists to `/var/lib/ulori/browser-history.txt`.
- Browser bookmarks persist to `/var/lib/ulori/browser-bookmarks.tsv` and can be added from the UI.
- Browser can save the current reader page into `/home/ulori/Documents/Web Clips`.
- Added `ulori-browser-engine` as a separate compatibility-engine boundary.
- ISO now stages `/usr/bin/ulori-browser-engine` for engine probing and future brokered launch.
- Added a Web Engine desktop page showing the current Reader status and external engine candidates.
- Browser is still not a full browser engine; forms, JavaScript, CSS layout, cookies, downloads, and tabs are future work.
- Full browser engine integration remains future work, but the boundary for Servo/WebKit/Chromium-class engines now exists.

## Architecture

- `ulori-core` owns capability and audit primitives.
- `ulori-agent-runtime` owns the demo local agent registry and task/audit flow.
- `ulori-compositor` owns early surface, focus, z-order, hit-testing, and damage-tracking types.
- `ulori-file-broker` starts the path toward brokered, capability-aware file operations.
- `ulori-net` starts the path toward a proper network manager without baking shell commands into PID 1.
- `ulori-browser-engine` starts the path toward a real compatibility web engine without baking it into the desktop shell.
- `ulori-init` now starts the path toward a custom Rust service supervisor instead of a single hard-coded thread.
- `scripts/build-rootfs.sh` starts a separate daily-driver rootfs scaffold for larger Wayland/Sway/browser-engine dependencies.
- Kernel module support is now organized in a manifest rather than hard-coded into multiple scripts.
- Network and hardware bring-up is split between early init and Rust init supervision.
- Technical direction documented in `docs/TECHNICAL_DIRECTION.md`: custom trust/product layers, borrowed commodity Linux tooling.

## Current Known Gaps

- Keyboard input now has a direct evdev path, but layout handling is currently a basic US keymap.
- Touchpad behavior still needs real acceleration/smoothing and probably libinput-class gesture handling later.
- USB tethering hotplug needs validation on the Yoga 2-11 with Android connected after boot.
- Wi-Fi is not implemented.
- Files is brokered through a root-limited file broker, but not yet tied to real capability tokens or a separate service process.
- File actions work, but still need proper prompts/dialogs instead of generated names and fixed move destination.
- Browser supports plain HTTP and HTTPS fetching, but is not a full browser engine yet.
- Compatibility engine probing exists, but no external engine is packaged yet.
- Live persistence requires a writable `ULORI_STATE` partition or attached state image; a read-only virtual CD ISO cannot persist changes by itself.
- No installer, package/update strategy, disk encryption, recovery tools, or secure boot signing yet.
- Capability model is auditable but not enforced by LSM/seccomp/cgroups/eBPF yet.
- Service supervision exists, but manifests are still minimal and need readiness/start/stop controls.
- Daily-driver rootfs is scaffolded, but is not a bootable installed image yet.
- Wayland/Sway support is scaffolded as a disabled service target, but no Sway rootfs/dependencies are packaged yet.

## Next Best Steps

1. Validate runtime Android USB tethering hotplug on the Yoga 2-11.
2. Validate live persistence in VirtualBox using `dist/ulori-state.img`, then on USB using a same-drive `ULORI_STATE` partition.
3. Continue touchpad smoothing and add device-specific diagnostics to the Input page.
4. Package a first compatibility engine behind `ulori-browser-engine`, then add Browser UI controls for Reader vs Compatibility mode.
5. Connect `ulori-file-broker` to capability tokens and audit events.
6. Replace `ulori-net`'s BusyBox backend with a netlink/rtnetlink backend.
7. Integrate compositor state into live movable/resizable windows, evaluating Smithay before hand-rolling too much.
8. Implement the previously outlined platform steps: capability enforcement, network mediation, WASM agents, local model service, persistence/install strategy, and LSM/seccomp/cgroup profiles.
