# poe-trade-fork workspace (Exile Lens)

Generated from `exile-lens/workspace/CLAUDE.md` by
`exile-lens/scripts/setup-workspace.sh`; edit it there.

Exile Lens is one overlay app for PoE 1 and PoE 2 price checks: a Rust core
(`exile-lens`) plus the two Vue UIs from our private forks
(`awakened-poe-trade`, `exiled-exchange-2`) of the original apps.

At the start of every session the status of all repos is printed above
(SessionStart hook, `exile-lens/scripts/status.sh`). Mention anything in it
that needs the user (unpushed work, new upstream commits, failed CI, missing
BOT_TOKEN) before starting on the request.

## How requests map to skills

| The user asks to... | Skill |
|---|---|
| add, change, fix or improve anything | `make-change` |
| grab updates from the original apps / new league / bring back a feature they have | `update-from-upstream` |
| resolve an upstream merge / the "Upstream: N new commits" PR | `upstream-sync` |
| put new UI commits into the app | `bump-frontends` |
| finish work: branch, version, PR, merge, release (always, without being asked) | `merge-and-release` |
| test overlay focus, Esc, hotkeys | `overlay-test` |
| know the state of things | `repo-status` |

@exile-lens/docs/CONVENTIONS.md

@exile-lens/docs/REPO-MAP.md
