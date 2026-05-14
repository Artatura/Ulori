#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DIST="$ROOT/dist"
BUILD="$ROOT/build/rootfs"
ROOTFS="$BUILD/ulori-rootfs"

rm -rf "$ROOTFS"
mkdir -p "$DIST" "$ROOTFS"

mkdir -p "$ROOTFS"/{bin,boot,dev,etc/ulori/services,home/ulori/{Documents,Downloads,Notes},opt/ulori,proc,run,sys,usr/bin,var/lib/ulori/services}

cp "$ROOT/os/initramfs/services/"*.service "$ROOTFS/etc/ulori/services/"

cat > "$ROOTFS/README.ulori-rootfs" <<'EOF'
Ulori daily-driver rootfs scaffold

This is not a bootable installed system yet. It is the fuller rootfs track where
Wayland/Sway, Mesa, fonts, browser engine dependencies, package metadata, and
Ulori services will live without bloating the tiny rescue/dev ISO.
EOF

cat > "$ROOTFS/etc/ulori/rootfs-packages.txt" <<'EOF'
# First daily-driver package targets.
# Names are intentionally distro-oriented and may vary per base.
sway
wlroots
wayland
mesa
libinput
seatd
fontconfig
ttf-dejavu
ca-certificates
busybox
EOF

tar -C "$ROOTFS" -cf "$DIST/ulori-rootfs.tar" .

echo "Built $DIST/ulori-rootfs.tar"
echo "This is a scaffold, not an installed disk image yet."
