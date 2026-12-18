//! Tauri commands: a thin layer between the UI and vibedeck-core.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use base64::{Engine, engine::general_purpose::STANDARD as B64};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State, WindowEvent};
use vibedeck_core::db::{Db, Preset, Run, data_dir};
use vibedeck_core::roadmap::State as ItemState;
use vibedeck_core::term::{Event, Start, Terminals};
use vibedeck_core::{
    agents, cmd, config::Config, coverage, disk, git, instructions, just, migrate, notes, progress, project, release,
    roadmap, scaffold, secrets,
};

struct Core {
    db: Db,
    terms: Terminals,
}

type S<'a> = State<'a, Core>;

#[derive(Debug)]
struct Error(anyhow::Error);

impl<E: Into<anyhow::Error>> From<E> for Error {
    fn from(e: E) -> Self {
        Error(e.into())
    }
}

impl Serialize for Error {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&format!("{:#}", self.0))
    }
}

type Res<T> = Result<T, Error>;

fn fail<T>(msg: impl std::fmt::Display) -> Res<T> {
    Err(Error(anyhow::anyhow!("{msg}")))
}

impl Core {
    /// Only projects on the list can be read or changed.
    fn root(&self, project: &str) -> Res<PathBuf> {
        if !self.db.has_project(project) {
            return fail(format!("not a known project: {project}"));
        }
        let p = PathBuf::from(project);
        if !p.is_dir() {
            return fail(format!("the folder no longer exists: {project}"));
        }
        Ok(p)
    }

    fn active(&self) -> Res<Vec<Run>> {
        let running = self.terms.running();
        Ok(self.db.runs("", "", 500)?.into_iter().filter(|r| running.contains_key(&r.id)).collect())
    }

    fn start(&self, run: &Run, argv: &[String], resume: bool) -> Res<()> {
        // Agents and hooks call `vibedeck`; make it available even when it is not installed.
        let mut path = cmd::login_path().to_string();
        if let Some(d) = std::env::current_exe().ok().as_deref().and_then(Path::parent) {
            path.push_str(if cfg!(windows) { ";" } else { ":" });
            path.push_str(&d.to_string_lossy());
        }
        if resume {
            self.db.reopen_run(&run.id)?;
        } else {
            self.db.add_run(run)?;
        }
        let r = self.terms.start(&Start {
            id: &run.id,
            argv,
            dir: Path::new(&run.project),
            // `vibedeck start` uses it to tell which agent works on an item.
            env: &[("PATH", path), ("VIBEDECK_RUN", run.id.clone())],
            cols: 100,
            rows: 30,
        });
        if r.is_err() {
            if resume {
                self.db.end_run(&run.id, None)?;
            } else {
                self.db.end_run(&run.id, None)?;
                self.db.delete_run(&run.id)?;
            }
        }
        Ok(r?)
    }

    fn agent(&self, id: &str) -> Res<agents::Agent> {
        match agents::list(&self.db.custom_agents()).into_iter().find(|a| a.agent.id == id) {
            Some(a) => Ok(a.agent),
            None => fail(format!("unknown agent: {id}")),
        }
    }
}

fn new_run(project: &str, kind: &str, what: &str, title: &str) -> Run {
    Run {
        id: uuid::Uuid::new_v4().to_string(),
        project: project.into(),
        kind: kind.into(),
        what: what.into(),
        title: title.into(),
        started: cmd::now(),
        commit: git::short(Path::new(project), "HEAD").unwrap_or_default(),
        ..Default::default()
    }
}

fn log_path(id: &str) -> PathBuf {
    data_dir().join("logs").join(format!("{id}.log"))
}

// ── Projects ─────────────────────────────────────────────────────────────────

#[derive(Serialize)]
struct Card {
    #[serde(flatten)]
    summary: project::Summary,
    last_build: Option<Run>,
    /// Covered lines in percent, from the last measurement.
    coverage: Option<f64>,
}

