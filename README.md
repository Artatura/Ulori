# Ulori

Ulori is an Artatura Labs experimental Linux-kernel-based, Rust-first userspace for local, privacy-first, agentic computing.

> **Status:** Experimental developer prototype. Ulori boots and demonstrates the product direction, but it is not yet a secure daily-driver OS. Capability enforcement, sandboxing, verified boot, disk encryption, package updates, and recovery tooling are still in progress. See `SECURITY.md`.

This repository is intentionally structured like an OS product from day one:

- `crates/ulori-core`: shared policy, capability, audit, and event types.
- `crates/ulori-agent-runtime`: agent registry and orchestration service.
- `crates/ulori-shell`: keyboard-first Rust terminal UI for interacting with Ulori.
- `crates/ulori-gui`: Rust framebuffer GUI shell for graphical VM boots.
- `crates/ulori-init`: minimal VM init/supervisor entrypoint.
- `os/initramfs`: Linux initramfs files used by the VirtualBox image.
- `scripts`: build and VM helper scripts.
- `docs`: architecture and development notes.

## First Milestone

Boot a Linux kernel in VirtualBox, start Ulori's Rust userspace, interact with the command palette, inspect agents, grant mock capabilities, and view the audit log. This proves the core product loop before deeper kernel hardening.

## Build

Full build notes for WSL, Debian/Ubuntu, and Arch are in `docs/BUILDING.md`.

From Windows PowerShell:

```powershell
cd C:\path\to\Ulori
wsl -e bash ./scripts/build-iso.sh
```

The generated ISO will be written to:

```text
dist/ulori-dev.iso
```

The daily-driver rootfs scaffold can be built with:

```bash
./scripts/build-rootfs.sh
```

Then import/run it in VirtualBox:

```powershell
.\scripts\virtualbox.ps1 -IsoPath .\dist\ulori-dev.iso
```

If WSL does not yet have Rust or ISO tooling, `scripts/build-iso.sh` prints the exact packages it needs.

## WSL Prerequisites

Inside WSL:

```bash
cd /mnt/c/path/to/Ulori
bash ./scripts/install-wsl-prereqs.sh
```

On Arch Linux:

```bash
cd /path/to/Ulori
bash ./scripts/install-arch-prereqs.sh
./scripts/build-iso.sh
```

## Local Dev Shell

Before building the ISO, you can run the same Rust UI directly inside WSL:

```bash
cd /mnt/c/path/to/Ulori
bash ./scripts/dev-shell.sh
```

## Frontpage

The Next.js frontpage for `ulori.artatura.com` lives in `sites/ulori-site`:

```bash
cd sites/ulori-site
npm install
npm run dev
```
