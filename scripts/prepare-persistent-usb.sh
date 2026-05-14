#!/usr/bin/env bash
set -euo pipefail

if [ "$#" -ne 2 ]; then
  cat >&2 <<'EOF'
Usage:
  sudo ./scripts/prepare-persistent-usb.sh /dev/sdX dist/ulori-dev.iso

This writes the Ulori ISO to the selected whole USB disk, then creates
an ext4 persistence partition labeled ULORI_STATE in the remaining space.

WARNING: this destroys data on the selected disk.
EOF
  exit 2
fi

DISK="$1"
ISO="$2"

if [ ! -b "$DISK" ]; then
  echo "Not a block device: $DISK" >&2
  exit 1
fi

if [ ! -f "$ISO" ]; then
  echo "ISO not found: $ISO" >&2
  exit 1
fi

case "$DISK" in
  /dev/sd? | /dev/vd? | /dev/nvme?n? | /dev/mmcblk?) ;;
  *)
    echo "Refusing suspicious disk path: $DISK" >&2
    exit 1
    ;;
esac

echo "About to erase and prepare $DISK with $ISO"
echo "Type ERASE to continue:"
read -r CONFIRM
if [ "$CONFIRM" != "ERASE" ]; then
  echo "Aborted."
  exit 1
fi

umount "${DISK}"* >/dev/null 2>&1 || true
dd if="$ISO" of="$DISK" bs=4M conv=fsync status=progress
sync
partprobe "$DISK" >/dev/null 2>&1 || true
sleep 2

END_MIB="$(blockdev --getsize64 "$DISK" | awk '{ print int($1 / 1024 / 1024) }')"
ISO_MIB="$(stat -c%s "$ISO" | awk '{ print int(($1 + 1048575) / 1024 / 1024) }')"
START_MIB=$((ISO_MIB + 16))

if [ "$END_MIB" -le $((START_MIB + 64)) ]; then
  echo "Not enough free space after ISO for persistence." >&2
  exit 1
fi

parted -s "$DISK" mkpart primary ext4 "${START_MIB}MiB" 100%
partprobe "$DISK" >/dev/null 2>&1 || true
sleep 2

if [[ "$DISK" == /dev/nvme* || "$DISK" == /dev/mmcblk* ]]; then
  PART="${DISK}p2"
else
  PART="${DISK}2"
fi

mkfs.ext4 -F -L ULORI_STATE "$PART"
sync

echo "Prepared $DISK"
echo "Persistence partition: $PART labeled ULORI_STATE"