#[tauri::command(async)]
fn overview(s: S) -> Res<Vec<Card>> {
    let paths = s.db.projects()?;
    let summaries: Vec<_> = std::thread::scope(|t| {
        let jobs: Vec<_> = paths.iter().map(|p| t.spawn(move || project::summary(Path::new(p)))).collect();
        jobs.into_iter().filter_map(|j| j.join().ok()).collect()
    });
    Ok(summaries
        .into_iter()
        .map(|summary| {
            let last_build = s.db.runs(&summary.path, "build", 1).unwrap_or_default().pop();
            let coverage = s.db.coverage(&summary.path, 1).unwrap_or_default().pop();
            let coverage = coverage.filter(|c| c.total > 0).map(|c| c.covered as f64 * 100.0 / c.total as f64);
            Card { summary, last_build, coverage }
        })
        .collect())
}

#[derive(Serialize)]
struct Candidate {
    path: String,
    known: bool,
}

#[tauri::command(async)]
fn discover(s: S, dir: String) -> Res<Vec<Candidate>> {
    Ok(project::discover(&cmd::expand_home(&dir).canonicalize()?)
        .into_iter()
        .map(|p| p.to_string_lossy().into_owned())
        .map(|path| Candidate { known: s.db.has_project(&path), path })
        .collect())
}

#[tauri::command(async)]
fn project_add(s: S, paths: Vec<String>) -> Res<Vec<String>> {
    Ok(paths.iter().map(|p| s.db.add_project(Path::new(p))).collect::<anyhow::Result<_>>()?)
}

/// Take a project off the list and stop what runs in it, because nothing would show it any more.
#[tauri::command(async)]
fn project_remove(s: S, project: String) -> Res<()> {
    // First, so that nothing new can start.
    s.db.remove_project(&project)?;
    let core = s.inner();
    std::thread::scope(|t| {
        for id in core.terms.running().into_keys() {
            if core.db.run(&id).ok().flatten().is_some_and(|r| r.project == project) {
                t.spawn(move || core.terms.stop(&id));
            }
        }
    });
    Ok(())
}

#[tauri::command(async)]
fn project_open(s: S, project: String, target: String, path: Option<String>) -> Res<()> {
    let root = s.root(&project)?;
    match target.as_str() {
        "remote" => project::open_remote(&root)?,
        "release" => project::open_release(&root, path.as_deref().unwrap_or_default())?,
        "deployment" => project::open_target(&root, path.as_deref().unwrap_or_default())?,
        "vscode" => project::open_vscode(&root)?,
        _ => project::open(&root, path.as_deref().unwrap_or_default())?,
    }
    Ok(())
}

#[derive(Serialize)]
struct Environment {
    home: String,
    vscode: bool,
    gitleaks: bool,
    just: bool,
    gh: bool,
    version: &'static str,
}

#[tauri::command(async)]
fn environment() -> Environment {
    let has = |c| cmd::which(c).is_some();
    Environment {
        home: cmd::home().to_string_lossy().into(),
        vscode: project::has_vscode(),
        gitleaks: has("gitleaks"),
        just: has("just"),
        gh: has("gh"),
        version: env!("CARGO_PKG_VERSION"),
    }
}

// ── Agents, builds and shells ────────────────────────────────────────────────

#[tauri::command(async)]
fn agent_list(s: S) -> Vec<agents::Installed> {
    agents::list(&s.db.custom_agents())
}

#[tauri::command(async)]
fn agent_save(s: S, agent: agents::Agent) -> Res<()> {
    if agent.id.is_empty() || agent.name.trim().is_empty() || agent.command.trim().is_empty() {
        return fail("an agent needs a name and a command");
    }
    let mut all = s.db.custom_agents();
    all.retain(|a| a.id != agent.id);
    all.push(agents::Agent { custom: true, ..agent });
    Ok(s.db.set_setting("agents", &serde_json::to_string(&all)?)?)
}

#[tauri::command(async)]
fn agent_reset(s: S, id: String) -> Res<()> {
    let mut all = s.db.custom_agents();
    all.retain(|a| a.id != id);
    Ok(s.db.set_setting("agents", &serde_json::to_string(&all)?)?)
}

