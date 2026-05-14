use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum CapabilityAction {
    Read,
    Write,
    Execute,
    NetworkConnect,
    InvokeAgent,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum CapabilityScope {
    Path(String),
    Endpoint(String),
    Agent(String),
    System(String),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Capability {
    pub action: CapabilityAction,
    pub scope: CapabilityScope,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CapabilityToken {
    pub id: String,
    pub agent_id: String,
    pub capability: Capability,
    pub issued_at_epoch_ms: u128,
    pub expires_at_epoch_ms: u128,
    pub revoked: bool,
}

impl CapabilityToken {
    pub fn new(agent_id: impl Into<String>, capability: Capability, ttl_minutes: i64) -> Self {
        let issued_at_epoch_ms = now_epoch_ms();
        let ttl_ms = ttl_minutes.max(1) as u128 * 60 * 1000;

        Self {
            id: format!("cap-{}", issued_at_epoch_ms),
            agent_id: agent_id.into(),
            capability,
            issued_at_epoch_ms,
            expires_at_epoch_ms: issued_at_epoch_ms + ttl_ms,
            revoked: false,
        }
    }

    pub fn is_active(&self) -> bool {
        !self.revoked && self.expires_at_epoch_ms > now_epoch_ms()
    }
}

pub fn now_epoch_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_token_is_active() {
        let token = CapabilityToken::new(
            "file-manager",
            Capability {
                action: CapabilityAction::Read,
                scope: CapabilityScope::Path("/home/ulori/Documents".to_string()),
            },
            5,
        );

        assert!(token.is_active());
        assert_eq!(token.agent_id, "file-manager");
    }

    #[test]
    fn revoked_token_is_inactive() {
        let mut token = CapabilityToken::new(
            "notes",
            Capability {
                action: CapabilityAction::Write,
                scope: CapabilityScope::Path("/home/ulori/Notes".to_string()),
            },
            5,
        );

        token.revoked = true;
        assert!(!token.is_active());
    }
}
