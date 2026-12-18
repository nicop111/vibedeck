//! Scanning the whole git history for secrets, email addresses and home directory paths.
//!
//! File contents go through gitleaks. Commit messages, author fields and tags are not covered by
//! it, so they are checked here. Full secrets stay in memory; only masked forms are returned.

use std::collections::{BTreeMap, HashMap};
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::Stdio;
use std::sync::LazyLock;

use anyhow::{Context, Result, bail};
use regex::Regex;
use serde::Serialize;
use serde_json::Value;

use crate::{cmd, config::Config, git};

pub const GITLEAKS_TOML: &str = include_str!("../../../templates/gitleaks.toml");
/// Part of the template below this line can be appended to an existing configuration.
pub const RULES_MARK: &str = "# --- vibedeck rules ---";

static EMAIL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[A-Za-z0-9._%+-]+@[A-Za-z0-9-]+(?:\.[A-Za-z0-9-]+)*\.[A-Za-z]{2,}").unwrap());
static HARMLESS_EMAIL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)no-?reply|^git@|@\dx\.|[@.](example|test|invalid|localhost)(\.(com|org|net))?$|\.(png|jpe?g|svg|webp|service|socket|timer)$")
        .unwrap()
});
static HOME_PATH: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?:/home/|/Users/)([A-Za-z0-9._-]+)/").unwrap());
const HARMLESS_USERS: [&str; 11] =
    ["user", "username", "you", "me", "runner", "ubuntu", "node", "vscode", "example", "shared", "linuxbrew"];

#[derive(Debug, Clone, Serialize)]
pub struct Finding {
    /// `secret`, `email` or `path`
    pub kind: String,
    pub rule: String,
    /// `file`, `message`, `author` or `tag`
    pub place: String,
    /// Masked value.
    pub value: String,
    pub file: String,
    pub line: u64,
    pub commit: String,
    pub date: String,
    /// How often this value appears in the same file or place.
    pub count: usize,
    pub fingerprint: String,
}

#[derive(Debug, Serialize)]
pub struct Report {
    pub findings: Vec<Finding>,
    pub commits: usize,
    pub seconds: f64,
}

pub fn personal_email(s: &str) -> bool {
    !HARMLESS_EMAIL.is_match(s)
}

pub fn personal_path(line: &str) -> Option<&str> {
    HOME_PATH
        .captures_iter(line)
        .find(|c| !HARMLESS_USERS.contains(&c[1].to_lowercase().as_str()))
        .map(|c| c.get(0).expect("match").as_str())
}

pub fn mask(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    if let Some((name, domain)) = s.split_once('@')
        && EMAIL.is_match(s)
    {
        return format!("{}…@{domain}", name.chars().take(2).collect::<String>());
    }
    if chars.len() <= 8 {
        return "•".repeat(chars.len().max(4));
    }
    let keep = (chars.len() / 6).clamp(2, 5);
    format!("{}…{}", chars[..keep].iter().collect::<String>(), chars[chars.len() - 2..].iter().collect::<String>())
}

/// FNV-1a, stable across versions and platforms.
fn fingerprint(parts: &[&str]) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in parts.iter().flat_map(|p| p.bytes().chain([0])) {
        h = (h ^ b as u64).wrapping_mul(0x0100_0000_01b3);
    }
    format!("vd-{h:016x}")
}

