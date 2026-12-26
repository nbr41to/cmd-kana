#!/bin/sh
set -eu

project_dir=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$project_dir"
MACOSX_DEPLOYMENT_TARGET=${MACOSX_DEPLOYMENT_TARGET:-11.0}
export MACOSX_DEPLOYMENT_TARGET

python3 scripts/check-release.py
python3 -m unittest discover -s tests -p 'test_release.py'

mkdir -p target/tests
cc -std=c11 -Wall -Wextra -Werror app/update_version_test.c -o target/tests/update-version
target/tests/update-version
xcrun clang -fobjc-arc -fblocks app/updater_test.m -framework Cocoa -framework Security \
    -larchive -o target/tests/updater
target/tests/updater

if [ -n "${CARGO:-}" ]; then
    cargo_bin=$CARGO
elif command -v cargo >/dev/null 2>&1; then
    cargo_bin=cargo
else
    cargo_bin="$HOME/.cargo/bin/cargo"
fi

"$cargo_bin" fmt --all -- --check
"$cargo_bin" test --locked
"$cargo_bin" clippy --all-targets --locked -- -D warnings
CARGO="$cargo_bin" ./scripts/package.sh

codesign --verify --deep --strict target/release/cmd-kana.app
plutil -lint target/release/cmd-kana.app/Contents/Info.plist
echo "Release checks passed."
