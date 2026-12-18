//! Finding projects and summarising their state.

use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::{cmd, config::Config, git, just, roadmap::Roadmap, tech};

#[derive(Debug, Clone, Serialize)]
pub struct Check {
    pub name: &'static str,
    pub ok: bool,
    pub hint: &'static str,
}

#[derive(Debug, Clone, Serialize)]
pub struct Summary {
    pub path: String,
    pub name: String,
    pub description: String,
    pub exists: bool,
    pub git: Option<git::Status>,
    pub last_commit: Option<git::Commit>,
    pub technologies: Vec<String>,
    pub done: usize,
    pub items: usize,
    /// First unfinished milestone.
    pub current: Option<String>,
    pub checks: Vec<Check>,
    pub config_error: Option<String>,
}

pub fn summary(root: &Path) -> Summary {
    let (cfg, config_error) = match Config::load(root) {
        Ok(c) => (c, None),
        Err(e) => (None, Some(format!("{e:#}"))),
    };
    let dir_name = root.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let map = Roadmap::load(root).ok().flatten().unwrap_or_default();
    let (done, items) = map.counts();
    let is_repo = git::is_repo(root);
    let checks = checks(root);
    let c = cfg.unwrap_or_default();
    Summary {
        path: root.to_string_lossy().into_owned(),
        name: if c.name.is_empty() { dir_name } else { c.name },
        description: c.description,
        exists: root.is_dir(),
        git: is_repo.then(|| git::status(root).ok()).flatten(),
        last_commit: if is_repo { git::log(root, 1).unwrap_or_default().pop() } else { None },
        technologies: if c.technologies.is_empty() {
            tech::detect(root).into_iter().map(|f| f.tech).collect()
        } else {
            c.technologies
        },
        done,
        items,
        current: map
            .milestones
            .iter()
            .find(|m| m.items.is_empty() || m.items.iter().any(|i| i.state != crate::roadmap::State::Done))
            .map(|m| m.title.clone()),
        checks,
        config_error,
    }
}

/// Does the project follow the standard structure?
pub fn checks(root: &Path) -> Vec<Check> {
    let hooks = git::config_get(root, "core.hooksPath");
    let hook_dir = hooks.map(|h| root.join(h)).unwrap_or_else(|| root.join(".git/hooks"));
    let scans = std::fs::read_to_string(hook_dir.join("pre-commit"))
        .is_ok_and(|s| s.contains("gitleaks") || s.contains("secret"));
    let agents = std::fs::read_to_string(root.join("AGENTS.md")).ok();
    let hint = match agents {
        None => "No shared knowledge file for agents",
        Some(_) => "The rules for agents are out of date",
    };
    let c = |name, ok, hint| Check { name, ok, hint };
    vec![
        c("Git repository", git::is_repo(root), "Run `git init`"),
        c("vibedeck.toml", root.join("vibedeck.toml").is_file(), "Project settings are missing"),
        c("justfile", just::file(root).is_some(), "No standard commands to build, test and clean"),
        c("AGENTS.md", agents.is_some_and(|a| crate::roadmap::has_rule(&a)), hint),
        c("ROADMAP.md", root.join("ROADMAP.md").is_file(), "No roadmap"),
        c("Secret scan hook", scans, "Commits are not checked for secrets"),
    ]
}

/// Git repositories in a folder, up to two levels deep, not looking inside repositories.
pub fn discover(dir: &Path) -> Vec<PathBuf> {
    fn walk(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
        if git::is_repo(dir) {
            out.push(dir.to_path_buf());
            return;
        }
        if depth == 0 {
            return;
        }
        let mut subs: Vec<_> = std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
            .filter(|e| !e.file_name().to_string_lossy().starts_with('.') && e.file_name() != "node_modules")
            .map(|e| e.path())
            .collect();
        subs.sort();
        for s in subs {
            walk(&s, depth - 1, out);
        }
    }
    let mut out = vec![];
    walk(dir, 2, &mut out);
    out
}

/// Open a file or folder of the project in the desktop's default app.
pub fn open(root: &Path, rel: &str) -> anyhow::Result<()> {
    let p = if rel.is_empty() { root.to_path_buf() } else { cmd::inside(root, rel)? };
    open_with_desktop(root, p.as_os_str())
}

/// Open the remote's web page in the default browser.
pub fn open_remote(root: &Path) -> anyhow::Result<()> {
    let url = git::status(root)?.web.ok_or_else(|| anyhow::anyhow!("the remote has no web page"))?;
    open_with_desktop(root, url.as_ref())
}

/// Open the address of a deploy target.
pub fn open_target(root: &Path, name: &str) -> anyhow::Result<()> {
    let cfg = Config::load_or_default(root);
    let t = cfg.deploy.iter().find(|t| t.name == name).ok_or_else(|| anyhow::anyhow!("no deploy target {name}"))?;
    if !(t.url.starts_with("https://") || t.url.starts_with("http://")) {
        anyhow::bail!("{name} has no web address");
    }
    open_with_desktop(root, t.url.as_ref())
}

/// Open the page of a release on GitHub.
pub fn open_release(root: &Path, tag: &str) -> anyhow::Result<()> {
    crate::release::check_tag(tag)?;
    let web = git::status(root)?.web.ok_or_else(|| anyhow::anyhow!("the remote has no web page"))?;
    open_with_desktop(root, format!("{web}/releases/tag/{tag}").as_ref())
}

fn open_with_desktop(root: &Path, target: &std::ffi::OsStr) -> anyhow::Result<()> {
    let opener = if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(windows) {
        "explorer"
    } else {
        "xdg-open"
    };
    let mut c = cmd::command(opener, root);
    let mut child = c.arg(target).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn()?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

const VSCODE: [&str; 3] = ["code", "code-insiders", "codium"];

pub fn has_vscode() -> bool {
    VSCODE.iter().any(|c| cmd::which(c).is_some())
}

pub fn open_vscode(root: &Path) -> anyhow::Result<()> {
    let Some(name) = VSCODE.iter().find(|c| cmd::which(c).is_some()) else {
        anyhow::bail!("VS Code is not installed (no `code` command found)");
    };
    let mut c = cmd::command(name, root);
    let mut child = c.arg(root).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn()?;
    std::thread::spawn(move || child.wait());
    Ok(())
}
