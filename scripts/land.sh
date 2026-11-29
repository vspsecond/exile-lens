#!/usr/bin/env bash
# Lands the current work branch: waits for its PR's CI, then fast-forwards the
# default branch (main / lite) to it. No merge commit is created on GitHub, so
# every commit keeps the vspsecond no-reply identity (GitHub's own squash or
# merge commits would carry the account's personal email). GitHub marks the
# PR as merged. Run it inside the repo clone, on the work branch.
# Usage: bash exile-lens/scripts/land.sh
set -euo pipefail

branch=$(git branch --show-current)
# Always our repo (origin): with an upstream remote, gh would otherwise pick
# the original project.
repo=$(git remote get-url origin | sed -E 's#^https://github.com/##; s#.git$##')
case "$repo" in vspsecond/*) ;; *) echo "origin is $repo, not a vspsecond repo." >&2; exit 1 ;; esac
base=$(gh repo view "$repo" --json defaultBranchRef --jq .defaultBranchRef.name)
case "$branch" in ""|main|lite) echo "Run this on a work branch, not '$branch'." >&2; exit 1 ;; esac
[ -z "$(git status --porcelain --untracked-files=no)" ] || { echo "Commit or stash your changes first." >&2; exit 1; }

git fetch --quiet origin
if ! git merge-base --is-ancestor "origin/$base" HEAD; then
  echo "origin/$base moved on. Rebase, push and let CI run again:" >&2
  echo "  git rebase origin/$base && git submodule update && git push --force-with-lease && bash $0" >&2
  exit 1
fi
[ "$(git rev-parse HEAD)" = "$(git rev-parse "origin/$branch" 2>/dev/null)" ] ||
  { echo "Push the branch first (git push -u origin $branch)." >&2; exit 1; }

pr=$(gh pr view "$branch" -R "$repo" --json number,state --jq 'select(.state == "OPEN") | .number' 2>/dev/null || true)
[ -n "$pr" ] || { echo "No open PR for $branch: gh pr create -R $repo --base $base ..." >&2; exit 1; }
echo "Waiting for CI on PR #$pr ..."
for _ in $(seq 30); do  # checks take a moment to appear after a push
  out=$(gh pr checks "$pr" -R "$repo" 2>&1) && break
  case $out in *"no checks reported"*) sleep 10 ;; *) break ;; esac
done
# --watch can also fail on a GitHub API hiccup: decide by the checks' state
# (gh pr checks exits 0 = passed, 8 = pending, anything else = failed).
for attempt in 1 2 3 4 5; do
  gh pr checks "$pr" -R "$repo" --watch --fail-fast --interval 15 >/dev/null 2>&1 && break
  state=0; gh pr checks "$pr" -R "$repo" >/dev/null 2>&1 || state=$?
  [ "$state" = 0 ] && break
  if [ "$state" != 8 ] || [ "$attempt" = 5 ]; then gh pr checks "$pr" -R "$repo"; echo "CI failed: fix it first." >&2; exit 1; fi
  sleep 15
done

# The default branch may have moved while CI ran (e.g. the bump-frontends bot).
git fetch --quiet origin
if ! git merge-base --is-ancestor "origin/$base" HEAD; then
  echo "origin/$base moved on while CI ran ($(git log -1 --format='%h %s' "origin/$base"))." >&2
  echo "  git rebase origin/$base && git submodule update && git push --force-with-lease && bash $0" >&2
  exit 1
fi
git push --quiet origin "HEAD:refs/heads/$base"
git switch --quiet "$base"
git submodule update --quiet 2>/dev/null || true
git pull --quiet --ff-only origin "$base"
git push --quiet origin --delete "$branch" 2>/dev/null || true
git branch --quiet -D "$branch"
echo "Landed $branch on $base: $(git log -1 --format='%h %s') (PR #$pr $(gh pr view "$pr" -R "$repo" --json state --jq .state))"
