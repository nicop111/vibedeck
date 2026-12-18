//! Finished build files, and the commands for GitHub. The commands run in a visible terminal.

use std::path::Path;

use anyhow::{Result, bail};
use serde::Serialize;

use crate::{cmd, config::Config, git, tech};

#[derive(Debug, Clone, Serialize)]
pub struct File {
    pub path: String,
    pub size: u64,
    pub modified: i64,
}

#[derive(Debug, Serialize)]
pub struct Info {
    pub version: String,
    pub files: Vec<File>,
    pub remote: Option<String>,
    pub dirty: bool,
    /// The current commit is on the remote.
    pub pushed: bool,
    pub gh: bool,
    pub signing: String,
}

const PACKAGES: [&str; 14] =
    ["apk", "aab", "deb", "rpm", "appimage", "flatpak", "snap", "whl", "dmg", "msi", "exe", "zip", "gz", "asc"];

/// Packages and executables in the output folders, newest first.
pub fn files(root: &Path) -> Vec<File> {
    let cfg = Config::load_or_default(root);
    let mut dirs = cfg.artifacts.outputs.clone();
    if dirs.is_empty() {
        for f in tech::detect(root) {
            for o in tech::get(&f.tech).outputs {
                dirs.push(if f.dir.is_empty() { o.to_string() } else { format!("{}/{o}", f.dir) });
            }
        }
    }
    let mut out: Vec<File> = vec![];
    for d in dirs {
        if let Ok(p) = cmd::inside(root, &d) {
            collect(root, &p, 0, &mut out);
        }
    }
    out.sort_by(|a, b| b.modified.cmp(&a.modified).then_with(|| a.path.cmp(&b.path)));
    out.dedup_by(|a, b| a.path == b.path);
    out.truncate(100);
    out
}

fn collect(root: &Path, p: &Path, depth: usize, out: &mut Vec<File>) {
    let Ok(m) = p.symlink_metadata() else { return };
    let name = p.file_name().unwrap_or_default().to_string_lossy().into_owned();
    if m.is_dir() {
        let internal = ["deps", "incremental", "build", "examples", ".fingerprint"].contains(&name.as_str());
        if depth > 5 || (depth > 0 && internal) {
            return;
        }
        for e in std::fs::read_dir(p).into_iter().flatten().flatten() {
            collect(root, &e.path(), depth + 1, out);
        }
    } else if m.is_file() {
        let ext = p.extension().and_then(|e| e.to_str()).unwrap_or_default().to_lowercase();
        #[cfg(unix)]
        let program = {
            use std::os::unix::fs::PermissionsExt;
            ext.is_empty() && m.permissions().mode() & 0o111 != 0
        };
        #[cfg(not(unix))]
        let program = false;
        if program || PACKAGES.contains(&ext.as_str()) {
            out.push(File {
                path: p.strip_prefix(root).unwrap_or(p).to_string_lossy().into_owned(),
                size: m.len(),
                modified: m
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map_or(0, |d| d.as_secs() as i64),
            });
        }
    }
}

pub fn info(root: &Path) -> Result<Info> {
    let cfg = Config::load_or_default(root);
    let st = git::status(root).unwrap_or_default();
    Ok(Info {
        version: version(root, &cfg),
        files: files(root),
        dirty: st.changed > 0,
        pushed: st.remote.is_some()
            && git::git(root, &["branch", "-r", "--contains", "HEAD"]).is_ok_and(|s| !s.trim().is_empty()),
        remote: st.remote,
        gh: cfg.github.enabled && cmd::which("gh").is_some(),
        signing: cfg.signing.method,
    })
}

/// The version a release of the current commit would get, as a tag name.
pub fn version(root: &Path, cfg: &Config) -> String {
    match cfg.versioning.scheme.as_str() {
        "date-hash" => {
            let date = git::command(root)
                .env("TZ", "UTC0")
                .args(["show", "-s", "--format=%cd", "--date=format-local:%Y%m%d", "HEAD"])
                .output()
                .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
                .unwrap_or_default();
            match git::short(root, "HEAD") {
                Ok(h) if !date.is_empty() => format!("v{date}-{h}"),
                _ => String::new(),
            }
        }
        "semver" => {
            let read = |f: &str| std::fs::read_to_string(root.join(f)).unwrap_or_default();
            let toml = |f: &str, keys: &[&[&str]]| {
                let v: toml::Value = toml::from_str(&read(f)).ok()?;
                keys.iter().find_map(|k| k.iter().try_fold(&v, |v, k| v.get(k))?.as_str().map(String::from))
            };
            toml("Cargo.toml", &[&["package", "version"], &["workspace", "package", "version"]])
                .or_else(|| toml("pyproject.toml", &[&["project", "version"]]))
                .or_else(|| {
                    let v: serde_json::Value = serde_json::from_str(&read("package.json")).ok()?;
                    v["version"].as_str().map(String::from)
                })
                .map(|v| format!("v{v}"))
                .unwrap_or_default()
        }
        _ => String::new(),
    }
}

/// The command for a GitHub action, shown to the user and then run in a terminal.
pub fn github_command(root: &Path, action: &str, tag: &str, files: &[String]) -> Result<Vec<String>> {
    let cfg = Config::load_or_default(root);
    if !cfg.github.enabled {
        bail!("GitHub is turned off in the project's setup");
    }
    let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    match action {
        "create" => {
            let dir = root.file_name().unwrap_or_default().to_string_lossy();
            let visibility = if cfg.github.visibility == "public" { "--public" } else { "--private" };
            Ok(s(&["gh", "repo", "create", &dir, visibility, "--source=.", "--remote=origin", "--push"]))
        }
        "push" => {
            if git::status(root)?.upstream {
                Ok(s(&["git", "push"]))
            } else {
                Ok(s(&["git", "push", "-u", "origin", "HEAD"]))
            }
        }
        "release" => {
            let valid = !tag.starts_with(['-', '.'])
                && !tag.is_empty()
                && tag.chars().all(|c| c.is_ascii_alphanumeric() || "-_.+".contains(c));
            if !valid {
                bail!("not a usable tag name: {tag:?}");
            }
            if !info(root)?.pushed {
                bail!("push the current commit first");
            }
            let head = git::resolve(root, "HEAD")?;
            let mut v = s(&["gh", "release", "create", tag, "--target", &head, "--generate-notes"]);
            for f in files {
                cmd::inside(root, f)?;
                v.push(format!("./{f}"));
            }
            Ok(v)
        }
        _ => bail!("unknown action {action}"),
    }
}
