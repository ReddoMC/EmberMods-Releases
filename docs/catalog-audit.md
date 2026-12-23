# EmberMods catalog audit

The [per-game matrix](../tests/catalog.json) records 234 Thunderstore communities. At audit time, 232 listed a recognized runtime, Ancient Dungeon VR used native mod loading, and Disco Elysium listed only other managers. Disco Elysium has a negative test for a missing loader. Do not silently install an unrelated pack.

## Coverage

- The UI tests run the install planner with a mock plugin for every game. They check automatic selection, explicit dependencies, known historical names and conflicting loaders. Aloft requires an explicit selection when no dependency identifies the runtime. PATAPON and Subnautica default to their standard game packs. Resonite needs BepisLoader even when using the renderer.
- The Windows Rust tests reconstruct 77 distinct loader ZIP layouts with placeholder bytes. They run folder validation and Check profile against temporary installations, including alternate packs. The fixtures contain package names, versions, file names and Doorstop target lines. The tests never run a downloaded binary.
- The checks model the configured executable names and Unity backend. They cannot verify that each store build still uses those names, that a game starts, or that individual plugins are compatible. A loader alias satisfies a package dependency only. It cannot port a plugin between Unity runtimes.

## Refreshing the evidence

Run `node tools/audit-catalog.cjs` from the repository root with Node 24 and PowerShell 7. Allow roughly 600 MB for loader downloads plus catalog traffic. The script writes candidate fixtures to a new temporary directory. Review warnings, changed package owners, dependencies and versions before replacing `tests/catalog.json` and `tests/layouts.json.gz`. Keep loader IDs explicit. Never infer trust from a package name alone.

Run `node tests/features.cjs` with the workflow's jsdom dependency and `cargo test --release --locked --bin embermods-preview compatibility` on Windows with the normal build prerequisites. The Windows validation workflow runs both suites.
