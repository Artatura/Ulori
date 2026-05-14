pub type AgentId = String;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum AgentStatus {
    Idle,
    WaitingForCapability,
    Running,
    Completed,
    Blocked,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AgentEvent {
    pub agent_id: AgentId,
    pub status: AgentStatus,
    pub message: String,
}
