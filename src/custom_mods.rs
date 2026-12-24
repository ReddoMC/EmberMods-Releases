//! Local packages use content-addressed cache entries and the same loader staging as catalog mods.
use super::*;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashSet};
use zip::write::SimpleFileOptions;
const MAX: u64 = 256 << 20;
const TOTAL: u64 = 1 << 30;
static DROPPED: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
static PENDING: Mutex<Option<(String, Vec<V>)>> = Mutex::new(None);

pub fn dropped(paths: Vec<PathBuf>) {
    *DROPPED.lock().unwrap() = paths;
}
pub fn valid_component(name: &str) -> bool {
    let base = name
        .split('.')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_uppercase();
    !name.is_empty()
        && !matches!(name, "." | "..")
        && name.encode_utf16().count() < 255
        && !name.ends_with(['.', ' '])
        && !matches!(base.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        && !(base.len() == 4
            && (base.starts_with("COM") || base.starts_with("LPT"))
            && base.as_bytes()[3].is_ascii_digit())
        && !name
            .chars()
            .any(|c| c.is_control() || "<>:\"/\\|?*".contains(c))
}
fn safe(path: &str) -> bool {
    path.len() < 1000 && path.split('/').count() <= 24 && path.split('/').all(valid_component)
}
pub(super) fn read_entries(path: &Path) -> Result<BTreeMap<String, Vec<u8>>> {
    let mut files = BTreeMap::new();
    let mut total = 0;
    fn add(
        files: &mut BTreeMap<String, Vec<u8>>,
        total: &mut u64,
        name: String,
        data: Vec<u8>,
    ) -> Result<()> {
        ensure!(safe(&name), "Unsupported mod path: {name}");
        *total += data.len() as u64;
        ensure!(
            *total <= TOTAL && files.len() < 10000,
            "Mod exceeds 1 GiB or 10,000 files"
        );
        ensure!(
            !files.keys().any(|k| k.eq_ignore_ascii_case(&name)),
            "Duplicate mod path: {name}"
        );
        files.insert(name, data);
        Ok(())
    }
    fn walk(
        base: &Path,
        path: &Path,
        files: &mut BTreeMap<String, Vec<u8>>,
        total: &mut u64,
    ) -> Result<()> {
        let meta = fs::symlink_metadata(path)?;
        ensure!(!meta.is_symlink(), "Linked mod files are unsupported");
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            ensure!(
                meta.file_attributes() & 0x400 == 0,
                "Linked mod files are unsupported"
            );
        }
        if meta.is_dir() {
            for item in fs::read_dir(path)? {
                walk(base, &item?.path(), files, total)?;
            }
        } else {
            ensure!(
                meta.is_file() && meta.len() <= MAX,
                "Mod file exceeds 256 MiB"
            );
            add(
                files,
                total,
                path.strip_prefix(base)?
                    .to_string_lossy()
                    .replace('\\', "/"),
                fs::read(path)?,
            )?;
        }
        Ok(())
    }
    let meta = fs::symlink_metadata(path)?;
    if meta.is_dir() {
        walk(path, path, &mut files, &mut total)?;
    } else if path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("zip"))
    {
        ensure!(
            meta.is_file() && meta.len() <= MAX,
            "Mod ZIP exceeds 256 MiB"
        );
        let mut zip = zip::ZipArchive::new(fs::File::open(path)?)?;
        ensure!(zip.len() <= 10000, "Too many mod files");
        for i in 0..zip.len() {
            let f = zip.by_index(i)?;
            if f.is_dir() {
                continue;
            }
            ensure!(
                f.unix_mode().is_none_or(|m| m & 0o170000 != 0o120000),
                "Linked archive entries are unsupported"
            );
            let raw = f.name().replace('\\', "/");
            let name = raw.trim_start_matches("./").to_owned();
            ensure!(
                safe(&name) && f.size() <= MAX && f.size() <= TOTAL - total,
                "Unsupported or oversized mod entry: {name}"
            );
            let size = f.size();
            let mut bytes = Vec::new();
            f.take(size + 1).read_to_end(&mut bytes)?;
            ensure!(bytes.len() as u64 == size, "Invalid ZIP entry");
            add(&mut files, &mut total, name, bytes)?;
        }
    } else {
        let base = path.parent().context("Choose a mod file")?;
        walk(base, path, &mut files, &mut total)?;
    }
    ensure!(!files.is_empty(), "This mod contains no files");
    Ok(files)
}
fn unwrap(files: BTreeMap<String, Vec<u8>>, kind: &str) -> BTreeMap<String, Vec<u8>> {
    if kind == "godotml" {
        return files;
    }
    let mut files = files;
    loop {
        let Some((head, _)) = files.keys().next().and_then(|k| k.split_once('/')) else {
            break;
        };
        let head = head.to_owned();
        if [
            "bepinex",
            "plugins",
            "patchers",
            "monomod",
            "config",
            "mods",
            "userdata",
            "userlibs",
            "melonloader",
            "gdweave",
            "r2northstar",
            "returnofmodding",
            "rivet",
            "umm",
            "shimloader",
            "ue4ss",
            "addons",
            "lovely",
            "renderer",
            "scripts",
            "script",
            "content",
            "paks",
            "assets",
            "data",
            "mod",
            "lib",
            "libs",
            "res",
            "resources",
            "textures",
            "sounds",
            "translations",
            "localization",
            "languages",
            "fonts",
            "models",
            "audio",
            "images",
        ]
        .contains(&head.to_ascii_lowercase().as_str())
        {
            break;
        }
        let prefix = format!("{head}/");
        if !files.keys().all(|k| k.starts_with(&prefix)) {
            break;
        }
        files = files
            .into_iter()
            .map(|(k, v)| (k[prefix.len()..].to_owned(), v))
            .collect();
    }
    files
}
fn text<'a>(v: &'a V, keys: &[&str]) -> &'a str {
    keys.iter()
        .find_map(|k| v[*k].as_str().filter(|s| !s.trim().is_empty()))
        .unwrap_or("")
}
fn make(path: &Path, kind: &str) -> Result<(V, Vec<u8>)> {
    ensure!(
        kind != "godotml"
            || path.is_dir()
            || path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("zip")),
        "Godot mods must be imported as a complete mod ZIP or folder"
    );
    let entries = read_entries(path)?;
    // A selected folder already represents the package root. Never flatten its script/data folders.
    let mut files = if path.is_dir() {
        entries
    } else {
        unwrap(entries, kind)
    };
    if kind == "godotml" && path.is_dir() && files.contains_key("mod_main.gd") {
        let folder = path
            .file_name()
            .and_then(|n| n.to_str())
            .context("Choose the mod folder")?;
        files = files
            .into_iter()
            .map(|(k, v)| (format!("{folder}/{k}"), v))
            .collect();
    }
    let mut metadata = V::Null;
    for name in ["manifest.json", "mod.json", "info.json", "modinfo.json"] {
        if let Some((_, bytes)) = files
            .iter()
            .filter(|(k, _)| {
                k.rsplit('/')
                    .next()
                    .is_some_and(|n| n.eq_ignore_ascii_case(name))
            })
            .min_by_key(|(k, _)| k.len())
        {
            if bytes.len() <= 1 << 20 {
                if let Ok(value) = serde_json::from_slice::<V>(
                    bytes.strip_prefix(&[239, 187, 191]).unwrap_or(bytes),
                ) {
                    metadata = value;
                    break;
                }
            }
        }
    }
    let fallback = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Custom mod");
    let name = text(
        &metadata,
        &["display_name", "DisplayName", "name", "Name", "Id", "id"],
    );
    let name = if name.is_empty() { fallback } else { name }
        .chars()
        .take(160)
        .collect::<String>();
    let desc = text(&metadata, &["description", "Description", "desc"]);
    let description=if desc.is_empty(){
        files.iter().find(|(k,_)|k.rsplit('/').next().is_some_and(|n|n.eq_ignore_ascii_case("readme.md")||n.eq_ignore_ascii_case("readme.txt")))
            .and_then(|(_,v)|std::str::from_utf8(v).ok()).unwrap_or("Manually imported mod. Install its required loader and dependencies before playing.")
    }else{desc}.chars().take(512).collect::<String>();
    let owner = text(&metadata, &["author", "Author", "owner"]);
    let owner = if owner.is_empty() {
        metadata["author"]
            .as_array()
            .or_else(|| metadata["authors"].as_array())
            .map(|a| {
                a.iter()
                    .filter_map(V::as_str)
                    .collect::<Vec<_>>()
                    .join(", ")
            })
            .unwrap_or_else(|| "Local import".into())
    } else {
        owner.to_owned()
    };
    let version = text(&metadata, &["version_number", "version", "Version"]);
    let version = if version.is_empty() {
        "Unknown"
    } else {
        version
    };
    let icon = files
        .iter()
        .filter(|(k, v)| {
            v.len() <= 256 << 10
                && ["icon.png", "icon.jpg", "icon.jpeg", "icon.webp"]
                    .iter()
                    .any(|n| {
                        k.rsplit('/')
                            .next()
                            .is_some_and(|x| x.eq_ignore_ascii_case(n))
                    })
        })
        .min_by_key(|(k, _)| k.len())
        .map(|(k, bytes)| {
            let mime = if k.to_ascii_lowercase().ends_with(".png") {
                "image/png"
            } else if k.to_ascii_lowercase().ends_with(".webp") {
                "image/webp"
            } else {
                "image/jpeg"
            };
            format!("data:{mime};base64,{}", STANDARD.encode(bytes))
        })
        .unwrap_or_else(|| "/mark.svg".into());
    let deps = metadata["dependencies"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter(|v| package(s(v)).is_ok())
                .cloned()
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let mut archive = zip::ZipWriter::new(Cursor::new(vec![]));
    let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for (name, data) in &files {
        archive.start_file(name, options)?;
        archive.write_all(data)?;
    }
    let bytes = archive.finish()?.into_inner();
    ensure!(bytes.len() as u64 <= MAX, "Compressed mod exceeds 256 MiB");
    let hash = format!("{:x}", Sha256::digest(&bytes));
    let key = format!("Imported-{hash}");
    let m = json!({"key":key,"full":format!("{key}-0.0.0"),"imported":true,"sourceName":path.file_stem().and_then(|n|n.to_str()).unwrap_or(""),"name":name,"owner":owner.chars().take(160).collect::<String>(),"description":description,"version":version.chars().take(80).collect::<String>(),"icon":icon,"deps":deps,"off":false,"downloads":0,"updated":"","size":bytes.len(),"url":""});
    Ok((m, bytes))
}
pub fn preview(root: &Path, g: &V, source: &str) -> Result<V> {
    *PENDING.lock().unwrap() = None;
    let paths = match source {
        "drop" => std::mem::take(&mut *DROPPED.lock().unwrap()),
        "folder" => rfd::FileDialog::new()
            .set_title("Choose one mod folder")
            .pick_folder()
            .into_iter()
            .collect(),
        _ => rfd::FileDialog::new()
            .set_title("Choose custom mod ZIPs or files")
            .pick_files()
            .unwrap_or_default(),
    };
    if paths.is_empty() {
        return Ok(V::Null);
    }
    ensure!(
        paths.len() <= 32,
        "Import at most 32 mods at a time; use a ZIP or folder for mods with multiple files"
    );
    let cache = root.join("Downloads");
    fs::create_dir_all(&cache)?;
    let mut mods = Vec::new();
    let mut seen = HashSet::new();
    for path in paths {
        let (m, bytes) = make(&path, s(&g["loader"]))?;
        if !seen.insert(s(&m["key"]).to_owned()) {
            continue;
        }
        // Validate the actual loader destinations before offering the import.
        let stage = root.join("_custom-check");
        if stage.exists() {
            fs::remove_dir_all(&stage)?
        }
        fs::create_dir_all(&stage)?;
        let result = stage_package(g, s(&m["key"]), bytes.clone(), &stage).and_then(|_| {
            ensure!(
                fs::read_dir(&stage)?.next().is_some(),
                "No installable files found in this mod"
            );
            Ok(())
        });
        let _ = fs::remove_dir_all(&stage);
        result?;
        let dest = cache.join(format!("{}.zip", s(&m["full"])));
        if dest.exists() {
            ensure!(
                fs::read(&dest)? == bytes,
                "Imported mod cache is damaged. Remove its ZIP from the cache and import again."
            );
        } else {
            save(&dest, &bytes)?;
        }
        mods.push(m);
    }
    let token = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_nanos()
        .to_string();
    let preview = json!({"token":token,"mods":mods,"game":g["id"]});
    *PENDING.lock().unwrap() = Some((format!("{}:{token}", g["id"]), mods));
    Ok(preview)
}
fn payload_hashes(base: &Path) -> Result<BTreeMap<String, String>> {
    fn walk(base: &Path, dir: &Path, out: &mut BTreeMap<String, String>) -> Result<()> {
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            if entry.file_type()?.is_dir() {
                walk(base, &path, out)?;
            } else {
                out.insert(
                    path.strip_prefix(base)?
                        .to_string_lossy()
                        .replace('\\', "/")
                        .to_ascii_lowercase(),
                    format!("{:x}", Sha256::digest(fs::read(path)?)),
                );
            }
        }
        Ok(())
    }
    let mut out = BTreeMap::new();
    walk(base, base, &mut out)?;
    Ok(out)
}
fn equivalent(root: &Path, g: &V, local: &V, full: &str) -> Result<bool> {
    let (owner, _, _) = package(full)?;
    ensure!(owner != "Imported", "Choose a Thunderstore package");
    let cache = root.join("Downloads");
    let key = s(&local["key"]);
    let original = fs::read(cache.join(format!("{}.zip", s(&local["full"]))))?;
    ensure!(
        format!("Imported-{:x}", Sha256::digest(&original)) == key,
        "Imported mod cache changed; choose the original files again"
    );
    let remote = cache.join(format!("{full}.zip"));
    let files = unwrap(read_entries(&remote)?, s(&g["loader"]));
    if g["loader"] == "godotml" {
        // ZIP timestamps and compression are irrelevant; compare actual files.
        let local_files = read_entries(&cache.join(format!("{}.zip", s(&local["full"]))))?;
        let payload = |files: BTreeMap<String, Vec<u8>>| {
            files
                .into_iter()
                .filter(|(k, _)| {
                    !matches!(
                        k.to_ascii_lowercase().as_str(),
                        "manifest.json"
                            | "readme.md"
                            | "changelog.md"
                            | "icon.png"
                            | "icon.jpg"
                            | "icon.webp"
                            | "license"
                            | "license.txt"
                    )
                })
                .map(|(k, v)| (k.to_ascii_lowercase(), format!("{:x}", Sha256::digest(v))))
                .collect::<BTreeMap<_, _>>()
        };
        let local = payload(local_files);
        return Ok(!local.is_empty() && local == payload(files));
    }
    let mut archive = zip::ZipWriter::new(Cursor::new(vec![]));
    for (name, data) in files {
        archive.start_file(name, SimpleFileOptions::default())?;
        archive.write_all(&data)?;
    }
    let remote = archive.finish()?.into_inner();
    let stage = root.join("_custom-match");
    if stage.exists() {
        fs::remove_dir_all(&stage)?;
    }
    let left = stage.join("local");
    let right = stage.join("catalog");
    fs::create_dir_all(&left)?;
    fs::create_dir_all(&right)?;
    let result = (|| -> Result<bool> {
        stage_package(g, key, original, &left)?;
        if g["loader"] == "bepinex" {
            extract_imported(remote, &right, key)?;
        } else {
            loaders::unpack_imported(g, key, remote, &right)?;
        }
        let local = payload_hashes(&left)?;
        Ok(!local.is_empty() && local == payload_hashes(&right)?)
    })();
    let _ = fs::remove_dir_all(stage);
    result
}
pub fn match_thunderstore(root: &Path, g: &V, input: &V) -> Result<V> {
    let mut pending = PENDING.lock().unwrap();
    let (token, mods) = pending.as_mut().context("Choose the mod files again")?;
    ensure!(
        token == &format!("{}:{}", g["id"], s(&input["token"])),
        "Import preview changed"
    );
    let local = mods
        .iter_mut()
        .find(|m| m["key"] == input["key"])
        .context("Imported mod no longer available")?;
    let full = s(&input["full"]);
    let matched = equivalent(root, g, local, full)?;
    if matched {
        local["replacement"] = json!(full);
    }
    Ok(json!(matched))
}

