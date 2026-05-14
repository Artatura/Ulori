use std::env;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EngineKind {
    UloriReader,
    Servo,
    WpeWebKit,
    Chromium,
}

impl EngineKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::UloriReader => "Ulori Reader",
            Self::Servo => "Servo",
            Self::WpeWebKit => "WPE WebKit",
            Self::Chromium => "Chromium",
        }
    }

    pub fn role(self) -> &'static str {
        match self {
            Self::UloriReader => "private default reader",
            Self::Servo => "Rust-first compatibility engine candidate",
            Self::WpeWebKit => "small embedded compatibility fallback",
            Self::Chromium => "heavy compatibility fallback",
        }
    }

    pub fn binary_candidates(self) -> &'static [&'static str] {
        match self {
            Self::UloriReader => &["/usr/bin/ulori-gui"],
            Self::Servo => &["servo", "/usr/bin/servo", "/opt/servo/servo"],
            Self::WpeWebKit => &[
                "wpewebkit-launcher",
                "MiniBrowser",
                "/usr/bin/wpewebkit-launcher",
                "/usr/bin/MiniBrowser",
            ],
            Self::Chromium => &["chromium", "chromium-browser", "/usr/bin/chromium"],
        }
    }

    pub fn notes(self) -> &'static str {
        match self {
            Self::UloriReader => "built into the Rust desktop; no JS/CSS layout engine",
            Self::Servo => "preferred long-term direction if footprint and embedding stabilize",
            Self::WpeWebKit => {
                "practical embedded web engine, but C/C++ and larger dependency surface"
            }
            Self::Chromium => "broadest compatibility, largest footprint; must stay sandboxed",
        }
    }
}

impl fmt::Display for EngineKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

#[derive(Clone, Debug)]
pub struct EngineProbe {
    pub kind: EngineKind,
    pub available: bool,
    pub binary: Option<PathBuf>,
}

impl EngineProbe {
    pub fn status_label(&self) -> &'static str {
        if self.available {
            "available"
        } else {
            "missing"
        }
    }

    pub fn summary(&self) -> String {
        let binary = self
            .binary
            .as_ref()
            .map(|path| path.display().to_string())
            .unwrap_or_else(|| "not found".to_string());
        format!(
            "{}: {} ({}) - {}",
            self.kind.label(),
            self.status_label(),
            binary,
            self.kind.role()
        )
    }
}

pub fn probe_engines() -> Vec<EngineProbe> {
    [
        EngineKind::UloriReader,
        EngineKind::Servo,
        EngineKind::WpeWebKit,
        EngineKind::Chromium,
    ]
    .into_iter()
    .map(|kind| {
        let binary = find_binary(kind.binary_candidates());
        let available = kind == EngineKind::UloriReader || binary.is_some();
        EngineProbe {
            kind,
            available,
            binary,
        }
    })
    .collect()
}

pub fn default_profile_dir() -> PathBuf {
    PathBuf::from("/var/lib/ulori/web-engine/profile")
}

pub fn default_download_dir() -> PathBuf {
    PathBuf::from("/home/ulori/Downloads")
}

pub fn status_lines() -> Vec<String> {
    let mut lines = vec![
        "Ulori browser engine boundary".to_string(),
        format!("Profile: {}", default_profile_dir().display()),
        format!("Downloads: {}", default_download_dir().display()),
        "Policy: engine runs behind file, network, clipboard, and download brokers".to_string(),
        "Engines:".to_string(),
    ];

    for probe in probe_engines() {
        lines.push(format!("  {}", probe.summary()));
        lines.push(format!("    {}", probe.kind.notes()));
    }

    lines.push(
        "Next: package one compatibility engine and make Browser choose Reader or Engine."
            .to_string(),
    );
    lines
}

pub fn launch_plan_lines(url: &str) -> Vec<String> {
    let selected = probe_engines()
        .into_iter()
        .find(|probe| probe.kind != EngineKind::UloriReader && probe.available);
    let mut lines = vec![
        format!("Requested URL: {url}"),
        format!("Profile: {}", default_profile_dir().display()),
        format!("Downloads: {}", default_download_dir().display()),
    ];

    match selected {
        Some(probe) => {
            lines.push(format!("Selected engine: {}", probe.kind.label()));
            if let Some(binary) = probe.binary {
                lines.push(format!("Binary: {}", binary.display()));
            }
            lines.push(
                "Launch is intentionally brokered; direct exec is not enabled in this pass."
                    .to_string(),
            );
        }
        None => {
            lines.push("No external compatibility engine is installed in this image.".to_string());
            lines.push(
                "Use the built-in Ulori Reader until Servo/WebKit/Chromium is staged.".to_string(),
            );
        }
    }

    lines
}

pub fn write_status_report(path: impl AsRef<Path>) -> io::Result<()> {
    let path = path.as_ref();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, status_lines().join("\n") + "\n")
}

fn find_binary(candidates: &[&str]) -> Option<PathBuf> {
    for candidate in candidates {
        let path = Path::new(candidate);
        if path.is_absolute() && path.exists() {
            return Some(path.to_path_buf());
        }
        if candidate.contains('/') {
            continue;
        }
        if let Some(found) = find_in_path(candidate) {
            return Some(found);
        }
    }
    None
}

fn find_in_path(binary: &str) -> Option<PathBuf> {
    let path = env::var_os("PATH")?;
    env::split_paths(&path)
        .map(|dir| dir.join(binary))
        .find(|candidate| candidate.exists())
}
