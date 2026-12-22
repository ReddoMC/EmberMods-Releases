//! Profile changes run under the library lock, including the filesystem move.
use super::*;
use std::os::windows::fs::MetadataExt;

fn allowed(name: &str) -> bool {
    valid(name)
        && name.len() <= 40
        && name.as_bytes()[0].is_ascii_alphanumeric()
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b" _-".contains(&b))
}

// Refuse symlinks, junctions and other reparse points, even dangling ones.
fn directory(path: &Path) -> Result<bool> {
    match path.symlink_metadata() {
        Ok(meta) => {
            ensure!(meta.is_dir() && meta.file_attributes() & 0x400 == 0,
                "Unexpected file or link at {}", path.display());
            Ok(true)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.into()),
    }
}

fn copy_configs(src: &Path, dst: &Path) -> Result<()> {
    fs::create_dir_all(dst)?;
    for item in fs::read_dir(src)? {
        let item = item?;
        let path = item.path();
        let meta = path.symlink_metadata()?;
        ensure!(meta.file_attributes() & 0x400 == 0, "Linked configuration left untouched");
        let target = dst.join(item.file_name());
        if meta.is_dir() {
            copy_configs(&path, &target)?;
        } else {
            ensure!(meta.is_file(), "Unexpected configuration entry");
            fs::copy(path, target)?;
        }
    }
    Ok(())
}

