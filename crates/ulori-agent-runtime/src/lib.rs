use std::io;
use ulori_core::{
    AuditEvent, AuditLog, Capability, CapabilityAction, CapabilityScope, CapabilityToken,
};

#[derive(Clone, Debug)]
pub struct AgentDefinition {
    pub id: String,
    pub name: String,
    pub purpose: String,
    pub requested_capabilities: Vec<Capability>,
}

#[derive(Debug)]
pub struct AgentRuntime {
    audit_log: AuditLog,
    agents: Vec<AgentDefinition>,
}

impl AgentRuntime {
    pub fn new(audit_log: AuditLog) -> Self {
        Self {
            audit_log,
            agents: built_in_agents(),
        }
    }

    pub fn agents(&self) -> &[AgentDefinition] {
        &self.agents
    }

    pub fn grant_demo_capability(&self, agent_id: &str) -> io::Result<CapabilityToken> {
        let token = CapabilityToken::new(
            agent_id,
            Capability {
                action: CapabilityAction::Read,
                scope: CapabilityScope::Path("/home/ulori/Documents".to_string()),
            },
            30,
        );

        self.audit_log.append(&AuditEvent::new(
            "ulori-shell",
            "capability.grant",
            agent_id,
            true,
            Some(token.clone()),
        ))?;

        Ok(token)
    }

    pub fn run_demo_task(&self, agent_id: &str, task: &str) -> io::Result<()> {
        self.audit_log.append(&AuditEvent::new(
            agent_id,
            "agent.task.start",
            task,
            true,
            None,
        ))?;

        self.audit_log.append(&AuditEvent::new(
            agent_id,
            "agent.task.complete",
            task,
            true,
            None,
        ))?;

        Ok(())
    }
}

fn built_in_agents() -> Vec<AgentDefinition> {
    vec![
        AgentDefinition {
            id: "file-manager".into(),
            name: "File Manager Agent".into(),
            purpose: "Searches, organizes, and summarizes local documents.".into(),
            requested_capabilities: vec![Capability {
                action: CapabilityAction::Read,
                scope: CapabilityScope::Path("/home/ulori/Documents".into()),
            }],
        },
        AgentDefinition {
            id: "notes".into(),
            name: "Notes Agent".into(),
            purpose: "Captures and links notes with local semantic context.".into(),
            requested_capabilities: vec![Capability {
                action: CapabilityAction::Write,
                scope: CapabilityScope::Path("/home/ulori/Notes".into()),
            }],
        },
        AgentDefinition {
            id: "terminal".into(),
            name: "Terminal Agent".into(),
            purpose: "Explains commands and prepares shell actions for approval.".into(),
            requested_capabilities: vec![Capability {
                action: CapabilityAction::Execute,
                scope: CapabilityScope::System("interactive-shell".into()),
            }],
        },
    ]
}
