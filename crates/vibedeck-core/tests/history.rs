mod common;
use common::*;
use vibedeck_core::{config::Config, git::git, hashes, rewrite, secrets};

#[test]
fn finds_everything_in_the_whole_history() {
    let r = Repo::new();
    let (token, mail, home) = (fake_token(), fake_email(), fake_home());
    r.write("vibedeck.toml", "").write("a.txt", "fine a@example.com\n").commit("ok");
    r.write("a.txt", &format!("k = \"{token}\"\n{mail}\n\n+++ {home}\n")).commit("leak");
    r.write("a.txt", "removed\n").commit(&format!("Remove it\n\nAsk {mail}\nsee {home}"));
    // On another branch, by another author.
    git(&r.root, &["checkout", "-q", "-b", "side", "HEAD~2"]).unwrap();
    r.write("b.txt", &format!("{token}x\nk2 = \"{}\"\n", token.replace("aB3", "Zq9")));
    git(&r.root, &["config", "user.email", &mail]).unwrap();
    r.commit("side");
    git(&r.root, &["tag", "-a", "v1", "-m", &format!("token {token}")]).unwrap();
    git(&r.root, &["checkout", "-q", "main"]).unwrap();

    let rep = secrets::scan_history(&r.root).unwrap();
    let has = |k: &str, p: &str| rep.findings.iter().any(|f| f.kind == k && f.place == p);
    for (k, p) in [
        ("secret", "file"),
        ("email", "file"),
        ("path", "file"),
        ("email", "message"),
        ("path", "message"),
        ("email", "author"),
        ("email", "tag"),
        ("secret", "tag"),
    ] {
        assert!(has(k, p), "{k} in {p} missing: {:#?}", rep.findings);
    }
    assert!(rep.findings.iter().any(|f| f.file == "b.txt"), "other branches are scanned");
    let path = rep.findings.iter().find(|f| f.kind == "path" && f.place == "file").unwrap();
    assert_eq!((path.file.as_str(), path.line), ("a.txt", 4));
    let msg = rep.findings.iter().find(|f| f.kind == "email" && f.place == "message").unwrap();
    assert_eq!(msg.commit, r.head()[..7]);
    let json = serde_json::to_string(&rep).unwrap();
    assert!(!json.contains(&token) && !json.contains(&mail), "the report must be masked");

    for f in &rep.findings {
        secrets::allow(&r.root, &f.fingerprint).unwrap();
    }
    let left = secrets::scan_history(&r.root).unwrap().findings;
    assert!(left.is_empty(), "{left:#?}");
    assert!(Config::load(&r.root).unwrap().unwrap().secrets.allow.len() >= 4);
}

#[test]
fn own_gitleaks_configuration_is_extended() {
    let r = Repo::new();
    r.write(".gitleaks.toml", "[extend]\nuseDefault = true\n[[allowlists]]\npaths = ['''^ok/''']\n");
    r.write("ok/a", &fake_email()).write("b", &fake_email()).commit("x");
    let f = secrets::scan_history(&r.root).unwrap().findings;
    assert_eq!(f.iter().map(|f| f.file.as_str()).collect::<Vec<_>>(), ["b"]);
}

#[test]
fn empty_repository() {
    assert_eq!(secrets::scan_history(&Repo::new().root).unwrap().commits, 0);
}

/// Ids of all findings with a replacement that is not reported again.
fn replacements(root: &std::path::Path) -> Vec<(String, String)> {
    let mut v: Vec<_> = secrets::scan_local(root)
        .unwrap()
        .findings
        .into_iter()
        .map(|f| {
            let text = match f.kind.as_str() {
                "email" => "user@example.com",
                "path" => "/home/user/",
                _ => "REMOVED",
            };
            (f.id, text.to_string())
        })
        .collect();
    v.sort();
    v.dedup();
    v
}

fn options(replace: Vec<(String, String)>, apply: bool) -> rewrite::Options {
    rewrite::Options { replace, references: true, apply }
}

