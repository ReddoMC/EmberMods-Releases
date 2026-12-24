EmberMods v1.2.1

- Add Settings > BepInEx > Custom loader for complete local loader folders or ZIPs.
- Use the selected pack and its configured preloader in every profile for that game, without catalog loader overrides.
- Preserve profile mods, config files, additional Doorstop settings and existing loader backup/restore behavior.
- Keep Ember Detect, category dependencies and mod downloads aware of custom loader selections.

EmberMods v1.2.0
Ember Detect
Open My mods → Ember Detect to check enabled dependencies, loaders, missing or unreadable archives, shared DLL names and recent errors. Install missing packages or enable dependencies from the results. Guided troubleshooting uses a separate test profile and asks you to reproduce the issue between rounds. Shared DLLs and logged errors are clues, not proof.

Migrate profiles
Choose Migrate profiles in Library or open Import inside a game. Select r2modman or Thunderstore Mod Manager profiles and copy them together. EmberMods preserves recorded package versions, disabled states and supported configs in new profiles. It reuses cached downloads. Local-only entries are listed separately and need manual import. Custom data folders can be selected manually.

Categories
Choose My mods → Categories to organize mods, filter the list and enable or disable groups. Mods can belong to several categories. Dependency checks prevent a group toggle from breaking an enabled dependent.

Version browser
Click an Update button or the ⇄ icon to compare available releases, read version-specific details and install a different version. The newest release has a green badge. Local-only imports show their installed details.

#Testing notes
Use a disposable game save for troubleshooting. A test profile isolates mod settings, but games may share saves across profiles. Test results are most useful for one reproducible failure.

EmberMods v1.1.9

- Recognize verified Thunderstore copies during custom import and install their catalog package instead. Modified or unverified copies remain Imported.

- Show a Launching spinner on the selected play button until the actual game is detected.
- Replace it with a square-icon Stop Game button while running, for both standard and modded launches.
- Close the matching game normally, watch for exit, and reset controls after stop, natural exit, cancellation or launch failure.

EmberMods v1.1.8

- Replace the custom-mod picker buttons with one Import custom mod option.
- Explain how to prepare and select a complete mod folder before opening the folder picker.

EmberMods v1.1.7

- Flame and snow animate in normal and maximized active windows; pause only when minimized or inactive.
- Use Windows foreground state so WebView2 child keyboard focus no longer leaves decorations paused.
- Keep optimized composited rendering and resume effects after switching back or restoring the app.

EmberMods v1.1.6

- Add local mod ZIPs, loose files and folders by dropping them into My mods or using file/folder pickers.
- Preview common manifest metadata and bundled icons, with filename/icon fallbacks and clear Imported tags.
- Imported packages use the existing loader routes and support enable, disable and remove; loaders and dependencies must be installed separately.
- Local mods are cached without catalog updates. Profiles containing them cannot yet be exported; share their original files separately.

WHAT'S NEW IN 1.1.5
- Flame gradients use composited transforms instead of continuous full-window repaints.
- Effects animate only in maximized, focused windows. Restored/inactive windows keep a static border and hide snow.
- Fewer snow particles and throttled, localized pointer highlights reduce rendering work.
- Detect Epic Games installations and include -EpicPortal in their editable defaults.
- Game Settings has launch options shared across profiles; use detected defaults or save your own, including an empty value.

WHAT'S NEW IN 1.1.4
- Christmas theme preset with festive red/green/gold flame colors.
- Appearance > Falling snow adds continuous white particles, with live preview and saved on/off control.
- Existing BepInEx/Doorstop installations can be backed up and switched to the profile loader from Play modded.
- EmberMods-owned loader files update automatically between packs and profiles.
- Game Settings > Remove / restore loader restores the original DLL and config; Open loader backups shows the preserved copies.
- Checks cover previously modded game folders, changed files, interrupted switches and rollback on locked files.

WHAT'S NEW IN 1.1.3
- Resolve older BepInEx dependency names across 42 game entries, including Silksong and Subnautica.
- Support current MelonLoader packages and legacy IL2CPP runtimes for Crab Game and Nearly Dead.
- Improve Steam detection for nested folders and names with punctuation.
- Improve loader selection for games with multiple packs.

WHAT'S NEW IN 1.1.2
- Recognizes silksong_modding's BepInExPack_Silksong as the loader, fixing the false no-enabled-pack error.

WHAT'S NEW IN 1.1.1
- Manage profiles from the three-dot menu beside the profile selector.
- Rename, duplicate, open the profile folder or delete with confirmation.

