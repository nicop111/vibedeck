//! Creating new projects and bringing existing ones to the standard structure.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

use crate::config::Config;
use crate::tech::{self, Found};
use crate::{cmd, git, just, project, roadmap, secrets};

const HOOKS: [(&str, &str); 4] = [
    ("format-staged", include_str!("../../../templates/githooks/format-staged")),
    ("pre-commit", include_str!("../../../templates/githooks/pre-commit")),
    ("commit-msg", include_str!("../../../templates/githooks/commit-msg")),
    ("post-rewrite", include_str!("../../../templates/githooks/post-rewrite")),
];
/// Added to an existing pre-commit hook.
const CALL_FORMAT: &str = "\"$(git rev-parse --show-toplevel)/.githooks/format-staged\" || exit 1 # added by vibedeck";
const FIRST_FORMAT: &str = "Commits will format the whole project. Run `just format` once and commit the result on its own, so that it does not mix with other changes.";
const VERSION_SH: &str = include_str!("../../../templates/version.sh");
const AGENTS: &str = include_str!("../../../templates/AGENTS.md");
const AGENTS_SECTION: &str = include_str!("../../../templates/AGENTS.section.md");
const SETUP_PROMPT: &str = include_str!("../../../templates/setup-prompt.md");
const SECTION_HEADING: &str = "## Working on this project";

/// A file to create or extend. Nothing is written until it is accepted.
#[derive(Debug, Clone, Serialize)]
pub struct Proposal {
    pub path: String,
    pub exists: bool,
    pub reason: String,
    pub content: String,
    /// Unified diff against the current file.
    pub diff: String,
    pub executable: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct Plan {
    pub config: Config,
    pub proposals: Vec<Proposal>,
    pub enable_hooks: bool,
    pub notices: Vec<String>,
}

struct Draft<'a> {
    root: &'a Path,
    proposals: Vec<Proposal>,
}

impl Draft<'_> {
    fn add(&mut self, path: &str, content: String, reason: &str, executable: bool) {
        let old = std::fs::read_to_string(self.root.join(path)).ok();
        if old.as_deref() == Some(&content) {
            return;
        }
        let diff = similar::TextDiff::from_lines(old.as_deref().unwrap_or(""), &content)
            .unified_diff()
            .context_radius(3)
            .to_string();
        self.proposals.push(Proposal {
            path: path.into(),
            exists: old.is_some(),
            reason: reason.into(),
            content,
            diff,
            executable,
        });
    }

    fn missing(&self, path: &str) -> bool {
        self.root.join(path).symlink_metadata().is_err()
    }
}

fn joined(text: &str, addition: &str) -> String {
    let gap = if text.is_empty() || text.ends_with("\n\n") {
        ""
    } else if text.ends_with('\n') {
        "\n"
    } else {
        "\n\n"
    };
    format!("{text}{gap}{addition}")
}

// ── Text of the generated files ──────────────────────────────────────────────

