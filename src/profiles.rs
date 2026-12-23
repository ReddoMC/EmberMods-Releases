use super::*;
use std::collections::{BTreeMap, HashSet};
use zip::write::SimpleFileOptions;

const FILE_MAX: u64 = 1024 * 1024;
const TOTAL_MAX: u64 = 16 * 1024 * 1024;
const EXTENSIONS: &[&str] = &[
    "cfg",
    "ini",
    "conf",
    "json",
    "toml",
    "yaml",
    "yml",
    "xml",
    "properties",
    "txt",
];
fn safe(name: &str) -> bool {
    name.len() <= 500
        && name.split('/').count() <= 12
        && name.split('/').all(valid)
        && name
            .rsplit_once('.')
            .is_some_and(|(_, ext)| EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str()))
}
pub fn list(base: &Path) -> Result<Vec<String>> {
    fn visit(dir: &Path, prefix: &str, items: &mut Vec<String>) -> Result<()> {
        if prefix.matches('/').count() >= 12 {
            return Ok(());
        }
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
                continue;
            };
            if !valid(&name) {
                continue;
            }
            let path = format!("{prefix}{name}");
            let ty = entry.file_type()?;
            if ty.is_dir() {
                visit(&entry.path(), &format!("{path}/"), items)?
            } else if ty.is_file() && safe(&path) && entry.metadata()?.len() <= FILE_MAX {
                items.push(path)
            }
        }
        Ok(())
    }
    let mut items = vec![];
    visit(base, "", &mut items)?;
    items.sort();
    Ok(items)
}
pub fn checked(base: &Path, file: &str) -> Result<PathBuf> {
    ensure!(safe(file), "Invalid config path");
    let path = base.join(file);
    let info = fs::symlink_metadata(&path)?;
    ensure!(
        info.is_file()
            && info.len() <= FILE_MAX
            && path.canonicalize()?.starts_with(base.canonicalize()?),
        "Unsupported config file"
    );
    Ok(path)
}
pub fn edit(profile: &Path, config: &Path, input: &V) -> Result<V> {
    let file = s(&input["file"]);
    let p = checked(config, file)?;
    let old = fs::read_to_string(&p).context("This editor supports UTF-8 text files only.")?;
    if input["op"] == "readCfg" {
        return Ok(json!(old));
    }
    ensure!(
        input["original"] == old,
        "This file changed on disk. Reload it to avoid losing edits."
    );
    let body = input["body"].as_str().context("Missing content")?;
    ensure!(body.len() <= FILE_MAX as usize, "Config exceeds 1 MiB");
    let backup = profile.join("backups").join(file);
    fs::create_dir_all(backup.parent().unwrap())?;
    save(&backup, old.as_bytes())?;
    save(&p, body.as_bytes())?;
    Ok(json!(true))
}

