mod common;
use common::*;
use std::collections::BTreeMap;
use vibedeck_core::{config::Config, disk, git::git, just, notes, progress, release, roadmap, scaffold};

fn new_project(parent: &std::path::Path, cfg: Config) -> anyhow::Result<scaffold::Created> {
    scaffold::create(&scaffold::New {
        parent: parent.to_string_lossy().into(),
        config: cfg,
        idea: "a thing".into(),
        commit: true,
    })
}

fn accept(p: &scaffold::Plan) -> BTreeMap<String, String> {
    p.proposals.iter().map(|p| (p.path.clone(), p.diff.clone())).collect()
}

#[test]
fn new_project_is_complete_and_hooks_work() {
    let d = tempfile::tempdir().unwrap();
    let mut cfg = Config {
        name: "my-app".into(),
        technologies: vec!["rust".into(), "python".into()],
        license: "MIT".into(),
        ..Default::default()
    };
    cfg.versioning.scheme = "date-hash".into();
    cfg.signing.method = "gpg".into();
    cfg.signing.key = "ABCDEF01".into();
    let c = new_project(d.path(), cfg.clone()).unwrap();
    let root = std::path::PathBuf::from(&c.path);
    assert!(c.prompt.contains("a thing"));
    assert!(scaffold::is_complete(&root));
    assert!(scaffold::plan(&root, None).unwrap().proposals.is_empty(), "a fresh project needs no changes");
    let r = just::recipes(&root).unwrap();
    assert!(just::standard(&cfg, &r).iter().all(|s| s.recipe.is_some()));
    assert!(r.iter().any(|r| r.name == "sign"));
    assert!(new_project(d.path(), cfg.clone()).is_err(), "never overwrites");
    for bad in ["", "../x", "a b", "-x", ".git"] {
        assert!(new_project(d.path(), Config { name: bad.into(), ..Default::default() }).is_err(), "{bad}");
    }

    identity(&root);
    let commit = |file: &str, text: &str, msg: &str| {
        std::fs::write(root.join(file), text).unwrap();
        git(&root, &["add", "-A"]).unwrap();
        let r = git(&root, &["commit", "-q", "-m", msg]).map_err(|e| e.to_string());
        git(&root, &["reset", "-q"]).unwrap();
        let _ = std::fs::remove_file(root.join(file));
        r
    };
    assert!(commit("a.txt", &format!("t = \"{}\"\n", fake_token()), "x").is_err());
    assert!(commit("a.txt", &format!("{}\n", fake_email()), "x").is_err());
    assert!(commit("a.txt", &format!("{}\n", fake_home()), "x").is_err());
    assert!(commit("a.txt", "ok\n", &format!("by {}", fake_email())).is_err());
    assert!(commit("a.txt", "ok\n", &format!("in {}", fake_home())).is_err());
    let fine = "ok a@example.com 1+x@users.noreply.github.com /home/user/x\n";
    commit("a.txt", fine, "Good\n\nCo-Authored-By: X <noreply@anthropic.com>").unwrap();
    git(&root, &["config", "user.email", &fake_email()]).unwrap();
    let e = commit("b.txt", "ok\n", "x").unwrap_err();
    assert!(e.contains("personal email"), "{e}");
}