/// Recipe text for the wanted standard names.
fn recipe_text(cfg: &Config, found: &[Found], wanted: &[&str], hooks: bool) -> String {
    let doc = |n: &str| match n {
        "setup" => "One-time setup after cloning: git hooks and dependencies",
        "build" => "Build everything for development",
        "release" => "Build the optimised release",
        "run" => "Run the app",
        "test" => "Run all tests",
        "coverage" => "Measure which lines the tests cover",
        "format" => "Format all code (the pre-commit hook does this too)",
        "lint" => "Check formatting and lints",
        "clean" => "Remove all build artifacts",
        "version" => "Print the version of the current commit",
        "secrets" => "Scan the whole git history for secrets and email addresses",
        "sign" => "Sign release files: `just sign path/to/file`",
        _ => "",
    };
    let mut out = String::new();
    for name in wanted {
        let mut lines: Vec<String> = vec![];
        let mut head = name.to_string();
        match *name {
            "version" => match cfg.versioning.scheme.as_str() {
                "date-hash" => lines.push("@scripts/version.sh".into()),
                _ => lines.push("@git describe --tags --always --dirty".into()),
            },
            "secrets" => lines.push("gitleaks git --redact --log-opts=--all .".into()),
            "sign" => {
                let key = &cfg.signing.key;
                head = "sign file".into();
                match cfg.signing.method.as_str() {
                    "android" => {
                        let alias = if cfg.signing.alias.is_empty() { &cfg.name } else { &cfg.signing.alias };
                        lines.extend([
                            "#!/usr/bin/env bash".into(),
                            "set -euo pipefail".into(),
                            "# Asks for the keystore password.".into(),
                            "# Build tools of the SDK, or the ones installed on the system.".into(),
                            "tools=$(ls -d \"${ANDROID_HOME:-$HOME/Android/Sdk}\"/build-tools/* 2>/dev/null | sort -V | tail -n 1 || true)".into(),
                            "[ -z \"$tools\" ] || PATH=\"$tools:$PATH\"".into(),
                            "aligned=\"{{without_extension(file)}}-aligned.apk\"".into(),
                            "zipalign -P 16 -f 4 '{{file}}' \"$aligned\"".into(),
                            format!(
                                "apksigner sign --ks \"${{KEYSTORE:-{}}}\" --ks-key-alias '{alias}' --out '{{{{without_extension(file)}}}}-signed.apk' \"$aligned\"",
                                key.replacen('~', "$HOME", 1)
                            ),
                            "rm \"$aligned\"".into(),
                            "apksigner verify --print-certs '{{without_extension(file)}}-signed.apk'".into(),
                        ]);
                    }
                    _ => lines.push(format!("gpg --armor --detach-sign --local-user '{key}' '{{{{file}}}}'")),
                }
            }
            _ => {
                if *name == "setup" && hooks {
                    lines.push("git config core.hooksPath .githooks".into());
                }
                for f in found {
                    let t = tech::get(&f.tech);
                    let Some((_, cmds)) = t.recipes.iter().find(|(n, _)| n == name) else { continue };
                    for c in *cmds {
                        // Doubled braces would start a just expression.
                        let c = c.replace("{{", "{{{{");
                        lines.push(if f.dir.is_empty() || c.starts_with('#') {
                            c
                        } else {
                            format!("cd {} && {}", shell_words::quote(&f.dir), c.trim_start_matches('@'))
                        });
                    }
                }
            }
        }
        if lines.is_empty() {
            continue;
        }
        out.push_str(&format!("\n# {}\n{head}:\n", doc(name)));
        for l in lines {
            out.push_str(&format!("    {l}\n"));
        }
    }
    out
}

fn justfile(cfg: &Config, found: &[Found]) -> String {
    let mut wanted = just::STANDARD.to_vec();
    if has_signing(cfg) {
        wanted.push("sign");
    }
    format!(
        "# {} - project commands. `just` lists them, `just <recipe>` runs one.\n\nset shell := [\"bash\", \"-euo\", \"pipefail\", \"-c\"]\n\n# List all commands\ndefault:\n    @just --list --unsorted\n{}",
        cfg.name,
        recipe_text(cfg, found, &wanted, true)
    )
}

fn has_signing(cfg: &Config) -> bool {
    matches!(cfg.signing.method.as_str(), "android" | "gpg")
}

/// Formatting and documentation rules for the project's languages.
fn style(cfg: &Config) -> String {
    let mut techs: Vec<&tech::Tech> = cfg.technologies.iter().map(|t| tech::get(t)).collect();
    if techs.is_empty() {
        techs.push(tech::get("generic"));
    }
    // Tauri already names the rules of its Rust and web parts.
    if techs.iter().any(|t| t.id == "tauri") {
        techs.retain(|t| t.id != "rust" && t.id != "node");
    }
    let each = |f: fn(&tech::Tech) -> &str| match techs[..] {
        [t] => f(t).to_string(),
        _ => techs.iter().map(|t| format!("{}: {}", t.label, f(t))).collect::<Vec<_>>().join("; "),
    };
    let run = cfg.recipes.get("format").map_or("format", String::as_str);
    let formatting = if run.is_empty() {
        "Format what you change before you commit".to_string()
    } else {
        format!("`just {run}` formats everything, and the pre-commit hook runs it")
    };
    format!(
        "- **Formatting:** {}.\n  {formatting}. Keep the formatter's default style unless the project configures another one.\n- **Documentation:** {}.\n  Document every public item, and explain why where the code does not show it. Update the\n  documentation in the same commit as the code.",
        each(|t| t.formatter),
        each(|t| t.docs)
    )
}

