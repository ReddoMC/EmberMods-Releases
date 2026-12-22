EmberMods 0.4.0 | Windows x64 desktop preview

Close earlier copies of EmberMods. Keep WebView2Loader.dll beside EmberMods.exe.
Open EmberMods.exe, select a game and check its installation folder in the game
Settings tab. Use the title bar Settings button for library and layout preferences.
Previous profiles and cached packages remain under %LOCALAPPDATA%\EmberMods.

Changes in 0.4.0
- In game Settings, Browse to any local game installation and Save folder.
  Choose the folder containing the game executable, including non-Steam installs.
  Steam detection can be disabled in the title bar Settings.
- Open Configs to search files, change individual settings or edit raw text.
  Controls are inferred from key/value files and JSON. Unsupported structures
  use raw text. Saves back up the previous file under the profile's backups folder.
- Export creates an EmberMods .ember.zip with the exact package list and enabled
  states. Review the config selection for secrets before sharing. Friends select
  the same game and Import into a new profile. The app downloads pinned versions
  as needed. This format requires EmberMods 0.4.0 or later. No mods, save games or
  game binaries are bundled. Allow up to 512 UTF-8 configuration files of 1 MiB
  each, 16 MiB total, under the loader config folder. Supported extensions are
  cfg, ini, conf, json, toml, yaml, yml, xml and properties.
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