struct Transfer {
    legacy: bool,
    skipped: usize,
    game: String,
    name: String,
    mods: Vec<V>,
    files: BTreeMap<String, Vec<u8>>,
}
static PENDING: Mutex<Option<Transfer>> = Mutex::new(None);
fn pack(config: &Path, g: &V, input: &V) -> Result<Vec<u8>> {
    ensure!(!input["mods"].as_object().is_some_and(|mods|mods.values().any(|m|m["imported"]==true)),
        "This profile contains local mods. Remove them from a copy of the profile before exporting; share the original mod files separately.");
    let mods: Vec<V> = input["mods"]
        .as_object()
        .context("Missing mods")?
        .values()
        .map(|m| json!({"full":m["full"],"enabled":m["off"]!=true}))
        .collect();
    ensure!(mods.len() <= 2048, "Too many packages");
    let manifest = json!({"format":"EmberMods/1","profile":input["profile"],"game":g["url"],"title":g["name"],"mods":mods});
    let mut zip = zip::ZipWriter::new(Cursor::new(vec![]));
    let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let legacy = matches!(s(&input["format"]), "r2z" | "code");
    let prefix = if legacy { r2::root(g) } else { "config" };
    zip.start_file(if legacy { "export.r2x" } else { "profile.json" }, options)?;
    let bytes = if legacy {
        r2::encode(&manifest)?
    } else {
        serde_json::to_vec_pretty(&manifest)?
    };
    zip.write_all(&bytes)?;
    let mut total = bytes.len() as u64;
    let files = input["files"]
        .as_array()
        .context("Missing config selection")?;
    ensure!(files.len() <= 512, "Choose at most 512 config files");
    for file in files {
        let file = s(file);
        let path = checked(config, file)?;
        let bytes = fs::read_to_string(path)
            .with_context(|| format!("Deselect {file}, which is not UTF-8 text"))?;
        ensure!(
            !bytes.contains('\0'),
            "Deselect {file}, which contains binary data"
        );
        total += bytes.len() as u64;
        ensure!(
            total <= TOTAL_MAX,
            "Choose fewer configs. The limit is 16 MiB."
        );
        zip.start_file(format!("{prefix}/{file}"), options)?;
        zip.write_all(bytes.as_bytes())?;
    }
    Ok(zip.finish()?.into_inner())
}
pub fn export(config: &Path, g: &V, input: &V) -> Result<V> {
    let bytes = pack(config, g, input)?;
    let kind = s(&input["format"]);
    if kind == "code" {
        ensure!(input["publish"] == true, "Confirm upload before sharing.");
        return r2::publish(&bytes);
    }
    let (ext, suffix, label) = if kind == "r2z" {
        ("r2z", "r2z", "r2modman profile")
    } else {
        ("emberpack", "emberpack", "EmberMods profile")
    };
    let Some(path) = rfd::FileDialog::new()
        .set_title("Export profile")
        .set_file_name(format!("{}-{}.{suffix}", g["id"], s(&input["profile"])))
        .add_filter(label, &[ext])
        .save_file()
    else {
        return Ok(V::Null);
    };
    ensure!(
        path.extension()
            .is_some_and(|e| e.eq_ignore_ascii_case(ext)),
        "Save the file with a .{ext} extension"
    );
    ensure!(
        !path.exists(),
        "Choose a new filename to keep the previous export."
    );
    let mut out = fs::File::create_new(&path)?;
    out.write_all(&bytes)?;
    Ok(json!(path))
}
fn parse(bytes: Vec<u8>, g: &V) -> Result<Transfer> {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes))?;
    ensure!(zip.len() <= 513, "Too many files in profile");
    let legacy = zip.file_names().any(|name| name == "export.r2x");
    let mut skipped = 0;
    let mut metadata = V::Null;
    let mut files = BTreeMap::new();
    let mut total = 0;
    let mut seen = HashSet::new();
    for i in 0..zip.len() {
        let f = zip.by_index(i)?;
        if f.is_dir() {
            continue;
        }
        let name = f.name().replace('\\', "/");
        ensure!(
            !name.starts_with('/')
                && !name.contains(':')
                && name.split('/').all(|c| c != ".." && c != "."),
            "Unexpected path in archive"
        );
        ensure!(
            f.size() <= FILE_MAX && seen.insert(name.to_lowercase()),
            "Oversized or duplicate file"
        );
        total += f.size();
        ensure!(total <= TOTAL_MAX, "Profile exceeds 16 MiB");
        let mut buf = vec![];
        let size = f.size();
        f.take(size + 1).read_to_end(&mut buf)?;
        ensure!(buf.len() as u64 == size, "Invalid file length");
        if legacy && name == "export.r2x" {
            metadata = r2::decode(&buf, g)?;
            continue;
        }
        if !legacy && name == "profile.json" {
            metadata = serde_json::from_slice(&buf)?;
            continue;
        }
        let file = if legacy {
            let prefix = format!("{}/", r2::root(g));
            let rel = name.strip_prefix(&prefix).or_else(|| {
                name.strip_prefix("BepInEx/config/")
                    .filter(|_| prefix == "config/")
            });
            let Some(file) = rel.filter(|f| safe(f)) else {
                skipped += 1;
                continue;
            };
            file
        } else {
            name.strip_prefix("config/")
                .context("Unexpected profile content")?
        };
        ensure!(
            safe(file) && std::str::from_utf8(&buf).is_ok() && !buf.contains(&0),
            "Invalid configuration file"
        );
        files.insert(file.to_owned(), buf);
    }
    ensure!(
        metadata["format"] == "EmberMods/1",
        "Choose an EmberMods profile pack"
    );
    ensure!(
        metadata["game"] == g["url"] && metadata["title"] == g["name"],
        "Select the matching game before importing this profile."
    );
    let mods = metadata["mods"].as_array().context("Missing mod list")?;
    ensure!(mods.len() <= 2048, "Too many mods");
    let mut keys = HashSet::new();
    for m in mods {
        let (a, b, _) = package(s(&m["full"]))?;
        ensure!(
            m["enabled"].is_boolean() && keys.insert(format!("{a}-{b}").to_lowercase()),
            "Duplicate or invalid mod entry"
        );
    }
    Ok(Transfer {
        legacy,
        skipped,
        game: s(&g["name"]).to_owned(),
        name: s(&metadata["profile"]).chars().take(40).collect(),
        mods: mods.clone(),
        files,
    })
}
pub fn preview(g: &V, code: Option<&str>) -> Result<V> {
    *PENDING.lock().unwrap() = None;
    let bytes = if let Some(code) = code {
        r2::get(code.trim())?
    } else {
        let Some(path) = rfd::FileDialog::new()
            .set_title("Import profile")
            .add_filter("Mod profiles", &["emberpack", "zip", "r2z"])
            .pick_file()
        else {
            return Ok(V::Null);
        };
        ensure!(
            fs::metadata(&path)?.len() <= 20 * 1024 * 1024,
            "Profile archive is too large"
        );
        fs::read(path)?
    };
    preview_bytes(bytes, g)
}
pub fn preview_bytes(bytes: Vec<u8>, g: &V) -> Result<V> {
    let data = parse(bytes, g)?;
    let preview = json!({"r2":data.legacy,"skipped":data.skipped,"profile":data.name,"mods":data.mods,"files":data.files.keys().collect::<Vec<_>>()});
    *PENDING.lock().unwrap() = Some(data);
    Ok(preview)
}
fn package_info(cache: &Path, full: &str, enabled: bool) -> Result<(String, V)> {
    let (owner, name, version) = package(full)?;
    let mut zip = zip::ZipArchive::new(fs::File::open(cache.join(format!("{full}.zip")))?)?;
    let entry = zip
        .file_names()
        .find(|f| f.eq_ignore_ascii_case("manifest.json"))
        .context("Package manifest missing")?
        .to_owned();
    let mut raw = String::new();
    zip.by_name(&entry)?
        .take(FILE_MAX)
        .read_to_string(&mut raw)?;
    let manifest: V = serde_json::from_str(raw.trim_start_matches('\u{feff}'))?;
    let deps = manifest["dependencies"]
        .as_array()
        .context("Invalid dependency list")?;
    for d in deps {
        package(s(d))?;
    }
    let key = format!("{owner}-{name}");
    Ok((
        key.clone(),
        json!({"key":key,"owner":owner,"name":name,"version":version,"full":full,"deps":deps,"off":!enabled,"description":s(&manifest["description"]).chars().take(512).collect::<String>(),"updated":"","downloads":0,"icon":format!("https://ccdn.thunderstore.io/live/repository/icons/{full}.png"),"url":format!("https://thunderstore.io/package/{owner}/{name}/")}),
    ))
}
fn target<'a>(state: &'a V, g: &V, input: &V) -> Result<&'a V> {
    let profiles = state[g["id"].to_string()]["profiles"]
        .as_object()
        .context("Open the game first")?;
    if input["existing"] == true {
        profiles
            .get(s(&input["target"]))
            .context("Target profile no longer exists")
    } else {
        Ok(&V::Null)
    }
}
fn import_plan(root: &Path, data: &Transfer, old: &V) -> Result<V> {
    let mut downloads = vec![];
    let (mut added, mut changed, mut kept) = (0, 0, 0);
    let mut keys = HashSet::new();
    for entry in &data.mods {
        let full = s(&entry["full"]);
        let (a, b, _) = package(full)?;
        let key = format!("{a}-{b}");
        keys.insert(key.clone());
        if old[&key].is_null() {
            added += 1;
        } else if old[&key]["full"] != full
            || (old[&key]["off"] == true) == (entry["enabled"] == true)
        {
            changed += 1;
        } else {
            kept += 1;
        }
        if !root.join("Downloads").join(format!("{full}.zip")).is_file() {
            downloads.push(full);
        }
    }
    let removed = old
        .as_object()
        .map(|mods| mods.keys().filter(|key| !keys.contains(*key)).count())
        .unwrap_or(0);
    Ok(
        json!({"downloads":downloads,"added":added,"changed":changed,"kept":kept,"removed":removed,"expectedMods":old}),
    )
}
pub fn plan(root: &Path, g: &V, input: &V) -> Result<V> {
    let slot = PENDING.lock().unwrap();
    let data = slot.as_ref().context("Choose the archive again")?;
    ensure!(
        data.game == g["name"],
        "Game changed. Choose the archive again."
    );
    let state: V = serde_json::from_slice(&fs::read(root.join("library.json"))?)?;
    import_plan(root, data, target(&state, g, input)?)
}
// All config changes are staged. Keep the old config tree as a backup and roll
// it back if promoting the staged tree or committing library state fails.
pub fn import(root: &Path, g: &V, input: &V) -> Result<V> {
    let mut slot = PENDING.lock().unwrap();
    let data = slot.as_ref().context("Choose the archive again")?;
    ensure!(
        data.game == g["name"],
        "Game changed. Select the archive again."
    );
    let existing = input["existing"] == true;
    let name = s(&input[if existing { "target" } else { "newName" }]);
    ensure!(
        valid(name)
            && name.len() <= 40
            && name.as_bytes()[0].is_ascii_alphanumeric()
            && name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || " _-".contains(c)),
        "Invalid profile name"
    );
    let state_path = root.join("library.json");
    let mut state: V = serde_json::from_slice(&fs::read(&state_path)?)?;
    let old = target(&state, g, input)?.clone();
    if existing {
        ensure!(
            input["expectedMods"] == old,
            "Target profile changed. Review the import again."
        );
    }
    let id = g["id"].to_string();
    let profiles = state[&id]["profiles"]
        .as_object()
        .context("Open the game first")?;
    if !existing {
        ensure!(
            !profiles.keys().any(|key| key.eq_ignore_ascii_case(name)),
            "Profile name already in use"
        );
    }
    let mut mods = json!({});
    for entry in &data.mods {
        let full = s(&entry["full"]);
        let (a, b, _) = package(full)?;
        let key = format!("{a}-{b}");
        let value = if old[&key]["full"] == full {
            let mut value = old[&key].clone();
            value["off"] = json!(entry["enabled"] != true);
            value
        } else {
            package_info(&root.join("Downloads"), full, entry["enabled"] == true)
                .with_context(|| format!("Could not restore {full}"))?
                .1
        };
        let mut value = value;
        if let Some(groups) = old[&key].get("groups") { value["groups"] = groups.clone(); }
        mods[key] = value;
    }
    state[&id]["profiles"][name] = mods;
    state[&id]["current"] = json!(name);
    let base = root.join(&id);
    fs::create_dir_all(&base)?;
    let dest = base.join(name);
    if existing {
        ensure!(dest.is_dir(), "Target profile directory is missing");
    } else {
        ensure!(!dest.exists(), "Profile directory already exists");
    }
    let relative = Path::new("active").join(loaders::config(s(&g["loader"])));
    let config = dest.join(&relative);
    // Reject links along generated profile paths, including backup parents.
    for relative in [relative.as_path(), Path::new("backups")] {
        let mut path = dest.clone();
        ensure!(
            !path
                .symlink_metadata()
                .is_ok_and(|m| m.file_type().is_symlink()),
            "Linked profile directory"
        );
        for component in relative.components() {
            path.push(component);
            ensure!(
                !path
                    .symlink_metadata()
                    .is_ok_and(|m| m.file_type().is_symlink()),
                "Linked profile directory"
            );
        }
    }
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_nanos();
    let stage = base.join(format!("_import-{stamp}"));
    let staged_config = stage.join("config");
    fs::create_dir(&stage)?;
    let backup = dest.join("backups").join(format!("import-{stamp}"));
    let (mut moved_old, mut promoted) = (false, false);
    let result = (|| -> Result<()> {
        fs::create_dir(&staged_config)?;
        if config.exists() {
            merge(&config, &staged_config)?;
        }
        for (file, bytes) in &data.files {
            if !input["files"]
                .as_array()
                .is_some_and(|files| files.iter().any(|v| s(v) == file))
            {
                continue;
            }
            let out = staged_config.join(file);
            fs::create_dir_all(out.parent().unwrap())?;
            fs::write(out, bytes)?;
        }
        if !existing {
            fs::create_dir(&dest)?;
        }
        fs::create_dir_all(config.parent().unwrap())?;
        if config.exists() {
            fs::create_dir_all(backup.parent().unwrap())?;
            fs::rename(&config, &backup)?;
            moved_old = true;
        }
        fs::rename(&staged_config, &config)?;
        promoted = true;
        save(&state_path, &serde_json::to_vec_pretty(&state)?)?;
        Ok(())
    })();
    if result.is_err() {
        if promoted {
            fs::remove_dir_all(&config)
                .context("Import failed; could not remove staged configs for rollback")?;
        }
        if moved_old {
            fs::rename(&backup, &config)
                .context("Import failed; restore the config backup before continuing")?;
        }
        if !existing && dest.exists() {
            let _ = fs::remove_dir_all(&dest);
        }
    }
    let _ = fs::remove_dir_all(stage);
    result?;
    *slot = None;
    Ok(state)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn share_restore_and_edit() -> Result<()> {
        let path = env::temp_dir().join(format!(
            "embermods-roundtrip-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)?
                .as_nanos()
        ));
        fs::create_dir(&path)?;
        let game = json!({"name":"Example","id":9,"url":"test","loader":"bepinex"});
        let cfg = path.join("source");
        fs::create_dir_all(cfg.join("mod"))?;
        fs::write(cfg.join("mod/main.cfg"), "a = true\r\n")?;
        fs::write(cfg.join("private.json"), "{}")?;
        fs::write(cfg.join("program.exe"), "ignored")?;
        assert_eq!(list(&cfg)?, vec!["mod/main.cfg", "private.json"]);
        let input = json!({"profile":"Source","files":["mod/main.cfg","private.json"],"mods":{"Demo-Example":{"full":"Demo-Example-1.0.2","off":true}}});
        let bytes = pack(&cfg, &game, &input)?;
        let mut legacy = input.clone();
        legacy["format"] = json!("r2z");
        let archive = pack(&cfg, &game, &legacy)?;
        let mut inspect = zip::ZipArchive::new(Cursor::new(&archive))?;
        assert!(inspect.by_name("export.r2x").is_ok());
        assert!(inspect.by_name("config/mod/main.cfg").is_ok());
        let restored = parse(archive.clone(), &game)?;
        assert!(restored.legacy);
        assert_eq!(restored.mods[0]["enabled"], false);
        assert_eq!(restored.files["mod/main.cfg"], b"a = true\r\n");
        assert!(parse(bytes.clone(), &json!({"url":"other"})).is_err());
        let draft = parse(bytes, &game)?;
        assert_eq!(draft.files.len(), 2);
        *PENDING.lock().unwrap() = Some(draft);
        fs::write(
            path.join("library.json"),
            r#"{"9":{"profiles":{"Default":{}},"current":"Default"}}"#,
        )?;
        fs::create_dir(path.join("Downloads"))?;
        let mut writer = zip::ZipWriter::new(fs::File::create(
            path.join("Downloads/Demo-Example-1.0.2.zip"),
        )?);
        writer.start_file("manifest.json", SimpleFileOptions::default())?;
        writer.write_all(br#"{"description":"fixture","dependencies":[]}"#)?;
        writer.finish()?;
        assert!(import(&path, &game, &json!({"newName":"default"})).is_err());
        let data = import(
            &path,
            &game,
            &json!({"newName":"Imported","files":["mod/main.cfg"]}),
        )?;
        assert_eq!(
            data["9"]["profiles"]["Imported"]["Demo-Example"]["off"],
            true
        );
        assert_eq!(
            data["9"]["profiles"]["Imported"]["Demo-Example"]["version"],
            "1.0.2"
        );
        let profile = path.join("9/Imported");
        let config = profile.join("active/BepInEx/config");
        assert_eq!(list(&config)?, vec!["mod/main.cfg"]);
        let update =
            json!({"file":"mod/main.cfg","original":"a = true\r\n","body":"a = false\r\n"});
        edit(&profile, &config, &update)?;
        assert!(edit(&profile, &config, &update).is_err());
        assert_eq!(
            fs::read_to_string(profile.join("backups/mod/main.cfg"))?,
            "a = true\r\n"
        );
        // Importing into an existing profile reuses matching package metadata,
        // drops absent packages, retains unselected configs and backs up edits.
        let mut current = data.clone();
        current["9"]["profiles"]["Imported"]["Extra-Mod"] = json!({"full":"Extra-Mod-1.0.0"});
        save(&path.join("library.json"), &serde_json::to_vec(&current)?)?;
        fs::write(config.join("local.cfg"), "keep this")?;
        let bytes = pack(&cfg, &game, &input)?;
        *PENDING.lock().unwrap() = Some(parse(bytes.clone(), &game)?);
        let request = json!({"existing":true,"target":"Imported","files":["mod/main.cfg"]});
        let planned = plan(&path, &game, &request)?;
        assert_eq!(planned["downloads"], json!([]));
        assert_eq!(planned["kept"], 1);
        assert_eq!(planned["removed"], 1);
        let mut request = request;
        request["expectedMods"] = json!({});
        assert!(import(&path, &game, &request).is_err());
        request["expectedMods"] = planned["expectedMods"].clone();
        let updated = import(&path, &game, &request)?;
        assert!(updated["9"]["profiles"]["Imported"]["Extra-Mod"].is_null());
        assert!(updated["9"]["profiles"]["Default"].is_object());
        assert_eq!(fs::read_to_string(config.join("local.cfg"))?, "keep this");
        assert_eq!(
            fs::read_to_string(config.join("mod/main.cfg"))?,
            "a = true\r\n"
        );
        let backups: Vec<_> = fs::read_dir(profile.join("backups"))?
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with("import-"))
            .collect();
        assert_eq!(backups.len(), 1);
        assert_eq!(
            fs::read_to_string(backups[0].path().join("mod/main.cfg"))?,
            "a = false\r\n"
        );
        // A failed state write restores the previous config tree.
        fs::write(cfg.join("mod/main.cfg"), "should roll back")?;
        *PENDING.lock().unwrap() = Some(parse(pack(&cfg, &game, &input)?, &game)?);
        request["expectedMods"] = updated["9"]["profiles"]["Imported"].clone();
        fs::create_dir(path.join("library.json.ember-tmp"))?;
        assert!(import(&path, &game, &request).is_err());
        assert_eq!(
            fs::read_to_string(config.join("mod/main.cfg"))?,
            "a = true\r\n"
        );
        assert_eq!(
            serde_json::from_slice::<V>(&fs::read(path.join("library.json"))?)?,
            updated
        );
        fs::remove_dir(path.join("library.json.ember-tmp"))?;
        // Opening an associated pack selects its game and stages a review only.
        let archive = path.join("friend.emberpack");
        fs::write(&archive, bytes)?;
        fs::create_dir(path.join("OpenRequests"))?;
        fs::write(
            path.join("OpenRequests/1.json"),
            serde_json::to_vec(&archive)?,
        )?;
        let opened = opening::next(&path, &json!([game.clone()]))?;
        assert_eq!(opened["id"], 9);
        assert_eq!(opened["preview"]["mods"][0]["enabled"], false);
        assert!(opening::next(&path, &json!([game]))?.is_null());
        *PENDING.lock().unwrap() = None;
        fs::remove_dir_all(path)?;
        Ok(())
    }
    #[test]
    fn restrict_import() {
        for bad in [
            "../bad.cfg",
            "..\\bad.ini",
            "file.dll",
            "C:/evil.ini",
            "/root.cfg",
            "a/COM1.cfg",
            "a/config.cfg:exe",
        ] {
            assert!(!safe(bad))
        }
        assert!(safe("ExampleMod/Config.cfg"));
    }
}
