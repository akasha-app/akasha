//! Starts an agent of any kind behind its wrapper and hands it to whoever
//! talks with it. Every role goes through here.

use crate::config::{self, AgentKind};
use crate::error::Result;
use acp_adapter::acp::{self, Client, ConnectTo};
use acp_adapter::{claude, codex, pi};
use std::ffi::OsString;
use std::path::PathBuf;

/// Names the folder of Pi's state.
pub const PI_STATE: &str = "PI_CODING_AGENT_DIR";

pub struct Launch<'a> {
    pub agent: &'a config::Agent,
    /// The program that confines the agent and becomes it.
    pub wrapper: PathBuf,
    pub state: PathBuf,
    pub home: PathBuf,
    /// Without tools the agent can only answer.
    pub tools: bool,
}

/// A conversation with an agent of any kind.
pub trait Talk {
    type Answer;

    async fn with(self, agent: impl ConnectTo<Client> + 'static) -> acp::Result<Self::Answer>;
}

impl Launch<'_> {
    pub async fn talk<T: Talk>(self, talk: T) -> Result<acp::Result<T::Answer>> {
        let model = self.agent.model.clone();
        let args = arguments(self.agent.kind, self.tools);
        let mut env: Vec<(OsString, OsString)> = vec![("HOME".into(), self.home.into())];
        Ok(match self.agent.kind {
            AgentKind::Claude => {
                let helper = vec![std::env::current_exe()?.into(), "__permission".into()];
                let mut claude = claude::ClaudeConfig::new(helper);
                claude.program = self.wrapper;
                claude.model = model;
                claude.config_dir = Some(self.state);
                claude.env = env;
                claude.args = args;
                talk.with(claude::adapter(claude)).await
            }
            AgentKind::Codex => {
                let mut codex = codex::CodexConfig::new();
                codex.program = self.wrapper;
                codex.model = model;
                codex.home = Some(self.state);
                codex.env = env;
                codex.args = args;
                talk.with(codex::adapter(codex)).await
            }
            AgentKind::Pi => {
                let mut pi = pi::PiConfig::new();
                pi.program = self.wrapper;
                pi.model = model;
                pi.session_dir = Some(self.state.join("sessions"));
                env.push((PI_STATE.into(), self.state.into()));
                pi.env = env;
                pi.args = args;
                talk.with(pi::adapter(pi)).await
            }
        })
    }
}

fn arguments(kind: AgentKind, tools: bool) -> Vec<OsString> {
    let args: &[&str] = match (kind, tools) {
        // The account's own connectors would come along otherwise.
        (AgentKind::Claude, true) => &["--strict-mcp-config"],
        (AgentKind::Claude, false) => &["--strict-mcp-config", "--tools", ""],
        // Its own sandbox cannot be applied inside this one, and its apps are
        // the account's connectors.
        (AgentKind::Codex, true) => &[
            "--disable",
            "apps",
            "-c",
            "sandbox_mode=\"danger-full-access\"",
            "-c",
            "approval_policy=\"on-request\"",
        ],
        // Codex has no switch for all of its tools. What it has left finds
        // an empty folder, and asking for more is refused.
        (AgentKind::Codex, false) => &[
            "--disable",
            "apps",
            "--disable",
            "shell_tool",
            "-c",
            "web_search=\"disabled\"",
            "-c",
            "sandbox_mode=\"read-only\"",
            "-c",
            "approval_policy=\"on-request\"",
        ],
        (AgentKind::Pi, true) => &[],
        (AgentKind::Pi, false) => &["--no-tools"],
    };
    args.iter().map(OsString::from).collect()
}
