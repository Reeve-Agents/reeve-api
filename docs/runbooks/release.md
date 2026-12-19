# Release

**In short:** small branches, squash merges by Hans, and a version tag for each release.

| Step | Who | What |
|---|---|---|
| 1 | Agent | Work on a branch with a prefix: `feature/`, `bugfix/`, `hotfix/`, `docs/`, `refactor/`, `chore/`, `infra/`, `spike/` |
| 2 | Agent | Conventional Commits (`feat:`, `fix:`, `docs:` ...); docs change in the same branch as the code |
| 3 | Agent | Local commits only. Ask before pushing or opening a PR |
| 4 | Agent | PR under 500 changed lines, with test numbers and links to BRs and backlog items |
| 5 | Hans | Review and squash merge. Only Hans merges |
| 6 | Agent, after approval | Tag `vMAJOR.MINOR.PATCH`; release candidates as `-rc.N` |
| 7 | Agent, after approval | Deploy with [deploy](deploy.md); add the CHANGELOG entry |

Version rules (SemVer): breaking API or schema change = MAJOR, new feature = MINOR, fix = PATCH.

Spikes: quick experiments live only on `spike/` branches or in `experiments/`, and never merge as they are.