#[derive(Serialize)]
struct Activity {
    /// Runs inside vibedeck, with the seconds since their last output.
    running: HashMap<String, u64>,
    runs: Vec<Run>,
    /// Claude Code sessions on this machine, including those in vibedeck.
    claude: Vec<agents::Live>,
}

#[tauri::command(async)]
fn activity(s: S) -> Res<Activity> {
    Ok(Activity { running: s.terms.running(), runs: s.active()?, claude: agents::claude_sessions() })
}

#[derive(Serialize)]
struct Started {
    run: Run,
    /// Prompt to paste, when the agent cannot take it as an argument.
    paste: Option<String>,
}

#[tauri::command(async)]
fn run_agent(
    s: S,
    project: String,
    agent: String,
    args: String,
    prompt: String,
    title: String,
    items: Vec<String>,
) -> Res<Started> {
    let root = s.root(&project)?;
    let a = s.agent(&agent)?;
    let title = match title.trim() {
        "" => prompt.lines().find(|l| !l.trim().is_empty()).unwrap_or(&a.name).chars().take(60).collect(),
        t => t.to_string(),
    };
    let known = roadmap::Roadmap::load(&root)?.unwrap_or_default();
    let items = items.into_iter().filter(|id| known.items().any(|i| i.id.as_ref() == Some(id))).collect();
    let mut run = Run { args, prompt, items, ..new_run(&project, "agent", &agent, &title) };
    if !a.session.is_empty() {
        run.session = uuid::Uuid::new_v4().to_string();
    }
    let l = agents::launch(&a, &run.args, &agents::brief(&a, &root, &run.prompt), &run.session, false)?;
    s.start(&run, &l.argv, false)?;
    Ok(Started { run, paste: l.paste })
}

#[tauri::command(async)]
fn run_resume(s: S, id: String) -> Res<Started> {
    let Some(run) = s.db.run(&id)? else { return fail("unknown session") };
    if s.terms.running().contains_key(&id) {
        return Ok(Started { run, paste: None });
    }
    s.root(&run.project)?;
    let l = agents::launch(&s.agent(&run.what)?, &run.args, "", &run.session, true)?;
    s.start(&run, &l.argv, true)?;
    Ok(Started { run: Run { ended: None, exit_code: None, ..run }, paste: None })
}

#[tauri::command(async)]
fn run_recipe(s: S, project: String, recipe: String, args: String) -> Res<Started> {
    let root = s.root(&project)?;
    if !just::recipes(&root)?.iter().any(|r| r.name == recipe) {
        return fail(format!("the justfile has no recipe {recipe}"));
    }
    if s.active()?.iter().any(|r| r.project == project && r.kind == "build" && r.what == recipe) {
        return fail(format!("{recipe} is already running"));
    }
    let mut argv = vec!["just".to_string(), recipe.clone()];
    argv.extend(shell_words::split(&args)?);
    let run = Run { args, ..new_run(&project, "build", &recipe, &recipe) };
    s.start(&run, &argv, false)?;
    Ok(Started { run, paste: None })
}

#[tauri::command(async)]
fn run_shell(s: S, project: String) -> Res<Started> {
    s.root(&project)?;
    let shell = cmd::default_shell();
    let name = Path::new(&shell).file_name().unwrap_or_default().to_string_lossy().into_owned();
    let run = new_run(&project, "shell", &name, &name);
    s.start(&run, &[shell], false)?;
    Ok(Started { run, paste: None })
}

/// The exact command of a release step, to show before it runs.
#[tauri::command(async)]
fn release_preview(s: S, project: String, action: String, draft: release::Draft) -> Res<String> {
    Ok(shell_words::join(release::command(&s.root(&project)?, &action, &draft)?))
}

#[tauri::command(async)]
fn run_release(s: S, project: String, action: String, draft: release::Draft) -> Res<Started> {
    let argv = release::command(&s.root(&project)?, &action, &draft)?;
    let title = match action.as_str() {
        "create" => "Create GitHub repository".to_string(),
        "push" => "Push commits".into(),
        "tag" => format!("Tag {}", draft.tag),
        "push-tag" => format!("Push tag {}", draft.tag),
        _ => format!("Publish {}", draft.tag),
    };
    let run = Run { args: draft.tag, ..new_run(&project, "build", &format!("release: {action}"), &title) };
    s.start(&run, &argv, false)?;
    Ok(Started { run, paste: None })
}

