//! Test coverage from the reports that test tools write: LCOV, Cobertura and JaCoCo.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use anyhow::{Context, Result, bail};
use serde::Serialize;

use crate::{cmd, config::Config, git, tech};

/// Places where the generated `coverage` recipes and common tools put their reports.
const KNOWN: [&str; 9] = [
    "target/coverage/lcov.info",
    "coverage/lcov.info",
    "lcov.info",
    "coverage.lcov",
    "coverage.xml",
    "cobertura.xml",
    "coverage/cobertura-coverage.xml",
    "app/build/reports/coverage/test/debug/report.xml",
    "app/build/reports/jacoco/test/jacocoTestReport.xml",
];

#[derive(Debug, Clone, Serialize)]
pub struct File {
    pub path: String,
    pub covered: usize,
    pub total: usize,
}

#[derive(Debug, Default, Serialize)]
pub struct Report {
    pub files: Vec<File>,
    pub covered: usize,
    pub total: usize,
    pub reports: Vec<String>,
    pub time: i64,
    /// The last commit is newer than the report.
    pub stale: bool,
}

/// Line number → how often it ran.
type Lines = BTreeMap<u32, u64>;

fn report_files(root: &Path) -> Vec<String> {
    let cfg = Config::load_or_default(root);
    let mut v = cfg.coverage.reports;
    if v.is_empty() {
        v = KNOWN.iter().map(|s| s.to_string()).collect();
        for f in tech::detect(root).iter().filter(|f| !f.dir.is_empty()) {
            v.extend(KNOWN.iter().map(|k| format!("{}/{k}", f.dir)));
        }
    }
    v.sort();
    v.dedup();
    v.retain(|p| cmd::inside(root, p).is_ok_and(|p| p.is_file()));
    v
}

fn collect(root: &Path) -> Result<(BTreeMap<String, Lines>, Vec<String>)> {
    let reports = report_files(root);
    let mut raw: Vec<(String, Lines)> = vec![];
    for r in &reports {
        let path = cmd::inside(root, r)?;
        if path.metadata()?.len() > 200 << 20 {
            bail!("{r} is larger than 200 MB");
        }
        let text = String::from_utf8_lossy(&std::fs::read(path)?).into_owned();
        let parsed = if text.trim_start().starts_with('<') { xml(&text) } else { Ok(lcov(&text)) };
        raw.extend(parsed.with_context(|| format!("{r} could not be read"))?);
    }
    let tracked: Vec<String> = git::git(root, &["ls-files", "-z", "--cached", "--others", "--exclude-standard"])
        .unwrap_or_default()
        .split('\0')
        .filter(|s| !s.is_empty())
        .map(Into::into)
        .collect();
    let mut files: BTreeMap<String, Lines> = BTreeMap::new();
    for (name, lines) in raw {
        let Some(path) = locate(root, &tracked, &name) else { continue };
        let f = files.entry(path).or_default();
        for (n, hits) in lines {
            *f.entry(n).or_default() += hits;
        }
    }
    Ok((files, reports))
}

/// Match a name from a report to a file of the project. Dependencies are left out.
fn locate(root: &Path, tracked: &[String], name: &str) -> Option<String> {
    let name = name.replace('\\', "/");
    // Builds that remap the home directory report `~/project/src/a.rs`, sometimes behind a prefix.
    let short = format!("{}/", cmd::collapse_home(&root.to_string_lossy()));
    let name = match name.rsplit_once(&short) {
        Some((_, rest)) if short.starts_with('~') => rest.to_string(),
        _ => name,
    };
    let rel = match name.strip_prefix(&*root.to_string_lossy()) {
        Some(r) => r.trim_start_matches('/'),
        None if name.starts_with('/') => return None,
        None => name.trim_start_matches("./"),
    };
    if tracked.iter().any(|t| t == rel) {
        return Some(rel.into());
    }
    // JaCoCo and Cobertura name files relative to a source folder.
    let mut hits = tracked.iter().filter(|t| t.strip_suffix(rel).is_some_and(|p| p.ends_with('/')));
    let first = hits.next()?;
    hits.next().is_none().then(|| first.clone())
}