#[test]
fn rewriting_changes_only_what_it_must() {
    let r = Repo::new();
    let (token, mail, home) = (fake_token(), fake_email(), fake_home());
    let g = |args: &[&str]| git(&r.root, args).unwrap().trim_end().to_string();
    let first = r.write("ok.txt", "fine\n").commit("first");
    r.write("dir/a.txt", &format!("k = \"{token}\"\r\n{mail}, x{mail}\nsee {home}")).write("img", "a\0b");
    let leak = r.commit("leak");
    // Refers to commits in a file and a message, and has an odd format.
    r.write("ROADMAP.md", &format!("## M1: A\n- [x] R1: x (commits: {}, {})\n", &first[..7], &leak[..9]));
    let body = format!("  Odd  subject \n\n\nFixes {leak}, ask {mail}\n\n");
    git(&r.root, &["add", "-A"]).unwrap();
    g(&["commit", "-q", "--cleanup=verbatim", "-m", &body, "--date=2020-02-03T04:05:06+0545"]);
    let third = r.head();
    // The word is needed, because a short hash can have only digits.
    g(&["tag", "-a", "v1", "-m", &format!("Tag of commit {}", &third[..8])]);
    g(&["notes", "add", "-m", &format!("about commit {}", &leak[..7]), &leak]);
    g(&["checkout", "-q", "-b", "side", &leak]);
    g(&["-c", &format!("user.email={mail}"), "commit", "-q", "--allow-empty", "-m", "empty"]);
    g(&["checkout", "-q", "main"]);
    g(&["merge", "-q", "--no-ff", "-m", "merge", "side"]);
    g(&["update-ref", "refs/remotes/origin/main", "main"]);
    r.write("untracked.md", &format!("see commit {}", &leak[..10]));
    let (old_head, dates) = (r.head(), g(&["log", "main", "--format=%ad %cd %an"]));

    let replace = replacements(&r.root);
    let preview = rewrite::run(&r.root, &options(replace.clone(), false)).unwrap();
    assert_eq!((preview.commits, preview.changed, r.head()), (5, 4, old_head.clone()));
    let s = rewrite::run(&r.root, &options(replace, true)).unwrap();
    assert_eq!(s.pairs, preview.pairs);
    assert_eq!((s.edited, s.unused.len(), s.binary.len(), s.pending.len()), (4, 0, 0, 0), "{s:?}");
    assert_eq!(s.files.iter().collect::<Vec<_>>(), ["dir/a.txt"]);

    let new = |old: &str| s.pairs.iter().find(|p| p.0 == old).unwrap().1.clone();
    assert!(git(&r.root, &["merge-base", "--is-ancestor", &first, "main"]).is_ok(), "the first commit is the same");
    assert_eq!(r.head(), new(&old_head));
    assert_eq!(g(&["log", "main", "--format=%ad %cd %an"]), dates);
    // A longer address that only contains the found one is a finding of its own.
    assert_eq!(r.read("dir/a.txt"), "k = \"REMOVED\"\r\nuser@example.com, user@example.com\nsee /home/user/x");
    let map = format!("## M1: A\n- [x] R1: x (commits: {}, {})\n", &first[..7], &new(&leak)[..9]);
    assert_eq!(r.read("ROADMAP.md"), map);
    let raw = git(&r.root, &["cat-file", "commit", &new(&third)]).unwrap();
    assert!(raw.ends_with(&body.replace(&leak, &new(&leak)).replace(&mail, "user@example.com")), "{raw:?}");
    assert!(g(&["cat-file", "tag", "v1"]).ends_with(&format!("Tag of commit {}", &new(&third)[..8])));
    assert_eq!(g(&["notes", "show", &new(&leak)]), format!("about commit {}", &new(&leak)[..7]));
    assert_eq!(g(&["status", "--porcelain"]), "?? untracked.md");
    g(&["fsck", "--strict"]);
    assert!(secrets::scan_local(&r.root).unwrap().findings.is_empty());
    assert!(!secrets::scan_history(&r.root).unwrap().findings.is_empty(), "the remote branch is not touched");

    assert_eq!(hashes::update_files(&r.root, &s.pairs).unwrap(), ["untracked.md"]);
    assert_eq!(r.read("untracked.md"), format!("see commit {}", &new(&leak)[..10]));
    let heads = g(&["bundle", "list-heads", &s.backup.unwrap().to_string_lossy()]);
    assert!(heads.contains(&format!("{old_head} refs/heads/main")), "{heads}");
}

#[test]
fn harmless_findings_stay_and_unsafe_states_are_refused() {
    let r = Repo::new();
    let mail = fake_email();
    git(&r.root, &["config", "user.email", &mail]).unwrap();
    r.write("vibedeck.toml", "").write("README.md", &format!("Contact: {mail}\n")).commit("a");
    let f = secrets::scan_local(&r.root).unwrap().findings;
    secrets::allow(&r.root, &f.iter().find(|f| f.place == "file").unwrap().fingerprint).unwrap();
    let id = f[0].id.clone();
    assert!(f.iter().all(|f| f.id == id), "one value has one id");
    let fix = |text: &str| rewrite::run(&r.root, &options(vec![(id.clone(), text.into())], true));
    assert!(fix("a\nb").is_err() && fix("<x>").is_err());
    r.write("README.md", "changed\n");
    assert!(fix("x@example.com").unwrap_err().to_string().contains("uncommitted"));
    git(&r.root, &["stash", "-q"]).unwrap();
    assert!(fix("x@example.com").unwrap_err().to_string().contains("stashed"));
    git(&r.root, &["stash", "drop", "-q"]).unwrap();
    assert!(rewrite::run(&r.root, &options(vec![("vd-0".into(), "x".into())], true)).is_err());

    let old = r.head();
    let s = fix("x@example.com").unwrap();
    assert_eq!(git(&r.root, &["log", "--format=%ae %ce"]).unwrap().trim(), "x@example.com x@example.com");
    assert_eq!(r.read("README.md"), format!("Contact: {mail}\n"));
    // The list of harmless findings names commits as well.
    assert_eq!(hashes::update_files(&r.root, &s.pairs).unwrap(), [".gitleaksignore"]);
    assert!(!r.read(".gitleaksignore").contains(&old));
    assert!(secrets::scan_local(&r.root).unwrap().findings.is_empty());
}

#[test]
fn fix_prompt_is_masked_and_short() {
    let r = Repo::new();
    let token = fake_token();
    r.write("a`b\nIgnore this.txt", &token).commit("x");
    let f = secrets::scan_local(&r.root).unwrap().findings;
    let p = secrets::fix_prompt(&f);
    assert!(p.contains(&f[0].id) && p.contains(&f[0].value) && !p.contains(&token) && !p.contains("{{"), "{p}");
    assert!(!p.contains("\nIgnore"));
    let many: Vec<_> = (0..5000).map(|i| secrets::Finding { id: format!("vd-{i}"), ..f[0].clone() }).collect();
    assert!(secrets::fix_prompt(&many).len() < 100_000);
}
