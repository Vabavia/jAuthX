# jAuthX Rust

Standalone client for Windows x64 and Apple silicon. Rust handles accounts, codes, transfers, QR and storage. Win32/GDI+ on Windows and AppKit/Core Graphics on macOS draw the compact display, zoom menu and account rows. PIN and Edit use system text controls. No GPUI or JVM is required.

The LCD uses a new 700 × 240 background and Digital-7 Mono 1.02 by Sizenko Alexander (Style-7). The [font terms](../JAuth/fonts/Digital-7.txt) allow use in freeware with credit. Commercial use has separate terms. The Windows executable includes the original notice as the DIGITAL7 resource. macOS bundles it in Contents/Resources.

## Try it

Launch with `--demo` to use synthetic accounts and a disposable editor PIN of `1234`. Demo mode does not load or save a vault. Copy and explicit exports still write to the clipboard and a file. On macOS use `open -n "jAuthX Rust.app" --args --demo`.

Use `--expanded` to start with Show open. You can combine it with `--demo`.

On first launch, enter or import accounts and choose Save. Windows first asks you to set and confirm the vault PIN. On macOS a new profile starts in Keychain. Clearing the Keychain checkbox prompts for a new file PIN twice. Cancel discards the draft. Changes to storage or the PIN apply only on Save.

For isolated file tests set `JAUTH_HOME` to an existing empty directory. The default build creates a `jauthx-public` subdirectory and never queries Keychain there. The `nostartpin` build uses `jauthx-rust` and requires the real local Keychain for macOS file storage. Use the default build or `--demo` for an isolated Mac test.

* Use `<` and `>` to cycle through accounts in either direction. Next previews the following 30-second interval. Copy copies the prefix, six digits and suffix. Asterisks mark the optional parts. Clipboard managers can retain copied values.
* Click `−` next to `x` to minimize to the Windows taskbar. On macOS the same button hides jAuthX like Command-H. Click its Dock icon to bring it back without a separate window thumbnail. The current account and list view are preserved.
* Show opens the account list. Click a row to copy its current code. Use ↑ to select the main account. Hide collapses the list.
* Drag the lower-right corner or right-click the display to set 100–200% zoom. The compact window is 233 × 80 logical pixels at 100% and 350 × 120 at 150%.
* On first launch, the main window opens near the upper-right corner of the work area, one window height from both edges. On small screens both margins shrink equally. Drag the window to choose where it opens next time. Windows and macOS restore the saved position if the whole window fits, otherwise they use the first-launch position. Demo runs leave the saved position alone.
* Edit uses the file PIN or macOS device owner authentication. Change PIN takes effect when you Save. The PIN is never exported.
* Use QR file or Paste QR for a screenshot. Ctrl+V or Command+V accepts an image or one copied file. Check the staged rows before saving. Standard otpauth TOTP with SHA1, six digits and a 30-second period is supported.

## Share accounts with Java on macOS

Both builds use the bundle identifier `com.vabavia.jauthx`. When Java is already running, launch the Rust build explicitly with `open -n "/Applications/jAuthX Rust.app"`.

Both variants use the same local generic password as Java, `com.vabavia.jauthx / accounts-v3`. A new macOS profile defaults to this record. The app remembers the choice in `use-keychain` after a successful read or first save. A missing previously selected record results in an error. macOS may ask you to allow access. Edit for existing Keychain accounts requires Touch ID or your Mac password. Opening the profile never rewrites the shared account record.

Both clients read the record at startup. Reopen the other client after saving changes. Avoid simultaneous edits. Each client checks for changes before saving. Storage preferences and zoom are separate. Switching Rust to files leaves Java's marker and Keychain data intact. A Rust file profile or a previous Rust-only Keychain profile takes precedence over automatic setup. An older Rust marker containing `1` selects `com.vabavia.jauthx.rust / accounts-v3`.

## Transfer between separate profiles

In Edit, export a new encrypted `.jauthx` with a unique transfer password of at least 12 characters. In the other client, choose Import, enter the transfer password, review the rows and Save. Existing names are skipped. Protect the file and its password. Check codes before retiring a previous profile.

File profiles remain separate. Rust does not open Java keystores or modify Java saves. The transfer format uses the Java modified UTF-8 account encoding, PBKDF2-HMAC-SHA256 with 600,000 iterations, and AES-256-GCM.

## Storage

| Build | Windows | macOS Keychain (default) | macOS file |
|---|---|---|---|
| Default | PIN at startup and Edit | System Keychain access at startup, device authentication for Edit | PIN at startup and Edit |
| `nostartpin` | Current-user DPAPI, PIN for Edit | Same as default | Keychain protects the file key, PIN for Edit |

