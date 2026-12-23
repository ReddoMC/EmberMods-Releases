//! Reversible ownership of the two Doorstop files in a game's root folder.
use super::*;
use sha2::{Digest, Sha256};
const NAMES: [&str; 2] = ["winhttp.dll", "doorstop_config.ini"];
type Pair = [Option<Vec<u8>>; 2];
#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct Snapshot {
    generation: String,
    kind: String,
    hashes: [Option<String>; 2],
}
#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct State {
    location: PathBuf,
    original: Snapshot,
    managed: Snapshot,
    // Published before changing game files, so an interrupted switch retains
    // both the original backup and enough information to finish or restore.
    prior: Option<Snapshot>,
    installed: bool,
}
#[derive(Debug)]
pub enum Status {
    New,
    Managed,
    External,
    Conflict(String),
}
impl Status {
    pub fn message(&self) -> &'static str {
        match self {
            Self::New => "Profile loader will be installed on launch",
            Self::Managed => "EmberMods loader; profile changes are handled automatically",
            Self::External => "Compatible external loader",
            Self::Conflict(_) => {
                "An existing loader needs to be backed up before using this profile. Choose Play modded to switch."
            }
        }
    }
    pub fn conflict(&self) -> Option<V> {
        match self {
            Self::Conflict(token) => {
                Some(json!({"loaderConflict":true,"token":token,"message":self.message()}))
            }
            _ => None,
        }
    }
}
fn base(profile: &Path) -> PathBuf {
    profile.parent().unwrap().join("_bepinex-bootstrap")
}
fn read_pair(dir: &Path) -> Result<Pair> {
    let mut result = [None, None];
    for (i, name) in NAMES.iter().enumerate() {
        let path = dir.join(name);
        match fs::symlink_metadata(&path) {
            Ok(m) => {
                ensure!(
                    m.is_file() && !m.file_type().is_symlink(),
                    "Loader path is not a regular file: {}",
                    path.display()
                );
                result[i] = Some(fs::read(path)?);
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Err(e) => return Err(e.into()),
        }
    }
    Ok(result)
}
fn load(base: &Path, game: &Path) -> Result<Option<State>> {
    let path = base.join("state.json");
    if !path.exists() {
        return Ok(None);
    }
    let state: State = serde_json::from_slice(&fs::read(path)?)?;
    if !state.installed {
        return Ok(None);
    }
    ensure!(
        state.location == game.canonicalize()?,
        "Restore the managed loader in the previous game folder before changing folders."
    );
    Ok(Some(state))
}
fn record(generation: &str, kind: &str, pair: &Pair) -> Snapshot {
    Snapshot {
        generation: generation.into(),
        kind: kind.into(),
        hashes: std::array::from_fn(|i| {
            pair[i].as_ref().map(|b| format!("{:x}", Sha256::digest(b)))
        }),
    }
}
fn snapshot(base: &Path, snap: &Snapshot) -> Result<Pair> {
    ensure!(
        !snap.generation.is_empty()
            && snap
                .generation
                .bytes()
                .all(|b| b.is_ascii_digit() || b == b'-')
            && matches!(snap.kind.as_str(), "before" | "after" | "original"),
        "Invalid loader backup record"
    );
    let dir = base.join(&snap.generation).join(&snap.kind);
    ensure!(
        dir.is_dir(),
        "Loader backup is missing. Existing files were left untouched."
    );
    let pair = read_pair(&dir)?;
    ensure!(
        record(&snap.generation, &snap.kind, &pair).hashes == snap.hashes,
        "Loader backup is missing or changed. Existing game files were left untouched."
    );
    Ok(pair)
}
fn known(base: &Path, state: &State, current: &Pair) -> Result<bool> {
    let after = snapshot(base, &state.managed)?;
    if let Some(prior) = &state.prior {
        let before = snapshot(base, prior)?;
        Ok((0..2).all(|i| current[i] == after[i] || current[i] == before[i]))
    } else {
        Ok(*current == after)
    }
}
fn desired(active: &Path) -> Result<Pair> {
    Ok([
        Some(fs::read(active.join(NAMES[0]))?),
        Some(managed_cfg(active)?.as_bytes().to_vec()),
    ])
}
fn legacy_owned(profile: &Path, active: &Path, current: &Pair) -> bool {
    let managed = current[1]
        .as_deref()
        .is_some_and(|b| [MANAGED, LEGACY, BACKEND].iter().any(|s| b == s.as_bytes()));
    managed
        && [active.to_path_buf(), profile.join("previous")]
            .iter()
            .any(|p| {
                current[0]
                    .as_ref()
                    .is_some_and(|dll| fs::read(p.join(NAMES[0])).ok().as_ref() == Some(dll))
            })
}
fn token(game: &Path, current: &Pair, target: &Pair) -> Result<String> {
    let mut hash = Sha256::new();
    hash.update(game.canonicalize()?.to_string_lossy().as_bytes());
    for pair in [current, target] {
        for bytes in pair {
            match bytes {
                Some(b) => {
                    hash.update([1]);
                    hash.update((b.len() as u64).to_le_bytes());
                    hash.update(b);
                }
                None => hash.update([0]),
            }
        }
    }
    Ok(format!("{:x}", hash.finalize()))
}
pub fn inspect(profile: &Path, active: &Path, game: &Path) -> Result<Status> {
    let current = read_pair(game)?;
    let target = desired(active)?;
    classify(profile, active, game, &current, &target)
}
fn classify(
    profile: &Path,
    active: &Path,
    game: &Path,
    current: &Pair,
    target: &Pair,
) -> Result<Status> {
    let base = base(profile);
    if let Some(state) = load(&base, game)? {
        if known(&base, &state, current)? {
            return Ok(Status::Managed);
        }
    }
    if *current == [None, None] {
        return Ok(Status::New);
    }
    if legacy_owned(profile, active, current) {
        return Ok(Status::Managed);
    }
    if *current == [target[0].clone(), Some(fs::read(active.join(NAMES[1]))?)] {
        return Ok(Status::External);
    }
    Ok(Status::Conflict(token(game, current, target)?))
}
fn unique() -> String {
    format!(
        "{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    )
}
fn write_snapshot(dir: &Path, pair: &Pair) -> Result<()> {
    fs::create_dir_all(dir)?;
    for (name, bytes) in NAMES.iter().zip(pair) {
        if let Some(bytes) = bytes {
            let mut f = fs::File::create_new(dir.join(name))?;
            f.write_all(bytes)?;
            f.sync_all()?;
        }
    }
    Ok(())
}
fn put(path: &Path, bytes: &Option<Vec<u8>>) -> Result<()> {
    if let Some(bytes) = bytes {
        let temp = path.with_file_name(format!(
            ".embermods-{}-{}",
            unique(),
            path.file_name().unwrap().to_string_lossy()
        ));
        let result = (|| -> Result<()> {
            let mut f = fs::File::create_new(&temp)?;
            f.write_all(bytes)?;
            f.sync_all()?;
            drop(f);
            fs::rename(&temp, path)?;
            Ok(())
        })();
        if result.is_err() {
            let _ = fs::remove_file(temp);
        }
        result
    } else {
        if path.exists() {
            fs::remove_file(path)?;
        }
        Ok(())
    }
}
fn apply(game: &Path, before: &Pair, after: &Pair) -> Result<()> {
    let mut changed = Vec::new();
    for i in 0..2 {
        if before[i] == after[i] {
            continue;
        }
        let result = (|| -> Result<()> {
            ensure!(
                read_pair(game)?[i] == before[i],
                "Loader changed during the switch. Try again."
            );
            put(&game.join(NAMES[i]), &after[i])
        })();
        if let Err(e) = result {
            for &j in changed.iter().rev() {
                ensure!(
                    read_pair(game)?[j] == after[j],
                    "Loader changed during rollback. Backups have been kept."
                );
                put(&game.join(NAMES[j]), &before[j])
                    .context("Could not roll back the loader switch. Backups have been kept.")?;
            }
            return Err(e.context("Loader switch cancelled; previous files restored"));
        }
        changed.push(i);
    }
    Ok(())
}
pub fn install(profile: &Path, active: &Path, game: &Path, consent: Option<&str>) -> Result<bool> {
    let before = read_pair(game)?;
    let after = desired(active)?;
    let status = classify(profile, active, game, &before, &after)?;
    if matches!(status, Status::External) {
        return Ok(false);
    }
    if let Status::Conflict(ref expected) = status {
        ensure!(
            consent == Some(expected.as_str()),
            "Existing loader changed or needs confirmation. No game files changed."
        );
    }
    let base = base(profile);
    let old = load(&base, game)?;
    if old.as_ref().is_some_and(|s| s.prior.is_none()) && before == after {
        return Ok(false);
    }
    let generation = unique();
    let dir = base.join(&generation);
    write_snapshot(&dir.join("before"), &before)?;
    write_snapshot(&dir.join("after"), &after)?;
    let original = if let Some(state) = &old
        && !matches!(status, Status::Conflict(_))
    {
        state.original.clone()
    } else {
        let original = if legacy_owned(profile, active, &before) {
            [None, None]
        } else {
            before.clone()
        };
        write_snapshot(&dir.join("original"), &original)?;
        record(&generation, "original", &original)
    };
    let mut state = State {
        location: game.canonicalize()?,
        original,
        managed: record(&generation, "after", &after),
        prior: Some(record(&generation, "before", &before)),
        installed: true,
    };
    // Commit the recovery record before replacing either game file.
    save(
        &base.join("state.json"),
        &serde_json::to_vec_pretty(&state)?,
    )?;
    if let Err(e) = apply(game, &before, &after) {
        if read_pair(game).ok().as_ref() == Some(&before) {
            if let Some(old) = old {
                save(&base.join("state.json"), &serde_json::to_vec_pretty(&old)?)?;
            } else {
                state.installed = false;
                save(
                    &base.join("state.json"),
                    &serde_json::to_vec_pretty(&state)?,
                )?;
            }
        } // Keep the recovery record if rollback was interrupted or blocked.
        return Err(e);
    }
    state.prior = None;
    save(
        &base.join("state.json"),
        &serde_json::to_vec_pretty(&state)?,
    )?;
    Ok(matches!(status, Status::Conflict(_)))
}
pub fn remove(profile: &Path, active: &Path, game: &Path) -> Result<()> {
    let base = base(profile);
    let current = read_pair(game)?;
    if let Some(mut state) = load(&base, game)? {
        ensure!(
            known(&base, &state, &current)?,
            "Loader files changed outside EmberMods. Left untouched; backups are still available."
        );
        let original = snapshot(&base, &state.original)?;
        let old = state.clone();
        let generation = unique();
        let dir = base.join(&generation);
        write_snapshot(&dir.join("before"), &current)?;
        write_snapshot(&dir.join("after"), &original)?;
        state.managed = record(&generation, "after", &original);
        state.prior = Some(record(&generation, "before", &current));
        save(
            &base.join("state.json"),
            &serde_json::to_vec_pretty(&state)?,
        )?;
        if let Err(e) = apply(game, &current, &original) {
            if read_pair(game).ok().as_ref() == Some(&current) {
                save(&base.join("state.json"), &serde_json::to_vec_pretty(&old)?)?;
            }
            return Err(e);
        }
        state.installed = false;
        state.prior = None;
        save(
            &base.join("state.json"),
            &serde_json::to_vec_pretty(&state)?,
        )?;
    } else if current == [None, None] {
        return Ok(());
    } else {
        ensure!(
            legacy_owned(profile, active, &current),
            "This loader belongs to another installation. Left untouched."
        );
        apply(game, &current, &[None, None])?;
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> Result<(PathBuf, PathBuf, PathBuf)> {
        let root = super::super::tests::scratch();
        let profile = root.join("profiles/Default");
        let active = profile.join("active");
        let game = root.join("game");
        fs::create_dir_all(&active)?;
        fs::create_dir_all(&game)?;
        fs::write(active.join(NAMES[0]), b"profile-dll-v1")?;
        fs::write(
            active.join(NAMES[1]),
            "[General]\nenabled=true\ntarget_assembly=BepInEx/core/BepInEx.Preloader.dll\n",
        )?;
        Ok((root, profile, game))
    }
    fn consent(profile: &Path, active: &Path, game: &Path) -> Result<String> {
        match inspect(profile, active, game)? {
            Status::Conflict(token) => Ok(token),
            other => bail!("Expected conflict, got {other:?}"),
        }
    }
    #[test]
    fn existing_loader_is_backed_up_updated_across_profiles_and_restored() -> Result<()> {
        let (root, profile, game) = fixture()?;
        let active = profile.join("active");
        fs::write(game.join(NAMES[0]), b"external-dll")?;
        fs::write(game.join(NAMES[1]), b"external-config")?;
        fs::create_dir_all(game.join("BepInEx/plugins"))?;
        fs::write(game.join("BepInEx/plugins/keep.dll"), b"leave-this-alone")?;
        let old = read_pair(&game)?;
        let first = consent(&profile, &active, &game)?;
        assert_eq!(read_pair(&game)?, old);
        assert!(!base(&profile).exists());
        assert!(install(&profile, &active, &game, None).is_err());
        assert_eq!(read_pair(&game)?, old);
        fs::write(game.join(NAMES[1]), b"externally-edited-config")?;
        let original = read_pair(&game)?;
        assert!(install(&profile, &active, &game, Some(&first)).is_err());
        assert_eq!(read_pair(&game)?, original);
        let confirmed = consent(&profile, &active, &game)?;
        assert!(install(&profile, &active, &game, Some(&confirmed))?);
        assert_eq!(read_pair(&game)?, desired(&active)?);
        let second = profile.parent().unwrap().join("Other/active");
        fs::create_dir_all(&second)?;
        fs::write(second.join(NAMES[0]), b"profile-dll-v2")?;
        fs::write(
            second.join(NAMES[1]),
            "[UnityDoorstop]\ntargetAssembly=BepInEx/core/BepInEx.Preloader.dll\n",
        )?;
        assert!(!install(second.parent().unwrap(), &second, &game, None)?);
        assert_eq!(read_pair(&game)?, desired(&second)?);
        let state = load(&base(&profile), &game)?.unwrap();
        assert_eq!(snapshot(&base(&profile), &state.original)?, original);
        fs::write(game.join(NAMES[0]), b"changed-outside-embermods")?;
        assert!(remove(&profile, &second, &game).is_err());
        assert_eq!(fs::read(game.join(NAMES[0]))?, b"changed-outside-embermods");
        fs::write(game.join(NAMES[0]), b"profile-dll-v2")?;
        remove(&profile, &second, &game)?;
        assert_eq!(read_pair(&game)?, original);
        assert_eq!(
            fs::read(game.join("BepInEx/plugins/keep.dll"))?,
            b"leave-this-alone"
        );
        fs::remove_dir_all(root)?;
        Ok(())
    }
    #[test]
    fn clean_external_and_legacy_installations() -> Result<()> {
        let (root, profile, game) = fixture()?;
        let active = profile.join("active");
        assert!(matches!(inspect(&profile, &active, &game)?, Status::New));
        install(&profile, &active, &game, None)?;
        remove(&profile, &active, &game)?;
        assert_eq!(read_pair(&game)?, [None, None]);
        fs::copy(active.join(NAMES[0]), game.join(NAMES[0]))?;
        fs::copy(active.join(NAMES[1]), game.join(NAMES[1]))?;
        let external = read_pair(&game)?;
        assert!(matches!(
            inspect(&profile, &active, &game)?,
            Status::External
        ));
        assert!(!install(&profile, &active, &game, None)?);
        assert!(remove(&profile, &active, &game).is_err());
        assert_eq!(read_pair(&game)?, external);
        let previous = profile.join("previous");
        fs::create_dir_all(&previous)?;
        fs::write(previous.join(NAMES[0]), b"old-embermods-dll")?;
        fs::write(game.join(NAMES[0]), b"old-embermods-dll")?;
        fs::write(game.join(NAMES[1]), LEGACY)?;
        assert!(matches!(
            inspect(&profile, &active, &game)?,
            Status::Managed
        ));
        install(&profile, &active, &game, None)?;
        assert_eq!(read_pair(&game)?, desired(&active)?);
        remove(&profile, &active, &game)?;
        assert_eq!(read_pair(&game)?, [None, None]);
        fs::remove_dir_all(root)?;
        Ok(())
    }
    #[test]
    fn newly_confirmed_external_edits_become_the_restore_point() -> Result<()> {
        let (root, profile, game) = fixture()?;
        let active = profile.join("active");
        fs::write(game.join(NAMES[0]), b"first-external-dll")?;
        let confirmed = consent(&profile, &active, &game)?;
        install(&profile, &active, &game, Some(&confirmed))?;
        fs::write(game.join(NAMES[0]), b"a-different-manager-dll")?;
        fs::write(game.join(NAMES[1]), b"a-different-manager-config")?;
        let latest = read_pair(&game)?;
        let confirmed = consent(&profile, &active, &game)?;
        install(&profile, &active, &game, Some(&confirmed))?;
        remove(&profile, &active, &game)?;
        assert_eq!(read_pair(&game)?, latest);
        fs::remove_dir_all(root)?;
        Ok(())
    }
    #[test]
    fn damaged_original_backup_never_removes_the_installed_loader() -> Result<()> {
        let (root, profile, game) = fixture()?;
        let active = profile.join("active");
        fs::write(game.join(NAMES[0]), b"external-dll")?;
        let confirmed = consent(&profile, &active, &game)?;
        install(&profile, &active, &game, Some(&confirmed))?;
        let installed = read_pair(&game)?;
        let base = base(&profile);
        let state = load(&base, &game)?.unwrap();
        fs::remove_file(
            base.join(&state.original.generation)
                .join("original/winhttp.dll"),
        )?;
        assert!(remove(&profile, &active, &game).is_err());
        assert_eq!(read_pair(&game)?, installed);
        fs::remove_dir_all(root)?;
        Ok(())
    }
    #[test]
    fn interrupted_switch_preserves_original_backup() -> Result<()> {
        let (root, profile, game) = fixture()?;
        let active = profile.join("active");
        fs::write(game.join(NAMES[0]), b"external-dll")?; // A partial external install: config absent.
        let original = read_pair(&game)?;
        let confirmed = consent(&profile, &active, &game)?;
        install(&profile, &active, &game, Some(&confirmed))?;
        let base = base(&profile);
        let mut state = load(&base, &game)?.unwrap();
        state.prior = Some(record(&state.managed.generation, "before", &original));
        save(
            &base.join("state.json"),
            &serde_json::to_vec_pretty(&state)?,
        )?;
        put(&game.join(NAMES[1]), &None)?; // Simulates stopping between the two replacements.
        assert!(matches!(
            inspect(&profile, &active, &game)?,
            Status::Managed
        ));
        install(&profile, &active, &game, None)?;
        remove(&profile, &active, &game)?;
        assert_eq!(read_pair(&game)?, original);
        fs::remove_dir_all(root)?;
        Ok(())
    }
    #[test]
    #[cfg(windows)]
    fn failed_second_file_rolls_back_first_file() -> Result<()> {
        use std::os::windows::fs::OpenOptionsExt;
        let (root, profile, game) = fixture()?;
        let active = profile.join("active");
        fs::write(game.join(NAMES[0]), b"external-dll")?;
        fs::write(game.join(NAMES[1]), b"external-config")?;
        let before = read_pair(&game)?;
        let confirmed = consent(&profile, &active, &game)?;
        let lock = fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(game.join(NAMES[1]))?;
        assert!(install(&profile, &active, &game, Some(&confirmed)).is_err());
        assert_eq!(read_pair(&game)?, before);
        drop(lock);
        let confirmed = consent(&profile, &active, &game)?;
        install(&profile, &active, &game, Some(&confirmed))?;
        let installed = read_pair(&game)?;
        let lock = fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(game.join(NAMES[1]))?;
        assert!(remove(&profile, &active, &game).is_err());
        assert_eq!(read_pair(&game)?, installed);
        drop(lock);
        remove(&profile, &active, &game)?;
        assert_eq!(read_pair(&game)?, before);
        fs::remove_dir_all(root)?;
        Ok(())
    }
}
