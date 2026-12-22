EmberMods 0.3.0 | Windows x64 desktop preview

Close earlier copies of EmberMods. Keep WebView2Loader.dll beside EmberMods.exe.
Open EmberMods.exe, select a game and check its installation folder in the game
Settings tab. Use the title bar Settings button for library and layout preferences.
Previous profiles and cached packages remain under %LOCALAPPDATA%\EmberMods.

Choose a loader from the current community and click Set up loader, or download
a mod that lists the right loader as a dependency. Check profile stages files and
checks the target without deploying to the game. Play modded runs third-party
code. Use only mods and loaders you trust. If Windows blocks a package, leave
protection on and check Windows Security. No game loaders ship in this folder.

When a matching game is running, save first. EmberMods asks before requesting
a normal exit and never forces termination. A protected process, launcher or
nonstandard executable may require you to close the game yourself.

0.3.0 keeps BepInEx support and adds experimental Windows install and launch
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
