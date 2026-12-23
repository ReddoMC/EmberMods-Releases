//! Installed-game metadata only. Never read Epic web caches or account tokens.
use super::*;
#[derive(Clone, Debug)]
pub struct Install {
    root: PathBuf,
    executable: Option<PathBuf>,
    display: String,
    pub launch_command: String,
}
fn normalized(value: &str) -> String {
    value
        .chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}
fn json_file(path: &Path) -> Option<V> {
    if fs::metadata(path).ok()?.len() > 8 << 20 {
        return None;
    }
    serde_json::from_slice(&fs::read(path).ok()?).ok()
}
fn entry(value: &V) -> Option<Install> {
    if value["bIsIncompleteInstall"] == true
        || value["bIsApplication"] == false
        || s(&value["AppName"]).is_empty()
        || (!s(&value["MainGameAppName"]).is_empty()
            && value["MainGameAppName"] != value["AppName"])
    {
        return None;
    }
    let root = PathBuf::from(value["InstallLocation"].as_str()?);
    if !root.is_absolute() || !root.is_dir() {
        return None;
    }
    let relative = s(&value["LaunchExecutable"]).replace('\\', "/");
    let relative = Path::new(&relative);
    let executable = (!relative.as_os_str().is_empty()
        && !relative.is_absolute()
        && relative.components().all(|c| {
            matches!(
                c,
                std::path::Component::Normal(_) | std::path::Component::CurDir
            )
        }))
    .then(|| root.join(relative))
    .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("exe")) && p.is_file())
    .and_then(|p| {
        let p = p.canonicalize().ok()?;
        p.starts_with(root.canonicalize().ok()?).then_some(p)
    });
    Some(Install {
        root,
        executable,
        display: s(&value["DisplayName"]).into(),
        launch_command: s(&value["LaunchCommand"]).into(),
    })
}
fn installations(base: &Path) -> Vec<Install> {
    let mut result = Vec::new();
    let manifests = base.join("Epic/EpicGamesLauncher/Data/Manifests");
    for file in fs::read_dir(manifests).into_iter().flatten().flatten() {
        if file
            .path()
            .extension()
            .is_none_or(|x| !x.eq_ignore_ascii_case("item"))
        {
            continue;
        }
        if let Some(item) = json_file(&file.path()).as_ref().and_then(entry) {
            result.push(item);
        }
    }
    // Older launcher installations may only expose LauncherInstalled.dat.
    if let Some(data) = json_file(&base.join("Epic/UnrealEngineLauncher/LauncherInstalled.dat")) {
        for item in data["InstallationList"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(entry)
        {
            if !result.iter().any(|e| e.root == item.root) {
                result.push(item);
            }
        }
    }
    result
}
fn title_matches(g: &V, entry: &Install) -> bool {
    let display = normalized(&entry.display);
    let folder = normalized(
        entry
            .root
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .as_ref(),
    );
    std::iter::once(s(&g["name"]))
        .chain(g["aliases"].as_array().into_iter().flatten().map(s))
        .chain(
            Path::new(s(&g["folder"]))
                .components()
                .next()
                .map(|p| p.as_os_str().to_str().unwrap_or("")),
        )
        .map(normalized)
        .any(|n| !n.is_empty() && (n == display || n == folder))
}
fn generic_exe(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        "game.exe" | "launcher.exe" | "start.exe"
    )
}
fn folder(g: &V, item: &Install) -> Option<PathBuf> {
    let named = title_matches(g, item);
    for dir in [item.root.join(steam::suffix(g)), item.root.clone()] {
        if g["exe"]
            .as_array()
            .into_iter()
            .flatten()
            .map(s)
            .filter(|x| x.to_ascii_lowercase().ends_with(".exe"))
            .any(|exe| (named || !generic_exe(exe)) && dir.join(exe).is_file())
        {
            return Some(dir);
        }
    }
    (named && item.executable.is_some()).then(|| item.root.clone())
}
fn program_data() -> Option<PathBuf> {
    env::var_os("ProgramData").map(PathBuf::from)
}
pub fn for_folder_at(base: &Path, g: &V, dir: &Path) -> Option<Install> {
    let actual = dir.canonicalize().ok()?;
    installations(base).into_iter().find(|item| {
        folder(g, item)
            .and_then(|p| p.canonicalize().ok())
            .is_some_and(|p| p.as_os_str().eq_ignore_ascii_case(actual.as_os_str()))
    })
}
pub fn for_folder(g: &V, dir: &Path) -> Option<Install> {
    for_folder_at(&program_data()?, g, dir)
}
pub fn executable(g: &V, dir: &Path) -> Option<PathBuf> {
    for_folder(g, dir)?.executable
}
pub fn detect(g: &V) -> Option<PathBuf> {
    installations(&program_data()?)
        .iter()
        .find_map(|e| folder(g, e))
}
pub fn installed_at(base: &Path, games: &V) -> V {
    let entries = installations(base);
    let mut result = serde_json::Map::new();
    for g in games.as_array().into_iter().flatten() {
        if let Some(dir) = entries.iter().find_map(|e| folder(g, e)) {
            result.insert(g["id"].to_string(), json!(dir));
        }
    }
    V::Object(result)
}
pub fn installed(games: &V) -> V {
    program_data()
        .map(|p| installed_at(&p, games))
        .unwrap_or_else(|| json!({}))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn detects_item_and_older_launcher_metadata_without_false_store_matches() -> Result<()> {
        let root = super::super::tests::scratch();
        let data = root.join("ProgramData");
        let game = root.join("Fish game & DLC");
        fs::create_dir_all(&game)?;
        fs::write(game.join("Subnautica.exe"), b"fixture")?;
        let g =
            json!({"id":122,"name":"Subnautica","folder":"Subnautica","exe":["Subnautica.exe"]});
        let manifests = data.join("Epic/EpicGamesLauncher/Data/Manifests");
        fs::create_dir_all(&manifests)?;
        let item = json!({"AppName":"Jaguar","DisplayName":"Subnautica","InstallLocation":game,"LaunchExecutable":"Subnautica.exe","LaunchCommand":""});
        fs::write(manifests.join("game.item"), serde_json::to_vec(&item)?)?;
        let detected = for_folder_at(&data, &g, &game).unwrap();
        assert_eq!(
            detected.executable,
            Some(game.join("Subnautica.exe").canonicalize()?)
        );
        assert!(installed_at(&data, &json!([g.clone()]))["122"].is_string());
        let other = root.join("Steam copy");
        fs::create_dir_all(&other)?;
        fs::write(other.join("Subnautica.exe"), b"fixture")?;
        assert!(for_folder_at(&data, &g, &other).is_none());
        let mut dlc = item.clone();
        dlc["bIsApplication"] = json!(false);
        fs::write(manifests.join("game.item"), serde_json::to_vec(&dlc)?)?;
        assert!(for_folder_at(&data, &g, &game).is_none());
        let mut incomplete = item.clone();
        incomplete["bIsIncompleteInstall"] = json!(true);
        fs::write(
            manifests.join("game.item"),
            serde_json::to_vec(&incomplete)?,
        )?;
        assert!(for_folder_at(&data, &g, &game).is_none());
        fs::remove_file(manifests.join("game.item"))?;
        fs::create_dir_all(data.join("Epic/UnrealEngineLauncher"))?;
        fs::write(
            data.join("Epic/UnrealEngineLauncher/LauncherInstalled.dat"),
            serde_json::to_vec(
                &json!({"InstallationList":[{"AppName":"Jaguar","InstallLocation":game}]}),
            )?,
        )?;
        assert!(for_folder_at(&data, &g, &game).is_some());
        fs::remove_dir_all(root)?;
        Ok(())
    }
}