fn agents_section(cfg: &Config) -> String {
    let section = AGENTS_SECTION.replace("{{style}}", &style(cfg)).replace("{{roadmap}}", roadmap::RULE.trim_end());
    let what = match cfg.history.method.as_str() {
        "screenshots" => "with screenshots of the visible result (light and dark if both exist)",
        "notes" => "with a short text: what changed and why",
        "both" => "with a short text and screenshots of the visible result",
        _ => {
            return section.replace("{{history}}\n", "");
        }
    };
    let image = if cfg.history.method == "notes" { "" } else { " --image shot.png" };
    section.replace(
        "{{history}}",
        &format!(
            "- **Document history:** when an item is done, add an entry to `{}/` {what}:\n  `<YYYY-MM-DD>-<HHMM>-<short-title>/entry.md` with a `# Title`, the lines `Date: 2027-01-31 14:05` (local time),\n  `Roadmap: R1` and `Commit: abc1234`, and the text.\n  Images go into the same folder (`vibedeck history add \"Title\" --item R1 --text \"…\"{image}`).\n  Items that only make sense together share one entry, with `Roadmap: R1, R2` and `Commit: abc1234, def5678`\n  (`--item R1 --item R2`, linked commits are added).\n  Keep personal data out of screenshots.",
            cfg.history.path
        ),
    )
}

/// Rules that describe the files vibedeck reads. Others, like the code style, belong to the project.
const OWN_RULES: [&str; 5] = ["Roadmap", "Commit often", "Link commits", "Rewriting history", "Document history"];

/// List items with the name of their rule and the indented lines below, and all text between them.
fn rules(section: &str) -> Vec<(Option<&str>, String)> {
    let mut out: Vec<(Option<&str>, String)> = vec![];
    for line in section.split_inclusive('\n') {
        if let Some((name, _)) = line.strip_prefix("- **").and_then(|l| l.split_once(":**")) {
            out.push((Some(name), line.into()));
        } else if line.starts_with([' ', '\t'])
            && let Some((Some(_), text)) = out.last_mut()
        {
            text.push_str(line);
        } else {
            out.push((None, line.into()));
        }
    }
    out
}

/// Bring vibedeck's own rules in an existing AGENTS.md up to date. Everything else stays.
fn update_section(agents: &str, cfg: &Config) -> String {
    let new = agents_section(cfg);
    let agents = &agents.replacen(roadmap::OLD_HEADING, SECTION_HEADING, 1);
    let Some((before, section)) = agents.split_once(SECTION_HEADING) else { return joined(agents, &new) };
    let (section, after) = section.split_at(section.find("\n## ").map_or(section.len(), |i| i + 1));
    let mut section = section.replace("- **Document progress:**", "- **Document history:**");
    if !section.ends_with('\n') {
        section.push('\n');
    }
    let new = new.split_once(SECTION_HEADING).map_or("", |(_, s)| s);
    let intro = new.split("\n- ").next().unwrap_or_default().trim();
    if !section.contains(intro) {
        section = format!("\n\n{intro}\n\n{}", section.trim_start_matches('\n'));
    }
    let mut old = rules(&section);
    // For example the rule for the history in a project that stopped to document it.
    let current: Vec<_> = rules(new).into_iter().filter_map(|(n, _)| n.map(String::from)).collect();
    old.retain(|(n, _)| n.is_none_or(|n| !OWN_RULES.contains(&n) || current.iter().any(|c| c == n)));
    let mut at = old.iter().position(|(name, _)| name.is_some()).unwrap_or(old.len());
    for (name, text) in rules(new).into_iter().filter(|(n, _)| n.is_some_and(|n| OWN_RULES.contains(&n))) {
        match old.iter().position(|(n, _)| *n == name) {
            Some(i) => (old[i].1, at) = (text, i + 1),
            None => {
                old.insert(at, (name, text));
                at += 1;
            }
        }
    }
    let section: String = old.into_iter().map(|(_, text)| text).collect();
    format!("{before}{SECTION_HEADING}{section}{after}")
}

