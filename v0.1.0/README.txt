EmberMods v0.1.0 • Windows x64 prototype

1. Close any earlier EmberMods console. Double-click EmberMods.exe. Keep the console
   open. If the browser does not open, use the local address printed there.
2. Select Megabonk. Keep Steam running and close the game before managing profiles.
   Check the detected folder. If necessary paste the folder containing Megabonk.exe
   in Settings and save.
3. Choose Set up Megabonk. This downloads BepInEx IL2CPP and prepares the selected
   profile. It does not launch the game. Choose Browse and download a trusted mod.
4. Choose Check profile. Review enabled packages in My mods. Play modded runs
   third-party code. The first IL2CPP startup can take a while. Check the game and
   %LOCALAPPDATA%\EmberMods\200\Default\active\BepInEx\LogOutput.log for results.
   Launch game requests a normal Megabonk start with Doorstop disabled.
5. Exit the game before switching profiles or editing configuration. Settings can
   edit existing top-level UTF-8 .cfg files under 1 MiB. The previous version is
   saved under the profile's backups folder. Close the console to quit EmberMods.

Profile preparation writes to %LOCALAPPDATA%\EmberMods and rebuilds active from
cached ZIPs. Keep personal files out of active. Config is preserved. My mods >
Remove removes a profile entry, not its cached ZIP. On first modded launch a clean
game folder receives winhttp.dll and a disabled doorstop_config.ini. Settings can
remove the matching managed pair. Matching external loader files are reused.
Conflicting files block launch. Do not mix managers while a game is running.

Prototype limits
- In-game behavior has not been verified. This is a local web UI with a Rust server.
- 234 catalog entries. Megabonk is the primary target. Other games have browsing,
  downloads and standard launch where supported. Generic BepInEx 5 Windows support
  is experimental. Custom runtimes and layouts can require manual setup.
- Missing dependencies download recursively. Existing enabled versions are retained.
  Incompatible versions can require manual changes. Large downloads over 256 MiB,
  unsupported paths and conflicting files can fail. Adult/deprecated listings hidden.
- Requires Windows curl.exe, a browser and network access. Run one copy at a time.
- The executable is unsigned. No installer or Rust installation is needed to run it.
Catalog data from https://github.com/ebkr/r2modmanPlus (see LICENSE-catalog.txt).
