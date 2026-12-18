//! Disk usage by category, and deleting build artifacts safely.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use anyhow::{Result, bail};
use serde::Serialize;

use crate::{cmd, config::Config, git};

#[derive(Debug, Clone, Serialize)]
pub struct Artifact {
    pub path: String,
    pub size: u64,
    /// `build` or `dependencies`
    pub kind: String,
    /// Why this folder may not be cleaned.
    pub blocked: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Usage {
    pub total: u64,
    pub source: u64,
    pub git: u64,
    pub build: u64,
    pub dependencies: u64,
    /// Ignored files that are not known to be rebuildable. Never offered for cleaning.
    pub other: u64,
    pub artifacts: Vec<Artifact>,
    pub others: Vec<Artifact>,
}

#[cfg(unix)]
fn size_of(m: &std::fs::Metadata, seen: &mut HashSet<(u64, u64)>) -> u64 {
    use std::os::unix::fs::MetadataExt;
    // Cargo hard-links its outputs; count each file once, like `du`.
    if m.nlink() > 1 && !m.is_dir() && !seen.insert((m.dev(), m.ino())) {
        return 0;
    }
    m.blocks() * 512
}

#[cfg(not(unix))]
fn size_of(m: &std::fs::Metadata, _: &mut HashSet<(u64, u64)>) -> u64 {
    m.len()
}

fn tree_size(path: &Path, seen: &mut HashSet<(u64, u64)>) -> u64 {
    let mut sum = 0;
    let mut stack = vec![path.to_path_buf()];
    while let Some(p) = stack.pop() {
        let Ok(m) = p.symlink_metadata() else { continue };
        sum += size_of(&m, seen);
        if m.is_dir()
            && let Ok(rd) = std::fs::read_dir(&p)
        {
            stack.extend(rd.flatten().map(|e| e.path()));
        }
    }
    sum
}

/// Recognise rebuildable folders by name plus evidence next to or inside them.
fn recognise(p: &Path) -> Option<&'static str> {
    let name = p.file_name()?.to_str()?;
    let parent = p.parent()?;
    let beside = |files: &[&str]| files.iter().any(|f| parent.join(f).is_file());
    let gradle = ["build.gradle", "build.gradle.kts", "settings.gradle", "settings.gradle.kts"];
    match name {
        "target" if beside(&["Cargo.toml"]) || p.join("CACHEDIR.TAG").is_file() => Some("build"),
        "build" | ".gradle" | ".kotlin" if beside(&gradle) => Some("build"),
        "coverage" if p.join("lcov.info").is_file() => Some("build"),
        "dist" | "build" if beside(&["vite.config.ts", "vite.config.js", "pyproject.toml"]) => Some("build"),
        "build" if p.join("CMakeCache.txt").is_file() => Some("build"),
        ".svelte-kit" | ".next" | ".nuxt" | ".parcel-cache" if beside(&["package.json"]) => Some("build"),
        "__pycache__" | ".pytest_cache" | ".mypy_cache" | ".ruff_cache" | ".flatpak-builder" => Some("build"),
        "node_modules" if beside(&["package.json"]) => Some("dependencies"),
        ".venv" | "venv" if p.join("pyvenv.cfg").is_file() => Some("dependencies"),
        _ => None,
    }
}

/// Every reason not to delete a folder. Checked when listing and again right before deleting.
fn check(root: &Path, rel: &str) -> Result<PathBuf> {
    let p = cmd::inside(root, rel)?;
    if !p.is_dir() {
        bail!("{rel}: not a folder");
    }
    if rel.split('/').any(|c| c == ".git") || p.join(".git").exists() {
        bail!("{rel}: contains a git repository");
    }
    if !git::is_repo(root) {
        bail!("{rel}: the project has no git repository, so nothing proves this is rebuildable");
    }
    if !git::git(root, &["ls-files", "-z", "--", &format!(":(literal){rel}")])?.is_empty() {
        bail!("{rel}: contains files tracked by git");
    }
    if git::git(root, &["check-ignore", "-q", "--", rel]).is_err() {
        bail!("{rel}: not ignored by git");
    }
    Ok(p)
}

