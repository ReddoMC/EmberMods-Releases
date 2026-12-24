# Ember Mods

A Windows desktop manager for Thunderstore mods. Browse games, download packages and their dependencies, edit configuration files, and share profiles with friends using Ember Mods or r2modman.

**[Download the stable v1.2.1 Windows installer](https://github.com/ReddoMC/EmberMods-Releases/releases/download/v1.2.1/EmberMods-Setup-1.2.1-x64.msi)** · [User guide](README.txt) · [Report an issue](https://github.com/ReddoMC/EmberMods-Releases/issues)

## Install

Download the x64 `.msi` from Releases. Keep Microsoft Edge WebView2 Runtime installed. The per-user installer adds Ember Mods to the Start menu and keeps profiles in a separate directory under `%LOCALAPPDATA%\EmberMods`. Use one instance at a time. Only install mods you trust. Compatibility varies by game, mod loader and store.

Starting with 0.6.0, Ember Mods checks GitHub Releases on startup and every six hours. Choose **Settings → App & updates** to check manually or disable automatic checks. You decide when to install an update. Setup launches the app when it finishes.

## Developer mode and version switching

In **Settings → App & updates**, click **Reddo** three times. The same page then
shows **Disable Developer Mode** and a version chooser. Stable releases are
unlabelled; GitHub prereleases show **[BETA]**, drafts show **[DEV]**, and only versions
0.1.0 through 0.5.0 show **[LEGACY]**. Drafts require your own GitHub token with repository
Contents read permission and a collaborator account allowed to view drafts. The
token stays in memory for the session, is never saved, and is cleared on disable.
Public releases work without a token, subject to GitHub API rate limits.

Switching verifies the installer against GitHub's SHA256 digest, backs up
`library.json` and `playtime.json` under `%LOCALAPPDATA%\EmberMods\Updates`, then
replaces the installed MSI. Profiles and downloaded mods remain on disk. Older
versions may not understand newer settings. Version 0.6.0 and newer replace the
installed version. The five legacy builds instead open separately from a verified
portable ZIP, leave the current app installed and running, and use isolated local
data under `%LOCALAPPDATA%\EmberMods\Legacy`. They do not have an in-app updater.
Releases need a checksummed Windows MSI (or portable ZIP for legacy builds).

To distribute a beta, mark its GitHub release as a prerelease; to keep a build
private, leave it as a draft. Normal updater notifications use only the latest
stable release and continue to require the publisher signature. Publishing older
legacy builds must keep **Set as latest release** unchecked.

## Epic installs and launch options

Automatic folder detection and the Installed shelf include Epic's installed-game
manifests. When the selected game folder matches an Epic installation, the
launch defaults include `-EpicPortal` and any base launch command from that manifest.
No Epic account tokens or web caches are read. Steam and user-selected folders
are matched against their actual installation paths before choosing store defaults.

Open the game's **Settings → Launch options** to edit arguments for both modded
and standard launches. Quote values containing spaces. Saving an empty field
removes detected arguments; **Use detected defaults** returns to automatic choices.
Options are stored per game, shared across its profiles, and passed directly to
the game/Steam as arguments. The profile's loader arguments are appended automatically.
This adds Epic detection and the requested `-EpicPortal` default; Epic authentication
and individual games still require their normal launcher installation/sign-in.

## Existing BepInEx installations

When **Play modded** finds a different `winhttp.dll` or Doorstop configuration,
choose **Back up and switch** to preserve both files before EmberMods installs the
profile's bootstrap. Cancel leaves the existing files untouched. Subsequent
profile and loader-version changes update files owned by EmberMods automatically.
The original game's BepInEx plugins, configs and other files are kept in place.

Use the game's **Settings → Remove / restore loader** to restore the original
bootstrap, or **Open loader backups** to inspect saved copies. Backups and recovery
records are under `%LOCALAPPDATA%\EmberMods\<game-id>\_bepinex-bootstrap`, outside
individual profiles, so renaming/deleting a profile does not delete these backups.
If another tool changes the installed files, EmberMods asks before switching them
again and refuses to remove files it no longer recognizes.

## Build from source

Use Windows x64, stable Rust with the `x86_64-pc-windows-gnu` toolchain, MinGW-w64 binutils (windres, dlltool, as), Git for Windows and WebView2. The icon build step uses Git's cat.exe as a preprocessor. Set EMBER_CAT to override its location. For a standard Rust installation, use Cargo directly. The repository's cargo.ps1 wrapper is for a project-local toolchain.

The standalone soundtrack is excluded from Git. Official builds restore the original MP3 from the signed, checksum-pinned v0.6.4 application using tools/restore-soundtrack.cjs. Release packaging rejects missing or empty audio, and Windows CI checks decoding in WebView2. For local builds, put a licensed MP3 at src/assets/secret.mp3. The placeholder below supports UI-only development; it cannot be used for release packaging or audio checks.

```powershell
if (!(Test-Path src/assets/secret.mp3)) { New-Item src/assets/secret.mp3 -ItemType File }
cargo build --release --locked
cargo test --release --locked --bin embermods-preview
$loader = Get-ChildItem target/release -Filter WebView2Loader.dll -Recurse | Where-Object FullName -Match '[\\/]x64[\\/]' | Select-Object -First 1
Copy-Item -LiteralPath $loader.FullName -Destination target/release/WebView2Loader.dll
& ./target/release/embermods-preview.exe
```

The desktop shell uses Tao and Wry. Rust serves embedded assets and an origin-checked API on a random loopback port. The WebView runs the local HTML, CSS and JavaScript. Online features contact Thunderstore, Steam's image CDN and GitHub Releases.

## Playtime and appearance

Version 0.7.0 records modded playtime and the last modded start for every supported
game. Launch with **Play modded** and leave Ember Mods open or minimized. Tracking
starts when the game process appears, excludes Steam startup waiting, and stops
when the observed processes exit. Totals are checkpointed locally every two
seconds in `%LOCALAPPDATA%\EmberMods\playtime.json`, separately from profile
settings. Standard launches and time spent browsing are excluded; earlier
versions' playtime is not reconstructed. Closing Ember Mods stops tracking.

In v1.0.0 the library defaults to favorites, then last played, then alphabetical
order. Settings provides alternative orders. The Installed shelf scans Steam's
installed manifests across all libraries and can be refreshed without restarting.
The startup screen shows the accent-colored icon and a loading bar.

Under **Settings → Appearance**, enable the flame border glow for the same red/orange/gold
ember spectrum and moving shimmer as Reddo mod cards, with a brighter edge near the pointer. The glow covers the full interface edges and fades inward, including over the
scrollbar side. Customize its four colors under Appearance, with live preview
and a reset to the original ember spectrum. Theme presets set matching flame
palettes too. Flames sit above the background and below text and controls,
including in the header. Subtle and Vivid use softer inward fades. The scrollbar track is transparent
so flames remain visible beneath it. Flame color controls are hidden while the
effect is off. Reduced motion keeps the glow still.
The app uses its standard bundled Windows icon; experimental runtime icon
customization has been removed. The in-app logo still follows the accent.
 Hyperglass has been removed. The logo follows the selected
accent color. Disabled mods have a badge, a dashed outline and a grayscale icon.

Exports use **.emberpack**. Windows Setup registers the extension, so opening a
pack starts Ember Mods (or forwards it to the running instance), selects the
matching game, and opens import review. Nothing is imported or launched until
you confirm. Legacy ZIP and r2modman packs are still supported. Imports can create
a profile or synchronize an existing one to the pack's exact mod list. Review
added, changed, unchanged and removed packages first. Cached ZIPs are reused;
selected configs are backed up and replaced, while unselected configs and other
profiles are preserved. Profile changes take effect at the next modded launch.

Windows Setup offers to launch the app after installation. Passive automatic
updates launch it after installation completes. **App & updates** includes the
credit “Made by Reddo (AI-Assisted)”.

The JavaScript UI suite runs with Node.js 24 and jsdom 26.1.0:

```sh
npm install --prefix .dependencies --save-exact --no-audit --no-fund jsdom@26.1.0
node tests/features.cjs
```

The process observation state machine is portable and can also be checked with:

```sh
rustc --test src/playtime.rs -o playtime-tests
./playtime-tests
```

The Windows validation workflow builds the app and runs its native Rust, mock UI,
packaged asset, and desktop startup checks. Installer signing and publication
remain maintainer operations using the existing release identity.

The **Christmas** preset in Appearance combines a red accent, evergreen panels and
matching red/green/gold flames. **Falling snow** is a separate saved on/off setting:
small white particles fall in normal and maximized windows while the app is active, without
intercepting clicks. Minimized, hidden or inactive windows keep a static
flame border and hide snow. Reduced motion keeps effects static. The glow moves a
pre-rendered gradient under a stationary mask instead of repainting a window-sized
gradient each frame; pointer updates are localized and capped at about 30 Hz.

## Releases and trust

v1.2.1 includes a signed `update.json` for the published Windows installer and
supports the automatic updater in existing installations. The publisher identity
is unchanged. Public signed manifests are kept in `release-manifests`; the
manually dispatched Publish signed update workflow verifies each manifest against
the published MSI and embedded public key before uploading it and marking the
release Latest. Private keys and transfer passwords are never needed by that
workflow.

The updater verifies an Ed25519 signature using the embedded public key and checks the downloaded MSI's SHA-256 digest. The signature covers the platform, version and digest. This is separate from Windows Authenticode. The current MSI is not Authenticode-signed.

For a new official build, update the version, regenerate Cargo.lock, package the app and build the installer using WiX 3.14.1. The maintainer runs `node tools/sign-release.cjs` to produce `update.json`. Upload that manifest and the matching `EmberMods-Setup-VERSION-x64.msi` together under a stable `vVERSION` tag. The private key is never distributed. Forks should change the release URL and use their own signing identity and installer upgrade GUID before distributing builds.

## Credits and licensing

Original application source is under [MIT](LICENSE). Catalog data and fallback covers come from [r2modmanPlus](https://github.com/ebkr/r2modmanPlus), with its [license](src/LICENSE-catalog.txt). Poppins is supplied under the [SIL Open Font License](src/assets/Poppins-LICENSE.txt). The project wordmark, icons, game artwork, trademarks and soundtrack retain their respective owners' rights. The source license does not grant rights to these assets.

### Custom mods

In a game's **My mods** tab, drop a mod ZIP, loose file, or folder, or use **Import custom mod**. Read the instructions, then choose the folder containing all files for one mod. Extract downloaded ZIPs before selecting their mod folder. Import a multi-file mod as one folder or ZIP so its companion files stay together. The preview reads common JSON manifests, a bundled README, and `icon.png`, `icon.jpg`, or `icon.webp`; missing details fall back to the filename and Ember icon. Every local package has a visible **Imported** tag and supports normal enable, disable, and remove actions. Changes apply on the next modded launch.

During import, EmberMods checks the selected game's Thunderstore catalog. A unique matching package/version is downloaded to the cache and its actual mod files are compared locally. Verified matches install through the normal catalog flow, including dependencies and future updates, without an Imported duplicate. Modified, ambiguous, unavailable or unverified copies remain local imports.

Imported files use the selected game's existing loader routes, including BepInEx, MelonLoader, GDWeave, Godot Mod Loader, Northstar, Lovely, Unity Mod Manager, BepisLoader, Rivet, Return of Modding, Shimloader, and native mod folders. The mod must support that game and loader, and required loaders/dependencies must be installed separately. Local packages are kept in the mod cache and are not automatically updated from Thunderstore. Source files are left untouched.

Profiles containing imported mods cannot currently be exported. Duplicate the profile, remove its imported entries from the copy, and export the copy; share the original mod files separately.

### Launch and stop

Play modded and Play standard show a spinner with Launching while preparing and waiting for the actual game process. Once it appears, the selected button becomes **■ Stop Game**. The other launch mode is disabled while launching or playing. Controls follow the game across profiles and tabs, reset after a natural exit, and recover after launch errors or cancellation.

Stop Game asks the matching game window to close normally and shows Stopping until Windows confirms it exited. If the game keeps an exit/save prompt open, the controls explain that it is still running. No forced process termination is used. Process detection uses the selected or detected installation folder; choose the game folder in Settings if the launcher cannot locate it. Standard play is not counted as modded playtime.


# v1.2.0

## Ember Detect
Open **My mods → Ember Detect** to check enabled dependencies, loaders, missing or unreadable archives, shared DLL names and recent errors. Install missing packages or enable dependencies from the results. Guided troubleshooting uses a separate test profile and asks you to reproduce the issue between rounds. Shared DLLs and logged errors are clues, not proof.

## Migrate profiles
Choose **Migrate profiles** in Library or open Import inside a game. Select r2modman or Thunderstore Mod Manager profiles and copy them together. EmberMods preserves recorded package versions, disabled states and supported configs in new profiles. It reuses cached downloads. Local-only entries are listed separately and need manual import. Custom data folders can be selected manually.

## Categories
Choose **My mods → Categories** to organize mods, filter the list and enable or disable groups. Mods can belong to several categories. Dependency checks prevent a group toggle from breaking an enabled dependent.

## Version browser
Click an Update button or the ⇄ icon to compare available releases, read version-specific details and install a different version. The newest release has a green badge. Local-only imports show their installed details.

### Troubleshooting notes
Use a disposable game save for troubleshooting. A test profile isolates mod settings, but games may share saves across profiles. Test results are most useful for one reproducible failure.

## Custom BepInEx loaders

Open a BepInEx game's **Settings → BepInEx → Custom loader** and choose a complete extracted loader folder or ZIP. The pack must contain `winhttp.dll`, `doorstop_config.ini`, the preloader DLL and its runtime files. Selecting its BepInEx subfolder is also supported when the bootstrap files are in the parent folder. This option is useful for game-specific packs such as Subnautica loaders.

EmberMods validates and stores a local copy, uses the target DLL named by the pack's Doorstop configuration, and preserves bundled loader files and additional Doorstop settings. The choice applies to every profile for that game and overrides catalog BepInEx packs, while ordinary mod dependencies remain required. Select the source again after updating its files. **Use catalog loader** returns to the profile's usual package selection.

Existing bootstrap backup/restore behavior remains in place. Custom packs must match the game version, architecture and Mono/IL2CPP runtime. Standard launches keep Doorstop disabled. Ember Detect and mod downloads recognize the custom loader instead of demanding or installing a catalog replacement. Local loader selections are game settings and are not embedded in shared profile packs.
