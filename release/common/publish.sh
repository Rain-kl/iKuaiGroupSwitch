#!/usr/bin/env bash
# Publish downloaded build artifacts as a GitHub Release tagged with the commit hash.
set -euo pipefail
assets_dir="${1:?assets directory is required}"
full_sha="${2:-${GITHUB_SHA:-}}"

root="$(cd "$(dirname "$0")/../.." && pwd)"
version="$("$root/release/common/version.sh")"

if [[ -z "$full_sha" ]]; then
  full_sha="$(git -C "$root" rev-parse HEAD)"
fi

if [[ ! -d "$assets_dir" ]]; then
  echo "publish: assets directory does not exist: $assets_dir" >&2
  exit 1
fi

(
  cd "$assets_dir"
  rm -f SHA256SUMS.txt
  shopt -s nullglob
  asset_files=(*)
  if (( ${#asset_files[@]} == 0 )); then
    echo "publish: no assets found in $assets_dir" >&2
    exit 1
  fi
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum -- "${asset_files[@]}" > SHA256SUMS.txt
  else
    shasum -a 256 -- "${asset_files[@]}" > SHA256SUMS.txt
  fi
)

shopt -s nullglob
release_files=("$assets_dir"/*)
tag="$version"
title="iKuaiGroupSwitch ${version}"
notes="$(
  echo "Automated build from commit \`${full_sha}\`."
  echo ""
  echo "| File | SHA-256 |"
  echo "| :--- | :--- |"
  while read -r hash name; do
    name="${name#\*}"
    echo "| \`${name}\` | \`${hash}\` |"
  done < "$assets_dir/SHA256SUMS.txt"
)"

if gh release view "$tag" >/dev/null 2>&1; then
  gh release upload "$tag" "${release_files[@]}" --clobber
  gh release edit "$tag" --title "$title" --notes "$notes" --latest
else
  gh release create "$tag" "${release_files[@]}" \
    --target "$full_sha" \
    --title "$title" \
    --notes "$notes" \
    --latest
fi
