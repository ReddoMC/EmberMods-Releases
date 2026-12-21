# Ember Mods

A Windows desktop manager for Thunderstore mods. Browse games, download packages and their dependencies, edit configuration files, and share profiles with friends using Ember Mods or r2modman.

**[Download the latest Windows installer](https://github.com/ReddoMC/EmberMods-Releases/releases/latest)** · [User guide](README.txt) · [Report an issue](https://github.com/ReddoMC/EmberMods-Releases/issues)

## Install

Download the x64 `.msi` from Releases. Keep Microsoft Edge WebView2 Runtime installed. The per-user installer adds Ember Mods to the Start menu and keeps profiles in a separate directory under `%LOCALAPPDATA%\EmberMods`. Use one instance at a time. Only install mods you trust. Compatibility varies by game, mod loader and store.

Starting with 0.6.0, Ember Mods checks GitHub Releases on startup and every six hours. Choose **Settings → App & updates** to check manually or disable automatic checks. You decide when to install an update. Reopen the app from Start when Windows Installer finishes.

## Build from source

Use Windows x64, stable Rust with the `x86_64-pc-windows-gnu` toolchain, MinGW-w64 binutils (windres, dlltool, as), Git for Windows and WebView2. The icon build step uses Git's cat.exe as a preprocessor. Set EMBER_CAT to override its location. For a standard Rust installation, use Cargo directly. The repository's cargo.ps1 wrapper is for a project-local toolchain.

The standalone soundtrack is excluded from Git. Put a licensed MP3 at src/assets/secret.mp3 before building to enable the keyboard Easter egg. These PowerShell commands create an empty placeholder when building without music.

```powershell
if (!(Test-Path src/assets/secret.mp3)) { New-Item src/assets/secret.mp3 -ItemType File }
cargo build --release --locked
cargo test --release --locked --bin embermods-preview
$loader = Get-ChildItem target/release -Filter WebView2Loader.dll -Recurse | Where-Object FullName -Match '[\\/]x64[\\/]' | Select-Object -First 1
Copy-Item -LiteralPath $loader.FullName -Destination target/release/WebView2Loader.dll
& ./target/release/embermods-preview.exe
```

The desktop shell uses Tao and Wry. Rust serves embedded assets and an origin-checked API on a random loopback port. The WebView runs the local HTML, CSS and JavaScript. Online features contact Thunderstore, Steam's image CDN and GitHub Releases.

## Releases and trust

The updater verifies an Ed25519 signature using the embedded public key and checks the downloaded MSI's SHA-256 digest. The signature covers the platform, version and digest. This is separate from Windows Authenticode. The current MSI is not Authenticode-signed.

For a new official build, update the version, regenerate Cargo.lock, package the app and build the installer using WiX 3.14.1. The maintainer runs `node tools/sign-release.cjs` to produce `update.json`. Upload that manifest and the matching `EmberMods-Setup-VERSION-x64.msi` together under a stable `vVERSION` tag. The private key is never distributed. Forks should change the release URL and use their own signing identity and installer upgrade GUID before distributing builds.

## Credits and licensing

Original application source is under [MIT](LICENSE). Catalog data and fallback covers come from [r2modmanPlus](https://github.com/ebkr/r2modmanPlus), with its [license](src/LICENSE-catalog.txt). Poppins is supplied under the [SIL Open Font License](src/assets/Poppins-LICENSE.txt). The project wordmark, icons, game artwork, trademarks and soundtrack retain their respective owners' rights. The source license does not grant rights to these assets.
