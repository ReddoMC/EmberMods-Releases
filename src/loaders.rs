use super::*;
use std::collections::BTreeMap;

pub fn config(loader: &str) -> &'static str {
    match loader {
        "melonloader" | "recursive-melonloader" => "UserData",
        "lovely" => "mods/lovely",
        "gdweave" => "GDWeave/config",
        "northstar" => "R2Northstar/save_data",
        "godotml" => "configs",
        "shimloader" => "shimloader/cfg",
        "umm" => "UMM/Config",
        "rivet" => "Rivet/Config",
        "return-of-modding" => "ReturnOfModding/config",
        "none" => "config",
        _ => "BepInEx/config",
    }
}
fn library(g: &V, key: &str) -> bool {
    g["packs"]
        .as_array()
        .is_some_and(|packs| packs.iter().any(|v| s(v).eq_ignore_ascii_case(key)))
}
fn strip<'a>(path: &'a str, folder: &str) -> Option<&'a str> {
    let (first, rest) = path.split_once('/')?;
    first.eq_ignore_ascii_case(folder).then_some(rest)
}
fn runtime(kind: &str, path: &str) -> Option<String> {
    let low = path.to_ascii_lowercase();
    let first = low.split('/').next()?;
    let flat = |names: &[&str]| names.contains(&first).then(|| path.to_string());
    match kind {
        "melonloader" | "recursive-melonloader" => flat(&[
            "melonloader",
            "version.dll",
            "dobby.dll",
            "winhttp.dll",
            "plugins",
            "userlibs",
            "userdata",
            "mods",
        ]),
        "lovely" => {
            if first == "lovely" {
                Some(format!("mods/{path}"))
            } else {
                flat(&["version.dll", "winmm.dll"])
            }
        }
        "godotml" => flat(&["addons"]),
        "gdweave" => flat(&["winmm.dll", "gdweave"]),
        "return-of-modding" => strip(path, "ReturnOfModdingPack")
            .map(str::to_string)
            .or_else(|| flat(&["version.dll", "d3d12.dll"])),
        "northstar" => Some(strip(path, "Northstar").unwrap_or(path).to_owned()),
        "shimloader" => match low.as_str() {
            "ue4ss/ue4ss.dll" | "ue4ss/ue4ss-settings.ini" => Some(path.split('/').nth(1)?.into()),
            _ if low.starts_with("ue4ss/mods/") => Some(format!("shimloader/mod/{}", &path[11..])),
            _ => flat(&["dwmapi.dll", "dxgi.dll"]),
        },
        "umm" => flat(&["umm", "doorstop_config.ini", "winhttp.dll"]),
        "bepisloader" => strip(path, "BepInExPack").map(str::to_string),
        "rivet" => Some(strip(path, "RivetPack").unwrap_or(path).to_owned()),
        _ => None,
    }
}
fn plugin(g: &V, key: &str, path: &str) -> String {
    let kind = s(&g["loader"]);
    let low = path.to_ascii_lowercase();
    match kind {
        "none" | "lovely" => format!("mods/{key}/{path}"),
        "gdweave" => format!("GDWeave/mods/{key}/{path}"),
        "recursive-melonloader" => {
            if strip(path, "Plugins").is_some() || strip(path, "UserLibs").is_some() {
                path.to_string()
            } else if let Some(rest) = strip(path, "UserData") {
                format!("UserData/{key}/{rest}")
            } else {
                format!("Mods/{key}/{}", strip(path, "Mods").unwrap_or(path))
            }
        }
        "rivet" => format!("Rivet/Mods/{key}/{}", strip(path, "Mods").unwrap_or(path)),
        "shimloader"
            if low.ends_with(".pak") || low.ends_with(".ucas") || low.ends_with(".utoc") =>
        {
            let p = strip(path, "shimloader").unwrap_or(path);
            format!("shimloader/pak/{key}/{}", strip(p, "pak").unwrap_or(p))
        }
        "return-of-modding" => {
            let p = strip(path, "ReturnOfModding").unwrap_or(path);
            for d in ["plugins", "plugins_data", "config"] {
                if let Some(rest) = strip(p, d) {
                    return format!("ReturnOfModding/{d}/{key}/{rest}");
                }
            }
            format!("ReturnOfModding/plugins/{key}/{p}")
        }
        "northstar" => {
            let p = strip(path, "R2Northstar").unwrap_or(path);
            if strip(p, "mods").is_some() || strip(p, "packages").is_some() {
                format!("R2Northstar/{p}")
            } else if p.contains('/') {
                format!("R2Northstar/mods/{p}")
            } else {
                format!("R2Northstar/mods/{key}/{p}")
            }
        }
        _ => {
            let rules = g["routes"].as_array().unwrap();
            let mut best = None;
            let mut score = 0;
            for rule in rules {
                let route = s(&rule["route"]);
                let r = route.to_lowercase();
                let leaf = r.rsplit('/').next().unwrap();
                let (weight, rest) = if low.starts_with(&(r.clone() + "/")) {
                    (1000 + r.len(), &path[route.len() + 1..])
                } else if let Some(p) = strip(path, leaf) {
                    (500, p)
                } else if let Some(ext) = rule["defaultFileExtensions"].as_array().and_then(|a| {
                    a.iter()
                        .map(s)
                        .filter(|x| low.ends_with(x))
                        .max_by_key(|x| x.len())
                }) {
                    (10 + ext.len(), path)
                } else if rule["isDefaultLocation"] == true {
                    (1, path)
                } else {
                    continue;
                };
                if weight > score {
                    score = weight;
                    let sub = s(&rule["trackingMethod"]).starts_with("subdir");
                    best = Some(if sub {
                        format!("{route}/{key}/{rest}")
                    } else {
                        format!("{route}/{rest}")
                    })
                }
            }
            best.unwrap_or_else(|| format!("Mods/{key}/{path}"))
        }
    }
}
// Keep local game-ready layouts while routing loose files through the catalog rules.
fn imported_plugin(g: &V,key: &str,path: &str) -> String {
    let kind=s(&g["loader"]);
    if kind=="northstar" {
        let p=strip(path,"R2Northstar").unwrap_or(path);
        if strip(p,"mods").is_some() || strip(p,"packages").is_some(){return format!("R2Northstar/{p}")}
        return format!("R2Northstar/mods/{key}/{p}");
    }
    if kind=="shimloader" {
        let p=strip(path,"UE4SS").or_else(||strip(path,"shimloader")).unwrap_or(path);
        if let Some(p)=strip(p,"Mods").or_else(||strip(p,"mod")){return format!("shimloader/mod/{p}")}
        if let Some(p)=strip(p,"pak"){return format!("shimloader/pak/{p}")}
    }
    if matches!(kind,"lovely"|"none") {
        if let Some(p)=strip(path,"mods"){return format!("mods/{p}")}
    }
    if kind=="gdweave" {
        let p=strip(path,"GDWeave").unwrap_or(path);
        if let Some(p)=strip(p,"mods"){return format!("GDWeave/mods/{p}")}
    }
    if kind=="rivet" {
        if let Some(p)=strip(path,"Rivet"){return format!("Rivet/{p}")}
    }
    plugin(g,key,path)
}
fn unpack(g: &V, key: &str, data: Vec<u8>, stage: &Path) -> Result<()> {
    unpack_mode(g,key,data,stage,false)
}
pub fn unpack_imported(g: &V, key: &str, data: Vec<u8>, stage: &Path) -> Result<()> {
    unpack_mode(g,key,data,stage,true)
}
fn unpack_mode(g: &V, key: &str, data: Vec<u8>, stage: &Path, imported: bool) -> Result<()> {
    let loader = library(g, key);
    let kind = s(&g["loader"]);
    if !loader && kind == "godotml" {
        fs::create_dir_all(stage.join("mods"))?;
        fs::File::create_new(stage.join(format!("mods/{key}.ts.zip")))?.write_all(&data)?;
        return Ok(());
    }
    let mut zip = zip::ZipArchive::new(Cursor::new(data))?;
    let prefix = if !loader && kind == "gdweave" {
        zip.file_names()
            .map(|n| n.replace('\\', "/"))
            .filter(|n| n.to_lowercase().ends_with("/manifest.json"))
            .min_by_key(|s| s.len())
            .map(|n| n[..n.len() - 13].to_owned())
    } else {
        None
    };
    let mut total = 0;
    for i in 0..zip.len() {
        let f = zip.by_index(i)?;
        if f.is_dir() {
            continue;
        }
        let raw = f.name().replace('\\', "/");
        let mut p = raw.trim_start_matches("./");
        if !(imported && kind == "gdweave" && p.to_ascii_lowercase().ends_with("manifest.json")) && matches!(
            p.to_ascii_lowercase().as_str(),
            "manifest.json"
                | "readme.md"
                | "icon.png"
                | "changelog.md"
                | "license"
                | "license.txt"
                | ".doorstop_version"
        ) {
            continue;
        }
        if let Some(prefix) = &prefix {
            let Some(rest) = p.strip_prefix(prefix) else {
                continue;
            };
            p = rest
        }
        let dest = if loader {
            let Some(d) = runtime(kind, p) else { continue };
            d
        } else if imported {
            imported_plugin(g,key,p)
        } else {
            plugin(g, key, p)
        };
        ensure!(
            p.split('/').chain(dest.split('/')).all(|p|if imported {custom_mods::valid_component(p)} else {valid(p)}),
            "Unsupported path {p}"
        );
        let out = stage.join(dest);
        ensure!(
            f.size() <= (1 << 30) - total,
            "Package unpacks to more than 1 GiB"
        );
        total += f.size();
        fs::create_dir_all(out.parent().unwrap())?;
        let mut writer = fs::File::create_new(&out)
            .with_context(|| format!("File conflict at {}", out.display()))?;
        let size = f.size();
        ensure!(
            std::io::copy(&mut f.take(size + 1), &mut writer)? == size,
            "Invalid ZIP entry"
        );
    }
    Ok(())
}

