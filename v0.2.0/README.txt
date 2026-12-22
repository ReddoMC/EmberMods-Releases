EmberMods v0.2.0 | Windows x64 desktop
Close any earlier EmberMods console. Double-click EmberMods.exe. Keep WebView2Loader.dll
beside it. The interface uses Microsoft WebView2 and closes with the app window.
The existing library and ZIP cache in %LOCALAPPDATA%\EmberMods are reused.

Open Muck and select your existing profile. Check profile prepares your enabled
mods. Play modded uses the older Doorstop flags automatically. No re-download needed.
For a fresh BepInEx profile, choose Set up loader or download a mod with dependencies.
If multiple packs appear, select the one intended for your game. Close the game
before rebuilding, switching profiles, or editing config. Only run trusted mods.
First launch can install winhttp.dll and a disabled doorstop_config.ini. Settings
can remove a matching managed pair. Existing external loaders are left in place.

This is a prototype. 234 game/server entries share catalog browsing and downloads.
Modded launch is for compatible BepInEx Windows packs. Other loaders, special file
layouts and dependency version conflicts may need manual setup. ZIP limit 256 MiB.
Catalog from https://github.com/ebkr/r2modmanPlus (LICENSE-catalog.txt).
