use std::env;
use std::io::{self, Read, Write};
use std::path::PathBuf;
use std::process::Command;
use ulori_agent_runtime::AgentRuntime;
use ulori_core::AuditLog;

#[derive(Clone, Copy, Debug)]
enum View {
    Home,
    Agents,
    Audit,
}

fn main() -> io::Result<()> {
    let audit_path = audit_path_from_args();
    let audit = AuditLog::open(&audit_path)?;
    let runtime = AgentRuntime::new(audit.clone());
    let mut view = View::Home;
    let mut status = "Ulori shell online. Press 1, 2, 3, g, r, q.".to_string();

    let _raw = RawMode::enter();

    loop {
        draw(view, &status, &runtime, &audit)?;

        match read_key()? {
            b'q' | 27 => break,
            b'1' => view = View::Home,
            b'2' => view = View::Agents,
            b'3' => view = View::Audit,
            b'g' => {
                let token = runtime.grant_demo_capability("file-manager")?;
                status = format!("Granted demo token {} to file-manager", token.id);
                view = View::Audit;
            }
            b'r' => {
                runtime.run_demo_task("file-manager", "summarize /home/ulori/Documents")?;
                status = "Ran demo local file task and wrote audit events.".to_string();
                view = View::Audit;
            }
            _ => {}
        }
    }

    Ok(())
}

fn audit_path_from_args() -> PathBuf {
    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--audit-log" {
            if let Some(path) = args.next() {
                return PathBuf::from(path);
            }
        }
    }

    PathBuf::from("/var/lib/ulori/audit.jsonl")
}

fn draw(view: View, status: &str, runtime: &AgentRuntime, audit: &AuditLog) -> io::Result<()> {
    let mut stdout = io::stdout();
    write!(stdout, "\x1b[2J\x1b[H\x1b[?25l")?;
    writeln!(stdout, "ULORI 0.1  |  local-first agentic userspace")?;
    writeln!(
        stdout,
        "------------------------------------------------------------"
    )?;
    writeln!(
        stdout,
        "[1] Home  [2] Agents  [3] Audit  [g] Grant capability  [r] Run demo task  [q] Quit"
    )?;
    writeln!(stdout, "Status: {status}")?;
    writeln!(stdout)?;

    match view {
        View::Home => draw_home(&mut stdout)?,
        View::Agents => draw_agents(&mut stdout, runtime)?,
        View::Audit => draw_audit(&mut stdout, audit)?,
    }

    stdout.flush()
}

fn draw_home(stdout: &mut io::Stdout) -> io::Result<()> {
    writeln!(stdout, "System posture")?;
    writeln!(stdout, "  Kernel: Linux compatibility layer")?;
    writeln!(stdout, "  Control plane: Rust userspace")?;
    writeln!(
        stdout,
        "  Agent runtime: local, auditable, capability-oriented"
    )?;
    writeln!(stdout, "  Cloud dependency: none in this prototype")?;
    writeln!(stdout)?;
    writeln!(stdout, "Try: press '2' to inspect agents, 'g' to grant a scoped demo capability, then 'r' to run a task.")?;
    Ok(())
}

fn draw_agents(stdout: &mut io::Stdout, runtime: &AgentRuntime) -> io::Result<()> {
    writeln!(stdout, "Built-in agents")?;
    for agent in runtime.agents() {
        writeln!(stdout)?;
        writeln!(stdout, "{} ({})", agent.name, agent.id)?;
        writeln!(stdout, "  {}", agent.purpose)?;
        for capability in &agent.requested_capabilities {
            writeln!(
                stdout,
                "  requests: {:?} {:?}",
                capability.action, capability.scope
            )?;
        }
    }
    Ok(())
}

fn draw_audit(stdout: &mut io::Stdout, audit: &AuditLog) -> io::Result<()> {
    writeln!(stdout, "Recent audit events")?;
    for line in audit.recent_lines(18)? {
        writeln!(stdout, "{line}")?;
    }
    Ok(())
}

fn read_key() -> io::Result<u8> {
    let mut byte = [0_u8; 1];
    io::stdin().read_exact(&mut byte)?;
    Ok(byte[0])
}

struct RawMode;

impl RawMode {
    fn enter() -> Self {
        let _ = Command::new("/bin/sh")
            .arg("-c")
            .arg("stty raw -echo < /dev/tty")
            .status();
        Self
    }
}

impl Drop for RawMode {
    fn drop(&mut self) {
        let _ = Command::new("/bin/sh")
            .arg("-c")
            .arg("stty sane < /dev/tty; printf '\\033[?25h'")
            .status();
    }
}
