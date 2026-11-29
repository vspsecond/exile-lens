---
name: repo-status
description: Check the state of all three repos (exile-lens and both forks) - local changes, unpushed or unpulled commits, new upstream commits, submodule pins, CI results, open upstream-sync PRs, BOT_TOKEN - and say what to do next. Use when the user asks what state things are in, whether everything is up to date or pushed, or before starting work.
---

# Repo status

1. `bash exile-lens/scripts/status.sh` (add `--offline` to skip network).
   The same report is injected at the start of every session by the
   workspace SessionStart hook.
2. Read it and act / advise:
   - **changed files**: unfinished work; ask or finish it before other work.
   - **to push**: push (identity is enforced). **to pull**: `git pull --ff-only`.
   - **upstream: N new commits**: offer `update-from-upstream`.
   - **needs bump-frontends**: run the `bump-frontends` skill.
   - **failure** in a workflow: `gh run view <id> --log-failed -R vspsecond/<repo>`
     and fix it.
   - **open PR "Upstream: N new commits"**: upstream changes are waiting;
     offer `update-from-upstream` (its body lists the expected conflicts).
   - **BOT_TOKEN MISSING**: ask the user to run `scripts/set-bot-token.ps1`
     (see `docs/MAINTENANCE.md`); the automatic jobs cannot push without it.
3. Summarise in a few lines: what is current, what needs the user.
