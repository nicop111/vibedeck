mod common;
use common::*;
use std::collections::BTreeMap;
use vibedeck_core::{
    agents, config::Config, coverage, disk, git::git, history, instructions, just, migrate, notes, release, roadmap,
    scaffold,
};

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
fn commit_details() {
    let r = Repo::new();
    let first = r.write("a.txt", "1\n2\n").commit("first");
    r.write("a.txt", "1\n3\n4\n").write("b ü\t.txt", "x\n");
    std::fs::write(r.root.join("c.bin"), [0, 1, 2]).unwrap();
    r.commit("second\n\nWhy: <b>this</b>\n\n- point");
    let d = vibedeck_core::git::details(&r.root, "HEAD").unwrap();
    assert_eq!(d.body, "Why: <b>this</b>\n\n- point");
    let files: Vec<_> = d.files.iter().map(|f| (f.path.as_str(), f.added, f.removed)).collect();
    assert_eq!(files, [("a.txt", Some(2), Some(1)), ("b ü\t.txt", Some(1), Some(0)), ("c.bin", None, None)]);
    // The first commit has no parent, and a merge shows what it brought in.
    assert_eq!(vibedeck_core::git::details(&r.root, &first).unwrap().files.len(), 1);
    git(&r.root, &["checkout", "-q", "-b", "side", &first]).unwrap();
    r.write("side.txt", "x\n").commit("side");
    git(&r.root, &["checkout", "-q", "-"]).unwrap();
    git(&r.root, &["merge", "-q", "--no-ff", "-m", "merge", "side"]).unwrap();
    let merge = vibedeck_core::git::details(&r.root, "HEAD").unwrap();
    assert_eq!(merge.files.iter().map(|f| f.path.as_str()).collect::<Vec<_>>(), ["side.txt"]);
    assert!(vibedeck_core::git::details(&r.root, "--all").is_err());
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
fn roadmap_view_notes_history_and_version() {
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
    let p = roadmap::link_prompt(&v).unwrap();
    assert!(p.contains(&format!("\n- {}: second\n", v.unlinked[0].short)) && !p.contains(": first\n"), "{p}");
    assert!(!p.contains("{{"));
    assert!(roadmap::link_prompt(&roadmap::View { unlinked: vec![], ..v }).is_err());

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
    let n = history::New {
        title: "Did: it!",
        text: "words",
        items: &["R1".into()],
        commits: &[],
        images: &[img.clone(), img],
    };
    let dir = history::add(&r.root, &n).unwrap();
    let name = dir.strip_prefix("docs/history/").unwrap();
    assert!(name.len() == "2027-01-31-1405-did-it".len() && name.ends_with("-did-it"), "{name}");
    // In the next minute the name is free again.
    let second = history::add(&r.root, &n).unwrap();
    assert!(second != dir && (second.ends_with("-did-it-2") || second.ends_with("-did-it")), "{second}");
    let e = history::list(&r.root).into_iter().find(|e| e.dir == dir).unwrap();
    assert_eq!((e.title.as_str(), e.text.as_str(), e.images.len()), ("Did: it!", "words", 2));
    // Only the linked commit that exists, not the last one.
    assert_eq!((e.items, e.commits), (vec!["R1".to_string()], vec![a[..7].to_string()]));
    roadmap::update(&r.root, |t| Ok(roadmap::add_item(t, 0, "y")?.0)).unwrap();
    let add = |items: &[&str], commits: &[&str]| {
        let own = |l: &[&str]| l.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let n = history::New { title: "Both", text: "", items: &own(items), commits: &own(commits), images: &[] };
        history::add(&r.root, &n).map(|dir| r.read(&format!("{dir}/entry.md")))
    };
    let (a, b) = (&a[..7], &b[..7]);
    let both = add(&["R1", "R2", "R1"], &["HEAD", a]).unwrap();
    assert!(both.starts_with("# Both\n\nDate: 2"), "{both}");
    assert!(both.ends_with(&format!("\nRoadmap: R1, R2\nCommit: {a}, {b}\n")), "{both}");
    assert!(add(&["R2"], &[]).unwrap().ends_with(&format!("\nRoadmap: R2\nCommit: {b}\n")));
    let two = history::list(&r.root).into_iter().find(|e| e.items.len() == 2).unwrap();
    assert_eq!((two.items.join(" "), two.commits.join(" ")), ("R1 R2".into(), format!("{a} {b}")));
    assert!(add(&["R9"], &[]).is_err() && add(&[], &["nope"]).is_err());
    assert!(history::image(&r.root, &e.images[0]).unwrap().starts_with("data:image/png"));
    assert!(history::image(&r.root, "ROADMAP.md").is_err());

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
    assert!(release::command(&r.root, "create", &Default::default()).is_err(), "GitHub is off by default");

    git(&r.root, &["add", "-f", ".notes/Ideas.md"]).unwrap();
    assert!(notes::save(&r.root, "Ideas", "y").is_err(), "tracked notes are not private");
}

#[test]
fn history_is_sorted_by_time() {
    let r = Repo::new();
    for (dir, date) in [
        ("2027-01-31-a", "Date: 2027-01-31 14:05\n"),
        ("2027-01-31-b", "Date: 2027-01-31 9:30\n"),
        ("2027-01-31-c", ""),
        ("2027-01-31-d", "Date: soon\n"),
        ("2027-02-01-e", ""),
        ("2027-02-01-0815-f", ""),
        ("2027-02-01-9999-g", ""),
        ("2027-02-01-0815-h", "Date: 2027-02-01 08:20\n"),
    ] {
        r.write(&format!("docs/history/{dir}/entry.md"), &format!("# T\n\n{date}\ntext\n"));
    }
    let l = history::list(&r.root);
    let got: Vec<_> = l.iter().map(|e| (e.dir.rsplit('-').next().unwrap(), e.date.as_str())).collect();
    let day = "2027-01-31";
    assert_eq!(
        got,
        [
            ("h", "2027-02-01 08:20"),
            ("f", "2027-02-01 08:15"),
            ("e", "2027-02-01"),
            ("g", "2027-02-01"),
            ("a", "2027-01-31 14:05"),
            ("b", "2027-01-31 09:30"),
            ("d", day),
            ("c", day)
        ]
    );
    assert_eq!((l[4].text.as_str(), l[6].text.as_str()), ("text", "Date: soon\n\ntext"));
}

#[test]
fn coverage_reports() {
    let r = Repo::new();
    r.write("src/a.rs", "1\n2\n3\n").write("app/src/main/kotlin/x/B.kt", "1\n2\n").write("pkg/c.py", "1\n").commit("a");
    assert!(coverage::report(&r.root).unwrap().is_none());
    let abs = r.root.join("src/a.rs");
    r.write(
        "lcov.info",
        &format!("SF:{}\nDA:1,2\nDA:2,0\nend_of_record\nSF:/elsewhere/z.rs\nDA:1,1\nend_of_record\n", abs.display()),
    );
    assert_eq!(coverage::report(&r.root).unwrap().unwrap().files[0].path, "src/a.rs");
    // A second run covers another line.
    r.write("coverage/lcov.info", "SF:src/a.rs\nDA:2,0\nDA:3,1\nend_of_record\n");
    r.write("coverage.xml", r#"<?xml version="1.0"?><!DOCTYPE coverage SYSTEM "x.dtd"><coverage><packages><package><classes><class filename="c.py"><methods><method><lines><line number="1" hits="9"/></lines></method></methods><lines><line number="1" hits="0"/></lines></class></classes></package></packages></coverage>"#);
    r.write("app/build/reports/jacoco/test/jacocoTestReport.xml", r#"<report name="a"><package name="x"><sourcefile name="B.kt"><line nr="1" mi="0" ci="3"/><line nr="2" mi="2" ci="0"/></sourcefile></package></report>"#);
    let c = coverage::report(&r.root).unwrap().unwrap();
    let got: Vec<_> = c.files.iter().map(|f| (f.path.as_str(), f.covered, f.total)).collect();
    assert_eq!(got, [("app/src/main/kotlin/x/B.kt", 1, 2), ("pkg/c.py", 0, 1), ("src/a.rs", 2, 3)]);
    assert_eq!((c.covered, c.total, c.stale), (3, 6, false));
    assert_eq!(coverage::source(&r.root, "src/a.rs").unwrap().lines[&2], 0);
    assert!(coverage::source(&r.root, "/etc/passwd").is_err());
    r.write("coverage.xml", "<html/>");
    assert!(coverage::report(&r.root).is_err());
}

#[test]
fn releases_and_targets() {
    let r = Repo::new();
    r.write("Cargo.toml", "[package]\nname = \"a\"\nversion = \"1.2.3\"\n");
    r.write("vibedeck.toml", "[versioning]\nscheme = \"semver\"\n[github]\nenabled = true\n# mine\n[[deploy]]\nname = \"old\"\nrecipe = \"x\"\n");
    let a = r.commit("first");
    let n = release::next(&r.root).unwrap();
    assert_eq!((n.last, n.commits.len(), n.suggestions), (None, 1, vec!["v1.2.3".to_string()]));
    git(&r.root, &["tag", "-a", "v1.2.3", "-m", "x"]).unwrap();
    let b = r.commit("second");
    r.write(
        "ROADMAP.md",
        &format!("## M1: A\n- [x] R1: Old (commits: {})\n- [x] R2: New thing (commits: {})\n", &a[..7], &b[..7]),
    );
    let n = release::next(&r.root).unwrap();
    assert_eq!((n.last.as_deref(), n.commits.len(), n.notes.as_str()), (Some("v1.2.3"), 1, "- New thing\n"));
    assert_eq!(n.suggestions, ["v1.2.4", "v1.3.0", "v2.0.0"]);
    let t = release::tags(&r.root);
    assert_eq!((t[0].tag.as_str(), t[0].commit.as_str()), ("v1.2.3", &a[..7]));
    assert_eq!(release::behind(&r.root, &a[..7]), Some(1));

    for bad in ["", "-x", "a b", "a..b", "x;y", "../x", "v1.lock"] {
        let d = release::Draft { tag: bad.into(), ..Default::default() };
        assert!(release::command(&r.root, "tag", &d).is_err(), "{bad}");
    }
    let d = release::Draft { tag: "v1.3.0".into(), ..Default::default() };
    assert_eq!(release::command(&r.root, "tag", &d).unwrap()[..4], ["git", "tag", "-a", "v1.3.0"]);
    assert!(release::command(&r.root, "release", &d).is_err(), "the commit is not pushed");

    let mut c = Config::load(&r.root).unwrap().unwrap();
    c.deploy = vec![vibedeck_core::config::Target {
        name: "web".into(),
        recipe: "deploy".into(),
        url: "https://example.com".into(),
        ..Default::default()
    }];
    scaffold::validate(&Config { name: "a".into(), ..c.clone() }).unwrap();
    c.save(&r.root).unwrap();
    assert_eq!(Config::load(&r.root).unwrap().unwrap().deploy, c.deploy);
    assert!(!r.read("vibedeck.toml").contains("old"));
    c.deploy.push(c.deploy[0].clone());
    assert!(scaffold::validate(&Config { name: "a".into(), ..c.clone() }).is_err(), "names are unique");
    c.deploy.clear();
    c.save(&r.root).unwrap();
    assert!(Config::load(&r.root).unwrap().unwrap().deploy.is_empty());
}

#[test]
fn recipe_source() {
    let r = Repo::new();
    r.write("justfile", "deploy:\n    echo hi\n");
    assert!(just::show(&r.root, "deploy").unwrap().contains("echo hi"));
    assert!(just::show(&r.root, "--version").is_err());
}

#[test]
fn commits_are_formatted() {
    let r = Repo::new();
    r.write("justfile", "format:\n    sed -i 's/ugly/nice/' *.txt\n").write("CLAUDE.md", "# Brief\n").commit("a");
    r.write(".githooks/pre-commit", "#!/usr/bin/env bash\n# gitleaks is called here\necho mine >> RAN\n");
    r.write("vibedeck.toml", "name = \"a\"\ntechnologies = [\"rust\", \"python\"]\n");
    let p = scaffold::plan(&r.root, None).unwrap();
    scaffold::apply(&r.root, None, &accept(&p), true).unwrap();
    assert!(scaffold::plan(&r.root, None).unwrap().proposals.is_empty());
    let agents = r.read("AGENTS.md");
    assert!(agents.contains("Rust: rustfmt; Python (uv): Ruff") && agents.contains("docstrings"), "{agents}");
    assert!(!agents.contains("{{"));

    use std::os::unix::fs::PermissionsExt;
    let hook = r.root.join(".githooks/pre-commit");
    std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
    let commit = |args: &[&str]| git(&r.root, &[&["commit", "-q", "-m", "x"], args].concat());
    let shown = |f: &str| git(&r.root, &["show", &format!("HEAD:{f}")]).unwrap();

    r.write("a b.txt", "ugly\n");
    git(&r.root, &["add", "-A"]).unwrap();
    commit(&[]).unwrap();
    assert_eq!(shown("a b.txt"), "nice\n");
    assert_eq!(r.read("RAN"), "mine\n", "the existing hook still runs");

    // Changes that are not staged stay out of the commit.
    r.write("a b.txt", "nice\nugly one\n");
    git(&r.root, &["add", "a b.txt"]).unwrap();
    r.write("a b.txt", "nice\nugly one\nlater\n");
    commit(&[]).unwrap();
    assert!(!shown("a b.txt").contains("later"));

    r.write("a b.txt", "ugly 2\n");
    commit(&["-a"]).unwrap();
    assert_eq!(shown("a b.txt"), "nice 2\n");
    r.write("a b.txt", "ugly 3\n");
    assert!(commit(&["a b.txt"]).unwrap_err().to_string().contains("commit again"));
    commit(&["a b.txt"]).unwrap();
    assert_eq!(shown("a b.txt"), "nice 3\n");
    assert_eq!(git(&r.root, &["status", "--short", "a b.txt"]).unwrap(), "");

    r.write("justfile", "format:\n    exit 1\n").write("a b.txt", "x\n");
    assert!(commit(&["-a"]).is_err(), "a failing formatter stops the commit");
    r.write("vibedeck.toml", "name = \"a\"\n[recipes]\nformat = \"\"\n");
    commit(&["-a"]).unwrap();
}

#[test]
fn agents_are_told_to_read_the_rules() {
    let r = Repo::new();
    let get = |id: &str| agents::known().into_iter().find(|a| a.id == id).unwrap();
    assert_eq!(agents::brief(&get("aider"), &r.root, "hi"), "hi");
    r.write("AGENTS.md", "x");
    assert_eq!(agents::brief(&get("claude"), &r.root, "hi"), "hi");
    assert!(agents::brief(&get("gemini"), &r.root, "hi").starts_with("Read AGENTS.md"));
    assert!(agents::brief(&get("aider"), &r.root, "").ends_with("rules."));
}

#[test]
fn old_rules_are_updated() {
    let r = Repo::new();
    r.write("vibedeck.toml", "name = \"a\"\n").commit("a");
    let check = || vibedeck_core::project::checks(&r.root).into_iter().find(|c| c.name == "AGENTS.md").unwrap().ok;
    let update = |text: &str| {
        r.write("AGENTS.md", text);
        let p = scaffold::plan(&r.root, None).unwrap();
        p.proposals.into_iter().find(|p| p.path == "AGENTS.md").map(|p| p.content)
    };
    let head = "# A\n\n- **Roadmap:** mine\n\n## Working with vibedeck\n";
    let own = "- **Formatting:** my style\n  more\n";
    let tail = "- **Secrets:** y\n\nMy text.\n\n## More\n- **Roadmap:** z\n";
    let new = update(&format!("{head}\n{own}- **Roadmap:** old\n  text.\n{tail}")).unwrap();
    assert!(!check());
    assert!(
        new.starts_with(&format!("{}\nThese rules apply", head.replace("with vibedeck", "on this project")))
            && new.ends_with(tail),
        "{new}"
    );
    assert!(new.contains(&format!("by hand.\n\n{own}{}- **Commit often:**", roadmap::RULE)), "{new}");
    assert_eq!(new.matches("- **Roadmap:**").count(), 3);
    assert!(new.contains("\n- **Link commits:**") && new.contains("\n- **Rewriting history:** whenever"), "{new}");
    assert!(!new.contains("old\n"));
    assert_eq!(update(&new), None, "nothing left to update");
    assert!(check());
    // Projects that have some of the rules get those that were added later.
    let before = new.replace("`Roadmap: R1, R2`", "both");
    assert_eq!(update(&before).as_ref(), Some(&new), "the rule for history entries changed");
    assert_eq!(update(&new.replace("`Date: 2027-01-31 14:05` (local time),", "")).as_ref(), Some(&new));
    assert_eq!(update(&new.replace("**Document history:**", "**Document progress:**")).as_ref(), Some(&new));
    assert_eq!(update(&new.replace("-<HHMM>-", "-")).as_ref(), Some(&new));
    for rule in ["Commit often", "Rewriting history"] {
        let start = new.find(&format!("- **{rule}:**")).unwrap();
        let end = start + new[start..].find("\n- **").unwrap() + 1;
        assert_eq!(update(&format!("{}{}", &new[..start], &new[end..])).as_ref(), Some(&new), "{rule}");
        assert!(!check());
    }
    r.write("vibedeck.toml", "name = \"a\"\n[history]\nmethod = \"none\"\n");
    assert!(!update(&before).unwrap().contains("**Document history:**"), "not documented any more");
    r.write("vibedeck.toml", "name = \"a\"\n");
    for text in ["## Working with vibedeck", "## Working on this project", "# A"] {
        let new = update(text).unwrap();
        assert!(new.contains("## Working on this project\n\nThese rules apply") && !new.contains(roadmap::OLD_HEADING));
        assert!(new.contains("\n\nThese rules apply") && new.contains(roadmap::RULE), "{new}");
    }
}

#[test]
fn migration_finds_existing_plans() {
    let r = Repo::new();
    r.write("docs/ROADMAP.md", "x").write("TODO", "x").write("plan-v2.md", "x").write("CLAUDE.md", "# Brief\n");
    r.write(".cursor/rules/a.mdc", "x").write("Makefile", "all:\n").write("CHANGELOG.md", "x");
    r.write("ROADMAP.md", "# Plan\n- [ ] no id\n").write(".gitignore", ".agent/\n").write("AGENTS.md", "x");
    // Not plans.
    r.write("tests/plan.md", "x").write("src/plan.rs", "x").write("agent", "x").write("README.md", "x").commit("a");
    r.write(".agent/MEMORY.md", "x");
    std::os::unix::fs::symlink("/etc/hostname", r.root.join("notes.md")).unwrap();
    let m = migrate::plan(&r.root);
    let got: Vec<_> = m.sources.iter().map(|s| (s.path.as_str(), s.kind, s.tracked)).collect();
    assert_eq!(
        got,
        [
            ("CHANGELOG.md", "log", true),
            ("CLAUDE.md", "knowledge", true),
            ("Makefile", "commands", true),
            ("ROADMAP.md", "plan", true),
            ("TODO", "plan", true),
            ("plan-v2.md", "plan", true),
            (".agent/MEMORY.md", "knowledge", false),
            (".cursor/rules/a.mdc", "knowledge", true),
            ("docs/ROADMAP.md", "plan", true),
        ]
    );
    assert!(m.prompt.contains("- `.agent/MEMORY.md` (knowledge for agents, not in git)"));
    assert!(m.prompt.contains("docs/history/<original date>") && !m.prompt.contains("{{"));

    // What is already in the standard structure is not offered again.
    let n = Repo::new();
    n.write("ROADMAP.md", "## M1: A\n- [ ] R1: B\n").write("CLAUDE.md", "@AGENTS.md\n").write("AGENTS.md", "x");
    assert!(migrate::find(&n.root).is_empty());
}

#[test]
fn instructions_change_only_their_lines() {
    let r = Repo::new();
    let get = || instructions::load(&r.root).unwrap().rules;
    let edit = |a: Option<&str>, b: Option<&str>| instructions::edit(&r.root, a, b);
    edit(None, Some("First")).unwrap();
    assert_eq!(get(), ["First"]);

    // A new section goes before the part about vibedeck.
    let old = "# A\n\ntext\n\n## Working with vibedeck\n\n- **Commands:** x\n";
    r.write("AGENTS.md", old);
    edit(None, Some("One\n\n  more")).unwrap();
    edit(None, Some("- dash")).unwrap();
    let t = r.read("AGENTS.md");
    assert!(t.starts_with("# A\n\ntext\n\n## Instructions\n\nRules"), "{t}");
    assert!(t.ends_with("\n\n- One\n    more\n- - dash\n\n## Working with vibedeck\n\n- **Commands:** x\n"), "{t}");
    assert_eq!(get(), ["One\n  more", "- dash"]);
    assert!(edit(None, Some("- dash")).is_err(), "no duplicates");
    assert!(edit(None, Some(" \n")).is_err());
    assert!(edit(Some("gone"), Some("x")).is_err());
    edit(Some("One\n  more"), Some("Two")).unwrap();
    edit(Some("- dash"), None).unwrap();
    assert_eq!(get(), ["Two"]);

    // Headings in code blocks, other text and the next section stay.
    let text = "## Instructions\nintro\n\n- a\n\nbetween\n\n- b\n```\n## Not a heading\n```\n## Next\n- c\n";
    r.write("AGENTS.md", text);
    assert_eq!(get(), ["a", "b"]);
    edit(Some("a"), None).unwrap();
    edit(None, Some("d")).unwrap();
    assert_eq!(
        r.read("AGENTS.md"),
        "## Instructions\nintro\n\n\nbetween\n\n- b\n- d\n```\n## Not a heading\n```\n## Next\n- c\n"
    );
    r.write("AGENTS.md", "## Instructions\n\n## Next\n");
    edit(None, Some("a")).unwrap();
    assert_eq!(r.read("AGENTS.md"), "## Instructions\n\n- a\n\n## Next\n");

    let base = r.read("AGENTS.md");
    instructions::save(&r.root, &base, "new\n").unwrap();
    assert!(instructions::save(&r.root, &base, "lost").is_err());
    assert_eq!(r.read("AGENTS.md"), "new\n");
    std::fs::remove_file(r.root.join("AGENTS.md")).unwrap();
    std::os::unix::fs::symlink("/etc/hostname", r.root.join("AGENTS.md")).unwrap();
    assert!(edit(None, Some("x")).is_err(), "never through a symbolic link");
}
