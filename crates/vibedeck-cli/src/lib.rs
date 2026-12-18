//! The `vibedeck` command for git hooks, agents and scripts.

use std::io::Read;
use std::path::{Path, PathBuf};

use anyhow::{Result, bail};
use clap::{Parser, Subcommand};
use vibedeck_core::roadmap::{self, Roadmap, State};
use vibedeck_core::{git, progress, project, secrets};

#[derive(Parser)]
#[command(name = "vibedeck", version, about = "Manage agent-driven projects. Without a command, the app opens.")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Link commits to a roadmap item: `vibedeck link R1` links the last commit
    Link {
        item: String,
        #[arg(default_value = "HEAD")]
        commits: Vec<String>,
        /// Mark the item as done as well
        #[arg(long)]
        done: bool,
    },
    /// Remove a commit from a roadmap item
    Unlink { item: String, commit: String },
    /// Print the roadmap
    Roadmap {
        /// Give every item without an id the next free one
        #[arg(long)]
        assign_ids: bool,
    },
    /// Update rewritten commit hashes in the roadmap (used by the post-rewrite hook)
    Remap,
    /// Scan the whole git history for secrets, email addresses and home directory paths
    Scan {
        #[arg(long)]
        json: bool,
    },
    /// Check that the project follows the standard structure
    Check,
    /// Progress log
    Progress {
        #[command(subcommand)]
        command: ProgressCommand,
    },
}

#[derive(Subcommand)]
enum ProgressCommand {
    /// Add an entry, with images copied into it
    Add {
        title: String,
        #[arg(long, default_value = "")]
        text: String,
        /// Roadmap item, e.g. R1
        #[arg(long)]
        item: Option<String>,
        #[arg(long = "image")]
        images: Vec<PathBuf>,
    },
    /// List the entries, newest first
    List,
}

/// Run the command line and return the exit code.
pub fn main() -> i32 {
    match Cli::try_parse() {
        Ok(cli) => match run(cli.command) {
            Ok(code) => code,
            Err(e) => {
                eprintln!("vibedeck: {e:#}");
                1
            }
        },
        Err(e) => {
            let _ = e.print();
            e.exit_code()
        }
    }
}

fn run(command: Command) -> Result<i32> {
    let root = git::root(Path::new("."))?;
    match command {
        Command::Link { item, commits, done } => {
            let hashes = commits.iter().map(|c| git::short(&root, c)).collect::<Result<Vec<_>>>()?;
            roadmap::update(&root, |t| {
                let mut t = t.to_string();
                for h in &hashes {
                    t = roadmap::link(&t, &item, h)?;
                }
                if done { roadmap::set_item(&t, &item, Some(State::Done), None) } else { Ok(t) }
            })?;
            println!("{item}: linked {}. Commit ROADMAP.md with your next change.", hashes.join(", "));
        }
        Command::Unlink { item, commit } => {
            // The commit may no longer exist, then the hash is taken as written.
            let hash = git::short(&root, &commit).unwrap_or(commit);
            if hash.len() < 7 {
                bail!("the hash needs at least 7 characters");
            }
            roadmap::update(&root, |t| roadmap::unlink(t, &item, &hash))?;
        }
        Command::Roadmap { assign_ids } => {
            if assign_ids {
                roadmap::update(&root, |t| Ok(roadmap::assign_ids(t)))?;
            }
            let Some(map) = Roadmap::load(&root)? else { bail!("{} is missing", roadmap::FILE) };
            for m in &map.milestones {
                println!("{}{}", m.title, m.target.as_ref().map(|t| format!(" (target: {t})")).unwrap_or_default());
                for i in &m.items {
                    let mark = match i.state {
                        State::Open => ' ',
                        State::Doing => '~',
                        State::Done => 'x',
                    };
                    let id = i.id.as_deref().unwrap_or("-");
                    println!("{}  [{mark}] {id:<4} {} ({} commits)", "  ".repeat(i.depth), i.title, i.commits.len());
                }
            }
        }
        Command::Remap => {
            let mut input = String::new();
            std::io::stdin().read_to_string(&mut input)?;
            let pairs: Vec<(String, String)> = input
                .lines()
                .filter_map(|l| {
                    let mut f = l.split_whitespace();
                    Some((f.next()?.into(), f.next()?.into()))
                })
                .collect();
            if root.join(roadmap::FILE).is_file() {
                roadmap::update(&root, |t| Ok(roadmap::remap(t, &pairs)))?;
            }
        }
        Command::Scan { json } => {
            let r = secrets::scan_history(&root)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&r)?);
            } else {
                for f in &r.findings {
                    let place = if f.file.is_empty() { f.place.clone() } else { format!("{}:{}", f.file, f.line) };
                    println!("{:<6} {:<28} {}  {place}  {} ({}x)", f.kind, f.rule, f.commit, f.value, f.count);
                }
                println!("{} findings in {} commits", r.findings.len(), r.commits);
            }
            return Ok(i32::from(!r.findings.is_empty()));
        }
        Command::Check => {
            let checks = project::checks(&root);
            for c in &checks {
                println!(
                    "{} {}{}",
                    if c.ok { "ok     " } else { "MISSING" },
                    c.name,
                    if c.ok { "" } else { " - " }.to_string() + if c.ok { "" } else { c.hint }
                );
            }
            return Ok(i32::from(checks.iter().any(|c| !c.ok)));
        }
        Command::Progress { command: ProgressCommand::Add { title, text, item, images } } => {
            if let Some(i) = &item
                && !Roadmap::load(&root)?.unwrap_or_default().items().any(|x| x.id.as_ref() == Some(i))
            {
                bail!("{} has no item {i}", roadmap::FILE);
            }
            let new = progress::New { title: &title, text: &text, item: item.as_deref(), images: &images };
            println!("{}", progress::add(&root, &new)?);
        }
        Command::Progress { command: ProgressCommand::List } => {
            for e in progress::list(&root) {
                println!("{}  {}  ({} images)", e.date, e.title, e.images.len());
            }
        }
    }
    Ok(0)
}
