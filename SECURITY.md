# Security Policy

Ulori is an experimental Rust-first Linux userspace prototype. It is not yet a hardened daily-driver operating system.

## Current Security Status

The project currently demonstrates:

- A Linux-kernel-based boot path.
- A custom Rust init/supervision layer after early initramfs setup.
- Rust-first Ulori userspace components.
- Capability and audit primitives.
- Early broker boundaries for files, networking, browser engine integration, services, and agents.

The project does not yet provide production security guarantees.

Not yet implemented:

- LSM/seccomp/cgroup/eBPF enforcement for capabilities.
- Sandboxed browser engine execution.
- Verified boot or Secure Boot signing.
- Disk encryption setup.
- Package/update security.
- Formal threat model validation.
- Stable installer, rollback, or recovery tooling.

## Reporting Vulnerabilities

While the project is early, please avoid treating it as secure software. If you find a vulnerability or design flaw, open a private report if the hosting platform supports it, or contact the maintainer through the published repository contact channel.

Useful reports include:

- Boot or persistence privilege escalation.
- Capability/audit bypasses.
- File broker path escape.
- Network permission bypass.
- Unsafe service supervision behavior.
- Browser/download isolation issues.

## Public Claims

Do not present Ulori as a secure or privacy-hardened OS yet. The correct current description is:

```text
Experimental Rust-first Linux userspace prototype for a local, privacy-first, agentic operating system.
```

Security and privacy are the design direction, not completed guarantees.
