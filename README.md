# vibedeck

One window for all projects you build with coding agents. It runs on Linux, works offline and has no
server and no telemetry.

- **Overview:** every project with its git state, roadmap, last build, test coverage and running agents
- **Agents:** any agent command line tool on your system, in embedded terminals. Hand over images,
  mockups and sketches. Resume, repeat or save sessions as presets
- **New projects and import:** one standard structure. Every change to an existing project is shown as
  a diff first, then an agent can move existing plans and rules into the structure
- **Instructions:** rules for agents per repository, managed as a list and saved in `AGENTS.md`
- **Builds:** buttons for the recipes in the `justfile`, with logs and history
- **Tests:** results, coverage over time and the lines that no test reaches
- **Releases:** version tags, release notes, signing, GitHub releases and deploy targets
- **Roadmap and progress:** milestones linked to commits, and a gallery of screenshots
- **Secrets:** git hooks and a scan of the whole history for secrets, email addresses and home paths
- **Disk usage:** what takes up space, and safe cleaning of build artifacts
- **Private notes:** Markdown files in `.notes/`, ignored by git

## Install

    just setup
    just release
    just install-deb

Building on Debian or Ubuntu needs Rust, Node.js 22 or newer, [just](https://just.systems) and:

    sudo apt install libwebkit2gtk-4.1-dev build-essential libssl-dev librsvg2-dev libxdo-dev

The app itself uses `git` and `just`. [gitleaks](https://github.com/gitleaks/gitleaks) is needed for the
secret scans, and [gh](https://cli.github.com) only for publishing on GitHub.

## Standard structure of a project

| File | Purpose |
| --- | --- |
| `vibedeck.toml` | Settings: platforms, versioning, signing, artifacts, deploy targets |
| `justfile` | `setup build release run test coverage format lint clean version secrets` |
| `AGENTS.md` | Shared knowledge for all agents. `CLAUDE.md` points to it |
| `ROADMAP.md` | Milestones and items with commit hashes |
| `docs/progress/` | Progress entries with text and screenshots |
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
    vibedeck progress add "Title" --item R1 --image shot.png
    vibedeck scan                          scan the whole history
    vibedeck check                         compare the project with the standard structure

## Development

`just run` starts the app with live reload, `just test` runs the tests, and `just selftest` drives the
real app in a headless session (needs `mutter`). See [AGENTS.md](AGENTS.md) for the architecture.

## License

MIT