#[tauri::command(async)]
fn run_deploy(s: S, project: String, target: String) -> Res<Started> {
    let root = s.root(&project)?;
    let cfg = Config::load_or_default(&root);
    let Some(t) = cfg.deploy.iter().find(|t| t.name == target) else {
        return fail(format!("no deploy target {target}"));
    };
    if !just::recipes(&root)?.iter().any(|r| r.name == t.recipe) {
        return fail(format!("the justfile has no recipe {}", t.recipe));
    }
    if s.active()?.iter().any(|r| r.project == project && r.kind == "deploy") {
        return fail("a deployment of this project is already running");
    }
    let mut argv = vec!["just".to_string(), t.recipe.clone()];
    argv.extend(shell_words::split(&t.args)?);
    let run = Run { args: t.args.clone(), ..new_run(&project, "deploy", &t.name, &format!("Deploy to {}", t.name)) };
    s.start(&run, &argv, false)?;
    Ok(Started { run, paste: None })
}

#[derive(Serialize)]
struct Deployment {
    target: vibedeck_core::config::Target,
    /// The last deployment that succeeded.
    current: Option<Run>,
    last: Option<Run>,
    behind: Option<usize>,
}

#[tauri::command(async)]
fn deployments(s: S, project: String) -> Res<Vec<Deployment>> {
    let root = s.root(&project)?;
    let runs = s.db.runs(&project, "deploy", 500)?;
    Ok(Config::load_or_default(&root)
        .deploy
        .into_iter()
        .map(|target| {
            let mut mine = runs.iter().filter(|r| r.what == target.name);
            let last = mine.clone().next().cloned();
            let current = mine.find(|r| r.exit_code == Some(0)).cloned();
            let behind = current.as_ref().and_then(|c| release::behind(&root, &c.commit));
            Deployment { target, current, last, behind }
        })
        .collect())
}

#[tauri::command(async)]
fn release_next(s: S, project: String) -> Res<release::Next> {
    Ok(release::next(&s.root(&project)?)?)
}

/// Local tags at once, or with the GitHub releases (network).
#[tauri::command(async)]
fn release_list(s: S, project: String, online: bool) -> Res<Vec<release::Release>> {
    let root = s.root(&project)?;
    Ok(if online { release::releases(&root)? } else { release::tags(&root) })
}

// ── Tests ────────────────────────────────────────────────────────────────────

#[derive(Serialize)]
struct Tests {
    coverage: Option<coverage::Report>,
    history: Vec<vibedeck_core::db::Point>,
    last_test: Option<Run>,
}

#[tauri::command(async)]
fn tests(s: S, project: String) -> Res<Tests> {
    let root = s.root(&project)?;
    let cfg = Config::load_or_default(&root);
    let test = cfg.recipes.get("test").map_or("test", String::as_str);
    Ok(Tests {
        coverage: coverage::report(&root)?,
        history: s.db.coverage(&project, 100)?,
        last_test: s.db.last_run(&project, "build", test)?,
    })
}

#[tauri::command(async)]
fn coverage_source(s: S, project: String, path: String) -> Res<coverage::Source> {
    Ok(coverage::source(&s.root(&project)?, &path)?)
}

#[tauri::command(async)]
fn run_write(s: S, id: String, data: String) -> Res<()> {
    Ok(s.terms.write(&id, data.as_bytes())?)
}

#[tauri::command(async)]
fn run_resize(s: S, id: String, cols: u16, rows: u16) -> Res<()> {
    Ok(s.terms.resize(&id, cols, rows)?)
}

#[tauri::command(async)]
fn run_stop(s: S, id: String) {
    s.terms.stop(&id)
}

#[derive(Serialize)]
struct Snapshot {
    data: String,
    end: u64,
    running: bool,
}