fn agents_md(cfg: &Config) -> String {
    let list = |v: &[String]| if v.is_empty() { "not decided".to_string() } else { v.join(", ") };
    let versioning = match cfg.versioning.scheme.as_str() {
        "date-hash" => "`v<commit date>-<commit hash>`, printed by `just version`",
        "semver" => "semantic versioning, the version is set in the package manifest, releases are tagged `vX.Y.Z`",
        _ => "none",
    };
    // Single pass, so that placeholders inside values stay as they are.
    let values = [
        ("{{name}}", cfg.name.clone()),
        (
            "{{description}}",
            if cfg.description.is_empty() { "_No description yet._".into() } else { cfg.description.clone() },
        ),
        ("{{platforms}}", list(&cfg.platforms)),
        ("{{technologies}}", list(&cfg.technologies.iter().map(|t| tech_label(t)).collect::<Vec<_>>())),
        ("{{versioning}}", versioning.into()),
    ];
    let mut out = String::new();
    let mut rest = AGENTS;
    while let Some(i) = rest.find("{{") {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        match values.iter().find(|(k, _)| rest.starts_with(k)) {
            Some((k, v)) => {
                out.push_str(v);
                rest = &rest[k.len()..];
            }
            None => {
                out.push_str("{{");
                rest = &rest[2..];
            }
        }
    }
    out + rest + &agents_section(cfg)
}

fn tech_label(id: &str) -> String {
    tech::ALL.iter().find(|t| t.id == id).map_or_else(|| id.to_string(), |t| t.label.to_string())
}

fn roadmap_md(name: &str) -> String {
    format!(
        "# {name} - roadmap\n\nItems: `- [ ]` open, `- [~]` in progress, `- [x]` done. Link commits with `vibedeck link R1`.\n\n## M1: First version\n\n- [ ] R1: Agree on goals and architecture\n"
    )
}

fn gitignore_lines(found: &[Found]) -> Vec<&'static str> {
    let mut v = vec![];
    for f in found {
        for l in tech::get(&f.tech).ignore {
            if !v.contains(l) {
                v.push(*l);
            }
        }
    }
    v.extend([".env", ".notes/"]);
    v
}

fn mit(holder: &str) -> String {
    let year = &cmd::today()[..4];
    include_str!("../../../templates/LICENSE.mit").replace("{year}", year).replace("{holder}", holder)
}

// ── Existing projects ────────────────────────────────────────────────────────