pub fn prepare(g: &V, profile: &Path, cache: &Path, mods: &V) -> Result<PathBuf> {
    let kind = s(&g["loader"]);
    let stage = profile.join("staging");
    let active = profile.join("active");
    let old = profile.join("previous");
    let list = mods.as_object().context("Missing mods")?;
    let enabled = || list.iter().filter(|(_, m)| m["off"] != true);
    let count = enabled().filter(|(k, _)| library(g, k)).count();
    ensure!(
        kind == "none" || count == 1 || kind == "bepisloader" && count == 2,
        "Enable the matching {kind} pack for this game in My mods."
    );
    if stage.exists() {
        fs::remove_dir_all(&stage)?
    }
    fs::create_dir_all(&stage)?;
    for (key, m) in enabled() {
        let full = s(&m["full"]);
        let (a, b, _) = package(full)?;
        ensure!(key == &format!("{a}-{b}"), "Mismatched package key");
        for dep in m["deps"]
            .as_array()
            .context("Missing dependency metadata")?
        {
            let (owner, name, _) = package(s(dep))?;
            let other = &mods[format!("{owner}-{name}")];
            ensure!(
                other.is_object() && other["off"] != true,
                "Enable or download {owner}-{name} first."
            )
        }
        let data = fs::read(cache.join(format!("{full}.zip"))).with_context(|| {
            format!("Cannot read {full}. Check the download and Windows Security.")
        })?;
        if m["imported"]==true {
            custom_mods::stage_package(g,key,data,&stage)?;
        } else {
            unpack(g, key, data, &stage).with_context(|| format!("Cannot prepare {full}"))?;
        }
    }
    let required: &[&str] = match kind {
        "melonloader" | "recursive-melonloader" => &["MelonLoader"],
        "lovely" => &["mods"],
        "godotml" => &["addons/mod_loader/mod_loader_setup.gd"],
        "gdweave" => &["GDWeave/core", "winmm.dll"],
        "northstar" => &["NorthstarLauncher.exe", "R2Northstar"],
        "umm" => &[
            "UMM/Core/UnityModManager.dll",
            "winhttp.dll",
            "doorstop_config.ini",
        ],
        "shimloader" => &["ue4ss.dll", "UE4SS-settings.ini"],
        "rivet" => &["Rivet/Loader.dll", "version.dll"],
        "bepisloader" => &["BepisLoader.dll", "hostfxr.dll"],
        _ => &[],
    };
    for file in required {
        ensure!(
            stage.join(file).exists(),
            "Missing {file} in {kind} loader pack"
        )
    }
    let alternatives: &[&str] = match kind {
        "melonloader" | "recursive-melonloader" => &["version.dll", "winhttp.dll"],
        "lovely" => &["version.dll", "winmm.dll"],
        "return-of-modding" => &["d3d12.dll", "version.dll"],
        "shimloader" => &["dwmapi.dll", "dxgi.dll"],
        _ => &[],
    };
    ensure!(
        alternatives.is_empty() || alternatives.iter().any(|p| stage.join(p).is_file()),
        "Missing bootstrap DLL for {kind}"
    );
    for sub in match kind {
        "shimloader" => vec!["shimloader/mod", "shimloader/pak"],
        "gdweave" => vec!["GDWeave/mods"],
        "umm" => vec!["UMM/Mods"],
        "rivet" => vec!["Rivet/Mods"],
        "return-of-modding" => vec!["ReturnOfModding/plugins"],
        "northstar" => vec!["R2Northstar/mods"],
        _ => vec!["mods"],
    } {
        fs::create_dir_all(stage.join(sub))?
    }
    let cfg = config(kind);
    fs::create_dir_all(stage.join(cfg))?;
    merge(&active.join(cfg), &stage.join(cfg))?;
    let persistent: &[&str] = match kind {
        "return-of-modding" => &["ReturnOfModding/plugins_data"],
        "melonloader" | "recursive-melonloader" => &[
            "MelonLoader/Il2CppAssemblies",
            "MelonLoader/Managed/Metadata",
        ],
        "gdweave" => &["GDWeave/cache"],
        _ => &[],
    };
    for sub in persistent {
        merge(&active.join(sub), &stage.join(sub))?
    }
    if old.exists() {
        fs::remove_dir_all(&old)?
    }
    if active.exists() {
        fs::rename(&active, &old)?
    }
    if let Err(e) = fs::rename(&stage, &active) {
        let _ = fs::rename(&old, &active);
        return Err(e.into());
    }
    Ok(active)
}

