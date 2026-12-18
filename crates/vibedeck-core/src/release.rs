//! Finished build files, and the commands for GitHub. The commands run in a visible terminal.

use std::path::Path;

use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};

use crate::roadmap::{Roadmap, State};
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
    pub github: bool,
    /// The GitHub command line tool is installed.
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
        github: cfg.github.enabled,
        gh: cmd::which("gh").is_some(),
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

pub fn check_tag(tag: &str) -> Result<()> {
    let valid = !tag.is_empty()
        && !tag.starts_with(['-', '.', '/'])
        && !tag.ends_with(['.', '/'])
        && !tag.ends_with(".lock")
        && !tag.contains("..")
        && tag.chars().all(|c| c.is_ascii_alphanumeric() || "-_.+".contains(c));
    if !valid {
        bail!("not a usable tag name: {tag:?}");
    }
    Ok(())
}

/// What to publish.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Draft {
    pub tag: String,
    pub notes: String,
    pub files: Vec<String>,
    pub draft: bool,
    pub prerelease: bool,
}

/// The command for a release step, shown to the user and then run in a terminal.
pub fn command(root: &Path, action: &str, d: &Draft) -> Result<Vec<String>> {
    let cfg = Config::load_or_default(root);
    let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    match action {
        "push" => {
            if git::status(root)?.upstream {
                return Ok(s(&["git", "push"]));
            }
            return Ok(s(&["git", "push", "-u", "origin", "HEAD"]));
        }
        "tag" => {
            check_tag(&d.tag)?;
            let notes = if d.notes.trim().is_empty() { format!("Release {}", d.tag) } else { d.notes.clone() };
            return Ok(s(&["git", "tag", "-a", &d.tag, "-m", &notes]));
        }
        "push-tag" => {
            check_tag(&d.tag)?;
            return Ok(s(&["git", "push", "origin", &format!("refs/tags/{}", d.tag)]));
        }
        _ => {}
    }
    if !cfg.github.enabled {
        bail!("GitHub is turned off in the project's setup");
    }
    match action {
        "create" => {
            let dir = root.file_name().unwrap_or_default().to_string_lossy();
            let visibility = if cfg.github.visibility == "public" { "--public" } else { "--private" };
            Ok(s(&["gh", "repo", "create", &dir, visibility, "--source=.", "--remote=origin", "--push"]))
        }
        "release" => {
            check_tag(&d.tag)?;
            if !info(root)?.pushed {
                bail!("push the current commit first");
            }
            let head = git::resolve(root, "HEAD")?;
            let mut v = s(&["gh", "release", "create", &d.tag, "--title", &d.tag]);
            // An existing tag decides the commit, and has to point to the one that was built.
            match git::resolve(root, &format!("refs/tags/{}", d.tag)) {
                Ok(t) if t != head => bail!("the tag {} belongs to an older commit", d.tag),
                Ok(_) => v.push("--verify-tag".into()),
                Err(_) => v.extend(s(&["--target", &head])),
            }
            v.extend(s(&["--notes", &d.notes]));
            if d.draft {
                v.push("--draft".into());
            }
            if d.prerelease {
                v.push("--prerelease".into());
            }
            for f in &d.files {
                cmd::inside(root, f)?;
                v.push(format!("./{f}"));
            }
            Ok(v)
        }
        _ => bail!("unknown action {action}"),
    }
}

// ── Releases ─────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize)]
pub struct Release {
    pub tag: String,
    pub time: i64,
    pub commit: String,
    /// The tag exists in this repository.
    pub local: bool,
    /// Published on GitHub: `release`, `prerelease` or `draft`.
    pub github: Option<String>,
}

/// Version tags, newest first.
pub fn tags(root: &Path) -> Vec<Release> {
    git::git(
        root,
        &["for-each-ref", "refs/tags", "--sort=-creatordate", "--format=%(refname:short)%1f%(creatordate:unix)%1f%(if)%(*objectname)%(then)%(*objectname:short=7)%(else)%(objectname:short=7)%(end)"],
    )
    .unwrap_or_default()
    .lines()
    .filter_map(|l| {
        let mut f = l.split('\x1f');
        Some(Release {
            tag: f.next()?.into(),
            time: f.next()?.parse().unwrap_or(0),
            commit: f.next()?.into(),
            local: true,
            github: None,
        })
    })
    .collect()
}

