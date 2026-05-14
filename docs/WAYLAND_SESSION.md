# Wayland Session Track

Ulori can move toward a Wayland-capable graphical userspace, but the current 47 MB live initramfs is not the right place to directly drop a full Sway desktop stack.

## Sway Reality Check

Sway is a strong practical target:

- Small compared with mainstream desktop environments.
- wlroots-based.
- Mature enough to actually use.
- Good fit for keyboard/mouse desktop workflows.

But Sway is not Rust. It is mostly C, and it expects a fuller Linux userspace: dynamic libraries, device/session plumbing, font stack, Mesa/DRM/GBM/EGL pieces, Wayland protocols, input stack, and configuration files.

That does not make it a bad idea. It means Sway belongs in the next rootfs/disk-image stage, not jammed directly into the tiny initramfs as a one-off.

## Recommended Path

Ulori should support two graphical modes:

1. Native Ulori shell:
   - Rust-first.
   - Fast boot.
   - Small.
   - Agent/control-plane focused.
   - Works in the current initramfs.

2. Wayland compatibility session:
   - Sway or another wlroots compositor first.
   - Lets us run real Linux GUI apps sooner.
   - Uses Ulori brokers for files, network, browser, downloads, and audit.
   - Belongs in a fuller persistent rootfs or installed image.

## Why Not Cosmic First

Cosmic is Rust-friendly and philosophically attractive, but it is a much larger desktop environment target. Sway is a better first compatibility session because it is smaller and simpler to bring up.

## Next Concrete Steps

1. Keep the initramfs image as the lean rescue/developer shell.
2. Add a fuller rootfs build path for daily-driver experiments.
3. Package Sway/wlroots/Mesa/input/font dependencies into that rootfs.
4. Enable the staged supervised `wayland-session` service.
5. Keep `ulori-gui` as fallback if Sway fails.
6. Route browser/files/network through Ulori services rather than making Sway the trust model.

## Current Repo Hook

`os/initramfs/services/wayland-session.service` exists today, but is disabled. It is a contract for the next image stage, not an active boot service in the current tiny ISO.
