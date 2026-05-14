#!/usr/bin/env bash
set -euo pipefail

sudo pacman -Syu --needed \
  base-devel rustup musl \
  cpio gzip xorriso mtools dosfstools e2fsprogs \
  grub busybox linux

rustup default stable
rustup target add x86_64-unknown-linux-musl

command -v cc
command -v cargo
command -v cpio
command -v gzip
command -v xorriso
command -v grub-mkrescue
command -v busybox
ls /boot/vmlinuz-* 2>/dev/null | tail -1 || true