/// Work out what is missing. Runs nothing from the project and writes nothing.
pub fn plan(root: &Path, wanted: Option<Config>) -> Result<Plan> {
    let mut notices = vec![];
    if !git::is_repo(root) {
        bail!("{} is not a git repository", root.display());
    }
    let found = tech::detect(root);
    let recipes = match just::recipes(root) {
        Ok(r) => r,
        Err(e) => {
            notices.push(format!("The justfile could not be read, so it is left alone: {e}"));
            vec![]
        }
    };
    let existing = Config::load(root)?;
    let is_new = existing.is_none();
    let cfg = wanted.or(existing).unwrap_or_else(|| detect_config(root, &found, &recipes));
    let mut d = Draft { root, proposals: vec![] };

    if is_new {
        d.add("vibedeck.toml", cfg.to_toml()?, "Project settings, detected from the repository", false);
    }

    // Recipes: a new justfile, or only the missing ones appended.
    let found_or_generic =
        if found.is_empty() { vec![Found { tech: "generic".into(), dir: String::new() }] } else { found.clone() };
    let hooks_path = git::config_get(root, "core.hooksPath");
    let own_hooks = hooks_path.as_deref().is_none_or(|h| h.trim_end_matches('/') == ".githooks");
    match just::file(root) {
        None => {
            let text = justfile(&cfg, &found_or_generic);
            if text.contains("\nformat:") {
                notices.push(FIRST_FORMAT.into());
            }
            d.add("justfile", text, "Standard commands", false);
        }
        Some(f) if !recipes.is_empty() => {
            let name = f.file_name().unwrap_or_default().to_string_lossy().into_owned();
            let have = |n: &str| recipes.iter().any(|r| r.name == n);
            let mut missing: Vec<&str> = just::standard(&cfg, &recipes)
                .into_iter()
                .filter(|s| s.recipe.is_none() && !have(&s.name))
                // Mapped to nothing: the project does not want it.
                .filter(|s| cfg.recipes.get(&s.name).is_none_or(|r| !r.is_empty()))
                .filter_map(|s| just::STANDARD.iter().find(|n| **n == s.name).copied())
                .collect();
            if has_signing(&cfg) && !have("sign") {
                missing.push("sign");
            }
            let add = recipe_text(&cfg, &found, &missing, own_hooks);
            if !add.is_empty() {
                let text = std::fs::read_to_string(&f)?;
                if add.contains("\nformat:") {
                    notices.push(FIRST_FORMAT.into());
                }
                let what = format!("Adds the missing recipes: {}", missing.join(", "));
                d.add(&name, joined(&text, add.trim_start_matches('\n')), &what, false);
            }
        }
        Some(_) => {}
    }

    // Agent knowledge.
    let read = |p: &str| std::fs::read_to_string(root.join(p)).unwrap_or_default();
    let (agents, claude) = (read("AGENTS.md"), read("CLAUDE.md"));
    if d.missing("AGENTS.md") {
        let text = if claude.trim().is_empty() {
            agents_md(&cfg)
        } else {
            format!(
                "# {}\n\nThe project brief is in [CLAUDE.md](CLAUDE.md). Read it first; it applies to every agent.\n\n{}",
                cfg.name,
                agents_section(&cfg)
            )
        };
        d.add("AGENTS.md", text, "Shared knowledge for all agents", false);
    } else if !agents.contains(SECTION_HEADING) && !agents.contains(roadmap::OLD_HEADING) {
        d.add(
            "AGENTS.md",
            joined(&agents, &agents_section(&cfg)),
            "Adds how agents use the roadmap and history",
            false,
        );
    } else if !roadmap::has_rule(&agents) {
        d.add(
            "AGENTS.md",
            update_section(&agents, &cfg),
            "Updates the rules for agents, for example to keep the roadmap current",
            false,
        );
    }
    if d.missing("CLAUDE.md") {
        d.add("CLAUDE.md", "@AGENTS.md\n".into(), "Makes Claude Code read AGENTS.md", false);
    } else if !claude.contains("@AGENTS.md") && !claude.is_empty() {
        d.add("CLAUDE.md", joined(&claude, "@AGENTS.md\n"), "Makes Claude Code read AGENTS.md as well", false);
    }

    if d.missing(roadmap::FILE) {
        d.add(roadmap::FILE, roadmap_md(&cfg.name), "Roadmap with items linked to commits", false);
    }

    // Hooks.
    let mut enable_hooks = false;
    if own_hooks {
        for (name, text) in HOOKS {
            let p = format!(".githooks/{name}");
            if d.missing(&p) {
                let why = match name {
                    "format-staged" => "Formats the code before each commit",
                    "post-rewrite" => "Updates references to commits after an amend or rebase",
                    "commit-msg" => "Checks commit messages for secrets, emails and personal paths",
                    _ => "Checks commits for secrets, emails and personal paths",
                };
                d.add(&p, text.into(), why, true);
            } else if read(&p) != text {
                let old = read(&p);
                let shell = old.lines().next().is_some_and(|l| l.starts_with("#!") && l.ends_with("sh"));
                match old.split_once('\n') {
                    Some((first, rest)) if name == "pre-commit" && shell && !old.contains("format-staged") => {
                        let text = format!("{first}\n{CALL_FORMAT}\n{rest}");
                        d.add(&p, text, "Formats the code first. Everything else in your hook stays", true);
                    }
                    _ => notices.push(format!("{p} already exists and is kept.")),
                }
            }
        }
        let active: Vec<String> = std::fs::read_dir(root.join(".git/hooks"))
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| !n.ends_with(".sample"))
            .collect();
        if hooks_path.is_none() {
            if active.is_empty() {
                enable_hooks = true;
            } else {
                notices.push(format!(
                    "This repository has its own hooks in .git/hooks ({}). The new hooks are not enabled, so yours keep working.",
                    active.join(", ")
                ));
            }
        }
    } else {
        notices.push(format!("Hooks are managed in {}, so none are added.", hooks_path.unwrap_or_default()));
    }
    let leaks = read(".gitleaks.toml");
    if d.missing(".gitleaks.toml") {
        d.add(".gitleaks.toml", secrets::GITLEAKS_TOML.into(), "Secret scan rules, including email addresses", false);
    } else if !leaks.contains("id = \"email-address\"") && leaks.parse::<toml_edit::DocumentMut>().is_ok() {
        let rules = secrets::GITLEAKS_TOML.split_once(secrets::RULES_MARK).map_or("", |(_, r)| r.trim_start());
        d.add(".gitleaks.toml", joined(&leaks, rules), "Adds the rule for email addresses", false);
    }

    if cfg.versioning.scheme == "date-hash" && d.missing("scripts/version.sh") {
        d.add("scripts/version.sh", VERSION_SH.into(), "Prints the version of a build", true);
    }

    let ignore = read(".gitignore");
    let missing: Vec<&str> = gitignore_lines(&found)
        .into_iter()
        .filter(|l| {
            let bare = |s: &str| s.trim().trim_start_matches(['/', '*']).trim_end_matches('/').to_string();
            !ignore.lines().any(|i| bare(i) == bare(l))
        })
        .collect();
    if !missing.is_empty() {
        let add = format!("{}\n", missing.join("\n"));
        d.add(".gitignore", joined(&ignore, &add), "Ignores build artifacts, .env and private notes", false);
    }
    Ok(Plan { config: cfg, proposals: d.proposals, enable_hooks, notices })
}

