use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::{thread, time::Duration};
use ulori_net::{BusyboxNetworkBackend, NetworkManager};

const SERVICE_DIR: &str = "/etc/ulori/services";
const SERVICE_LOG_DIR: &str = "/var/lib/ulori/services";

fn main() -> io::Result<()> {
    if std::env::args().any(|arg| arg == "--network-hotplug-once") {
        configure_network_hotplug();
        return Ok(());
    }

    prepare_filesystem()?;
    start_manifest_services()?;
    supervise_foreground_session()
}

fn prepare_filesystem() -> io::Result<()> {
    fs::create_dir_all("/proc")?;
    fs::create_dir_all("/sys")?;
    fs::create_dir_all("/dev")?;
    fs::create_dir_all("/dev/dri")?;
    fs::create_dir_all("/dev/input")?;
    fs::create_dir_all("/etc")?;
    fs::create_dir_all("/run")?;
    fs::create_dir_all("/var/lib/ulori")?;
    fs::create_dir_all(SERVICE_LOG_DIR)?;
    fs::create_dir_all("/home/ulori/Documents")?;
    fs::create_dir_all("/home/ulori/Notes")?;

    mount("proc", "/proc", "proc");
    mount("sysfs", "/sys", "sysfs");
    mount("devtmpfs", "/dev", "devtmpfs");
    load_kernel_modules();
    configure_network();

    Ok(())
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum RestartPolicy {
    Never,
    OnFailure,
    Always,
}

#[derive(Clone, Debug)]
struct ServiceSpec {
    name: String,
    command: Vec<String>,
    restart: RestartPolicy,
    restart_delay: Duration,
    enabled: bool,
    foreground: bool,
    requires_path: Option<PathBuf>,
    missing_path: Option<PathBuf>,
}

fn start_manifest_services() -> io::Result<()> {
    let services = load_service_specs(Path::new(SERVICE_DIR))?;
    let mut summary = String::new();

    for service in services {
        if !service.should_start() {
            summary.push_str(&format!("{}: skipped\n", service.name));
            continue;
        }
        if service.foreground {
            summary.push_str(&format!("{}: foreground session\n", service.name));
            continue;
        }
        if service.command.is_empty() {
            summary.push_str(&format!("{}: skipped empty command\n", service.name));
            continue;
        }

        summary.push_str(&format!(
            "{}: starting {:?} restart={:?}\n",
            service.name, service.command, service.restart
        ));
        thread::spawn(move || supervise_service(service));
    }

    fs::write("/var/lib/ulori/service-supervisor.log", summary)
}

fn supervise_foreground_session() -> io::Result<()> {
    loop {
        let Some(service) = load_service_specs(Path::new(SERVICE_DIR))?
            .into_iter()
            .find(|service| service.foreground && service.should_start())
        else {
            eprintln!("ulori-init: no foreground session matched; retrying in 2s");
            thread::sleep(Duration::from_secs(2));
            continue;
        };

        let status = run_service_once(&service)?;
        eprintln!(
            "ulori-init: foreground session {} exited with {status}; restarting in {:?}",
            service.name, service.restart_delay
        );
        thread::sleep(service.restart_delay);
    }
}

fn load_service_specs(dir: &Path) -> io::Result<Vec<ServiceSpec>> {
    let mut services = Vec::new();
    let Ok(entries) = fs::read_dir(dir) else {
        return Ok(services);
    };

    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        match parse_service_spec(&path) {
            Ok(service) => services.push(service),
            Err(error) => {
                let _ =
                    append_supervisor_log(&format!("{}: parse failed: {error}\n", path.display()));
            }
        }
    }

    services.sort_by(|left, right| left.name.cmp(&right.name));
    Ok(services)
}

fn parse_service_spec(path: &Path) -> io::Result<ServiceSpec> {
    let text = fs::read_to_string(path)?;
    let fallback_name = path
        .file_stem()
        .and_then(|name| name.to_str())
        .unwrap_or("unnamed")
        .to_string();
    let mut service = ServiceSpec {
        name: fallback_name,
        command: Vec::new(),
        restart: RestartPolicy::Never,
        restart_delay: Duration::from_secs(2),
        enabled: true,
        foreground: false,
        requires_path: None,
        missing_path: None,
    };

    for line in text.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let value = value.trim();
        match key {
            "name" => service.name = value.to_string(),
            "command" => service.command = split_command(value),
            "restart" => service.restart = parse_restart_policy(value),
            "restart_delay_ms" => {
                if let Ok(ms) = value.parse::<u64>() {
                    service.restart_delay = Duration::from_millis(ms);
                }
            }
            "enabled" => service.enabled = !matches!(value, "false" | "no" | "0"),
            "foreground" => service.foreground = matches!(value, "true" | "yes" | "1"),
            "requires_path" => service.requires_path = Some(PathBuf::from(value)),
            "missing_path" => service.missing_path = Some(PathBuf::from(value)),
            _ => {}
        }
    }

    Ok(service)
}

