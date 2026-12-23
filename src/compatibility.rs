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
        if id == 36 {
            assert_eq!(g["name"], "Disco Elysium");
            assert!(packs.is_empty());
            let err = api(&root, &games, json!({"op":"check","profile":"Default","id":id,"folder":dir,"mods":{}})).unwrap_err();
            assert!(format!("{err:#}").contains("No enabled BepInEx pack"));
            continue;
        }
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
            } else if g["loader"] == "bepinex" {
                assert_eq!(before, fs::read_dir(&dir)?.count());
                let active = root.join(id.to_string()).join("Default/active");
                let door = Doorstop::read(&active)?;
                let args = launch_args(&active, il, door);
                assert!(Path::new(&args[3]).is_file(), "Missing target for {}", g["name"]);
                // Also exercise a previously modded game folder. Layout-only
                // checks cannot detect bootstrap ownership/migration failures.
                let original_dll=b"existing-different-doorstop";
                let original_ini=b"existing-user-configuration";
                fs::write(dir.join("winhttp.dll"),original_dll)?;
                fs::write(dir.join("doorstop_config.ini"),original_ini)?;
                let conflict=bootstrap::inspect(active.parent().unwrap(),&active,&dir)?;
                let token=match conflict { bootstrap::Status::Conflict(t)=>t,_=>bail!("Missing migration option for {}",g["name"])};
                assert_eq!(fs::read(dir.join("winhttp.dll"))?,original_dll);
                bootstrap::install(active.parent().unwrap(),&active,&dir,Some(&token))?;
                assert!(matches!(bootstrap::inspect(active.parent().unwrap(),&active,&dir)?,bootstrap::Status::Managed));
                bootstrap::remove(active.parent().unwrap(),&active,&dir)?;
                assert_eq!(fs::read(dir.join("winhttp.dll"))?,original_dll);
                assert_eq!(fs::read(dir.join("doorstop_config.ini"))?,original_ini);
                fs::remove_file(dir.join("winhttp.dll"))?;fs::remove_file(dir.join("doorstop_config.ini"))?;
                if il && door == Doorstop::Legacy {
                    assert_eq!(args.len(), 4);
                    assert_eq!(managed_cfg(&active)?, BACKEND);
                    let profile = active.parent().unwrap();
                    loaders::deploy(g, profile, &dir, Some(&active), false)?;
                    assert!(dir.join("mono/Managed/mscorlib.dll").is_file());
                    assert!(!dir.join("BepInEx").exists());
                    loaders::deploy(g, profile, &dir, None, false)?;
                    assert!(!dir.join("mono/Managed/mscorlib.dll").exists());
                    // Deployment may leave empty parent directories in the mock install.
                    continue;
                }
            }
            assert_eq!(before, fs::read_dir(&dir)?.count());
        }
    }
    fs::remove_dir_all(root)?;
    assert!(errors.is_empty(), "{}", errors.join("\n"));
    Ok(())
}

#[test]
fn nested_steam_install() -> Result<()> {
    let root = tests::scratch();
    let game = json!({"id":28,"steam":"123","folder":"Chrono Ark/x64/Master"});
    let base = root.join("steamapps/common/Someone's Game & DLC!");
    let dir = base.join("x64/Master");
    fs::create_dir_all(&dir)?;
    fs::write(root.join("Steam.exe"), [])?;
    let manifest = root.join("steamapps/appmanifest_123.acf");
    fs::write(&manifest, "\"appid\" \"123\"\n\"installdir\" \"Someone's Game & DLC!\"\n\"StateFlags\" \"4\"")?;
    let games = json!([game]);
    let suffix = steam::suffix(&game);
    let installed = steam::installed_at(&root, &games);
    assert_eq!(Path::new(s(&installed["28"])).canonicalize()?, dir.canonicalize()?);
    assert!(steam::game_command(&root, "123", &dir, suffix).is_some());
    assert!(steam::game_command(&root, "123", &base, suffix).is_none());
    fs::write(manifest, "\"appid\" \"123\"\n\"installdir\" \"..\"\n\"StateFlags\" \"4\"")?;
    assert!(steam::installed_at(&root, &games)["28"].is_null());
    fs::remove_dir_all(root)?;
    Ok(())
}
