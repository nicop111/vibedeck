//! Progress entries (`docs/progress/<date>-<slug>/entry.md` plus images) and other screenshots.

use std::path::Path;

use anyhow::{Context, Result, bail};
use base64::Engine;
use serde::Serialize;

use crate::{cmd, config::Config, git};

const IMAGES: [&str; 7] = ["png", "jpg", "jpeg", "webp", "gif", "svg", "avif"];

#[derive(Debug, Clone, Serialize)]
pub struct Entry {
    pub date: String,
    pub title: String,
    pub text: String,
    pub item: Option<String>,
    pub commit: Option<String>,
    /// Image paths relative to the project.
    pub images: Vec<String>,
    pub dir: String,
}

fn is_image(p: &Path) -> bool {
    p.extension().and_then(|e| e.to_str()).is_some_and(|e| IMAGES.contains(&e.to_lowercase().as_str()))
}

fn rel(root: &Path, p: &Path) -> String {
    p.strip_prefix(root).unwrap_or(p).to_string_lossy().into_owned()
}

fn modified_date(p: &Path) -> String {
    p.metadata()
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| jiff::Timestamp::try_from(t).ok())
        .map(|t| t.to_zoned_datetime(jiff::tz::TimeZone::system()).date().to_string())
        .unwrap_or_default()
}

fn leading_date(name: &str) -> Option<String> {
    let d = name.get(..10)?;
    d.parse::<jiff::civil::Date>().ok().map(|_| d.to_string())
}

fn images_in(root: &Path, dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()) && is_image(&e.path()))
        .map(|e| rel(root, &e.path()))
        .collect();
    v.sort();
    v
}

/// All entries, newest first.
pub fn list(root: &Path) -> Vec<Entry> {
    let cfg = Config::load_or_default(root);
    let mut out = vec![];
    if let Ok(dir) = cmd::inside(root, &cfg.progress.path) {
        for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            if !e.file_type().is_ok_and(|t| t.is_dir()) {
                continue;
            }
            let name = e.file_name().to_string_lossy().into_owned();
            let md = std::fs::read_to_string(e.path().join("entry.md")).unwrap_or_default();
            out.push(parse(root, &e.path(), &name, &md));
        }
    }
    for extra in &cfg.progress.extra {
        if let Ok(dir) = cmd::inside(root, extra) {
            collect_images(root, &dir, 0, &mut out);
        }
    }
    out.sort_by(|a, b| b.date.cmp(&a.date).then_with(|| b.dir.cmp(&a.dir)));
    out
}

fn parse(root: &Path, dir: &Path, name: &str, md: &str) -> Entry {
    let date = leading_date(name).unwrap_or_else(|| modified_date(dir));
    let slug = if leading_date(name).is_some() { name[10..].trim_start_matches('-') } else { name };
    let mut e = Entry {
        date,
        title: slug.replace('-', " "),
        text: String::new(),
        item: None,
        commit: None,
        images: images_in(root, dir),
        dir: rel(root, dir),
    };
    let mut body = vec![];
    for line in md.lines() {
        if let Some(t) = line.strip_prefix("# ") {
            e.title = t.trim().into();
        } else if let Some(v) = line.strip_prefix("Roadmap: ") {
            e.item = Some(v.trim().into());
        } else if let Some(v) = line.strip_prefix("Commit: ") {
            e.commit = Some(v.trim().into());
        } else if !line.trim_start().starts_with("![") {
            body.push(line);
        }
    }
    e.text = body.join("\n").trim().into();
    e
}

fn collect_images(root: &Path, dir: &Path, depth: usize, out: &mut Vec<Entry>) {
    let images = images_in(root, dir);
    let name = dir.file_name().unwrap_or_default().to_string_lossy().into_owned();
    if !images.is_empty() {
        let date = leading_date(&name)
            .unwrap_or_else(|| images.iter().map(|i| modified_date(&root.join(i))).max().unwrap_or_default());
        out.push(Entry {
            date,
            title: name,
            text: String::new(),
            item: None,
            commit: None,
            images,
            dir: rel(root, dir),
        });
    }
    if depth < 3 {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                collect_images(root, &e.path(), depth + 1, out);
            }
        }
    }
}

pub struct New<'a> {
    pub title: &'a str,
    pub text: &'a str,
    pub item: Option<&'a str>,
    pub images: &'a [std::path::PathBuf],
}

/// Create an entry, copying the images into it. Returns its folder relative to the project.
pub fn add(root: &Path, new: &New) -> Result<String> {
    let title = new.title.split_whitespace().collect::<Vec<_>>().join(" ");
    let slug: String = title
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect::<String>()
        .split('-')
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    let slug = slug.get(..50).unwrap_or(&slug).trim_end_matches('-');
    if slug.is_empty() {
        bail!("the title needs at least one letter or digit");
    }
    for i in new.images {
        if !i.is_file() || !is_image(i) {
            bail!("not an image: {}", i.display());
        }
    }
    let cfg = Config::load_or_default(root);
    let base = format!("{}/{}-{slug}", cfg.progress.path.trim_end_matches('/'), cmd::today());
    let dir_rel = (1..)
        .map(|n| if n == 1 { base.clone() } else { format!("{base}-{n}") })
        .find(|d| !root.join(d).exists())
        .expect("free name");
    let dir = cmd::inside(root, &dir_rel)?;
    std::fs::create_dir_all(&dir)?;

    let mut md = format!("# {title}\n\n");
    if let Some(i) = new.item {
        md.push_str(&format!("Roadmap: {i}\n"));
    }
    if let Ok(h) = git::short(root, "HEAD") {
        md.push_str(&format!("Commit: {h}\n"));
    }
    if !new.text.trim().is_empty() {
        md.push_str(&format!("\n{}\n", new.text.trim()));
    }
    for i in new.images {
        let name = i.file_name().context("image name")?.to_string_lossy().replace(' ', "-");
        let mut to = dir.join(&name);
        let mut n = 2;
        while to.exists() {
            to = dir.join(format!("{n}-{name}"));
            n += 1;
        }
        std::fs::copy(i, &to)?;
        let name = to.file_name().unwrap_or_default().to_string_lossy();
        md.push_str(&format!("\n![{name}]({name})\n"));
    }
    std::fs::write(dir.join("entry.md"), md)?;
    Ok(dir_rel)
}

/// An image of the project as a data URL.
pub fn image(root: &Path, rel: &str) -> Result<String> {
    let p = cmd::inside(root, rel)?;
    if !is_image(&p) {
        bail!("not an image: {rel}");
    }
    if p.metadata()?.len() > 30 << 20 {
        bail!("image is larger than 30 MB: {rel}");
    }
    let ext = p.extension().and_then(|e| e.to_str()).unwrap_or_default().to_lowercase();
    let mime = match ext.as_str() {
        "jpg" => "jpeg",
        "svg" => "svg+xml",
        e => e,
    };
    Ok(format!("data:image/{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(std::fs::read(p)?)))
}