impl ServiceSpec {
    fn should_start(&self) -> bool {
        self.enabled
            && self.requires_path.as_ref().is_none_or(|path| path.exists())
            && self.missing_path.as_ref().is_none_or(|path| !path.exists())
    }
}

fn parse_restart_policy(value: &str) -> RestartPolicy {
    match value {
        "always" => RestartPolicy::Always,
        "on-failure" => RestartPolicy::OnFailure,
        _ => RestartPolicy::Never,
    }
}

fn split_command(value: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut quoted = false;

    for ch in value.chars() {
        match ch {
            '"' => quoted = !quoted,
            ' ' | '\t' if !quoted => {
                if !current.is_empty() {
                    args.push(std::mem::take(&mut current));
                }
            }
            _ => current.push(ch),
        }
    }

    if !current.is_empty() {
        args.push(current);
    }

    args
}

fn supervise_service(service: ServiceSpec) {
    loop {
        let status = run_service_once(&service);
        let restart = match (service.restart, status.as_ref()) {
            (RestartPolicy::Always, _) => true,
            (RestartPolicy::OnFailure, Ok(status)) => !status.success(),
            (RestartPolicy::OnFailure, Err(_)) => true,
            (RestartPolicy::Never, _) => false,
        };

        if !restart {
            break;
        }

        thread::sleep(service.restart_delay);
    }
}

fn run_service_once(service: &ServiceSpec) -> io::Result<ExitStatus> {
    let log_path = PathBuf::from(SERVICE_LOG_DIR).join(format!("{}.log", service.name));
    let mut log = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log_path)?;
    writeln!(log, "starting {:?}", service.command)?;

    let mut command = Command::new(&service.command[0]);
    command.args(&service.command[1..]);
    if service.foreground {
        command
            .stdin(Stdio::inherit())
            .stdout(Stdio::inherit())
            .stderr(Stdio::inherit());
    } else {
        command
            .stdin(Stdio::null())
            .stdout(Stdio::from(log.try_clone()?))
            .stderr(Stdio::from(log.try_clone()?));
    }
    let status = command.status();

    match &status {
        Ok(status) => {
            writeln!(log, "exited {status}")?;
        }
        Err(error) => {
            writeln!(log, "failed to start: {error}")?;
        }
    }

    status
}

fn append_supervisor_log(line: &str) -> io::Result<()> {
    let mut log = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open("/var/lib/ulori/service-supervisor.log")?;
    log.write_all(line.as_bytes())
}

fn mount(source: &str, target: &str, fstype: &str) {
    let status = Command::new("/bin/mount")
        .args(["-t", fstype, source, target])
        .status();

    if let Ok(status) = status {
        if !status.success() {
            eprintln!("ulori-init: mount {target} returned {status}; continuing");
        }
    }
}

fn load_kernel_modules() {
    let mut log = String::new();
    let modules = fs::read_to_string("/etc/ulori/modules.list").unwrap_or_default();

    for module in modules
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
    {
        let status = Command::new("/sbin/modprobe").arg(module).status();
        log.push_str(&format!("modprobe {module}: {status:?}\n"));
    }

    let _ = fs::write("/var/lib/ulori/modules-init-rust.log", log);
}

fn configure_network() {
    let manager = NetworkManager::new(BusyboxNetworkBackend::default());
    let log = manager
        .configure_once()
        .map(|lines| lines.join("\n"))
        .unwrap_or_else(|error| format!("network configure failed: {error}"));
    let _ = fs::write("/var/lib/ulori/network-init-rust.log", format!("{log}\n"));
}

fn configure_network_hotplug() {
    let manager = NetworkManager::new(BusyboxNetworkBackend::default());
    let log = manager
        .configure_once()
        .map(|lines| lines.join("\n"))
        .unwrap_or_else(|error| format!("network hotplug failed: {error}"));
    let _ = fs::write("/var/lib/ulori/network-hotplug.log", format!("{log}\n"));
}
