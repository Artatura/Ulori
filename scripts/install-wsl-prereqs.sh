#!/usr/bin/env bash
set -euo pipefail

sudo apt-get update
sudo apt-get install -y \
  ca-certificates curl build-essential pkg-config musl-tools \
  cpio gzip xorriso mtools dosfstools \
  grub-common grub-pc-bin grub-efi-amd64-bin \
  busybox-static linux-image-amd64

if [ -f "$HOME/.cargo/env" ]; then
  . "$HOME/.cargo/env"
fi

if ! command -v cargo >/dev/null 2>&1; then
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain stable
  . "$HOME/.cargo/env"
fi

rustup target add x86_64-unknown-linux-musl

command -v cc
command -v cargo
command -v cpio
command -v gzip
command -v xorriso
command -v grub-mkrescue
command -v busybox
ls /boot/vmlinuz-* | tail -1
