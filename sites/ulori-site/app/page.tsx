import { MobileNav } from "./MobileNav";

const principles = [
  "Linux kernel, Rust-first userspace",
  "Local agents with visible authority",
  "Capability boundaries before convenience",
  "Lean enough to understand, serious enough to boot"
];

const layers = [
  ["Kernel", "Linux drivers, process, storage, networking"],
  ["Init", "Custom Rust supervisor and service manifests"],
  ["Desktop", "Framebuffer shell, files, browser reader, services"],
  ["Trust", "Capabilities, audit log, brokered access"],
  ["Future", "Wayland compatibility, browser engine, local models"]
];

export default function Home() {
  return (
    <main>
      <section className="hero">
        <nav className="nav" aria-label="Primary">
          <a className="brand" href="https://artatura.com">
            Artatura Labs
          </a>
          <div className="navLinks">
            <a href="#architecture">Architecture</a>
            <a href="#status">Status</a>
            <a href="https://github.com/artatura/ulori">GitHub</a>
          </div>
          <MobileNav />
        </nav>

        <div className="heroGrid">
          <div className="heroCopy">
            <p className="eyebrow">Experimental OS research</p>
            <h1>Ulori</h1>
            <p className="lede">
              A Rust-first Linux userspace for local, privacy-first, agentic
              computing.
            </p>
            <div className="actions">
              <a className="primary" href="https://github.com/artatura/ulori">
                View source
              </a>
              <a className="secondary" href="#status">
                Read status
              </a>
            </div>
          </div>

          <div className="systemPanel" aria-label="Ulori system layers">
            <div className="panelTop">
              <span>ulori-dev.iso</span>
              <span>rust userspace</span>
            </div>
            <div className="signal">
              {layers.map(([name, detail]) => (
                <div className="layer" key={name}>
                  <span>{name}</span>
                  <p>{detail}</p>
                </div>
              ))}
            </div>
          </div>
        </div>
      </section>

      <section className="band" id="architecture">
        <div className="sectionHead">
          <p className="eyebrow">Why it exists</p>
          <h2>The computer should be able to act without becoming opaque.</h2>
        </div>
        <div className="principles">
          {principles.map((principle) => (
            <div className="principle" key={principle}>
              {principle}
            </div>
          ))}
        </div>
      </section>

      <section className="status" id="status">
        <div>
          <p className="eyebrow">Current build</p>
          <h2>Bootable, early, honest.</h2>
        </div>
        <p>
          Ulori currently boots as a developer ISO with a custom Rust
          init/supervisor, Rust framebuffer shell, service manifests,
          persistence support, file manager, network bring-up, and a private
          browser reader prototype. It is not yet a hardened daily-driver OS.
        </p>
      </section>
    </main>
  );
}
