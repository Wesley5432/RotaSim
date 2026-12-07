#!/bin/sh
# Print the version of the checked-out commit: MAJOR.MINOR.PATCH.
#   MAJOR.MINOR  the VERSION file (edited by hand)
#   PATCH        the release tagged on this commit, or one more than the last release
#                v<MAJOR.MINOR>.* (0 when there is none yet), never under the number in
#                VERSION_FLOOR, if there is one (RotaSim's first release is 0.1.1: the
#                fork has none of openOMSI's tags to count from)
# See docs/VERSIONING.md. Needs the tags (CI: fetch-depth: 0).
set -eu
cd "$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)"
base=$(tr -d ' \r\n' < VERSION)
last() { git tag -l "$@" "v$base.*" 2>/dev/null | sed "s/^v$base\.//" | grep -E '^[0-9]+$' | sort -n | tail -1; }
n=$(last --points-at HEAD)
if [ -z "$n" ]; then
  n=$(last)
  if [ -n "$n" ]; then n=$((n + 1)); else n=0; fi
  floor=$(tr -d ' \r\n' < VERSION_FLOOR 2>/dev/null || true)
  case "$floor" in
    ''|*[!0-9]*) ;;
    *) [ "$n" -ge "$floor" ] || n=$floor ;;
  esac
fi
echo "$base.$n"
