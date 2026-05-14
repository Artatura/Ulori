use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NetworkInterface {
    pub name: String,
}

#[derive(Clone, Debug)]
pub struct NetworkManager<B> {
    backend: B,
    sys_class_net: PathBuf,
}

impl<B> NetworkManager<B> {
    pub fn new(backend: B) -> Self {
        Self {
            backend,
            sys_class_net: PathBuf::from("/sys/class/net"),
        }
    }

    pub fn with_sys_class_net(mut self, path: impl Into<PathBuf>) -> Self {
        self.sys_class_net = path.into();
        self
    }
}

impl<B: NetworkBackend> NetworkManager<B> {
    pub fn configure_once(&self) -> io::Result<Vec<String>> {
        let mut log = Vec::new();
        match self.backend.set_link_up("lo") {
            Ok(status) => log.push(format!("ip link set lo up: {status}")),
            Err(error) => log.push(format!("ip link set lo up failed: {error}")),
        }

        for iface in discover_interfaces(&self.sys_class_net)? {
            match self.backend.set_link_up(&iface.name) {
                Ok(status) => log.push(format!("ip link set {} up: {status}", iface.name)),
                Err(error) => log.push(format!("ip link set {} up failed: {error}", iface.name)),
            }

            match self.backend.request_dhcp(&iface.name) {
                Ok(status) => log.push(format!("dhcp {}: {status}", iface.name)),
                Err(error) => log.push(format!("dhcp {} failed: {error}", iface.name)),
            }
        }

        Ok(log)
    }
}

pub trait NetworkBackend: Clone + Send + Sync + 'static {
    fn set_link_up(&self, iface: &str) -> io::Result<ExitStatus>;
    fn request_dhcp(&self, iface: &str) -> io::Result<ExitStatus>;
}

#[derive(Clone, Debug)]
pub struct BusyboxNetworkBackend {
    ip_path: PathBuf,
    udhcpc_path: PathBuf,
    udhcpc_script: PathBuf,
}

impl Default for BusyboxNetworkBackend {
    fn default() -> Self {
        Self {
            ip_path: PathBuf::from("/bin/ip"),
            udhcpc_path: PathBuf::from("/bin/udhcpc"),
            udhcpc_script: PathBuf::from("/usr/share/udhcpc/ulori.script"),
        }
    }
}

impl NetworkBackend for BusyboxNetworkBackend {
    fn set_link_up(&self, iface: &str) -> io::Result<ExitStatus> {
        Command::new(&self.ip_path)
            .args(["link", "set", iface, "up"])
            .status()
    }

    fn request_dhcp(&self, iface: &str) -> io::Result<ExitStatus> {
        Command::new(&self.udhcpc_path)
            .args([
                "-i",
                iface,
                "-s",
                self.udhcpc_script.to_string_lossy().as_ref(),
                "-q",
                "-n",
                "-t",
                "2",
                "-T",
                "2",
            ])
            .status()
    }
}

pub fn discover_interfaces(sys_class_net: &Path) -> io::Result<Vec<NetworkInterface>> {
    let mut interfaces = fs::read_dir(sys_class_net)?
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            (name != "lo").then_some(NetworkInterface { name })
        })
        .collect::<Vec<_>>();

    interfaces.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(interfaces)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::{self, File};

    #[test]
    fn discovers_non_loopback_interfaces() {
        let root = std::env::temp_dir().join(format!(
            "ulori-net-test-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&root).unwrap();
        File::create(root.join("lo")).unwrap();
        File::create(root.join("eth0")).unwrap();
        File::create(root.join("usb0")).unwrap();

        let names = discover_interfaces(&root)
            .unwrap()
            .into_iter()
            .map(|iface| iface.name)
            .collect::<Vec<_>>();

        assert_eq!(names, vec!["eth0", "usb0"]);
        let _ = fs::remove_dir_all(root);
    }
}
