# Live Persistence

Ulori's ISO root is read-only. Persistence works by pairing the live ISO with a writable partition on the same USB/boot drive, labeled `ULORI_STATE`.

At boot, Ulori searches for `LABEL=ULORI_STATE`. If found, it mounts it at `/state` and binds:

- `/state/home` -> `/home`
- `/state/var/lib/ulori` -> `/var/lib/ulori`

This persists documents, downloads, audit logs, browser state, settings, and runtime logs across reboots.

## VirtualBox

Attach:

1. `dist/ulori-dev.iso` as the optical boot media.
2. `dist/ulori-state.img` as a writable hard disk.

The state image is formatted ext4 and labeled `ULORI_STATE`.

## USB Or Bare Metal

The USB drive needs:

1. Ulori ISO written to the drive.
2. A second writable ext4 partition in remaining free space, labeled `ULORI_STATE`.

The booted system will discover that partition automatically.

## Safety

Do not create the `ULORI_STATE` partition on a disk containing data you care about unless you know exactly which partition is free. The helper script in `scripts/prepare-persistent-usb.sh` is destructive for the selected device.
