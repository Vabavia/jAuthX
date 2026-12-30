#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")"
export MACOSX_DEPLOYMENT_TARGET=${MACOSX_DEPLOYMENT_TARGET:-13.0}
variant=default
if [[ $# -eq 2 && $1 == --features && $2 == nostartpin ]]; then
    variant=nostartpin
elif [[ $# -ne 0 ]]; then
    echo "Usage: bash build-mac.sh [--features nostartpin]" >&2
    exit 2
fi
cargo build --release --locked "$@"
mkdir -p target
work=$(mktemp -d "$PWD/target/jauthx-package.XXXXXXXX")
app="$work/jAuthX Rust.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" dist
cp "${CARGO_TARGET_DIR:-target}/release/jauthx-rs" "$app/Contents/MacOS/jAuthX-Rust"
cp ../JAuth/logo/logo.icns "$app/Contents/Resources/jAuthX.icns"
cp ../JAuth/fonts/Digital-7.txt "$app/Contents/Resources/Digital-7.txt"
cp ../LICENSE THIRD-PARTY-NOTICES.txt "$app/Contents/Resources/"
cat > "$app/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
<key>CFBundleName</key><string>jAuthX Rust</string>
<key>CFBundleExecutable</key><string>jAuthX-Rust</string>
<key>CFBundleIdentifier</key><string>com.vabavia.jauthx</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleIconFile</key><string>jAuthX.icns</string>
<key>CFBundleShortVersionString</key><string>0.2.1</string>
<key>CFBundleVersion</key><string>3</string>
<key>LSMinimumSystemVersion</key><string>13.0</string>
<key>NSHighResolutionCapable</key><true/>
<key>NSPrincipalClass</key><string>NSApplication</string>
</dict>
</plist>
PLIST
plutil -lint "$app/Contents/Info.plist"
codesign --force --sign "${SIGN_IDENTITY:--}" --timestamp=none "$app"
codesign --verify --strict --deep -R='identifier "com.vabavia.jauthx"' "$app"
archive="jAuthX-Rust-mac-$(uname -m)-$variant.zip"
(cd "$work" && /usr/bin/zip -q -X -r "$archive" "jAuthX Rust.app")
mv "$work/$archive" "dist/$archive"
printf '%s\n' "$app"
