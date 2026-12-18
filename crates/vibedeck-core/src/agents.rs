//! Agent command line tools: which are installed, how to start and resume them.

use std::path::Path;

use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::cmd;

/// How an agent CLI is called. In arguments, `{prompt}` and `{session}` are placeholders.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Agent {
    pub id: String,
    pub name: String,
    pub command: String,
    /// Arguments that pass a first prompt to an interactive session. Empty: not supported,
    /// the prompt is offered for pasting instead.
    #[serde(default)]
    pub prompt: Vec<String>,
    /// Arguments for a new session with a known id. Empty: the CLI picks its own id.
    #[serde(default)]
    pub session: Vec<String>,
    /// Arguments that continue a session; without `{session}` it is the latest one in the folder.
    #[serde(default)]
    pub resume: Vec<String>,
    #[serde(default)]
    pub custom: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct Installed {
    #[serde(flatten)]
    pub agent: Agent,
    pub path: Option<String>,
}

pub fn known() -> Vec<Agent> {
    let a = |id: &str, name: &str, command: &str, prompt: &[&str], resume: &[&str]| Agent {
        id: id.into(),
        name: name.into(),
        command: command.into(),
        prompt: prompt.iter().map(|s| s.to_string()).collect(),
        session: vec![],
        resume: resume.iter().map(|s| s.to_string()).collect(),
        custom: false,
    };
    let mut claude = a("claude", "Claude Code", "claude", &["--", "{prompt}"], &["--resume", "{session}"]);
    claude.session = vec!["--session-id".into(), "{session}".into()];
    vec![
        claude,
        a("codex", "Codex", "codex", &["--", "{prompt}"], &["resume", "--last"]),
        a("gemini", "Gemini CLI", "gemini", &["-i", "{prompt}"], &["--resume", "latest"]),
        a("opencode", "OpenCode", "opencode", &["--prompt", "{prompt}"], &["--continue"]),
        a("aider", "Aider", "aider", &[], &["--restore-chat-history"]),
        a("copilot", "GitHub Copilot CLI", "copilot", &["-i", "{prompt}"], &["--continue"]),
        a("cursor", "Cursor Agent", "cursor-agent", &["{prompt}"], &["resume"]),
        a("qwen", "Qwen Code", "qwen", &["-i", "{prompt}"], &["--continue"]),
        a("goose", "Goose", "goose", &[], &["session", "--resume"]),
        a("amp", "Amp", "amp", &[], &["threads", "continue"]),
        a("crush", "Crush", "crush", &[], &[]),
        a("droid", "Factory Droid", "droid", &["{prompt}"], &["--resume"]),
        a("kiro", "Kiro CLI", "kiro-cli", &[], &[]),
        a("vibe", "Mistral Vibe", "vibe", &[], &["--continue"]),
        a("hermes", "Hermes Agent", "hermes", &[], &[]),
        a("openhands", "OpenHands", "openhands", &[], &[]),
        a("plandex", "Plandex", "plandex", &[], &[]),
        a("llxprt", "LLxprt Code", "llxprt", &["-i", "{prompt}"], &[]),
        a("kimi", "Kimi CLI", "kimi", &[], &["--continue"]),
        a("auggie", "Auggie", "auggie", &["{prompt}"], &["--continue"]),
    ]
}

/// Known agents with the user's additions and changes applied, installed ones first.
pub fn list(custom: &[Agent]) -> Vec<Installed> {
    let mut all = known();
    for c in custom {
        match all.iter_mut().find(|a| a.id == c.id) {
            Some(a) => *a = c.clone(),
            None => all.push(c.clone()),
        }
    }
    let mut out: Vec<_> = all
        .into_iter()
        .map(|agent| Installed { path: cmd::which(&agent.command).map(|p| p.to_string_lossy().into_owned()), agent })
        .collect();
    out.sort_by_key(|i| i.path.is_none());
    out
}

/// These read AGENTS.md (or CLAUDE.md, which points to it) on their own.
const READS_AGENTS_MD: [&str; 9] =
    ["claude", "codex", "opencode", "copilot", "cursor", "amp", "crush", "droid", "auggie"];