The default file profile is `~/.jauthx-public`. The application does not load codes until unlock. Use at least eight characters and prefer a long, unique passphrase. A short numeric PIN has few possible values if someone copies the vault. A lost PIN cannot be recovered from the vault.

The versioned `accounts` file contains a random 256-bit data key wrapped with AES-256-GCM under a key derived from the PIN (PBKDF2-HMAC-SHA256, 600,000 iterations, 16-byte salt). Account data uses AES-256-GCM with a fresh nonce on every save and the envelope as authenticated data. The application keeps the unlocked key and a separate editor verifier in memory. It writes neither in the clear. Changing the PIN rotates the data key and salt on Save. Old backups still require their original PIN.

`nostartpin` is a compile-time choice. It retains the existing `~/.jauthx-rust` profile. On Windows, other programs running as the same user may also be able to decrypt a DPAPI file. On macOS the file key uses a separate local Keychain item named `file-key-v1`. The first compatible launch checks a legacy adjacent `key` against the encrypted file and verifies it in Keychain before removing the matching file. Conflicts and verification failures stop migration. Earlier builds that depend on that file cannot use this migrated file profile. Export a password-protected backup before upgrading.

For existing file profiles, use an encrypted transfer to move between builds. Opening a default build leaves the previous file profile in place. On macOS, Keychain stores all accounts in one local readable password shared with Java. Both variants can access it subject to macOS permissions. Switching stores retains the previous copy, which keeps its original access rules. Switching back to files backs up the previous encrypted file. Showing the Keychain password exposes all secrets. There is no iCloud sync.

Startup protection does not lock an already open window. Anyone controlling the session can copy codes with any configured prefix and suffix from an unlocked display. Clipboard history, input capture and access to the running process remain risks.

## Build and verify

Keep the parent repository assets in place. Use stable Rust with a native linker and Windows SDK or Xcode. Tested with Rust 1.101.0 on Windows and 1.100.1 on macOS.

### GitHub Actions releases

The [Release workflow](../.github/workflows/release.yml) runs on a pushed `vX.Y.Z` tag. Update the package version, Windows manifest, macOS bundle version and dependency notices before tagging. GitHub builds the same tagged commit on Windows x64 and macOS arm64. The runners fetch the font and verify its SHA-256. Both jobs use the default profile. The Mac app is signed ad hoc and checked for the absence of an Apple team identity. No Apple credentials are needed.

The workflow checks the packaged binaries and licenses, scans the Git history, source and ZIPs with Gitleaks and creates `SHA256SUMS.txt`. Only the final publish job has write access to releases. It publishes a new release after verifying GitHub's asset digests.

To avoid queues for Apple silicon runners, the default Mac host is `macos-15-intel`. It tests a native build, then uses the Apple SDK and Rust's `aarch64-apple-darwin` target to produce the arm64 package. The workflow checks the architecture, ad hoc signature and contents after unpacking the ZIP. On macOS 15 or 26 arm64 hosts the UI test runs directly from the unpacked app.

For an existing tag, choose **Actions → Release → Run workflow** on `master` and enter the tag. The default manual run produces downloadable artifacts without changing the release. Select **Publish** only to publish that tag or replace its two ZIPs and checksums. Rebuilding a tag can change the binary hashes. The original tag stays in place.

### Supply the font

