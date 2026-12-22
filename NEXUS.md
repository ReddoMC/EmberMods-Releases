# Nexus Mods · 1.2.0 testing guide

This branch is for a small test group and Nexus review. The only Nexus game is the original Slime Rancher (Steam 433340, Nexus 2754). Existing Thunderstore game IDs are unchanged.

1. Back up your game saves. Select Slime Rancher, set its installation directory in Settings or use Steam detection, then use **Set up SRML**. Install [SRML](https://www.nexusmods.com/slimerancher/mods/2) separately using its official installer. It patches the game assembly. Ember Mods checks for the installed loader DLL.
2. Browse and search without an account. Open a mod to review the description and author instructions. Only install trusted SRML DLL mods packaged in ZIP files up to 128 MiB. The catalog also contains incompatible loaders, save files and other content. A DLL alone cannot establish compatibility.
3. Select Download and pick the correct file. Do not paste an API key or token. Log in only on the Nexus website.
4. Choose a main, optional or miscellaneous ZIP. Review listed Nexus dependencies, including the author's notes. Deselect optional items you don't need. Check the original page for third-party or unlisted requirements. Missing selected packages go through the same file selection process.
5. Confirm the manual download on the official Nexus page. Both free and Premium users use this flow in the beta. The window closes on completion. If login or download fails, close it, use View files and instructions in your browser and choose Use a ZIP I downloaded in my browser. Pick the matching ZIP. File size and archive layout are checked, not publisher identity.
6. Verify My mods, disabling, changing local profiles, and Update all. The app compares catalog versions, not every optional file revision. Check profile before playing. Play modded deploys the current profile under SRML/Mods. Play without managed mods removes Ember-managed files only. SRML itself and manual mods remain installed. Configs edits the default shared Windows SRML save configuration under LocalLow/Monomi Park/Slime Rancher/SRML/Config. Thunderstore sharing formats are unavailable for this provider.

## Release gate

Before a stable rollout, [register the app with Nexus](https://help.nexusmods.com/article/114-api-acceptable-use-policy) and verify real downloads and game launch. The beta uses public metadata and the normal website flow only. No personal API keys or unattended downloads.

## Checks

Run node tests/features.cjs with jsdom 26 in .dependencies. This includes tests/nexus.cjs with simulated catalog, browser handoff and local file selection. Rust tests cover site validation, unsafe ZIP paths and disabling deployed files. CI builds the Windows MSI on release/nexus-1.2.0 without publishing to the stable channel.