fn detect_config(root: &Path, found: &[Found], recipes: &[just::Recipe]) -> Config {
    let mut cfg = Config {
        name: root.file_name().unwrap_or_default().to_string_lossy().into_owned(),
        technologies: found.iter().map(|f| f.tech.clone()).collect(),
        recipes: just::guess(recipes),
        ..Config::default()
    };
    for f in found {
        let p = match f.tech.as_str() {
            "android" => "android",
            "tauri" | "rust" => "linux",
            "node" => "web",
            _ => continue,
        };
        if !cfg.platforms.iter().any(|x| x == p) {
            cfg.platforms.push(p.into());
        }
        let at = |s: &str| if f.dir.is_empty() { s.to_string() } else { format!("{}/{s}", f.dir) };
        cfg.artifacts.outputs.extend(tech::get(&f.tech).outputs.iter().map(|o| at(o)));
    }
    let tags = git::git(root, &["tag"]).unwrap_or_default();
    let dated =
        tags.lines().any(|t| t.len() >= 9 && t.starts_with("v2") && t[1..9].bytes().all(|b| b.is_ascii_digit()));
    cfg.versioning.scheme =
        if dated || root.join("scripts/version.sh").is_file() { "date-hash" } else { "semver" }.into();
    cfg.github.enabled = git::git(root, &["remote", "get-url", "origin"]).is_ok_and(|r| r.contains("github.com"));
    cfg.history.extra = ["screenshots", ".screenshots", "docs/screenshots"]
        .iter()
        .filter(|d| root.join(d).is_dir())
        .map(|d| d.to_string())
        .collect();
    for (file, name) in [("LICENSE", ""), ("LICENSE.txt", ""), ("LICENSE-MIT", "MIT")] {
        if let Ok(s) = std::fs::read_to_string(root.join(file)) {
            cfg.license = if !name.is_empty() || s.contains("MIT License") {
                "MIT".into()
            } else if s.contains("Apache License") {
                "Apache-2.0".into()
            } else if s.contains("GNU GENERAL PUBLIC LICENSE") {
                "GPL".into()
            } else {
                continue;
            };
        }
    }
    cfg.with_old_folder(root)
}

