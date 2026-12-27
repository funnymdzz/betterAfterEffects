#!/usr/bin/env bash
# publish-log.sh <branch> <files...>: puts the files on a branch of their own (one commit,
# replaced every time), so that a run can be read without signing in to GitHub.
set -euo pipefail
branch="$1"
shift
work="$(mktemp -d)"
for file in "$@"; do
  [[ -e "$file" ]] && cp "$file" "$work/"
done
cd "$work"
git init -q
git config user.name "github-actions[bot]"
git config user.email "41898282+github-actions[bot]@users.noreply.github.com"
git add -A
git commit -q --allow-empty -m "Run $GITHUB_RUN_ID of $GITHUB_SHA"
git push -q -f "https://x-access-token:$GITHUB_TOKEN@github.com/$GITHUB_REPOSITORY.git" "HEAD:refs/heads/$branch"
