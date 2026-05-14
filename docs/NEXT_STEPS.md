# Next Steps

## Current Prototype

The current project is a Rust-first userspace that can be packaged into a Linux initramfs and booted in VirtualBox once the WSL ISO tools are installed.

Implemented:

- Rust workspace with separated core, runtime, shell, and init crates.
- Capability token model.
- Append-only local audit log.
- Built-in agent registry.
- Interactive keyboard-first Rust shell.
- Rust framebuffer GUI shell.
- Initial Linux `evdev`, `/dev/input/mice`, and `/dev/psaux` input handling for mouse movement and left click.
- Minimal input module staging for VirtualBox-style mouse devices.
- Input diagnostics view for early VM and bare-metal debugging.
- GRUB input-debug boot entry with verbose kernel logs and PS/2 reset parameters.
- Batched framebuffer redraw loop and visible clickable toolbar controls.
- DRM/KMS module staging and display diagnostics view.
- VMSVGA/VMware DRM driver staging via `vmwgfx`.
- Primary-button-only click actions with secondary button diagnostics.
- DRM/KMS dumb-buffer renderer selected by default when `/dev/dri/card0` is available, with `ulori.fbdev=1` fallback.
- On-screen KMS probe button for display diagnostics.
- KMS dumb-buffer prepaint before scanout to avoid blank initial buffers.
- Initial compositor state crate with surfaces, z-order, focus, hit testing, and damage tracking.
- Desktop shell pass with app icons, dock affordances, and a Rust file manager view.
- Neutral KMS prepaint frame replacing the early color-strip scanout test pattern.
- Desktop icons replacing fake window previews until the compositor owns real windows.
- Organized kernel module manifest for input, display, Ethernet, and USB Ethernet support.
- Early DHCP networking path using BusyBox `udhcpc`.
- Browser app stub that performs a real plain-HTTP fetch to validate TCP/DNS/routing.
- Runtime network supervisor for USB tethering/hotplug after boot.
- Touchpad-specific relative movement path with touch reset and jump damping.
- Browser upgraded from raw fetch test to a Rust HTTP reader with title extraction and basic HTML text rendering.
- UI polish pass for darker stage surfaces, cleaner browser chrome, and less fake desktop composition.
- Touchpad tap detection separated from continuous touch movement.
- `ulori-file-broker` crate added as the first brokered filesystem boundary for Files.
- `ulori-net` crate added as a replaceable network-management boundary.
- Redraw cadence moved toward 60 FPS during interaction.
- Browser gained dark chrome, clickable bookmarks, Home/Reload, focusable address bar, and physical URL typing.
- Touchpad two-finger scrolling and natural-scroll toggle added.
- Browser in-session Back/Forward history added.
- Removed the on-screen browser address typing pad now that physical evdev keyboard input is available.
- Browser now supports `https://` through Rust-native TLS and follows basic redirects.
- Browser HTTPS reads now tolerate real-world close-without-`close_notify` behavior after a response.
- Browser reader formatting upgraded through Rust `html2text`.
- Browser reader now cleans unknown-node placeholders and lists image/video/embed media sources.
- Browser history and bookmarks now persist under `/var/lib/ulori`.
- Browser can save the current readable page to `/home/ulori/Documents/Web Clips`.
- `ulori-browser-engine` crate added as the browser compatibility boundary.
- ISO now stages `/usr/bin/ulori-browser-engine`.
- Web Engine page added to the desktop for engine probes and integration status.
- Network view now shows the runtime hotplug log.
- Input diagnostics are throttled so raw event spam does not constantly redraw the shell.
- Touchpad tap detection now listens for `BTN_TOOL_FINGER` transitions as well as `BTN_TOUCH`.
- GUI now reads keyboard events directly from evdev and attempts `EVIOCGRAB` to keep the tty from stealing input.
- Static musl build path for VM userspace binaries.
- GRUB ISO assembly script.
- VirtualBox helper script.
- Live persistence via `ULORI_STATE` partition or `dist/ulori-state.img`.
- Same-drive USB persistence helper for ISO plus remaining-space writable state partition.
- Persistence page in the UI for mount status, space, device labels, and boot diagnostics.
- Rust `ulori-init` service manifests staged under `/etc/ulori/services`.
- Supervised `network-hotplug` service replaces the previous internal hotplug thread.
- One-shot `browser-engine-probe` service records browser engine status at boot.
- Services page shows manifests, supervisor summary, and recent service logs.
- Disabled `wayland-session` manifest marks the Sway compatibility-session target.
- Side rail navigation now uses compact rows on shorter displays to avoid vertical overflow.
- Build documentation now covers Windows/WSL, Debian/Ubuntu, and Arch.
- Foreground session selection now lives in service manifests instead of hard-coded GUI/shell branching.
- Files now has real create, rename, copy, move, delete, and open/preview actions.
- Daily-driver rootfs scaffold builds to `dist/ulori-rootfs.tar`.

