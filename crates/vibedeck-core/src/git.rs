//! Git through the system `git`, so the user's configuration and credentials apply.

use std::collections::HashMap;
use std::path::Path;
use std::process::Command;

use anyhow::{Result, bail};
use serde::Serialize;

use crate::cmd;

#[derive(Debug, Clone, Serialize)]
pub struct Commit {
    pub hash: String,
    pub short: String,
    pub time: i64,
    pub author: String,
    pub subject: String,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Status {
    pub branch: String,
    pub changed: usize,
    pub ahead: usize,
    pub behind: usize,
    pub upstream: bool,
    pub remote: Option<String>,
    /// Web page of the remote, if it has one.
    pub web: Option<String>,
}

/// A git command that ignores GIT_DIR and friends, which are set while a hook runs.
pub fn command(dir: &Path) -> Command {
    let mut c = cmd::command("git", dir);
    for v in ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE", "GIT_PREFIX"] {
        c.env_remove(v);
    }
    c.env("GIT_OPTIONAL_LOCKS", "0").env("LC_ALL", "C");
    c
}

pub fn git(dir: &Path, args: &[&str]) -> Result<String> {
    let mut c = command(dir);
    c.args(args);
    cmd::run(c)
}

pub fn is_repo(dir: &Path) -> bool {
    dir.join(".git").exists()
}

pub fn root(dir: &Path) -> Result<std::path::PathBuf> {
    Ok(git(dir, &["rev-parse", "--show-toplevel"])?.trim_end().into())
}

pub fn has_commits(dir: &Path) -> bool {
    git(dir, &["rev-parse", "--verify", "-q", "HEAD"]).is_ok()
}

pub fn status(dir: &Path) -> Result<Status> {
    let mut s = Status::default();
    for line in git(dir, &["status", "--porcelain=v2", "--branch"])?.lines() {
        if let Some(b) = line.strip_prefix("# branch.head ") {
            s.branch = b.into();
        } else if line.starts_with("# branch.upstream ") {
            s.upstream = true;
        } else if let Some(ab) = line.strip_prefix("# branch.ab ") {
            let mut n = ab.split(' ').map(|x| x[1..].parse().unwrap_or(0));
            s.ahead = n.next().unwrap_or(0);
            s.behind = n.next().unwrap_or(0);
        } else if !line.starts_with('#') {
            s.changed += 1;
        }
    }
    s.remote = git(dir, &["remote", "get-url", "origin"]).ok().map(|r| strip_credentials(r.trim()));
    s.web = s.remote.as_deref().and_then(web_url);
    Ok(s)
}

/// The page to open in a browser: `git@host:owner/repo.git` → `https://host/owner/repo`.
pub fn web_url(remote: &str) -> Option<String> {
    let rest = if let Some(r) = remote.strip_prefix("https://").or_else(|| remote.strip_prefix("http://")) {
        r.to_string()
    } else if let Some(r) = remote.strip_prefix("ssh://").or_else(|| remote.strip_prefix("git://")) {
        let r = r.rsplit_once('@').map_or(r, |(_, h)| h);
        let (host, path) = r.split_once('/')?;
        format!("{}/{path}", host.split(':').next()?)
    } else {
        let (host, path) = remote.split_once(':')?;
        // Skip local paths and Windows drives.
        if host.contains('/') || host.len() < 2 {
            return None;
        }
        format!("{}/{}", host.rsplit('@').next()?, path.trim_start_matches('/'))
    };
    // Aliases from ~/.ssh/config have no dot and lead nowhere.
    let host = rest.split('/').next()?;
    let clean = |c: char| c.is_ascii_alphanumeric() || "-._~/:@%+".contains(c);
    if !(host.contains('.') || host.starts_with("localhost")) || !rest.chars().all(clean) {
        return None;
    }
    Some(format!("https://{}", rest.trim_end_matches('/').trim_end_matches(".git")))
}

/// `https://user:token@host/x` → `https://host/x`
fn strip_credentials(url: &str) -> String {
    match url.split_once("://") {
        Some((scheme, rest)) => {
            let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
            format!("{scheme}://{}/{path}", host.rsplit('@').next().unwrap_or(host))
        }
        None => url.into(),
    }
}

