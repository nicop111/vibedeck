# vibedeck

Desktop app for managing projects built with coding agents: overview, agents in embedded terminals,
builds, roadmap, progress, secret scans and disk usage.

This file is the shared knowledge of all agents and contributors. Keep it current: when a change
affects the architecture, conventions or decisions, update it in the same commit.

## Architecture

| Folder | What |
| --- | --- |
| `crates/vibedeck-core` | All logic, no UI. One module per topic, tested on temporary git repositories |
| `crates/vibedeck-cli` | The `vibedeck` command for hooks and agents |
| `src-tauri` | The app: thin Tauri commands in `app.rs`. With arguments, the binary is the command line tool |
| `ui` | Svelte 5 and TypeScript. `lib/api.ts` is the only place that calls the backend |
| `templates` | Files generated for other projects, embedded with `include_str!` |

App data (project list, sessions, presets, build logs) is in `~/.local/share/vibedeck`
(`VIBEDECK_DATA_DIR` overrides it, use that for tests). Everything about a project is in its repository.

## Conventions

- Every file path that comes from the UI or a config goes through `cmd::inside`, which refuses paths
  outside the project and symbolic links.
- Cleaning deletes only what `disk::check` accepts. Do not add exceptions.
- Secrets never leave `secrets.rs` unmasked.
- Edits of a user's files keep all unrelated text. Imports show a diff and write only after approval.
- The UI has its own neutral look with a bundled font. It must not depend on a platform's style.
- Text from repositories is untrusted: render it as text or through `lib/markdown.ts`.

## Decisions

- 2026-12-18: gitleaks ignores home directory paths by default, so `secrets.rs` and the hook check them.
- 2026-12-18: Agents, builds and shells all run in pseudo terminals, so colours and password prompts work.
- 2026-12-18: Commit hashes are written to `ROADMAP.md`; the `post-rewrite` hook keeps them valid, like all other
  references to commits in files (`hashes.rs`).
- 2026-12-18: `rewrite.rs` edits git objects byte by byte instead of using `git filter-repo`, so that unaffected commits
  keep their hash and references in old versions of files are updated too. An agent decides what to replace with what
  and names values by id, so it gets masked values only.
- 2026-12-18: Closing the app stops running agents after a warning. Sessions are saved and can be resumed.
- 2026-12-18: Importing finds old plans by file name only (`migrate.rs`). An agent moves their content, because that
  needs judgement. It deletes old files only after the user agrees.
- 2026-12-18: Rules per repository are the list under `## Instructions` in AGENTS.md. `instructions.rs` edits single
  list items and reads the file again each time, because agents may edit it too.

## Working with vibedeck

- **Commands:** use the recipes in the `justfile` (`just` lists them). Add new commands there.
  `just clean` must remove every build artifact and nothing else.
- **Formatting:** rustfmt and Prettier. `just format` formats everything, and the pre-commit hook runs it.
- **Documentation:** rustdoc (`///`, `//!`) for Rust, TSDoc (`/** … */`) for TypeScript. Document every
  public item, and explain why where the code does not show it. Update it in the same commit as the code.
- **Roadmap:** `ROADMAP.md` holds milestones and items: `- [ ]` open, `- [~]` in progress, `- [x]` done.
  Every item has an id (`R1`, `R2`, …). Never reuse or renumber ids.
- **Link commits:** after each commit that works on an item, run `vibedeck link R1`. It adds the commit
  hash to the item; commit that change together with your next one. Without the command, append
  ` (commits: abc1234)` to the item by hand.
- **Document progress:** when an item is done, add an entry to `docs/progress/` with a short text and screenshots of the visible result:
  `vibedeck progress add "Title" --item R1 --text "…" --image shot.png`. Keep personal data out of screenshots.
- **Secrets:** never commit secrets, personal email addresses or home directory paths. The git hooks
  check this (`just setup` enables them). Do not bypass them with `--no-verify`.
- **Private notes:** `.notes/` belongs to the user and is ignored by git. Read files there only when the
  user refers to them (images and sketches are in `.notes/attachments/`), and do not copy their content
  into tracked files unless asked.
