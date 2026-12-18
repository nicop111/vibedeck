//! Private notes per project: Markdown files in `.notes/`, which git ignores.

use std::io::Write;
use std::path::{Path, PathBuf};

use anyhow::{Result, bail};
use serde::Serialize;

use crate::{cmd, git};

pub const DIR: &str = ".notes";

#[derive(Debug, Clone, Serialize)]
pub struct Note {
    /// File name without `.md`.
    pub name: String,
    pub modified: i64,
    /// First line of text, as a preview.
    pub preview: String,
}

fn path(root: &Path, name: &str) -> Result<PathBuf> {
    let bad = name.trim().is_empty()
        || name.starts_with('.')
        || name.len() > 120
        || name.chars().any(|c| c.is_control() || "/\\:*?\"<>|".contains(c));
    if bad {
        bail!("not a usable note name: {name:?}");
    }
    cmd::inside(root, &format!("{DIR}/{name}.md"))
}

/// Make sure git ignores the folder, before anything is written into it.
fn hide(root: &Path) -> Result<()> {
    if !git::is_repo(root) {
        return Ok(());
    }
    if !git::git(root, &["ls-files", "--", DIR])?.is_empty() {
        bail!("{DIR}/ is tracked by git, so it is not private. Run `git rm -r --cached {DIR}` first");
    }
    if git::git(root, &["check-ignore", "-q", &format!("{DIR}/x.md")]).is_err() {
        // Not in .gitignore: use the repository's private ignore list, which changes no tracked file.
        let exclude = root.join(git::git(root, &["rev-parse", "--git-path", "info/exclude"])?.trim());
        std::fs::create_dir_all(exclude.parent().expect("has parent"))?;
        let mut f = std::fs::OpenOptions::new().create(true).append(true).open(exclude)?;
        writeln!(f, "\n{DIR}/")?;
    }
    Ok(())
}

/// All notes, last changed first.
pub fn list(root: &Path) -> Result<Vec<Note>> {
    let mut out = vec![];
    for e in std::fs::read_dir(cmd::inside(root, DIR)?).into_iter().flatten().flatten() {
        let p = e.path();
        if p.extension().is_none_or(|x| x != "md") || !e.file_type()?.is_file() {
            continue;
        }
        let text = std::fs::read_to_string(&p).unwrap_or_default();
        let preview = text.lines().map(|l| l.trim_start_matches(['#', ' '])).find(|l| !l.is_empty());
        out.push(Note {
            name: p.file_stem().unwrap_or_default().to_string_lossy().into_owned(),
            modified: e
                .metadata()?
                .modified()
                .ok()
                .and_then(|t| jiff::Timestamp::try_from(t).ok())
                .map_or(0, |t| t.as_second()),
            preview: preview.unwrap_or_default().chars().take(120).collect(),
        });
    }
    out.sort_by(|a, b| b.modified.cmp(&a.modified).then_with(|| a.name.cmp(&b.name)));
    Ok(out)
}

pub fn read(root: &Path, name: &str) -> Result<String> {
    Ok(std::fs::read_to_string(path(root, name)?)?)
}

pub fn save(root: &Path, name: &str, text: &str) -> Result<()> {
    let p = path(root, name)?;
    hide(root)?;
    cmd::write_atomic(&p, text)
}

pub fn create(root: &Path, name: &str) -> Result<()> {
    if path(root, name)?.exists() {
        bail!("there already is a note called {name}");
    }
    save(root, name, "")
}

pub fn rename(root: &Path, from: &str, to: &str) -> Result<()> {
    let (a, b) = (path(root, from)?, path(root, to)?);
    if b.exists() {
        bail!("there already is a note called {to}");
    }
    Ok(std::fs::rename(a, b)?)
}

pub fn delete(root: &Path, name: &str) -> Result<()> {
    Ok(std::fs::remove_file(path(root, name)?)?)
}

// ── Attachments: images, drawings and documents handed to agents ─────────────

const ATTACHMENTS: &str = ".notes/attachments";
const MAX_ATTACHMENT: u64 = 50 << 20;

#[derive(Debug, Clone, Serialize)]
pub struct Attachment {
    /// Relative to the project, usable in a prompt.
    pub path: String,
    pub size: u64,
    pub modified: i64,
}

/// A free path for a new attachment, without spaces or shell characters.
fn attachment_path(root: &Path, name: &str) -> Result<(String, PathBuf)> {
    hide(root)?;
    let clean: String =
        name.chars().map(|c| if c.is_ascii_alphanumeric() || "._-".contains(c) { c } else { '-' }).collect();
    let clean = clean.trim_start_matches(['.', '-']);
    let clean = if clean.is_empty() { "file" } else { &clean[clean.len().saturating_sub(80)..] };
    let stamp = jiff::ZonedDateTime::now().strftime("%Y%m%d-%H%M%S").to_string();
    let rel = (1..)
        .map(|n| {
            if n == 1 { format!("{ATTACHMENTS}/{stamp}-{clean}") } else { format!("{ATTACHMENTS}/{stamp}-{n}-{clean}") }
        })
        .find(|r| !root.join(r).exists())
        .expect("free name");
    let path = cmd::inside(root, &rel)?;
    std::fs::create_dir_all(path.parent().expect("has parent"))?;
    Ok((rel, path))
}

/// Copy a file from anywhere into the project's attachments.
pub fn attach_file(root: &Path, file: &Path) -> Result<String> {
    let m = file.metadata()?;
    if !m.is_file() {
        bail!("not a file: {}", file.display());
    }
    if m.len() > MAX_ATTACHMENT {
        bail!("larger than 50 MB: {}", file.display());
    }
    let (rel, path) = attachment_path(root, &file.file_name().unwrap_or_default().to_string_lossy())?;
    std::fs::copy(file, path)?;
    Ok(rel)
}

/// Save pasted or drawn data as an attachment.
pub fn attach_data(root: &Path, name: &str, data: &[u8]) -> Result<String> {
    if data.len() as u64 > MAX_ATTACHMENT {
        bail!("larger than 50 MB: {name}");
    }
    let (rel, path) = attachment_path(root, name)?;
    std::fs::write(path, data)?;
    Ok(rel)
}

/// All attachments, newest first.
pub fn attachments(root: &Path) -> Result<Vec<Attachment>> {
    let mut out = vec![];
    for e in std::fs::read_dir(cmd::inside(root, ATTACHMENTS)?).into_iter().flatten().flatten() {
        let m = e.metadata()?;
        if m.is_file() {
            out.push(Attachment {
                path: format!("{ATTACHMENTS}/{}", e.file_name().to_string_lossy()),
                size: m.len(),
                modified: m
                    .modified()
                    .ok()
                    .and_then(|t| jiff::Timestamp::try_from(t).ok())
                    .map_or(0, |t| t.as_second()),
            });
        }
    }
    out.sort_by(|a, b| b.path.cmp(&a.path));
    Ok(out)
}

pub fn delete_attachment(root: &Path, rel: &str) -> Result<()> {
    if Path::new(rel).parent() != Some(Path::new(ATTACHMENTS)) {
        bail!("not an attachment: {rel}");
    }
    Ok(std::fs::remove_file(cmd::inside(root, rel)?)?)
}
