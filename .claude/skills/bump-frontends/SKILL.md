---
name: bump-frontends
description: Point exile-lens's frontends/poe1 and frontends/poe2 submodules at the latest lite commits of the forks, commit and push. Use after pushing a UI change to a fork, before a local build that must include it, or when asked to update the UIs in Exile Lens.
---

# Bump frontends (exile-lens)

CI does this by itself after every push to a fork's `lite`
(`bump-frontends.yml`). Do it locally when you need the new UI right away.

1. The fork change is pushed to `origin lite` (the submodule reads GitHub,
   not the sibling clone).
2. In `exile-lens`: `git pull --ff-only` (CI may already have bumped).
3. `git submodule update --remote frontends/poe1 frontends/poe2`.
4. `git diff --submodule=log` to see what moves. Nothing: stop.
5. Commit with the convention, using each submodule's 7-char SHA:
   `git commit -am "Bump frontends (poe1 <sha7>, poe2 <sha7>)"`, then `git push`.
6. Only now build (`./scripts/build.ps1`): it runs `submodule update`, which
   resets uncommitted submodule moves.
