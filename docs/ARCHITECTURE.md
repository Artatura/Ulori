# Ulori Architecture

Ulori is Linux-kernel-based and Rust-first above the kernel. Linux provides hardware compatibility, drivers, storage, networking, and process primitives. Ulori provides the trusted control plane: agents, capabilities, auditability, and local AI orchestration.

## Layer Model

```text
User
Ulori Shell / Dashboard
Agent Orchestrator
Capability Service
Audit Log
IPC and Policy Boundary
Linux userspace primitives
Linux kernel
Hardware / VM
```

## Day-One Scalability

The architecture scales across three axes:

1. Product scale: the command shell, dashboard, and agents can grow without changing boot internals.
2. Security scale: every privileged operation moves through capability and audit types from `ulori-core`.
3. Deployment scale: the same Rust services can run inside the dev initramfs, a full Linux distro image, or later a hardened Ulori distribution.

## Current Prototype Boundaries

The current system is a solid bootable skeleton, not yet a hardened OS. Capabilities are modeled and auditable, but not yet enforced by Linux Security Modules, seccomp, cgroups, or eBPF. The next step after this prototype is to bind the capability service to actual filesystem and network mediation.

## Borrowed Infrastructure Strategy

Ulori should not hand-roll every commodity Linux subsystem. The custom work should stay focused on Ulori's trust model, agent runtime, audit trail, permission UX, and desktop/session model. Commodity plumbing should sit behind Rust service boundaries so proven tooling can replace prototypes without rewriting the product.

Current examples:

- `ulori-net` owns network configuration shape. Its current backend uses BusyBox `ip`/`udhcpc`; the planned backend should use rtnetlink/netlink crates.
- `ulori-file-broker` owns root-limited file access for Files. The next step is to bind it to capability tokens and audit records.
- `ulori-compositor` owns early surface/focus/damage concepts. The compositor implementation should evaluate Smithay before growing a full compositor from scratch.
- `ulori-browser-engine` owns the compatibility-engine boundary so Servo/WebKit/Chromium-class engines can be probed and sandboxed without becoming the desktop shell.
- `ulori-init` owns a small manifest-driven Rust supervisor for boot services and the main graphical/session process.

See `docs/TECHNICAL_DIRECTION.md` for the longer tooling plan.
