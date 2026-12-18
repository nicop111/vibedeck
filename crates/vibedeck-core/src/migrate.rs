//! Existing plans, agent rules and logs of a project, and the prompt for an agent that moves them
//! into the standard structure.

use std::collections::BTreeSet;
use std::path::Path;

use serde::Serialize;

use crate::{config::Config, git, roadmap};

const PROMPT: &str = include_str!("../../../templates/migrate-prompt.md");

/// A file whose content belongs somewhere else in the standard structure.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Source {
    pub path: String,
    /// `plan`, `knowledge`, `log`, `commands` or `notes`
    pub kind: &'static str,
    /// Files outside git may be private, so the agent has to ask before it copies from them.
    pub tracked: bool,
}

/// Everything the setup page needs to offer the migration.
#[derive(Debug, Serialize)]
pub struct Migration {
    pub sources: Vec<Source>,
    pub prompt: String,
}

/// What a file is for, judged by its name only.
fn kind(path: &str) -> Option<&'static str> {
    let lower = path.to_lowercase();
    let (dir, name) = lower.rsplit_once('/').unwrap_or(("", &lower));
    if matches!(name, ".cursorrules" | ".windsurfrules" | ".clinerules" | "copilot-instructions.md")
        || dir == ".cursor/rules"
    {
        return Some("knowledge");
    }
    if matches!(name, "makefile" | "gnumakefile" | "taskfile.yml" | "taskfile.yaml") {
        return Some("commands");
    }
    let (stem, ext) = name.rsplit_once('.').unwrap_or((name, ""));
    if !matches!(ext, "" | "md" | "txt" | "markdown" | "org") {
        return None;
    }
    // `todo-app.md` and `plan_v2.md` count as well.
    match stem.split(['-', '_', ' ', '.']).next().unwrap_or_default() {
        "plan" | "plans" | "todo" | "todos" | "roadmap" | "backlog" | "tasks" | "milestones" | "status" => Some("plan"),
        "claude" | "gemini" | "qwen" | "agent" | "agents" | "memory" | "conventions" | "architecture" | "decisions"
        | "design"
            if !ext.is_empty() =>
        {
            Some("knowledge")
        }
        "changelog" | "progress" | "devlog" | "journal" | "worklog" if !ext.is_empty() => Some("log"),
        "notes" | "ideas" if !ext.is_empty() => Some("notes"),
        _ => None,
    }
}

/// The standard file itself, when it needs no migration.
fn in_place(root: &Path, path: &str) -> bool {
    match path {
        "AGENTS.md" => true,
        "CLAUDE.md" => std::fs::read_to_string(root.join(path)).is_ok_and(|s| s.trim() == "@AGENTS.md"),
        roadmap::FILE => roadmap::Roadmap::load(root)
            .ok()
            .flatten()
            .is_some_and(|r| r.items().next().is_some() && r.items().all(|i| i.id.is_some())),
        _ => false,
    }
}

/// Look in the root, its folders and the usual hidden folders of agents. Symbolic links, tests and
/// dependencies are left out.
pub fn find(root: &Path) -> Vec<Source> {
    let mut dirs: Vec<String> =
        ["", ".agent", ".agents", ".ai", ".claude", ".cursor/rules", ".github"].map(String::from).to_vec();
    for e in std::fs::read_dir(root).into_iter().flatten().flatten() {
        let n = e.file_name().to_string_lossy().into_owned();
        let skip = n.starts_with('.')
            || ["target", "node_modules", "build", "dist", "tests", "test", "vendor", "templates", "examples"]
                .contains(&n.as_str());
        if !skip && e.file_type().is_ok_and(|t| t.is_dir()) {
            dirs.push(n);
        }
    }
    dirs.sort();
    let tracked: BTreeSet<String> =
        git::git(root, &["ls-files", "-z"]).unwrap_or_default().split('\0').map(Into::into).collect();
    let mut out = vec![];
    for d in dirs {
        if root.join(&d).symlink_metadata().is_ok_and(|m| m.is_symlink()) {
            continue;
        }
        let mut files: Vec<String> = std::fs::read_dir(root.join(&d))
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| !n.contains(['\n', '`']))
            .map(|n| if d.is_empty() { n } else { format!("{d}/{n}") })
            .collect();
        files.sort();
        out.extend(files.into_iter().filter_map(|path| {
            let kind = kind(&path)?;
            (!in_place(root, &path)).then(|| Source { tracked: tracked.contains(&path), kind, path })
        }));
    }
    out
}

/// The sources of a project and the prompt for the agent.
pub fn plan(root: &Path) -> Migration {
    let sources = find(root);
    let list = if sources.is_empty() {
        "- No separate plans were found. Derive the roadmap from the README, the code and the history.".to_string()
    } else {
        sources
            .iter()
            .map(|s| {
                let what = match s.kind {
                    "plan" => "plan or roadmap",
                    "knowledge" => "knowledge for agents",
                    "log" => "progress log or changelog",
                    "commands" => "build commands",
                    _ => "notes",
                };
                format!("- `{}` ({what}{})", s.path, if s.tracked { "" } else { ", not in git" })
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    // The list comes last, so that file names cannot contain a placeholder.
    let prompt = PROMPT.trim_end().replace("{{progress}}", &Config::load_or_default(root).progress.path);
    Migration { sources, prompt: prompt.replacen("{{sources}}", &list, 1) }
}
