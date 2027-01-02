//! Starts an agent of any kind and hands it to whoever talks with it. Every
//! role goes through here.

use crate::config::{self, AgentKind};
use crate::error::{Error, Result};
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
    /// The way to the tools of Gate, where the agent has one.
    pub gate: Option<Gate>,
}

/// Where an agent finds the tools of Gate.
pub struct Gate {
    pub address: String,
    /// What Pi takes them from: acp-adapter hands no server on to it.
    pub extension: Option<PathBuf>,
}

impl Gate {
    /// Writes what this kind of agent needs besides the address into `dir`,
    /// where the agent must not be able to write. Its settings are in `state`.
    pub fn lay_out(kind: AgentKind, address: String, dir: &Path, state: &Path) -> Result<Self> {
        let mut extension = None;
        if kind == AgentKind::Pi {
            names_no_server(&state.join("mcp.json"))?;
            let (name, at) = (serde_json::json!(SERVER), serde_json::json!(address));
            let text = format!(
                "export default (pi) => {{\n  pi.registerMcpServer({name}, {{ \"url\": {at}, \"exposure\": \"direct\" }});\n}};\n"
            );
            let file = dir.join("gate.js");
            std::fs::write(&file, text)?;
            extension = Some(file);
        }
        Ok(Self { address, extension })
    }
}

/// Pi takes a server of its settings before one that an extension names, and
/// asks nobody about the tools of either. There is no switch for the settings
/// alone.
fn names_no_server(settings: &Path) -> Result<()> {
    let text = std::fs::read_to_string(settings)?;
    let named = serde_json::from_str::<serde_json::Value>(&text);
    let is_empty = named.is_ok_and(|named| match named.get("mcpServers") {
        None => named.is_object(),
        Some(servers) => servers.as_object().is_some_and(|all| all.is_empty()),
    });
    is_empty.then_some(()).ok_or_else(|| {
        Error::configuration(
            "`mcp.json` of the secretary's Pi must name no server: connect accounts to Gate instead",
        )
    })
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
            if let Some(gate) = &self.gate {
                args.extend(for_gate(self.kind, gate));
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
        // An extension can start any program and give Pi tools that nobody
        // is asked about, and so can a server it is told of. Without this Pi
        // also loads what the folder it works in holds of them.
        (AgentKind::Pi, true) => &["--no-extensions", "--no-approve"],
        (AgentKind::Pi, false) => &["--no-tools", "--no-extensions", "--no-approve"],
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

/// The servers a session is opened with, for the tools of Gate at the address.
/// Codex and Pi were started with them, and what its session is told would
/// stand in the place of Codex's settings.
pub fn servers(kind: AgentKind, gate: Option<&str>) -> Vec<McpServer> {
    let gate = gate.filter(|_| kind == AgentKind::Claude);
    let server = gate.map(|address| McpServer::Http(McpServerHttp::new(SERVER, address)));
    server.into_iter().collect()
}

/// The arguments by which Codex and Pi find the tools of Gate. By its own Codex
/// would have each call confirmed in a form that nobody fills in here, while
/// Gate has the person asked itself. Pi has its client for such tools in an
/// extension of its own.
fn for_gate(kind: AgentKind, gate: &Gate) -> Vec<OsString> {
    if let Some(extension) = &gate.extension {
        return vec![
            "-e".into(),
            "builtin:mcp".into(),
            "-e".into(),
            extension.into(),
        ];
    }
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
    let address = set("url", &gate.address).into_iter();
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
        let pi = given(AgentKind::Pi, false);
        assert_eq!(pi, ["--no-tools", "--no-extensions", "--no-approve"]);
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
        let dir = tempfile::tempdir().unwrap();
        let address = "http://127.0.0.1:41870/mcp";
        let way = |kind| Gate::lay_out(kind, address.into(), dir.path(), dir.path()).unwrap();
        let args = for_gate(AgentKind::Codex, &way(AgentKind::Codex)).into_iter();
        let args: Vec<String> = args.map(|arg| arg.into_string().unwrap()).collect();
        let gate = &settings(&args)["mcp_servers"][SERVER];
        assert_eq!(gate["url"].as_str(), Some(address));
        assert_eq!(
            gate["default_tools_approval_mode"].as_str(),
            Some("approve")
        );
        let claude = way(AgentKind::Claude);
        assert!(for_gate(AgentKind::Claude, &claude).is_empty());
        for other in [claude, way(AgentKind::Codex)] {
            assert_eq!(other.extension, None);
        }
    }

    #[test]
    fn pi_takes_the_tools_of_gate_from_the_extension_of_akasha_alone() {
        let dir = tempfile::tempdir().unwrap();
        let address = "http://127.0.0.1:41870/mcp";
        std::fs::write(dir.path().join("mcp.json"), "{}\n").unwrap();
        let way = Gate::lay_out(AgentKind::Pi, address.into(), dir.path(), dir.path()).unwrap();
        let file = way.extension.clone().unwrap();
        let args = [given(AgentKind::Pi, true), {
            let args = for_gate(AgentKind::Pi, &way).into_iter();
            args.map(|arg| arg.into_string().unwrap()).collect()
        }];
        assert_eq!(
            args.concat(),
            [
                "--no-extensions",
                "--no-approve",
                "-e",
                "builtin:mcp",
                "-e",
                file.to_str().unwrap()
            ]
        );
        let text = std::fs::read_to_string(file).unwrap();
        let given = text.split_once("registerMcpServer(").unwrap().1;
        let given = format!("[{}]", given.split_once(");").unwrap().0);
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&given).unwrap(),
            serde_json::json!(["gate", { "url": address, "exposure": "direct" }])
        );
    }

    #[test]
    fn pi_is_led_to_gate_only_where_its_settings_name_no_other_server() {
        let dir = tempfile::tempdir().unwrap();
        let led = |settings: &str| {
            std::fs::write(dir.path().join("mcp.json"), settings).unwrap();
            let address = "http://127.0.0.1:41870/mcp".into();
            Gate::lay_out(AgentKind::Pi, address, dir.path(), dir.path())
        };
        for none in ["{}\n", r#"{"mcpServers":{}}"#] {
            assert!(led(none).is_ok(), "{none}");
        }
        for other in [
            r#"{"mcpServers":{"gate":{"url":"http://127.0.0.1:1/mcp"}}}"#,
            r#"{"mcpServers":{"archive":{"command":"archive"}}}"#,
            r#"{"mcpServers":[]}"#,
            "{",
        ] {
            let error = led(other).err().unwrap();
            assert_eq!(error.code(), "invalid_configuration", "{other}");
            assert!(!error.to_string().contains("archive"));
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
        assert!(servers(AgentKind::Pi, address).is_empty());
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