#[test]
fn import_keeps_existing_files() {
    let r = Repo::new();
    r.write("justfile", "build-rust:\n    touch RAN\n\nx := `touch RAN`\n\ndeps:\n    true\n")
        .write("Cargo.toml", "[package]\nname=\"a\"\n")
        .write("android/settings.gradle.kts", "")
        .write("CLAUDE.md", "# Brief\n")
        .write("PLAN.md", "plan")
        .write(".githooks/pre-commit", "mine # gitleaks\n")
        .write(".gitignore", "/target\n")
        .commit("a");
    let p = scaffold::plan(&r.root, None).unwrap();
    assert!(!r.root.join("RAN").exists(), "planning must not run project code");
    assert_eq!(p.config.recipes["build"], "build-rust");
    assert_eq!(p.config.recipes["setup"], "deps");
    assert!(p.proposals.iter().all(|p| p.path != ".githooks/pre-commit"));
    assert!(p.notices.iter().any(|n| n.contains("PLAN.md")));

    // A file that changed after the review blocks everything.
    let ok = accept(&p);
    r.write("CLAUDE.md", "# Changed\n");
    assert!(scaffold::apply(&r.root, None, &ok, true).is_err());
    assert!(!r.root.join("ROADMAP.md").exists());

    let p = scaffold::plan(&r.root, None).unwrap();
    scaffold::apply(&r.root, None, &accept(&p), true).unwrap();
    assert_eq!(r.read(".githooks/pre-commit"), "mine # gitleaks\n");
    assert!(r.read("justfile").starts_with("build-rust:\n    touch RAN\n"));
    assert!(r.read("justfile").contains("cd android && ./gradlew clean"));
    assert!(r.read("CLAUDE.md").starts_with("# Changed\n"));
    assert!(!r.read(".gitignore").contains("\ntarget/"));
    assert!(just::recipes(&r.root).is_ok());
    assert!(scaffold::is_complete(&r.root));
    let again = scaffold::plan(&r.root, None).unwrap();
    assert!(again.proposals.is_empty(), "{:?}", again.proposals.iter().map(|p| &p.path).collect::<Vec<_>>());
}

#[test]
fn import_refuses_symlinks() {
    let r = Repo::new();
    r.commit("a");
    let outside = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink(outside.path(), r.root.join(".githooks")).unwrap();
    let p = scaffold::plan(&r.root, None).unwrap();
    assert!(scaffold::apply(&r.root, None, &accept(&p), true).is_err());
    assert_eq!(std::fs::read_dir(outside.path()).unwrap().count(), 0);
    assert!(!r.root.join("AGENTS.md").exists());
}

#[test]
fn clean_deletes_only_artifacts() {
    let r = Repo::new();
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join("keep"), "x").unwrap();
    r.write("Cargo.toml", "")
        .write(".gitignore", "target/\ndata/\nout/\nlinked\nnode_modules/\n.env\n")
        .write("package.json", "{}")
        .write("build.gradle", "")
        .write("build/tracked", "x")
        .write("vibedeck.toml", "[artifacts]\npaths = [\"out\", \"linked\", \"../evil\", \"src\"]\n")
        .write("src/a.rs", "x")
        .commit("a");
    r.write("target/debug/app", &"x".repeat(100_000)).write("data/db", "precious").write("out/a", "x");
    r.write("node_modules/a/b", "x").write(".env", "x");
    std::os::unix::fs::symlink(outside.path(), r.root.join("target/link")).unwrap();
    std::os::unix::fs::symlink(outside.path(), r.root.join("linked")).unwrap();
    std::fs::hard_link(r.root.join("target/debug/app"), r.root.join("target/debug/app2")).unwrap();

    let u = disk::usage(&r.root).unwrap();
    let names: Vec<_> = u.artifacts.iter().map(|a| a.path.as_str()).collect();
    assert!(names.contains(&"target") && names.contains(&"out") && names.contains(&"node_modules"), "{names:?}");
    assert!(!names.contains(&"build") && !names.contains(&"data") && !names.contains(&"src"), "{names:?}");
    assert!(u.others.iter().any(|o| o.path == "data"));
    let du = std::process::Command::new("du").args(["-s", "--block-size=1"]).arg(&r.root).output().unwrap();
    let du: u64 = String::from_utf8_lossy(&du.stdout).split('\t').next().unwrap().parse().unwrap();
    assert_eq!(u.total, du);

    let bad: Vec<String> =
        ["data", "src", "build", "linked", "../evil", ".git", ".", "", "/etc", ".env"].map(Into::into).into();
    for c in disk::clean(&r.root, &bad) {
        assert!(c.error.is_some(), "{} was deleted", c.path);
    }
    for c in disk::clean(&r.root, &["target".into(), "out".into()]) {
        assert!(c.error.is_none(), "{c:?}");
    }
    assert!(!r.root.join("target").exists() && outside.path().join("keep").exists());
    assert_eq!(r.read("data/db"), "precious");
}