/// Write the accepted files. Each is recomputed and must still match what was shown.
pub fn apply(
    root: &Path,
    cfg: Option<Config>,
    accepted: &BTreeMap<String, String>,
    enable_hooks: bool,
) -> Result<Vec<String>> {
    let plan = plan(root, cfg)?;
    let mut write = vec![];
    for (path, diff) in accepted {
        match plan.proposals.iter().find(|p| p.path == *path) {
            Some(p) if p.diff == *diff => write.push(p),
            _ => bail!("{path} changed in the meantime. Nothing was written, please review again"),
        }
    }
    // Check all paths before writing the first file.
    let paths = write.iter().map(|p| cmd::inside(root, &p.path)).collect::<Result<Vec<_>>>()?;
    for (p, path) in write.iter().zip(&paths) {
        cmd::write_atomic(path, &p.content)?;
        if p.executable {
            make_executable(path)?;
        }
    }
    if enable_hooks && plan.enable_hooks && root.join(".githooks/pre-commit").is_file() {
        git::git(root, &["config", "core.hooksPath", ".githooks"])?;
    }
    Ok(write.iter().map(|p| p.path.clone()).collect())
}

fn make_executable(_p: &Path) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(_p, std::fs::Permissions::from_mode(0o755))?;
    }
    Ok(())
}

// ── New projects ─────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Deserialize)]
pub struct New {
    /// Folder that will contain the project.
    pub parent: String,
    pub config: Config,
    /// What the user wants to build, for the first agent session.
    #[serde(default)]
    pub idea: String,
    #[serde(default)]
    pub commit: bool,
}

#[derive(Debug, Serialize)]
pub struct Created {
    pub path: String,
    pub prompt: String,
    pub warning: Option<String>,
}

pub fn validate(cfg: &Config) -> Result<()> {
    for (i, t) in cfg.deploy.iter().enumerate() {
        if t.name.trim().is_empty() || t.recipe.trim().is_empty() {
            bail!("a deploy target needs a name and a recipe");
        }
        if cfg.deploy[..i].iter().any(|o| o.name == t.name) {
            bail!("there are two deploy targets called {}", t.name);
        }
        if !t.url.is_empty() && !(t.url.starts_with("https://") || t.url.starts_with("http://")) {
            bail!("the address of {} has to start with https:// or http://", t.name);
        }
    }
    let ok = |s: &str| {
        !s.is_empty() && !s.starts_with(['.', '-']) && s.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
    };
    if !ok(&cfg.name) {
        bail!("the name may only contain letters, digits, dots, dashes and underscores");
    }
    if cfg.description.contains('\n') {
        bail!("the description has to fit on one line");
    }
    let key = &cfg.signing.key;
    if has_signing(cfg) {
        if key.is_empty() {
            bail!("signing needs a {}", if cfg.signing.method == "gpg" { "key id" } else { "keystore path" });
        }
        if key.contains('@') {
            bail!("use the GPG key id or fingerprint, not the email address");
        }
        if [key, &cfg.signing.alias].iter().any(|s| s.contains(['\'', '"', '`', '$', '\\', '\n', '{', '}'])) {
            bail!("the signing key and alias must not contain quotes or shell characters");
        }
    }
    Ok(())
}

