"use client";

import { useState } from "react";

const links = [
  ["Architecture", "#architecture"],
  ["Status", "#status"],
  ["GitHub", "https://github.com/artatura/ulori"]
];

export function MobileNav() {
  const [open, setOpen] = useState(false);

  return (
    <div className="mobileNav">
      <button
        className={open ? "menuButton open" : "menuButton"}
        type="button"
        aria-expanded={open}
        aria-controls="mobile-menu"
        aria-label={open ? "Close navigation menu" : "Open navigation menu"}
        onClick={() => setOpen((value) => !value)}
      >
        <span />
        <span />
      </button>

      <div className={open ? "mobileMenu open" : "mobileMenu"} id="mobile-menu">
        <div className="mobileMenuTop">
          <span>Ulori</span>
          <button type="button" onClick={() => setOpen(false)}>
            Close
          </button>
        </div>
        <div className="mobileMenuLinks">
          {links.map(([label, href]) => (
            <a href={href} key={href} onClick={() => setOpen(false)}>
              {label}
            </a>
          ))}
        </div>
      </div>
    </div>
  );
}
