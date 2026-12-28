# jAuthX legacy Java client

Desktop TOTP client derived from [Harvard JAuth](https://github.com/harvardinformatics/JAuth). See LICENSE and the original README for attribution. The historical download and installer instructions in README refer to upstream releases.

The current LCD uses a newly generated background and [Digital-7 Mono 1.02](https://www.1001fonts.com/digital-7-font.html) by Sizenko Alexander (Style-7). The font has [its own license](../JAuth/fonts/Digital-7.txt). The font and LCD photo references in the upstream README describe the earlier display.

## Use

Open Edit with the app PIN in file mode or authenticate with macOS in Keychain mode. Each row has an account name, Base32 secret, optional prefix and optional suffix. Copy puts the prefix, six digits and suffix on the system clipboard. Clipboard history can retain this value. Show expands the window to show the current codes. The account name and code each occupy half of the copy button. Click either half to copy. Click ↑ to display that account in the main window without copying. A check mark identifies the selected account. Next in the compact view previews the following interval.

Export in Edit saves the rows in a password-encrypted transfer file. Choose a unique passphrase of at least 12 characters. Import skips existing names and stages the other rows in the editor. Review and save. The receiving computer keeps its own editor PIN. Keep a verified backup before migrating. The transfer uses PBKDF2-HMAC-SHA256 (600,000 iterations, 16-byte salt) and AES-256-GCM with a fresh 12-byte nonce.

## Window size

The compact window keeps the original 35:12 aspect ratio, rounding the width to the nearest logical pixel. It measures 233 × 80 at 100% zoom and 350 × 120 at 150%. Desktop scaling and manual zoom are independent. Drag the diagonal grip in its lower-right corner to resize, or right-click the display and select 100–200%. Select 100% to reset. The app stores the percentage in .jauthx-zoom in the data folder. Show and Hide change only the list below the display.

## Import a setup QR

In Edit, choose QR file… for a screenshot, or Paste QR for a copied image or one copied image file. Ctrl+V on Windows and Command+V on macOS work in the editor, including while typing in a field. Text paste still works in fields. Check the account name and press OK. Set an optional prefix and suffix, then Save. Existing names are never silently replaced.

Use a standard otpauth://totp setup QR (SHA1, six digits, 30 seconds). HOTP and Google Authenticator bulk migration codes are unsupported. Crop around the QR if detection fails. Screenshots are decoded locally in memory. The original file and clipboard are left untouched. Treat them as sensitive.

The builds include ZXing Core 3.5.3 from Maven Central, licensed under [Apache 2.0](../jars/ZXing-LICENSE.txt). SHA-256 of the dependency is 8d8064c1636fdaef7189dd9055c7d59950a8940a12f2293956446ec3c109fd82.

## Local data

The app reads JAuth_Save and JAuth_KS from the home directory if there are no jAuthX files. New saves use JAuthX_Save and JAuthX_KS. Keep both private. The editor PIN controls the UI. It does not protect against someone copying both files. Use JAUTH_HOME to select a separate existing directory for tests. This disables Keychain.

On macOS choose macOS Keychain in Edit and save. The .jauthx-keychain marker in the home directory selects this mode. Each time you open Edit, macOS requests device owner authentication. Cancelling keeps Edit closed. The main display still loads codes at startup. This build does not sync through iCloud.

In file mode, open Edit and click Change PIN… to open a separate dialog. Enter the new value twice and click OK, then Save in Edit. Cancel in Edit discards the change. The button is disabled while macOS Keychain is selected. Newly set PINs are stored as a salted PBKDF2-HMAC-SHA256 verifier inside the encrypted JAuthX_Save payload. Older PINs still work and keep their original representation until changed. The app PIN is excluded from exports. Older app versions do not understand new PIN verifiers.

In Keychain Access, select the login keychain and search for `jAuthX — accounts-v3` (service `com.vabavia.jauthx`). A single generic password contains the ordered accounts in UTF-8 text. Show Password exposes **all** account names, Base32 secrets, prefixes, suffixes and the file-mode PIN or verifier together. Avoid sharing the contents or screenshots. The main window reads one item at startup. macOS may ask for access again when the app signature changes.

The first Keychain load migrates the old binary item or individual entries. It verifies the readable record before removing the old items. The one-time migration may require permission to read older records. To migrate a retained Keychain copy while files are selected, quit the app and use `open -W /Applications/Jauth.app --args --migrate-keychain`. This does not change which store is active.

Switching to Keychain leaves existing files on disk. Uncheck macOS Keychain and save to return to the app PIN. The app moves previous jAuthX files to a private .jauthx-backup-* folder in your home directory and verifies the new pair before switching. Keychain entries remain. An identical set can be reused. Switching storage will not overwrite a different set. Keep an encrypted export before switching.

## Build from a clean checkout

Follow the [font setup](../rust/README.md#supply-the-font) first. See the [Java distribution notices](java-notices.md). Use a 64-bit JDK 21 with jpackage. Each archive includes Java. Build locally on the target platform.

- Windows x64 with JAVA_HOME set to the JDK folder — run build-windows.cmd. Extract dist/jAuthX-Windows-x64.zip before launching jAuthX.exe. Keep the app and runtime folders together.
- Apple silicon with Xcode command line tools and arm64 JDK 21 — run bash build-mac.sh. Extract dist/jAuthX-mac-arm64.zip. The build is ad hoc signed for local testing. Distribution signing and notarization are separate steps.

The earlier build-native.cmd, Inno Setup project and install4j configuration are retained for reference. They have not been validated with the new features. Use the two scripts above for this version.

## Test

Compile tests/PrefixTest.java, tests/QrTest.java and JAuth/AuthenticatorGUI.java with javac --release 11 -encoding UTF-8 -cp "jars/zxing-core-3.5.3.jar;." -d .build/classes on Windows. Use a colon instead of a semicolon on macOS. Create an empty temporary directory named prefix-test- followed by a unique identifier. Set both JAUTH_HOME and the JVM property user.home to that directory. Run JAuth.PrefixTest with .build/classes, jars/zxing-core-3.5.3.jar and the repository root on the classpath. This Swing test requires a desktop and writes only synthetic data into the test directory.