pub fn create(new: &New) -> Result<Created> {
    let mut cfg = new.config.clone();
    cfg.signing.key = cmd::collapse_home(&cfg.signing.key);
    validate(&cfg)?;
    let parent = cmd::expand_home(&new.parent).canonicalize().context("the parent folder does not exist")?;
    let root: PathBuf = parent.join(&cfg.name);
    if root.symlink_metadata().is_ok() {
        bail!("{} already exists", root.display());
    }
    let found: Vec<Found> =
        if cfg.technologies.is_empty() { vec!["generic".to_string()] } else { cfg.technologies.clone() }
            .iter()
            .map(|t| Found { tech: tech::get(t).id.into(), dir: String::new() })
            .collect();
    if cfg.artifacts.paths.is_empty() {
        for f in &found {
            let t = tech::get(&f.tech);
            cfg.artifacts.paths.extend(t.artifacts.iter().map(|s| s.to_string()));
            cfg.artifacts.outputs.extend(t.outputs.iter().map(|s| s.to_string()));
        }
        for v in [&mut cfg.artifacts.paths, &mut cfg.artifacts.outputs] {
            v.sort();
            v.dedup();
        }
    }

    std::fs::create_dir(&root)?;
    git::git(&root, &["init", "-q", "-b", "main"])?;
    let write = |path: &str, text: &str, exec: bool| -> Result<()> {
        let p = root.join(path);
        std::fs::create_dir_all(p.parent().expect("has parent"))?;
        std::fs::write(&p, text)?;
        if exec { make_executable(&p) } else { Ok(()) }
    };
    write("vibedeck.toml", &cfg.to_toml()?, false)?;
    write("justfile", &justfile(&cfg, &found), false)?;
    write("AGENTS.md", &agents_md(&cfg), false)?;
    write("CLAUDE.md", "@AGENTS.md\n", false)?;
    write(roadmap::FILE, &roadmap_md(&cfg.name), false)?;
    write(".gitleaks.toml", secrets::GITLEAKS_TOML, false)?;
    write(".gitignore", &format!("{}\n", gitignore_lines(&found).join("\n")), false)?;
    write("README.md", &format!("# {}\n\n{}\n", cfg.name, cfg.description), false)?;
    for (name, text) in HOOKS {
        write(&format!(".githooks/{name}"), text, true)?;
    }
    if cfg.versioning.scheme == "date-hash" {
        write("scripts/version.sh", VERSION_SH, true)?;
    }
    if cfg.license == "MIT" {
        write("LICENSE", &mit(&format!("{} contributors", cfg.name)), false)?;
    }
    starter(&cfg, &found, &write)?;
    git::git(&root, &["config", "core.hooksPath", ".githooks"])?;

    let mut warning = None;
    if new.commit {
        let r = git::git(&root, &["add", "-A"])
            .and_then(|_| git::git(&root, &["commit", "-q", "-m", "Set up project structure"]));
        if let Err(e) = r {
            warning = Some(format!("The project is ready, but the first commit failed: {e}"));
        }
    }
    let idea = match new.idea.trim() {
        "" => String::new(),
        i => format!("My idea:\n{i}"),
    };
    Ok(Created { path: root.to_string_lossy().into_owned(), prompt: SETUP_PROMPT.replace("{{idea}}", &idea), warning })
}

/// A minimal program, so that `just build` works from the start where that is simple.
fn starter(cfg: &Config, found: &[Found], write: &dyn Fn(&str, &str, bool) -> Result<()>) -> Result<()> {
    let package = cfg.name.to_lowercase().replace('.', "-");
    let package = if package.starts_with(|c: char| c.is_ascii_digit()) { format!("app-{package}") } else { package };
    let has = |t: &str| found.iter().any(|f| f.tech == t);
    if has("rust") && !has("tauri") {
        write(
            "Cargo.toml",
            &format!("[package]\nname = \"{package}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n"),
            false,
        )?;
        write("src/main.rs", "fn main() {\n    println!(\"Hello, world!\");\n}\n", false)?;
    }
    if has("python") {
        write(
            "pyproject.toml",
            &format!(
                "[project]\nname = \"{package}\"\nversion = \"0.1.0\"\nrequires-python = \">=3.12\"\ndependencies = []\n"
            ),
            false,
        )?;
        write(
            "main.py",
            "def main():\n    print(\"Hello, world!\")\n\n\nif __name__ == \"__main__\":\n    main()\n",
            false,
        )?;
    }
    if has("node") && !has("tauri") {
        write(
            "package.json",
            &format!(
                "{{\n  \"name\": \"{package}\",\n  \"version\": \"0.1.0\",\n  \"private\": true,\n  \"type\": \"module\",\n  \"scripts\": {{\n    \"start\": \"node index.js\"\n  }}\n}}\n"
            ),
            false,
        )?;
        write("index.js", "console.log(\"Hello, world!\");\n", false)?;
    }
    Ok(())
}

/// Standard structure check used by the app's setup page.
pub fn is_complete(root: &Path) -> bool {
    project::checks(root).iter().all(|c| c.ok)
}
