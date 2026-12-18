# vibedeck

One window for all projects you build with coding agents. It runs on Linux, works offline and has no
server and no telemetry.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/overview-dark.png">
  <img src="docs/images/overview-light.png" alt="Overview with a card for each project: roadmap progress, running agents, last commit, git state and build">
</picture>

## Features

- **Overview:** every project with its git state, roadmap, last build, test coverage and running agents
- **Agents:** any agent command line tool on your system, in embedded terminals. Hand over images,
  mockups and sketches. Resume, repeat or save sessions as presets
- **New projects and import:** one standard structure. Every change to an existing project is shown as
  a diff first, then an agent can move existing plans and rules into the structure. Removing a project
  from vibedeck keeps its files
- **Instructions:** rules for agents per repository, managed as a list and saved in `AGENTS.md`
- **Builds:** buttons for the recipes in the `justfile`, with logs and history
- **Tests:** results, coverage over time and the lines that no test reaches
- **Releases:** version tags, release notes, signing, GitHub releases and deploy targets
- **Roadmap and history:** milestones linked to commits, a gallery of screenshots and the git history. Edit, delete or
  select items and let an agent implement them, or link older commits to them. The roadmap shows which agent works on what
- **Secrets:** git hooks and a scan of the whole history for secrets, email addresses and home paths.
  An agent can remove findings from all commits, which stay otherwise unchanged
- **Disk usage:** what takes up space, and safe cleaning of build artifacts
- **Private notes:** Markdown files in `.notes/`, ignored by git

## Screenshots

All data in the screenshots is made up.

| | |
| --- | --- |
| **Agents** in embedded terminals<br><img src="docs/images/agents-light.png" alt="List of agent sessions above a terminal with a running agent"> | **Roadmap** linked to commits<br><img src="docs/images/roadmap-light.png" alt="Milestone timeline, commits per week and roadmap items"> |
| **Tests** and coverage<br><img src="docs/images/tests-light.png" alt="Coverage over time and the files with the most uncovered lines"> | **Releases** and deployments<br><img src="docs/images/releases-light.png" alt="Deploy targets and the form for the next release"> |
| **Instructions** for agents<br><img src="docs/images/instructions-light.png" alt="List of rules for agents and the content of AGENTS.md"> | **Disk usage** and cleaning<br><img src="docs/images/disk-light.png" alt="Disk usage of each project, split into source, git, build artifacts and dependencies"> |

## Install

There are no ready-made packages yet, so build it yourself:

    git clone https://github.com/nicop111/vibedeck.git
    cd vibedeck
    just setup
    just release
    just install-deb

Building on Debian or Ubuntu needs Rust, Node.js 22 or newer, [just](https://just.systems) and:

    sudo apt install libwebkit2gtk-4.1-dev build-essential libssl-dev librsvg2-dev libxdo-dev

The app itself uses `git` and `just`. [gitleaks](https://github.com/gitleaks/gitleaks) is needed for the
secret scans, and [gh](https://cli.github.com) only for publishing on GitHub.

## Standard structure of a project

Projects do not depend on vibedeck. Plans, rules and knowledge are plain files in the repository, so agents started
anywhere else follow the same rules. The `vibedeck` command only saves them some steps.

| File | Purpose |
| --- | --- |
| `vibedeck.toml` | Settings: platforms, versioning, signing, artifacts, deploy targets |
| `justfile` | `setup build release run test coverage format lint clean version secrets` |
| `AGENTS.md` | Shared knowledge for all agents. `CLAUDE.md` points to it |
| `ROADMAP.md` | Milestones and items with commit hashes |
| `docs/progress/` | Entries of the history, with text and screenshots |
| `.githooks/`, `.gitleaks.toml` | Before each commit: format the code, then check for secrets |
| `.notes/` | Your private notes and attachments, not in git |

Other recipe names are fine: map them in `vibedeck.toml`, for example `build = "build-android"` under
`[recipes]`.

### Formatting and documentation

Agents are told to use the most common formatter and documentation style of each language: rustfmt and
rustdoc, Prettier and TSDoc, Ruff and docstrings, ktlint and KDoc. The pre-commit hook runs
`just format`. To turn that off, set `format = ""` under `[recipes]`.

### Deploy targets

A target runs a recipe of the `justfile`. Keep credentials in the environment or in a git-ignored file.

    [[deploy]]
    name = "Production"
    recipe = "deploy"
    url = "https://example.com"

### Coverage

`just coverage` writes a report in LCOV, Cobertura or JaCoCo format. The usual places are found
automatically; others go into `vibedeck.toml`:

    [coverage]
    reports = ["out/lcov.info"]

## Command line

Agents and git hooks use the same program:

    vibedeck link R1                       link the last commit to a roadmap item
    vibedeck progress add "Title" --item R1 --image shot.png     (repeat --item to combine items)
    vibedeck scan                          scan the whole history
    vibedeck check                         compare the project with the standard structure

## Development

`just run` starts the app with live reload, `just test` runs the tests, and `just selftest` drives the
real app in a headless session (needs `mutter`). See [AGENTS.md](AGENTS.md) for the architecture.

## License

MIT
