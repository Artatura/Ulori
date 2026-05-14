# Browser Engine Track

Ulori now has a separate browser-engine boundary in `crates/ulori-browser-engine`.

This does not make the current Browser a full modern web browser yet. It makes the next step cleaner: the Rust desktop can keep the private Ulori Reader, while a compatibility engine can be staged, probed, launched, and eventually sandboxed without becoming part of the shell itself.

## Current State

- `ulori-gui` contains the native Rust Reader path:
  - HTTP/HTTPS fetch
  - redirects
  - TLS via Rustls
  - readable HTML conversion
  - persisted history/bookmarks
  - saved web clips
- `ulori-browser-engine` provides the compatibility-engine boundary:
  - `probe` reports available engine candidates
  - `launch <url>` emits the brokered launch plan for a URL
  - status is also visible from the desktop Web Engine page
- The ISO stages `/usr/bin/ulori-browser-engine`.
- The default profile path is `/var/lib/ulori/web-engine/profile`.
- Downloads should land in `/home/ulori/Downloads` through a brokered prompt.

## Candidate Engines

| Engine | Role | Notes |
|--------|------|-------|
| Ulori Reader | Default private reader | Lean, Rust-first, good for docs and agent-readable pages. Not a JS/CSS engine. |
| Servo | Preferred Rust-first compatibility candidate | Best philosophical fit, but embedding and footprint must be validated. |
| WPE WebKit | Practical embedded fallback | Mature embedded web engine, but adds a larger C/C++ dependency surface. |
| Chromium | Maximum compatibility fallback | Very heavy. Only acceptable behind a strong sandbox and broker boundary. |

## Policy Boundary

The compatibility engine should not get raw system access by default.

Brokered surfaces:

- Network permission per app/site.
- Download prompts and destination selection.
- File picker access through `ulori-file-broker`.
- Clipboard access through an explicit desktop broker.
- Persistent profile storage under `/var/lib/ulori/web-engine`.
- Audit events for engine launch, downloads, file grants, and network grants.

## Next Implementation Steps

1. Pick one first compatibility target for a dev image: Servo if practical, otherwise WPE WebKit.
2. Package its runtime dependencies outside PID 1 and outside `ulori-gui`.
3. Make `ulori-browser-engine launch <url>` actually spawn the selected engine in a constrained profile.
4. Add Browser UI controls for Reader mode vs Compatibility mode.
5. Add download, cookie/session, and permission prompts in the shell.
6. Add seccomp/cgroup/namespace isolation around the engine process.
