# Remove secrets from the history

Date: 2026-12-18 21:56
Roadmap: R18
Commit: 66e0173

An agent can remove the findings of the secret scan from all commits. It names them by id and is given masked values only. `vibedeck rewrite` saves a backup, changes only what contains a finding, and updates every reference to a rewritten commit. The screenshots show made-up data.

![fix-secrets-light.png](fix-secrets-light.png)

![secrets-light.png](secrets-light.png)
