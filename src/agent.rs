//! Starts an agent of any kind and hands it to whoever talks with it. Every
//! role goes through here.

use crate::config::{self, AgentKind};
use crate::error::Result;
use crate::outside::SERVER;
use crate::permission::BY_RULE;
use crate::program;
use acp_adapter::acp::v1::schema::{McpServer, McpServerHttp};
use acp_adapter::acp::{self, Client, ConnectTo};
use acp_adapter::{claude, codex, pi};
use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// Names the folder of Pi's state.
pub const PI_STATE: &str = "PI_CODING_AGENT_DIR";

/// Stands where the instructions of a coding agent would be when it only
/// answers. They are long, speak of tools it does not have, and count against
/// the person's limits with every question.
const ONLY_ANSWER: &str =
    "Answer the one question you are given, in the form it asks for, and say nothing else.";

pub struct Launch {
    pub kind: AgentKind,
    pub model: Option<String>,
    pub program: PathBuf,
    /// Where the agent finds itself. The person's own agent is nowhere else
    /// than usual.
    pub own: Option<Own>,
    /// The address of Gate's tools, where the agent has a way there.
    pub gate: Option<String>,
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
            gate: None,
        }
    }

    pub async fn talk<T: Talk>(self, talk: T) -> Result<acp::Result<T::Answer>> {
        let (program, model) = (self.program, self.model);
        let mut args = Vec::new();
        let mut env: Vec<(OsString, OsString)> = Vec::new();
        let mut state = None;
        if let Some(own) = self.own {
            // Codex takes its instructions from a file only.
            let instructions = own.home.join("instructions.md");
            if !own.tools {
                std::fs::write(&instructions, ONLY_ANSWER)?;
            }
            args = arguments(self.kind, own.tools, &instructions);
            if let Some(address) = &self.gate {
                args.extend(for_gate(self.kind, address));
            }
            env.push(("HOME".into(), own.home.into()));
            state = Some(own.state);
        }
        Ok(match self.kind {
            AgentKind::Claude => {
                let helper = helper(program::own()?.path, state.is_some());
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

/// What Claude Code starts to have its permission requests answered.
fn helper(program: PathBuf, by_rule: bool) -> Vec<OsString> {
    let mut helper = vec![program.into(), "__permission".into()];
    helper.extend(by_rule.then(|| BY_RULE.into()));
    helper
}

fn arguments(kind: AgentKind, tools: bool, instructions: &Path) -> Vec<OsString> {
    let args: &[&str] = match (kind, tools) {
        // The account's own connectors would come along otherwise.
        (AgentKind::Claude, true) => &["--strict-mcp-config"],
        (AgentKind::Claude, false) => &[
            "--strict-mcp-config",
            "--tools",
            "",
            "--system-prompt",
            ONLY_ANSWER,
        ],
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
    let mut args: Vec<OsString> = args.iter().map(OsString::from).collect();
    if (kind, tools) == (AgentKind::Codex, false) {
        // JSON writes a text as TOML reads it.
        let file = serde_json::json!(instructions.to_string_lossy());
        args.extend([
            "-c".into(),
            format!("model_instructions_file={file}").into(),
        ]);
        for setting in NEEDLESS {
            args.extend(["-c".into(), setting.into()]);
        }
    }
    args
}

/// Whether the agent can be given tools of others. The adapter hands none on to
/// Pi and does not say so, and Pi would take itself for led to Gate.
pub fn takes_servers(kind: AgentKind) -> bool {
    kind != AgentKind::Pi
}

/// The servers a session is opened with, for the tools of Gate at the address.
/// Codex has them in its settings already, and what its session is told would
/// stand in their place.
pub fn servers(kind: AgentKind, gate: Option<&str>) -> Vec<McpServer> {
    let gate = gate.filter(|_| kind != AgentKind::Codex);
    let server = gate.map(|address| McpServer::Http(McpServerHttp::new(SERVER, address)));
    server.into_iter().collect()
}

/// The settings by which Codex finds the tools of Gate. By its own it would
/// have each call confirmed in a form that nobody fills in here, while Gate has
/// the person asked itself.
fn for_gate(kind: AgentKind, address: &str) -> Vec<OsString> {
    if kind != AgentKind::Codex {
        return Vec::new();
    }
    let set = |name: &str, value: &str| {
        // JSON writes a text as TOML reads it.
        let value = serde_json::json!(value);
        [
            "-c".into(),
            format!("mcp_servers.{SERVER}.{name}={value}").into(),
        ]
    };
    let address = set("url", address).into_iter();
    address
        .chain(set("default_tools_approval_mode", "approve"))
        .collect()
}

/// What Codex would put before a question, or offer beside it, that no answer
/// needs. These are settings and not `--disable`, because a version of Codex
/// that does not know one ignores a setting and refuses to start on the other.
const NEEDLESS: &[&str] = &[
    "include_permissions_instructions=false",
    "include_environment_context=false",
    "include_apps_instructions=false",
    "include_collaboration_mode_instructions=false",
    "skills.include_instructions=false",
    "project_doc_max_bytes=0",
    "agents.enabled=false",
    "features.browser_use=false",
    "features.browser_use_external=false",
    "features.browser_use_full_cdp_access=false",
    "features.code_mode_host=false",
    "features.computer_use=false",
    "features.goals=false",
    "features.hooks=false",
    "features.image_generation=false",
    "features.in_app_browser=false",
    "features.memories=false",
    "features.multi_agent=false",
    "features.plugins=false",
    "features.remote_plugin=false",
    "features.skill_mcp_dependency_install=false",
    "features.sleep_tool=false",
    "features.tool_suggest=false",
    "features.unified_exec=false",
    "features.view_image=false",
    "features.workspace_dependencies=false",
];

#[cfg(test)]
mod tests {
    use super::*;

    fn given(kind: AgentKind, tools: bool) -> Vec<String> {
        let file = Path::new("/tmp/a \"b\"/instructions.md");
        let args = arguments(kind, tools, file).into_iter();
        args.map(|arg| arg.into_string().unwrap()).collect()
    }

    fn settings(args: &[String]) -> toml::Table {
        let mut pairs = args.windows(2).filter(|pair| pair[0] == "-c");
        let lines: Vec<&str> = pairs.by_ref().map(|pair| pair[1].as_str()).collect();
        lines.join("\n").parse().unwrap()
    }

    #[test]
    fn only_an_agent_of_akasha_s_is_told_that_a_rule_refused() {
        let program = PathBuf::from("/bin/akasha");
        let own = helper(program.clone(), true);
        assert_eq!(own, ["/bin/akasha", "__permission", "--by-rule"]);
        assert_eq!(helper(program, false), ["/bin/akasha", "__permission"]);
    }

    #[test]
    fn an_agent_that_only_answers_gets_no_tools() {
        let claude = given(AgentKind::Claude, false);
        assert!(claude.windows(2).any(|pair| pair == ["--tools", ""]));
        assert_eq!(given(AgentKind::Pi, false), ["--no-tools"]);
        let codex = given(AgentKind::Codex, false);
        let off: Vec<&str> = codex
            .windows(2)
            .filter(|pair| pair[0] == "--disable")
            .map(|pair| pair[1].as_str())
            .collect();
        // Only what must not be missed is named this way.
        assert_eq!(off, ["apps", "shell_tool"]);
        let settings = settings(&codex);
        assert_eq!(settings["sandbox_mode"].as_str(), Some("read-only"));
        assert_eq!(settings["web_search"].as_str(), Some("disabled"));
        assert_eq!(settings["approval_policy"].as_str(), Some("on-request"));
    }

    #[test]
    fn an_agent_that_only_answers_is_told_nothing_else() {
        let claude = given(AgentKind::Claude, false);
        let told = ["--system-prompt", ONLY_ANSWER];
        assert!(claude.windows(2).any(|pair| pair == told));
        let settings = settings(&given(AgentKind::Codex, false));
        let file = settings["model_instructions_file"].as_str();
        assert_eq!(file, Some("/tmp/a \"b\"/instructions.md"));
        assert_eq!(settings["agents"]["enabled"].as_bool(), Some(false));
    }

    #[test]
    fn no_agent_asks_again_about_what_gate_decides() {
        let address = "http://127.0.0.1:41870/mcp";
        let args = for_gate(AgentKind::Codex, address).into_iter();
        let args: Vec<String> = args.map(|arg| arg.into_string().unwrap()).collect();
        let gate = &settings(&args)["mcp_servers"][SERVER];
        assert_eq!(gate["url"].as_str(), Some(address));
        assert_eq!(
            gate["default_tools_approval_mode"].as_str(),
            Some("approve")
        );
        for kind in [AgentKind::Claude, AgentKind::Pi] {
            assert!(for_gate(kind, address).is_empty());
        }
    }

    #[test]
    fn an_agent_is_told_once_where_gate_is_and_nothing_that_lets_it_in() {
        let address = Some("http://127.0.0.1:41870/mcp");
        let told = serde_json::to_value(servers(AgentKind::Claude, address)).unwrap();
        let gate = serde_json::json!([{
            "type": "http", "name": "gate", "url": "http://127.0.0.1:41870/mcp", "headers": [],
        }]);
        assert_eq!(told, gate);
        assert!(servers(AgentKind::Codex, address).is_empty());
        assert!(servers(AgentKind::Claude, None).is_empty());
        assert!(takes_servers(AgentKind::Claude) && takes_servers(AgentKind::Codex));
        assert!(
            !takes_servers(AgentKind::Pi),
            "it is told that it has no way"
        );
    }

    #[test]
    fn the_secretary_keeps_the_instructions_of_its_agent() {
        for kind in [AgentKind::Claude, AgentKind::Codex, AgentKind::Pi] {
            let args = given(kind, true).join(" ");
            assert!(!args.contains("instructions"), "{args}");
            assert!(!args.contains("--system-prompt"), "{args}");
        }
    }
}