Changes in 1.1.0
- Choose flames above or under UI elements in Appearance.
- Drag the title bar from a maximized window to restore and move it.
- Click Reddo three times in App & updates to unlock developer mode.
- Switch versions, including public betas and private drafts with your GitHub token.
- Only 0.1.0 through 0.5.0 show LEGACY and open separately without replacing this app.
- Version switching preserves profiles and backs up library/playtime settings.

Ember Mods 1.1.5 | Windows x64 desktop preview

Use the three-dot button beside a game profile to rename, duplicate, open its folder or delete it. Copies include mod versions, disabled states and configs. Keep at least one profile per game.

Close earlier copies of EmberMods. Keep WebView2Loader.dll beside EmberMods.exe.
Open EmberMods.exe, select a game and check its installation folder in the game
Settings tab. Use the title bar Settings button for library and layout preferences.
Previous profiles and cached packages remain under %LOCALAPPDATA%\EmberMods.

Changes in 1.0.4
- Softer Subtle and Vivid flames with narrower, lower-opacity inward fades.
- The main scrollbar track is transparent so the flame remains visible beneath
  it; the thumb stays visible and usable above the glow.
- Flame color settings are shown only while the flame effect is enabled.

Changes in 1.0.3
- Removes experimental custom app icon generation and its settings. The standard
  bundled Windows icon is used; in-app logo accent coloring is preserved.
- All theme presets now set matching flame palettes as well as interface colors.
  Ember keeps the original spectrum; Iris, Lagoon, Grove and Copper have their
  own violet/pink, blue/cyan, green/lime and orange/gold flames.
- Flames paint above the background and below interface text and controls,
  including in the sticky header. Scrolling content stays behind an opaque header.
- Subtle and Vivid have stronger, wider inward fades. The full-edge coverage,
  shimmer, pointer highlight and custom flame color controls are preserved.

Changes in 1.0.2
- The flame glow reaches all four interface edges, including the scrollbar side,
  and fades smoothly inward. The ember shimmer and mouse highlight are preserved.
- Appearance has independent Ember, Flame, Gold and Highlight color controls with
  live preview, save/cancel and a reset to the original ember colors.
- Generate the running app's window/taskbar icon on the fly: follow the accent or
  choose a custom icon color. Windows may cache pinned shortcut icons separately.

Changes in 1.0.1
- The optional app border uses the same ember spectrum and moving shimmer as
  Reddo mod cards. Pointer proximity adds a brighter narrow edge. Reduced motion
  keeps the shimmer still.
- Restores the original audio Easter egg, which was missing from the automated
  0.7.0 and 1.0.0 builds. Releases now reject empty audio and test WebView2 decoding.

Changes in 1.0.0
- Default library order: favorites first, then last modded start, then name.
  Settings includes alternative sorting and an Installed shelf for Steam games.
- Version labels in mod lists are no longer misleading dropdowns. Select a mod
  to choose versions in its details. Disabled mods have a badge, dashed border
  and desaturated icon.
- The logo follows your accent. Startup shows the flame icon and loading bar.
  Hyperglass is replaced by an optional pointer-reactive flame border glow.
- Import into a new or existing profile. Review mod cards and disabled badges,
  plus added/changed/kept/removed counts. Matching cached packages are reused.
  Existing profiles synchronize to the exact pack list. Selected configs are
  backed up before replacement; unselected configs and other profiles stay.
- Exports use .emberpack. Double-click one to open its matching game's import
  review, including when Ember Mods is already running. Review before applying.
  Legacy .ember.zip and .r2z imports remain supported.
- Windows Setup can launch Ember Mods when finished. Passive app updates launch
  the new version automatically. App & updates credits Reddo (AI-Assisted).

Changes in 0.7.0
- Each game shows cumulative modded playtime and its last modded start. Activity
  is shared across profiles and saved locally in playtime.json. Tracking begins
  after Ember Mods observes the launched game process, stops when it exits, and
  runs while the app stays open or minimized. Closing the app stops tracking.
  Existing playtime cannot be recovered from versions before 0.7.0.
- Appearance > Background style > Hyperglass adds layered frosted panels and
  a luminous in-app background. Choose Subtle, Balanced or Vivid intensity.
  Preview changes live, then save or cancel. This is not desktop transparency.
- Sort games by last played or modded playtime. Choose the starting library
  shelf, catalog connection count, playtime visibility and tracking preference.
- Choose whether to keep the app open or minimize it after a successful launch.
  Disabling tracking preserves existing history. No activity is uploaded.

Changes in 0.6.4
- Reddo mods have a glowing outline in Browse, My mods and package details. The shimmer respects reduced motion.

Changes in 0.6.3
- Modded BepInEx launches use Steam when the selected installation matches a Steam manifest. Custom folders still launch directly.
- Logs opens during preparation and shows launcher events before BepInEx disk output. Immediate disk flushing is enabled where supported.