## Next Engineering Milestones

1. Wire compositor surfaces into the live GUI event loop for movable/resizable windows.
2. Turn the rootfs scaffold into a bootable disk-image path.
3. Stage Sway/wlroots/Mesa/font/input dependencies into the rootfs image.
4. Add file operation prompts/dialogs instead of generated names/destinations.
5. Harden input handling: richer keymaps, focus handoff, touchpad smoothing, scroll polish, pointer acceleration, and richer button/tap semantics.
6. Connect `ulori-file-broker` to capability tokens and audit events.
7. Harden Ethernet networking across VirtualBox, USB Ethernet, and the Yoga 2-11 bare-metal path.
8. Replace `ulori-net`'s BusyBox backend with a netlink/rtnetlink backend.
9. Package a first compatibility engine behind `ulori-browser-engine` and add Browser controls for Reader vs Compatibility mode.
10. Bind capabilities to actual filesystem operations through a brokered file service.
11. Add network mediation using nftables or eBPF with capability-token authorization.
12. Replace mock agents with WASM-loaded agents.
13. Add local model service wrapper around `llama.cpp`.
14. Add package/update strategy, recovery tooling, and LSM/seccomp/cgroup profiles.

## Desktop Environment Roadmap

| Stage | Status | Goal |
|-------|--------|------|
| Framebuffer shell | Done | Draw Ulori UI directly to `/dev/fb0`. |
| Basic input | In progress | Dot cursor, click handling, scroll, touchpad-relative movement, diagnostics. |
| DRM/KMS backend | Done for VM MVP | KMS dumb-buffer renderer validated in VirtualBox, with fbdev fallback. |
| Compositor | Started | Surface model, focus, z-order, hit testing, damage tracking. |
| Files app | Started | Native file manager with brokered list/preview and basic mutating operations. |
| Networking | Started | `ulori-net` boundary, Ethernet/USB Ethernet staging, DHCP boot path, runtime hotplug supervisor. |
| Browser | Started | HTTPS Reader works; compatibility-engine boundary exists, but no external engine is packaged yet. |
| Live persistence | Started | Auto-mount `ULORI_STATE`, bind persisted home/runtime state, and show status in the UI. |
| Service supervision | Started | `ulori-init` reads service manifests, supervises helpers, and the GUI exposes service status/logs. |
| Rootfs/daily-driver image | Scaffolded | Separate rootfs tar target exists; bootable disk image still needed. |
| Wayland compatibility | Scaffolded | Disabled Sway service manifest exists; fuller rootfs/disk image still needed. |
| Ulori-native toolkit | Planned | Build agent dashboards and apps with native controls. |
| Installable image | Planned | Persistent disk image for VM and bare metal. |

## Bare Metal Status

The current ISO may boot on some x86_64 bare-metal machines if Secure Boot is disabled and the bundled Debian kernel supports the hardware. It is a live developer image, not an installer. It does not yet provide persistence, hardware-specific firmware handling, signed boot, disk encryption setup, recovery tools, or a stable upgrade path.

## Product Milestone

The first real product proof is:

```text
Boot Ulori in VirtualBox -> open Rust GUI -> move/click mouse -> inspect agents -> grant a scoped token -> run a local task -> inspect audit evidence.
```

That is the smallest honest version of the whitepaper.
