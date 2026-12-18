#!/bin/sh
# Version of a build: v<commit date, UTC>-<commit hash>[-dirty], e.g. v20270101-adecb1a.
# `scripts/version.sh code` prints a number that grows with every commit (Android versionCode).
set -eu
cd "$(dirname "$0")/.."
git rev-parse --verify -q HEAD >/dev/null 2>&1 || { echo unknown; exit; }
if [ "${1:-}" = code ]; then
    echo $(($(git show -s --format=%ct HEAD) / 60))
    exit
fi
date=$(TZ=UTC0 git show -s --format=%cd --date=format-local:%Y%m%d HEAD)
dirty=$(git status --porcelain --untracked-files=no | head -c 1)
echo "v$date-$(git rev-parse --short=7 HEAD)${dirty:+-dirty}"
