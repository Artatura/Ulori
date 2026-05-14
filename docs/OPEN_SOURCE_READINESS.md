# Open Source Readiness

Ulori can be opened as an early developer prototype, but it should be labeled clearly.

Recommended label:

```text
Experimental Rust-first Linux userspace prototype. Not a secure daily-driver OS yet.
```

## What Is Ready To Show

- Clear Rust workspace structure.
- Bootable Linux-kernel-based live ISO.
- Custom Rust GUI shell.
- Custom Rust init/supervision path.
- Capability and audit primitives.
- File, network, browser-engine, compositor, and supervisor boundaries.
- VirtualBox and bare-metal bring-up notes.
- Build docs for WSL, Debian/Ubuntu, and Arch.

## What Must Be Disclaimed

- Not hardened.
- Not an installer.
- Not a full browser/desktop environment yet.
- Capability model is modeled and audited, but not enforced with LSM/seccomp/cgroups/eBPF yet.
- Persistence exists through `ULORI_STATE`, but upgrade/recovery strategy is not done.
- Hardware support is early and depends on the staged kernel/modules.

## Before A Public Release

1. Replace placeholder repository metadata in `Cargo.toml`.
2. Add a real `LICENSE` file matching the workspace license.
3. Add `SECURITY.md` explaining that security claims are aspirational until enforcement lands.
4. Add screenshots or short boot video.
5. Keep issues/discussions focused on boot, input, persistence, networking, and architecture.

Private source is fine for now. Public source is also fine if presented honestly as an experimental OS prototype.
