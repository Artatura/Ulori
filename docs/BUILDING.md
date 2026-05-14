# Building Ulori

Ulori currently builds from Windows with WSL and from normal Linux machines. The build produces:

```text
dist/ulori-dev.iso
dist/ulori-state.img
```

The ISO is the live boot image. The state image is an optional writable `ULORI_STATE` disk for persistence tests.

The fuller rootfs scaffold is built separately:

```bash
./scripts/build-rootfs.sh
```

It writes:

```text
dist/ulori-rootfs.tar
```

## Rust Toolchain

Install Rust through rustup, then add the musl target:

```bash
rustup target add x86_64-unknown-linux-musl
```

The repo includes `rust-toolchain.toml`, so rustup will select the expected stable toolchain.

## Windows + WSL

From WSL:

```bash
cd /mnt/c/path/to/Ulori
bash ./scripts/install-wsl-prereqs.sh
./scripts/build-iso.sh
```

From Windows PowerShell:

```powershell
cd C:\path\to\Ulori
wsl -e bash -lc 'cd /mnt/c/path/to/Ulori && ./scripts/build-iso.sh'
```

## Debian/Ubuntu Dependencies

```bash
sudo apt-get update
sudo apt-get install -y \
  ca-certificates curl build-essential pkg-config musl-tools \
  e2fsprogs \
  cpio gzip xorriso mtools dosfstools \
  grub-common grub-pc-bin grub-efi-amd64-bin \
  busybox-static linux-image-amd64
```

## Arch Linux Dependencies

On Arch, install the equivalent build, ISO, boot, and kernel tools:

```bash
sudo pacman -Syu --needed \
  base-devel rustup musl \
  cpio gzip xorriso mtools dosfstools e2fsprogs \
  grub busybox linux
```

Then:

```bash
rustup default stable
rustup target add x86_64-unknown-linux-musl
./scripts/build-iso.sh
```

If your Arch kernel is not in `/boot/vmlinuz-*`, point the build at it:

```bash
ULORI_KERNEL=/boot/vmlinuz-linux ./scripts/build-iso.sh
```

## Build Checks

Before sharing or flashing an image:

```bash
cargo fmt --all
cargo test --workspace --target x86_64-unknown-linux-musl
./scripts/build-iso.sh
```

## Current Caveats

- The current image is a developer live ISO, not an installer.
- It relies on the host machine's installed Linux kernel while building the ISO.
- Sway/Wayland is scaffolded but not packaged in the tiny live image yet.
- Secure Boot, disk encryption, firmware bundles, updates, and recovery tooling are not productionized.
