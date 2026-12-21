use super::{V, json, running, save};
use crate::playtime::{Observation, Session, Stats};
use anyhow::{Context, Result, ensure};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

struct Watch {
    game: V,
    folder: PathBuf,
    session: Session,
    tick: Instant,
    playing: bool,
}
struct Tracker {
    path: PathBuf,
    stats: BTreeMap<usize, Stats>,
    watches: BTreeMap<usize, Watch>,
    enabled: bool,
    warning: Option<String>,
    history_error: Option<String>,
}
static TRACKER: OnceLock<Mutex<Tracker>> = OnceLock::new();
fn tracker() -> &'static Mutex<Tracker> {
    TRACKER.get().expect("Activity initialized at startup")
}

impl Tracker {
    fn persist(&self) -> Result<()> {
        let data: BTreeMap<_, _> = self
            .stats
            .iter()
            .map(|(id, stats)| {
                (
                    id.to_string(),
                    json!({"moddedMs":stats.modded_ms,"lastPlayed":stats.last_played}),
                )
            })
            .collect();
        save(&self.path, &serde_json::to_vec_pretty(&data)?)
    }
    fn flush(&mut self) {
        if self.history_error.is_some() {
            return;
        }
        self.warning = self
            .persist()
            .err()
            .map(|e| format!("Playtime could not be saved: {e}"));
    }
}

fn load_stats(path: &Path) -> Result<BTreeMap<usize, Stats>> {
    let mut stats = BTreeMap::new();
    if path.exists() {
        let data: V =
            serde_json::from_slice(&fs::read(&path)?).context("Could not read playtime history")?;
        let entries = data.as_object().context("Invalid playtime history")?;
        for (id, value) in entries {
            let id = id.parse::<usize>().context("Invalid playtime game")?;
            let modded_ms = value["moddedMs"]
                .as_u64()
                .context("Invalid playtime total")?;
            let last_played = if value["lastPlayed"].is_null() {
                None
            } else {
                Some(
                    value["lastPlayed"]
                        .as_u64()
                        .context("Invalid last played date")?,
                )
            };
            stats.insert(
                id,
                Stats {
                    modded_ms,
                    last_played,
                },
            );
        }
    }
    Ok(stats)
}

pub fn start(root: &Path) -> Result<()> {
    let path = root.join("playtime.json");
    // A damaged optional history file must not prevent launching the app or
    // be silently overwritten. Keep it intact and surface the recovery path.
    let (stats, history_error) = match load_stats(&path) {
        Ok(stats) => (stats, None),
        Err(e) => (
            BTreeMap::new(),
            Some(format!(
                "Playtime tracking unavailable: {e}. Your history was kept at {}. Close Ember Mods and repair or move this file, then restart.",
                path.display()
            )),
        ),
    };
    let library = root.join("library.json");
    let enabled = if library.exists() {
        let data: V = serde_json::from_slice(&fs::read(library)?)?;
        data["preferences"]["tracking"] != "off"
    } else {
        true
    };
    ensure!(
        TRACKER
            .set(Mutex::new(Tracker {
                path,
                stats,
                watches: BTreeMap::new(),
                enabled: enabled && history_error.is_none(),
                history_error,
                warning: None
            }))
            .is_ok(),
        "Activity already initialized"
    );
    std::thread::spawn(|| {
        loop {
            std::thread::sleep(Duration::from_secs(2));
            let mut tracker = tracker().lock().unwrap();
            if tracker.watches.is_empty() {
                continue;
            }
            let Tracker { watches, stats, .. } = &mut *tracker;
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis() as u64;
            watches.retain(|id, watch| {
                let elapsed = watch.tick.elapsed().as_millis() as u64;
                watch.tick = Instant::now();
                // Fail closed on process-query errors; never count unobserved time.
                let Ok(tokens) = running::tokens(&watch.game, &watch.folder) else {
                    return false;
                };
                let status =
                    watch
                        .session
                        .observe(&tokens, elapsed, now, stats.entry(*id).or_default());
                watch.playing = status == Observation::Playing;
                status != Observation::Finished
            });
            tracker.flush();
        }
    });
    Ok(())
}

// Called only after a successful modded launch, for every supported loader.
pub fn launched(id: usize, game: &V, folder: &Path) {
    let mut tracker = tracker().lock().unwrap();
    if tracker.enabled {
        tracker.watches.insert(
            id,
            Watch {
                game: game.clone(),
                folder: folder.to_owned(),
                session: Session::default(),
                tick: Instant::now(),
                playing: false,
            },
        );
    }
}
pub fn enabled(enabled: bool) {
    let mut tracker = tracker().lock().unwrap();
    let enabled = enabled && tracker.history_error.is_none();
    if tracker.enabled != enabled {
        tracker.enabled = enabled;
        if !enabled {
            tracker.watches.clear();
        }
        tracker.flush();
    }
}
pub fn snapshot() -> V {
    let tracker = tracker().lock().unwrap();
    let games: BTreeMap<_, _> = tracker.stats.iter().map(|(id, stats)| (id.to_string(), json!({"moddedMs":stats.modded_ms,"lastPlayed":stats.last_played,"playing":tracker.watches.get(id).is_some_and(|w| w.playing)}))).collect();
    json!({"games":games,"warning":tracker.history_error.as_ref().or(tracker.warning.as_ref())})
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn history_survives_reload_without_changing_library() -> Result<()> {
        let root = std::env::temp_dir().join(format!(
            "ember-activity-{}-{}",
            std::process::id(),
            SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos()
        ));
        fs::create_dir_all(&root)?;
        let path = root.join("playtime.json");
        assert!(load_stats(&path)?.is_empty());
        let library = root.join("library.json");
        fs::write(&library, b"{\"favorites\":[1]}")?;
        let stats = BTreeMap::from([
            (
                0,
                Stats {
                    modded_ms: 12345,
                    last_played: Some(999),
                },
            ),
            (1, Stats::default()),
        ]);
        let tracker = Tracker {
            path: path.clone(),
            stats: stats.clone(),
            watches: BTreeMap::new(),
            enabled: true,
            warning: None,
            history_error: None,
        };
        tracker.persist()?;
        tracker.persist()?;
        assert_eq!(load_stats(&path)?, stats);
        assert_eq!(fs::read_to_string(library)?, "{\"favorites\":[1]}");
        fs::write(&path, b"{broken")?;
        assert!(load_stats(&path).is_err());
        assert_eq!(fs::read_to_string(&path)?, "{broken");
        fs::remove_dir_all(root)?;
        Ok(())
    }
}
