# vibedeck - roadmap

Items: `- [ ]` open, `- [~]` in progress, `- [x]` done. Link commits with `vibedeck link R1`.

## M1: Core library and command line

- [x] R1: Project config, scan and standard structure (commits: 24ba6d2)
- [x] R2: Secret, email and path scan of the whole history, shared git hooks (commits: 24ba6d2)
- [x] R3: Roadmap parser with commit links that survive rebases (commits: 24ba6d2)
- [x] R4: Terminals, agent sessions and presets (commits: 24ba6d2)
- [x] R5: Disk usage and safe cleaning (commits: 24ba6d2)
- [x] R30: Fix the history test that fails when a short hash has only digits (commits: 6c120c5)

## M2: Desktop app

- [x] R6: Overview of all projects and running agents (commits: 93fb949)
- [x] R7: Agents in embedded terminals, with images and sketches as input (commits: 93fb949)
- [x] R8: Build buttons, logs, releases and signing (commits: 93fb949)
- [x] R9: New project and import with review of every file (commits: 93fb949)
- [x] R10: Roadmap, history gallery and private notes (commits: 93fb949)
- [x] R11: Secrets and disk views (commits: 93fb949)
- [x] R13: Test results and coverage (commits: 93fb949)
- [x] R14: Deploy targets and release management (commits: 93fb949)
- [x] R15: Formatting and documentation rules for every agent (commits: 93fb949)
- [x] R16: Migration of existing plans and rules by an agent on import (commits: b11672d)
- [x] R17: Manage the agent instructions of a repository (commits: b11672d)
- [x] R18: Remove findings of the secret scan from the history with an agent (commits: 66e0173)
- [x] R19: Tell every agent to keep the roadmap current and to add requests to it (commits: 2cf4860)
- [x] R20: Let agents implement selected roadmap items, and show which agent works on what (commits: 2cf4860)
- [x] R21: Keep projects independent of vibedeck: all rules for agents are in the repository (commits: 2cf4860)
- [x] R22: Tell every agent to commit often and to update commit references after every rewrite (commits: 79090f8)
- [x] R23: The roadmap UI needs a way to edit and delet items (commits: bdead90)
- [x] R24: The history items should be able to combine multiple roadmap items and commits if it makes sense (commits: 7ce8e2c)
- [x] R25: The history tab should be able to disply the git history, but keep the current view as standard (commits: 56a2a13)
- [x] R26: In the roadmap the user can select multiple items and send them to the agent, not only one (commits: 2cf4860, a3c98ff)
- [x] R27: Next to "Commits without a roadmap item" have a button link with agent to automatically link them. Dont force it if there is no good fit (commits: d0219b4)
- [x] R28: Ability to remove projects from vibedeck (commits: f99a354)
- [x] R29: Rename "Progress" to "History". Newest entries should be on top in the UI (commits: 7106335)
- [x] R31: Store and show the time of history entries, and sort by it (commits: 15f1af7)
- [x] R32: Rename progress to history everywhere: folder, settings, command and rules (commits: 66ba4f0)

## M3: Release

- [x] R12: Debian package and README (commits: 93fb949, a7c854c)
