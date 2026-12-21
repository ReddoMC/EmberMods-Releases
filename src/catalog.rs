use super::*;
use serde::Deserialize;
use sha2::{Digest, Sha256};
#[derive(Deserialize)]
struct Listing {
    full_name: String,
    name: String,
    owner: String,
    package_url: String,
    date_updated: String,
    #[serde(default)]
    categories: Vec<String>,
    #[serde(default)]
    rating_score: u64,
    #[serde(default)]
    has_nsfw_content: bool,
    #[serde(default)]
    is_deprecated: bool,
    versions: Vec<Release>,
}
#[derive(Deserialize)]
struct Release {
    version_number: String,
    dependencies: Vec<String>,
    file_size: u64,
    date_created: String,
    downloads: u64,
    description: String,
    icon: String,
    is_active: bool,
}
impl Release {
    fn details(&self) -> V {
        json!([
            self.version_number,
            self.dependencies,
            self.file_size,
            self.date_created,
            self.downloads,
            self.description
        ])
    }
}
fn decode(data: &[u8]) -> Result<Vec<Listing>> {
    if data.starts_with(&[31, 139]) {
        let stream = flate2::read::GzDecoder::new(data).take(256 << 20);
        Ok(serde_json::from_reader(std::io::BufReader::with_capacity(
            65536, stream,
        ))?)
    } else {
        Ok(serde_json::from_slice(data)?)
    }
}
fn summarize(list: Vec<Listing>) -> V {
    V::Array(list.into_iter().filter_map(|p|{
 if p.has_nsfw_content||p.is_deprecated{return None}
 let mut active=p.versions.iter().filter(|v|v.is_active);
 let v=active.next()?;
 Some(json!({"key":p.full_name,"name":p.name,"owner":p.owner,"description":v.description,"icon":v.icon,"url":p.package_url,"updated":p.date_updated,"categories":p.categories,"rating":p.rating_score,"downloads":p.versions.iter().map(|x|x.downloads).sum::<u64>(),"versions":[[v.version_number,v.dependencies,v.file_size,v.date_created,v.downloads]],"history":active.next().is_some()}))
 }).collect())
}
pub fn query(root: &Path, url: &str, key: Option<&str>) -> Result<V> {
    ensure!(
        url.starts_with("https://ccdn.thunderstore.io/live/blob-storage/")
            || url.starts_with("https://gcdn.thunderstore.io/live/blob-storage/")
            || url.starts_with("https://thunderstore.io/live/blob-storage/"),
        "Invalid Thunderstore index"
    );
    let dir = root.join("CatalogCache");
    let file = dir.join(format!("{:x}.blob", Sha256::digest(url.as_bytes())));
    let load = || -> Result<Vec<Listing>> {
        if file.is_file()
            && let Ok(raw) = fs::read(&file)
            && let Ok(list) = decode(&raw)
        {
            return Ok(list);
        }
        let raw = fetch(url)?;
        let list = decode(&raw)?;
        if fs::create_dir_all(&dir).is_ok() {
            let _guard = LOCK.lock().unwrap();
            let _ = save(&file, &raw);
        }
        Ok(list)
    };
    let list = load()?;
    if let Some(key) = key {
        let p = list
            .into_iter()
            .find(|x| x.full_name == key)
            .context("Release history unavailable")?;
        return Ok(V::Array(
            p.versions
                .iter()
                .filter(|v| v.is_active)
                .map(Release::details)
                .collect(),
        ));
    }
    Ok(summarize(list))
}
pub fn trim(root: &Path) {
    if let Ok(files) = fs::read_dir(root.join("CatalogCache")) {
        let mut files = files
            .flatten()
            .filter(|f| f.path().extension().is_some_and(|x| x == "blob"))
            .filter_map(|f| {
                let meta = f.metadata().ok()?;
                Some((meta.modified().ok()?, meta.len(), f.path()))
            })
            .collect::<Vec<_>>();
        files.sort_unstable_by(|a, b| b.0.cmp(&a.0));
        let mut total = 0;
        for (modified, size, path) in files {
            total += size;
            if total > 128 << 20 || modified.elapsed().is_ok_and(|age| age.as_secs() > 604800) {
                let _ = fs::remove_file(path);
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires local Thunderstore sample"]
    fn size_comparison() -> Result<()> {
        let raw = fs::read(".dependencies/chunk")?;
        let list = decode(&raw)?;
        let mut old = vec![];
        for p in list
            .iter()
            .filter(|p| !p.is_deprecated && !p.has_nsfw_content)
        {
            if !p.versions.iter().any(|v| v.is_active) {
                continue;
            }
            old.push(
                p.versions
                    .iter()
                    .filter(|v| v.is_active)
                    .map(Release::details)
                    .collect::<Vec<_>>(),
            )
        }
        let summary = summarize(list);
        assert_eq!(old.len(), summary.as_array().unwrap().len());
        let new = summary
            .as_array()
            .unwrap()
            .iter()
            .map(|p| &p["versions"])
            .collect::<Vec<_>>();
        let sizes = (
            serde_json::to_vec(&old)?.len(),
            serde_json::to_vec(&new)?.len(),
        );
        println!(
            "{} packages: version metadata {} -> {} bytes",
            old.len(),
            sizes.0,
            sizes.1
        );
        assert!(sizes.1 < sizes.0);
        Ok(())
    }
}