pub fn arguments(kind: &str, active: &Path, cmd: &mut Command, modded: bool) -> Result<()> {
    if !modded {
        match kind {
            "melonloader" | "recursive-melonloader" => {
                cmd.arg("--no-mods");
            }
            "gdweave" => {
                cmd.arg("--gdweave-disable");
            }
            "return-of-modding" => {
                cmd.args(["--rom_enabled", "false"]);
            }
            "lovely" => {
                cmd.arg("--vanilla");
            }
            "rivet" => {
                cmd.args(["-rivetEnable", "false"]);
            }
            "bepisloader" => {
                cmd.args(["--hookfxr-disable", "--doorstop-enabled", "false"]);
            }
            _ => (),
        }
        return Ok(());
    }
    let path = |p: &str| active.join(p.replace('/', "\\"));
    match kind {
        "melonloader" | "recursive-melonloader" => {
            cmd.arg("--melonloader.basedir").arg(active);
        }
        "lovely" => {
            cmd.arg("--mod-dir").arg(path("mods"));
        }
        "none" => {
            cmd.arg("--mods-path").arg(path("mods"));
        }
        "godotml" => {
            cmd.args([
                "--script",
                "res://addons/mod_loader/mod_loader_setup.gd",
                "--enable-mods",
                "--mods-path",
            ])
            .arg(path("mods"));
        }
        "return-of-modding" => {
            cmd.arg("--rom_modding_root_folder").arg(active);
        }
        "gdweave" => {
            cmd.arg(format!(
                "--gdweave-folder-override={}",
                path("GDWeave").display()
            ));
        }
        "northstar" => {
            cmd.arg("-northstar")
                .arg(format!("-profile={}", path("R2Northstar").display()));
        }
        "shimloader" => {
            cmd.arg("--mod-dir")
                .arg(path("shimloader/mod"))
                .arg("--pak-dir")
                .arg(path("shimloader/pak"))
                .arg("--cfg-dir")
                .arg(path("shimloader/cfg"));
        }
        "rivet" => {
            cmd.args(["-rivetEnable", "true", "-rivetTarget"])
                .arg(path("Rivet/Loader.dll"))
                .arg("-rivetDirectory")
                .arg(path("Rivet/Mods"));
        }
        "umm" => {
            let d = Doorstop::read(active)?;
            cmd.args([d.enable(), "true", d.target()])
                .arg(path("UMM/Core/UnityModManager.dll"));
        }
        "bepisloader" => {
            cmd.args(["--hookfxr-enable", "--bepinex-target"])
                .arg(path("BepInEx"));
            let pre = path("Renderer/BepInEx/core/BepInEx.Preloader.dll");
            if pre.exists() {
                cmd.args(["--doorstop-enabled", "true", "--doorstop-target-assembly"])
                    .arg(pre);
            }
        }
        _ => bail!("Unknown loader {kind}"),
    }
    Ok(())
}