/// Local tags merged with the releases on GitHub. Uses the network.
pub fn releases(root: &Path) -> Result<Vec<Release>> {
    let mut out = tags(root);
    let cfg = Config::load_or_default(root);
    if !cfg.github.enabled || git::status(root)?.remote.is_none() || cmd::which("gh").is_none() {
        return Ok(out);
    }
    let mut c = cmd::command("gh", root);
    c.args(["release", "list", "--limit", "100", "--json", "tagName,publishedAt,createdAt,isDraft,isPrerelease"]);
    let v: serde_json::Value = serde_json::from_str(&cmd::run(c)?)?;
    for r in v.as_array().into_iter().flatten() {
        let flag = |k: &str| r[k].as_bool().unwrap_or(false);
        let state = if flag("isDraft") {
            "draft"
        } else if flag("isPrerelease") {
            "prerelease"
        } else {
            "release"
        };
        let tag = r["tagName"].as_str().unwrap_or_default();
        match out.iter_mut().find(|o| o.tag == tag) {
            Some(o) => o.github = Some(state.into()),
            None => {
                let date = r["publishedAt"].as_str().filter(|s| !s.is_empty()).or(r["createdAt"].as_str());
                out.push(Release {
                    tag: tag.into(),
                    time: date.and_then(|d| d.parse::<jiff::Timestamp>().ok()).map_or(0, |t| t.as_second()),
                    commit: String::new(),
                    local: false,
                    github: Some(state.into()),
                });
            }
        }
    }
    out.sort_by_key(|r| std::cmp::Reverse(r.time));
    Ok(out)
}

#[derive(Debug, Serialize)]
pub struct Next {
    /// Last version tag before the current commit.
    pub last: Option<String>,
    pub commits: Vec<git::Commit>,
    /// Finished roadmap items whose commits are new since then.
    pub items: Vec<String>,
    pub notes: String,
    pub suggestions: Vec<String>,
}

/// What a release of the current commit would contain.
pub fn next(root: &Path) -> Result<Next> {
    let cfg = Config::load_or_default(root);
    let last = git::git(root, &["describe", "--tags", "--abbrev=0"]).ok().map(|s| s.trim().to_string());
    let mut commits = git::log(root, 100_000)?;
    if let Some(l) = &last {
        let new = git::git(root, &["rev-list", "HEAD", &format!("^refs/tags/{l}")])?;
        let new: std::collections::HashSet<&str> = new.lines().collect();
        commits.retain(|c| new.contains(c.hash.as_str()));
    }
    let map = Roadmap::load(root)?.unwrap_or_default();
    let items: Vec<String> = map
        .items()
        .filter(|i| i.state == State::Done)
        .filter(|i| i.commits.iter().any(|h| commits.iter().any(|c| c.hash.starts_with(h.as_str()))))
        .map(|i| i.title.clone())
        .collect();
    // Finished items say more than commit subjects; without any, use the subjects.
    let lines: Vec<&str> = if items.is_empty() {
        commits.iter().take(50).map(|c| c.subject.as_str()).collect()
    } else {
        items.iter().map(String::as_str).collect()
    };
    let notes = lines.iter().map(|l| format!("- {l}\n")).collect();
    let mut suggestions: Vec<String> = Some(version(root, &cfg)).filter(|v| !v.is_empty()).into_iter().collect();
    if cfg.versioning.scheme == "semver"
        && let Some(n) = last.as_deref().and_then(semver)
    {
        for v in [[n[0], n[1], n[2] + 1], [n[0], n[1] + 1, 0], [n[0] + 1, 0, 0]] {
            suggestions.push(format!("v{}.{}.{}", v[0], v[1], v[2]));
        }
    }
    let taken: Vec<String> = tags(root).into_iter().map(|t| t.tag).collect();
    suggestions.retain(|s| !taken.contains(s));
    let mut seen = std::collections::HashSet::new();
    suggestions.retain(|s| seen.insert(s.clone()));
    commits.truncate(200);
    Ok(Next { last, commits, items, notes, suggestions })
}

fn semver(tag: &str) -> Option<[u64; 3]> {
    let v: Vec<u64> = tag.trim_start_matches('v').split('.').map(|p| p.parse().ok()).collect::<Option<_>>()?;
    v.try_into().ok()
}

/// How many commits the current one is ahead of a deployed one.
pub fn behind(root: &Path, commit: &str) -> Option<usize> {
    let c = git::resolve(root, commit).ok()?;
    git::git(root, &["rev-list", "--count", &format!("{c}..HEAD")]).ok()?.trim().parse().ok()
}
