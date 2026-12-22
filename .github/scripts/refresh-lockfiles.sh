#!/usr/bin/env bash
# Refresh Cargo.lock and package-lock.json within the ranges the manifests
# allow, and keep the two halves of Tauri on the same minor version.
#
# The halves do not rise together by themselves. Cargo keeps back every crate
# that needs a newer Rust than `rust-version`; npm knows nothing of that. Tauri
# 2.13 needs Rust 1.92, the project said 1.90, and so the refresh paired the
# crate 2.12 with the npm package 2.13 every week and packaging refused it.
#
# Rust is the half with the constraint, so npm follows it.
set -euo pipefail
cd "$(dirname "$0")/../.."

crate_version() {
  # The `version` line that follows `name = "tauri"` in Cargo.lock.
  awk '/^name = "tauri"\r?$/ { getline; gsub(/[^0-9.]/, "", $3); print $3; exit }' Cargo.lock
}
api_version() {
  node -p 'require("./apps/gui/package-lock.json").packages["node_modules/@tauri-apps/api"].version'
}
minor() { cut -d. -f1,2 <<<"$1"; }

cargo update
(cd apps/gui && npm update --package-lock-only --ignore-scripts)

crate=$(crate_version)
want=$(minor "$crate")
if [ "$(minor "$(api_version)")" != "$want" ]; then
  echo "::notice::tauri is at $crate, @tauri-apps/api at $(api_version); setting the npm half to $want. Is rust-version in Cargo.toml holding Tauri back?"
  cd apps/gui
  # Naming a version rewrites package.json too. Its range is right as it is:
  # put it back and let npm bring the lockfile's copy of it in line, which
  # leaves the locked version alone.
  manifest=$(mktemp)
  cp package.json "$manifest"
  npm install --package-lock-only --ignore-scripts "@tauri-apps/api@~$want.0"
  cat "$manifest" > package.json
  rm "$manifest"
  npm install --package-lock-only --ignore-scripts
  cd ../..
fi

if [ "$(minor "$(api_version)")" != "$want" ]; then
  echo "::error::tauri $crate and @tauri-apps/api $(api_version) are not on the same minor version"
  exit 1
fi
echo "tauri $crate, @tauri-apps/api $(api_version)"