/// The first prompt of a session. Agents that do not read AGENTS.md on their own are told to,
/// so that the project's rules reach every agent.
pub fn brief(a: &Agent, root: &Path, prompt: &str) -> String {
    if READS_AGENTS_MD.contains(&a.id.as_str()) || !root.join("AGENTS.md").is_file() {
        return prompt.into();
    }
    format!("Read AGENTS.md first and follow its rules.\n\n{prompt}").trim_end().into()
}

#[derive(Debug, PartialEq)]
pub struct Launch {
    pub argv: Vec<String>,
    /// The prompt, when the CLI cannot take it as an argument.
    pub paste: Option<String>,
}

/// Command line for a new or resumed session.
pub fn launch(a: &Agent, args: &str, prompt: &str, session: &str, resume: bool) -> Result<Launch> {
    let fill =
        |v: &[String]| -> Vec<String> {
            v.iter()
                .map(|s| {
                    if s.contains("{prompt}") { s.replace("{prompt}", prompt) } else { s.replace("{session}", session) }
                })
                .collect()
        };
    let extra = shell_words::split(args).map_err(|e| anyhow::anyhow!("extra arguments: {e}"))?;
    let mut argv = vec![a.command.clone()];
    let mut paste = None;
    if resume {
        if a.resume.is_empty() {
            bail!("{} has no known way to resume a session", a.name);
        }
        argv.extend(fill(&a.resume));
        argv.extend(extra);
    } else {
        argv.extend(fill(&a.session));
        argv.extend(extra);
        if !prompt.trim().is_empty() {
            if a.prompt.is_empty() {
                paste = Some(prompt.into());
            } else {
                argv.extend(fill(&a.prompt));
            }
        }
    }
    Ok(Launch { argv, paste })
}

/// A Claude Code session anywhere on this machine.
#[derive(Debug, Clone, Serialize)]
pub struct Live {
    pub pid: i64,
    pub cwd: String,
    pub session: String,
    pub name: String,
    /// `busy`, `idle`, `waiting`, …
    pub status: String,
    pub started: i64,
}

pub fn claude_sessions() -> Vec<Live> {
    if cmd::which("claude").is_none() {
        return vec![];
    }
    let mut c = cmd::command("claude", Path::new("/"));
    c.args(["agents", "--json"]);
    let Ok(out) = cmd::run(c) else { return vec![] };
    parse_claude(&out)
}

fn parse_claude(json: &str) -> Vec<Live> {
    let v: Value = serde_json::from_str(json).unwrap_or_default();
    v.as_array()
        .into_iter()
        .flatten()
        .map(|s| Live {
            pid: s["pid"].as_i64().unwrap_or(0),
            cwd: s["cwd"].as_str().unwrap_or_default().into(),
            session: s["sessionId"].as_str().unwrap_or_default().into(),
            name: s["name"].as_str().unwrap_or_default().into(),
            status: s["status"].as_str().unwrap_or("running").into(),
            started: s["startedAt"].as_i64().unwrap_or(0) / 1000,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_lines() {
        let k = known();
        let l = launch(&k[0], "--model 'a b'", "-hi {session}", "ID", false).unwrap();
        assert_eq!(l.argv[..5], ["claude", "--session-id", "ID", "--model", "a b"]);
        assert_eq!(l.argv[5..], ["--", "-hi {session}"]);
        assert_eq!(launch(&k[0], "", "x", "ID", true).unwrap().argv, ["claude", "--resume", "ID"]);
        let aider = k.iter().find(|a| a.id == "aider").unwrap();
        let l = launch(aider, "", "hello", "", false).unwrap();
        assert_eq!((l.argv.len(), l.paste.as_deref()), (1, Some("hello")));
        assert!(launch(aider, "'", "", "", false).is_err());
    }

    #[test]
    fn claude_json() {
        let l = parse_claude(r#"[{"pid":5,"cwd":"/a","startedAt":9000,"sessionId":"s","status":"busy"}]"#);
        assert_eq!((l[0].pid, l[0].status.as_str(), l[0].started), (5, "busy", 9));
        assert!(parse_claude("oops").is_empty());
    }
}
