use super::*;
// Parse Windows-style quoting into arguments. These are passed to Command::args,
// never cmd.exe/PowerShell, so shell metacharacters remain literal game arguments.
pub fn split(text: &str) -> Result<Vec<String>> {
    ensure!(
        text.len() <= 4096 && !text.chars().any(|c| c.is_control() && c != '\t'),
        "Launch options must be a single line of at most 4096 bytes"
    );
    let mut chars = text.chars().peekable();
    let mut result = Vec::new();
    let mut word = String::new();
    let mut quoted = false;
    let mut started = false;
    while let Some(c) = chars.next() {
        match c {
            ' ' | '\t' if !quoted => {
                if started {
                    result.push(std::mem::take(&mut word));
                    started = false;
                }
            }
            '\\' => {
                let mut count = 1;
                while chars.peek() == Some(&'\\') {
                    chars.next();
                    count += 1;
                }
                if chars.peek() == Some(&'"') {
                    chars.next();
                    word.extend(std::iter::repeat_n('\\', count / 2));
                    if count % 2 == 1 {
                        word.push('"');
                    } else if quoted && chars.peek() == Some(&'"') {
                        chars.next();
                        word.push('"');
                    } else {
                        quoted = !quoted;
                    }
                } else {
                    word.extend(std::iter::repeat_n('\\', count));
                }
                started = true;
            }
            '"' => {
                if quoted && chars.peek() == Some(&'"') {
                    chars.next();
                    word.push('"');
                } else {
                    quoted = !quoted;
                }
                started = true;
            }
            c => {
                word.push(c);
                started = true;
            }
        }
    }
    ensure!(!quoted, "Close the quoted value in launch options");
    if started {
        result.push(word);
    }
    Ok(result)
}
fn saved(root: &Path, id: usize) -> Result<Option<String>> {
    let path = root.join("library.json");
    if !path.exists() {
        return Ok(None);
    }
    let state: V = serde_json::from_slice(&fs::read(path)?)?;
    match &state[id.to_string()]["launchOptions"] {
        V::Null => Ok(None),
        V::String(s) => Ok(Some(s.clone())),
        _ => bail!("Saved launch options must be text"),
    }
}
fn defaults(installation: Option<&epic::Install>) -> String {
    installation
        .map(|e| {
            let options = e.launch_command.trim();
            if split(options)
                .ok()
                .is_some_and(|a| a.iter().any(|a| a.eq_ignore_ascii_case("-EpicPortal")))
            {
                options.into()
            } else {
                format!(
                    "-EpicPortal{}{}",
                    if options.is_empty() { "" } else { " " },
                    options
                )
            }
        })
        .unwrap_or_default()
}
pub fn settings(root: &Path, id: usize, g: &V, dir: &Path) -> Result<V> {
    let epic = epic::for_folder(g, dir);
    let default = defaults(epic.as_ref());
    let custom = saved(root, id)?;
    Ok(
        json!({"epic":epic.is_some(),"defaultOptions":default,"options":custom.as_ref().unwrap_or(&default),"custom":custom.is_some()}),
    )
}
fn resolved(root: &Path, id: usize, installation: Option<&epic::Install>) -> Result<String> {
    Ok(saved(root, id)?.unwrap_or_else(|| defaults(installation)))
}
pub fn arguments(root: &Path, id: usize, g: &V, dir: &Path) -> Result<Vec<String>> {
    split(&resolved(root, id, epic::for_folder(g, dir).as_ref())?)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn quoted_values_and_literal_metacharacters() -> Result<()> {
        assert_eq!(
            split(r#"-EpicPortal -screen-width 1280 --name "A & B" "C:\My saves\\" """#)?,
            vec![
                "-EpicPortal",
                "-screen-width",
                "1280",
                "--name",
                "A & B",
                "C:\\My saves\\",
                ""
            ]
        );
        assert_eq!(
            split(r#"--label "say \"hello\"""#)?,
            vec!["--label", "say \"hello\""]
        );
        assert!(split("\"unfinished").is_err());
        assert!(split("ok\nnew").is_err());
        Ok(())
    }
    #[test]
    fn epic_defaults_are_editable_and_can_be_cleared() -> Result<()> {
        let root = super::super::tests::scratch();
        let data = root.join("ProgramData");
        let game = root.join("Game");
        let manifests = data.join("Epic/EpicGamesLauncher/Data/Manifests");
        fs::create_dir_all(&manifests)?;
        fs::create_dir_all(&game)?;
        fs::write(game.join("Game.exe"), b"fixture")?;
        fs::write(
            manifests.join("game.item"),
            serde_json::to_vec(
                &json!({"InstallLocation":game,"DisplayName":"Example","AppName":"ExampleApp","LaunchExecutable":"Game.exe","LaunchCommand":"-windowed"}),
            )?,
        )?;
        let g = json!({"id":3,"name":"Example","folder":"Example","exe":["Game.exe"]});
        let installation = epic::for_folder_at(&data, &g, &game).unwrap();
        assert_eq!(
            split(&resolved(&root, 3, Some(&installation))?)?,
            vec!["-EpicPortal", "-windowed"]
        );
        fs::write(root.join("library.json"), br#"{"3":{"launchOptions":""}}"#)?;
        assert!(split(&resolved(&root, 3, Some(&installation))?)?.is_empty());
        fs::write(
            root.join("library.json"),
            br#"{"3":{"launchOptions":"--name \"A B\""}}"#,
        )?;
        assert_eq!(
            split(&resolved(&root, 3, Some(&installation))?)?,
            vec!["--name", "A B"]
        );
        fs::remove_dir_all(root)?;
        Ok(())
    }
    #[test]
    fn explicit_empty_options_override_detected_defaults() -> Result<()> {
        let root = super::super::tests::scratch();
        assert_eq!(saved(&root, 3)?, None);
        fs::write(root.join("library.json"), br#"{"3":{"launchOptions":""}}"#)?;
        assert_eq!(saved(&root, 3)?, Some(String::new()));
        fs::remove_dir_all(root)?;
        Ok(())
    }
}