pub fn log(dir: &Path, limit: usize) -> Result<Vec<Commit>> {
    if !has_commits(dir) {
        return Ok(vec![]);
    }
    let out = git(dir, &["log", &format!("-{limit}"), "--no-show-signature", "--format=%H%x1f%ct%x1f%an%x1f%s%x1e"])?;
    Ok(out
        .split('\x1e')
        .filter_map(|r| {
            let mut f = r.trim_start().split('\x1f');
            let hash = f.next()?.to_string();
            (hash.len() >= 40).then_some(())?;
            Some(Commit {
                short: hash[..7].into(),
                hash,
                time: f.next()?.parse().ok()?,
                author: f.next()?.into(),
                subject: f.next()?.into(),
            })
        })
        .collect())
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FileChange {
    pub path: String,
    /// Lines, or `None` for a binary file.
    pub added: Option<u64>,
    pub removed: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Details {
    /// The message without its first paragraph.
    pub body: String,
    /// For a merge, the changes it brought into the branch. A renamed file is listed as removed and added.
    pub files: Vec<FileChange>,
}

/// The message and the changed files of a commit.
pub fn details(dir: &Path, rev: &str) -> Result<Details> {
    let hash = resolve(dir, rev)?;
    let body = git(dir, &["show", "-s", "--no-show-signature", "--format=%b", &hash])?.trim().to_string();
    let args = ["--format=", "--numstat", "-z", "--no-renames", "--no-ext-diff", "--diff-merges=first-parent"];
    let out = git(dir, &[&["show", "--no-show-signature"], &args[..], &[&hash]].concat())?;
    let files = out
        .split('\0')
        .filter_map(|r| {
            let mut f = r.trim_start_matches('\n').splitn(3, '\t');
            let (added, removed) = (f.next()?.parse().ok(), f.next()?.parse().ok());
            Some(FileChange { path: f.next()?.into(), added, removed })
        })
        .collect();
    Ok(Details { body, files })
}

/// Full hash of a commit-ish. Refuses anything that looks like an option.
pub fn resolve(dir: &Path, rev: &str) -> Result<String> {
    if rev.is_empty() || rev.starts_with('-') {
        bail!("not a commit: {rev}");
    }
    match git(dir, &["rev-parse", "--verify", "-q", &format!("{rev}^{{commit}}")]) {
        Ok(h) => Ok(h.trim().into()),
        Err(_) => bail!("unknown commit: {rev}"),
    }
}

/// Shortest unambiguous hash, at least 7 characters.
pub fn short(dir: &Path, rev: &str) -> Result<String> {
    let full = resolve(dir, rev)?;
    Ok(git(dir, &["rev-parse", "--short=7", &full])?.trim().into())
}

/// Which of these abbreviated hashes are reachable from a branch or tag, with their commits.
pub fn lookup(dir: &Path, hashes: &[String]) -> HashMap<String, Commit> {
    let all = log(dir, 100_000).unwrap_or_default();
    hashes
        .iter()
        .filter_map(|h| all.iter().find(|c| c.hash.starts_with(h.as_str())).map(|c| (h.clone(), c.clone())))
        .collect()
}

pub fn config_get(dir: &Path, key: &str) -> Option<String> {
    git(dir, &["config", "--get", key]).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn credentials_are_removed() {
        assert_eq!(strip_credentials("https://u:tok@github.com/a/b"), "https://github.com/a/b");
        assert_eq!(strip_credentials("git@github.com:a/b.git"), "git@github.com:a/b.git");
    }
    #[test]
    fn remotes_become_web_pages() {
        for r in
            ["git@github.com:a/b.git", "https://github.com/a/b.git", "ssh://git@github.com:22/a/b", "github.com:a/b"]
        {
            assert_eq!(web_url(r).as_deref(), Some("https://github.com/a/b"), "{r}");
        }
        for r in ["/srv/git/x.git", "../x", "C:/x", "myalias:a/b", "file:///x"] {
            assert_eq!(web_url(r), None, "{r}");
        }
    }
}
