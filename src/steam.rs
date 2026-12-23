use super::*;

pub fn root() -> Option<PathBuf> {
    let path = env::var_os("SystemRoot")
        .map(PathBuf::from)?
        .join("System32/reg.exe");
    let registered = Command::new(path)
        .args(["query", r"HKCU\Software\Valve\Steam", "/v", "SteamPath"])
        .creation_flags(0x08000000)
        .output()
        .ok()
        .and_then(|output| {
            let text = String::from_utf8_lossy(&output.stdout);
            text.lines().find_map(|line| {
                line.split_once("REG_SZ")
                    .map(|(_, value)| PathBuf::from(value.trim()))
            })
        });
    registered
        .filter(|p| p.is_absolute() && p.join("Steam.exe").is_file())
        .or_else(|| Some(PathBuf::from(env::var_os("ProgramFiles(x86)")?).join("Steam")))
}
fn field<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let mut fields = line.split('"');
    if !fields.nth(1)?.eq_ignore_ascii_case(key) {
        return None;
    }
    fields.nth(1)
}
pub fn libraries(root: &Path) -> Vec<PathBuf> {
    let mut roots = vec![root.to_owned()];
    let vdf = fs::read_to_string(root.join("steamapps/libraryfolders.vdf")).unwrap_or_default();
    for path in vdf.lines().filter_map(|line| field(line, "path")) {
        roots.push(PathBuf::from(path.replace("\\\\", "\\")));
    }
    roots
}
pub fn suffix(game: &V) -> &Path {
    let mut parts = Path::new(s(&game["folder"])).components();
    parts.next();
    parts.as_path()
}
fn install_name(name: &str) -> bool {
    !name.is_empty() && !name.ends_with(['.', ' '])
        && !name.contains(['\\', '/', ':', '*', '?', '"', '<', '>', '|'])
        && !name.chars().any(char::is_control)
}
// Read each library's installed manifests once, rather than running registry
// detection separately for every catalog entry. A catalog Steam ID alone is not
// evidence that the game is installed.
pub fn installed_at(root: &Path, games: &V) -> V {
    let mut installed = serde_json::Map::new();
    for library in libraries(root) {
        let apps = library.join("steamapps");
        for entry in fs::read_dir(&apps).into_iter().flatten().flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !name.starts_with("appmanifest_") || !name.ends_with(".acf") {
                continue;
            }
            let Ok(text) = fs::read_to_string(entry.path()) else {
                continue;
            };
            let Some(app) = text.lines().find_map(|line| field(line, "appid")) else {
                continue;
            };
            if !app.bytes().all(|b| b.is_ascii_digit()) || name != format!("appmanifest_{app}.acf")
            {
                continue;
            }
            let flags = text
                .lines()
                .find_map(|line| field(line, "StateFlags"))
                .and_then(|v| v.parse::<u32>().ok())
                .unwrap_or(0);
            if flags & 4 == 0 {
                continue;
            }
            let Some(folder) = text
                .lines()
                .find_map(|line| field(line, "installdir"))
                .filter(|v| install_name(v))
            else {
                continue;
            };
            let folder = apps.join("common").join(folder);
            if !folder.is_dir() {
                continue;
            }
            for game in games
                .as_array()
                .into_iter()
                .flatten()
                .filter(|g| s(&g["steam"]) == app)
            {
                installed.insert(game["id"].to_string(), json!(folder.join(suffix(game))));
            }
        }
    }
    V::Object(installed)
}
pub fn installed(games: &V) -> V {
    root()
        .map(|root| installed_at(&root, games))
        .unwrap_or_else(|| json!({}))
}
// A Steam ID in the catalog alone is insufficient for a user-selected folder.
#[cfg(test)]
fn command(root: &Path, app: &str, dir: &Path) -> Option<Command> {
    game_command(root, app, dir, Path::new(""))
}
pub fn game_command(root: &Path, app: &str, dir: &Path, suffix: &Path) -> Option<Command> {
    if app.is_empty()
        || !app.bytes().all(|b| b.is_ascii_digit())
        || !root.join("Steam.exe").is_file()
    {
        return None;
    }
    let actual = dir.canonicalize().ok()?;
    for library in libraries(root) {
        let apps = library.join("steamapps");
        let Ok(manifest) = fs::read_to_string(apps.join(format!("appmanifest_{app}.acf"))) else {
            continue;
        };
        if manifest.lines().find_map(|l| field(l, "appid")) != Some(app) {
            continue;
        }
        let Some(folder) = manifest.lines().find_map(|l| field(l, "installdir")) else {
            continue;
        };
        if !install_name(folder) {
            continue;
        }
        let Ok(expected) = apps.join("common").join(folder).join(suffix).canonicalize() else {
            continue;
        };
        if actual
            .as_os_str()
            .eq_ignore_ascii_case(expected.as_os_str())
        {
            let mut cmd = Command::new(root.join("Steam.exe"));
            cmd.current_dir(root).args(["-applaunch", app]);
            return Some(cmd);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn local_steam_plan_if_requested() {
        if let Some(dir) = env::var_os("EMBER_TEST_MEGABONK_DIR") {
            let planned = command(&root().unwrap(), "3405340", Path::new(&dir)).unwrap();
            assert!(
                planned
                    .get_program()
                    .to_string_lossy()
                    .ends_with("Steam.exe")
            );
            assert_eq!(planned.get_args().nth(1).unwrap(), "3405340");
            println!("Verified local Megabonk Steam launch plan without spawning");
        }
    }
    #[test]
    fn megabonk_launch_plan() -> Result<()> {
        let root = env::temp_dir().join(format!("ember steam {}", std::process::id()));
        let library = root.join("other drive");
        let dir = library.join("steamapps/common/Megabonk");
        fs::create_dir_all(&dir)?;
        fs::create_dir_all(root.join("steamapps"))?;
        fs::write(root.join("Steam.exe"), [])?;
        fs::write(
            root.join("steamapps/libraryfolders.vdf"),
            format!("\"path\" \"{}\"", library.display()),
        )?;
        fs::write(
            library.join("steamapps/appmanifest_3405340.acf"),
            "\"appid\" \"3405340\"\n\"installdir\" \"Megabonk\"",
        )?;
        let mut cmd = command(&root, "3405340", &dir).unwrap();
        cmd.args(launch_args(&root, true, Doorstop::Current));
        let args: Vec<_> = cmd.get_args().map(|x| x.to_string_lossy()).collect();
        assert_eq!(&args[..2], ["-applaunch", "3405340"]);
        assert!(args[5].ends_with("BepInEx.Unity.IL2CPP.dll"));
        assert!(args[7].ends_with("coreclr.dll"));
        assert!(command(&root, "3405340", &library).is_none());
        assert!(command(&root, "999", &dir).is_none());
        fs::write(
            library.join("steamapps/appmanifest_3405340.acf"),
            "\"appid\" \"3405340\"\n\"installdir\" \"Megabonk\"\n\"StateFlags\" \"4\"",
        )?;
        let games = json!([{"id":0,"steam":"3405340"},{"id":1,"steam":"999"}]);
        assert!(installed_at(&root, &games)["0"].is_string());
        assert!(installed_at(&root, &games)["1"].is_null());
        fs::remove_dir_all(&dir)?;
        assert!(installed_at(&root, &games)["0"].is_null());
        fs::remove_dir_all(root)?;
        Ok(())
    }
}
