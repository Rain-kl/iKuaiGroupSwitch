#!/usr/bin/env bash
# Print the build version derived from the current commit hash (override via APP_VERSION).
set -euo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"
if [[ -n "${APP_VERSION:-}" ]]; then
  printf '%s\n' "$APP_VERSION"
  exit 0
fi
git -C "$root" rev-parse --short=7 HEAD