// Mirror only files created by EmberMods. A changed or pre-existing file is never removed.
type Files = BTreeMap<PathBuf, PathBuf>;
fn walk(base: &Path, rel: &Path, out: &mut Files) -> Result<()> {
    for e in fs::read_dir(base.join(rel))? {
        let entry = e?;
        let file = rel.join(entry.file_name());
        let ty = entry.file_type()?;
        ensure!(!ty.is_symlink(), "Unexpected link in loader files");
        if ty.is_dir() {
            walk(base, &file, out)?
        } else if ty.is_file() {
            out.insert(file, entry.path());
        }
    }
    Ok(())
}
fn runtime_files(g: &V, active: &Path) -> Result<Files> {
    let kind = s(&g["loader"]);
    let mut result = Files::new();
    if kind == "bepinex" {
        walk(active, Path::new("mono"), &mut result)?;
        return Ok(result);
    }
    for entry in fs::read_dir(active)? {
        let e = entry?;
        let name = e.file_name();
        let lower = name.to_string_lossy().to_lowercase();
        if e.file_type()?.is_dir() {
            if (kind == "godotml" && lower == "addons")
                || (kind == "northstar" && !matches!(lower.as_str(), "r2northstar" | "mods"))
            {
                walk(active, Path::new(&name), &mut result)?
            }
            continue;
        }
        if !e.file_type()?.is_file() {
            continue;
        }
        let rel = match kind {
            "shimloader" => PathBuf::from(s(&g["data"]))
                .join("Binaries/Win64")
                .join(name),
            "rivet" if lower == "version.dll" => PathBuf::from("Release").join(name),
            "rivet" => continue,
            "northstar" => name.into(),
            _ if lower.ends_with(".dll") || lower.ends_with(".ini") || lower.ends_with(".json") => {
                name.into()
            }
            _ => continue,
        };
        result.insert(rel, e.path());
    }
    Ok(result)
}
fn same(a: &Path, b: &Path) -> Result<bool> {
    Ok(fs::metadata(a)?.len() == fs::metadata(b)?.len() && fs::read(a)? == fs::read(b)?)
}
fn copy_new(src: &Path, dst: &Path) -> Result<()> {
    fs::create_dir_all(dst.parent().unwrap())?;
    let mut source = fs::File::open(src)?;
    let mut dest = fs::File::create_new(dst)?;
    if let Err(e) = std::io::copy(&mut source, &mut dest) {
        drop(dest);
        let _ = fs::remove_file(dst);
        return Err(e.into());
    }
    Ok(())
}
pub fn deploy(g: &V, profile: &Path, dir: &Path, active: Option<&Path>, check: bool) -> Result<()> {
    let state = profile.parent().unwrap().join("_managed-runtime");
    if active.is_none() && !state.exists() {
        return Ok(());
    }
    let mirror = state.join("originals");
    let location = state.join("location.txt");
    let root = dir.canonicalize()?;
    let mut old = Files::new();
    if mirror.exists() {
        ensure!(
            fs::read_to_string(&location)? == root.to_string_lossy(),
            "Remove managed files from the previous game folder first."
        );
        walk(&mirror, Path::new(""), &mut old)?;
    }
    let new = if let Some(base) = active {
        runtime_files(g, base)?
    } else {
        Files::new()
    };
    for path in old.keys().chain(new.keys()) {
        let target = dir.join(path);
        let mut parent = target.parent();
        while let Some(p) = parent {
            if p.exists() {
                ensure!(
                    p.canonicalize()?.starts_with(&root),
                    "Game path leads outside the selected folder"
                );
                break;
            }
            parent = p.parent();
        }
        if target.exists() {
            ensure!(
                fs::symlink_metadata(&target)?.is_file(),
                "Unexpected target {}",
                target.display()
            );
            let reference = old.get(path).or_else(|| new.get(path)).unwrap();
            ensure!(
                same(&target, reference)?,
                "Existing or modified file left untouched: {}",
                target.display()
            );
        }
    }
    if check {
        return Ok(());
    }
    let mut removed = vec![];
    let mut created = vec![];
    let pending = state.join("pending");
    if pending.exists() {
        fs::remove_dir_all(&pending)?
    }
    fs::create_dir_all(&pending)?;
    if !mirror.exists() {
        save(&location, root.to_string_lossy().as_bytes())?
    }
    let work = (|| -> Result<()> {
        for (rel, copy) in &old {
            let target = dir.join(rel);
            if target.is_file()
                && new
                    .get(rel)
                    .is_none_or(|src| !same(src, copy).unwrap_or(false))
            {
                ensure!(same(&target, copy)?, "Loader file changed during update");
                fs::remove_file(&target)?;
                removed.push((target, copy));
            }
        }
        for (rel, src) in &new {
            let target = dir.join(rel);
            if !target.exists() {
                copy_new(src, &target)?;
                created.push((target, src));
            } else {
                ensure!(same(&target, src)?, "Loader changed during installation");
                if !old.contains_key(rel) {
                    continue;
                }
            }
            copy_new(src, &pending.join(rel))?;
        }
        let last = state.join("last");
        if last.exists() {
            fs::remove_dir_all(&last)?
        }
        if mirror.exists() {
            fs::rename(&mirror, &last)?
        }
        if let Err(e) = fs::rename(&pending, &mirror) {
            let _ = fs::rename(&last, &mirror);
            return Err(e.into());
        }
        Ok(())
    })();
    if let Err(e) = work {
        for (target, src) in created {
            if same(&target, src).unwrap_or(false) {
                let _ = fs::remove_file(target);
            }
        }
        for (target, copy) in removed {
            let _ = copy_new(copy, &target);
        }
        return Err(e);
    }
    if fs::read_dir(&mirror)?.next().is_none() {
        fs::remove_dir(&mirror)?
    }
    Ok(())
}