The source tree omits the standalone TTF. Read the [font terms](../JAuth/fonts/Digital-7.txt). To build the freeware application, download [Digital-7 Mono 1.02](https://st.1001fonts.net/download/font/digital-7.mono.ttf) from the [font page](https://www.1001fonts.com/digital-7-font.html). Save it as `JAuth/fonts/digital.ttf` from the repository root. The SHA-256 must be `58a6983851a3e3c433bbad4d9ac97b01ec204ee81fb29a51222a9286a45598c2`. Check it with `Get-FileHash JAuth/fonts/digital.ttf` on Windows or `shasum -a 256 JAuth/fonts/digital.ttf` on macOS. Keep the font out of Git. The release archives include credit to Sizenko Alexander (Style-7) and the original terms.

### Compile

- Run `cargo build --locked --release` in this directory for the standard Windows build. The executable is `target/release/jauthx-rs.exe`. To opt into automatic startup use `cargo build --locked --release --features nostartpin`. Copy each executable to its own destination before building another variant.
- For redistribution of the free Windows build, include `../LICENSE`, `../JAuth/fonts/Digital-7.txt` and [THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt) alongside the executable. Refresh the notices whenever the dependency graph or Rust toolchain changes.
- On macOS run `bash build-mac.sh` or `bash build-mac.sh --features nostartpin` for separate ZIPs in `dist`. To use a signing identity set `SIGN_IDENTITY` to its certificate fingerprint before building. The script does not notarize the app.
- Do not use `--all-features` for the standard release. It enables `nostartpin`.
- Run `cargo test --locked --release` for isolated tests. The optional Java interoperability tests cover encrypted transfers, Keychain v3 records, legacy and current PINs, and light and inverted QR screenshots. They use synthetic files without connecting to Keychain.
- On macOS the standalone native test uses a random temporary Keychain service and removes its test record. Run `clang -fobjc-arc -fblocks -framework Foundation -framework Security -framework LocalAuthentication tests/KeychainTest.m -o target/KeychainTest && target/KeychainTest` in an unlocked session.

Use JDK 21 and a fresh temporary directory for every Java interoperability run. The `java_` test filter skips the interactive editor tests. In a POSIX shell run

```sh
export JAUTHX_FIXTURES="$(mktemp -d)"
javac -encoding UTF-8 -cp '../jars/zxing-core-3.5.3.jar' -d "$JAUTHX_FIXTURES" \
  ../JAuth/Accounts.java ../JAuth/KeychainItems.java ../JAuth/EditorPin.java tests/Interop.java
java -Djava.awt.headless=true -cp "$JAUTHX_FIXTURES:../jars/zxing-core-3.5.3.jar" JAuth.Interop "$JAUTHX_FIXTURES" create
cargo test --locked --release java_ -- --include-ignored
java -Djava.awt.headless=true -cp "$JAUTHX_FIXTURES:../jars/zxing-core-3.5.3.jar" JAuth.Interop "$JAUTHX_FIXTURES" check
```

In Windows PowerShell run

```powershell
$env:JAUTHX_FIXTURES = (New-Item -ItemType Directory -Path (Join-Path $env:TEMP ([guid]::NewGuid().ToString()))).FullName
javac -encoding UTF-8 -cp '../jars/zxing-core-3.5.3.jar' -d $env:JAUTHX_FIXTURES ../JAuth/Accounts.java ../JAuth/KeychainItems.java ../JAuth/EditorPin.java tests/Interop.java
java '-Djava.awt.headless=true' -cp "$env:JAUTHX_FIXTURES;../jars/zxing-core-3.5.3.jar" JAuth.Interop $env:JAUTHX_FIXTURES create
cargo test --locked --release java_ -- --include-ignored
java '-Djava.awt.headless=true' -cp "$env:JAUTHX_FIXTURES;../jars/zxing-core-3.5.3.jar" JAuth.Interop $env:JAUTHX_FIXTURES check
```

## Native interface checks

- On Windows, `cargo test --locked --release editor_demo -- --ignored` opens the editor using demo accounts. It exercises setup, login, changing the PIN, draft edits, encrypted transfer, scrolling, resizing and saving.
- On macOS, run `target/release/jauthx-rs --demo --self-test` in a graphical session. The self-test uses synthetic entries and an isolated pasteboard. Set `JAUTH_DEMO_SNAPSHOTS` to an empty directory to capture the windows and the corresponding `panel-*.png` frames.
- The Mac panel, LCD time strip and visible account rows draw into separate bitmaps at the window's backing scale and color profile. The self-test checks that only the strip refreshes within a code period, the panel refreshes at the next period, and scrolling a long document keeps a bounded bitmap.
- Visible displays update the time strip every two seconds. The list and selected TOTP change on the thirty-second boundary. Copy feedback and user interactions repaint immediately. The clock stops when macOS reports the window fully occluded or Windows hides or minimizes it. Restoring the window synchronizes the clock to the current time.
- The Mac reader parses the bytes returned by Keychain during a single synchronous callback. The 16 MiB record size limit does not reserve a 16 MiB buffer.
- Single-line prefix and suffix fields use an `[escaped] ` prefix to preserve imported line breaks, NUL and backslashes on round trips. The system clipboard cannot represent an embedded NUL reliably.

## Field rendering experiments

The benchmarks are separate executables. They compare one masked field or 28 fields while idle or changing one string every 100 ms. They do not implement a complete replacement for editing, selection, accessibility or input methods.

Compare `--native` with `--custom --cell` to update the same text rectangle in each implementation. The original `--custom` variant also paints its border and background in the parent view.

On Windows build `cargo build --locked --release --example fields`. Start a separate process per variant with `--native` or `--custom`. Add `--pin` for one masked field. The benchmark window accepts the start, stop and count messages listed in `examples/fields.rs`.

On macOS compile `clang -fobjc-arc -fblocks -O2 -framework AppKit tests/Fields.m -o target/Fields`. The same variant arguments apply. Use `--offscreen` to draw into a bitmap, and `--typing` to start the timed updates. The process logs draw counts.
