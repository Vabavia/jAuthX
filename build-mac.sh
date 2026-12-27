#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")"
export JAVA_HOME="${JAVA_HOME:-$(/usr/libexec/java_home -v 21 -a arm64)}"
export PATH="$JAVA_HOME/bin:$PATH"
tmp=$(mktemp -d "$PWD/.build-mac.XXXXXXXX")
mkdir "$tmp/classes" "$tmp/input" "$tmp/output"
javac --release 11 -encoding UTF-8 -cp 'jars/*:.' -d "$tmp/classes" JAuth/AuthenticatorGUI.java
(cd "$tmp/classes" && jar xf "$OLDPWD/jars/forms-1.1.0.jar" com)
(cd "$tmp/classes" && jar xf "$OLDPWD/jars/zxing-core-3.5.3.jar" com)
jar cfm "$tmp/input/JAuth.jar" manifest -C "$tmp/classes" JAuth -C "$tmp/classes" com JAuth/fonts JAuth/logo jars/ZXing-LICENSE.txt
clang -dynamiclib -fobjc-arc -framework Foundation -framework Security -framework LocalAuthentication -I"$JAVA_HOME/include" -I"$JAVA_HOME/include/darwin" macos/Keychain.m -o "$tmp/input/libJAuthKeychain.dylib"
jpackage --type app-image --input "$tmp/input" --main-jar JAuth.jar --main-class JAuth.AuthenticatorGUI --name jAuthX --mac-package-identifier com.vabavia.jauthx --icon JAuth/logo/logo.icns --dest "$tmp/output" --add-modules java.desktop,java.logging,java.naming,jdk.crypto.ec
app="$tmp/output/jAuthX.app"
plist="$app/Contents/Info.plist"
plutil -replace NSHighResolutionCapable -bool YES "$plist"
codesign --force --deep --sign - "$app"
codesign --verify --deep --strict "$app"
mkdir -p dist
ditto -c -k --keepParent "$app" dist/jAuthX-mac-$(uname -m).zip