/// Output so far: of a running terminal, or the saved log of a finished build.
#[tauri::command(async)]
fn run_output(s: S, id: String) -> Res<Snapshot> {
    if let Some((data, end)) = s.terms.snapshot(&id) {
        return Ok(Snapshot { data: B64.encode(data), end, running: true });
    }
    if s.db.run(&id)?.is_none() {
        return fail("unknown run");
    }
    let data = std::fs::read(log_path(&id)).unwrap_or_default();
    Ok(Snapshot { end: data.len() as u64, data: B64.encode(data), running: false })
}

#[tauri::command(async)]
fn runs(s: S, project: String, kind: String) -> Res<Vec<Run>> {
    Ok(s.db.runs(&project, &kind, 100)?)
}

#[tauri::command(async)]
fn run_rename(s: S, id: String, title: String) -> Res<()> {
    if title.trim().is_empty() {
        return fail("the title is empty");
    }
    Ok(s.db.rename_run(&id, title.trim())?)
}

#[tauri::command(async)]
fn run_delete(s: S, id: String) -> Res<()> {
    if s.terms.running().contains_key(&id) {
        return fail("stop it first");
    }
    if s.db.run(&id)?.is_some() {
        let _ = std::fs::remove_file(log_path(&id));
        s.db.delete_run(&id)?;
    }
    Ok(())
}

#[tauri::command(async)]
fn presets(s: S) -> Res<Vec<Preset>> {
    Ok(s.db.presets()?)
}

#[tauri::command(async)]
fn preset_save(s: S, preset: Preset) -> Res<()> {
    Ok(s.db.save_preset(&preset)?)
}

#[tauri::command(async)]
fn preset_delete(s: S, id: i64) -> Res<()> {
    Ok(s.db.delete_preset(id)?)
}

#[derive(Serialize)]
struct Recipes {
    standard: Vec<just::Standard>,
    all: Vec<just::Recipe>,
}

#[tauri::command(async)]
fn recipes(s: S, project: String) -> Res<Recipes> {
    let root = s.root(&project)?;
    let all = just::recipes(&root)?;
    Ok(Recipes { standard: just::standard(&Config::load_or_default(&root), &all), all })
}

#[tauri::command(async)]
fn recipe_show(s: S, project: String, recipe: String) -> Res<String> {
    Ok(just::show(&s.root(&project)?, &recipe)?)
}

#[tauri::command(async)]
fn release_info(s: S, project: String) -> Res<release::Info> {
    Ok(release::info(&s.root(&project)?)?)
}

// ── Disk ─────────────────────────────────────────────────────────────────────

#[tauri::command(async)]
fn disk_usage(s: S, project: String) -> Res<disk::Usage> {
    Ok(disk::usage(&s.root(&project)?)?)
}

#[tauri::command(async)]
fn disk_clean(s: S, project: String, paths: Vec<String>) -> Res<Vec<disk::Cleaned>> {
    let root = s.root(&project)?;
    if let Some(r) = s.active()?.iter().find(|r| r.project == project) {
        return fail(format!("\"{}\" is still running in this project", r.title));
    }
    if agents::claude_sessions().iter().any(|c| Path::new(&c.cwd).starts_with(&root)) {
        return fail("a Claude Code session is running in this project");
    }
    Ok(disk::clean(&root, &paths))
}

// ── Setup ────────────────────────────────────────────────────────────────────

#[tauri::command(async)]
fn setup_plan(s: S, project: String, config: Option<Config>) -> Res<scaffold::Plan> {
    Ok(scaffold::plan(&s.root(&project)?, config)?)
}

#[tauri::command(async)]
fn setup_apply(
    s: S,
    project: String,
    config: Option<Config>,
    accepted: BTreeMap<String, String>,
    hooks: bool,
) -> Res<Vec<String>> {
    Ok(scaffold::apply(&s.root(&project)?, config, &accepted, hooks)?)
}

#[tauri::command(async)]
fn project_create(s: S, new: scaffold::New) -> Res<scaffold::Created> {
    let mut c = scaffold::create(&new)?;
    c.path = s.db.add_project(Path::new(&c.path))?;
    Ok(c)
}

#[tauri::command(async)]
fn config_get(s: S, project: String) -> Res<Option<Config>> {
    Ok(Config::load(&s.root(&project)?)?)
}

