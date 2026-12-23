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
    Ok(matching(g, dir)?
        .into_iter()
        .map(|(_, token)| token)
        .collect())
}

// Read-only live state for either launch mode; standard play is never added to
// the modded playtime tracker. Once known, the UI pins the installation path.
pub fn status(root: &Path, g: &V, folder: &str) -> Result<V> {
    let preferred = if folder.is_empty() {
        let state: V = if root.join("library.json").is_file() {
            serde_json::from_slice(&fs::read(root.join("library.json"))?)?
        } else {
            json!({})
        };
        s(&state[g["id"].to_string()]["folder"]).to_owned()
    } else {
        folder.to_owned()
    };
    let dir = if preferred.is_empty() {
        detected_folder(g)
    } else {
        Some(PathBuf::from(preferred))
    };
    let Some(dir) = dir.filter(|d| d.is_dir()) else {
        return Ok(json!({"folder":"","tokens":[]}));
    };
    let mut game = g.clone();
    if let Some(exe) = epic::executable(g, &dir)
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
    {
        let list = game["exe"]
            .as_array_mut()
            .context("Missing executable list")?;
        if !list.iter().any(|e| s(e).eq_ignore_ascii_case(&exe)) {
            list.push(json!(exe));
        }
    }
    Ok(json!({"folder":dir,"tokens":tokens(&game,&dir)?}))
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
        let (_, own_token) =
            identity(std::process::id()).context("Cannot identify test process")?;
        assert!(found.contains(&own_token));
        assert!(
            tokens(
                &json!({"exe":["not-a-running-game.exe"],"loader":"none"}),
                dir
            )?
            .is_empty()
        );
        Ok(())
    }
    #[test]
    #[ignore = "Spawned only by the controlled close-game test"]
    fn controlled_game_window_child() {
        if std::env::var_os("EMBER_GAME_WINDOW_CHILD").is_none() {
            return;
        }
        std::thread::spawn(|| {
            std::thread::sleep(std::time::Duration::from_secs(20));
            std::process::exit(3)
        });
        use tao::{
            event::{Event, WindowEvent},
            event_loop::{ControlFlow, EventLoopBuilder},
            platform::windows::EventLoopBuilderExtWindows,
            window::WindowBuilder,
        };
        let events = EventLoopBuilder::<()>::new().with_any_thread(true).build();
        let window = WindowBuilder::new()
            .with_title("EmberMods controlled game fixture")
            .build(&events)
            .unwrap();
        fs::write(
            std::env::current_exe()
                .unwrap()
                .parent()
                .unwrap()
                .join("window-ready"),
            b"ready",
        )
        .unwrap();
        events.run(move |event, _, flow| {
            let _keep = &window;
            *flow = ControlFlow::Wait;
            if matches!(
                event,
                Event::WindowEvent {
                    event: WindowEvent::CloseRequested,
                    ..
                }
            ) {
                std::process::exit(0)
            }
        });
    }
    #[test]
    fn live_status_and_close_match_only_the_controlled_game_session() -> Result<()> {
        let root = std::env::temp_dir().join(format!(
            "ember-game-control-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)?
                .as_nanos()
        ));
        fs::create_dir(&root)?;
        let exe = root.join("ControlledGame.exe");
        fs::copy(std::env::current_exe()?, &exe)?;
        struct TestChild(std::process::Child);
        impl Drop for TestChild {
            fn drop(&mut self) {
                if !matches!(self.0.try_wait(), Ok(Some(_))) {
                    let _ = self.0.kill();
                    let _ = self.0.wait();
                }
            }
        }
        let mut owned_child = TestChild(
            Command::new(fs::canonicalize(&exe)?)
                .args([
                    "--exact",
                    "running::tests::controlled_game_window_child",
                    "--ignored",
                    "--nocapture",
                ])
                .env("EMBER_GAME_WINDOW_CHILD", "1")
                .spawn()?,
        );
        let child = &mut owned_child.0;
        let g = json!({"id":0,"loader":"none","exe":["ControlledGame.exe"]});
        let result = (|| -> Result<()> {
            let limit = std::time::Instant::now() + std::time::Duration::from_secs(10);
            while !root.join("window-ready").is_file() {
                ensure!(
                    child.try_wait()?.is_none(),
                    "Controlled game exited before opening a window"
                );
                ensure!(
                    std::time::Instant::now() < limit,
                    "Controlled game window did not appear"
                );
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            let live = status(&root, &g, root.to_str().unwrap())?;
            ensure!(
                live["tokens"].as_array().unwrap().len() == 1,
                "Controlled game was not detected: {live}"
            );
            ensure!(
                guard(&g, &root, "closeGame", &json!({"tokens":["stale-session"]})).is_err(),
                "Stale session was accepted"
            );
            ensure!(child.try_wait()?.is_none(), "Stale request closed the game");
            ensure!(
                guard(&g, &root, "closeGame", &json!({"tokens":live["tokens"]}))?
                    == Some(json!(true)),
                "Close request failed"
            );
            let exit = loop {
                if let Some(exit) = child.try_wait()? {
                    break exit;
                }

                ensure!(
                    std::time::Instant::now() < limit,
                    "Controlled game did not close normally"
                );
                std::thread::sleep(std::time::Duration::from_millis(50));
            };
            ensure!(
                exit.success(),
                "Controlled game did not exit gracefully: {exit}"
            );
            assert!(
                status(&root, &g, root.to_str().unwrap())?["tokens"]
                    .as_array()
                    .unwrap()
                    .is_empty()
            );
            Ok(())
        })();
        if child.try_wait()?.is_none() {
            let _ = child.kill();
            let _ = child.wait();
        }
        let _ = fs::remove_dir_all(&root);
        result
    }
}
