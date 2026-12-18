//! References to commits by hash, in files and messages, and how to update them after a rewrite.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::LazyLock;

use anyhow::{Result, bail};
use regex::bytes::Regex;

use crate::{cmd, git, roadmap};

static HASH: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?-u)\b[0-9a-f]{7,64}\b").unwrap());
static COMMIT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i-u)commit").unwrap());

/// Full hashes of commits with their new hash. `None`: the new hash is not known yet.
#[derive(Debug, Default)]
pub struct Map(BTreeMap<String, Option<String>>);

impl Map {
    pub fn new(commits: impl IntoIterator<Item = (String, Option<String>)>) -> Self {
        Self(commits.into_iter().collect())
    }

    pub fn set(&mut self, old: &str, new: String) {
        self.0.insert(old.into(), Some(new));
    }

    /// The new hash of a commit, by its full old hash.
    pub fn get(&self, old: &str) -> Option<&str> {
        self.0.get(old)?.as_deref()
    }

    /// Commits whose hash is different now.
    pub fn changed(&self) -> Vec<(String, String)> {
        self.0
            .iter()
            .filter_map(|(old, new)| new.as_ref().filter(|n| *n != old).map(|n| (old.clone(), n.clone())))
            .collect()
    }

    /// Update all references in a text, keeping their length. Returns the new text if it differs, and
    /// whether a reference had to stay because the new hash is not known yet.
    pub fn replace(&self, text: &[u8]) -> (Option<Vec<u8>>, bool) {
        let (mut out, mut end, mut pending) = (vec![], 0, false);
        for m in HASH.find_iter(text) {
            let short = std::str::from_utf8(m.as_bytes()).expect("hex digits");
            let mut hits = self.0.range(short.to_string()..).take_while(|(old, _)| old.starts_with(short));
            // An ambiguous reference stays as it is.
            let (Some((old, new)), None) = (hits.next(), hits.next()) else { continue };
            // Most numbers are not commits, so they need a line that says so.
            if short.bytes().all(|b| b.is_ascii_digit()) && !COMMIT.is_match(line_around(text, m.start(), m.end())) {
                continue;
            }
            match new {
                None => pending = true,
                Some(new) if new != old => {
                    out.extend_from_slice(&text[end..m.start()]);
                    out.extend_from_slice(&new.as_bytes()[..short.len().min(new.len())]);
                    end = m.end();
                }
                Some(_) => {}
            }
        }
        if end == 0 {
            return (None, pending);
        }
        out.extend_from_slice(&text[end..]);
        (Some(out), pending)
    }
}

fn line_around(text: &[u8], start: usize, end: usize) -> &[u8] {
    let from = text[..start].iter().rposition(|b| *b == b'\n').map_or(0, |i| i + 1);
    let to = text[end..].iter().position(|b| *b == b'\n').map_or(text.len(), |i| end + i);
    &text[from..to]
}

/// Git's own rule for binary files.
pub fn is_binary(data: &[u8]) -> bool {
    data[..data.len().min(8000)].contains(&0)
}

/// Update the references in all text files of the project that git does not ignore. Returns the changed files.
pub fn update_files(root: &Path, pairs: &[(String, String)]) -> Result<Vec<String>> {
    let full = |h: &str| h.len() >= 40 && h.bytes().all(|b| b.is_ascii_hexdigit());
    let pairs: Vec<_> = pairs.iter().filter(|(old, new)| old != new && full(old) && full(new)).cloned().collect();
    if pairs.is_empty() {
        return Ok(vec![]);
    }
    let patterns: String = pairs.iter().map(|(old, _)| format!("{}\n", &old[..7])).collect();
    let mut c = git::command(root);
    c.args(["grep", "--untracked", "--full-name", "-lzIF", "-f", "-"]);
    let out = cmd::capture(c, Some(patterns.as_bytes()))?;
    // Exit code 1 means no match.
    if out.code > 1 {
        bail!("git grep failed: {}", out.stderr.trim());
    }
    let map = Map::new(pairs.iter().map(|(old, new)| (old.clone(), Some(new.clone()))));
    let mut changed = vec![];
    for name in String::from_utf8_lossy(&out.stdout).split('\0').filter(|n| !n.is_empty()) {
        // Symbolic links are left alone.
        let Ok(path) = cmd::inside(root, name) else { continue };
        let Ok(text) = std::fs::read_to_string(&path) else { continue };
        // Items may list commits that were squashed into one.
        let new = if name == roadmap::FILE { roadmap::remap(&text, &pairs) } else { text.clone() };
        let new = match map.replace(new.as_bytes()).0 {
            Some(b) => String::from_utf8(b)?,
            None => new,
        };
        if new != text {
            cmd::write_atomic(&path, &new)?;
            changed.push(name.to_string());
        }
    }
    Ok(changed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replaces_only_references() {
        let full = |s: &str| format!("{s}{}", "0".repeat(40 - s.len()));
        let map = Map::new([
            (full("abc1234"), Some(full("def5678"))),
            (full("1234567"), Some(full("7654321"))),
            (full("aaaaaaa1"), Some(full("b"))),
            (full("aaaaaaa2"), Some(full("c"))),
            (full("eeeeeee"), None),
        ]);
        let get = |s: &str| map.replace(s.as_bytes()).0.map(|b| String::from_utf8(b).unwrap());
        let long = full("abc1234");
        assert_eq!(get(&format!("abc1234, {long}:x")), Some(format!("def5678, {}:x", full("def5678"))));
        assert_eq!(get("/commit/1234567"), Some("/commit/7654321".into()));
        for same in ["1234567 bytes", "xabc1234", "abc123", "abc12345", "aaaaaaa", "ABC1234"] {
            assert_eq!(get(same), None, "{same}");
        }
        assert_eq!(map.replace(b"see eeeeeee"), (None, true));
    }
}
