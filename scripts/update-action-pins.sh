#!/usr/bin/env bash
# Keeps the pinned GitHub Actions current. Every workflow step names an action
# by commit hash, so a moved or hijacked tag cannot change our builds:
#   uses: owner/repo@<40-hex sha> # v1.2.3        -> newest v1.x.y release
#   uses: owner/repo@<40-hex sha> # stable branch -> head of that branch
# Never jumps to a new major version (do that by hand). Prints what changed.
# Needs gh with a token (GH_TOKEN). Run weekly by deps.yml; locally:
#   bash scripts/update-action-pins.sh
set -euo pipefail
cd "$(dirname "$0")/.."

grep -hoE 'uses: [A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+@[0-9a-f]{40} # [^ ]+( branch)?' .github/workflows/*.yml |
  sort -u | while read -r _ action _ ref kind; do
    repo=${action%@*}
    old=${action#*@}
    if [ "$kind" = branch ]; then
      label="$ref branch"
      new=$(gh api "repos/$repo/commits/$ref" --jq .sha)
    else
      major=${ref%%.*}
      label=$(gh api "repos/$repo/git/matching-refs/tags/$major." --jq '.[].ref' |
        sed 's#^refs/tags/##' | grep -E "^$major\.[0-9]+\.[0-9]+$" | sort -V | tail -1)
      [ -n "$label" ] || { echo "$repo: no $major.x.y release found, kept" >&2; continue; }
      new=$(gh api "repos/$repo/commits/$label" --jq .sha)
    fi
    [ "$new" = "$old" ] && continue
    echo "$repo $ref -> $label"
    sed -i "s|$repo@$old # $ref\( branch\)\{0,1\}$|$repo@$new # $label|" .github/workflows/*.yml
  done