/// Is the folder configured or recognised as an artifact?
fn kind(cfg: &Config, root: &Path, rel: &str) -> Option<&'static str> {
    if let Some(k) = recognise(&root.join(rel)) {
        return Some(k);
    }
    let clean = |s: &str| s.trim_start_matches("./").trim_end_matches('/').to_string();
    cfg.artifacts.paths.iter().any(|a| clean(a) == rel).then_some("build")
}

fn ignored_entries(root: &Path) -> Vec<(String, bool)> {
    // Ignored entries, folders collapsed and marked by a trailing slash.
    git::git(root, &["ls-files", "-z", "--others", "--ignored", "--exclude-standard", "--directory"])
        .unwrap_or_default()
        .split('\0')
        .filter(|s| !s.is_empty())
        .map(|s| (s.trim_end_matches('/').to_string(), s.ends_with('/')))
        .collect()
}

pub fn usage(root: &Path) -> Result<Usage> {
    let cfg = Config::load_or_default(root);
    let mut u = Usage::default();
    let mut seen = HashSet::new();
    let ignored = ignored_entries(root);
    let ignored_dirs: HashSet<PathBuf> = ignored.iter().map(|(p, _)| root.join(p)).collect();

    // (path, lies below an ignored folder)
    let mut stack = vec![(root.to_path_buf(), false)];
    while let Some((p, in_ignored)) = stack.pop() {
        let Ok(m) = p.symlink_metadata() else { continue };
        let is_ignored = in_ignored || ignored_dirs.contains(&p);
        if m.is_dir() && p != root {
            if p.file_name().is_some_and(|n| n == ".git") {
                u.git += tree_size(&p, &mut seen);
                continue;
            }
            let rel = p.strip_prefix(root)?.to_string_lossy().into_owned();
            if let Some(k) = kind(&cfg, root, &rel) {
                let blocked = check(root, &rel).err().map(|e| e.to_string());
                // A tracked folder that only looks like an artifact is source.
                if blocked.is_none() || is_ignored {
                    let size = tree_size(&p, &mut seen);
                    if k == "build" {
                        u.build += size;
                    } else {
                        u.dependencies += size;
                    }
                    u.artifacts.push(Artifact { path: rel, size, kind: k.into(), blocked });
                    continue;
                }
            }
        }
        let size = size_of(&m, &mut seen);
        if is_ignored {
            u.other += size;
            // Attribute it to the topmost ignored entry.
            let top = p.ancestors().filter(|a| ignored_dirs.contains(*a)).last().unwrap_or(&p);
            let rel = top.strip_prefix(root)?.to_string_lossy().into_owned();
            match u.others.iter_mut().find(|o| o.path == rel) {
                Some(o) => o.size += size,
                None => u.others.push(Artifact { path: rel, size, kind: "other".into(), blocked: None }),
            }
        } else {
            u.source += size;
        }
        if m.is_dir()
            && let Ok(rd) = std::fs::read_dir(&p)
        {
            stack.extend(rd.flatten().map(|e| (e.path(), is_ignored)));
        }
    }
    u.total = u.source + u.git + u.build + u.dependencies + u.other;
    u.artifacts.sort_by_key(|a| std::cmp::Reverse(a.size));
    u.others.sort_by_key(|a| std::cmp::Reverse(a.size));
    Ok(u)
}

#[derive(Debug, Serialize)]
pub struct Cleaned {
    pub path: String,
    pub freed: u64,
    pub error: Option<String>,
}

/// Delete artifact folders. Anything that is not provably an artifact is refused.
pub fn clean(root: &Path, paths: &[String]) -> Vec<Cleaned> {
    let cfg = Config::load_or_default(root);
    paths
        .iter()
        .map(|rel| {
            let result = (|| {
                if kind(&cfg, root, rel).is_none() {
                    bail!("{rel}: not a known artifact folder");
                }
                let p = check(root, rel)?;
                let size = tree_size(&p, &mut HashSet::new());
                // remove_dir_all deletes symlinks themselves and never follows them.
                std::fs::remove_dir_all(&p)?;
                Ok(size)
            })();
            match result {
                Ok(freed) => Cleaned { path: rel.clone(), freed, error: None },
                Err(e) => Cleaned { path: rel.clone(), freed: 0, error: Some(e.to_string()) },
            }
        })
        .collect()
}
