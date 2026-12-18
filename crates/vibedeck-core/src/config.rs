//! `vibedeck.toml`, the per-project configuration.

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::cmd;

pub const FILE: &str = "vibedeck.toml";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub name: String,
    pub description: String,
    pub platforms: Vec<String>,
    pub technologies: Vec<String>,
    pub license: String,
    pub versioning: Versioning,
    pub signing: Signing,
    pub github: Github,
    pub progress: Progress,
    pub artifacts: Artifacts,
    pub secrets: Secrets,
    pub coverage: Coverage,
    /// Places this project is deployed to.
    pub deploy: Vec<Target>,
    /// Standard recipe name → recipe in this justfile, where they differ.
    pub recipes: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Versioning {
    /// `date-hash`, `semver` or `none`
    pub scheme: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Signing {
    /// `none`, `android` or `gpg`
    pub method: String,
    /// Keystore path (with `~`) or GPG key id. Never a password.
    pub key: String,
    pub alias: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Github {
    pub enabled: bool,
    /// `private` or `public`
    pub visibility: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Progress {
    /// `screenshots`, `notes`, `both` or `none`
    pub method: String,
    pub path: String,
    /// Other folders whose images are shown in the gallery.
    pub extra: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Artifacts {
    /// Folders the clean button may delete, besides the recognised ones.
    pub paths: Vec<String>,
    /// Folders or files where finished builds end up.
    pub outputs: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Secrets {
    /// Fingerprints of checked false positives in commit messages and author fields.
    pub allow: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Coverage {
    /// LCOV, Cobertura or JaCoCo files. Empty: look in the usual places.
    pub reports: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Target {
    pub name: String,
    /// Recipe that deploys the current commit.
    pub recipe: String,
    pub args: String,
    /// Where the deployed app can be opened.
    pub url: String,
}

impl Default for Progress {
    fn default() -> Self {
        Self { method: "both".into(), path: "docs/progress".into(), extra: vec![] }
    }
}

impl Default for Config {
    fn default() -> Self {
        Self {
            name: String::new(),
            description: String::new(),
            platforms: vec![],
            technologies: vec![],
            license: String::new(),
            versioning: Versioning { scheme: "none".into() },
            signing: Signing { method: "none".into(), ..Default::default() },
            github: Github { enabled: false, visibility: "private".into() },
            progress: Progress::default(),
            artifacts: Artifacts::default(),
            secrets: Secrets::default(),
            coverage: Coverage::default(),
            deploy: vec![],
            recipes: BTreeMap::new(),
        }
    }
}

const HEADER: &str = "# Project settings for vibedeck. Edit here or in the app (Setup tab).\n\n";

impl Config {
    /// `None` when the project has no vibedeck.toml.
    pub fn load(root: &Path) -> Result<Option<Self>> {
        match std::fs::read_to_string(root.join(FILE)) {
            Ok(s) => Ok(Some(toml::from_str(&s).with_context(|| format!("{FILE} is not valid"))?)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    pub fn load_or_default(root: &Path) -> Self {
        Self::load(root).ok().flatten().unwrap_or_default()
    }

    pub fn to_toml(&self) -> Result<String> {
        Ok(format!("{HEADER}{}", toml::to_string_pretty(self)?))
    }

    /// Save, keeping comments, order and unknown keys of an existing file.
    pub fn save(&self, root: &Path) -> Result<()> {
        let path = cmd::inside(root, FILE)?;
        let new = self.to_toml()?;
        let text = match std::fs::read_to_string(&path) {
            Ok(old) => {
                let mut doc: toml_edit::DocumentMut =
                    old.parse().with_context(|| format!("{FILE} is not valid, fix it by hand first"))?;
                let new: toml_edit::DocumentMut = new.parse()?;
                merge(doc.as_table_mut(), new.as_table());
                // Removed recipe mappings have to disappear as well.
                if let Some(t) = doc.get_mut("recipes").and_then(|i| i.as_table_mut()) {
                    t.retain(|k, _| self.recipes.contains_key(k));
                }
                // Removed targets too; arrays of tables are always written as a whole.
                match new.get("deploy") {
                    Some(d) => {
                        doc.insert("deploy", d.clone());
                    }
                    None => {
                        doc.remove("deploy");
                    }
                }
                doc.to_string()
            }
            Err(_) => new,
        };
        cmd::write_atomic(&path, &text)
    }
}

fn merge(old: &mut toml_edit::Table, new: &toml_edit::Table) {
    for (k, v) in new.iter() {
        match (old.get_mut(k), v) {
            (Some(toml_edit::Item::Table(o)), toml_edit::Item::Table(n)) => merge(o, n),
            (Some(toml_edit::Item::Value(o)), toml_edit::Item::Value(n)) => {
                if o.to_string().trim() != n.to_string().trim() {
                    let decor = o.decor().clone();
                    *o = n.clone();
                    *o.decor_mut() = decor;
                }
            }
            _ => {
                old.insert(k, v.clone());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn save_keeps_comments_and_unknown_keys() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(
            d.path().join(FILE),
            "name = \"a\" # why\nmine = 1\n\n[recipes]\nbuild = \"b\"\n# note\nclean = \"c\"\n",
        )
        .unwrap();
        let mut c = Config::load(d.path()).unwrap().unwrap();
        c.name = "z".into();
        c.recipes.remove("clean");
        c.save(d.path()).unwrap();
        let s = std::fs::read_to_string(d.path().join(FILE)).unwrap();
        assert!(s.contains("name = \"z\" # why") && s.contains("mine = 1"), "{s}");
        assert!(!s.contains("clean"), "{s}");
        assert_eq!(Config::load(d.path()).unwrap().unwrap(), c);
    }
}
