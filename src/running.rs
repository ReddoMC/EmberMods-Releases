use super::*;
use std::ffi::c_void;
type Handle = *mut c_void;
#[link(name = "kernel32")]
unsafe extern "system" {
    fn K32EnumProcesses(ids: *mut u32, bytes: u32, used: *mut u32) -> i32;
    fn OpenProcess(access: u32, inherit: i32, id: u32) -> Handle;
    fn QueryFullProcessImageNameW(
        process: Handle,
        flags: u32,
        path: *mut u16,
        size: *mut u32,
    ) -> i32;
    fn GetProcessTimes(
        process: Handle,
        start: *mut u64,
        end: *mut u64,
        kernel: *mut u64,
        user: *mut u64,
    ) -> i32;
    fn CloseHandle(handle: Handle) -> i32;
}
#[link(name = "user32")]
unsafe extern "system" {
    fn EnumWindows(callback: unsafe extern "system" fn(Handle, isize) -> i32, param: isize) -> i32;
    fn GetWindowThreadProcessId(window: Handle, pid: *mut u32) -> u32;
    fn IsWindowVisible(window: Handle) -> i32;
    fn PostMessageW(window: Handle, message: u32, w: usize, l: isize) -> i32;
}
fn identity(pid: u32) -> Option<(String, String)> {
    let mut buf = [0u16; 32768];
    let mut len = buf.len() as u32;
    let (mut start, mut end, mut kernel, mut user) = (0, 0, 0, 0);
    // Limited query access only. Bind approval to both process ID and creation time.
    unsafe {
        let h = OpenProcess(0x1000, 0, pid);
        if h.is_null() {
            return None;
        }
        let ok = QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut len) != 0
            && GetProcessTimes(h, &mut start, &mut end, &mut kernel, &mut user) != 0;
        CloseHandle(h);
        ok.then(|| {
            (
                String::from_utf16_lossy(&buf[..len as usize]),
                format!("{pid}-{start}"),
            )
        })
    }
}
fn matching(g: &V, dir: &Path) -> Result<Vec<(u32, String)>> {
    let mut ids = vec![0u32; 4096];
    let mut used = 0;
    loop {
        let bytes = (ids.len() * 4) as u32;
        ensure!(
            unsafe { K32EnumProcesses(ids.as_mut_ptr(), bytes, &mut used) } != 0,
            "Windows could not list running games"
        );
        if used < bytes {
            break;
        }
        ids.resize(ids.len() * 2, 0)
    }
    let root = fs::canonicalize(dir)?
        .to_string_lossy()
        .trim_start_matches(r"\\?\")
        .to_lowercase();
    let prefix = format!("{}\\", root.trim_end_matches('\\'));
    let mut result = vec![];
    for pid in ids.into_iter().take(used as usize / 4) {
        let Some((path, token)) = identity(pid) else {
            continue;
        };
        let lower = path.to_lowercase();
        let Some(relative) = lower.strip_prefix(&prefix) else {
            continue;
        };
        let name = relative.rsplit('\\').next().unwrap();
        let listed = g["exe"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| name.eq_ignore_ascii_case(s(e)));
        let shipping = g["loader"] == "shimloader"
            && relative.starts_with(&format!(
                "{}\\binaries\\win64\\",
                s(&g["data"]).to_lowercase()
            ))
            && name.ends_with("-shipping.exe");
        if listed || shipping {
            result.push((pid, token))
        }
    }
    Ok(result)
}
unsafe extern "system" fn window(hwnd: Handle, param: isize) -> i32 {
    let mut pid = 0;
    unsafe {
        let request = &mut *(param as *mut (u32, bool));
        GetWindowThreadProcessId(hwnd, &mut pid);
        if request.0 == pid && IsWindowVisible(hwnd) != 0 && PostMessageW(hwnd, 0x10, 0, 0) != 0 {
            request.1 = true;
            return 0;
        }
    }
    1
}
pub fn tokens(g: &V, dir: &Path) -> Result<Vec<String>> {
    Ok(matching(g, dir)?.into_iter().map(|(_, token)| token).collect())
}

pub fn guard(g: &V, dir: &Path, op: &str, input: &V) -> Result<Option<V>> {
    let running = matching(g, dir)?;
    if op == "running" {
        return Ok(Some(json!(
            running.iter().map(|x| &x.1).collect::<Vec<_>>()
        )));
    }
    if op == "closeGame" {
        for (pid, key) in running {
            ensure!(
                input["tokens"]
                    .as_array()
                    .is_some_and(|tokens| tokens.iter().any(|x| x == &key)),
                "Game session changed. Try again."
            );
            if !identity(pid).is_some_and(|(_, token)| token == key) {
                continue;
            }
            let mut req = (pid, false);
            unsafe {
                EnumWindows(window, (&mut req as *mut (u32, bool)) as isize);
            }
            ensure!(
                req.1,
                "No visible game window. Exit the game manually to continue."
            );
        }
        return Ok(Some(json!(true)));
    }
    ensure!(
        running.is_empty(),
        "The game is still running. Save and exit before continuing."
    );
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tokens_match_the_game_executable_and_creation_time() -> Result<()> {
        let exe = std::env::current_exe()?;
        let dir = exe.parent().unwrap();
        let game = json!({"exe":[exe.file_name().unwrap().to_string_lossy()],"loader":"none"});
        let found = tokens(&game, dir)?;
        let (_, own_token) = identity(std::process::id()).context("Cannot identify test process")?;
        assert!(found.contains(&own_token));
        assert!(tokens(&json!({"exe":["not-a-running-game.exe"],"loader":"none"}), dir)?.is_empty());
        Ok(())
    }
}
