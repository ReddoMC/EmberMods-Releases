//! Process-observation state machine. Times are milliseconds; elapsed time comes
//! from a monotonic clock, never from differences in wall-clock timestamps.
use std::collections::HashSet;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stats {
    pub modded_ms: u64,
    pub last_played: Option<u64>,
}

#[derive(Default)]
pub struct Session {
    tokens: HashSet<String>,
    waiting_ms: u64,
}

#[derive(Debug, PartialEq)]
pub enum Observation {
    Waiting,
    Playing,
    Finished,
}

impl Session {
    pub fn observe(
        &mut self,
        tokens: &[String],
        elapsed_ms: u64,
        now: u64,
        stats: &mut Stats,
    ) -> Observation {
        if self.tokens.is_empty() {
            self.waiting_ms = self.waiting_ms.saturating_add(elapsed_ms);
            if self.waiting_ms > 120_000 {
                return Observation::Finished;
            }
            if tokens.is_empty() {
                return Observation::Waiting;
            }
            self.tokens.extend(tokens.iter().cloned());
            stats.last_played = Some(now);
            return Observation::Playing;
        }
        // A PID plus creation time identifies a process. Do not follow an
        // unrelated standard launch or a recycled PID after this game exits.
        if !tokens.iter().any(|token| self.tokens.contains(token)) {
            return Observation::Finished;
        }
        self.tokens = tokens.iter().cloned().collect();
        stats.modded_ms = stats.modded_ms.saturating_add(elapsed_ms);
        Observation::Playing
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn tokens(values: &[&str]) -> Vec<String> {
        values.iter().map(|s| s.to_string()).collect()
    }
    #[test]
    fn steam_wait_does_not_count_and_failed_launch_expires() {
        let mut stats = Stats::default();
        let mut session = Session::default();
        assert_eq!(
            session.observe(&[], 60_000, 1, &mut stats),
            Observation::Waiting
        );
        assert_eq!(
            session.observe(&[], 60_001, 2, &mut stats),
            Observation::Finished
        );
        assert_eq!(stats, Stats::default());
    }
    #[test]
    fn only_observed_modded_process_time_is_added() {
        let mut stats = Stats {
            modded_ms: 10_000,
            last_played: Some(5),
        };
        let mut session = Session::default();
        session.observe(&[], 10_000, 100, &mut stats);
        assert_eq!(
            session.observe(&tokens(&["10-start"]), 2_000, 200, &mut stats),
            Observation::Playing
        );
        assert_eq!(
            stats,
            Stats {
                modded_ms: 10_000,
                last_played: Some(200)
            }
        );
        session.observe(&tokens(&["10-start"]), 2_000, 1, &mut stats);
        assert_eq!(stats.modded_ms, 12_000); // wall clock moved backwards
        assert_eq!(
            session.observe(&[], 2_000, 300, &mut stats),
            Observation::Finished
        );
        assert_eq!(stats.modded_ms, 12_000);
    }
    #[test]
    fn follows_overlapping_children_but_rejects_recycled_pid() {
        let mut session = Session::default();
        let mut stats = Stats::default();
        session.observe(&tokens(&["10-a"]), 0, 100, &mut stats);
        session.observe(&tokens(&["10-a", "11-b"]), 1000, 200, &mut stats);
        session.observe(&tokens(&["11-b"]), 1000, 300, &mut stats);
        assert_eq!(
            session.observe(&tokens(&["11-c"]), 1000, 400, &mut stats),
            Observation::Finished
        );
        assert_eq!(stats.modded_ms, 2000);
    }
    #[test]
    fn cumulative_sessions_and_saturating_totals() {
        let mut stats = Stats {
            modded_ms: u64::MAX - 10,
            last_played: None,
        };
        for now in [100, 200] {
            let mut session = Session::default();
            session.observe(&tokens(&["1-a"]), 0, now, &mut stats);
            session.observe(&tokens(&["1-a"]), 20, now, &mut stats);
        }
        assert_eq!(stats.modded_ms, u64::MAX);
        assert_eq!(stats.last_played, Some(200));
    }
}