fn lcov(text: &str) -> Vec<(String, Lines)> {
    let mut out: Vec<(String, Lines)> = vec![];
    for l in text.lines() {
        if let Some(f) = l.strip_prefix("SF:") {
            out.push((f.trim().into(), Lines::new()));
        } else if let Some(d) = l.strip_prefix("DA:")
            && let Some((_, lines)) = out.last_mut()
        {
            let mut p = d.split(',');
            if let (Some(Ok(n)), Some(Ok(h))) = (p.next().map(str::parse), p.next().map(str::parse::<u64>)) {
                *lines.entry(n).or_default() += h;
            }
        }
    }
    out
}

fn xml(text: &str) -> Result<Vec<(String, Lines)>> {
    let options = roxmltree::ParsingOptions { allow_dtd: true, ..Default::default() };
    let doc = roxmltree::Document::parse_with_options(text, options)?;
    let num = |n: &roxmltree::Node, k: &str| n.attribute(k).and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
    let mut out = vec![];
    match doc.root_element().tag_name().name() {
        "coverage" => {
            for class in doc.descendants().filter(|n| n.has_tag_name("class")) {
                let Some(name) = class.attribute("filename") else { continue };
                // Methods repeat the lines of their class.
                let lines = class
                    .children()
                    .filter(|n| n.has_tag_name("lines"))
                    .flat_map(|n| n.children())
                    .filter(|n| n.has_tag_name("line"))
                    .map(|l| (num(&l, "number") as u32, num(&l, "hits")))
                    .collect();
                out.push((name.to_string(), lines));
            }
        }
        "report" => {
            for src in doc.descendants().filter(|n| n.has_tag_name("sourcefile")) {
                let package = src.parent().and_then(|p| p.attribute("name")).unwrap_or_default();
                let lines = src
                    .children()
                    .filter(|n| n.has_tag_name("line"))
                    .map(|l| (num(&l, "nr") as u32, num(&l, "ci")))
                    .collect();
                out.push((format!("{package}/{}", src.attribute("name").unwrap_or_default()), lines));
            }
        }
        other => bail!("unknown report format <{other}>"),
    }
    Ok(out)
}

/// `None` when there is no report yet.
pub fn report(root: &Path) -> Result<Option<Report>> {
    let (files, reports) = collect(root)?;
    if reports.is_empty() {
        return Ok(None);
    }
    let mut r = Report::default();
    for (path, lines) in files {
        let f = File { path, covered: lines.values().filter(|h| **h > 0).count(), total: lines.len() };
        r.covered += f.covered;
        r.total += f.total;
        r.files.push(f);
    }
    r.files.sort_by_key(|f| std::cmp::Reverse(f.total - f.covered));
    r.time = reports
        .iter()
        .filter_map(|p| root.join(p).metadata().ok()?.modified().ok())
        .filter_map(|t| jiff::Timestamp::try_from(t).ok())
        .map(|t| t.as_second())
        .max()
        .unwrap_or(0);
    r.stale = git::log(root, 1).unwrap_or_default().first().is_some_and(|c| c.time > r.time);
    r.reports = reports;
    Ok(Some(r))
}

#[derive(Debug, Serialize)]
pub struct Source {
    pub text: String,
    pub lines: HashMap<u32, u64>,
}

pub fn source(root: &Path, path: &str) -> Result<Source> {
    let (files, _) = collect(root)?;
    let lines = files.get(path).with_context(|| format!("{path} is not in the coverage report"))?;
    Ok(Source {
        text: String::from_utf8_lossy(&std::fs::read(cmd::inside(root, path)?)?).into_owned(),
        lines: lines.iter().map(|(a, b)| (*a, *b)).collect(),
    })
}
