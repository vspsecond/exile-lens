#!/usr/bin/env bash
# Merges upstream master into a fork's lite branch and applies the fork's
# scripts/trimmed-paths.txt: `remove` paths are deleted again (upstream edits
# to them would otherwise conflict, and new upstream files there would come
# back), `keep` files get lite's version back. What is left to resolve by
# hand is listed at the end; the merge is not committed (check first).
# Run it inside a fork clone, on lite: bash ../exile-lens/scripts/merge-upstream.sh [ref]
set -euo pipefail

ref=${1:-upstream/master}
list=scripts/trimmed-paths.txt
cd "$(git rev-parse --show-toplevel)"
[ -f "$list" ] || { echo "No $list here: run this in a fork clone." >&2; exit 1; }
[ "$(git branch --show-current)" = lite ] || [ -n "${1:-}" ] ||
  { echo "Run this on lite (git switch lite)." >&2; exit 1; }
[ -z "$(git status --porcelain --untracked-files=no)" ] || { echo "Commit or stash your changes first." >&2; exit 1; }

[ "$ref" = upstream/master ] && git fetch --quiet --no-tags upstream master
n=$(git rev-list --count "HEAD..$ref")
[ "$n" -gt 0 ] || { echo "Nothing to merge: lite already has $ref."; exit 0; }
echo "Merging $n commits from $ref ..."
git -c core.autocrlf=false merge --no-ff --no-commit -m "Merge upstream master ($n commits)" "$ref" >/dev/null 2>&1 || true
git rev-parse -q --verify MERGE_HEAD >/dev/null || { echo "The merge did not start (see git status)." >&2; exit 1; }

removed=0 kept=0
while read -r kind path; do
  case "$kind" in
    remove)
      if [ -n "$(git ls-files -- "$path")" ]; then
        git rm -r -q -f -- "$path"; removed=$((removed + 1))
      fi
      rm -rf -- "$path" ;;
    keep)
      if ! git diff --quiet HEAD -- "$path" 2>/dev/null || [ -n "$(git ls-files -u -- "$path")" ]; then
        git -c core.autocrlf=false checkout HEAD -- "$path"; kept=$((kept + 1))
      fi ;;
  esac
done < <(sed 's/\r$//; /^[[:space:]]*#/d; /^[[:space:]]*$/d' "$list")
echo "Trim list: $removed removed path(s) dropped again, $kept kept file(s) restored."

conflicts=$(git diff --name-only --diff-filter=U)
if [ -n "$conflicts" ]; then
  echo "Resolve these by intent (upstream-sync skill), then git add them:"
  echo "$conflicts" | sed 's/^/  /'
else
  echo "No conflicts left."
fi
echo "Then: bash scripts/check.sh && git -c core.autocrlf=false commit --no-edit && git push origin lite"
