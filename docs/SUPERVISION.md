# Ulori Supervision Model

Ulori currently uses a custom Rust-first supervision model.

It is not systemd, s6, runit, or OpenRC. It borrows the useful idea of small supervised services, but keeps the policy shape inside `ulori-init` so the OS can grow around Ulori's capability, audit, and agent model.

## Current Boot Flow

```text
Linux kernel
  -> initramfs /init shell script
    -> early mounts, modules, persistence, early network
    -> exec /usr/bin/ulori-init
      -> Rust filesystem prep
      -> Rust service manifest supervisor
      -> main session supervisor
```

The `/init` shell script still exists because it is a pragmatic early-boot bridge while the prototype is an initramfs image. The long-running init-side process is `ulori-init`.

## Rust Supervisor

`ulori-init` owns two supervision paths:

- Manifest services from `/etc/ulori/services/*.service`.
- The foreground user session, selected from manifests with conditions.

Service logs are written under:

```text
/var/lib/ulori/services/
```

Supervisor startup summary is written to:

```text
/var/lib/ulori/service-supervisor.log
```

## Service Manifest Format

The current format is deliberately tiny:

```text
name=network-hotplug
command=/usr/bin/ulori-init --network-hotplug-once
restart=always
restart_delay_ms=6000
enabled=true
```

Fields:

- `name`: log and service identity.
- `command`: executable plus arguments.
- `restart`: `never`, `on-failure`, or `always`.
- `restart_delay_ms`: delay before restarting.
- `enabled`: `true` or `false`.
- `foreground`: whether the service owns the main session.
- `requires_path`: start only when a path exists.
- `missing_path`: start only when a path is absent.

This is not a final service API. It is a bootable foundation we can evolve into richer service directories or TOML manifests.

## Services Staged Today

- `network-hotplug`: runs the Rust network configuration pass repeatedly so late USB tethering can come up after boot.
- `browser-engine-probe`: runs the browser engine probe once and writes runtime status.
- `wayland-session`: disabled placeholder for the Sway compatibility session once a fuller rootfs provides `/usr/bin/sway` and its runtime dependencies.
- `ulori-gui-session`: foreground session when `/dev/fb0` exists.
- `ulori-shell-session`: foreground fallback when `/dev/fb0` is absent.

The desktop Services page reads the same manifests and log paths so supervision state is visible from inside Ulori.

## Session Supervision

The user session is selected from foreground service manifests:

- If `/dev/fb0` exists: `ulori-gui-session`.
- Otherwise: `ulori-shell-session`.
- If it exits: wait for its configured restart delay and restart.

This is closer to a custom PID 1 process-tree supervisor than s6 supervision directories.

## Next Steps

1. Add readiness notifications so services can report healthy, starting, failed, or degraded.
2. Add restart/stop/start actions to the Services UI.
4. Split long-running subsystems into services:
   - `ulori-networkd`
   - `ulori-inputd`
   - `ulori-file-brokerd`
   - `ulori-browser-brokerd`
   - `ulori-session`
5. Add orphan child reaping, crash backoff, and per-service resource limits.
6. Bind service launches to capability and audit policy.
