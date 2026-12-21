//! File association requests are queued locally and reviewed in the existing
//! instance. Opening a pack never commits an import or starts a game.
use super::*;
use std::hash::{Hash, Hasher};

pub struct Instance(*mut std::ffi::c_void);
#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateMutexW(
        attributes: *const std::ffi::c_void,
        owner: i32,
        name: *const u16,
    ) -> *mut std::ffi::c_void;
    fn GetLastError() -> u32;
    fn CloseHandle(handle: *mut std::ffi::c_void) -> i32;
}
impl Instance {
    pub fn acquire(root: &Path) -> Result<Option<Self>> {
        let mut hash = std::hash::DefaultHasher::new();
        root.to_string_lossy().to_lowercase().hash(&mut hash);
        let name: Vec<u16> = format!("Local\\EmberMods-{:x}", hash.finish())
            .encode_utf16()
            .chain([0])
            .collect();
        let handle = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
        ensure!(!handle.is_null(), "Could not create application instance");
        if unsafe { GetLastError() } == 183 {
            unsafe {
                CloseHandle(handle);
            }
            return Ok(None);
        }
        Ok(Some(Self(handle)))
    }
}
impl Drop for Instance {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}
fn valid_path(path: &Path) -> Result<()> {
    ensure!(
        path.extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("emberpack")),
        "Choose an .emberpack file"
    );
    let metadata = fs::metadata(path)?;
    ensure!(
        metadata.is_file() && metadata.len() <= 20 * 1024 * 1024,
        "Profile archive is too large or unavailable"
    );
    Ok(())
}
pub fn enqueue(root: &Path) -> Result<()> {
    let paths: Vec<_> = env::args_os()
        .skip(1)
        .filter(|arg| !arg.to_string_lossy().starts_with("--"))
        .collect();
    if paths.is_empty() {
        return Ok(());
    }
    ensure!(paths.len() == 1, "Open one .emberpack file at a time");
    let path = PathBuf::from(&paths[0]).canonicalize()?;
    valid_path(&path)?;
    let dir = root.join("OpenRequests");
    fs::create_dir_all(&dir)?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_nanos();
    fs::write(
        dir.join(format!("{stamp}-{}.json", std::process::id())),
        serde_json::to_vec(&path)?,
    )?;
    Ok(())
}
pub fn next(root: &Path, games: &V) -> Result<V> {
    let _guard = LOCK.lock().unwrap();
    let dir = root.join("OpenRequests");
    if !dir.exists() {
        return Ok(V::Null);
    }
    let mut files: Vec<_> = fs::read_dir(dir)?.collect::<std::io::Result<Vec<_>>>()?;
    files.retain(|entry| entry.file_name().to_string_lossy().ends_with(".json"));
    files.sort_by_key(|entry| entry.file_name());
    let Some(entry) = files.first() else {
        return Ok(V::Null);
    };
    let bytes = fs::read(entry.path())?;
    fs::remove_file(entry.path())?;
    ensure!(bytes.len() <= 32768, "Invalid file-open request");
    let path: PathBuf = serde_json::from_slice(&bytes)?;
    valid_path(&path)?;
    let bytes = fs::read(&path)?;
    let mut zip = zip::ZipArchive::new(Cursor::new(&bytes))?;
    let mut metadata = String::new();
    zip.by_name("profile.json")?
        .take(1024 * 1024)
        .read_to_string(&mut metadata)?;
    let metadata: V = serde_json::from_str(&metadata)?;
    let game = games
        .as_array()
        .context("Game catalog unavailable")?
        .iter()
        .find(|game| game["url"] == metadata["game"] && game["name"] == metadata["title"])
        .context("This pack's game is not supported")?;
    drop(zip);
    let preview = profiles::preview_bytes(bytes, game)?;
    Ok(json!({"id":game["id"],"preview":preview}))
}
