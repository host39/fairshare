#!/usr/bin/env bash
set -euo pipefail
script="$(cd "$(dirname "$0")" && pwd)/ci-scope.sh"
if [[ $# == 0 ]]; then
  bash "$0" sha1
  bash "$0" sha256
  exit
fi
fixture=$(mktemp -d)
trap 'rm -rf -- "$fixture"' EXIT
cd "$fixture"
git init -q --object-format="$1"
git config user.name 'Scope test'
git config user.email 'scope@example.test'
git config commit.gpgsign false

commit() {
  git add -A
  git commit -qm fixture
}
expect() {
  local actual
  actual=$(bash "$script" "$1" "$2" | cut -d= -f2 | paste -sd ' ')
  if [[ "$actual" != "$3" ]]; then
    printf 'Expected rust, app, markdown and image flags %s, got %s\n' "$3" "$actual" >&2
    exit 1
  fi
}

mkdir -p apps/api apps/web/lib packages/contracts spec
touch README.md
commit
base=$(git rev-parse HEAD)
full='true true true true'
expect workflow_dispatch "$base" "$full"
expect push invalid "$full"
expect pull_request "$base" "$full"
touch apps/api/server.rs
commit
expect pull_request "$base" 'true false false false'
expect pull_request "${base:0:32}" "$full"
if [[ "$1" == sha256 ]]; then
  expect pull_request "${base:0:40}" "$full"
fi
git mv apps/api/server.rs apps/web/lib/main.dart
commit
expect push HEAD "$full"
expect push "$(git rev-parse HEAD^)" 'true true false false'
git rm -q apps/web/lib/main.dart
commit
expect push "$(git rev-parse HEAD^)" 'false true false false'
touch spec/vectors.json
commit
expect push "$(git rev-parse HEAD^)" 'true true false false'
touch packages/contracts/schema.rs
commit
expect push "$(git rev-parse HEAD^)" 'true false false false'
touch apps/api/Dockerfile
commit
expect push "$(git rev-parse HEAD^)" 'false false false true'
touch 'new notes.md'
commit
expect push "$(git rev-parse HEAD^)" 'false false true false'
touch Cargo.lock
commit
expect push "$(git rev-parse HEAD^)" 'true true false true'
mkdir -p packages/vault
touch packages/vault/Cargo.toml
commit
expect push "$(git rev-parse HEAD^)" 'true true false true'
touch unknown
commit
expect push "$(git rev-parse HEAD^)" "$full"
