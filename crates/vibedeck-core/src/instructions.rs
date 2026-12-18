//! Rules for agents that belong to one repository: the list under `## Instructions` in AGENTS.md.
//!
//! Every change reads the file again and touches only the lines of one rule, because agents may
//! edit the same file at any time.

use std::path::Path;

use anyhow::{Result, bail};
use serde::Serialize;

use crate::{cmd, migrate};

/// The file that holds the instructions.
pub const FILE: &str = "AGENTS.md";
const HEADING: &str = "## Instructions";
const INTRO: &str = "Rules from the project's owner. Follow them, and do not change them without being asked.";

/// The content of AGENTS.md and the rules in it.
#[derive(Debug, Serialize)]
pub struct Instructions {
    pub exists: bool,
    pub text: String,
    pub rules: Vec<String>,
    /// CLAUDE.md is missing or does not include AGENTS.md, so Claude Code would not see the rules.
    pub claude_unlinked: bool,
    /// Other files with rules, which only some agents read.
    pub others: Vec<String>,
}

/// Line range of a rule and its text.
struct Rule {
    start: usize,
    end: usize,
    text: String,
}

struct Section {
    /// First line after the heading.
    start: usize,
    end: usize,
    rules: Vec<Rule>,
}

fn section(lines: &[&str]) -> Option<Section> {
    let mut fenced = false;
    let mut start = None;
    let mut end = lines.len();
    for (i, l) in lines.iter().enumerate() {
        if l.trim_start().starts_with("```") {
            fenced = !fenced;
        }
        if fenced {
            continue;
        }
        if start.is_none() {
            if l.trim_end().eq_ignore_ascii_case(HEADING) {
                start = Some(i + 1);
            }
        } else if l.starts_with("# ") || l.starts_with("## ") {
            end = i;
            break;
        }
    }
    let start = start?;
    let mut rules: Vec<Rule> = vec![];
    let mut open = false;
    for (i, l) in lines.iter().enumerate().take(end).skip(start) {
        if let Some(t) = l.strip_prefix("- ").or_else(|| l.strip_prefix("* ")) {
            rules.push(Rule { start: i, end: i + 1, text: t.trim_end().into() });
            open = true;
        } else if open && l.starts_with(' ') && !l.trim().is_empty() {
            let r = rules.last_mut().expect("a rule is open");
            r.end = i + 1;
            r.text.push('\n');
            r.text.push_str(l.strip_prefix("  ").unwrap_or(l).trim_end());
        } else {
            // Blank lines and other text end a rule and are never touched.
            open = false;
        }
    }
    Some(Section { start, end, rules })
}

fn read(root: &Path) -> Result<Option<String>> {
    match std::fs::read_to_string(cmd::inside(root, FILE)?) {
        Ok(s) => Ok(Some(s)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

/// Read the instructions of a project.
pub fn load(root: &Path) -> Result<Instructions> {
    let text = read(root)?;
    let exists = text.is_some();
    let text = text.unwrap_or_default();
    let lines: Vec<&str> = text.lines().collect();
    Ok(Instructions {
        exists,
        rules: section(&lines).map(|s| s.rules.into_iter().map(|r| r.text).collect()).unwrap_or_default(),
        claude_unlinked: !std::fs::read_to_string(root.join("CLAUDE.md")).is_ok_and(|s| s.contains("@AGENTS.md")),
        others: migrate::find(root).into_iter().filter(|s| s.kind == "knowledge").map(|s| s.path).collect(),
        text,
    })
}

/// A rule as list item. Blank lines would end the item, so they are dropped.
fn item(text: &str) -> Result<Vec<String>> {
    let lines: Vec<&str> = text.lines().map(str::trim_end).filter(|l| !l.trim().is_empty()).collect();
    if lines.is_empty() {
        bail!("the instruction is empty");
    }
    Ok(lines
        .iter()
        .enumerate()
        .map(|(i, l)| if i == 0 { format!("- {}", l.trim_start()) } else { format!("  {l}") })
        .collect())
}

/// Add (`old` is `None`), change, or remove (`new` is `None`) one rule.
pub fn edit(root: &Path, old: Option<&str>, new: Option<&str>) -> Result<()> {
    let path = cmd::inside(root, FILE)?;
    let text = read(root)?.unwrap_or_else(|| format!("# {}\n", root.file_name().unwrap_or_default().to_string_lossy()));
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let lines: Vec<&str> = text.lines().collect();
    let found = section(&lines);
    let mut out: Vec<String> = lines.iter().map(|l| l.to_string()).collect();
    let insert = new.map(item).transpose()?.unwrap_or_default();
    if let Some(n) = new
        && old != Some(n)
        && found.as_ref().is_some_and(|s| s.rules.iter().any(|r| r.text == n.trim()))
    {
        bail!("this instruction exists already");
    }
    match (old, found) {
        (Some(old), found) => {
            let Some(r) = found.and_then(|s| s.rules.into_iter().find(|r| r.text == old)) else {
                bail!("{FILE} changed in the meantime, please try again");
            };
            out.splice(r.start..r.end, insert);
        }
        (None, Some(s)) => {
            // After the last rule, otherwise after the text of the section.
            let (at, gap) = match s.rules.last() {
                Some(r) => (r.end, false),
                None => {
                    let last = (s.start..s.end).rev().find(|i| !lines[*i].trim().is_empty());
                    (last.map_or(s.start, |i| i + 1), true)
                }
            };
            let mut add = insert;
            if gap {
                add.insert(0, String::new());
            }
            if lines.get(at).is_some_and(|l| l.starts_with('#')) {
                add.push(String::new());
            }
            out.splice(at..at, add);
        }
        (None, None) => {
            let mut add = vec![HEADING.to_string(), String::new(), INTRO.into(), String::new()];
            add.extend(insert);
            // Before the general part about vibedeck, so that the project's own rules come first.
            match lines.iter().position(|l| l.trim_end() == "## Working with vibedeck") {
                Some(at) => {
                    add.push(String::new());
                    out.splice(at..at, add);
                }
                None => {
                    if out.last().is_some_and(|l| !l.trim().is_empty()) {
                        out.push(String::new());
                    }
                    out.extend(add);
                }
            }
        }
    }
    cmd::write_atomic(&path, &(out.join(eol) + eol))
}

/// Save the whole file, unless it is no longer what the editor started from.
pub fn save(root: &Path, base: &str, text: &str) -> Result<()> {
    let path = cmd::inside(root, FILE)?;
    if read(root)?.unwrap_or_default() != base {
        bail!("{FILE} changed in the meantime. Copy your text, then reload");
    }
    cmd::write_atomic(&path, text)
}
