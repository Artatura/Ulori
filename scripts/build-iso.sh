#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DIST="$ROOT/dist"
BUILD="$ROOT/build/iso"
ROOTFS="$BUILD/rootfs"
TARGET="x86_64-unknown-linux-musl"

need() {
  if ! command -v "$1" >/dev/null 2>&1; then
    echo "missing required command: $1" >&2
    return 1
  fi
}

missing=0
for cmd in cargo cpio gzip xorriso grub-mkrescue busybox mke2fs dd; do
  need "$cmd" || missing=1
done

if [ "$missing" -ne 0 ]; then
  cat >&2 <<'EOF'

Install prerequisites in WSL:

sudo apt-get update
sudo apt-get install -y \
  ca-certificates curl build-essential pkg-config musl-tools \
  e2fsprogs \
  cpio gzip xorriso mtools dosfstools \
  grub-common grub-pc-bin grub-efi-amd64-bin \
  busybox-static linux-image-amd64

EOF
  exit 1
fi

KERNEL="${ULORI_KERNEL:-$(ls /boot/vmlinuz-* 2>/dev/null | sort -V | tail -1)}"
if [ -z "${KERNEL:-}" ] || [ ! -f "$KERNEL" ]; then
  echo "No Linux kernel found at /boot/vmlinuz-*." >&2
  echo "Install linux-image-amd64 or set ULORI_KERNEL=/path/to/vmlinuz." >&2
  exit 1
fi
KERNEL_RELEASE="$(basename "$KERNEL" | sed 's/^vmlinuz-//')"

cd "$ROOT"
mkdir -p "$DIST" "$BUILD"

echo "==> Building Rust userspace"
cargo build --release --target "$TARGET" \
  -p ulori-shell \
  -p ulori-gui \
  -p ulori-init \
  -p ulori-browser-engine

echo "==> Staging initramfs"
rm -rf "$ROOTFS"
mkdir -p "$ROOTFS"/{bin,dev,dev/dri,dev/input,proc,sys,run,state,sbin,usr/bin,var/lib/ulori,home/ulori/Documents,home/ulori/Notes,home/ulori/Downloads}
mkdir -p "$ROOTFS/var/lib/ulori/web-engine/profile"

cp "$ROOT/target/$TARGET/release/ulori-shell" "$ROOTFS/usr/bin/ulori-shell"
cp "$ROOT/target/$TARGET/release/ulori-gui" "$ROOTFS/usr/bin/ulori-gui"
cp "$ROOT/target/$TARGET/release/ulori-init" "$ROOTFS/usr/bin/ulori-init"
cp "$ROOT/target/$TARGET/release/ulori-browser-engine" "$ROOTFS/usr/bin/ulori-browser-engine"
cp "$(command -v busybox)" "$ROOTFS/bin/busybox"
cp "$ROOT/os/initramfs/init" "$ROOTFS/init"
mkdir -p "$ROOTFS/etc/ulori/services"
cp "$ROOT/os/initramfs/services/"*.service "$ROOTFS/etc/ulori/services/"

echo "==> Staging kernel modules"
mkdir -p "$ROOTFS/lib/modules/$KERNEL_RELEASE"
for metadata in modules.dep modules.dep.bin modules.alias modules.alias.bin modules.builtin modules.builtin.bin modules.order modules.softdep modules.symbols modules.symbols.bin; do
  if [ -f "/lib/modules/$KERNEL_RELEASE/$metadata" ]; then
    cp "/lib/modules/$KERNEL_RELEASE/$metadata" "$ROOTFS/lib/modules/$KERNEL_RELEASE/$metadata"
  fi
done

mkdir -p "$ROOTFS/etc/ulori"
cp "$ROOT/os/initramfs/modules.list" "$ROOTFS/etc/ulori/modules.list"

grep -v '^#' "$ROOT/os/initramfs/modules.list" | grep -v '^$' | while read -r module; do
  modprobe -S "$KERNEL_RELEASE" --show-depends "$module" 2>/dev/null || true
done | awk '/^insmod / { print $2 }' |
  while read -r module_path; do
    target="$ROOTFS$module_path"
    mkdir -p "$(dirname "$target")"
    cp -n "$module_path" "$target"
  done

if command -v modprobe >/dev/null 2>&1; then
  cp "$(command -v modprobe)" "$ROOTFS/sbin/modprobe"
  ldd "$(command -v modprobe)" |
    awk '/=> \// { print $3 } /\/lib64\/ld-linux/ { print $1 } /^\/lib/ { print $1 }' |
    while read -r lib; do
      target="$ROOTFS$lib"
      mkdir -p "$(dirname "$target")"
      cp -n "$lib" "$target"
    done
