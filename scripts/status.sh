#!/usr/bin/env bash
# State of all three repos in one screen: local changes, origin, pending
# upstream commits, submodule pins and (with gh) CI, sync PRs and BOT_TOKEN.
# Runs at the start of every Claude session (workspace SessionStart hook).
# Usage: bash exile-lens/scripts/status.sh [--offline]
set -uo pipefail

hub=$(cd "$(dirname "$0")/.." && pwd)
ws=$(cd "$hub/.." && pwd)
offline=${1:-}
have_gh=false
if [ "$offline" != --offline ] && command -v gh >/dev/null && gh auth status >/dev/null 2>&1; then have_gh=true; fi

echo "Workspace status ($(date '+%Y-%m-%d %H:%M'))"

repo_line() { # <dir> <branch> [upstream branch]
  local dir=$1 branch=$2 up=${3:-} name
  name=$(basename "$dir")
  if [ ! -e "$dir/.git" ]; then echo "  $name: NOT CLONED (run scripts/setup-workspace.sh)"; return; fi
  if [ "$offline" != --offline ]; then
    timeout 20 git -C "$dir" fetch --quiet origin 2>/dev/null || echo "  ($name: fetch origin failed)"
    [ -n "$up" ] && { timeout 30 git -C "$dir" fetch --quiet --no-tags upstream "$up" 2>/dev/null || echo "  ($name: fetch upstream failed)"; }
  fi
  local cur dirty ahead behind line
  cur=$(git -C "$dir" branch --show-current)
  dirty=$(git -C "$dir" status --porcelain | wc -l)
  ahead=$(git -C "$dir" rev-list --count "origin/$branch..HEAD" 2>/dev/null || echo "?")
  behind=$(git -C "$dir" rev-list --count "HEAD..origin/$branch" 2>/dev/null || echo "?")
  line="  $name [$cur]: $dirty changed files, $ahead to push, $behind to pull"
  [ "$cur" != "$branch" ] && line="$line  (work branch; default is $branch)"
  if [ -n "$up" ]; then
    local pending
    pending=$(git -C "$dir" rev-list --count "HEAD..upstream/$up" 2>/dev/null || echo "?")
    line="$line, upstream: $pending new commits"
  fi
  echo "$line"
}

repo_line "$hub" main
rel=$(git -C "$hub" describe --tags --abbrev=0 --match "v*" 2>/dev/null || echo "none yet")
echo "  releases: last $rel, app version $(bash "$hub/scripts/changelog.sh" current), next from CHANGELOG: $(bash "$hub/scripts/changelog.sh" plan)"
repo_line "$ws/awakened-poe-trade" lite master
repo_line "$ws/exiled-exchange-2" lite master

# Submodule pins vs the forks' lite on GitHub.
for game in poe1 poe2; do
  sub="$hub/frontends/$game"
  pin=$(git -C "$hub" ls-tree HEAD "frontends/$game" | awk '{print $3}')
  [ "$offline" != --offline ] && timeout 20 git -C "$sub" fetch --quiet origin lite 2>/dev/null
  tip=$(git -C "$sub" rev-parse origin/lite 2>/dev/null || echo "")
  if [ -z "$tip" ]; then echo "  frontends/$game: pinned ${pin:0:7}"
  elif [ "$pin" = "$tip" ]; then echo "  frontends/$game: pinned ${pin:0:7} = fork lite"
  else echo "  frontends/$game: pinned ${pin:0:7}, fork lite is ${tip:0:7} (needs bump-frontends)"; fi
done

if $have_gh; then
  for r in exile-lens awakened-poe-trade exiled-exchange-2; do
    # Skip disabled workflows (e.g. upstream's Docs in a fork): their last run is history, not a problem.
    active=$(timeout 20 gh workflow list -R "vspsecond/$r" --json name,state \
      --jq '[.[] | select(.state == "active") | .name]' 2>/dev/null)
    runs=$(timeout 20 gh run list -R "vspsecond/$r" -L 10 --json workflowName,conclusion,status \
      --jq "${active:-null} as \$active | [group_by(.workflowName)[] | .[0]
            | select(.workflowName as \$w | \$active == null or any(\$active[]; . == \$w))
            | \"\(.workflowName)=\(if .status == \"completed\" then .conclusion else .status end)\"] | join(\", \")" 2>/dev/null)
    secret=$(timeout 20 gh secret list -R "vspsecond/$r" 2>/dev/null | grep -c '^BOT_TOKEN')
    prs=$(timeout 20 gh pr list -R "vspsecond/$r" --state open --json number,title --jq '.[] | "#\(.number) \(.title)"' 2>/dev/null)
    echo "  github $r: ${runs:-no runs}; BOT_TOKEN $([ "$secret" = 1 ] && echo set || echo MISSING)"
    [ -n "$prs" ] && echo "$prs" | sed 's/^/    open PR /'
  done
elif [ "$offline" != --offline ]; then
  echo "  github: gh not logged in (gh auth login as vspsecond)"
fi
exit 0
