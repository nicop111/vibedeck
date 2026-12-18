//! Import copies of projects with every proposal accepted, then check that a second
//! import has nothing to do. It writes files: `cargo run --example import -- <copy>…`
use vibedeck_core::{migrate, project, scaffold};

fn main() -> anyhow::Result<()> {
    for p in std::env::args().skip(1) {
        let root = std::path::Path::new(&p);
        let plan = scaffold::plan(root, None)?;
        let accepted = plan.proposals.iter().map(|x| (x.path.clone(), x.diff.clone())).collect();
        let written = scaffold::apply(root, None, &accepted, plan.enable_hooks)?;
        println!("== {p}\n  wrote {written:?}");
        for x in scaffold::plan(root, None)?.proposals {
            println!("  STILL PROPOSED {}\n{}", x.path, x.diff);
        }
        for c in project::checks(root).iter().filter(|c| !c.ok) {
            println!("  MISSING {c:?}");
        }
        println!("PROMPT\n{}", migrate::plan(root).prompt);
    }
    Ok(())
}
