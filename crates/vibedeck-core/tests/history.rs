mod common;
use common::*;
use vibedeck_core::{config::Config, git::git, secrets};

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
