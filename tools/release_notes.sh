#!/usr/bin/env bash
# Prints the release notes for a tag: what is under its header in CHANGELOG.md,
# then every entry below it, down to the previous full release.
#
#   bash tools/release_notes.sh v1.9.0 [CHANGELOG.md]
#
# The rules are in https://github.com/NullAngst/Better_Changelogs
set -euo pipefail
shopt -s inherit_errexit

fail() {
  printf '%s\n' "$1" >&2
  exit 1
}

command -v awk >/dev/null 2>&1 || fail 'This needs awk.'
tag="${1:-}"
[ -n "$tag" ] || fail 'Say which tag, like: bash tools/release_notes.sh v1.9.0'
file="${2:-CHANGELOG.md}"
[ -r "$file" ] || fail "Cannot read $file."

# v0.0.0 is the test build from maintenance.md. It changes nothing, so it has
# no entry.
case "$tag" in
  v0.0.0-rc*)
    printf 'A test build to check the current packages. It gets deleted after.\n'
    exit 0
    ;;
esac

# The version sits between the first two " - " of a header. An entry that is
# not a release has its description there. Test releases (-rc1) do not end the
# notes, since a full release covers them too.
notes=$(awk -v tag="$tag" '
  /^## [0-9][0-9][0-9][0-9]\.[0-9][0-9]\.[0-9][0-9] - / {
    split($0, part, " - ")
    version = part[2]
    if (found && version ~ /^[vV]?[0-9]+(\.[0-9]+)+$/) exit
    if (!found && version == tag) { found = 1; next }
  }
  found
' "$file")

[ -n "$notes" ] || fail "$file has no entry for $tag. Its header has to look like this, with the version written exactly like the tag: ## YYYY.MM.DD - $tag - what is new"

# without the blank line that follows the header
printf '%s\n' "${notes#$'\n'}"
