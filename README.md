# jAuthX

A compact desktop authenticator for six-digit TOTP codes on Windows x64 and Apple silicon. The Rust application uses Win32 and AppKit. It runs without a Java installation.

[Download the latest release](https://github.com/Vabavia/jAuthX/releases/latest) · [User and build guide](rust/README.md) · [Legacy Java client](docs/java.md)

## Get started

1. Download the ZIP for your platform. Compare its SHA-256 with the release checksums before opening it.
2. On Windows, extract the archive and run **jAuthX.exe**. If VCRUNTIME140.dll is missing, install Microsoft's [Visual C++ Redistributable for x64](https://aka.ms/vs/17/release/vc_redist.x64.exe).
3. On macOS 13 or later, the arm64 archive contains **jAuthX Rust.app**. This build has an ad hoc signature and no Apple notarization. Gatekeeper may block it. See [Apple's guidance](https://support.apple.com/en-us/102445) and the [local build instructions](rust/README.md#build-and-verify).
4. In **Edit**, add an account manually or import a setup QR from an image or the clipboard. Choose **Save**. Keep recovery codes for each service in a secure place.

## Daily use

- Use **<** and **>** to cycle through accounts. **Next** previews the next 30-second interval. **Copy** includes the optional prefix and suffix, indicated by asterisks.
- Use **Show** to view multiple codes. Select the arrow on a row to make it the main account. Click the row itself to copy the code.
- Drag the window to choose where it opens next time. If the saved position no longer fits, jAuthX opens near the upper-right corner of the work area.
- Click **−** to minimize on Windows or hide the app on macOS. Click the taskbar or Dock icon to bring it back.
- Drag the corner to resize or right-click to select a scale. The countdown pauses when the window is minimized on Windows or fully hidden on macOS.
- Standard TOTP setup QR codes use SHA-1, six digits and a 30-second period. QR processing happens locally. Screenshots and clipboard history can contain sensitive information.

## Storage and migration

The release binaries use the default build. File storage requires a PIN at startup and in Edit. Choose a long, unique passphrase of at least eight characters. Losing it means losing access to that file. Keep an encrypted export before switching applications, profiles or storage modes.

Windows uses the file profile. On macOS a new profile uses the local Keychain. macOS controls access at startup and requests device authentication for Edit. File mode on Mac requires creating an application PIN. There is no iCloud sync.

Older file-based installations use a different profile. Export accounts from the old client and import the encrypted transfer in Edit. Check the codes before removing any old data. On macOS jAuthX can share the local Keychain record with the Java client. Close the other client before editing. See [storage and transfer details](rust/README.md#storage).

## Source and licenses

The current application lives in [rust/](rust/). Follow the [font setup](rust/README.md#supply-the-font) before compiling. The Java sources and earlier installer projects are retained for compatibility and reference. The [original README](README) describes the upstream project.

jAuthX derives from [Harvard JAuth](https://github.com/harvardinformatics/JAuth). The [MIT license](LICENSE) includes the original Harvard University copyright and permission notice. Third-party components retain their own licenses.

- Digital-7 Mono 1.02 by Sizenko Alexander, © Style-7, is embedded in the free builds with credit under the [author's terms](JAuth/fonts/Digital-7.txt). Commercial and business use have separate terms.
- The LCD background is newly generated. The [application icon](rust/examples/icon.rs) is drawn from geometric primitives.
- [Rust dependency notices](rust/THIRD-PARTY-NOTICES.txt), [dependency inventory](rust/RUST-DEPENDENCIES.csv) and [legacy Java notices](docs/java-notices.md) list third-party terms.
