## Working on this project

These rules apply to every agent, with or without the vibedeck app. Its `vibedeck` command is a shortcut: if it is
not installed, do the same by hand.

- **Commands:** use the recipes in the `justfile` (`just` lists them). Add new commands there.
  `just clean` must remove every build artifact and nothing else.
{{style}}
{{roadmap}}
- **Commit often:** commit each small, complete step as soon as it works, without waiting to be asked, and do not
  collect unrelated changes in one commit. Commit only your own changes, with a message that says what and why.
- **Link commits:** after each commit that works on an item, add its hash to the end of the item, like
  ` (commits: abc1234, def5678)` (`vibedeck link R1`). Commit that change together with your next one.
- **Rewriting history:** whenever you amend, rebase or rewrite commits in any other way, update every reference to
  their old hashes, in files and in commit messages, and keep the commits otherwise as unchanged as possible. The
  `post-rewrite` hook updates the files after an amend or rebase if vibedeck is installed. Check the messages
  yourself. To remove findings of `vibedeck scan` from all commits, use `vibedeck rewrite`, which updates everything.
{{progress}}
- **Secrets:** never commit secrets, personal email addresses or home directory paths. The git hooks
  check this (`just setup` enables them). Do not bypass them with `--no-verify`.
- **Private notes:** `.notes/` belongs to the user and is ignored by git. Read files there only when the
  user refers to them (images and sketches are in `.notes/attachments/`), and do not copy their content
  into tracked files unless asked.
