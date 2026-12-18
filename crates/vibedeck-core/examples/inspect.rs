//! Read-only report about projects: `cargo run --example inspect -- <folder>…`
use vibedeck_core::{disk, project, scaffold};

fn main() {
    for p in std::env::args().skip(1) {
        let root = std::path::Path::new(&p);
        let s = project::summary(root);
        println!("== {} {:?} items {}/{}", s.name, s.technologies, s.done, s.items);
        match disk::usage(root) {
            Ok(u) => {
                println!(
                    "  total {} source {} git {} build {} deps {} other {}",
                    u.total, u.source, u.git, u.build, u.dependencies, u.other
                );
                for a in u.artifacts.iter().take(6) {
                    println!("  artifact {} {} {}", a.path, a.size, a.blocked.as_deref().unwrap_or(""));
                }
                for a in u.others.iter().take(4) {
                    println!("  other {} {}", a.path, a.size);
                }
            }
            Err(e) => println!("  {e}"),
        }
        match scaffold::plan(root, None) {
            Ok(p) => {
                println!("  recipes {:?}", p.config.recipes);
                for x in &p.proposals {
                    println!("  {} {} - {}", if x.exists { "extend" } else { "new   " }, x.path, x.reason);
                }
                for n in &p.notices {
                    println!("  note: {n}");
                }
            }
            Err(e) => println!("  {e}"),
        }
    }
}
