use crate::capability::{now_epoch_ms, CapabilityScope, CapabilityToken};
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct AuditEvent {
    pub id: String,
    pub timestamp_epoch_ms: u128,
    pub actor: String,
    pub action: String,
    pub resource: String,
    pub allowed: bool,
    pub token: Option<CapabilityToken>,
}

impl AuditEvent {
    pub fn new(
        actor: impl Into<String>,
        action: impl Into<String>,
        resource: impl Into<String>,
        allowed: bool,
        token: Option<CapabilityToken>,
    ) -> Self {
        let timestamp_epoch_ms = now_epoch_ms();
        Self {
            id: format!("evt-{timestamp_epoch_ms}"),
            timestamp_epoch_ms,
            actor: actor.into(),
            action: action.into(),
            resource: resource.into(),
            allowed,
            token,
        }
    }
}

#[derive(Clone, Debug)]
pub struct AuditLog {
    path: PathBuf,
}

impl AuditLog {
    pub fn open(path: impl AsRef<Path>) -> io::Result<Self> {
        let path = path.as_ref().to_path_buf();

        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }

        OpenOptions::new().create(true).append(true).open(&path)?;

        Ok(Self { path })
    }

    pub fn append(&self, event: &AuditEvent) -> io::Result<()> {
        let mut file = OpenOptions::new().append(true).open(&self.path)?;
        writeln!(file, "{}", event.to_json_line())?;
        file.sync_data()
    }

    pub fn recent_lines(&self, limit: usize) -> io::Result<Vec<String>> {
        let body = fs::read_to_string(&self.path)?;
        let mut events = body.lines().map(ToOwned::to_owned).collect::<Vec<_>>();

        let skip = events.len().saturating_sub(limit);
        Ok(events.drain(skip..).collect())
    }
}

impl AuditEvent {
    fn to_json_line(&self) -> String {
        let token = self
            .token
            .as_ref()
            .map(token_to_json)
            .unwrap_or_else(|| "null".to_string());

        format!(
            "{{\"id\":\"{}\",\"timestamp_epoch_ms\":{},\"actor\":\"{}\",\"action\":\"{}\",\"resource\":\"{}\",\"allowed\":{},\"token\":{}}}",
            escape(&self.id),
            self.timestamp_epoch_ms,
            escape(&self.actor),
            escape(&self.action),
            escape(&self.resource),
            self.allowed,
            token
        )
    }
}

fn token_to_json(token: &CapabilityToken) -> String {
    format!(
        "{{\"id\":\"{}\",\"agent_id\":\"{}\",\"scope\":\"{}\",\"expires_at_epoch_ms\":{},\"revoked\":{}}}",
        escape(&token.id),
        escape(&token.agent_id),
        escape(&scope_label(&token.capability.scope)),
        token.expires_at_epoch_ms,
        token.revoked
    )
}

fn scope_label(scope: &CapabilityScope) -> String {
    match scope {
        CapabilityScope::Path(value) => format!("path:{value}"),
        CapabilityScope::Endpoint(value) => format!("endpoint:{value}"),
        CapabilityScope::Agent(value) => format!("agent:{value}"),
        CapabilityScope::System(value) => format!("system:{value}"),
    }
}

fn escape(value: &str) -> String {
    value.replace('\\', "\\\\").replace('"', "\\\"")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::env;

    #[test]
    fn audit_log_appends_and_reads_recent_lines() {
        let path = env::temp_dir().join(format!("ulori-audit-{}.jsonl", now_epoch_ms()));
        let log = AuditLog::open(&path).expect("open audit log");

        log.append(&AuditEvent::new(
            "test-agent",
            "test.action",
            "/tmp/resource",
            true,
            None,
        ))
        .expect("append event");

        let recent = log.recent_lines(1).expect("read recent lines");
        assert_eq!(recent.len(), 1);
        assert!(recent[0].contains("\"actor\":\"test-agent\""));

        let _ = fs::remove_file(path);
    }
}
