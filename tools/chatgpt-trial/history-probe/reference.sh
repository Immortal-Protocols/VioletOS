#!/usr/bin/env bash
set -eo pipefail
scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT
git init --quiet --bare --object-format=sha1 "$scratch/reference.git"
export GIT_DIR="$scratch/reference.git"
export GIT_AUTHOR_NAME="Violet QA" GIT_AUTHOR_EMAIL="test@example.com" GIT_COMMITTER_NAME="Violet QA" GIT_COMMITTER_EMAIL="test@example.com" GIT_AUTHOR_DATE="1700000000 +0000" GIT_COMMITTER_DATE="1700000000 +0000"
parent=()
for edit in first second first; do
  b=$(printf 'print("%s")\n' "$edit"|git hash-object --stdin -w)
  t=$(printf '100644 blob %s\tmain.py\n' "$b"|git mktree)
  c=$(printf 'QA edit\n'|git commit-tree "$t" "${parent[@]}")
  parent=(-p "$c")
  echo "$c"
done
