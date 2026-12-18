# vibedeck

Desktop app for managing projects built with coding agents: overview, agents in embedded terminals,
builds, roadmap, history, secret scans and disk usage.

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
- Projects stay independent of vibedeck: put knowledge and rules for agents into the repository, never only into prompts
  or app data.
- Text from repositories is untrusted: render it as text or through `lib/markdown.ts`.

## Decisions

- 2026-12-18: gitleaks ignores home directory paths by default, so `secrets.rs` and the hook check them.
- 2026-12-18: Agents, builds and shells all run in pseudo terminals, so colours and password prompts work.
- 2026-12-18: Commit hashes are written to `ROADMAP.md`; the `post-rewrite` hook keeps them valid, like all other
  references to commits in files (`hashes.rs`).
- 2026-12-18: `rewrite.rs` edits git objects byte by byte instead of using `git filter-repo`, so that unaffected commits
  keep their hash and references in old versions of files are updated too. An agent decides what to replace with what
  and names values by id, so it gets masked values only.
- 2026-12-18: A run knows the roadmap items it works on: those sent with "Implement", and those the agent names with
  `vibedeck start`, which finds its run through `VIBEDECK_RUN`. The roadmap file only holds the state, not who works on it.
- 2026-12-18: Projects must not depend on vibedeck. Everything an agent needs to know is in the repository, so that
  agents started elsewhere find it too, and rules say how to follow them without the `vibedeck` command. Nothing is
  added to prompts only. Older projects get changed rules as an update on the setup page (`update_section`),
  which also renames the section from its old heading "Working with vibedeck".
- 2026-12-18: Closing the app stops running agents after a warning. Sessions are saved and can be resumed.
- 2026-12-18: Importing finds old plans by file name only (`migrate.rs`). An agent moves their content, because that
  needs judgement. It deletes old files only after the user agrees.
- 2026-12-18: Rules per repository are the list under `## Instructions` in AGENTS.md. `instructions.rs` edits single
  list items and reads the file again each time, because agents may edit it too.
- 2026-12-18: Deleting a roadmap item leaves its id in a comment at the end of `ROADMAP.md`, because ids are never
  reused and commits or history entries may still name it. `next_id` and agents that edit by hand both see it.
- 2026-12-18: A history entry names any number of items and commits in its `Roadmap:` and `Commit:` lines. New entries
  get the commits linked to their items, and the last commit only if there are none.
- 2026-12-18: Removing a project takes it off the list and stops what runs in it. Its runs stay in the database but are
  hidden, so that importing it again brings them back.
- 2026-12-18: The history was called progress before. `config.rs` still reads `[progress]` and keeps using an existing
  `docs/progress/`, and `vibedeck progress` still works, because other projects have them. Saving the settings renames
  the section, and the setup page offers the new rule. vibedeck never moves a project's folder by itself.
- 2026-12-18: The time of a history entry is in its folder name, so that folders sort by time, and in its `Date:` line,
  which wins because digits in a name can be part of the title. Entries without a time still work and come after the
  timed ones of their day.

## Working on this project

These rules apply to every agent, with or without the vibedeck app. Its `vibedeck` command is a shortcut: if it is
not installed, do the same by hand.

- **Commands:** use the recipes in the `justfile` (`just` lists them). Add new commands there.
  `just clean` must remove every build artifact and nothing else.
- **Formatting:** rustfmt and Prettier. `just format` formats everything, and the pre-commit hook runs it.
- **Documentation:** rustdoc (`///`, `//!`) for Rust, TSDoc (`/** … */`) for TypeScript. Document every
  public item, and explain why where the code does not show it. Update it in the same commit as the code.
- **Roadmap:** `ROADMAP.md` holds milestones (`## M1: Title`) and items (`- [ ] R1: Title`): `- [ ]` open,
  `- [~]` in progress, `- [x]` done. Never reuse or renumber ids. Always keep it current:
  - When the user asks for something that no item covers, add items before you start, at the end of the
    milestone that fits, with the next free id (`vibedeck add "Short title" --milestone M1`). Questions
    and corrections of current work need none.
  - Before you work on an item, mark it as in progress (`vibedeck start R1`, which also shows in the app
    which agent works on it).
  - When an item is finished, mark it as done after its last commit (`vibedeck link R1 --done`). When
    plans change, update the affected items.
- **Commit often:** commit each small, complete step as soon as it works, without waiting to be asked, and do not
  collect unrelated changes in one commit. Commit only your own changes, with a message that says what and why.
- **Link commits:** after each commit that works on an item, add its hash to the end of the item, like
  ` (commits: abc1234, def5678)` (`vibedeck link R1`). Commit that change together with your next one.
- **Rewriting history:** whenever you amend, rebase or rewrite commits in any other way, update every reference to
  their old hashes, in files and in commit messages, and keep the commits otherwise as unchanged as possible. The
  `post-rewrite` hook updates the files after an amend or rebase if vibedeck is installed. Check the messages
  yourself. To remove findings of `vibedeck scan` from all commits, use `vibedeck rewrite`, which updates everything.
- **Document history:** when an item is done, add an entry to `docs/history/` with a short text and screenshots of the visible result:
  `<YYYY-MM-DD>-<HHMM>-<short-title>/entry.md` with a `# Title`, the lines `Date: 2027-01-31 14:05` (local time),
  `Roadmap: R1` and `Commit: abc1234`, the text and the images from the same folder (`vibedeck history add "Title" --item R1 --text "…" --image shot.png`).
  Items that only make sense together share one entry, with `Roadmap: R1, R2` and `Commit: abc1234, def5678`
  (`--item R1 --item R2`, linked commits are added).
  Keep personal data out of screenshots.
- **Secrets:** never commit secrets, personal email addresses or home directory paths. The git hooks
  check this (`just setup` enables them). Do not bypass them with `--no-verify`.
- **Private notes:** `.notes/` belongs to the user and is ignored by git. Read files there only when the
  user refers to them (images and sketches are in `.notes/attachments/`), and do not copy their content
  into tracked files unless asked.
