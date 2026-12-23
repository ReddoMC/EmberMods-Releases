use super::*;

// Only names and Doorstop target lines from public packages. Never execute a payload.
#[test]
fn catalog_profiles() -> Result<()> {
    let games: V = serde_json::from_str(GAMES)?;
    let matrix: Vec<V> = serde_json::from_str(include_str!("../tests/catalog.json"))?;
    let archives: V = serde_json::from_reader(flate2::read::GzDecoder::new(
        &include_bytes!("../tests/layouts.json.gz")[..],
    ))?;
    assert_eq!(matrix.len(), 234);
    assert_eq!(games.as_array().unwrap().len(), matrix.len());
    let root = tests::scratch();
    let cache = root.join("Downloads");
    fs::create_dir_all(&cache)?;
    for (key, a) in archives.as_object().unwrap() {
        let path = cache.join(format!("{key}-{}.zip", s(&a["version"])));
        let mut zip = zip::ZipWriter::new(fs::File::create(path)?);
        for f in a["files"].as_array().unwrap().iter().map(s) {
            zip.start_file(f, zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Stored))?;
            if f.to_lowercase().ends_with("doorstop_config.ini") {
                zip.write_all(s(&a["target"]).as_bytes())?;
            } else {
                zip.write_all(b"fixture")?;
            }
        }
        zip.finish()?;
    }
    let ids = loader_ids();
    let mut errors = Vec::new();
    for (id, row) in matrix.iter().enumerate() {
        let g = &games[id];
        for field in ["id", "name", "loader"] { assert_eq!(row[field], g[field]); }
        assert_eq!(row["id"], json!(id));
        let dir = root.join(format!("install-{id}"));
        fs::create_dir_all(&dir)?;
        let exe = g["exe"].as_array().unwrap().iter().map(s)
            .find(|f| f.to_lowercase().ends_with(".exe") && !f.eq_ignore_ascii_case("NorthstarLauncher.exe")).unwrap();
        fs::write(dir.join(exe), b"")?;
        game_folder(g, dir.to_str().unwrap()).with_context(|| format!("folder {}", g["name"]))?;
        let packs = row["packs"].as_array().unwrap();
        if id == 36 { assert!(packs.is_empty()); continue; }
        assert!(!packs.is_empty() || g["loader"] == "none");
        for index in 0..packs.len().max(1) {
            let mut mods = json!({});
            let mut il = false;
            for k in packs.iter().map(s).filter(|k| *k == s(&row["packs"][index]) || *k == "ResoniteModding-BepisLoader") {
                assert!(ids.contains(&k) || g["packs"].as_array().unwrap().contains(&json!(k)));
                let a = &archives[k];
                il |= a["files"].as_array().unwrap().iter().map(s).any(|p| p.ends_with("BepInEx.Unity.IL2CPP.dll") || p.ends_with("BepInEx.IL2CPP.dll"));
                let deps: Vec<_> = g["loaderAliases"].as_object().into_iter().flatten()
                    .filter(|(_, target)| *target == k).map(|(alias, _)| format!("{alias}-1.0.0")).collect();
                mods[k] = json!({"full":format!("{k}-{}",s(&a["version"])),"deps":deps});
            }
            let assembly = dir.join("GameAssembly.dll");
            if il { fs::write(&assembly, b"")?; } else if assembly.exists() { fs::remove_file(assembly)?; }
            let before = fs::read_dir(&dir)?.count();
            if let Err(e) = api(&root, &games, json!({"op":"check","profile":"Default","id":id,"folder":dir,"mods":mods})) {
                errors.push(format!("{} {}: {e:#}",g["name"],row["packs"][index]));
            }
            assert_eq!(before, fs::read_dir(&dir)?.count());
        }
    }
    fs::remove_dir_all(root)?;
    assert!(errors.is_empty(), "{}", errors.join("\n"));
    Ok(())
}