Changes in 0.6.2
- Update individual mods or all available updates in My mods.
- Logs keeps seven days of local sessions per profile. BepInEx modded launches use disk logging instead of the console. Other loaders may provide standard output and errors.

Changes in 0.6.1
- Downloaded mods show a disabled Installed button in Browse and on the installed release.

Changes in 0.6.0
- Updates are checked on startup and every six hours. Click the update in
  the title bar or go to Settings > App & updates. You can also choose manual
  checks there. On confirmation, Ember Mods verifies the release signature
  and MSI checksum, starts Windows Installer and closes. Reopen from Start.
  Update logs are under %LOCALAPPDATA%\EmberMods\Updates.
- Open the downloaded ZIP cache in Settings > App & updates.
- Historical releases load on demand from compressed listing data. The version
  button on a card opens that mod's release selector. Mod ZIPs stream to disk.
- Includes a keyboard Easter egg. Sound only plays when activated.

Changes in 0.5.0
- In a game, click Export / Share. Choose r2modman to save a local .r2z file,
  Profile code to upload to Thunderstore, or Ember Mods for a local .ember.zip.
  Review the selected config files for private values before sharing. Only
  Upload and create code sends the profile to Thunderstore. Anyone with the
  code can retrieve it. Share that code with your friend, who can import the
  profile in r2modman for the same game.
- Import accepts a file or a profile code. Select the matching game first.
  r2modman archives do not specify the game. Review packages and select configs
  before importing into a new profile. Import needs access to pinned packages.
  Only supported text configs inside the recognized config directory come
  across. Other paths are skipped. The preview reports skipped entries.
  Existing size limits apply. Use .r2z if the remote service rejects the upload.
- Star games in the library. Press Ctrl+K to focus search. Wide banners come
  from Steam with local fallback art. Local covers work offline. Settings lets
  you customize colors, layout, motion, and banner style. Escape cancels edits.
- The Ember Mods wordmark and flame icon were supplied by the project owner.
  Game cover thumbnails and game data come from ebkr/r2modmanPlus. Game names
  and images belong to their respective owners. Poppins is bundled under the
  SIL Open Font License. See Poppins-LICENSE.txt.

Other features
- In game Settings, Browse to any local game installation and Save folder.
  Choose the folder containing the game executable, including non-Steam installs.
  Steam detection can be disabled in the title bar Settings.
- Open Configs to search files, change individual settings or edit raw text.
  Controls are inferred from key/value files and JSON. Unsupported structures
  use raw text. Saves back up the previous file under the profile's backups folder.
- The Ember Mods export creates an .ember.zip with the exact package list and enabled
  states. Review the config selection for secrets before sharing. Friends select
  the same game and Import into a new profile. The app downloads pinned versions
  as needed. This format requires EmberMods 0.4.0 or later. No mods, save games or
  game binaries are bundled. Allow up to 512 UTF-8 configuration files of 1 MiB
  each, 16 MiB total, under the loader config folder. Supported extensions are
  cfg, ini, conf, json, toml, yaml, yml, xml, txt and properties.
- Click a mod card for the README, dependencies and versions. Use the Thunderstore
  button there for the website. README availability depends on Thunderstore.
- Title bar Settings controls layout, colors, size, images, startup tab, sorting,
  list size, folder detection and download confirmations.

Choose a loader from the current community and click Set up loader, or download
a mod that lists the right loader as a dependency. Check profile stages files and
checks the target without deploying to the game. Play modded runs third-party
code. Use only mods and loaders you trust. If Windows blocks a package, leave
protection on and check Windows Security. No game loaders ship in this folder.

When a matching game is running, save first. EmberMods asks before requesting
a normal exit and never forces termination. A protected process, launcher or
nonstandard executable may require you to close the game yourself.

EmberMods includes BepInEx support and experimental Windows install and launch
paths for MelonLoader, recursive MelonLoader, Lovely, Godot Mod Loader, Northstar,
Return of Modding, Shimloader, GDWeave, Unity Mod Manager, BepisLoader and Rivet.
Ancient Dungeon VR uses direct mods. Some games need store-specific launchers,
older pack versions or nonstandard layouts. Individual games are not verified.
Select the game root for Scrap Mechanic and the Ship folder for Hades II.

Play standard removes matching managed runtime files for the newly added loaders.
For BepInEx, Play standard disables Doorstop for that launch. End the game before
switching managers. Settings > Remove managed loader releases matching files.
Existing files are not owned by EmberMods. If an installed file changes on disk,
a conflict can block automatic cleanup. Back up saves before experimenting.

Catalog and install rule metadata from https://github.com/ebkr/r2modmanPlus
(see LICENSE-catalog.txt). Thunderstore network access is required for downloads.



