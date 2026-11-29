#!/usr/bin/env bash
# One-time (and safe to repeat) setup of the poe-trade-fork workspace:
# identity, hooks, line endings and remotes in every clone, plus the workspace
# CLAUDE.md and the skills junction. See docs/CONVENTIONS.md.
# Usage (Git Bash): bash exile-lens/scripts/setup-workspace.sh
set -euo pipefail

hub=$(cd "$(dirname "$0")/.." && pwd)
ws=$(cd "$hub/.." && pwd)
email=362398084+vspsecond@users.noreply.github.com

configure() { # <clone dir> [upstream url]
  local dir=$1 upstream=${2:-}
  [ -e "$dir/.git" ] || { echo "skip $dir (not cloned)"; return; }
  git -C "$dir" config user.name vspsecond
  git -C "$dir" config user.email "$email"
  git -C "$dir" config core.hooksPath .githooks
  # gh must target our repo, never the upstream one (it guesses from remotes).
  if command -v gh >/dev/null; then
    local origin
    origin=$(git -C "$dir" remote get-url origin | sed -E 's#^https://github.com/##; s#\.git$##')
    (cd "$dir" && gh repo set-default "$origin" >/dev/null 2>&1) || true
  fi
  # Byte-for-byte checkouts: the forks keep upstream's own line endings.
  if [ "$(git -C "$dir" config core.autocrlf || true)" != false ]; then
    git -C "$dir" config core.autocrlf false
    if [ -z "$(git -C "$dir" status --porcelain --untracked-files=no)" ]; then
      git -C "$dir" rm -r --cached --quiet . && git -C "$dir" reset --hard --quiet
    else
      echo "  $dir has local changes: re-checkout skipped, run 'git reset --hard' after committing"
    fi
  fi
  if [ -n "$upstream" ]; then
    git -C "$dir" remote get-url upstream >/dev/null 2>&1 || git -C "$dir" remote add upstream "$upstream"
    # Never push to upstream by accident.
    git -C "$dir" remote set-url --push upstream DISABLED
  fi
  echo "ok   $dir"
}

[ -e "$ws/awakened-poe-trade" ] || git clone -b lite https://github.com/vspsecond/awakened-poe-trade.git "$ws/awakened-poe-trade"
[ -e "$ws/exiled-exchange-2" ] || git clone -b lite https://github.com/vspsecond/exiled-exchange-2.git "$ws/exiled-exchange-2"
git -C "$hub" submodule update --init

configure "$hub"
configure "$ws/awakened-poe-trade" https://github.com/SnosMe/awakened-poe-trade.git
configure "$ws/exiled-exchange-2" https://github.com/kvan7/Exiled-Exchange-2.git
configure "$hub/frontends/poe1" https://github.com/SnosMe/awakened-poe-trade.git
configure "$hub/frontends/poe2" https://github.com/kvan7/Exiled-Exchange-2.git

# Workspace-level Claude Code files (the workspace folder is not a repo):
# always refreshed from the versioned copies in exile-lens/workspace/.
mkdir -p "$ws/.claude"
cp "$hub/workspace/CLAUDE.md" "$ws/CLAUDE.md"
cp "$hub/workspace/settings.json" "$ws/.claude/settings.json"
echo "ok   $ws/CLAUDE.md, $ws/.claude/settings.json (session status hook)"
if [ ! -e "$ws/.claude/skills" ]; then
  # A junction: one copy of the skills, versioned in exile-lens.
  cmd //c mklink //J "$(cygpath -w "$ws/.claude/skills")" "$(cygpath -w "$hub/.claude/skills")" >/dev/null
  echo "ok   $ws/.claude/skills -> exile-lens/.claude/skills"
fi
