#![cfg_attr(not(test), windows_subsystem = "windows")]
mod catalog;
mod detect;
mod custom_mods;
mod custom_loader;
mod window_effects;
mod bootstrap;
#[cfg(test)]
mod compatibility;
mod loaders;
mod logs;
mod profiles;
mod profile_actions;
mod r2;
mod steam;
mod epic;
mod launch_options;
mod update;
mod versions;
include!(concat!(env!("OUT_DIR"), "/covers.rs"));
mod running;
mod playtime;
mod activity;
mod opening;
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value as V, json};
use std::os::windows::process::CommandExt;
use std::{
    env, fs,
    io::{Cursor, Read, Write},
    path::{Path, PathBuf},
    process::Command,
    sync::Mutex,
};
const GAMES: &str = include_str!("games.json");
static LOCK: Mutex<()> = Mutex::new(());
fn s(v: &V) -> &str {
    v.as_str().unwrap_or("")
}
fn valid(x: &str) -> bool {
    let base = x.split('.').next().unwrap().trim().to_uppercase();
    !base.is_empty()
        && !matches!(base.as_str(), "CON" | "PRN" | "NUL" | "AUX")
        && !(base.len() == 4
            && base.ends_with(|c: char| c.is_ascii_digit())
            && (base.starts_with("COM") || base.starts_with("LPT")))
        && !x.ends_with(['.', ' '])
        && x.len() < 200
        && x.chars()
            .all(|c| c.is_alphanumeric() || " ._-+()[]@".contains(c))
}
fn fetch(url: &str) -> Result<Vec<u8>> {
    ensure!(
        [
            "https://thunderstore.io/",
            "https://ccdn.thunderstore.io/",
            "https://gcdn.thunderstore.io/"
        ]
        .iter()
        .any(|prefix| url.starts_with(prefix)),
        "Unexpected CDN"
    );
    let out = Command::new(PathBuf::from(env::var("SystemRoot")?).join("System32/curl.exe"))
        .creation_flags(0x08000000)
        .args([
            "-q",
            "--proto",
            "=https",
            "-fsSL",
            "--retry",
            "1",
            "--max-time",
            "150",
            "--max-filesize",
            "268435456",
            url,
        ])
        .output()?;
    ensure!(
        out.status.success(),
        "Thunderstore download failed. {}",
        String::from_utf8_lossy(&out.stderr)
    );
    Ok(out.stdout)
}
fn remote(url: &str) -> Result<V> {
    let mut data = fetch(url)?;
    if data.starts_with(&[31, 139]) {
        let mut buf = vec![];
        flate2::read::GzDecoder::new(&data[..])
            .take(256 << 20)
            .read_to_end(&mut buf)?;
        data = buf;
    }
    Ok(serde_json::from_slice(&data)?)
}
fn package(full: &str) -> Result<(&str, &str, &str)> {
    let mut parts = full.split('-');
    let (a, b, c) = (
        parts.next().unwrap_or(""),
        parts.next().unwrap_or(""),
        parts.next().unwrap_or(""),
    );
    ensure!(
        parts.next().is_none()
            && [a, b, c].iter().all(|p| valid(p)
                && p.bytes()
                    .all(|x| x.is_ascii_alphanumeric() || b"_.".contains(&x))),
        "Invalid package {full}"
    );
    Ok((a, b, c))
}
fn save(path: &Path, data: &[u8]) -> Result<()> {
    let temp = path.with_file_name(format!(
        "{}.ember-tmp",
        path.file_name().unwrap().to_string_lossy()
    ));
    fs::write(&temp, data)?;
    fs::rename(temp, path)?;
    Ok(())
}
fn extract(data: Vec<u8>, dir: &Path, key: &str, loader: bool) -> Result<()> {
    extract_mode(data,dir,key,loader,false)
}
fn extract_imported(data: Vec<u8>,dir: &Path,key: &str) -> Result<()> {
    extract_mode(data,dir,key,false,true)
}
fn extract_mode(data: Vec<u8>, dir: &Path, key: &str, loader: bool, imported: bool) -> Result<()> {
    let mut zip = zip::ZipArchive::new(Cursor::new(data))?;
    let mut total = 0u64;
    for i in 0..zip.len() {
        let f = zip.by_index(i)?;
        if f.is_dir()
            || f.name().ends_with("/dotnet/.version")
            || f.name().ends_with("/.doorstop_version")
            || f.name() == ".doorstop_version"
        {
            continue;
        }
        let raw = f.name().replace('\\', "/");
        let parts: Vec<_> = raw.split('/').collect();
        ensure!(
            parts.iter().all(|x| if imported {custom_mods::valid_component(x)} else {valid(x)}),
            "Unsupported archive path {raw}"
        );
        let file = *parts.last().unwrap();
        let lower = file.to_ascii_lowercase();
        if matches!(
            lower.as_str(),
            "manifest.json" | "icon.png" | "readme.md" | "changelog.md" | "license" | "license.txt"
        ) {
            continue;
        }
        let dest = if loader {
            if lower == "winhttp.dll" || lower == "doorstop_config.ini" {
                dir.join(lower)
            } else if let Some(j) = parts.iter().position(|x| *x == "dotnet" || *x == "mono") {
                dir.join(parts[j..].join("/"))
            } else if let Some(j) = parts.iter().position(|x| x.eq_ignore_ascii_case("BepInEx")) {
                dir.join(parts[j..].join("/"))
            } else {
                continue;
            }
        } else {
            let mut rest = &parts[..];
            if rest[0].eq_ignore_ascii_case("BepInEx") {
                rest = &rest[1..]
            }
            ensure!(!rest.is_empty(), "Missing filename");
            let mut base = dir.join("BepInEx");
            match rest[0].to_ascii_lowercase().as_str() {
                "plugins" | "patchers" | "monomod" => {
                    base = base.join(rest[0]).join(key);
                    rest = &rest[1..]
                }
                "config" => {
                    base = base.join("config");
                    rest = &rest[1..]
                }
                "core" | "winhttp.dll" | "doorstop_config.ini" => {
                    bail!("This package needs a custom loader")
                }
                _ => base = base.join("plugins").join(key),
            }
            base.join(rest.join("/"))
        };
        total = total.checked_add(f.size()).context("Archive too large")?;
        ensure!(total <= 1024 << 20, "Archive too large");
        fs::create_dir_all(dest.parent().unwrap())?;
        let mut out = fs::File::create_new(&dest)
            .with_context(|| format!("Conflicting file {}", dest.display()))?;
        let size = f.size();
        ensure!(
            std::io::copy(&mut f.take(size + 1), &mut out)? == size,
            "Invalid file size"
        );
    }
    Ok(())
}
fn merge(old: &Path, new: &Path) -> Result<()> {
    if old.is_dir() {
        fs::create_dir_all(new)?;
        for item in fs::read_dir(old)? {
            let item = item?;
            ensure!(!item.file_type()?.is_symlink(), "Linked config");
            merge(&item.path(), &new.join(item.file_name()))?
        }
    } else if old.is_file() {
        fs::copy(old, new)?;
    }
    Ok(())
}
fn loader_ids() -> Vec<&'static str> {
    serde_json::from_str(include_str!("loaders.json")).unwrap()
}
#[cfg(test)]
fn prepare(profile: &Path, cache: &Path, mods: &V) -> Result<PathBuf> {
    prepare_game(profile, cache, mods, &V::Null)
}
fn prepare_game(profile: &Path, cache: &Path, mods: &V, aliases: &V) -> Result<PathBuf> {
    prepare_game_with_loader(profile,cache,mods,aliases,None)
}
fn prepare_game_with_loader(profile:&Path,cache:&Path,mods:&V,aliases:&V,custom:Option<&Path>)->Result<PathBuf>{
    let ids = loader_ids();
    let count = mods
        .as_object()
        .context("Missing mods")?
        .iter()
        .filter(|(k, m)| m["off"] != true && ids.contains(&k.as_str()))
        .count();
    ensure!(
        custom.is_some() || count > 0,
        "No enabled BepInEx pack. Choose Set up loader or enable the pack in My mods."
    );
    ensure!(
        custom.is_some() || count == 1,
        "Multiple loaders enabled. Keep only the pack required by your game."
    );
    let stage = profile.join("staging");
    let active = profile.join("active");
    let previous = profile.join("previous");
    if !active.exists() && previous.exists() {
        fs::rename(&previous, &active)?
    }
    if stage.exists() {
        fs::remove_dir_all(&stage)?
    }
    fs::create_dir_all(&stage)?;
    if let Some(loader)=custom{custom_loader::apply(loader,&stage)?;}
    for (key, m) in mods.as_object().context("Missing mods")? {
        if m["off"] == true || custom.is_some() && ids.contains(&key.as_str()) {
            continue;
        }
        let full = s(&m["full"]);
        let (a, b, _) = package(full)?;
        ensure!(key == &format!("{a}-{b}"), "Invalid mod name");
        for dep in m["deps"].as_array().context("Missing dependencies")? {
            let (owner, name, _) = package(s(dep))?;
            let requested = format!("{owner}-{name}");
            let key = aliases[&requested].as_str().unwrap_or(&requested);
            if custom.is_some()&&ids.contains(&key){continue;}
            let other = &mods[&requested];
            let replacement = &mods[key];
            ensure!(
                (other.is_object() && other["off"] != true) || (ids.contains(&key) && replacement.is_object() && replacement["off"] != true),
                "Enable or download {owner}-{name} first"
            );
        }
        if m["imported"]==true {
            custom_mods::stage_package(&json!({"loader":"bepinex"}),key,fs::read(cache.join(format!("{full}.zip")))?,&stage)?;
            continue;
        }
        extract(
            fs::read(cache.join(format!("{full}.zip")))
                .context("Missing ZIP. Download the mod again.")?,
            &stage,
            key,
            ids.contains(&key.as_str()),
        )
        .with_context(|| format!("Cannot install {full}"))?;
    }
    if custom.is_some(){custom_loader::info(&stage)?.context("Missing custom loader target")?;}else{
    ensure!(
        (stage.join(MONO).is_file()
            || (stage.join(OLD_IL).is_file()
                && stage.join("mono/MonoBleedingEdge/EmbedRuntime/mono-2.0-sgen.dll").is_file()
                && stage.join("mono/MonoBleedingEdge/etc/mono/config").is_file()
                && stage.join("mono/Managed/mscorlib.dll").is_file())
            || (stage.join(IL).is_file()
                && stage.join("dotnet/coreclr.dll").is_file()
                && stage.join("dotnet/System.Private.CoreLib.dll").is_file()))
            && stage.join("winhttp.dll").is_file(),
        "Install the supported Windows BepInEx pack for this game first"
    );
    }
    merge(
        &active.join("BepInEx/config"),
        &stage.join("BepInEx/config"),
    )?;
    let same_loader=custom_loader::snapshot_id(&active)==custom_loader::snapshot_id(&stage);
    let stage_il=custom_loader::info(&stage)?.map(|m|m["il2cpp"]==true).unwrap_or_else(||stage.join(IL).is_file()||stage.join(OLD_IL).is_file());
    if same_loader&&stage_il {
        for sub in ["BepInEx/unhollowed", "BepInEx/interop", "BepInEx/unity-libs", "BepInEx/cache"] {
            merge(&active.join(sub), &stage.join(sub))?
        }
    }
    logs::archive(profile)?;
    if previous.exists() {
        fs::remove_dir_all(&previous)?
    }
    if active.exists() {
        fs::rename(&active, &previous)?
    }
    fs::rename(stage, &active)?;
    Ok(active)
}
fn steam_folder(g: &V) -> Option<PathBuf> {
    if s(&g["folder"]).is_empty() { return None; }
    let root = steam::root()?;
    let installed = steam::installed_at(&root, &json!([g]));
    steam::libraries(&root)
        .into_iter()
        .map(|r| r.join("steamapps/common").join(s(&g["folder"])))
        .chain(installed[g["id"].to_string()].as_str().map(PathBuf::from))
        .find(|dir| {
            g["exe"].as_array().is_some_and(|names| {
                names.iter().any(|name| {
                    !s(name).eq_ignore_ascii_case("NorthstarLauncher.exe") && dir.join(s(name)).is_file()
                        || g["loader"] == "rivet" && dir.join("Release").join(s(name)).is_file()
                })
            })
        })
}
fn detected_folder(g: &V) -> Option<PathBuf> {steam_folder(g).or_else(||epic::detect(g))}
const OLD_IL: &str = "BepInEx/core/BepInEx.IL2CPP.dll";
const BACKEND: &str = "[UnityDoorstop]\r\nenabled=false\r\n; EmberMods managed\r\n[MonoBackend]\r\nruntimeLib=mono\\MonoBleedingEdge\\EmbedRuntime\\mono-2.0-sgen.dll\r\nconfigDir=mono\\MonoBleedingEdge\\etc\r\ncorlibDir=mono\\Managed\r\n";
fn managed_cfg(active: &Path) -> Result<String> {
    if custom_loader::info(active)?.is_some(){return custom_loader::managed_ini(active)}
    let door = Doorstop::read(active)?;
    Ok(if active.join(OLD_IL).is_file() { BACKEND } else { door.cfg() }.into())
}
const IL: &str = "BepInEx/core/BepInEx.Unity.IL2CPP.dll";
const MONO: &str = "BepInEx/core/BepInEx.Preloader.dll";
#[derive(Clone, Copy, PartialEq, Debug)]
enum Doorstop {
    Legacy,
    Current,
}
impl Doorstop {
    fn read(base: &Path) -> Result<Self> {
        let ini = fs::read_to_string(base.join("doorstop_config.ini"))
            .context("Missing Doorstop configuration in loader pack")?;
        for line in ini.lines() {
            if let Some((key, _)) = line.split_once('=') {
                match key.trim().to_ascii_lowercase().as_str() {
                    "targetassembly" => return Ok(Self::Legacy),
                    "target_assembly" => return Ok(Self::Current),
                    _ => (),
                }
            }
        }
        if ini == MANAGED {
            return Ok(Self::Current);
        }
        if ini == LEGACY || ini == BACKEND {
            return Ok(Self::Legacy);
        }
        bail!("Unrecognized Doorstop configuration. Check your game's BepInEx package.")
    }
    fn cfg(self) -> &'static str {
        match self {
            Self::Current => MANAGED,
            Self::Legacy => LEGACY,
        }
    }
    fn enable(self) -> &'static str {
        match self {
            Self::Current => "--doorstop-enabled",
            Self::Legacy => "--doorstop-enable",
        }
    }
    fn target(self) -> &'static str {
        match self {
            Self::Current => "--doorstop-target-assembly",
            Self::Legacy => "--doorstop-target",
        }
    }
}
const LEGACY: &str = "[UnityDoorstop]\r\nenabled=false\r\n; EmberMods managed\r\n";

