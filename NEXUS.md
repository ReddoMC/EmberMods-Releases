# Nexus Mods · 1.2.0 testing guide

This branch is for a small test group and Nexus review. The only Nexus game is the original Slime Rancher (Steam 433340, Nexus 2754). Existing Thunderstore game IDs are unchanged.

1. Back up your game saves. Select Slime Rancher, set its installation directory in Settings or use Steam detection, then use **Set up SRML**. Install [SRML](https://www.nexusmods.com/slimerancher/mods/2) separately using its official installer. It patches the game assembly. Ember Mods checks for the installed loader DLL.
2. Browse and search without an account. Open a mod to review the description and author instructions. Only install trusted SRML DLL mods packaged in ZIP files up to 128 MiB. The catalog also contains incompatible loaders, save files and other content. A DLL alone cannot establish compatibility.
3. Select Download. In this testing build, connect using your own [personal API key](https://www.nexusmods.com/users/myaccount?tab=api+access). Never enter your password in the app key field. The key stays in process memory until disconnect or exit. The separate website session in WebView2 can persist.
4. Choose a main, optional or miscellaneous ZIP. Review listed Nexus dependencies, including the author's notes. Deselect optional items you don't need. Check the original page for third-party or unlisted requirements. Missing selected packages go through the same file selection process.
5. For free accounts the desktop opens the official file page. Sign in there if needed using the same account. Confirm the download yourself. The app expects the matching nxm link and closes the popup after receiving and checking the archive. Close the popup to cancel. Premium accounts use the API download link directly. No global nxm association is changed.
6. Verify My mods, disabling, changing local profiles, and Update all. The app compares catalog versions, not every optional file revision. Check profile before playing. Play modded deploys the current profile under SRML/Mods. Play without managed mods removes Ember-managed files only. SRML itself and manual mods remain installed. Configs edits the default shared Windows SRML save configuration under LocalLow/Monomi Park/Slime Rancher/SRML/Config. Thunderstore sharing formats are unavailable for this provider.

## Release gate

Before public distribution, [register the app with Nexus](https://help.nexusmods.com/article/114-api-acceptable-use-policy). Supply support@nexusmods.com with a testing build, source, short description and logo. Replace personal API key entry with the approved application authorization flow. Test real free and Premium downloads, login redirects, the nxm handoff and a modded Slime Rancher launch. Never commit a key, account details or a signed download URL.

## Checks

Run node tests/features.cjs with jsdom 26 in .dependencies. This includes tests/nexus.cjs with simulated catalog, free and Premium account flows. Rust tests cover wrong-game/file rejection, unsafe ZIP paths and disabling deployed files. CI builds the Windows MSI on release/nexus-1.2.0 without publishing to the stable channel.
