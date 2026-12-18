//! The `vibedeck` command for git hooks, agents and scripts.

use std::io::Read;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand};
use vibedeck_core::roadmap::{self, Roadmap, State};
use vibedeck_core::{db, git, hashes, history, project, rewrite, secrets};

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
    /// Add an item to the roadmap and print its id
    Add {
        title: String,
        /// Number or title, e.g. M2. Default: the first unfinished one
        #[arg(long)]
        milestone: Option<String>,
        /// Start to work on it as well
        #[arg(long)]
        start: bool,
    },
    /// Mark roadmap items as in progress, and show in the app that this agent works on them
    Start {
        #[arg(required = true)]
        items: Vec<String>,
    },
    /// Remove a commit from a roadmap item
    Unlink { item: String, commit: String },
    /// Print the roadmap
    Roadmap {
        /// Give every item without an id the next free one
        #[arg(long)]
        assign_ids: bool,
    },
    /// Update references to rewritten commits in all files, from lines with old and new hashes (used by the
    /// post-rewrite hook)
    Remap,
    /// Scan the whole git history for secrets, email addresses and home directory paths
    Scan {
        #[arg(long)]
        json: bool,
        /// Leave out remote branches, which change only with a push
        #[arg(long)]
        local: bool,
    },
    /// Replace values that the scan found in every commit of all local branches and tags
    ///
    /// Commits change only where they have to. References to rewritten commits are updated in files,
    /// messages, tags and notes. Without --apply this is a preview.
    Rewrite {
        /// Id of a value from `vibedeck scan`, and the text to put there
        #[arg(long = "replace", value_name = "ID=TEXT", required = true)]
        replace: Vec<String>,
        /// Do not update references to rewritten commits
        #[arg(long)]
        keep_references: bool,
        /// Save a backup and change the history
        #[arg(long)]
        apply: bool,
    },
    /// Check that the project follows the standard structure
    Check,
    /// Entries with text and screenshots about finished work
    #[command(alias = "progress")]
    History {
        #[command(subcommand)]
        command: HistoryCommand,
    },
}

