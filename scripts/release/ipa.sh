#!/usr/bin/env bash
# Builds the iPhone app and packs it as an unsigned .ipa, which AltStore signs when it installs it.
# Needs macOS with Xcode, Flutter and `rustup target add aarch64-apple-ios`.
# Usage: scripts/release/ipa.sh out.ipa [flutter build options]
set -euo pipefail

out=${1:?usage: scripts/release/ipa.sh out.ipa [flutter build options]}
shift
mkdir -p "$(dirname "$out")"
out="$(cd "$(dirname "$out")" && pwd)/$(basename "$out")"

cd "$(dirname "$0")/../../apps/ios"
flutter build ios --release --no-codesign "$@"

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir "$work/Payload"
cp -R build/ios/iphoneos/Runner.app "$work/Payload/"
# A binary for the wrong processor would only fail on the phone.
test "$(lipo -archs "$work/Payload/Runner.app/Runner")" = arm64
rm -f "$out"
(cd "$work" && zip -qry "$out" Payload)
echo "Built $out"
