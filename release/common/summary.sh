#!/usr/bin/env bash
# Record artifact version and SHA-256 checksum (appends to GITHUB_STEP_SUMMARY when running in CI).
set -euo pipefail
title="${1:?title is required}"
version="${2:?version is required}"
artifact="${3:?artifact path is required}"
variant="${4:-}"

if command -v sha256sum >/dev/null 2>&1; then
  sha256="$(sha256sum "$artifact" | awk '{print $1}')"
else
  sha256="$(shasum -a 256 "$artifact" | awk '{print $1}')"
fi

summary="$(
  echo "### ${title}"
  echo "- Version: \`${version}\`"
  if [[ -n "$variant" ]]; then
    echo "- Variant: ${variant}"
  fi
  echo "- Artifact: \`$(basename "$artifact")\`"
  echo "- SHA-256: \`${sha256}\`"
)"

echo "$summary"
if [[ -n "${GITHUB_STEP_SUMMARY:-}" ]]; then
  printf '%s\n' "$summary" >> "$GITHUB_STEP_SUMMARY"
fi