#[derive(Subcommand)]
enum HistoryCommand {
    /// Add an entry, with images copied into it
    Add {
        title: String,
        #[arg(long, default_value = "")]
        text: String,
        /// Roadmap item, e.g. R1. Repeat it for items that belong together. Their linked commits are added too
        #[arg(long = "item", value_delimiter = ',')]
        items: Vec<String>,
        /// Another commit. Default: the last one, if the items have none
        #[arg(long = "commit", value_delimiter = ',')]
        commits: Vec<String>,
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

/// Mark items as in progress and note them in the run of the app that this command was called from.
fn start_items(root: &Path, items: &[String]) -> Result<()> {
    roadmap::update(root, |t| {
        items.iter().try_fold(t.to_string(), |t, i| roadmap::set_item(&t, i, Some(State::Doing), None))
    })?;
    let dir = db::data_dir();
    let Some(id) = std::env::var("VIBEDECK_RUN").ok().filter(|_| dir.join("vibedeck.db").is_file()) else {
        return Ok(());
    };
    let db = db::Db::open(&dir)?;
    // The agent may have moved on to another repository, whose ids mean something else. A worktree is fine.
    let common = git::git(root, &["rev-parse", "--path-format=absolute", "--git-common-dir"])?;
    if db.run(&id)?.is_some_and(|r| Path::new(common.trim_end()).parent() == Some(Path::new(&r.project))) {
        for i in items {
            db.add_run_item(&id, i)?;
        }
    }
    Ok(())
}

/// Update references to rewritten commits in the files of the project and in the app's own data.
fn update_references(root: &Path, pairs: &[(String, String)]) -> Result<Vec<String>> {
    let files = hashes::update_files(root, pairs)?;
    let dir = db::data_dir();
    if !pairs.is_empty() && dir.join("vibedeck.db").is_file() {
        db::Db::open(&dir)?.remap(&root.to_string_lossy(), pairs)?;
    }
    Ok(files)
}

fn print_rewrite(s: &rewrite::Summary, apply: bool) {
    let list = |title: &str, items: &mut dyn Iterator<Item = &String>| {
        let items: Vec<_> = items.collect();
        if !items.is_empty() {
            println!("{title}:");
            items.iter().for_each(|i| println!("  {i}"));
        }
    };
    println!(
        "{} of {} commits get a new hash, {} of them because their own content changes.",
        s.changed, s.commits, s.edited
    );
    list("Values replaced in", &mut s.files.iter());
    list("References to commits updated in", &mut s.reference_files.iter());
    list("Branches and tags that move", &mut s.refs.iter());
    list("NOT updated, these files refer to a later commit in some versions", &mut s.pending.iter());
    list("NOT changed, these binary files contain a value", &mut s.binary.iter());
    list("NOT found, so not replaced", &mut s.unused.iter());
    if s.signatures > 0 {
        println!("{} signatures are dropped, because they do not fit the new content.", s.signatures);
    }
    match (&s.backup, &s.map) {
        (Some(backup), Some(map)) => {
            println!("The history was rewritten. Nothing was pushed.");
            println!("Backup with the old history, including the values: {}", backup.display());
            println!("Old and new hashes: {}", map.display());
        }
        _ if apply => println!("Nothing had to be changed."),
        _ => println!("This was a preview. Run it again with --apply to change the history."),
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
        Command::Add { title, milestone, start } => {
            let mut id = String::new();
            roadmap::update(&root, |t| {
                let t = match Roadmap::parse(t).milestones.is_empty() && milestone.is_none() {
                    true => roadmap::add_milestone(t, "First version", None)?,
                    false => t.to_string(),
                };
                let (t, new) = roadmap::add_item(&t, roadmap::find_milestone(&t, milestone.as_deref())?, &title)?;
                id = new;
                Ok(t)
            })?;
            println!("{id}");
            if start {
                start_items(&root, &[id])?;
            }
        }
        Command::Start { items } => start_items(&root, &items)?,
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
            update_references(&root, &pairs)?;
        }
        Command::Scan { json, local } => {
            let r = if local { secrets::scan_local(&root) } else { secrets::scan_history(&root) }?;
            if json {
                println!("{}", serde_json::to_string_pretty(&r)?);
            } else {
                for f in &r.findings {
                    let place = if f.file.is_empty() { f.place.clone() } else { format!("{}:{}", f.file, f.line) };
                    println!(
                        "{}  {:<6} {:<28} {}  {place}  {} ({}x)",
                        f.id, f.kind, f.rule, f.commit, f.value, f.count
                    );
                }
                println!("{} findings in {} commits", r.findings.len(), r.commits);
            }
            return Ok(i32::from(!r.findings.is_empty()));
        }
        Command::Rewrite { replace, keep_references, apply } => {
            let replace = replace
                .iter()
                .map(|r| r.split_once('=').map(|(id, text)| (id.into(), text.into())))
                .collect::<Option<Vec<_>>>()
                .context("--replace needs the form ID=TEXT")?;
            let s = rewrite::run(&root, &rewrite::Options { replace, references: !keep_references, apply })?;
            print_rewrite(&s, apply);
            if s.backup.is_some() && !keep_references {
                // Files outside of git's history, and references that were not known in time.
                for f in update_references(&root, &s.pairs)? {
                    println!("Updated references in {f}. This change is not committed.");
                }
            }
            return Ok(i32::from(!s.unused.is_empty() || !s.binary.is_empty()));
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
        Command::History { command: HistoryCommand::Add { title, text, items, commits, images } } => {
            let new = history::New { title: &title, text: &text, items: &items, commits: &commits, images: &images };
            println!("{}", history::add(&root, &new)?);
        }
        Command::History { command: HistoryCommand::List } => {
            for e in history::list(&root) {
                println!("{:<16}  {}  ({} images)", e.date, e.title, e.images.len());
            }
        }
    }
    Ok(0)
}
