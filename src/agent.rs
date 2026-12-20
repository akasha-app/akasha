//! Starts an agent of any kind and hands it to whoever talks with it. Every
//! role goes through here.

use crate::config::{self, AgentKind};
use crate::error::Result;
use crate::program;
use acp_adapter::acp::{self, Client, ConnectTo};
use acp_adapter::{claude, codex, pi};
use std::ffi::OsString;
use std::path::PathBuf;

/// Names the folder of Pi's state.
pub const PI_STATE: &str = "PI_CODING_AGENT_DIR";

pub struct Launch {
    pub kind: AgentKind,
    pub model: Option<String>,
    pub program: PathBuf,
    /// Where the agent finds itself. The person's own agent is nowhere else
    /// than usual.
    pub own: Option<Own>,
}

/// What an agent of Akasha's has apart from the person's.
pub struct Own {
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

impl Launch {
    /// An agent of Akasha's behind the wrapper, which is the program that
    /// confines it and becomes it.
    pub fn confined(agent: &config::Agent, wrapper: PathBuf, own: Own) -> Self {
        Self {
            kind: agent.kind,
            model: agent.model.clone(),
            program: wrapper,
            own: Some(own),
        }
    }

    pub async fn talk<T: Talk>(self, talk: T) -> Result<acp::Result<T::Answer>> {
        let (program, model) = (self.program, self.model);
        let mut args = Vec::new();
        let mut env: Vec<(OsString, OsString)> = Vec::new();
        let state = self.own.map(|own| {
            args = arguments(self.kind, own.tools);
            env.push(("HOME".into(), own.home.into()));
            own.state
        });
        Ok(match self.kind {
            AgentKind::Claude => {
                let helper = vec![program::own()?.path.into(), "__permission".into()];
                let mut claude = claude::ClaudeConfig::new(helper);
                claude.program = program;
                claude.model = model;
                claude.config_dir = state;
                claude.env = env;
                claude.args = args;
                talk.with(claude::adapter(claude)).await
            }
            AgentKind::Codex => {
                let mut codex = codex::CodexConfig::new();
                codex.program = program;
                codex.model = model;
                codex.home = state;
                codex.env = env;
                codex.args = args;
                talk.with(codex::adapter(codex)).await
            }
            AgentKind::Pi => {
                let mut pi = pi::PiConfig::new();
                pi.program = program;
                pi.model = model;
                if let Some(state) = state {
                    pi.session_dir = Some(state.join("sessions"));
                    env.push((PI_STATE.into(), state.into()));
                }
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