#[tauri::command(async)]
fn config_save(s: S, project: String, mut config: Config) -> Res<()> {
    config.signing.key = cmd::collapse_home(&config.signing.key);
    scaffold::validate(&config)?;
    Ok(config.save(&s.root(&project)?)?)
}

// ── Secrets ──────────────────────────────────────────────────────────────────

#[tauri::command(async)]
fn secrets_scan(s: S, project: String) -> Res<secrets::Report> {
    Ok(secrets::scan_history(&s.root(&project)?)?)
}

#[tauri::command(async)]
fn secrets_allow(s: S, project: String, fingerprint: String) -> Res<()> {
    Ok(secrets::allow(&s.root(&project)?, &fingerprint)?)
}

/// The prompt for an agent that removes the findings from the history.
#[tauri::command]
fn secrets_fix(findings: Vec<secrets::Finding>) -> String {
    secrets::fix_prompt(&findings)
}

// ── Roadmap, progress, notes ─────────────────────────────────────────────────

#[tauri::command(async)]
fn roadmap_view(s: S, project: String) -> Res<roadmap::View> {
    Ok(roadmap::view(&s.root(&project)?)?)
}

/// The prompt for an agent that implements the chosen items.
#[tauri::command(async)]
fn roadmap_implement(s: S, project: String, ids: Vec<String>) -> Res<String> {
    let text = std::fs::read_to_string(cmd::inside(&s.root(&project)?, roadmap::FILE)?)?;
    Ok(roadmap::implement_prompt(&text, &ids)?)
}

