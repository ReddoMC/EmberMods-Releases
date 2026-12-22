use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use ed25519_dalek::{Signature, VerifyingKey};
use sha2::{Digest, Sha256};
use std::os::windows::fs::OpenOptionsExt;
const REPO: &str = "https://github.com/ReddoMC/EmberMods-Releases/releases";
const VERSION: &str = env!("CARGO_PKG_VERSION");
const KEY: &[u8; 32] = include_bytes!("update-public.bin");
#[derive(serde::Deserialize)]
struct Release {
    version: String,
    sha256: String,
    signature: String,
}
fn version(v: &str) -> Result<[u16; 3]> {
    let mut nums = [0; 3];
    let mut parts = v.split('.');
    for n in &mut nums {
        let word = parts.next().context("Incomplete version")?;
        *n = word.parse()?;
        ensure!(word == n.to_string(), "Invalid version");
    }
    ensure!(parts.next().is_none(), "Invalid version");
    Ok(nums)
}
impl Release {
    fn verify(&self, key: &[u8; 32]) -> Result<()> {
        version(&self.version)?;
        ensure!(
            self.sha256.len() == 64 && self.sha256.bytes().all(|b| b.is_ascii_hexdigit()),
            "Invalid checksum"
        );
        let signed = format!("EmberMods/windows-x64\n{}\n{}", self.version, self.sha256);
        let sig = Signature::from_slice(&STANDARD.decode(&self.signature)?)?;
        VerifyingKey::from_bytes(key)?
            .verify_strict(signed.as_bytes(), &sig)
            .context("Release signature verification failed")
    }
    fn newer(&self) -> Result<bool> {
        Ok(version(&self.version)? > version(VERSION)?)
    }
    fn name(&self) -> String {
        format!("EmberMods-Setup-{}-x64.msi", self.version)
    }
}
pub(super) fn curl() -> Result<Command> {
    let mut cmd = Command::new(PathBuf::from(env::var("SystemRoot")?).join("System32/curl.exe"));
    cmd.creation_flags(0x08000000).args([
        "-q",
        "--proto",
        "=https",
        "--proto-redir",
        "=https",
        "-fsSL",
        "--connect-timeout",
        "10",
        "--max-redirs",
        "6",
    ]);
    Ok(cmd)
}
fn latest() -> Result<Release> {
    let out = curl()?
        .args([
            "--max-time",
            "25",
            "--max-filesize",
            "4096",
            "-H",
            "Cache-Control: no-cache",
        ])
        .arg(format!("{REPO}/latest/download/update.json"))
        .output()?;
    ensure!(
        out.status.success() && out.stdout.len() <= 4096,
        "Cannot reach GitHub Releases. Try again later."
    );
    let release: Release = serde_json::from_slice(&out.stdout)?;
    release.verify(KEY)?;
    Ok(release)
}
pub fn check() -> Result<V> {
    let release = latest()?;
    Ok(json!({"current":VERSION,"available":release.newer()?,"version":release.version}))
}
fn validate_installer(release: &Release, path: &Path) -> Result<fs::File> {
    let mut file = fs::OpenOptions::new().read(true).share_mode(1).open(path)?;
    let mut hash = Sha256::new();
    std::io::copy(&mut file, &mut hash)?;
    ensure!(
        format!("{:x}", hash.finalize()) == release.sha256,
        "Installer verification failed. Nothing was run."
    );
    Ok(file)
}
pub fn install(root: &Path, requested: &str) -> Result<V> {
    let release = latest()?;
    ensure!(
        release.newer()? && requested == release.version,
        "Release changed. Check for updates again."
    );
    let parent = root.join("Updates");
    fs::create_dir_all(&parent)?;
    let dir = parent.join(format!(
        "{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos()
    ));
    fs::create_dir(&dir)?;
    let path = dir.join(release.name());
    let result = (|| -> Result<()> {
        let out = curl()?
            .args(["--max-time", "180", "--max-filesize", "134217728", "-o"])
            .arg(&path)
            .arg(format!(
                "{REPO}/download/v{}/{}",
                release.version,
                release.name()
            ))
            .output()?;
        ensure!(
            out.status.success(),
            "Could not download the update. Try again later."
        );
        let _lock = validate_installer(&release, &path)?;
        Command::new(PathBuf::from(env::var("SystemRoot")?).join("System32/msiexec.exe"))
            .arg("/i")
            .arg(&path)
            .args(["/passive", "/norestart", "/L*v"])
            .arg(dir.join("install.log"))
            .spawn()
            .context("Could not start Windows Installer")?;
        Ok(())
    })();
    if let Err(e) = result {
        let _ = fs::remove_file(&path);
        return Err(e);
    }
    Ok(json!(true))
}
#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};
    #[test]
    fn rejects_changes_and_invalid_versions() -> Result<()> {
        let key = SigningKey::from_bytes(&[7; 32]);
        let mut r = Release {
            version: "1.10.0".into(),
            sha256: "a".repeat(64),
            signature: String::new(),
        };
        r.signature = STANDARD.encode(
            key.sign(format!("EmberMods/windows-x64\n1.10.0\n{}", r.sha256).as_bytes())
                .to_bytes(),
        );
        let public = key.verifying_key().to_bytes();
        r.verify(&public)?;
        assert!(r.verify(KEY).is_err());
        r.version = "1.11.0".into();
        assert!(r.verify(&public).is_err());
        r.version = "1.10.0".into();
        r.sha256 = "b".repeat(64);
        assert!(r.verify(&public).is_err());
        assert!(version("1.10.0")? > version("1.9.9")?);
        assert!(version("../../evil").is_err());
        Ok(())
    }
}
