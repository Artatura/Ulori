# Daily-Driver Rootfs Track

Ulori now has two image tracks:

1. `dist/ulori-dev.iso`: tiny live rescue/developer ISO.
2. `dist/ulori-rootfs.tar`: fuller rootfs scaffold for daily-driver work.

The ISO should stay lean and bootable. The rootfs track is where larger Linux app compatibility dependencies belong: Sway, Wayland, Mesa, fonts, seat/input plumbing, browser engines, and package/update metadata.

## Build

```bash
./scripts/build-rootfs.sh
```

Output:

```text
dist/ulori-rootfs.tar
```

## Current Contents

- Ulori directory layout.
- `/etc/ulori/services/*.service`.
- `/etc/ulori/rootfs-packages.txt` with first daily-driver package targets.
- Persistent home/runtime directories.
- Foreground session manifests for GUI/shell fallback and the disabled Wayland/Sway hook.

## Next Steps

1. Choose base strategy: generated rootfs from packages, or installed disk image.
2. Stage Rust binaries into the rootfs.
3. Add Sway/wlroots/Mesa/font/input dependencies.
4. Enable `wayland-session.service` only after `/usr/bin/sway` exists.
5. Keep `ulori-gui-session` as fallback.
6. Add package/update metadata and recovery story.