/// The prompt for an agent that links commits to the items they belong to.
#[tauri::command(async)]
fn roadmap_link(s: S, project: String) -> Res<String> {
    Ok(roadmap::link_prompt(&roadmap::view(&s.root(&project)?)?)?)
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
enum Edit {
    Set { id: String, state: Option<ItemState>, title: Option<String>, notes: Option<String> },
    Delete { id: String },
    Link { id: String, commit: String },
    Unlink { id: String, commit: String },
    AddItem { milestone: usize, title: String },
    AddMilestone { title: String, target: Option<String> },
    AssignIds,
}

#[tauri::command(async)]
fn roadmap_edit(s: S, project: String, edit: Edit) -> Res<roadmap::View> {
    let root = s.root(&project)?;
    roadmap::update(&root, |t| match &edit {
        Edit::Set { id, state, title, notes } => {
            let t = roadmap::set_item(t, id, *state, title.as_deref())?;
            match notes {
                Some(n) => roadmap::set_notes(&t, id, n),
                None => Ok(t),
            }
        }
        Edit::Delete { id } => roadmap::delete_item(t, id),
        Edit::Link { id, commit } => roadmap::link(t, id, &git::short(&root, commit)?),
        Edit::Unlink { id, commit } => roadmap::unlink(t, id, commit),
        Edit::AddItem { milestone, title } => Ok(roadmap::add_item(t, *milestone, title)?.0),
        Edit::AddMilestone { title, target } => roadmap::add_milestone(t, title, target.as_deref()),
        Edit::AssignIds => Ok(roadmap::assign_ids(t)),
    })?;
    Ok(roadmap::view(&root)?)
}

#[tauri::command(async)]
fn instructions(s: S, project: String) -> Res<instructions::Instructions> {
    Ok(instructions::load(&s.root(&project)?)?)
}

/// Add, change or remove one rule in AGENTS.md.
#[tauri::command(async)]
fn instruction_edit(s: S, project: String, old: Option<String>, new: Option<String>) -> Res<()> {
    Ok(instructions::edit(&s.root(&project)?, old.as_deref(), new.as_deref())?)
}

#[tauri::command(async)]
fn instructions_save(s: S, project: String, base: String, text: String) -> Res<()> {
    Ok(instructions::save(&s.root(&project)?, &base, &text)?)
}

#[tauri::command(async)]
fn migration(s: S, project: String) -> Res<migrate::Migration> {
    Ok(migrate::plan(&s.root(&project)?))
}

#[tauri::command(async)]
fn progress_list(s: S, project: String) -> Res<Vec<progress::Entry>> {
    Ok(progress::list(&s.root(&project)?))
}

#[tauri::command(async)]
fn progress_add(
    s: S,
    project: String,
    title: String,
    text: String,
    items: Vec<String>,
    commits: Vec<String>,
    images: Vec<PathBuf>,
) -> Res<String> {
    let new = progress::New { title: &title, text: &text, items: &items, commits: &commits, images: &images };
    Ok(progress::add(&s.root(&project)?, &new)?)
}

/// The newest commits of the current branch.
#[tauri::command(async)]
fn git_history(s: S, project: String, limit: usize) -> Res<Vec<git::Commit>> {
    Ok(git::log(&s.root(&project)?, limit)?)
}

#[tauri::command(async)]
fn git_commit(s: S, project: String, hash: String) -> Res<git::Details> {
    Ok(git::details(&s.root(&project)?, &hash)?)
}

#[tauri::command(async)]
fn progress_image(s: S, project: String, path: String) -> Res<String> {
    Ok(progress::image(&s.root(&project)?, &path)?)
}

#[tauri::command(async)]
fn note_list(s: S, project: String) -> Res<Vec<notes::Note>> {
    Ok(notes::list(&s.root(&project)?)?)
}

#[tauri::command(async)]
fn note_read(s: S, project: String, name: String) -> Res<String> {
    Ok(notes::read(&s.root(&project)?, &name)?)
}

#[tauri::command(async)]
fn note_save(s: S, project: String, name: String, text: String) -> Res<()> {
    Ok(notes::save(&s.root(&project)?, &name, &text)?)
}

#[tauri::command(async)]
fn note_create(s: S, project: String, name: String) -> Res<()> {
    Ok(notes::create(&s.root(&project)?, &name)?)
}

#[tauri::command(async)]
fn note_rename(s: S, project: String, name: String, to: String) -> Res<()> {
    Ok(notes::rename(&s.root(&project)?, &name, &to)?)
}

#[tauri::command(async)]
fn note_delete(s: S, project: String, name: String) -> Res<()> {
    Ok(notes::delete(&s.root(&project)?, &name)?)
}

#[tauri::command(async)]
fn attach_files(s: S, project: String, files: Vec<PathBuf>) -> Res<Vec<String>> {
    let root = s.root(&project)?;
    Ok(files.iter().map(|f| notes::attach_file(&root, f)).collect::<anyhow::Result<_>>()?)
}

/// Pasted or drawn images, as base64.
#[tauri::command(async)]
fn attach_data(s: S, project: String, name: String, data: String) -> Res<String> {
    Ok(notes::attach_data(&s.root(&project)?, &name, &B64.decode(data)?)?)
}

#[tauri::command(async)]
fn attachments(s: S, project: String) -> Res<Vec<notes::Attachment>> {
    Ok(notes::attachments(&s.root(&project)?)?)
}

#[tauri::command(async)]
fn attachment_delete(s: S, project: String, path: String) -> Res<()> {
    Ok(notes::delete_attachment(&s.root(&project)?, &path)?)
}

// ── App ──────────────────────────────────────────────────────────────────────

#[tauri::command(async)]
fn setting_get(s: S, key: String) -> Option<String> {
    s.db.setting(&key)
}

#[tauri::command(async)]
fn setting_set(s: S, key: String, value: String) -> Res<()> {
    Ok(s.db.set_setting(&key, &value)?)
}

/// Stop everything and quit. The UI has asked before.
#[tauri::command(async)]
fn quit(app: AppHandle, s: S) {
    s.terms.stop_all();
    app.exit(0);
}

/// Debug builds only: lets scripts/selftest.sh drive the real window.
#[cfg(debug_assertions)]
#[tauri::command(async)]
fn selftest(window: tauri::WebviewWindow, action: String, text: String) {
    match action.as_str() {
        "close" => {
            let _ = window.close();
        }
        _ => println!("selftest: {text}"),
    }
}

#[cfg(debug_assertions)]
fn start_selftest(app: &tauri::App) {
    let Some(script) = std::env::var_os("VIBEDECK_SELFTEST").and_then(|p| std::fs::read_to_string(p).ok()) else {
        return;
    };
    let w = app.get_webview_window("main").expect("main window");
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(2));
        let _ = w.eval(script);
    });
}

