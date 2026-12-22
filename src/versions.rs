//! Explicit, opt-in version switching. The normal signed updater stays separate.
use super::*;
use sha2::{Digest, Sha256};
use std::process::Stdio;
const API: &str = "https://api.github.com/repos/ReddoMC/EmberMods-Releases";
const UPGRADE_CODE: &str = "{8CE05628-2B37-4E2F-91D1-856F79704DB2}";
#[derive(serde::Deserialize)]
struct Asset { id: u64, name: String, digest: Option<String> }
#[derive(serde::Deserialize)]
struct Release { tag_name: String, draft: bool, prerelease: bool, assets: Vec<Asset> }
fn valid_tag(tag: &str) -> bool {
    !tag.is_empty() && tag.len() < 100 && tag.bytes().all(|c| c.is_ascii_alphanumeric() || b".-_+".contains(&c))
}
fn numeric(tag: &str) -> Option<[u32;3]> {
    let mut parts = tag.trim_start_matches('v').split(['-', '+']).next()?.split('.');
    let nums = [parts.next()?.parse().ok()?, parts.next()?.parse().ok()?, parts.next()?.parse().ok()?];
    parts.next().is_none().then_some(nums)
}
fn legacy(tag: &str) -> bool { matches!(numeric(tag),Some([0,1..=5,0])) }
fn checksum(asset: &Asset) -> Option<&str> {
    let hash = asset.digest.as_deref()?.strip_prefix("sha256:")?;
    (hash.len()==64 && hash.bytes().all(|b| b.is_ascii_hexdigit())).then_some(hash)
}
fn installer(release: &Release) -> Option<&Asset> {
    let mut assets = release.assets.iter().filter(|a| a.name.to_ascii_lowercase().ends_with(if legacy(&release.tag_name) { ".zip" } else { ".msi" }) && checksum(a).is_some());
    let first = assets.next()?;
    assets.next().is_none().then_some(first)
}
pub fn require_enabled(root: &Path) -> Result<()> {
    let data: V = serde_json::from_slice(&fs::read(root.join("library.json"))?)?;
    ensure!(data["preferences"]["developerMode"] == true, "Enable developer mode first");
    Ok(())
}
pub fn set_enabled(root: &Path, enabled: bool) -> Result<V> {
    let _guard = LOCK.lock().unwrap();
    let path = root.join("library.json");
    let mut data: V = if path.exists() { serde_json::from_slice(&fs::read(&path)?)? } else { json!({}) };
    if !data["preferences"].is_object() { data["preferences"] = json!({}); }
    data["preferences"]["developerMode"] = json!(enabled);
    save(&path, &serde_json::to_vec_pretty(&data)?)?;
    Ok(json!(true))
}
fn valid_token(token: &str) -> bool {
    token.len()<=16384 && token.bytes().all(|b| b.is_ascii_alphanumeric() || b"-._~+/=".contains(&b))
}
// Credentials use stdin rather than command-line arguments and are never saved.
fn request(route: &str, token: &str, destination: Option<&Path>) -> Result<Vec<u8>> {
    ensure!(valid_token(token), "Invalid GitHub token");
    let mut cmd = update::curl()?;
    cmd.args(["--max-time", if destination.is_some() { "180" } else { "30" }, "--max-filesize", if destination.is_some() { "268435456" } else { "8388608" }, "-H", "User-Agent: EmberMods-version-switcher", "-H", "X-GitHub-Api-Version: 2022-11-28", "-H", if destination.is_some() { "Accept: application/octet-stream" } else { "Accept: application/vnd.github+json" }]);
    if !token.is_empty() { cmd.args(["--header", "@-"]).stdin(Stdio::piped()); }
    if let Some(path) = destination { cmd.arg("-o").arg(path); }
    let mut child = cmd.arg(format!("{API}/{route}")).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
    if !token.is_empty() { child.stdin.take().context("Missing credential pipe")?.write_all(format!("Authorization: Bearer {token}\n").as_bytes())?; }
    let out = child.wait_with_output()?;
    ensure!(out.status.success(), "GitHub request failed. Check your connection, API rate limit and token repository permissions.");
    Ok(out.stdout)
}
fn releases(token: &str) -> Result<Vec<Release>> {
    let mut releases = Vec::new();
    for page in 1..=20 {
        let batch: Vec<Release> = serde_json::from_slice(&request(&format!("releases?per_page=100&page={page}"), token, None)?)?;
        let end = batch.len() < 100;
        releases.extend(batch.into_iter().filter(|r| valid_tag(&r.tag_name)));
        if end { break }
    }
    releases.sort_by(|a,b| numeric(&b.tag_name).cmp(&numeric(&a.tag_name)).then_with(|| a.draft.cmp(&b.draft)).then_with(|| a.prerelease.cmp(&b.prerelease)).then_with(|| b.tag_name.cmp(&a.tag_name)));
    Ok(releases)
}
pub fn list(token: &str) -> Result<V> {
    Ok(json!(releases(token)?.iter().map(|r| json!({"tag":r.tag_name,"draft":r.draft,"beta":r.prerelease,"legacy":legacy(&r.tag_name),"current":r.tag_name.trim_start_matches('v')==env!("CARGO_PKG_VERSION"),"installable":installer(r).is_some()})).collect::<Vec<_>>()))
}
pub fn install(root: &Path, tag: &str, token: &str) -> Result<V> {
    ensure!(valid_tag(tag), "Invalid release tag");
    // Fetch again so credentials, asset identity and checksum are current.
    let available = releases(token)?;
    let release = available.iter().find(|r| r.tag_name == tag).context("Release is no longer available. Refresh versions and check your draft access.")?;
    ensure!(release.tag_name == tag, "Release changed. Refresh versions.");
    if legacy(tag) { return launch_legacy(root, release, token); }
    let asset = installer(release).context("This release needs one Windows MSI installer with a GitHub SHA256 digest")?;
    let parent = root.join("Updates"); fs::create_dir_all(&parent)?;
    let dir = parent.join(format!("switch-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_nanos()));
    fs::create_dir(&dir)?;
    let path = dir.join("EmberMods.msi");
    // Keep an original installer for recovery if the selected install fails.
    if let Some(current) = available.iter().find(|r| r.tag_name.trim_start_matches('v') == env!("CARGO_PKG_VERSION")) {
        if let Some(previous) = installer(current) {
            let rollback = dir.join("rollback.msi");
            request(&format!("releases/assets/{}",previous.id),token,Some(&rollback))?;
            let hash = format!("{:x}",Sha256::digest(fs::read(&rollback)?));
            ensure!(hash.eq_ignore_ascii_case(checksum(previous).unwrap()), "Recovery installer checksum mismatch. Nothing was run.");
        }
    }
    request(&format!("releases/assets/{}",asset.id), token, Some(&path))?;
    use std::os::windows::fs::OpenOptionsExt;
    let mut file = fs::OpenOptions::new().read(true).share_mode(1).open(&path)?;
    let mut hash = Sha256::new();std::io::copy(&mut file,&mut hash)?;
    ensure!(format!("{:x}",hash.finalize()).eq_ignore_ascii_case(checksum(asset).unwrap()), "Installer checksum mismatch. Nothing was run.");
    let backup = dir.join("SettingsBackup");fs::create_dir(&backup)?;
    { let _guard = LOCK.lock().unwrap();
      for name in ["library.json","playtime.json"] { let src = root.join(name);if src.exists() { fs::copy(src,backup.join(name))?; } }
    }
    // A standalone helper survives the app closing, and permits MSI downgrades.
    // No credentials are passed to or written into this script.
    let script = dir.join("switch.ps1");
    fs::write(&script, include_str!("version-switch.ps1").replace("__PID__",&std::process::id().to_string()).replace("__UPGRADE_CODE__",UPGRADE_CODE))?;
    Command::new(PathBuf::from(env::var("SystemRoot")?).join("System32/WindowsPowerShell/v1.0/powershell.exe"))
        .creation_flags(0x08000000).args(["-NoProfile","-NonInteractive","-ExecutionPolicy","Bypass","-File"]).arg(script).spawn().context("Could not start version switch")?;
    Ok(json!(true))
}
fn launch_legacy(root: &Path, release: &Release, token: &str) -> Result<V> {
    let asset = installer(release).context("This legacy build needs one portable ZIP with a GitHub checksum")?;
    let base = root.join("Legacy").join(&release.tag_name);
    fs::create_dir_all(&base)?;
    let dir = base.join(format!("app-{}",std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_nanos()));
    fs::create_dir(&dir)?;
    let archive = dir.join("download.zip");
    request(&format!("releases/assets/{}",asset.id),token,Some(&archive))?;
    let bytes = fs::read(&archive)?;
    ensure!(format!("{:x}",Sha256::digest(&bytes)).eq_ignore_ascii_case(checksum(asset).unwrap()), "Legacy archive checksum mismatch. Nothing was run.");
    extract_legacy(bytes,&dir)?;
    let data = base.join("Data");fs::create_dir_all(&data)?;
    Command::new(dir.join("EmberMods.exe")).current_dir(&dir).env("LOCALAPPDATA",&data).spawn().context("Could not open the legacy app")?;
    let _ = fs::remove_file(archive);
    Ok(json!({"legacy":true}))
}
fn extract_legacy(bytes: Vec<u8>, dir: &Path) -> Result<()> {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes))?;
    ensure!(zip.len()<=20,"Too many files in legacy archive");
    let mut total=0;
    for i in 0..zip.len() {
        let mut file=zip.by_index(i)?;
        ensure!(["EmberMods.exe","WebView2Loader.dll","README.txt","LICENSE-catalog.txt","Poppins-LICENSE.txt"].contains(&file.name()), "Unexpected legacy archive file");
        ensure!(file.size()<=(128<<20)-total,"Legacy archive is too large");total+=file.size();
        ensure!(file.unix_mode().is_none_or(|m| m & 0o170000 != 0o120000),"Legacy archive contains a symlink");
        let mut out=fs::OpenOptions::new().write(true).create_new(true).open(dir.join(file.name()))?;
        std::io::copy(&mut file,&mut out)?;
    }
    let mut exe=fs::File::open(dir.join("EmberMods.exe")).context("Legacy executable is missing")?;
    let mut magic=[0;2];exe.read_exact(&mut magic)?;ensure!(&magic==b"MZ","Legacy executable is invalid");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn legacy_zip_cannot_write_outside_its_directory() -> Result<()> {
        let root = super::super::tests::scratch();
        let archive = |name: &str| -> Vec<u8> {
            let mut writer=zip::ZipWriter::new(Cursor::new(Vec::new()));
            writer.start_file(name,zip::write::SimpleFileOptions::default()).unwrap();
            writer.write_all(b"MZexample").unwrap();writer.finish().unwrap().into_inner()
        };
        assert!(extract_legacy(archive("../escape.exe"),&root).is_err());
        assert!(extract_legacy(archive("EmberMods.exe"),&root).is_ok());
        assert_eq!(fs::read(root.join("EmberMods.exe"))?,b"MZexample");
        fs::remove_dir_all(root)?;Ok(())
    }
    #[test] fn accepts_bearer_formats_without_header_injection() {
        assert!(valid_token("ghp_example"));assert!(valid_token(&format!("ghs_{}.payload.signature","a".repeat(900))));
        assert!(valid_token("abc+/~.def=="));assert!(valid_token(""));
        assert!(!valid_token("x\r\nInjected: yes"));assert!(!valid_token("x y"));assert!(!valid_token(&"a".repeat(16385)));
    }
    #[test] fn release_labels_and_asset_selection() {
        assert!(legacy("v0.5.0"));assert!(!legacy("v0.6.0"));assert!(!legacy("v0.6.1"));assert!(!legacy("v1.1.0-beta.2"));
        assert!(valid_tag("v1.2.0-beta.1"));assert!(!valid_tag("../bad"));assert!(!valid_tag("x?token=foo"));
        let mut r: Release=serde_json::from_value(json!({"tag_name":"v1.1.0-beta.1","draft":true,"prerelease":true,"assets":[{"id":1,"name":"EmberMods.msi","digest":format!("sha256:{}","a".repeat(64))}]})).unwrap();
        assert_eq!(installer(&r).unwrap().id,1);
        r.assets[0].digest=None;assert!(installer(&r).is_none());
        r.assets[0].digest=Some("sha256:bad".into());assert!(installer(&r).is_none());
    }
}