/// Run gitleaks and return its raw findings. The report goes through a pipe, never to disk.
fn gitleaks(root: &Path, args: &[&str], input: Option<&[u8]>) -> Result<Vec<Value>> {
    if cmd::which("gitleaks").is_none() {
        bail!("gitleaks is not installed (https://github.com/gitleaks/gitleaks)");
    }
    // Always scan with our rules, on top of the project's own configuration if there is one.
    let dir = std::env::temp_dir().join(format!("vibedeck-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir(&dir)?;
    let conf = dir.join("gitleaks.toml");
    let own = root.join(".gitleaks.toml");
    let own_text = std::fs::read_to_string(&own).unwrap_or_default();
    let text = if own_text.is_empty() {
        GITLEAKS_TOML.to_string()
    } else if own_text.contains("id = \"email-address\"") {
        own_text
    } else {
        let rules = GITLEAKS_TOML.split_once(RULES_MARK).map_or("", |(_, r)| r);
        format!("[extend]\npath = {}\n{rules}", serde_json::to_string(&own.to_string_lossy())?)
    };
    let result = (|| {
        std::fs::write(&conf, text)?;
        let mut c = cmd::command("gitleaks", root);
        for v in ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE", "GITLEAKS_CONFIG", "GITLEAKS_CONFIG_TOML"] {
            c.env_remove(v);
        }
        c.args(args).arg("-c").arg(&conf);
        c.args(["--no-banner", "--exit-code", "0", "--report-format", "json", "--report-path", "-"]);
        let out = cmd::capture(c, input)?;
        if out.code != 0 {
            bail!("gitleaks failed: {}", out.stderr.trim());
        }
        let v: Value = serde_json::from_slice(&out.stdout).context("unexpected gitleaks output")?;
        Ok(match v {
            Value::Array(a) => a,
            _ => vec![],
        })
    })();
    let _ = std::fs::remove_dir_all(&dir);
    result
}

struct Collector {
    allow: Vec<String>,
    found: BTreeMap<(String, String, String, String), Finding>,
}

impl Collector {
    fn add(&mut self, value: &str, mut f: Finding) {
        if self.allow.contains(&f.fingerprint) {
            return;
        }
        f.value = mask(value);
        f.count = 1;
        let key = (f.kind.clone(), f.place.clone(), f.file.clone(), value.to_string());
        self.found.entry(key).and_modify(|e| e.count += 1).or_insert(f);
    }
}

fn finding(kind: &str, rule: &str, place: &str, commit: &str, date: &str, fp: String) -> Finding {
    Finding {
        kind: kind.into(),
        rule: rule.into(),
        place: place.into(),
        value: String::new(),
        file: String::new(),
        line: 0,
        commit: commit.get(..commit.len().min(7)).unwrap_or_default().into(),
        date: date.into(),
        count: 0,
        fingerprint: fp,
    }
}

/// Scan every commit on every branch and tag.
pub fn scan_history(root: &Path) -> Result<Report> {
    let start = std::time::Instant::now();
    if !git::is_repo(root) {
        bail!("not a git repository");
    }
    let mut c = Collector { allow: Config::load_or_default(root).secrets.allow, found: BTreeMap::new() };
    let commits: usize = git::git(root, &["rev-list", "--all", "--count"])?.trim().parse().unwrap_or(0);
    if commits > 0 {
        for v in gitleaks(root, &["git", "--log-opts=--all"], None)? {
            add_leak(&mut c, &v);
        }
        scan_paths(root, &mut c)?;
        scan_metadata(root, &mut c)?;
    }
    let mut findings: Vec<_> = c.found.into_values().collect();
    let rank = |f: &Finding| ["secret", "email", "path"].iter().position(|k| *k == f.kind);
    findings.sort_by(|a, b| rank(a).cmp(&rank(b)).then_with(|| b.date.cmp(&a.date)));
    Ok(Report { findings, commits, seconds: start.elapsed().as_secs_f64() })
}

fn add_leak(c: &mut Collector, v: &Value) {
    let s = |k: &str| v[k].as_str().unwrap_or_default();
    let email = s("RuleID") == "email-address";
    let date = s("Date").get(..10).unwrap_or_default();
    let mut f = finding(
        if email { "email" } else { "secret" },
        if email { "Email address" } else { s("RuleID") },
        "file",
        s("Commit"),
        date,
        s("Fingerprint").into(),
    );
    f.file = s("File").into();
    f.line = v["StartLine"].as_u64().unwrap_or(0);
    c.add(s("Secret"), f);
}

/// Home directory paths in added lines. gitleaks ignores these by default.
fn scan_paths(root: &Path, c: &mut Collector) -> Result<()> {
    let mut p = git::command(root);
    p.args(["log", "--all", "-p", "-U0", "--no-color", "--no-ext-diff", "--no-textconv", "--format=%x01%H %cs"]);
    p.args(["-G(/home/|/Users/)[A-Za-z0-9._-]+/"]);
    let mut child = p.stdout(Stdio::piped()).stderr(Stdio::null()).spawn()?;
    let mut r = BufReader::new(child.stdout.take().expect("piped"));
    let (mut commit, mut date, mut file, mut line) = (String::new(), String::new(), String::new(), 0u64);
    let mut in_hunk = false;
    let mut buf = vec![];
    while {
        buf.clear();
        r.read_until(b'\n', &mut buf)? > 0
    } {
        let l = String::from_utf8_lossy(&buf);
        let l = l.trim_end_matches(['\n', '\r']);
        if let Some(h) = l.strip_prefix('\x01') {
            let (a, b) = h.split_once(' ').unwrap_or((h, ""));
            (commit, date, in_hunk) = (a.into(), b.into(), false);
        } else if l.starts_with("diff --git ") {
            in_hunk = false;
        } else if l.starts_with("@@ ") {
            in_hunk = true;
            line = l.split(' ').find_map(|p| p.strip_prefix('+')?.split(',').next()?.parse().ok()).unwrap_or(1);
        } else if !in_hunk {
            if let Some(f) = l.strip_prefix("+++ ") {
                file = f.strip_prefix("b/").unwrap_or(f).into();
            }
        } else if let Some(added) = l.strip_prefix('+') {
            if let Some(path) = personal_path(added) {
                let fp = fingerprint(&["path", &file, path]);
                let mut f = finding("path", "Home directory path", "file", &commit, &date, fp);
                f.file = file.clone();
                f.line = line;
                c.add(path, f);
            }
            line += 1;
        }
    }
    child.wait()?;
    Ok(())
}

/// Author and committer emails, commit messages and annotated tags.
fn scan_metadata(root: &Path, c: &mut Collector) -> Result<()> {
    let log = git::git(root, &["log", "--all", "--no-show-signature", "--format=%H%x1f%cs%x1f%ae%x1f%ce%x1f%B%x1e"])?;
    let tags = git::git(
        root,
        &[
            "for-each-ref",
            "refs/tags",
            "--format=%(refname:short)%1f%(taggerdate:short)%1f%(taggeremail:trim)%1f%1f%(if)%(taggeremail)%(then)%(contents)%(end)%1e",
        ],
    )?;
    let mut text = String::new();
    // Line number in `text` where each message starts.
    let mut starts: Vec<(u64, &str, &str, &str)> = vec![];
    let mut lines = 1u64;
    for (place, data) in [("message", &log), ("tag", &tags)] {
        for rec in data.split('\x1e') {
            let f: Vec<&str> = rec.trim_start_matches('\n').splitn(5, '\x1f').collect();
            let [id, date, author, committer, body] = f[..] else { continue };
            let mut mails = vec![author, committer];
            mails.dedup();
            for m in mails.into_iter().filter(|m| !m.is_empty() && personal_email(m)) {
                let place = if place == "tag" { "tag" } else { "author" };
                let rule = if place == "tag" { "Tagger email" } else { "Author or committer email" };
                c.add(m, finding("email", rule, place, id, date, fingerprint(&[place, m])));
            }
            for l in body.lines() {
                if let Some(p) = personal_path(l) {
                    c.add(p, finding("path", "Home directory path", place, id, date, fingerprint(&[place, p])));
                }
            }
            starts.push((lines, place, id, date));
            text.push_str(body);
            text.push('\n');
            lines += body.matches('\n').count() as u64 + 1;
        }
    }
    for v in gitleaks(root, &["stdin"], Some(text.as_bytes()))? {
        let n = v["StartLine"].as_u64().unwrap_or(1);
        let i = starts.partition_point(|s| s.0 <= n).max(1) - 1;
        let Some((_, place, id, date)) = starts.get(i) else { continue };
        let secret = v["Secret"].as_str().unwrap_or_default();
        let rule = v["RuleID"].as_str().unwrap_or_default();
        let (kind, rule) = if rule == "email-address" { ("email", "Email address") } else { ("secret", rule) };
        c.add(secret, finding(kind, rule, place, id, date, fingerprint(&[place, secret])));
    }
    Ok(())
}

/// Mark a finding as a checked false positive.
pub fn allow(root: &Path, fp: &str) -> Result<()> {
    if fp.is_empty() || fp.contains(['\n', '\r']) {
        bail!("invalid fingerprint");
    }
    if fp.starts_with("vd-") {
        let mut cfg = Config::load(root)?.context("the project has no vibedeck.toml yet, set it up first")?;
        if !cfg.secrets.allow.iter().any(|a| a == fp) {
            cfg.secrets.allow.push(fp.into());
            cfg.save(root)?;
        }
        return Ok(());
    }
    // gitleaks reads this file itself, so its own command line and the hook honour it too.
    let p = cmd::inside(root, ".gitleaksignore")?;
    let mut s = std::fs::read_to_string(&p).unwrap_or_default();
    if s.lines().any(|l| l == fp) {
        return Ok(());
    }
    if !s.is_empty() && !s.ends_with('\n') {
        s.push('\n');
    }
    cmd::write_atomic(&p, &format!("{s}{fp}\n"))
}

pub fn count_by_kind(r: &Report) -> HashMap<&str, usize> {
    r.findings.iter().fold(HashMap::new(), |mut m, f| {
        *m.entry(f.kind.as_str()).or_default() += 1;
        m
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn personal_data() {
        assert!(personal_email("jane@corp-mail.com"));
        for ok in
            ["noreply@anthropic.com", "1+x@users.noreply.github.com", "a@example.com", "git@github.com", "icon@2x.png"]
        {
            assert!(!personal_email(ok), "{ok}");
        }
        assert_eq!(personal_path("see /home/user/x or /home/bob/y"), Some("/home/bob/"));
        assert_eq!(personal_path("/Users/runner/work"), None);
        assert_eq!(mask("jane@corp.io"), "ja…@corp.io");
        assert!(!mask("ghp_abcdefghijklmnopqrstuvwxyz").contains("bcdefg"));
    }
}
