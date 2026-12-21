use super::{s, save};
use anyhow::{Result, ensure};
use serde_json::{Value, json};
use std::{
    fs,
    io::{Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const WEEK: u64 = 7 * 86400000;
const PAGE: u64 = 192 * 1024;
const OUTPUT: &str = "active/BepInEx/LogOutput.log";
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

// Only change logging entries in the generated profile, never a game's own config.
fn set(text: &mut String, section: &str, key: &str, value: &str) {
    let mut inside = false;
    let mut found = false;
    let mut out = String::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            if inside && !found {
                out.push_str(&format!("{key} = {value}\n"));
                found = true;
            }
            inside = trimmed[1..trimmed.len() - 1].eq_ignore_ascii_case(section);
        }
        if inside
            && trimmed
                .split_once('=')
                .is_some_and(|(k, _)| k.trim().eq_ignore_ascii_case(key))
        {
            out.push_str(&format!("{key} = {value}\n"));
            found = true;
        } else {
            out.push_str(line);
            out.push('\n');
        }
    }
    if !found {
        if !inside {
            out.push_str(&format!("\n[{section}]\n"));
        }
        out.push_str(&format!("{key} = {value}\n"));
    }
    *text = out;
}
fn configure(profile: &Path) -> Result<()> {
    let path = profile.join("active/BepInEx/config/BepInEx.cfg");
    fs::create_dir_all(path.parent().unwrap())?;
    let mut text = if path.try_exists()? {
        fs::read_to_string(&path)?
            .trim_start_matches('\u{feff}')
            .to_owned()
    } else {
        String::new()
    };
    set(&mut text, "Logging.Console", "Enabled", "false");
    for (key, value) in [
        ("Enabled", "true"),
        ("WriteUnityLog", "true"),
        ("AppendLog", "false"),
        ("InstantFlushing", "true"),
        ("LogLevels", "All"),
    ] {
        set(&mut text, "Logging.Disk", key, value);
    }
    save(&path, text.as_bytes())
}
fn files(profile: &Path) -> Result<Vec<(u64, PathBuf)>> {
    let dir = profile.join("logs");
    if !dir.try_exists()? {
        return Ok(vec![]);
    }
    let mut entries = vec![];
    for item in fs::read_dir(dir)? {
        let item = item?;
        if !item.file_type()?.is_file() {
            continue;
        }
        let path = item.path();
        if !matches!(
            path.extension().and_then(|v| v.to_str()),
            Some("log" | "live")
        ) {
            continue;
        }
        if let Some(id) = path
            .file_stem()
            .and_then(|v| v.to_str()?.parse::<u64>().ok())
        {
            entries.push((id, path));
        }
    }
    entries.sort_by_key(|e| std::cmp::Reverse(e.0));
    Ok(entries)
}
fn live(p: &Path) -> bool {
    p.extension().is_some_and(|x| x == "live")
}
// The game writes directly to disk, even while Ember Mods is closed.
// Move its file before rebuilding the active tree, including on Check profile.
pub fn archive(profile: &Path) -> Result<()> {
    for (_, path) in files(profile)? {
        if live(&path) {
            let output = profile.join(OUTPUT);
            if output.try_exists()? {
                fs::rename(output, path.with_extension("log"))?;
                fs::remove_file(path)?;
            } else {
                fs::rename(&path, path.with_extension("log"))?;
            }
        }
    }
    Ok(())
}
fn clean(profile: &Path) -> Result<()> {
    let cutoff = now().saturating_sub(WEEK);
    for (id, path) in files(profile)? {
        if id < cutoff {
            if live(&path) {
                let output = profile.join(OUTPUT);
                if output.try_exists()? && fs::remove_file(output).is_err() {
                    continue;
                }
            }
            let _ = fs::remove_file(path.with_extension("start"));
            let _ = fs::remove_file(path);
        }
    }
    Ok(())
}
pub fn cleanup(root: PathBuf) {
    std::thread::spawn(move || {
        loop {
            for game in fs::read_dir(&root).into_iter().flatten().flatten() {
                if !game.file_type().is_ok_and(|t| t.is_dir())
                    || game.file_name().to_string_lossy().parse::<usize>().is_err()
                {
                    continue;
                }
                for profile in fs::read_dir(game.path()).into_iter().flatten().flatten() {
                    if profile.file_type().is_ok_and(|t| t.is_dir()) {
                        let _ = clean(&profile.path());
                    }
                }
            }
            std::thread::sleep(Duration::from_secs(3600));
        }
    });
}
pub struct Session(PathBuf);
impl Session {
    pub fn begin(profile: &Path) -> Result<Self> {
        let dir = profile.join("logs");
        fs::create_dir_all(&dir)?;
        let path = dir.join(format!("{}.log", now()));
        fs::File::create_new(&path)?;
        let session = Self(path);
        session.info("Preparing the modded profile.");
        Ok(session)
    }
    fn write(&self, level: &str, msg: &str) {
        if let Ok(mut file) = fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(self.0.with_extension("start"))
        {
            let _ = writeln!(file, "[{level} : EmberMods] {msg}");
        }
    }
    pub fn info(&self, msg: &str) {
        self.write("Info", msg)
    }
    pub fn error(&self, msg: &str) {
        self.write("Error", msg)
    }
    pub fn start(&self, profile: &Path, cmd: &mut Command) -> Result<()> {
        configure(profile)?;
        fs::rename(&self.0, self.0.with_extension("live"))?;
        cmd.spawn()?;
        self.info("Launch request sent. Waiting for BepInEx disk output.");
        Ok(())
    }
}
pub fn spawn(profile: &Path, cmd: &mut Command) -> Result<()> {
    let dir = profile.join("logs");
    fs::create_dir_all(&dir)?;
    clean(profile)?;
    let path = dir.join(format!("{}.log", now()));
    let file = fs::File::create_new(&path)?;
    cmd.stdout(file.try_clone()?).stderr(file);
    if let Err(e) = cmd.spawn() {
        let _ = fs::remove_file(path);
        return Err(e.into());
    }
    Ok(())
}
pub fn read(profile: &Path, input: &Value) -> Result<Value> {
    let entries: Vec<_> = files(profile)?
        .into_iter()
        .filter(|(id, _)| *id >= now().saturating_sub(WEEK))
        .collect();
    let sessions: Vec<_> = entries.iter().map(|(id, _)| id.to_string()).collect();
    let mut result = json!({"sessions":sessions,"text":"","start":0,"size":0});
    let Some((id, path)) = entries
        .iter()
        .find(|(id, _)| id.to_string() == s(&input["session"]))
        .or(entries.first())
    else {
        return Ok(result);
    };
    result["id"] = json!(id.to_string());
    let header = path.with_extension("start");
    let mut startup = String::new();
    if header.symlink_metadata().is_ok_and(|m| m.is_file()) {
        fs::File::open(header)?
            .take(16384)
            .read_to_string(&mut startup)?;
    }
    result["startup"] = json!(startup);
    let src = if live(path) {
        profile.join(OUTPUT)
    } else {
        path.clone()
    };
    if !src.try_exists()? {
        return Ok(result);
    }
    ensure!(
        src.symlink_metadata()?.file_type().is_file(),
        "Invalid log file"
    );
    let mut file = fs::File::open(src)?;
    let size = file.metadata()?.len();
    let end = input["end"].as_u64().unwrap_or(size).min(size);
    // Avoid re-reading and serializing an unchanged page during live polling.
    if input["knownId"] == result["id"]
        && input["knownStartup"] == result["startup"]
        && input["knownSize"] == size
        && input["knownEnd"] == end
        && input["knownSessions"] == result["sessions"]
    {
        return Ok(json!({"unchanged":true}));
    }
    result["end"] = json!(end);
    let mut start = end.saturating_sub(PAGE);
    file.seek(SeekFrom::Start(start))?;
    let mut bytes = Vec::new();
    file.take(end - start).read_to_end(&mut bytes)?;
    if start > 0
        && let Some(n) = bytes.iter().position(|&b| b == b'\n')
        && n + 1 < bytes.len()
    {
        start += n as u64 + 1;
        bytes.drain(..=n);
    }
    result["text"] = json!(String::from_utf8_lossy(&bytes));
    result["start"] = json!(start);
    result["size"] = json!(size);
    Ok(result)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn session_history() -> Result<()> {
        let p = std::env::temp_dir().join(format!("ember-logs-{}-{}", std::process::id(), now()));
        let dir = p.join("logs");
        fs::create_dir_all(&dir)?;
        let cfg = p.join("active/BepInEx/config/BepInEx.cfg");
        fs::create_dir_all(cfg.parent().unwrap())?;
        fs::write(
            &cfg,
            "\u{feff}[Logging.Console]\r\nEnabled=true\r\n[Other]\r\nEnabled=true\r\n",
        )?;
        configure(&p)?;
        configure(&p)?;
        let text = fs::read_to_string(cfg)?;
        assert!(text.contains("[Logging.Console]\nEnabled = false\n[Other]\nEnabled=true"));
        assert_eq!(text.matches("[Logging.Disk]").count(), 1);
        assert!(text.contains("InstantFlushing = true"));
        let session = Session::begin(&p)?;
        let before = read(&p, &json!({}))?;
        assert!(s(&before["startup"]).contains("Preparing"));
        session.error("Simulated launch failure");
        assert!(s(&read(&p, &json!({}))?["startup"]).contains("Simulated launch failure"));
        fs::remove_file(session.0.with_extension("start"))?;
        fs::remove_file(session.0)?;
        fs::write(dir.join("1.log"), "expired")?;
        let id = now();
        fs::write(dir.join(format!("{id}.live")), "")?;
        fs::write(p.join(OUTPUT), "[Warning: Demo] example\n")?;
        let data = read(&p, &json!({}))?;
        assert_eq!(data["sessions"], json!([id.to_string()]));
        clean(&p)?;
        assert!(!dir.join("1.log").exists());
        archive(&p)?;
        assert_eq!(read(&p, &json!({}))?, data);
        fs::write(dir.join(format!("{id}.log")), "line\n".repeat(50000))?;
        let page = read(&p, &json!({}))?;
        assert_eq!(read(&p, &json!({"end":page["start"]}))?["start"], 0);
        fs::remove_dir_all(p)?;
        Ok(())
    }
}