pub fn manage(root: &Path, g: &V, input: &V) -> Result<V> {
    let path = root.join("library.json");
    let mut state: V = serde_json::from_slice(&fs::read(&path)?)?;
    let id = g["id"].as_u64().context("Unknown game")?.to_string();
    let game = &mut state[&id];
    let op = s(&input["action"]);
    let old = s(&input["profile"]);
    ensure!(allowed(old) && game["current"] == old, "Active profile changed. Reopen this game.");
    let profiles = game["profiles"].as_object().context("No profiles")?;
    let mods = profiles.get(old).context("Profile no longer exists")?.clone();
    let base = root.join(id);
    if !directory(&base)? { fs::create_dir(&base)?; }
    let source = base.join(old);
    let exists = directory(&source)?;
    if op == "folder" {
        if !exists { fs::create_dir(&source)?; }
        Command::new(PathBuf::from(env::var("SystemRoot")?).join("explorer.exe"))
            .arg(source).spawn()?;
        return Ok(json!(true));
    }
    ensure!(matches!(op, "rename" | "duplicate" | "delete"), "Unknown profile action");
    ensure!(input["expectedMods"] == mods, "Profile changed. Reopen the game before editing.");
    let folder = s(&game["folder"]);
    if !folder.is_empty() { running::guard(g, Path::new(folder), op, input)?; }
    let deleting = op == "delete";
    let duplicate = op == "duplicate";
    let name = s(&input["name"]);
    let next = if deleting {
        ensure!(input["confirm"] == true, "Confirm deletion first");
        profiles.keys().find(|k| k.as_str() != old)
            .context("Keep at least one profile. Create another one first.")?.clone()
    } else {
        ensure!(allowed(name), "Use 1–40 letters, numbers, spaces, underscores or hyphens. Start with a letter or number.");
        ensure!(!profiles.keys().any(|k| (duplicate || k != old) && k.eq_ignore_ascii_case(name)),
            "A profile with that name already exists.");
        if name == old { return Ok(json!({"state":state})); }
        name.to_owned()
    };
    let dest = base.join(name);
    let stage = base.join(format!("_profile-edit-{}", std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?.as_nanos()));
    ensure!(!directory(&stage)?, "Profile edit already in progress");
    let map = game["profiles"].as_object_mut().unwrap();
    if !duplicate { map.remove(old); }
    if !deleting { map.insert(next.clone(), mods); }
    game["current"] = json!(next);
    let serialized = serde_json::to_vec_pretty(&state)?;
    let relative = Path::new("active").join(loaders::config(s(&g["loader"])));
    if duplicate {
        fs::create_dir(&stage)?;
        let result = (|| -> Result<()> {
            let mut cfg = source.clone();
            for component in relative.components() {
                cfg.push(component);
                if !directory(&cfg)? { return Ok(()); }
            }
            copy_configs(&cfg, &stage.join(&relative))
        })();
        if let Err(err) = result {
            let _ = fs::remove_dir_all(&stage);
            return Err(err);
        }
    } else if exists {
        // A temporary name also permits changes to capitalization on Windows.
        fs::rename(&source, &stage).context("Could not move profile. Close any open profile files.")?;
    }
    let mut moved = false;
    let result = (|| -> Result<()> {
        if !deleting {
            ensure!(!directory(&dest)?, "A folder with that name already exists.");
            if duplicate || exists {
                fs::rename(&stage, &dest)?;
                moved = true;
            }
        }
        save(&path, &serialized)
    })();
    if let Err(err) = result {
        let pending = if moved { &dest } else { &stage };
        if duplicate {
            fs::remove_dir_all(pending)?;
        } else if exists {
            fs::rename(pending, &source)
                .with_context(|| format!("Restore the original profile from {}", pending.display()))?;
        }
        return Err(err);
    }
    let warning = if deleting && exists && fs::remove_dir_all(&stage).is_err() {
        Some(format!("Profile removed. Some files remain in {}", stage.display()))
    } else { None };
    Ok(json!({"state":state,"warning":warning}))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn manage_profiles() -> Result<()> {
        let root = crate::tests::scratch();
        let g = json!({"id":4,"loader":"bepinex"});
        let mods = json!({"Demo-Mod":{"version":"1.0.2","off":true,"deps":["Demo-Lib-1.0.0"]}});
        let path = root.join("library.json");
        let initial = json!({"4":{"current":"Default","profiles":{"Default":mods}}});
        save(&path, &serde_json::to_vec(&initial)?)?;
        let base = root.join("4");
        let cfg = "active/BepInEx/config/nested/main.cfg";
        let original = base.join("Default");
        fs::create_dir_all(original.join(cfg).parent().unwrap())?;
        fs::write(original.join(cfg), "on=true")?;
        fs::write(original.join("log"), "private")?;
        let edit = |action:&str, old:&str, name:&str| manage(&root,&g,&json!({
            "profile":old,"name":name,"action":action,"expectedMods":mods,"confirm":true
        }));
        assert!(edit("delete","Default","").is_err());
        for bad in ["_managed-runtime","../bad","CON","default",""] {
            assert!(edit("duplicate","Default",bad).is_err());
        }
        let fork = edit("duplicate","Default","Friends")?;
        assert_eq!(fork["state"]["4"]["profiles"]["Friends"],mods);
        let friends = base.join("Friends");
        assert!(!friends.join("log").exists());
        assert_eq!(fs::read_to_string(friends.join(cfg))?,"on=true");
        fs::write(friends.join(cfg),"on=false")?;
        assert!(edit("delete","Default","").is_err());
        assert!(edit("rename","Friends","DEFAULT").is_err());
        fs::create_dir(base.join("Occupied"))?;
        assert!(edit("rename","Friends","Occupied").is_err());
        assert!(friends.join(cfg).exists());
        fs::create_dir(root.join("library.json.ember-tmp"))?;
        assert!(edit("rename","Friends","Fail").is_err());
        assert!(edit("delete","Friends","").is_err());
        assert!(friends.join(cfg).exists());
        fs::remove_dir(root.join("library.json.ember-tmp"))?;
        edit("rename","Friends","friends")?;
        edit("rename","friends","Coop")?;
        assert_eq!(fs::read_to_string(base.join("Coop").join(cfg))?,"on=false");
        assert_eq!(edit("delete","Coop","")?["state"],initial);
        assert!(!base.join("Coop").exists());
        assert_eq!(fs::read_to_string(original.join(cfg))?,"on=true");
        assert!(original.join("log").exists());
        fs::remove_dir_all(root)?;
        Ok(())
    }
}
