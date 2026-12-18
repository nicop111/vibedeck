## Working with vibedeck

- **Commands:** use the recipes in the `justfile` (`just` lists them). Add new commands there.
  `just clean` must remove every build artifact and nothing else.
{{style}}
- **Roadmap:** `ROADMAP.md` holds milestones and items: `- [ ]` open, `- [~]` in progress, `- [x]` done.
  Every item has an id (`R1`, `R2`, …). Never reuse or renumber ids.
- **Link commits:** after each commit that works on an item, run `vibedeck link R1`. It adds the commit
  hash to the item; commit that change together with your next one. Without the command, append
  ` (commits: abc1234)` to the item by hand.
{{progress}}
- **Secrets:** never commit secrets, personal email addresses or home directory paths. The git hooks
  check this (`just setup` enables them). Do not bypass them with `--no-verify`.
- **Private notes:** `.notes/` belongs to the user and is ignored by git. Read files there only when the
  user refers to them (images and sketches are in `.notes/attachments/`), and do not copy their content
  into tracked files unless asked.