#[derive(Clone, Serialize)]
struct OutputEvent {
    id: String,
    offset: u64,
    data: String,
}

#[derive(Clone, Serialize)]
struct ExitEvent {
    id: String,
    code: Option<i32>,
}

fn after_success(core: &Core, r: &Run) {
    let root = Path::new(&r.project);
    let cfg = Config::load_or_default(root);
    if r.what == cfg.recipes.get("coverage").map_or("coverage", String::as_str) {
        if let Ok(Some(c)) = coverage::report(root) {
            let p =
                vibedeck_core::db::Point { time: c.time, commit: r.commit.clone(), covered: c.covered, total: c.total };
            let _ = core.db.add_coverage(&r.project, &p);
        }
    } else if r.what == "release: release" {
        // GitHub created the tag; the next release is compared with it.
        let refspec = format!("refs/tags/{0}:refs/tags/{0}", r.args);
        let _ = git::git(root, &["fetch", "-q", "origin", &refspec]);
    }
}

fn on_event(app: &AppHandle, e: Event) {
    match e {
        Event::Output { id, offset, data } => {
            let _ = app.emit("run-output", OutputEvent { id, offset, data: B64.encode(data) });
        }
        Event::Exit { id, code, output } => {
            let core = app.state::<Core>();
            if let Some(r) = core.db.run(&id).ok().flatten().filter(|r| r.kind == "build" || r.kind == "deploy") {
                let p = log_path(&id);
                let _ = std::fs::create_dir_all(p.parent().expect("has parent"));
                let _ = std::fs::write(p, output);
                if code == Some(0) {
                    after_success(core.inner(), &r);
                }
            }
            let _ = core.db.end_run(&id, code);
            let _ = app.emit("run-exit", ExitEvent { id, code });
        }
    }
}

pub fn run() {
    tauri::Builder::default()
        // First, so that a second start only brings the running window to the front.
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.set_focus();
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let db = Db::open(&data_dir())?;
            db.close_stale_runs()?;
            let handle = app.handle().clone();
            app.manage(Core { db, terms: Terminals::new(move |e| on_event(&handle, e)) });
            // Asking the login shell for its PATH can take a moment; do it early.
            std::thread::spawn(cmd::login_path);
            #[cfg(debug_assertions)]
            start_selftest(app);
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event
                && !window.state::<Core>().terms.running().is_empty()
            {
                api.prevent_close();
                let _ = window.emit("close-requested", ());
            }
        })
        .invoke_handler(tauri::generate_handler![
            overview,
            discover,
            project_add,
            project_remove,
            project_open,
            environment,
            agent_list,
            agent_save,
            agent_reset,
            activity,
            run_agent,
            run_resume,
            run_recipe,
            run_shell,
            release_preview,
            run_deploy,
            deployments,
            release_next,
            release_list,
            tests,
            coverage_source,
            run_release,
            run_write,
            run_resize,
            run_stop,
            run_output,
            runs,
            run_rename,
            run_delete,
            presets,
            preset_save,
            preset_delete,
            recipes,
            recipe_show,
            release_info,
            disk_usage,
            disk_clean,
            setup_plan,
            setup_apply,
            project_create,
            config_get,
            config_save,
            secrets_scan,
            secrets_allow,
            secrets_fix,
            roadmap_view,
            roadmap_edit,
            roadmap_implement,
            roadmap_link,
            migration,
            instructions,
            instruction_edit,
            instructions_save,
            progress_list,
            progress_add,
            progress_image,
            git_history,
            git_commit,
            note_list,
            note_read,
            note_save,
            note_create,
            note_rename,
            note_delete,
            attach_files,
            attach_data,
            attachments,
            attachment_delete,
            setting_get,
            setting_set,
            quit,
            #[cfg(debug_assertions)]
            selftest
        ])
        .run(tauri::generate_context!())
        .expect("could not start the app");
}
