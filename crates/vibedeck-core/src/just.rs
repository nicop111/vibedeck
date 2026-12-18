//! Reading justfiles and mapping their recipes to the standard names.

use std::path::Path;

use anyhow::{Result, bail};
use serde::Serialize;
use serde_json::Value;

use crate::{cmd, config::Config};

/// Recipes every project should offer, directly or through `[recipes]` in vibedeck.toml.
pub const STANDARD: [&str; 11] =
    ["setup", "build", "release", "run", "test", "coverage", "format", "lint", "clean", "version", "secrets"];

#[derive(Debug, Clone, Serialize)]
pub struct Param {
    pub name: String,
    pub required: bool,
    pub default: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Recipe {
    pub name: String,
    pub doc: String,
    pub params: Vec<Param>,
    pub dependencies: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Standard {
    pub name: String,
    pub recipe: Option<String>,
}

pub fn file(root: &Path) -> Option<std::path::PathBuf> {
    ["justfile", "Justfile", ".justfile"].iter().map(|n| root.join(n)).find(|p| p.is_file())
}

/// All public recipes in file order. Dumping a justfile does not run anything in it.
pub fn recipes(root: &Path) -> Result<Vec<Recipe>> {
    let Some(f) = file(root) else { return Ok(vec![]) };
    let mut c = cmd::command("just", root);
    c.args(["--dump", "--dump-format", "json", "--unstable", "--justfile"]).arg(&f);
    let v: Value = serde_json::from_str(&cmd::run(c)?)?;
    let text = std::fs::read_to_string(&f).unwrap_or_default();
    let mut out: Vec<Recipe> = v["recipes"]
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(_, r)| r["private"] != true)
        .map(|(name, r)| Recipe {
            name: name.clone(),
            doc: r["doc"].as_str().unwrap_or_default().into(),
            params: r["parameters"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|p| Param {
                    name: p["name"].as_str().unwrap_or_default().into(),
                    required: p["default"].is_null() && p["kind"] != "star",
                    default: p["default"].as_str().unwrap_or_default().into(),
                })
                .collect(),
            dependencies: r["dependencies"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|d| d["recipe"].as_str().map(Into::into))
                .collect(),
        })
        .collect();
    let pos = |n: &str| {
        text.lines().position(|l| l.trim_start_matches('@').strip_prefix(n).is_some_and(|r| r.starts_with([' ', ':'])))
    };
    out.sort_by_key(|r| pos(&r.name).unwrap_or(usize::MAX));
    Ok(out)
}

/// The source text of one recipe, shown before it runs something destructive.
pub fn show(root: &Path, recipe: &str) -> Result<String> {
    // `just --show` does not accept `--`, so only known names are passed on.
    if !recipes(root)?.iter().any(|r| r.name == recipe) {
        bail!("the justfile has no recipe {recipe}");
    }
    let mut c = cmd::command("just", root);
    c.args(["--show", recipe]);
    cmd::run(c)
}

pub fn standard(cfg: &Config, recipes: &[Recipe]) -> Vec<Standard> {
    let has = |n: &str| recipes.iter().any(|r| r.name == n);
    STANDARD
        .iter()
        .map(|s| Standard {
            name: s.to_string(),
            recipe: cfg.recipes.get(*s).map(String::as_str).or(Some(*s)).filter(|r| has(r)).map(Into::into),
        })
        .collect()
}

/// Guess a mapping for recipes that exist under another common name.
pub fn guess(recipes: &[Recipe]) -> std::collections::BTreeMap<String, String> {
    let aliases: [(&str, &[&str]); 9] = [
        ("format", &["fmt", "fix-format"]),
        ("coverage", &["cov", "test-coverage", "llvm-cov"]),
        ("setup", &["deps", "install-deps", "bootstrap", "init"]),
        ("build", &["build-all", "compile", "build-rust", "build-android"]),
        ("release", &["build-release", "bundle", "dist", "package", "deb"]),
        ("run", &["dev", "start", "desktop", "serve"]),
        ("lint", &["check", "clippy"]),
        ("test", &["tests", "check"]),
        ("secrets", &["scan", "secret-scan", "scan-secrets"]),
    ];
    let has = |n: &str| recipes.iter().any(|r| r.name == n);
    aliases
        .iter()
        .filter(|(s, _)| !has(s))
        .filter_map(|(s, a)| a.iter().find(|n| has(n)).map(|n| (s.to_string(), n.to_string())))
        .collect()
}
