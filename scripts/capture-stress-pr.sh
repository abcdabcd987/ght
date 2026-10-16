#!/usr/bin/env bash
# Public, unauthenticated, read-only fixture capture. Requires gh and jq.
set -euo pipefail
dest="${1:?usage: bash scripts/capture-stress-pr.sh OUTPUT_DIRECTORY}"
mkdir -p "$dest"
route="repos/flashinfer-ai/flashinfer/pulls/6584"
api() { GH_HOST=github.com gh api --hostname github.com -H 'Authorization:' "$@"; }
api "$route" > "$dest/header.json"
api --paginate --slurp "$route/files?per_page=100" > "$dest/pages.json"
api "$route" > "$dest/header-after.json"
jq -e -n --slurpfile a "$dest/header.json" --slurpfile b "$dest/header-after.json" \
  '$a[0].head.sha == $b[0].head.sha and $a[0].base.sha == $b[0].base.sha' > /dev/null
echo "Captured stable PR header and file pages in $dest (no discussion or credentials)."