fi

chmod +x "$ROOTFS/init" "$ROOTFS/usr/bin/ulori-shell" "$ROOTFS/usr/bin/ulori-gui" "$ROOTFS/usr/bin/ulori-init" "$ROOTFS/usr/bin/ulori-browser-engine" "$ROOTFS/bin/busybox"
ln -sf busybox "$ROOTFS/bin/sh"
ln -sf busybox "$ROOTFS/bin/mount"
ln -sf busybox "$ROOTFS/bin/ls"
ln -sf busybox "$ROOTFS/bin/cat"
ln -sf busybox "$ROOTFS/bin/clear"
ln -sf busybox "$ROOTFS/bin/ip"
ln -sf busybox "$ROOTFS/bin/ifconfig"
ln -sf busybox "$ROOTFS/bin/route"
ln -sf busybox "$ROOTFS/bin/udhcpc"
ln -sf busybox "$ROOTFS/bin/ping"
ln -sf busybox "$ROOTFS/bin/grep"
ln -sf busybox "$ROOTFS/bin/findfs"
ln -sf busybox "$ROOTFS/bin/blkid"
ln -sf busybox "$ROOTFS/bin/mkdir"
ln -sf busybox "$ROOTFS/bin/cp"
ln -sf busybox "$ROOTFS/bin/ln"
ln -sf busybox "$ROOTFS/bin/rm"
ln -sf busybox "$ROOTFS/bin/touch"
ln -sf busybox "$ROOTFS/bin/df"
ln -sf busybox "$ROOTFS/bin/sync"
mkdir -p "$ROOTFS/usr/share/udhcpc" "$ROOTFS/etc"
cp "$ROOT/os/initramfs/udhcpc.script" "$ROOTFS/usr/share/udhcpc/ulori.script"
chmod +x "$ROOTFS/usr/share/udhcpc/ulori.script"
echo "nameserver 1.1.1.1" > "$ROOTFS/etc/resolv.conf"

mkdir -p "$ROOTFS/home/ulori/Documents/Ulori Whitepaper Notes" "$ROOTFS/home/ulori/Documents/agent-workspace"
cat > "$ROOTFS/home/ulori/Documents/readme.txt" <<'EOF'
Ulori VM document space
EOF
cat > "$ROOTFS/home/ulori/Documents/capability-audit.txt" <<'EOF'
Local-first agent actions should be visible, revocable, and recorded.
EOF
cat > "$ROOTFS/home/ulori/Documents/Ulori Whitepaper Notes/desktop.txt" <<'EOF'
Next proof: compositor surfaces, file manager, permission prompts, persistent image.
EOF

echo "==> Packing initramfs"
(cd "$ROOTFS" && find . -print0 | cpio --null -ov --format=newc 2>/dev/null | gzip -9) > "$BUILD/initramfs.gz"

echo "==> Preparing GRUB ISO tree"
ISO_ROOT="$BUILD/grub-iso"
rm -rf "$ISO_ROOT"
mkdir -p "$ISO_ROOT/boot/grub"
cp "$KERNEL" "$ISO_ROOT/boot/vmlinuz"
cp "$BUILD/initramfs.gz" "$ISO_ROOT/boot/initramfs.gz"
cat > "$ISO_ROOT/boot/grub/grub.cfg" <<'EOF'
set timeout=2
set default=0

menuentry "Ulori" {
    linux /boot/vmlinuz console=tty0 quiet vga=791 video=1024x768
    initrd /boot/initramfs.gz
}

menuentry "Ulori (fbdev fallback)" {
    linux /boot/vmlinuz console=tty0 quiet vga=791 video=1024x768 ulori.fbdev=1
    initrd /boot/initramfs.gz
}

menuentry "Ulori (debug)" {
    linux /boot/vmlinuz console=tty0 vga=791 video=1024x768 loglevel=7 i8042.nopnp i8042.reset
    initrd /boot/initramfs.gz
}
EOF

echo "==> Creating ISO"
grub-mkrescue -o "$DIST/ulori-dev.iso" "$ISO_ROOT" >/dev/null

STATE_MB="${ULORI_STATE_IMAGE_MB:-512}"
STATE_IMG="$DIST/ulori-state.img"
echo "==> Creating persistent state image (${STATE_MB}MiB)"
dd if=/dev/zero of="$STATE_IMG" bs=1M count="$STATE_MB" status=none
mke2fs -q -F -L ULORI_STATE "$STATE_IMG"

echo "Built $DIST/ulori-dev.iso"
echo "Built $STATE_IMG"
echo "For same-drive USB persistence, see docs/PERSISTENCE.md and scripts/prepare-persistent-usb.sh"
