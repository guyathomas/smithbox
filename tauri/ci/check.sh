#!/bin/sh
# All checks before a merge, on Linux: sh tauri/ci/check.sh
# Cross-checks non-app crates for Windows and macOS. The manual tauri.yml workflow also builds the native desktop apps
# and tests their portable packages on each system.
# Needs the libraries in docs/HANDOVER.md, `pnpm install --frozen-lockfile` in ui/, and a Chromium: Playwright's own, or the
# one that PLAYWRIGHT_CHROMIUM names. Browser tests use port 1431. A sparse checkout needs all of
# src/Smithbox.Data/Assets and src/Smithbox.Tests/Golden.
# The tests of the 3D view need a graphics card, for which Mesa's software one is enough. Without any they are skipped.
cd "$(dirname "$0")/.." || exit 1
root=$PWD
logs=$(mktemp -d)
failed=$logs/failed

step() {
  name=$1
  shift
  start=$(date +%s)
  if "$@" >> "$logs/$name.log" 2>&1; then
    echo "ok      $name ($(($(date +%s) - start)) s)"
  else
    echo "$name" >> "$failed"
    echo "FAILED  $name: $logs/$name.log"
    grep -E "^test .* FAILED|panicked at|^error" "$logs/$name.log" | head -n 20
    tail -n 40 "$logs/$name.log"
  fi
}

other_system() {
  target=$1
  key=$(echo "$target" | tr - _)
  rustup target add "$target" &&
    env "CC_$key=$root/ci/no-cc.sh" "CXX_$key=$root/ci/no-cc.sh" "AR_$key=$root/ci/no-cc.sh" \
      cargo clippy --workspace --exclude app --all-targets --locked --target "$target" -- -D warnings
}

page() {
  cd ui || exit 1
  step ui-format pnpm format:check
  step ui-types pnpm check
  step ui-tests pnpm test
  step ui-build pnpm build
}

if [ -n "${SMITHBOX_REQUIRE_GPU:-}" ] || [ -n "${VK_DRIVER_FILES:-}${VK_ADD_DRIVER_FILES:-}${VK_ICD_FILENAMES:-}" ] ||
    [ -n "$(find /usr/share/vulkan/icd.d /etc/vulkan/icd.d -name '*.json' 2> /dev/null)" ]; then
  # Then they fail instead of being skipped
  export SMITHBOX_REQUIRE_GPU=1
else
  no_card="SKIPPED 3D tests: no graphics card (apt install mesa-vulkan-drivers vulkan-validationlayers)"
  echo "$no_card"
fi

step packages sh ci/check-packages.sh
step names sh ci/check-names.sh
step format cargo fmt --all --check
(page) &
step lint cargo clippy --workspace --all-targets --locked -- -D warnings
step windows other_system x86_64-pc-windows-msvc
step macos other_system aarch64-apple-darwin
step tests cargo test --workspace --exclude app --locked --no-fail-fast
step headless cargo build --locked -p headless
wait
(cd ui && step browser pnpm e2e --trace off)

# Again, where it is seen
[ -z "$no_card" ] || echo "$no_card"
if [ -s "$failed" ]; then
  echo "Not ready to merge."
  exit 1
fi
echo "All checks passed for $(git rev-parse --short HEAD)$(test -z "$(git status --porcelain)" || echo ', with changes that are not committed')."
rm -r "$logs"
