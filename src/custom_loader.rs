//! Game-scoped, immutable snapshots of complete local BepInEx loader packs.
use super::*;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use zip::write::SimpleFileOptions;
const MARKER: &str = ".ember-custom-loader.json";
fn child(dir: &Path, name: &str) -> Option<PathBuf> {
    fs::read_dir(dir)
        .ok()?
        .flatten()
        .find(|e| e.file_name().to_string_lossy().eq_ignore_ascii_case(name))
        .map(|e| e.path())
}
fn root_folder(dir: &Path, depth: usize) -> Result<Vec<PathBuf>> {
    if child(dir, "winhttp.dll").is_some()
        && child(dir, "doorstop_config.ini").is_some()
        && child(dir, "BepInEx").is_some()
    {
        return Ok(vec![dir.to_owned()]);
    }
    if depth == 0 {
        return Ok(vec![]);
    }
    let mut found = vec![];
    for entry in fs::read_dir(dir)?.take(64) {
        let entry = entry?;
        if entry.file_type()?.is_dir() && !entry.file_type()?.is_symlink() {
            #[cfg(windows)]
            {
                use std::os::windows::fs::MetadataExt;
                if entry.metadata()?.file_attributes() & 0x400 != 0 {
                    continue;
                }
            }
            found.extend(root_folder(&entry.path(), depth - 1)?);
        }
    }
    Ok(found)
}
fn source_files(path: &Path) -> Result<BTreeMap<String, Vec<u8>>> {
    let files = if path.is_dir() {
        let selected = if path
            .file_name()
            .is_some_and(|n| n.eq_ignore_ascii_case("BepInEx"))
            && child(path, "winhttp.dll").is_none()
        {
            path.parent().context("Choose the loader pack folder")?
        } else {
            path
        };
        let roots = root_folder(selected, 2)?;
        ensure!(
            roots.len() == 1,
            "Choose one complete BepInEx loader folder containing winhttp.dll, doorstop_config.ini and BepInEx"
        );
        let root = &roots[0];
        let mut files = BTreeMap::new();
        let mut total = 0usize;
        for name in [
            "BepInEx",
            "dotnet",
            "mono",
            "winhttp.dll",
            "doorstop_config.ini",
        ] {
            let Some(path) = child(root, name) else {
                continue;
            };
            for (relative, bytes) in custom_mods::read_entries(&path)? {
                total += bytes.len();
                ensure!(total <= 1 << 30, "Loader exceeds 1 GiB");
                let key = if path.is_dir() {
                    format!("{name}/{relative}")
                } else {
                    name.to_owned()
                };
                files.insert(key, bytes);
            }
        }
        files
    } else {
        ensure!(
            path.extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("zip")),
            "Choose a loader ZIP"
        );
        custom_mods::read_entries(path)?
    };
    let roots: Vec<_> = files
        .keys()
        .filter(|k| {
            k.rsplit('/')
                .next()
                .is_some_and(|n| n.eq_ignore_ascii_case("winhttp.dll"))
        })
        .filter_map(|k| {
            let prefix = &k[..k.len() - 11];
            (files
                .keys()
                .any(|f| f.eq_ignore_ascii_case(&format!("{prefix}doorstop_config.ini")))
                && files.keys().any(|f| {
                    f.to_ascii_lowercase()
                        .starts_with(&format!("{prefix}bepinex/").to_ascii_lowercase())
                }))
            .then(|| prefix.to_owned())
        })
        .collect();
    ensure!(
        roots.len() == 1,
        "The ZIP must contain one complete Windows BepInEx loader pack"
    );
    let prefix = &roots[0];
    let mut normalized = BTreeMap::new();
    for (name, data) in files {
        if !name
            .to_ascii_lowercase()
            .starts_with(&prefix.to_ascii_lowercase())
        {
            continue;
        }
        let rest = &name[prefix.len()..];
        let mut parts: Vec<String> = rest.split('/').map(str::to_owned).collect();
        let first = match parts[0].to_ascii_lowercase().as_str() {
            "bepinex" => "BepInEx",
            "mono" => "mono",
            "dotnet" => "dotnet",
            "winhttp.dll" => "winhttp.dll",
            "doorstop_config.ini" => "doorstop_config.ini",
            _ => continue,
        };
        parts[0] = first.into();
        if first == "BepInEx"
            && parts.len() > 1
            && ["core", "plugins", "patchers", "config"]
                .contains(&parts[1].to_ascii_lowercase().as_str())
        {
            parts[1] = parts[1].to_ascii_lowercase()
        }
        normalized.insert(parts.join("/"), data);
    }
    details(&normalized)?;
    Ok(normalized)
}
fn details(files: &BTreeMap<String, Vec<u8>>) -> Result<V> {
    ensure!(
        files.get("winhttp.dll").is_some_and(|d| !d.is_empty()),
        "The loader is missing winhttp.dll"
    );
    let ini = std::str::from_utf8(
        files
            .get("doorstop_config.ini")
            .context("The loader is missing doorstop_config.ini")?,
    )?
    .trim_start_matches('\u{feff}');
    let target = ini
        .lines()
        .filter_map(|l| l.split_once('='))
        .find(|(k, _)| {
            matches!(
                k.trim().to_ascii_lowercase().as_str(),
                "targetassembly" | "target_assembly"
            )
        });
    let legacy = target
        .map(|(k, _)| k.trim().eq_ignore_ascii_case("targetAssembly"))
        .unwrap_or_else(|| ini.to_ascii_lowercase().contains("[unitydoorstop]"));
    let target = if let Some((_, value)) = target {
        let value = value.trim().trim_matches('"').replace('\\', "/");
        let relative = value
            .to_ascii_lowercase()
            .find("bepinex/")
            .map(|i| value[i..].to_owned())
            .unwrap_or(value);
        ensure!(
            relative.split('/').all(custom_mods::valid_component),
            "The Doorstop target must be inside the loader pack"
        );
        let candidates: Vec<_> = files
            .keys()
            .filter(|p| {
                p.starts_with("BepInEx/")
                    && (p.eq_ignore_ascii_case(&relative)
                        || !relative.contains('/')
                            && p.rsplit('/')
                                .next()
                                .is_some_and(|n| n.eq_ignore_ascii_case(&relative)))
            })
            .collect();
        ensure!(
            candidates.len() == 1,
            "The target DLL in doorstop_config.ini is missing from this loader pack"
        );
        candidates[0].to_owned()
    } else {
        let names = [
            MONO,
            OLD_IL,
            IL,
            "BepInEx/core/BepInEx.Unity.Mono.Preloader.dll",
        ];
        let candidates: Vec<_> = files
            .keys()
            .filter(|k| names.iter().any(|n| k.eq_ignore_ascii_case(n)))
            .collect();
        ensure!(
            candidates.len() == 1,
            "Cannot identify the preloader DLL. Choose a complete pack with a target in doorstop_config.ini"
        );
        candidates[0].to_owned()
    };
    ensure!(
        target.to_ascii_lowercase().ends_with(".dll") && files[&target].len() > 0,
        "Invalid preloader DLL"
    );
    let lower = target.to_ascii_lowercase();
    let il2cpp = lower.contains("il2cpp")
        || (!lower.ends_with("bepinex.preloader.dll")
            && !lower.contains("mono.preloader.dll")
            && (files.contains_key("dotnet/coreclr.dll")
                || files.contains_key("mono/MonoBleedingEdge/EmbedRuntime/mono-2.0-sgen.dll")));
    if il2cpp {
        for file in if legacy {
            vec![
                "mono/MonoBleedingEdge/EmbedRuntime/mono-2.0-sgen.dll",
                "mono/MonoBleedingEdge/etc/mono/config",
                "mono/Managed/mscorlib.dll",
            ]
        } else {
            vec!["dotnet/coreclr.dll", "dotnet/System.Private.CoreLib.dll"]
        } {
            ensure!(
                files.contains_key(file),
                "The IL2CPP loader is missing {file}"
            );
        }
    }
    Ok(json!({"target":target,"il2cpp":il2cpp,"legacy":legacy}))
}
fn archive(files: &BTreeMap<String, Vec<u8>>) -> Result<Vec<u8>> {
    let mut zip = zip::ZipWriter::new(Cursor::new(vec![]));
    let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for (name, bytes) in files {
        zip.start_file(name, opts)?;
        zip.write_all(bytes)?;
    }
    let bytes = zip.finish()?.into_inner();
    ensure!(bytes.len() <= 256 << 20, "Loader ZIP exceeds 256 MiB");
    Ok(bytes)
}
pub fn selected(root: &Path, id: usize) -> Result<Option<PathBuf>> {
    let state: V = if root.join("library.json").is_file() {
        serde_json::from_slice(&fs::read(root.join("library.json"))?)?
    } else {
        json!({})
    };
    let choice = &state[id.to_string()]["customLoader"];
    if choice.is_null() {
        return Ok(None);
    }
    let id = s(&choice["id"]);
    ensure!(
        id.len() == 64 && id.bytes().all(|c| c.is_ascii_hexdigit()),
        "Choose the custom loader again in game Settings"
    );
    let path = root.join("CustomLoaders").join(format!("{id}.zip"));
    ensure!(
        path.is_file(),
        "Custom loader snapshot is missing. Choose it again in game Settings"
    );
    Ok(Some(path))
}
pub fn manage(root: &Path, g: &V, input: &V) -> Result<V> {
    ensure!(
        g["loader"] == "bepinex",
        "Custom loaders are available for BepInEx games"
    );
    let file = root.join("library.json");
    let mut state: V = serde_json::from_slice(&fs::read(&file)?)?;
    let game = &mut state[g["id"].to_string()];
    ensure!(
        game.is_object() && game["customLoader"] == input["expected"],
        "Game settings changed. Reopen this page"
    );
    if input["action"] == "clear" {
        game.as_object_mut().unwrap().remove("customLoader");
    } else {
        let source = if input["action"] == "folder" {
            rfd::FileDialog::new()
                .set_title("Choose the complete BepInEx loader folder")
                .pick_folder()
        } else {
            ensure!(input["action"] == "zip", "Choose a folder or ZIP");
            rfd::FileDialog::new()
                .set_title("Choose the complete BepInEx loader ZIP")
                .add_filter("BepInEx ZIP", &["zip"])
                .pick_file()
        };
        let Some(source) = source else {
            return Ok(V::Null);
        };
        let files = source_files(&source)?;
        let mut info = details(&files)?;
        let bytes = archive(&files)?;
        let id = format!("{:x}", Sha256::digest(&bytes));
        let cache = root.join("CustomLoaders");
        fs::create_dir_all(&cache)?;
        save(&cache.join(format!("{id}.zip")), &bytes)?;
        info["id"] = json!(id);
        info["name"] = json!(
            source
                .file_name()
                .unwrap()
                .to_string_lossy()
                .chars()
                .take(160)
                .collect::<String>()
        );
        game["customLoader"] = info;
    }
    save(&file, &serde_json::to_vec_pretty(&state)?)?;
    Ok(json!({"state":state}))
}
pub fn apply(path: &Path, stage: &Path) -> Result<()> {
    let id = path
        .file_stem()
        .and_then(|n| n.to_str())
        .context("Invalid custom loader snapshot")?;
    ensure!(
        format!("{:x}", Sha256::digest(fs::read(path)?)) == id,
        "Custom loader snapshot changed. Choose the original folder or ZIP again"
    );
    let files = custom_mods::read_entries(path)?;
    let mut info = details(&files)?;
    info["id"] = json!(id);
    for (name, bytes) in files {
        ensure!(
            name.split('/').all(custom_mods::valid_component),
            "Invalid custom loader path"
        );
        let dest = stage.join(name);
        fs::create_dir_all(dest.parent().unwrap())?;
        fs::File::create_new(dest)?.write_all(&bytes)?;
    }
    let ini = fs::read_to_string(stage.join("doorstop_config.ini"))?;
    if !ini.lines().filter_map(|l| l.split_once('=')).any(|(k, _)| {
        matches!(
            k.trim().to_ascii_lowercase().as_str(),
            "targetassembly" | "target_assembly"
        )
    }) {
        let section = if info["legacy"] == true {
            "[UnityDoorstop]"
        } else {
            "[General]"
        };
        let key = if info["legacy"] == true {
            "targetAssembly"
        } else {
            "target_assembly"
        };
        let mut result = String::new();
        let mut added = false;
        for line in ini.lines() {
            result.push_str(line);
            result.push_str("\r\n");
            if !added && line.trim().eq_ignore_ascii_case(section) {
                result.push_str(&format!("{key}={}\r\n", s(&info["target"])));
                added = true;
            }
        }
        if !added {
            result.push_str(&format!("{section}\r\n{key}={}\r\n", s(&info["target"])))
        }
        fs::write(stage.join("doorstop_config.ini"), result)?;
    }
    fs::write(stage.join(MARKER), serde_json::to_vec(&info)?)?;
    Ok(())
}
pub fn info(active: &Path) -> Result<Option<V>> {
    if !active.join(MARKER).exists() {
        return Ok(None);
    }
    let info: V = serde_json::from_slice(&fs::read(active.join(MARKER))?)?;
    let target = s(&info["target"]);
    ensure!(
        target.starts_with("BepInEx/")
            && target.split('/').all(custom_mods::valid_component)
            && active.join(target).is_file(),
        "Custom preloader is missing. Reimport the loader in Settings"
    );
    Ok(Some(info))
}
pub fn snapshot_id(active: &Path) -> Option<String> {
    serde_json::from_slice::<V>(&fs::read(active.join(MARKER)).ok()?).ok()?["id"]
        .as_str()
        .map(str::to_owned)
}
pub fn check(root: &Path, id: usize) -> Result<V> {
    let Some(path) = selected(root, id)? else {
        return Ok(V::Null);
    };
    ensure!(
        format!("{:x}", Sha256::digest(fs::read(&path)?))
            == path.file_stem().unwrap().to_string_lossy(),
        "Custom loader snapshot changed. Select the original loader again"
    );
    details(&custom_mods::read_entries(&path)?)
}
pub fn managed_ini(active: &Path) -> Result<String> {
    let info = info(active)?.context("Missing custom loader metadata")?;
    let target = active.join(s(&info["target"]));
    let original = fs::read_to_string(active.join("doorstop_config.ini"))?;
    let original = original.trim_start_matches('\u{feff}');
    let wanted = if info["legacy"] == true {
        "[unitydoorstop]"
    } else {
        "[general]"
    };
    let mut section = String::new();
    let mut enabled = false;
    let mut header = false;
    for line in original.lines() {
        if line.trim().starts_with('[') {
            section = line.trim().to_ascii_lowercase();
            if section == wanted {
                header = true;
            }
        }
        if section == wanted
            && line
                .split_once('=')
                .is_some_and(|(k, _)| k.trim().eq_ignore_ascii_case("enabled"))
        {
            enabled = true;
        }
    }
    let mut result = String::new();
    if !header {
        result.push_str(&format!("{wanted}\r\nenabled=false\r\n"));
        enabled = true;
    }
    let mut section = String::new();
    for line in original.lines() {
        if line.trim().starts_with('[') {
            section = line.trim().to_ascii_lowercase();
            if section == wanted && !enabled {
                result.push_str(line);
                result.push_str("\r\nenabled=false\r\n");
                enabled = true;
                continue;
            }
        }
        if let Some((key, _)) = line.split_once('=') {
            match key.trim().to_ascii_lowercase().as_str() {
                "enabled" if matches!(section.as_str(), "[general]" | "[unitydoorstop]") => {
                    result.push_str(&format!("{key}=false\r\n"));
                    continue;
                }
                "runtimelib" | "configdir" | "corlibdir"
                    if section == "[monobackend]"
                        && info["il2cpp"] == true
                        && info["legacy"] == true =>
                {
                    let value = match key.trim().to_ascii_lowercase().as_str() {
                        "runtimelib" => "mono/MonoBleedingEdge/EmbedRuntime/mono-2.0-sgen.dll",
                        "configdir" => "mono/MonoBleedingEdge/etc",
                        "corlibdir" => "mono/Managed",
                        _ => unreachable!(),
                    };
                    result.push_str(&format!("{key}={}\r\n", value.replace('/', "\\")));
                    continue;
                }
                "targetassembly" | "target_assembly" => {
                    result.push_str(&format!("{key}={}\r\n", target.display()));
                    continue;
                }
                _ => (),
            }
        }
        result.push_str(line);
        result.push_str("\r\n");
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn root() -> PathBuf {
        let root = env::temp_dir().join(format!(
            "ember-loader-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&root).unwrap();
        root
    }
    fn fixture(root: &Path, target: &str, legacy: bool) -> Result<PathBuf> {
        let source = root.join("Tobey-style-loader");
        fs::create_dir_all(source.join("BepInEx/core"))?;
        fs::create_dir_all(source.join("BepInEx/plugins"))?;
        fs::write(source.join(target), b"custom-preloader")?;
        fs::write(
            source.join("BepInEx/plugins/loader-fix.dll"),
            b"bundled-fix",
        )?;
        fs::write(source.join("winhttp.dll"), b"custom-doorstop")?;
        fs::write(
            source.join("doorstop_config.ini"),
            format!(
                "{}\nenabled=true\n{}={target}\nredirectOutputLog=true\n[Other]\nenabled=true\n",
                if legacy {
                    "[UnityDoorstop]"
                } else {
                    "[General]"
                },
                if legacy {
                    "targetAssembly"
                } else {
                    "target_assembly"
                }
            ),
        )?;
        Ok(source)
    }
    fn snapshot(root: &Path, source: &Path) -> Result<PathBuf> {
        let bytes = archive(&source_files(source)?)?;
        let path = root.join(format!("{:x}.zip", Sha256::digest(&bytes)));
        fs::write(&path, bytes)?;
        Ok(path)
    }
    #[test]
    fn complete_folder_and_wrapped_zip_preserve_runtime_and_target() -> Result<()> {
        let root = root();
        let target = "BepInEx/core/Custom.Preloader.dll";
        let source = fixture(&root, target, true)?;
        fs::write(source.join("Subnautica.exe"), b"never-copy-game")?;
        let files = source_files(&source)?;
        assert!(!files.contains_key("Subnautica.exe"));
        assert_eq!(files, source_files(&source.join("BepInEx"))?);
        let named_root = root.join("two-packs");
        fs::create_dir(&named_root)?;
        let named = fixture(&named_root, target, true)?;
        let chosen = named_root.join("BepInEx");
        fs::rename(named, &chosen)?;
        fixture(&named_root, target, true)?;
        assert_eq!(source_files(&chosen)?, files);

        let mut zip = zip::ZipWriter::new(Cursor::new(vec![]));
        for (name, data) in &files {
            zip.start_file(
                format!("BepInExPack_Subnautica/{name}"),
                SimpleFileOptions::default(),
            )?;
            zip.write_all(data)?;
        }
        let wrapper = root.join("wrapped.zip");
        fs::write(&wrapper, zip.finish()?.into_inner())?;
        assert_eq!(source_files(&wrapper)?, files);
        let snap = snapshot(&root, &source)?;
        let active = root.join("active");
        fs::create_dir(&active)?;
        apply(&snap, &active)?;
        assert_eq!(info(&active)?.unwrap()["target"], target);
        assert!(Doorstop::read(&active)? == Doorstop::Legacy);
        let ini = managed_cfg(&active)?;
        assert!(ini.contains("enabled=false"));
        assert!(ini.contains("redirectOutputLog=true"));
        assert!(ini.contains("[Other]\r\nenabled=true"));
        let args = launch_args_target(&active, false, Doorstop::Legacy, Some(target));
        assert_eq!(args[0], "--doorstop-enable");
        assert_eq!(
            args[3],
            active.join(target.replace('/', "\\")).into_os_string()
        );
        fs::remove_dir_all(root)?;
        Ok(())
    }
    #[test]
    fn custom_runtime_replaces_catalog_pack_in_profile_preparation() -> Result<()> {
        let root = root();
        let source = fixture(
            &root,
            "BepInEx/core/BepInEx.Unity.Mono.Preloader.dll",
            false,
        )?;
        let snap = snapshot(&root, &source)?;
        let cache = root.join("Downloads");
        fs::create_dir(&cache)?;
        let mut zip = zip::ZipWriter::new(Cursor::new(vec![]));
        zip.start_file("plugins/Example.dll", SimpleFileOptions::default())?;
        zip.write_all(b"profile-mod")?;
        fs::write(
            cache.join("Team-Example-1.0.0.zip"),
            zip.finish()?.into_inner(),
        )?;
        let mods = json!({"Team-Example":{"full":"Team-Example-1.0.0","deps":["BepInEx-BepInExPack-5.4.0"]},"BepInEx-BepInExPack":{"full":"BepInEx-BepInExPack-5.4.0","deps":[]}});
        for name in ["Default", "Another"] {
            let active =
                prepare_game_with_loader(&root.join(name), &cache, &mods, &V::Null, Some(&snap))?;
            assert_eq!(fs::read(active.join("winhttp.dll"))?, b"custom-doorstop");
            assert!(
                active
                    .join("BepInEx/plugins/Team-Example/Example.dll")
                    .is_file()
            );
            assert!(active.join("BepInEx/plugins/loader-fix.dll").is_file());
            assert_eq!(info(&active)?.unwrap()["il2cpp"], false);
            assert!(Doorstop::read(&active)? == Doorstop::Current);
        }
        fs::write(source.join("winhttp.dll"), b"source-later-changed")?;
        assert_eq!(
            fs::read(root.join("Default/active/winhttp.dll"))?,
            b"custom-doorstop"
        );
        assert!(
            prepare_game(
                &root.join("No custom"),
                &cache,
                &json!({"Team-Example":mods["Team-Example"]}),
                &V::Null
            )
            .is_err()
        );
        fs::remove_dir_all(root)?;
        Ok(())
    }
    #[test]
    fn reject_incomplete_escaping_or_changed_loader_packs() -> Result<()> {
        let root = root();
        let source = fixture(&root, MONO, true)?;
        fs::write(
            source.join("doorstop_config.ini"),
            "[UnityDoorstop]\ntargetAssembly=../../outside.dll\n",
        )?;
        assert!(source_files(&source).is_err());
        fs::write(
            source.join("doorstop_config.ini"),
            format!("[UnityDoorstop]\ntargetAssembly={MONO}\n"),
        )?;
        let snap = snapshot(&root, &source)?;
        fs::write(&snap, b"changed")?;
        let stage = root.join("stage");
        fs::create_dir(&stage)?;
        assert!(apply(&snap, &stage).is_err());
        assert!(fs::read_dir(&stage)?.next().is_none());
        fs::remove_file(source.join("winhttp.dll"))?;
        assert!(source_files(&source).is_err());
        fs::remove_dir_all(root)?;
        Ok(())
    }
    #[test]
    fn custom_il2cpp_targets_keep_matching_native_runtimes() -> Result<()> {
        let root = root();
        for legacy in [false, true] {
            let base = root.join(if legacy { "legacy" } else { "current" });
            fs::create_dir(&base)?;
            let target = "BepInEx/core/Custom.IL2CPP.dll";
            let source = fixture(&base, target, legacy)?;
            let required = if legacy {
                vec![
                    "mono/MonoBleedingEdge/EmbedRuntime/mono-2.0-sgen.dll",
                    "mono/MonoBleedingEdge/etc/mono/config",
                    "mono/Managed/mscorlib.dll",
                ]
            } else {
                vec!["dotnet/coreclr.dll", "dotnet/System.Private.CoreLib.dll"]
            };
            for file in &required {
                let p = source.join(file);
                fs::create_dir_all(p.parent().unwrap())?;
                fs::write(p, b"runtime")?;
            }
            if legacy {
                let mut ini = fs::read_to_string(source.join("doorstop_config.ini"))?;
                ini.push_str("[MonoBackend]\nruntimeLib=C:/old/mono.dll\nconfigDir=C:/old/config\ncorlibDir=C:/old/managed\n");
                fs::write(source.join("doorstop_config.ini"), ini)?;
            }
            let snap = snapshot(&base, &source)?;
            let profile = base.join("Default");
            let active =
                prepare_game_with_loader(&profile, &base, &json!({}), &V::Null, Some(&snap))?;
            let meta = info(&active)?.unwrap();
            assert_eq!(meta["il2cpp"], true);
            assert_eq!(meta["legacy"], legacy);
            let door = Doorstop::read(&active)?;
            let args = launch_args_target(&active, true, door, Some(target));
            assert_eq!(
                args[3],
                active.join(target.replace('/', "\\")).into_os_string()
            );
            if legacy {
                assert!(managed_cfg(&active)?.contains("runtimeLib=mono\\MonoBleedingEdge"));
                let game = base.join("Game");
                fs::create_dir(&game)?;
                loaders::deploy(
                    &json!({"loader":"bepinex"}),
                    &profile,
                    &game,
                    Some(&active),
                    false,
                )?;
                assert!(game.join(required[0]).is_file());
            } else {
                assert_eq!(args[4], "--doorstop-clr-runtime-coreclr-path");
                assert_eq!(
                    Path::new(&args[5]).canonicalize()?,
                    active.join("dotnet/coreclr.dll").canonicalize()?
                );
            }
            fs::remove_file(source.join(required[0]))?;
            assert!(source_files(&source).is_err());
        }
        fs::remove_dir_all(root)?;
        Ok(())
    }
    #[test]
    fn custom_selection_is_per_game_and_clear_keeps_other_settings() -> Result<()> {
        let root = root();
        let source = fixture(&root, MONO, true)?;
        let snap = snapshot(&root, &source)?;
        let id = snap.file_stem().unwrap().to_string_lossy().to_string();
        let cache = root.join("CustomLoaders");
        fs::create_dir(&cache)?;
        fs::copy(&snap, cache.join(format!("{id}.zip")))?;
        let choice = json!({"id":id,"name":"Custom pack"});
        let state = json!({"190":{"customLoader":choice,"profiles":{"Default":{}},"favorite":true},"191":{"profiles":{"Default":{}}}});
        save(&root.join("library.json"), &serde_json::to_vec(&state)?)?;
        assert!(selected(&root, 190)?.is_some());
        assert!(selected(&root, 191)?.is_none());
        assert_eq!(check(&root, 190)?["target"], MONO);
        let result = manage(
            &root,
            &json!({"id":190,"loader":"bepinex"}),
            &json!({"action":"clear","expected":choice}),
        )?;
        assert!(result["state"]["190"]["customLoader"].is_null());
        assert_eq!(result["state"]["190"]["favorite"], true);
        assert!(cache.join(format!("{id}.zip")).is_file());
        fs::remove_dir_all(root)?;
        Ok(())
    }
    #[test]
    fn custom_loader_still_backs_up_and_restores_existing_game_bootstrap() -> Result<()> {
        let root = root();
        let source = fixture(&root, MONO, true)?;
        let snap = snapshot(&root, &source)?;
        let profile = root.join("0/Default");
        let active = prepare_game_with_loader(&profile, &root, &json!({}), &V::Null, Some(&snap))?;
        let game = root.join("Subnautica");
        fs::create_dir(&game)?;
        fs::write(game.join("winhttp.dll"), b"original-game-loader")?;
        fs::write(game.join("doorstop_config.ini"), b"original-config")?;
        let conflict = bootstrap::inspect(&profile, &active, &game)?
            .conflict()
            .context("Expected a backup confirmation")?;
        assert!(bootstrap::install(&profile, &active, &game, None).is_err());
        bootstrap::install(&profile, &active, &game, conflict["token"].as_str())?;
        assert_eq!(fs::read(game.join("winhttp.dll"))?, b"custom-doorstop");
        assert!(fs::read_to_string(game.join("doorstop_config.ini"))?.contains("enabled=false"));
        bootstrap::remove(&profile, &active, &game)?;
        assert_eq!(fs::read(game.join("winhttp.dll"))?, b"original-game-loader");
        assert_eq!(
            fs::read(game.join("doorstop_config.ini"))?,
            b"original-config"
        );
        fs::remove_dir_all(root)?;
        Ok(())
    }
}
