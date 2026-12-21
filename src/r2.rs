use super::*;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use std::process::Stdio;

pub fn root(g: &V) -> &'static str {
    let dir = loaders::config(s(&g["loader"]));
    if dir == "BepInEx/config" {
        "config"
    } else {
        dir
    }
}
pub fn encode(profile: &V) -> Result<Vec<u8>> {
    let mut mods = vec![];
    for m in profile["mods"].as_array().context("Missing mods")? {
        let (owner, name, v) = package(s(&m["full"]))?;
        let nums = v
            .split('.')
            .map(|x| x.parse::<u32>())
            .collect::<std::result::Result<Vec<_>, _>>()?;
        ensure!(nums.len() == 3, "Invalid version {v}");
        mods.push(json!({"name":format!("{owner}-{name}"),"version":{"major":nums[0],"minor":nums[1],"patch":nums[2]},"enabled":m["enabled"]}));
    }
    Ok(
        serde_yaml_ng::to_string(&json!({"profileName":profile["profile"],"mods":mods}))?
            .into_bytes(),
    )
}
pub fn decode(bytes: &[u8], g: &V) -> Result<V> {
    let content: V = serde_yaml_ng::from_slice(bytes).context("Invalid export.r2x YAML")?;
    let name = content["profileName"]
        .as_str()
        .context("Missing r2modman profile name")?;
    let entries = content["mods"]
        .as_array()
        .context("Missing r2modman mods")?;
    ensure!(entries.len() <= 2048, "Too many packages");
    let mut mods = vec![];
    for item in entries {
        let number = |field: &str| -> Result<u32> {
            let n = &item["version"][field];
            Ok(n.as_u64()
                .and_then(|v| u32::try_from(v).ok())
                .or_else(|| s(n).parse().ok())
                .context("Invalid profile version")?)
        };
        let full = format!(
            "{}-{}.{}.{}",
            s(&item["name"]),
            number("major")?,
            number("minor")?,
            number("patch")?
        );
        package(&full)?;
        mods.push(json!({"full":full,"enabled":item.get("enabled").unwrap_or(&V::Bool(true))}))
    }
    Ok(json!({"format":"EmberMods/1","profile":name,"game":g["url"],"title":g["name"],"mods":mods}))
}
fn valid_code(key: &str) -> bool {
    key.len() == 36
        && key.bytes().enumerate().all(|(i, c)| {
            if [8, 13, 18, 23].contains(&i) {
                c == b'-'
            } else {
                c.is_ascii_hexdigit()
            }
        })
}
fn payload(archive: &[u8]) -> String {
    format!("#r2modman\n{}", STANDARD.encode(archive))
}
fn unwrap_payload(text: &str) -> Result<Vec<u8>> {
    ensure!(text.len() < 28 * 1024 * 1024, "Profile too large");
    let data = text
        .trim()
        .strip_prefix("#r2modman")
        .context("Thunderstore returned an invalid profile")?;
    Ok(STANDARD.decode(data.split_ascii_whitespace().collect::<String>())?)
}
pub fn get(key: &str) -> Result<Vec<u8>> {
    ensure!(valid_code(key), "Paste a complete r2modman profile code.");
    let response = fetch(&format!(
        "https://thunderstore.io/api/experimental/legacyprofile/get/{key}/"
    ))
    .context("Could not retrieve the code. Check for typos or an expired code.")?;
    unwrap_payload(std::str::from_utf8(&response)?)
}
pub fn publish(bytes: &[u8]) -> Result<V> {
    let mut child = Command::new(PathBuf::from(env::var("SystemRoot")?).join("System32/curl.exe"))
        .creation_flags(0x08000000)
        .args([
            "-q",
            "--proto",
            "=https",
            "-fsS",
            "--max-time",
            "60",
            "--max-filesize",
            "65536",
            "-H",
            "Content-Type: application/octet-stream",
            "--data-binary",
            "@-",
            "https://thunderstore.io/api/experimental/legacyprofile/create/",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let write = child
        .stdin
        .take()
        .context("Missing upload stream")?
        .write_all(payload(bytes).as_bytes());
    let response = child.wait_with_output()?;
    ensure!(
        response.status.success(),
        "Thunderstore upload failed. {} Try exporting an .r2z file instead.",
        String::from_utf8_lossy(&response.stderr)
    );
    write?;
    let result: V = serde_json::from_slice(&response.stdout)?;
    ensure!(
        valid_code(s(&result["key"])),
        "No valid code in Thunderstore response"
    );
    Ok(result["key"].clone())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reference_payload() -> Result<()> {
        assert_eq!(unwrap_payload("#r2modman\nUEsDBA==")?, b"PK\x03\x04");
        assert_eq!(payload(b"PK\x03\x04"), "#r2modman\nUEsDBA==");
        assert!(valid_code("019a20b3-908e-7d25-9dda-e893c605456b"));
        assert!(!valid_code("../"));
        let manifest=decode(b"profileName: Friends\nmods:\n  - name: Example-Mod\n    version:\n      major: 2\n      minor: 3\n      patch: 4\n    enabled: false\n",&V::Null)?;
        assert_eq!(manifest["mods"][0]["full"], "Example-Mod-2.3.4");
        assert_eq!(manifest["mods"][0]["enabled"], false);
        assert_eq!(decode(&encode(&manifest)?, &V::Null)?, manifest);
        Ok(())
    }
}
