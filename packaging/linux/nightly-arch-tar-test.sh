#!/usr/bin/env bash
# Validate the staged Arch launcher without building or opening Veloce Studio.
set -euo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
stage="$work/source"
dst="$work/dist"
base=veloce-0.0.1-nightly.1-linux-x86_64
mkdir -p "$stage/bin" "$dst" "$work/extract"

# A local argv recorder stands in for the compiled binaries. It never opens a UI.
cat >"$stage/bin/veloce" <<'RECORDER'
#!/bin/sh
printf '<%s>\n' "$@"
RECORDER
chmod 755 "$stage/bin/veloce"
cp "$stage/bin/veloce" "$stage/bin/veloce-cli"

bash "$HERE/nightly-arch-tar.sh" "$stage" "$work/stage" "$dst" "$base"
tar -xzf "$dst/$base.tar.gz" -C "$work/extract"
bin="$work/extract/$base/bin"
# Simulate the existing Arch bin-tree copy and public launcher rename.
mkdir -p "$work/installed"
cp -R "$bin" "$work/installed/bin"
bin="$work/installed/bin"
mv "$bin/veloce" "$bin/veloce-nightly"
mv "$bin/veloce-cli" "$bin/veloce-nightly-cli"

[[ ! -e "$stage/bin/.veloce-nightly" ]]
cmp "$stage/bin/veloce" "$bin/.veloce-nightly/veloce"
cmp "$stage/bin/veloce-cli" "$bin/veloce-nightly-cli"
expect() {
  expected="$1"
  shift
  actual=$(PATH="$bin:$PATH" veloce-nightly "$@")
  if [[ "$actual" != "$expected" ]]; then
    printf 'expected:\n%s\nactual:\n%s\n' "$expected" "$actual" >&2
    exit 1
  fi
}
# A launch starts the GUI with the Launcher's private profile, as the deb, rpm, AppImage, Flatpak
# and tarball launchers do; a version query and an existing protocol pass through untouched.
# The data folder is this test's own, so the launcher creates nothing in the caller's.
export XDG_DATA_HOME="$work/data with space"
profile="$(cd "$work" && pwd -P)/data with space/veloce-nightly/profile"
expect "$(printf '<%s>\n' --launch-profile nightly-v1 --profile-root "$profile" -- 'clip with spaces.veloce' '--other-name.veloce')" \
  'clip with spaces.veloce' '--other-name.veloce'
expect "$(printf '<%s>\n' --launch-profile nightly-v1 --profile-root "$profile" -- 'clip with spaces.veloce')" \
  -- 'clip with spaces.veloce'
expect '<--version>' --version
expect '<-V>' -V
expect '<--help>' --help
expect "$(printf '<%s>\n' --launch-profile nightly-v1 --profile-root /launcher/profile --version)" \
  --launch-profile nightly-v1 --profile-root /launcher/profile --version

echo "PASS: Arch Nightly handoff starts the GUI with the Launcher profile and preserves arguments"