fn launch_args(active: &Path, il2cpp: bool, door: Doorstop) -> Vec<std::ffi::OsString> {
    launch_args_target(active,il2cpp,door,None)
}
fn launch_args_target(active:&Path,il2cpp:bool,door:Doorstop,target:Option<&str>)->Vec<std::ffi::OsString>{
    let mut args = vec![
        door.enable().into(),
        "true".into(),
        door.target().into(),
        active
            .join(target.unwrap_or(if !il2cpp { MONO } else if door == Doorstop::Legacy { OLD_IL } else { IL }).replace("/", "\\"))
            .into_os_string(),
    ];
    if il2cpp && door == Doorstop::Current {
        args.extend([
            std::ffi::OsString::from("--doorstop-clr-runtime-coreclr-path"),
            active.join("dotnet").join("coreclr.dll").into_os_string(),
            "--doorstop-clr-corlib-dir".into(),
            active.join("dotnet").into_os_string(),
        ]);
    }
    args
}
const MANAGED: &str = "[General]\r\nenabled=false\r\n; EmberMods managed\r\n";

fn readme(full: &str) -> Result<V> {
    use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd, html};
    let (a, b, v) = package(full)?;
    let response = remote(&format!(
        "https://thunderstore.io/api/experimental/package/{a}/{b}/{v}/readme/"
    ))?;
    let md = response["markdown"]
        .as_str()
        .context("No README for this release")?;
    ensure!(md.len() <= 1024 * 1024, "README too large");
    let events = Parser::new_ext(md, Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH)
        .filter(|e| {
            !matches!(
                e,
                Event::Html(_)
                    | Event::InlineHtml(_)
                    | Event::Start(Tag::Image { .. } | Tag::Link { .. })
                    | Event::End(TagEnd::Image | TagEnd::Link)
            )
        });
    let mut rendered = String::new();
    html::push_html(&mut rendered, events);
    Ok(json!(rendered))
}
fn game_folder(g: &V, folder: &str) -> Result<V> {
    let folder = folder.trim().trim_matches('"').replace('/', "\\");
    if folder.is_empty() {
        return Ok(json!(""));
    }
    let path = Path::new(&folder);
    ensure!(
        folder.get(1..3) == Some(":\\") && path.is_dir(),
        "Choose a local installation folder."
    );
    let mut options = vec![path.to_owned()];
    let suffix = steam::suffix(g);
    if !suffix.as_os_str().is_empty() {
        options.push(path.join(suffix));
    }
    if let Some(sub) = Path::new(s(&g["folder"])).file_name() {
        options.push(path.join(sub))
    }
    if g["loader"] == "rivet"
        && path
            .file_name()
            .is_some_and(|f| f.eq_ignore_ascii_case("Release"))
    {
        options.insert(0, path.parent().unwrap().to_owned())
    }
    for dir in options {
        if epic::executable(g,&dir).is_some(){return Ok(json!(dir));}
        for exe in g["exe"]
            .as_array()
            .unwrap()
            .iter()
            .map(s)
            .filter(|x| x.to_lowercase().ends_with(".exe") && !x.eq_ignore_ascii_case("NorthstarLauncher.exe"))
        {
            if dir.join(exe).is_file()
                || g["loader"] == "rivet" && dir.join("Release").join(exe).is_file()
            {
                return Ok(json!(dir));
            }
        }
    }
    bail!(
        "Could not find the Windows executable for {} in that folder.",
        s(&g["name"])
    )
}