pub fn commit(root: &Path, g: &V, input: &V) -> Result<V> {
    let mut pending = PENDING.lock().unwrap();
    let (token, mods) = pending.as_ref().context("Choose the mod files again")?;
    ensure!(
        token == &format!("{}:{}", g["id"], s(&input["token"])),
        "Import preview changed; choose files again"
    );
    let file = root.join("library.json");
    let mut state: V = serde_json::from_slice(&fs::read(&file)?)?;
    let game = &mut state[g["id"].to_string()];
    let profile = s(&input["profile"]);
    ensure!(game["current"] == profile, "Active profile changed");
    let target = game["profiles"][profile]
        .as_object_mut()
        .context("Profile no longer exists")?;
    ensure!(
        json!(target) == input["expectedMods"],
        "Profile changed; reopen the import preview"
    );
    for m in mods {
        if let Some(full) = m["replacement"].as_str() {
            let (owner, name, _) = package(full)?;
            let key = format!("{owner}-{name}");
            ensure!(
                target
                    .get(&key)
                    .is_some_and(|m| m["full"] == full && m["imported"] != true),
                "Install the verified Thunderstore package before completing import"
            );
            target.remove(s(&m["key"]));
            continue;
        }
        target
            .entry(s(&m["key"]).to_owned())
            .or_insert_with(|| m.clone());
    }
    save(&file, &serde_json::to_vec_pretty(&state)?)?;
    *pending = None;
    Ok(json!({"state":state}))
}
pub fn stage_package(g: &V, key: &str, data: Vec<u8>, stage: &Path) -> Result<()> {
    ensure!(
        key.starts_with("Imported-")
            && key.len() == 73
            && key[9..].bytes().all(|c| c.is_ascii_hexdigit()),
        "Invalid imported mod key"
    );
    ensure!(
        format!("{:x}", Sha256::digest(&data)) == key[9..],
        "Imported mod cache changed. Import the original files again."
    );
    if g["loader"] == "bepinex" {
        extract_imported(data, stage, key)
    } else {
        loaders::unpack_imported(g, key, data, stage)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn root() -> PathBuf {
        let p = env::temp_dir().join(format!(
            "ember-custom-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&p).unwrap();
        p
    }
    fn zip(path: &Path, files: &[(&str, &[u8])]) {
        let mut z = zip::ZipWriter::new(fs::File::create(path).unwrap());
        for (name, bytes) in files {
            z.start_file(*name, SimpleFileOptions::default()).unwrap();
            z.write_all(bytes).unwrap();
        }
        z.finish().unwrap();
    }
    #[test]
    fn local_metadata_wrappers_and_integrity() -> Result<()> {
        let root = root();
        let path = root.join("Example.zip");
        zip(&path,&[("Example/manifest.json",br#"{"name":"Example Mod","description":"Local description","version_number":"2.3.4","author":"Tester","dependencies":["Author-Dependency-1.0.0","not a package"]}"#),("Example/icon.png",b"png-fixture"),("Example/plugins/Example.dll",b"payload")]);
        let (m, data) = make(&path, "bepinex")?;
        assert_eq!(m["name"], "Example Mod");
        assert_eq!(m["description"], "Local description");
        assert_eq!(m["version"], "2.3.4");
        assert_eq!(m["deps"], json!(["Author-Dependency-1.0.0"]));
        assert!(s(&m["icon"]).starts_with("data:image/png;base64,"));
        let stage = root.join("stage");
        fs::create_dir(&stage)?;
        stage_package(
            &json!({"loader":"bepinex"}),
            s(&m["key"]),
            data.clone(),
            &stage,
        )?;
        assert_eq!(
            fs::read(stage.join(format!("BepInEx/plugins/{}/Example.dll", s(&m["key"]))))?,
            b"payload"
        );
        let mut bad = data;
        bad.push(0);
        assert!(stage_package(&json!({"loader":"bepinex"}), s(&m["key"]), bad, &stage).is_err());
        fs::remove_dir_all(root)?;
        Ok(())
    }
    #[test]
    fn all_game_loader_routes_accept_local_packages() -> Result<()> {
        let root = root();
        let games: V = serde_json::from_str(include_str!("games.json"))?;
        for g in games.as_array().unwrap() {
            let kind = s(&g["loader"]);
            let (source, dest) = match kind {
                "bepinex" | "bepisloader" => ("Example.dll", "BepInEx/plugins/KEY/Example.dll"),
                "melonloader" => ("Example.dll", "Mods/Example.dll"),
                "recursive-melonloader" => ("Example.dll", "Mods/KEY/Example.dll"),
                "gdweave" => ("manifest.json", "GDWeave/mods/KEY/manifest.json"),
                "godotml" => ("mod_main.gd", "mods/KEY.ts.zip"),
                "northstar" => ("mod.json", "R2Northstar/mods/KEY/mod.json"),
                "return-of-modding" => ("main.lua", "ReturnOfModding/plugins/KEY/main.lua"),
                "rivet" => ("Example.dll", "Rivet/Mods/KEY/Example.dll"),
                "umm" => ("Info.json", "UMM/Mods/KEY/Info.json"),
                "shimloader" => ("Example.pak", "shimloader/pak/KEY/Example.pak"),
                "none" | "lovely" => ("main.lua", "mods/KEY/main.lua"),
                _ => panic!("Missing loader fixture {kind}"),
            };
            let input = root.join("Example.zip");
            zip(&input, &[(source, b"fixture")]);
            let (m, data) = make(&input, kind)?;
            let stage = root.join("stage");
            fs::create_dir_all(&stage)?;
            stage_package(g, s(&m["key"]), data, &stage)
                .with_context(|| s(&g["name"]).to_owned())?;
            assert!(
                stage.join(dest.replace("KEY", s(&m["key"]))).is_file(),
                "{}: {dest}",
                g["name"]
            );
            fs::remove_dir_all(stage)?;
        }
        fs::remove_dir_all(root)?;
        Ok(())
    }
    #[test]
    fn local_layouts_keep_required_companions() -> Result<()> {
        let root = root();
        for (kind, files, expected) in [
            (
                "northstar",
                vec![
                    ("mod.json", b"{}".as_slice()),
                    ("mod/scripts/vscripts/test.nut", b"script"),
                ],
                vec![
                    "R2Northstar/mods/KEY/mod.json",
                    "R2Northstar/mods/KEY/mod/scripts/vscripts/test.nut",
                ],
            ),
            (
                "gdweave",
                vec![
                    ("Example/manifest.json", b"{}".as_slice()),
                    ("Example/main.gd", b"script"),
                ],
                vec!["GDWeave/mods/KEY/manifest.json", "GDWeave/mods/KEY/main.gd"],
            ),
            (
                "shimloader",
                vec![
                    ("UE4SS/Mods/Example/Scripts/main.lua", b"lua".as_slice()),
                    ("UE4SS/Mods/Example/enabled.txt", b""),
                ],
                vec![
                    "shimloader/mod/Example/Scripts/main.lua",
                    "shimloader/mod/Example/enabled.txt",
                ],
            ),
            (
                "melonloader",
                vec![
                    ("Mods/Example.dll", b"dll".as_slice()),
                    ("UserData/data.json", b"{}"),
                ],
                vec!["Mods/Example.dll", "UserData/data.json"],
            ),
        ] {
            let path = root.join("Example.zip");
            zip(&path, &files);
            let (m, data) = make(&path, kind)?;
            let stage = root.join("stage");
            fs::create_dir(&stage)?;
            stage_package(
                &json!({"loader":kind,"routes":[{"route":"Mods","defaultFileExtensions":[".dll"],"isDefaultLocation":true},{"route":"UserData"}]}),
                s(&m["key"]),
                data,
                &stage,
            )?;
            for dest in expected {
                assert!(
                    stage.join(dest.replace("KEY", s(&m["key"]))).is_file(),
                    "{kind} {dest}"
                );
            }
            fs::remove_dir_all(stage)?;
        }
        let scripts = root.join("Lua Example");
        fs::create_dir_all(scripts.join("Scripts"))?;
        fs::write(scripts.join("Scripts/main.lua"), b"lua")?;
        let (m, data) = make(&scripts, "shimloader")?;
        let stage = root.join("script-stage");
        fs::create_dir(&stage)?;
        stage_package(
            &json!({"loader":"shimloader","routes":[{"route":"shimloader/mod","isDefaultLocation":true,"trackingMethod":"subdir"}]}),
            s(&m["key"]),
            data,
            &stage,
        )?;
        assert!(
            stage
                .join(format!("shimloader/mod/{}/Scripts/main.lua", s(&m["key"])))
                .is_file()
        );
        let archive = root.join("Lua.zip");
        zip(&archive, &[("Scripts/main.lua", b"lua")]);
        let (m, data) = make(&archive, "shimloader")?;
        assert!(
            zip::ZipArchive::new(Cursor::new(data))?
                .by_name("Scripts/main.lua")
                .is_ok()
        );
        let _ = m;
        let folder = root.join("Author-Example");
        fs::create_dir(&folder)?;
        fs::write(folder.join("mod_main.gd"), b"script")?;
        let (_, data) = make(&folder, "godotml")?;
        assert!(
            zip::ZipArchive::new(Cursor::new(data))?
                .by_name("Author-Example/mod_main.gd")
                .is_ok()
        );
        fs::remove_dir_all(root)?;
        Ok(())
    }
    #[test]
    fn enabled_disabled_and_removed_imports_rebuild_the_active_profile() -> Result<()> {
        let root = root();
        let cache = root.join("Downloads");
        fs::create_dir(&cache)?;
        let source = root.join("main.lua");
        fs::write(&source, b"local mod")?;
        let (m, data) = make(&source, "none")?;
        fs::write(cache.join(format!("{}.zip", s(&m["full"]))), data)?;
        let key = s(&m["key"]);
        let profile = root.join("Default");
        let g = json!({"loader":"none"});
        let mut mods = json!({key:m});
        let active = loaders::prepare(&g, &profile, &cache, &mods)?;
        let file = active.join(format!("mods/{key}/main.lua"));
        assert!(file.is_file());
        mods[key]["off"] = json!(true);
        loaders::prepare(&g, &profile, &cache, &mods)?;
        assert!(!file.exists());
        mods[key]["off"] = json!(false);
        loaders::prepare(&g, &profile, &cache, &mods)?;
        assert!(file.is_file());
        mods.as_object_mut().unwrap().remove(key);
        loaders::prepare(&g, &profile, &cache, &mods)?;
        assert!(!file.exists());
        #[cfg(windows)]
        {
            let source = root.join("Example.dll");
            fs::write(&source, b"plugin")?;
            let (m, data) = make(&source, "bepinex")?;
            fs::write(cache.join(format!("{}.zip", s(&m["full"]))), data)?;
            let loader = loader_ids()[0];
            let full = format!("{loader}-1.0.0");
            zip(
                &cache.join(format!("{full}.zip")),
                &[(MONO, b"preloader"), ("winhttp.dll", b"bootstrap")],
            );
            let key = s(&m["key"]);
            let mut mods = json!({loader:{"full":full,"deps":[]},key:m});
            let active = prepare_game(&profile, &cache, &mods, &V::Null)?;
            let file = active.join(format!("BepInEx/plugins/{key}/Example.dll"));
            assert!(file.is_file());
            mods[key]["off"] = json!(true);
            prepare_game(&profile, &cache, &mods, &V::Null)?;
            assert!(!file.exists());
            mods[key]["off"] = json!(false);
            prepare_game(&profile, &cache, &mods, &V::Null)?;
            assert!(file.is_file());
            mods.as_object_mut().unwrap().remove(key);
            prepare_game(&profile, &cache, &mods, &V::Null)?;
            assert!(!file.exists());
        }
        fs::remove_dir_all(root)?;
        Ok(())
    }
    #[test]
    fn thunderstore_match_checks_payload_and_ignores_package_artwork() -> Result<()> {
        let root = root();
        let cache = root.join("Downloads");
        fs::create_dir(&cache)?;
        let source = root.join("Example.dll");
        fs::write(&source, b"same plugin")?;
        let (m, data) = make(&source, "bepinex")?;
        fs::write(cache.join(format!("{}.zip", s(&m["full"]))), data)?;
        let full = "Owner-Example-1.0.0";
        let remote = cache.join(format!("{full}.zip"));
        zip(
            &remote,
            &[
                ("manifest.json", b"{}"),
                ("README.md", b"different docs"),
                ("icon.png", b"icon"),
                ("BepInEx/plugins/Example.dll", b"same plugin"),
            ],
        );
        let g = json!({"loader":"bepinex"});
        assert!(equivalent(&root, &g, &m, full)?);
        zip(
            &remote,
            &[("BepInEx/plugins/Example.dll", b"changed plugin")],
        );
        assert!(!equivalent(&root, &g, &m, full)?);
        zip(
            &remote,
            &[
                ("BepInEx/plugins/Example.dll", b"same plugin"),
                ("BepInEx/plugins/extra.dll", b"additional dependency"),
            ],
        );
        assert!(!equivalent(&root, &g, &m, full)?);
        fs::remove_dir_all(root)?;
        Ok(())
    }
    #[test]
    fn unsafe_duplicate_and_empty_archives_rejected() -> Result<()> {
        let root = root();
        let path = root.join("Example.zip");
        for files in [
            vec![("../escape.dll", b"bad".as_slice())],
            vec![("/absolute.dll", b"bad".as_slice())],
            vec![("A.dll", b"a".as_slice()), ("a.dll", b"b".as_slice())],
            vec![],
        ] {
            zip(&path, &files);
            assert!(make(&path, "bepinex").is_err());
        }
        fs::remove_dir_all(root)?;
        Ok(())
    }
    #[test]
    fn commit_keeps_existing_enabled_state_and_checks_stale_profiles() -> Result<()> {
        let root = root();
        let key = "Imported-test";
        save(
            &root.join("library.json"),
            &serde_json::to_vec(
                &json!({"0":{"current":"Default","profiles":{"Default":{key:{"off":true}}}}}),
            )?,
        )?;
        *PENDING.lock().unwrap() = Some((
            "0:token".into(),
            vec![
                json!({"key":key,"off":false}),
                json!({"key":"Imported-new","imported":true}),
            ],
        ));
        let g = json!({"id":0});
        assert!(
            commit(
                &root,
                &g,
                &json!({"token":"token","profile":"Default","expectedMods":{}})
            )
            .is_err()
        );
        let result = commit(
            &root,
            &g,
            &json!({"token":"token","profile":"Default","expectedMods":{key:{"off":true}}}),
        )?;
        assert_eq!(
            result["state"]["0"]["profiles"]["Default"][key]["off"],
            true
        );
        assert_eq!(
            result["state"]["0"]["profiles"]["Default"]["Imported-new"]["imported"],
            true
        );
        assert!(PENDING.lock().unwrap().is_none());
        let source = root.join("Loose mod's ~name.dll");
        fs::write(&source, b"plugin")?;
        dropped(vec![source]);
        let g = json!({"id":0,"loader":"bepinex"});
        let preview = preview(&root, &g, "drop")?;
        assert_eq!(preview["mods"][0]["name"], "Loose mod's ~name");
        let previous = result["state"]["0"]["profiles"]["Default"].clone();
        let result = commit(
            &root,
            &g,
            &json!({"token":preview["token"],"profile":"Default","expectedMods":previous}),
        )?;
        let m = &preview["mods"][0];
        assert_eq!(
            result["state"]["0"]["profiles"]["Default"][s(&m["key"])]["imported"],
            true
        );
        assert!(
            root.join("Downloads")
                .join(format!("{}.zip", s(&m["full"])))
                .is_file()
        );
        let mut replacement = m.clone();
        replacement["replacement"] = json!("Owner-Catalog-1.0.0");
        *PENDING.lock().unwrap() = Some(("0:catalog".into(), vec![replacement]));
        let old = result["state"]["0"]["profiles"]["Default"].clone();
        assert!(
            commit(
                &root,
                &g,
                &json!({"token":"catalog","profile":"Default","expectedMods":old})
            )
            .is_err()
        );
        let mut state = result["state"].clone();
        state["0"]["profiles"]["Default"]["Owner-Catalog"] = json!({"full":"Owner-Catalog-1.0.0"});
        save(&root.join("library.json"), &serde_json::to_vec(&state)?)?;
        let converted = commit(
            &root,
            &g,
            &json!({"token":"catalog","profile":"Default","expectedMods":state["0"]["profiles"]["Default"]}),
        )?;
        assert!(converted["state"]["0"]["profiles"]["Default"][s(&m["key"])].is_null());
        assert_eq!(
            converted["state"]["0"]["profiles"]["Default"]["Owner-Catalog"]["full"],
            "Owner-Catalog-1.0.0"
        );

        fs::remove_dir_all(root)?;
        Ok(())
    }
}
