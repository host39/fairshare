#!/usr/bin/env bash
# Only skip checks for positively identified paths. Include both sides of renames.
set -eu

classify() (
  case "$1" in
    push|pull_request) ;;
    *) return 1 ;;
  esac
  [[ "$2" =~ ^[0-9a-f]{40}([0-9a-f]{24})?$ ]] || return 1
  # Only accept a full commit ID in this checkout's object format.
  [[ "$(git rev-parse --verify "$2^{commit}" 2>/dev/null)" == "$2" ]] || return 1
  git merge-base --is-ancestor "$2" HEAD 2>/dev/null || return 1

  paths=$(mktemp) || return 1
  trap 'rm -f -- "$paths"' EXIT
  git diff --no-renames --name-only -z "$2" HEAD -- > "$paths" || return 1
  [[ -s "$paths" ]] || return 1
  rust=false app=false markdown=false image=false
  while IFS= read -r -d '' path; do
    case "$path" in
      *.md) markdown=true ;;
      # Both ledgers run the same cases.
      spec/*) rust=true app=true ;;
      apps/api/Dockerfile|.dockerignore|deploy/*|scripts/release/*) image=true ;;
      # Rust that the app links.
      Cargo.lock|Cargo.toml|rust-toolchain.toml|packages/vault/*) rust=true app=true image=true ;;
      apps/api/Cargo.toml|apps/mcp/Cargo.toml|\
      packages/*/Cargo.toml|apps/api/src/bin/*|packages/database/migrations/*|packages/database/build.rs)
        rust=true image=true ;;
      .flutter-version|pubspec.yaml|pubspec.lock|scripts/build-vault.sh) app=true image=true ;;
      apps/apk/*|apps/ios/*|apps/web/*|packages/client/*|packages/ledger/*|analysis_options.yaml) app=true ;;
      apps/api/*|apps/mcp/*|packages/contracts/*|packages/core/*|packages/database/*|\
      packages/logger/*|packages/mcp/*|packages/middleware/*|packages/notifications/*|\
      packages/providers/*|packages/storage/*|rustfmt.toml)
        rust=true ;;
      *) return 1 ;;
    esac
  done < "$paths"
  printf 'rust=%s\napp=%s\nmarkdown=%s\nimage=%s\n' "$rust" "$app" "$markdown" "$image"
)

classify "${1-}" "${2-}" || printf 'rust=true\napp=true\nmarkdown=true\nimage=true\n'