fn api(root: &Path, games: &V, input: V) -> Result<V> {
    let op = s(&input["op"]);
    let id = input["id"].as_u64().unwrap_or(0) as usize;
    let mut game=games[id].clone();
    ensure!(game.is_object(), "Unknown game");
    if op == "gameStatus" {return running::status(root,&game,s(&input["folder"]));}
    if let Some(exe)=epic::executable(&game,Path::new(s(&input["folder"]))) {
        if let Some(name)=exe.file_name().and_then(|n|n.to_str()) {
            let list=game["exe"].as_array_mut().context("Missing executable list")?;
            if !list.iter().any(|e|s(e).eq_ignore_ascii_case(name)){list.push(json!(name));}
        }
    }
    let g=&game;
    if op == "openRequest" { return opening::next(root, games); }
    if op == "installed" {
        let mut installed=steam::installed(games);
        for (key,value) in epic::installed(games).as_object().into_iter().flatten() {installed.as_object_mut().unwrap().entry(key.clone()).or_insert_with(||value.clone());}
        return Ok(installed);
    }
    if op == "launchSettings" {return launch_options::settings(root,id,g,Path::new(s(&input["folder"])));}
    if op == "validateLaunchOptions" {launch_options::split(s(&input["options"]))?;return Ok(json!(true));}
    if op == "activity" {
        return Ok(activity::snapshot());
    }
    if op == "loaders" {
        return Ok(json!(loader_ids()));
    }
    if op == "games" {
        return Ok(games.clone());
    }
    if op == "browseFolder" {
        let mut dialog = rfd::FileDialog::new().set_title("Select the game installation folder");
        let folder = s(&input["folder"]);
        if !folder.is_empty() && Path::new(folder).is_dir() {
            dialog = dialog.set_directory(folder)
        }
        return Ok(json!(dialog.pick_folder()));
    }
    if op == "validateFolder" {
        return game_folder(g, s(&input["folder"]));
    }
    if op == "readme" {
        return readme(s(&input["full"]));
    }
    if op == "previewImport" {
        return profiles::preview(g, input["code"].as_str());
    }
    if op == "detect" {
        return Ok(json!(detected_folder(g)));
    }
    if op == "index" {
        return remote(s(&g["url"]));
    }
    if op == "chunk" || op == "versions" {
        return catalog::query(root, s(&input["url"]), input["key"].as_str());
    }
    if op == "developerMode" { return versions::set_enabled(root, input["enabled"] == true); }
    if matches!(op, "developerVersions" | "switchDeveloperVersion") {
        versions::require_enabled(root)?;
        return if op == "developerVersions" { versions::list(s(&input["token"])) } else {
            ensure!(input["confirmed"] == true, "Confirm installation first");
            versions::install(root, s(&input["tag"]), s(&input["token"]))
        };
    }
    if op == "loaderBackups" {
        let folder=root.join(id.to_string()).join("_bepinex-bootstrap");
        fs::create_dir_all(&folder)?;
        Command::new("explorer.exe").arg(folder).spawn()?;
        return Ok(json!(true));
    }
    if op == "checkUpdate" {
        return update::check();
    }
    if op == "installUpdate" {
        ensure!(input["confirmed"] == true, "Confirm installation first");
        return update::install(root, s(&input["version"]));
    }
    let cache = root.join("Downloads");
    fs::create_dir_all(&cache)?;
    if op == "download" {
        let full = s(&input["full"]);
        let (a, b, c) = package(full)?;
        ensure!(a!="Imported","This local mod is missing. Import its original files again.");
        let path = cache.join(format!("{full}.zip"));
        if !path.exists() {
            let temp = cache.join(format!(
                "{full}-{}.part",
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)?
                    .as_nanos()
            ));
            let result = (|| -> Result<()> {
                let out =
                    Command::new(PathBuf::from(env::var("SystemRoot")?).join("System32/curl.exe"))
                        .creation_flags(0x08000000)
                        .args([
                            "-q",
                            "--proto",
                            "=https",
                            "-fsSL",
                            "--retry",
                            "1",
                            "--max-time",
                            "150",
                            "--max-filesize",
                            "268435456",
                            "-o",
                        ])
                        .arg(&temp)
                        .arg(format!(
                            "https://thunderstore.io/package/download/{a}/{b}/{c}/"
                        ))
                        .output()?;
                ensure!(
                    out.status.success(),
                    "Download failed for {full}. {} Check disk space and Windows Security.",
                    String::from_utf8_lossy(&out.stderr)
                );
                zip::ZipArchive::new(
                    fs::File::open(&temp)
                        .context("Package unavailable. Check Windows Security.")?,
                )?;
                let _guard = LOCK.lock().unwrap();
                if path.exists() {
                    fs::remove_file(&temp)?
                } else {
                    fs::rename(&temp, &path)?
                }
                Ok(())
            })();
            if let Err(e) = result {
                let _ = fs::remove_file(temp);
                return Err(e);
            }
        }
        return Ok(json!(true));
    }
    // Launch preparation holds LOCK. Read only the active profile's logs while it runs.
    if op == "logs" {
        let name = s(&input["profile"]);
        ensure!(
            valid(name) && !name.starts_with('_'),
            "Invalid profile name"
        );
        return logs::read(&root.join(id.to_string()).join(name), &input);
    }
    let _guard = LOCK.lock().unwrap();
    let state = root.join("library.json");
    if op == "load" {
        return if state.exists() {
            Ok(serde_json::from_slice(&fs::read(state)?)?)
        } else {
            Ok(json!({}))
        };
    }
    if op == "save" {
        ensure!(input["state"].is_object());
        save(&state, &serde_json::to_vec_pretty(&input["state"])?)?;
        activity::enabled(input["state"]["preferences"]["tracking"] != "off");
        return Ok(json!(true));
    }
    if op == "matchCustomMod" {return custom_mods::match_thunderstore(root,g,&input);}
    if op == "previewCustomMods" {return custom_mods::preview(root,g,s(&input["source"]));}
    if op == "commitCustomMods" {return custom_mods::commit(root,g,&input);}
    if op == "migrationScan" {return detect::discover(games,input["pick"]==true);}
    if op == "migrationPreview" {return detect::preview(g,&input);}
    if op == "inspectMods" {return detect::inspect(&cache,&input["mods"]);}
    if op == "validateCustomLoader" {return custom_loader::check(root,id);}
    if op == "customLoader" {return custom_loader::manage(root,g,&input);}
    if op == "profileAction" { return profile_actions::manage(root,g,&input); }
    if op == "importPlan" { return profiles::plan(root, g, &input); }
    if op == "commitImport" {
        if input["existing"] == true {
            let state: V = serde_json::from_slice(&fs::read(root.join("library.json"))?)?;
            let folder = s(&state[id.to_string()]["folder"]);
            if !folder.is_empty() { running::guard(g, Path::new(folder), op, &input)?; }
        }
        return profiles::import(root, g, &input);
    }
    let name = s(&input["profile"]);
    ensure!(
        valid(name) && !name.starts_with('_'),
        "Invalid profile name"
    );
    let profile = root.join(id.to_string()).join(name);
    let kind = s(&g["loader"]);
    if matches!(
        op,
        "running" | "closeGame" | "launch" | "plain" | "remove" | "check"
    ) || op == "writeCfg" && !s(&input["folder"]).is_empty()
    {
        let folder = s(&input["folder"]);
        ensure!(
            folder.get(1..3) == Some(":\\") && Path::new(folder).is_dir(),
            "Choose an existing game folder in Settings."
        );
        if let Some(value) = running::guard(g, Path::new(folder), op, &input)? {
            return Ok(value);
        }
    }
    let config = profile.join("active").join(loaders::config(kind));
    fs::create_dir_all(&config)?;
    match op {
        "configs" => return Ok(json!(profiles::list(&config)?)),
        "readCfg" | "writeCfg" => return profiles::edit(&profile, &config, &input),
        "export" => return profiles::export(&config, g, &input),
        "config" | "downloads" => {
            Command::new("explorer.exe")
                .arg(if op == "config" { config } else { cache })
                .spawn()?;
        }
        "steam" => {
            let steam = s(&g["steam"]);
            ensure!(
                !steam.is_empty() && steam.bytes().all(|c| c.is_ascii_digit()),
                "Set your game folder first"
            );
            if let Some(dir)=detected_folder(g) {
                let exe=epic::executable(g,&dir).or_else(||g["exe"].as_array()?.iter().map(s).filter(|n|n.to_ascii_lowercase().ends_with(".exe")).map(|n|dir.join(n)).find(|p|p.is_file())).context("Game executable missing")?;
                let mut cmd=steam::root().and_then(|root|steam::game_command(&root,steam,&dir,steam::suffix(g))).unwrap_or_else(||{let mut cmd=Command::new(exe);cmd.current_dir(&dir);cmd});
                cmd.args(launch_options::arguments(root,id,g,&dir)?);
                if kind=="bepinex" {if let Ok(door)=Doorstop::read(&dir){cmd.args([door.enable(),"false"]);}}
                else {loaders::arguments(kind,&profile.join("active"),&mut cmd,false)?;}
                cmd.spawn()?;return Ok(json!(true));
            }
            ensure!(launch_options::arguments(root,id,g,Path::new(""))?.is_empty(),"Choose an installation folder to use custom launch options");
            Command::new("explorer.exe")
                .arg(format!("steam://rungameid/{steam}"))
                .spawn()?;
        }
        "check" | "launch" | "remove" | "plain" => {
            let folder = s(&input["folder"]);
            ensure!(
                folder.get(1..3) == Some(":\\") && Path::new(folder).is_absolute(),
                "Enter a local game folder like D:\\Games\\Valheim"
            );
            let dir = Path::new(folder);
            let user_options=if matches!(op,"launch"|"plain") {launch_options::arguments(root,id,g,dir)?}else{Vec::new()};
            if kind != "bepinex" && op == "remove" {
                loaders::deploy(g, &profile, dir, None, false)?;
                return Ok(json!(true));
            }
            let exe = epic::executable(g,dir).or_else(||g["exe"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|x| {
                    kind != "northstar" || !s(x).eq_ignore_ascii_case("NorthstarLauncher.exe")
                })
                .map(|x| {
                    if kind == "rivet" && dir.join("Release").join(s(x)).is_file() {
                        dir.join("Release").join(s(x))
                    } else {
                        dir.join(s(x))
                    }
                })
                .find(|x| {
                    x.is_file() && x.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe"))
                }))
                .context("Game executable missing. Check the game folder.")?;
            if kind != "bepinex" {
                let modded = op != "plain";
                let active = if modded {
                    loaders::prepare(g, &profile, &cache, &input["mods"])?
                } else {
                    profile.join("active")
                };
                let program = if kind == "northstar" && modded {
                    dir.join("NorthstarLauncher.exe")
                } else {
                    exe
                };
                let mut cmd = Command::new(&program);
                cmd.current_dir(program.parent().unwrap()).args(&user_options);
                loaders::arguments(kind, &active, &mut cmd, modded)?;
                running::guard(g, dir, op, &input)?;
                loaders::deploy(
                    g,
                    &profile,
                    dir,
                    modded.then_some(active.as_path()),
                    op == "check",
                )?;
                if op == "check" {
                    return Ok(json!(format!("{kind} files verified")));
                }
                if modded {
                    logs::spawn(&profile, &mut cmd)
                } else {
                    cmd.spawn().map(|_| ()).map_err(Into::into)
                }
                .with_context(|| format!("Could not start {}", program.display()))?;
                if modded {
                    activity::launched(id, g, dir);
                }
                return Ok(json!(true));
            }
            let mut cmd = Command::new(exe);
            cmd.current_dir(dir);
            if op == "remove" {
                bootstrap::remove(&profile, &profile.join("active"), dir)?;
                loaders::deploy(g, &profile, dir, None, false)?;
                return Ok(json!(true));
            }

            if op=="plain" {
                if let Some(steam)=steam::root().and_then(|root|steam::game_command(&root,s(&g["steam"]),dir,steam::suffix(g))){cmd=steam;}
                cmd.args(&user_options);
            }
            if g["loader"] == "bepinex"
                && op == "plain"
                && let Ok(door) = Doorstop::read(dir)
            {
                cmd.args([door.enable(), "false"]);
            }
            if op == "plain" {
                cmd.spawn()?;
                return Ok(json!(true));
            }
            let session = if op == "launch" {
                Some(logs::Session::begin(&profile)?)
            } else {
                None
            };
            let result = (|| -> Result<V> {
                ensure!(g["loader"] == "bepinex", "Unsupported loader");
                let selected=custom_loader::selected(root,id)?;
                let active = prepare_game_with_loader(&profile, &cache, &input["mods"], &g["loaderAliases"],selected.as_deref())?;
                if let Some(log) = &session {
                    log.info("Profile prepared. Checking BepInEx and Doorstop.");
                }
                let custom=custom_loader::info(&active)?;
                if let (Some(info),Some(log))=(&custom,&session){log.info(&format!("Using custom BepInEx preloader: {}",s(&info["target"])));}
                let door = Doorstop::read(&active)?;
                let il2cpp = custom.as_ref().map(|m|m["il2cpp"]==true).unwrap_or_else(||active.join(OLD_IL).is_file()||active.join(IL).is_file());
                let legacy_il=custom.as_ref().map(|m|m["il2cpp"]==true&&m["legacy"]==true).unwrap_or_else(||active.join(OLD_IL).is_file());
                ensure!(
                    !il2cpp || (legacy_il == (door == Doorstop::Legacy)),
                    "The IL2CPP pack and Doorstop runtime do not match."
                );
                ensure!(
                    !dir.join("GameAssembly.dll").is_file() || il2cpp,
                    "This game uses IL2CPP. Select its IL2CPP BepInEx pack."
                );
                ensure!(
                    !il2cpp || dir.join("GameAssembly.dll").is_file(),
                    "IL2CPP pack selected but GameAssembly.dll is missing. Check the game folder and loader."
                );
                let status = bootstrap::inspect(&profile, &active, dir)?;
                if let Some(conflict)=status.conflict() {
                    if op=="check" || input["replaceLoaderToken"].as_str()!=conflict["token"].as_str() { return Ok(conflict); }
                }
                if legacy_il {
                    if op != "check" { running::guard(g, dir, op, &input)?; }
                    loaders::deploy(g, &profile, dir, Some(&active), op == "check")?;
                }
                if op == "check" {
                    return Ok(json!(status.message()));
                }
                running::guard(g, dir, op, &input)?;
                let backed_up=bootstrap::install(&profile,&active,dir,input["replaceLoaderToken"].as_str())?;
                if backed_up { if let Some(log)=&session {log.info("Existing loader backed up. Use Remove / restore loader in game Settings to restore it.");} }
                let log = session.as_ref().context("Missing launch session")?;
                if let Some(steam) =
                    steam::root().and_then(|root| steam::game_command(&root, s(&g["steam"]), dir, steam::suffix(g)))
                {
                    cmd = steam;
                    log.info(&format!(
                        "Requesting launch through Steam (App ID {}).",
                        s(&g["steam"])
                    ));
                } else {
                    log.info("No matching Steam installation. Starting the game executable.");
                }
                if epic::for_folder(g,dir).is_some(){log.info("Epic Games installation detected. Applying this game's launch options.");}
                cmd.args(&user_options).args(launch_args_target(&active,il2cpp,door,custom.as_ref().and_then(|m|m["target"].as_str())));
                log.start(&profile, &mut cmd)?;
                activity::launched(id, g, dir);
                Ok(json!({"launched":true,"loaderBackedUp":backed_up}))
            })();
            if let (Some(log), Err(e)) = (&session, &result) {
                log.error(&format!("{e:#}"));
            }
            return result;
        }
        _ => bail!("Unknown command"),
    }
    Ok(json!(true))
}
fn main() {
    if let Err(e) = start() {
        let msg = format!("EmberMods failed to start. {e:#}");
        eprintln!("{msg}");
        if let Ok(local) = env::var("LOCALAPPDATA") {
            let _ = fs::write(PathBuf::from(local).join("EmberMods-startup.log"), &msg);
        }
        if !env::args().any(|a| a.starts_with("--")) {
            #[link(name = "user32")]
            unsafe extern "system" {
                fn MessageBoxW(hwnd: usize, text: *const u16, title: *const u16, flags: u32)
                -> i32;
            }
            let text: Vec<u16> = msg.encode_utf16().chain([0]).collect();
            let title: Vec<u16> = "EmberMods".encode_utf16().chain([0]).collect();
            unsafe {
                MessageBoxW(0, text.as_ptr(), title.as_ptr(), 16);
            }
        }
        std::process::exit(1)
    }
}
fn app_icon() -> Option<tao::window::Icon> {
    use tao::platform::windows::IconExtWindows;
    tao::window::Icon::from_resource(1, None).ok()
}
fn asset(url: &str) -> Option<(&'static str, &'static [u8])> {
    let bytes: &'static [u8] = match url {
        "/detect.svg" => return Some(("image/svg+xml",include_bytes!("assets/ember-detect-logo.svg"))),
        "/detect-mark.svg" => return Some(("image/svg+xml",include_bytes!("assets/ember-detect-mark.svg"))),
        "/logo.svg" => {
            return Some((
                "image/svg+xml",
                include_bytes!("assets/ember-mods-logo.svg"),
            ));
        }
        "/mark.svg" => {
            return Some((
                "image/svg+xml",
                include_bytes!("assets/ember-mods-mark.svg"),
            ));
        }
        "/sound.mp3" => return Some(("audio/mpeg", include_bytes!("assets/secret.mp3"))),
        "/400.woff2" => include_bytes!("assets/poppins-400.woff2"),
        "/500.woff2" => include_bytes!("assets/poppins-500.woff2"),
        "/600.woff2" => include_bytes!("assets/poppins-600.woff2"),
        "/700.woff2" => include_bytes!("assets/poppins-700.woff2"),
        _ => {
            let id = url.strip_prefix("/cover/")?.parse::<usize>().ok()?;
            return Some(("image/webp", COVERS.get(id)?));
        }
    };
    Some(("font/woff2", bytes))
}
fn start() -> Result<()> {
    use tao::{
        dpi::LogicalSize,
        event::{Event, WindowEvent},
        event_loop::{ControlFlow, EventLoopBuilder},
        window::WindowBuilder,
    };
    let root = PathBuf::from(env::var("LOCALAPPDATA")?).join("EmberMods");
    fs::create_dir_all(&root)?;
    let testing = env::args().any(|arg| matches!(arg.as_str(), "--desktop-test" | "--audio-test" | "--effects-test" | "--no-browser"));
    let instance = if testing { None } else {
        opening::enqueue(&root)?;
        match opening::Instance::acquire(&root)? { Some(instance) => Some(instance), None => return Ok(()) }
    };
    activity::start(&root)?;
    logs::cleanup(root.clone());
    let server = tiny_http::Server::http("127.0.0.1:0").map_err(|e| anyhow::anyhow!("{e}"))?;
    let origin = format!("http://{}", server.server_addr());
    if env::args().any(|a| a == "--no-browser") {
        println!("EmberMods 1.2.1 {origin}");
        return serve(server, origin, root);
    }
    let audio_test = env::args().any(|a| a == "--audio-test");
    let effects_test=env::args().any(|a|a=="--effects-test");
    let test = audio_test || effects_test || env::args().any(|a| a == "--desktop-test");
    let webdata = root.join("WebView");
    fs::create_dir_all(&webdata)?;
    let url = format!("{origin}/");
    std::thread::spawn(move || {
        let _ = serve(server, origin, root);
    });
    let events = EventLoopBuilder::<String>::with_user_event().build();
    let proxy = events.create_proxy();
    let window = WindowBuilder::new()
        .with_title("EmberMods")
        .with_decorations(false)
        .with_window_icon(app_icon())
        .with_visible(false)
        .with_inner_size(LogicalSize::new(1220., 800.))
        .with_min_inner_size(LogicalSize::new(780., 560.))
        .build(&events)?;
    let mut context = wry::WebContext::new(Some(webdata));
    let app_proxy=proxy.clone();
    let drop_proxy=proxy.clone();
    let mut builder = wry::WebViewBuilder::new_with_web_context(&mut context)
        .with_drag_drop_handler(move |event| {
            if let wry::DragDropEvent::Drop{paths,..}=event {
                custom_mods::dropped(paths);
                let _=drop_proxy.send_event("custom-drop".into());
            }
            true
        })
        .with_background_color((9, 9, 11, 255))
        .with_url(url.clone())
        .with_ipc_handler(move |message| {
            let _ = app_proxy.send_event(message.body().to_owned());
        })
        .with_navigation_handler(move |link| link == url)
        .with_new_window_req_handler(|link, _| {
            if link.starts_with("https://thunderstore.io/") {
                let _ = Command::new("explorer.exe").arg(link).spawn();
            }
            wry::NewWindowResponse::Deny
        });
    if test {
        let script = if audio_test {
            "addEventListener('DOMContentLoaded',()=>{const a=new Audio('/sound.mp3');a.preload='auto';a.oncanplay=()=>window.ipc.postMessage('ready');a.onerror=()=>window.ipc.postMessage('audio-error');a.load()})"
        } else if effects_test {include_str!("../tests/effects-window.js")} else {
            "setInterval(()=>{if(document.querySelectorAll('.tile').length===234)window.ipc.postMessage('ready')},200)"
        };
        builder=builder.with_initialization_script(script).with_ipc_handler(move |msg| {
            if msg.body()=="ready" { println!("{}", if audio_test { "Bundled soundtrack decoded" } else if effects_test {"Native maximize/restore/minimize effects gating passed"} else { "Desktop library ready" }); std::process::exit(0); }
            if msg.body()=="audio-error" { eprintln!("Bundled soundtrack could not be decoded"); std::process::exit(1); }
            if msg.body().starts_with("effects-error:"){eprintln!("{}",msg.body());std::process::exit(1);}
            let _=proxy.send_event(msg.body().to_owned());
        });
        std::thread::spawn(|| {
            std::thread::sleep(std::time::Duration::from_secs(30));
            std::process::exit(2)
        });
    }
    let view = builder.build(&window)?;
    if !test || effects_test {window.set_visible(true);}
    if effects_test {window.set_focus();}
    let mut last_effects=None;
    let mut next_effects=std::time::Instant::now();
    let mut effects_other:Option<tao::window::Window>=None;
    events.run(move |event, target, flow| {
        let _keep_alive = (&view, &window, &context, &instance);
        // Child HWND focus changes can suppress Tao focus events. Reconcile at
        // low frequency; unchanged state never triggers a WebView update.
        let effects_tick=std::time::Instant::now()>=next_effects;
        if effects_tick {next_effects=std::time::Instant::now()+std::time::Duration::from_millis(750);}
        *flow = ControlFlow::WaitUntil(next_effects);
        let effects_requested=matches!(&event,Event::UserEvent(action) if action=="effects-state");
        let effects_changed=matches!(&event,Event::WindowEvent{event:WindowEvent::Focused(_)|WindowEvent::Resized(_)|WindowEvent::Moved(_),..});
        if let Event::UserEvent(ref action) = event {
            use tao::window::ResizeDirection::*;
            match action.as_str() {
                "custom-drop" => {let _=view.evaluate_script("window.dispatchEvent(new CustomEvent('ember-mod-drop'))");},
                "effects-webview-focus" if effects_test => {
                    if let Some(other)=&effects_other {other.set_visible(false);}
                    window.set_focus();let _=view.focus();
                },
                "effects-other-window" if effects_test => {
                    if let Ok(other)=WindowBuilder::new().with_title("Effects inactivity test").with_inner_size(LogicalSize::new(240.0,160.0)).build(target) {
                        other.set_focus();effects_other=Some(other);
                    }
                },
                "effects-state" => (),
                "show" => { window.set_visible(true); window.set_minimized(false); },
                "min" => window.set_minimized(true),
                "max" => window.set_maximized(!window.is_maximized()),
                "close" => *flow = ControlFlow::Exit,
                "drag" => {
                    let _ = window.drag_window();
                }
                edge if !window.is_maximized() => {
                    let dir = match edge {
                        "n" => North,
                        "s" => South,
                        "e" => East,
                        "w" => West,
                        "ne" => NorthEast,
                        "nw" => NorthWest,
                        "se" => SouthEast,
                        "sw" => SouthWest,
                        _ => return,
                    };
                    let _ = window.drag_resize_window(dir);
                }
                _ => (),
            }
        }
        if effects_tick || effects_requested || effects_changed || matches!(&event,Event::UserEvent(a) if matches!(a.as_str(),"max"|"min"|"show")) {
            let state=window_effects::state(&window);
            if effects_requested || last_effects!=Some(state) {
                last_effects=Some(state);
                let payload=json!({"maximized":state.0,"focused":state.1,"minimized":state.2});
                let _=view.evaluate_script(&format!("window.dispatchEvent(new CustomEvent('ember-window-state',{{detail:{payload}}}))"));
            }
        }
        if let Event::WindowEvent {
            event: WindowEvent::CloseRequested,
            ..
        } = event
        {
            *flow = ControlFlow::Exit;
        }
    })
}
fn serve(server: tiny_http::Server, origin: String, root: PathBuf) -> Result<()> {
    catalog::trim(&root);
    let games = std::sync::Arc::new(serde_json::from_str::<V>(GAMES)?);
    for mut req in server.incoming_requests() {
        let host = origin.clone();
        let root = root.clone();
        let games = games.clone();
        std::thread::spawn(move || {
            let header = |key: &'static str| {
                req.headers()
                    .iter()
                    .find(|h| h.field.equiv(key))
                    .map(|h| h.value.as_str())
                    .unwrap_or("")
            };
            if header("Host") == &host[7..]
                && req.method() == &tiny_http::Method::Get
                && let Some((mime, bytes)) = asset(req.url())
            {
                let range = if mime == "audio/mpeg" && !bytes.is_empty() {
                    header("Range")
                        .strip_prefix("bytes=")
                        .and_then(|r| r.split_once('-'))
                        .and_then(|(lo, hi)| {
                            let start = lo.parse::<usize>().ok()?;
                            let end = hi
                                .parse::<usize>()
                                .unwrap_or(bytes.len() - 1)
                                .min(bytes.len() - 1);
                            (start <= end).then_some((start, end))
                        })
                } else {
                    None
                };
                let mut headers = vec![
                    tiny_http::Header::from_bytes("Content-Type", mime).unwrap(),
                    tiny_http::Header::from_bytes("Cache-Control", "private, max-age=86400")
                        .unwrap(),
                ];
                if mime == "audio/mpeg" {
                    headers.push(tiny_http::Header::from_bytes("Accept-Ranges", "bytes").unwrap());
                }
                let (status, body) = if let Some((lo, hi)) = range {
                    headers.push(
                        tiny_http::Header::from_bytes(
                            "Content-Range",
                            format!("bytes {lo}-{hi}/{}", bytes.len()),
                        )
                        .unwrap(),
                    );
                    (206, &bytes[lo..=hi])
                } else {
                    (200, bytes)
                };
                let _ = req.respond(tiny_http::Response::new(
                    tiny_http::StatusCode(status),
                    headers,
                    Cursor::new(body),
                    Some(body.len()),
                    None,
                ));
                return;
            }
            let (body, mime, status) = if header("Host") != &host[7..] {
                ("Forbidden".into(), "text/plain", 403)
            } else if req.url() == "/" && req.method() == &tiny_http::Method::Get {
                (
                    include_str!("index.html")
                        .replace("/* feature-script */", include_str!("features.js"))
                        .replace("/* feature-styles */", include_str!("features.css")),
                    "text/html; charset=utf-8",
                    200,
                )
            } else if req.url() == "/api"
                && req.method() == &tiny_http::Method::Post
                && header("Origin") == host
                && header("Content-Type") == "application/json"
            {
                let result = (|| -> Result<V> {
                    let mut buf = vec![];
                    req.as_reader().take(32 << 20).read_to_end(&mut buf)?;
                    api(&root, &games, serde_json::from_slice(&buf)?)
                })();
                match result {
                    Ok(v) => (v.to_string(), "application/json", 200),
                    Err(e) => (json!(format!("{e:#}")).to_string(), "application/json", 400),
                }
            } else {
                ("Forbidden".into(), "text/plain", 403)
            };
            let _=req.respond(tiny_http::Response::from_string(body).with_status_code(status).with_header(tiny_http::Header::from_bytes("Content-Type",mime).unwrap()).with_header(tiny_http::Header::from_bytes("Content-Security-Policy","default-src 'self'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; img-src 'self' https:; frame-ancestors 'none'; base-uri 'none'").unwrap()));
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    pub(super) fn scratch() -> PathBuf {
        let dir = env::temp_dir().join(format!(
            "ember-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&dir).unwrap();
        dir
    }
    #[test]
    fn catalog() {
        let games: V = serde_json::from_str(GAMES).unwrap();
        for (i, g) in games.as_array().unwrap().iter().enumerate() {
            assert_eq!(g["id"], i);
            assert!(s(&g["url"]).starts_with("https://thunderstore.io/"));
            assert!(g["exe"].is_array())
        }
    }
    fn fixture(name: &str) -> Vec<u8> {
        let mut w = zip::ZipWriter::new(Cursor::new(vec![]));
        w.start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        w.write_all(b"example").unwrap();
        w.finish().unwrap().into_inner()
    }
    #[test]
    fn reject_paths() {
        let dir = scratch();
        for path in [
            "../bad.dll",
            "C:/bad.dll",
            "plugins/../../bad.dll",
            "NUL.dll",
            "foo:bar",
            "/bad.dll",
        ] {
            assert!(extract(fixture(path), &dir, "test", false).is_err())
        }
        assert!(package("../test-X-1").is_err());
        fs::remove_dir_all(dir).unwrap()
    }
    #[test]
    fn silksong_pack_is_a_loader_and_prepares_multiplayer_plugins() -> Result<()> {
        let root = scratch();
        let profile = root.join("profile");
        let key = "silksong_modding-BepInExPack_Silksong";
        let pack = format!("{key}-1.0.0"); // Synthetic package fixture, not a published version.
        assert!(loader_ids().contains(&key));
        assert!(loader_ids().contains(&"BepInEx-BepInExPack_Silksong"));
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for path in ["BepInExPack_Silksong/winhttp.dll", "BepInExPack_Silksong/doorstop_config.ini", "BepInExPack_Silksong/BepInEx/core/BepInEx.Preloader.dll"] {
            zip.start_file(path, zip::write::SimpleFileOptions::default())?;
            zip.write_all(b"synthetic fixture")?;
        }
        fs::write(root.join(format!("{pack}.zip")), zip.finish()?.into_inner())?;
        fs::write(root.join("Example-SilksongMultiplayer-1.0.0.zip"),fixture("BepInEx/plugins/multiplayer.dll"))?;
        let mut mods=json!({key:{"full":pack,"deps":[]},"Example-SilksongMultiplayer":{"full":"Example-SilksongMultiplayer-1.0.0","deps":[pack]}});
        let active=prepare(&profile,&root,&mods)?;
        assert!(active.join(MONO).is_file());
        assert!(active.join("winhttp.dll").is_file());
        assert!(active.join("BepInEx/plugins/Example-SilksongMultiplayer/multiplayer.dll").is_file());
        mods[key]["off"]=json!(true);
        assert!(prepare(&profile,&root,&mods).unwrap_err().to_string().contains("No enabled BepInEx pack"));
        fs::remove_dir_all(root)?;
        Ok(())
    }
    #[test]
    #[ignore = "uses downloaded BepInExPack 5.4.2305 fixture"]
    fn profile() -> Result<()> {
        let root = scratch();
        let profile = root.join("profile");
        let game = root.join("game");
        fs::create_dir(&game)?;
        let pack = "BepInEx-BepInExPack-5.4.2305";
        fs::copy(".dependencies/pack.zip", root.join(format!("{pack}.zip")))?;
        fs::write(
            root.join("Example-Mod-1.1.0.zip"),
            fixture("BepInEx/plugins/example.dll"),
        )?;
        let mut mods = json!({"BepInEx-BepInExPack":{"full":pack,"deps":[]},"Example-Mod":{"full":"Example-Mod-1.1.0","deps":[pack]}});
        let a = prepare(&profile, &root, &mods)?;
        let plugin = a.join("BepInEx/plugins/Example-Mod/example.dll");
        assert!(plugin.is_file());
        let cfg = a.join("BepInEx/config/BepInEx.cfg");
        fs::write(&cfg, "edited")?;
        bootstrap::install(&profile, &a, &game, None)?;
        bootstrap::remove(&profile, &a, &game)?;
        let dll = game.join("winhttp.dll");
        assert!(!dll.exists());
        fs::write(&dll, "existing")?;
        assert!(bootstrap::install(&profile, &a, &game, None).is_err());
        assert_eq!(fs::read_to_string(dll)?, "existing");
        mods["Example-Mod"]["off"] = json!(true);
        prepare(&profile, &root, &mods)?;
        assert!(!plugin.exists());
        assert_eq!(fs::read_to_string(cfg)?, "edited");
        fs::remove_dir_all(root)?;
        Ok(())
    }
}
