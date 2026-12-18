#![allow(dead_code)]
use std::path::{Path, PathBuf};
use vibedeck_core::git::git;

pub struct Repo {
    _dir: tempfile::TempDir,
    pub root: PathBuf,
}

impl Repo {
    pub fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap().join("proj");
        std::fs::create_dir(&root).unwrap();
        git(&root, &["init", "-q", "-b", "main"]).unwrap();
        identity(&root);
        Self { _dir: dir, root }
    }
    pub fn write(&self, path: &str, text: &str) -> &Self {
        let p = self.root.join(path);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
        self
    }
    pub fn read(&self, path: &str) -> String {
        std::fs::read_to_string(self.root.join(path)).unwrap()
    }
    pub fn commit(&self, msg: &str) -> String {
        git(&self.root, &["add", "-A"]).unwrap();
        git(&self.root, &["commit", "-q", "--allow-empty", "-m", msg]).unwrap();
        self.head()
    }
    pub fn head(&self) -> String {
        git(&self.root, &["rev-parse", "HEAD"]).unwrap().trim().into()
    }
}

pub fn identity(root: &Path) {
    for (k, v) in [
        ("user.name", "Tester"),
        ("user.email", "1+tester@users.noreply.github.com"),
        ("commit.gpgsign", "false"),
        ("tag.gpgsign", "false"),
    ] {
        git(root, &["config", k, v]).unwrap();
    }
}

/// Built at run time, so this repository never contains something that looks like a token.
pub fn fake_token() -> String {
    format!("ghp_{}", "aB3dE5fG7hJ9kL1mN2pQ4rS6tU8vW0xYzA1b")
}
pub fn fake_email() -> String {
    ["jane.roe", "corp-mail.com"].join("@")
}
pub fn fake_home() -> String {
    format!("/{}/janeroe/x", "home")
}
