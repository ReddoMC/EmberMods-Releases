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
        ("zip", "ember.zip", "EmberMods profile")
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
        "Choose an EmberMods profile ZIP"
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
            .add_filter("Mod profiles", &["zip", "r2z"])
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
pub fn import(root: &Path, g: &V, input: &V) -> Result<V> {
    let mut slot = PENDING.lock().unwrap();
    let data = slot.as_ref().context("Choose the archive again")?;
    ensure!(
        data.game == g["name"],
        "Game changed. Select the archive again."
    );
    let name = s(&input["newName"]);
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
    let id = g["id"].to_string();
    let library = &mut state[&id];
    let profiles = library["profiles"]
        .as_object_mut()
        .context("Open the game first")?;
    ensure!(
        !profiles.keys().any(|k| k.eq_ignore_ascii_case(name)),
        "Profile name already in use"
    );
    let mut mods = json!({});
    for entry in &data.mods {
        let full = s(&entry["full"]);
        let (k, v) = package_info(&root.join("Downloads"), full, entry["enabled"] == true)
            .with_context(|| format!("Could not restore {full}"))?;
        mods[k] = v;
    }
    profiles.insert(name.into(), mods);
    library["current"] = json!(name);
    let base = root.join(id);
    fs::create_dir_all(&base)?;
    let dest = base.join(name);
    fs::create_dir(&dest).context("Choose a new profile name. The folder already exists.")?;
    let result = (|| -> Result<()> {
        let config = dest.join("active").join(loaders::config(s(&g["loader"])));
        fs::create_dir_all(&config)?;
        for (file, bytes) in &data.files {
            if !input["files"]
                .as_array()
                .is_some_and(|files| files.iter().any(|v| s(v) == file))
            {
                continue;
            }
            let out = config.join(file);
            fs::create_dir_all(out.parent().unwrap())?;
            fs::File::create_new(out)?.write_all(bytes)?;
        }
        save(&state_path, &serde_json::to_vec_pretty(&state)?)?;
        Ok(())
    })();
    if let Err(e) = result {
        let _ = fs::remove_dir_all(&dest);
        return Err(e);
    }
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
