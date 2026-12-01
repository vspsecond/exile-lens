#!/usr/bin/env bash
# CHANGELOG.md and version helper: the [Unreleased] sections decide the next
# SemVer version (Breaking = major, Added/Changed = minor, Fixed/Updated = patch).
# Sections under "## [Unreleased]" decide the next version:
#   Breaking -> major, Added or Changed -> minor, Fixed, Updated or anything else -> patch.
#
#   changelog.sh add <Section> "<entry>"  add "- entry" under that Unreleased section
#   changelog.sh plan                     print "<level> <next version>", or "none"
#   changelog.sh release                  Unreleased -> "## X.Y.Z - date", set X.Y.Z in
#                                         Cargo.toml, Cargo.lock, tauri.conf.json; print X.Y.Z
#   changelog.sh notes <X.Y.Z>            print the entries of that version
#   changelog.sh current                  print the version in tauri.conf.json
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
log=$root/CHANGELOG.md
conf=$root/src-tauri/tauri.conf.json
cargo=$root/src-tauri/Cargo.toml
lock=$root/src-tauri/Cargo.lock

current() { sed -n 's/^  "version": "\([0-9]*\.[0-9]*\.[0-9]*\)".*/\1/p' "$conf" | head -1; }

unreleased() { awk '/^## \[Unreleased\]/ { f = 1; next } /^## / { f = 0 } f' "$log"; }

level() {
  unreleased | awk '
    /^### / { s = $2; next }
    /^- / { n[s]++; total++ }
    END {
      if (n["Breaking"]) print "major"
      else if (n["Added"] || n["Changed"]) print "minor"
      else if (total) print "patch"
      else print "none"
    }'
}

next_version() { # <level>
  local major minor patch
  IFS=. read -r major minor patch <<< "$(current)"
  case $1 in
    major) echo "$((major + 1)).0.0" ;;
    minor) echo "$major.$((minor + 1)).0" ;;
    patch) echo "$major.$minor.$((patch + 1))" ;;
  esac
}

set_version() { # <new>
  local cur new=$1
  cur=$(current)
  sed -i "0,/^version = \"$cur\"/s//version = \"$new\"/" "$cargo"
  sed -i "s/^  \"version\": \"$cur\"/  \"version\": \"$new\"/" "$conf"
  perl -0pi -e "s/(name = \"exile-lens\"\nversion = \")\Q$cur\E\"/\${1}$new\"/" "$lock"
  grep -q "^version = \"$new\"" "$cargo" && [ "$(current)" = "$new" ] &&
    grep -A1 '^name = "exile-lens"$' "$lock" | grep -q "version = \"$new\"" ||
    { echo "could not set version $new everywhere" >&2; exit 1; }
}

case ${1:-} in
  add)
    section=$2 entry=$3
    awk -v sec="### $section" -v entry="- $entry" '
      /^## \[Unreleased\]/ { print; inrel = 1; next }
      inrel && /^## / { if (!done) { print sec; print entry; print "" } inrel = 0; done = 1 }
      inrel && $0 == sec { print; print entry; done = 1; next }
      { print }
      END { if (inrel && !done) { print ""; print sec; print entry } }' "$log" > "$log.tmp"
    mv "$log.tmp" "$log"
    ;;
  plan)
    l=$(level)
    if [ "$l" = none ]; then echo none; else echo "$l $(next_version "$l")"; fi
    ;;
  release)
    l=$(level)
    [ "$l" = none ] && { echo "nothing under [Unreleased]" >&2; exit 1; }
    new=$(next_version "$l")
    awk -v head="## $new - $(date -u +%Y-%m-%d)" '
      /^## \[Unreleased\]/ { print; print ""; print head; next } { print }' "$log" > "$log.tmp"
    mv "$log.tmp" "$log"
    set_version "$new"
    echo "$new"
    ;;
  notes)
    awk -v v="$2" '$0 ~ "^## " v " " { f = 1; next } /^## / { f = 0 } f' "$log" | sed '/./,$!d'
    ;;
  current) current ;;
  *) sed -n '2,13p' "$0"; exit 1 ;;
esac
