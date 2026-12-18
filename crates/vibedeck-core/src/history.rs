//! History entries (`docs/history/<date>-<time>-<slug>/entry.md` plus images) and other screenshots.

use std::path::Path;

use anyhow::{Context, Result, bail};
use base64::Engine;
use serde::Serialize;

use crate::{
    cmd,
    config::Config,
    git,
    roadmap::{self, Roadmap},
};

/// The local time in the `Date:` line. Sorts as text, also next to a day without a time.
const TIME: &str = "%Y-%m-%d %H:%M";
const IMAGES: [&str; 7] = ["png", "jpg", "jpeg", "webp", "gif", "svg", "avif"];

#[derive(Debug, Clone, Serialize)]
pub struct Entry {
    /// `2027-01-31 14:05`, or only the day if the time is not known.
    pub date: String,
    pub title: String,
    pub text: String,
    /// Ids of the roadmap items it is about.
    pub items: Vec<String>,
    /// Commits it is about, as written in the file.
    pub commits: Vec<String>,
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

/// Split a folder name like `2027-01-31-1405-title` into the date, with the time if there is one, and the title.
fn split_name(name: &str) -> Option<(String, &str)> {
    let day = leading_date(name)?;
    let rest = name[10..].trim_start_matches('-');
    let (clock, title) = rest.split_once('-').unwrap_or((rest, ""));
    if clock.len() == 4
        && clock.bytes().all(|b| b.is_ascii_digit())
        && let Some(t) = time(&format!("{day} {}:{}", &clock[..2], &clock[2..]))
    {
        return Some((t, title));
    }
    Some((day, rest))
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
    if let Ok(dir) = cmd::inside(root, &cfg.history.path) {
        for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            if !e.file_type().is_ok_and(|t| t.is_dir()) {
                continue;
            }
            let name = e.file_name().to_string_lossy().into_owned();
            let md = std::fs::read_to_string(e.path().join("entry.md")).unwrap_or_default();
            out.push(parse(root, &e.path(), &name, &md));
        }
    }
    for extra in &cfg.history.extra {
        if let Ok(dir) = cmd::inside(root, extra) {
            collect_images(root, &dir, 0, &mut out);
        }
    }
    out.sort_by(|a, b| b.date.cmp(&a.date).then_with(|| b.dir.cmp(&a.dir)));
    out
}

fn parse(root: &Path, dir: &Path, name: &str, md: &str) -> Entry {
    let (date, slug) = split_name(name).unwrap_or_else(|| (modified_date(dir), name));
    let mut e = Entry {
        date,
        title: slug.replace('-', " "),
        text: String::new(),
        items: vec![],
        commits: vec![],
        images: images_in(root, dir),
        dir: rel(root, dir),
    };
    let mut body = vec![];
    for line in md.lines() {
        if let Some(t) = line.strip_prefix("# ") {
            e.title = t.trim().into();
        } else if let Some(t) = line.strip_prefix("Date: ").and_then(time) {
            e.date = t;
        } else if let Some(v) = line.strip_prefix("Roadmap: ") {
            add_new(&mut e.items, words(v));
        } else if let Some(v) = line.strip_prefix("Commit: ").or_else(|| line.strip_prefix("Commits: ")) {
            add_new(&mut e.commits, words(v));
        } else if !line.trim_start().starts_with("![") {
            body.push(line);
        }
    }
    e.text = body.join("\n").trim().into();
    e
}

/// A valid time with leading zeros, so that it sorts as text.
fn time(text: &str) -> Option<String> {
    Some(jiff::civil::DateTime::strptime(TIME, text.trim()).ok()?.strftime(TIME).to_string())
}

/// The parts of a list like `R1, R2`.
fn words(list: &str) -> impl Iterator<Item = String> {
    list.split([',', ' ']).filter(|w| !w.is_empty()).map(String::from)
}

/// Add what is not in the list yet. Commits may be listed twice after a squash.
fn add_new(list: &mut Vec<String>, new: impl IntoIterator<Item = String>) {
    for n in new {
        if !list.contains(&n) {
            list.push(n);
        }
    }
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
            items: vec![],
            commits: vec![],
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
    /// Ids of roadmap items. The commits linked to them are added to the entry.
    pub items: &'a [String],
    /// More commits. Without any commit, the entry gets the last one.
    pub commits: &'a [String],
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
    let map = if new.items.is_empty() { Roadmap::default() } else { Roadmap::load(root)?.unwrap_or_default() };
    let (mut items, mut commits) = (vec![], vec![]);
    for id in new.items {
        let Some(i) = map.items().find(|i| i.id.as_ref() == Some(id)) else {
            bail!("{} has no item {id}", roadmap::FILE)
        };
        add_new(&mut items, [id.clone()]);
        // Linked commits that were rewritten elsewhere would only confuse.
        add_new(&mut commits, i.commits.iter().filter_map(|c| git::short(root, c).ok()));
    }
    for c in new.commits {
        add_new(&mut commits, [git::short(root, c)?]);
    }
    if commits.is_empty() {
        commits.extend(git::short(root, "HEAD"));
    }
    let cfg = Config::load_or_default(root);
    let now = jiff::ZonedDateTime::now().strftime(TIME).to_string();
    let base = format!("{}/{}-{slug}", cfg.history.path.trim_end_matches('/'), now.replace(' ', "-").replace(':', ""));
    let dir_rel = (1..)
        .map(|n| if n == 1 { base.clone() } else { format!("{base}-{n}") })
        .find(|d| !root.join(d).exists())
        .expect("free name");
    let dir = cmd::inside(root, &dir_rel)?;
    std::fs::create_dir_all(&dir)?;

    let mut md = format!("# {title}\n\nDate: {now}\n");
    if !items.is_empty() {
        md.push_str(&format!("Roadmap: {}\n", items.join(", ")));
    }
    if !commits.is_empty() {
        md.push_str(&format!("Commit: {}\n", commits.join(", ")));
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