#[test]
fn roadmap_view_notes_progress_and_version() {
    let r = Repo::new();
    r.write("ROADMAP.md", "## M1: A\n- [ ] R1: x\n");
    let a = r.commit("first");
    let b = r.commit("second");
    roadmap::update(&r.root, |t| roadmap::link(&roadmap::link(t, "R1", &a[..7])?, "R1", "0000000")).unwrap();
    let v = roadmap::view(&r.root).unwrap();
    assert_eq!(v.missing, ["0000000"]);
    assert_eq!(v.commits[&a[..7]].subject, "first");
    assert_eq!(v.unlinked.len(), 1);
    assert_eq!(v.unlinked[0].hash, b);

    notes::create(&r.root, "Ideas").unwrap();
    notes::save(&r.root, "Ideas", "# secret plan").unwrap();
    notes::save(&r.root, "Other one", "x").unwrap();
    notes::rename(&r.root, "Other one", "Two").unwrap();
    assert!(notes::rename(&r.root, "Two", "Ideas").is_err());
    assert!(notes::create(&r.root, "Ideas").is_err());
    for bad in ["../x", "a/b", "", ".x"] {
        assert!(notes::save(&r.root, bad, "x").is_err(), "{bad}");
    }
    assert_eq!(notes::list(&r.root).unwrap().len(), 2);
    assert!(!git(&r.root, &["status", "--porcelain", "-uall"]).unwrap().contains("notes"));

    let img = r.root.join("shot a.png");
    std::fs::write(&img, "png").unwrap();
    let n = progress::New { title: "Did: it!", text: "words", item: Some("R1"), images: &[img.clone(), img] };
    let dir = progress::add(&r.root, &n).unwrap();
    assert!(progress::add(&r.root, &n).unwrap().ends_with("-did-it-2"));
    let e = progress::list(&r.root).into_iter().find(|e| e.dir == dir).unwrap();
    assert_eq!((e.title.as_str(), e.text.as_str(), e.images.len()), ("Did: it!", "words", 2));
    assert_eq!(e.item.as_deref(), Some("R1"));
    assert!(progress::image(&r.root, &e.images[0]).unwrap().starts_with("data:image/png"));
    assert!(progress::image(&r.root, "ROADMAP.md").is_err());

    let a = notes::attach_data(&r.root, "../my sketch.png", b"png").unwrap();
    let b2 = notes::attach_file(&r.root, &r.root.join("shot a.png")).unwrap();
    assert!(a.starts_with(".notes/attachments/") && a.ends_with("-my-sketch.png"), "{a}");
    assert_eq!(notes::attachments(&r.root).unwrap().len(), 2);
    assert!(notes::delete_attachment(&r.root, "ROADMAP.md").is_err());
    assert!(notes::delete_attachment(&r.root, ".notes/attachments/../Ideas.md").is_err());
    notes::delete_attachment(&r.root, &b2).unwrap();
    assert_eq!(notes::list(&r.root).unwrap().len(), 2);

    let mut c = Config::default();
    c.versioning.scheme = "date-hash".into();
    assert!(release::version(&r.root, &c).ends_with(&b[..7]));
    assert!(release::github_command(&r.root, "push", "", &[]).is_err(), "GitHub is off by default");

    git(&r.root, &["add", "-f", ".notes/Ideas.md"]).unwrap();
    assert!(notes::save(&r.root, "Ideas", "y").is_err(), "tracked notes are not private");
}
