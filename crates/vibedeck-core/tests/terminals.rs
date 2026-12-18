#![cfg(target_os = "linux")]
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;
use vibedeck_core::{cmd::wait_until, db, term::*};

type Output = Arc<Mutex<Vec<u8>>>;

fn terminals() -> (Terminals, Output, mpsc::Receiver<Option<i32>>) {
    let out = Output::default();
    let (tx, rx) = mpsc::channel();
    let (o, tx) = (out.clone(), Mutex::new(tx));
    let t = Terminals::new(move |e| match e {
        Event::Output { data, offset, .. } => {
            let mut o = o.lock().unwrap();
            assert_eq!(offset, o.len() as u64, "offsets have no gaps");
            o.extend(data);
        }
        Event::Exit { code, .. } => tx.lock().unwrap().send(code).unwrap(),
    });
    (t, out, rx)
}

fn start(t: &Terminals, script: &str) {
    let argv = ["/bin/bash", "-c", script].map(String::from);
    t.start(&Start { id: "a", argv: &argv, dir: "/".as_ref(), env: &[("X", "env".into())], cols: 90, rows: 20 })
        .unwrap();
}

fn text(o: &Output) -> String {
    String::from_utf8_lossy(&o.lock().unwrap()).into()
}

#[test]
fn input_resize_and_exit() {
    let (t, out, exit) = terminals();
    start(&t, "echo $X $(stty size); read l; echo got $l; read m; stty size; read m; exit 3");
    assert!(wait_until(Duration::from_secs(5), || text(&out).contains("env 20 90")), "{}", text(&out));
    t.write("a", b"hello\n").unwrap();
    assert!(wait_until(Duration::from_secs(5), || text(&out).contains("got hello")));
    t.resize("a", 100, 30).unwrap();
    t.write("a", b"\n").unwrap();
    assert!(wait_until(Duration::from_secs(5), || text(&out).contains("30 100")), "{}", text(&out));
    let (snap, end) = t.snapshot("a").unwrap();
    assert_eq!(snap.len() as u64, end);
    t.write("a", b"\n").unwrap();
    assert_eq!(exit.recv_timeout(Duration::from_secs(5)).unwrap(), Some(3));
    assert!(t.running().is_empty() && t.write("a", b"x").is_err());
}

#[test]
fn stopping_leaves_nothing_behind() {
    let (t, out, exit) = terminals();
    // One child ignores hangups, one runs in a session of its own.
    start(
        &t,
        "(trap '' HUP TERM; echo p=$BASHPID; while :; do sleep 0.2; done) & setsid bash -c 'echo p=$$; sleep 300' & sleep 0.3; echo ready; wait",
    );
    assert!(wait_until(Duration::from_secs(5), || text(&out).contains("ready")));
    let pids: Vec<String> = text(&out).lines().filter_map(|l| l.trim().strip_prefix("p=").map(Into::into)).collect();
    assert_eq!(pids.len(), 2);
    t.stop_all();
    exit.recv_timeout(Duration::from_secs(5)).unwrap();
    let gone = |p: &String| {
        std::fs::read_to_string(format!("/proc/{p}/stat")).is_ok_and(|s| !s.contains(") Z ")).then_some(()).is_none()
    };
    assert!(wait_until(Duration::from_secs(2), || pids.iter().all(gone)), "{pids:?}");
}

#[test]
fn missing_program() {
    let (t, _, _) = terminals();
    let argv = ["no-such-agent".to_string()];
    assert!(t.start(&Start { id: "a", argv: &argv, dir: "/".as_ref(), env: &[], cols: 80, rows: 24 }).is_err());
}

#[test]
fn database() {
    let d = tempfile::tempdir().unwrap();
    let db = db::Db::open(d.path()).unwrap();
    let p = db.add_project(d.path()).unwrap();
    db.add_project(d.path()).unwrap();
    assert_eq!(db.projects().unwrap(), std::slice::from_ref(&p));
    for id in ["1", "2"] {
        db.add_run(&db::Run {
            id: id.into(),
            project: p.clone(),
            kind: "agent".into(),
            started: 5,
            ..Default::default()
        })
        .unwrap();
    }
    for item in ["R1", "R12", "R1", "R2"] {
        db.add_run_item("1", item).unwrap();
    }
    assert_eq!(db.run("1").unwrap().unwrap().items, ["R1", "R12", "R2"]);
    assert!(db.run("2").unwrap().unwrap().items.is_empty());
    db.end_run("1", Some(0)).unwrap();
    db.delete_run("2").unwrap();
    db.close_stale_runs().unwrap();
    let runs = db.runs(&p, "agent", 10).unwrap();
    assert_eq!(runs.iter().map(|r| (r.id.as_str(), r.exit_code)).collect::<Vec<_>>(), [("2", None), ("1", Some(0))]);
    assert!(db.runs("", "build", 10).unwrap().is_empty());
    let mut pre =
        db::Preset { id: 0, name: "Review".into(), agent: "claude".into(), args: "".into(), prompt: "p".into() };
    db.save_preset(&pre).unwrap();
    pre.id = db.presets().unwrap()[0].id;
    pre.name = "R2".into();
    db.save_preset(&pre).unwrap();
    assert_eq!(db.presets().unwrap().len(), 1);
    db.delete_preset(pre.id).unwrap();
    let full = |s: &str| s.repeat(40 / s.len());
    db.add_coverage(&p, &db::Point { time: 1, commit: full("12345")[..7].into(), covered: 1, total: 2 }).unwrap();
    db.remap("/other", &[(full("12345"), full("c"))]).unwrap();
    assert_eq!(db.coverage(&p, 9).unwrap()[0].commit, "1234512");
    db.remap(&p, &[(full("12345"), full("c"))]).unwrap();
    assert_eq!(db.coverage(&p, 9).unwrap()[0].commit, "ccccccc");
    db.remove_project(&p).unwrap();
    assert!(!db.has_project(&p));
    assert!(db.runs("", "", 10).unwrap().is_empty());
    db.add_project(std::path::Path::new(&p)).unwrap();
    assert_eq!(db.runs("", "", 10).unwrap().len(), 2, "the sessions are back");
}
