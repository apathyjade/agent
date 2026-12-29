use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Mutex as StdMutex;

use chrono::{DateTime, Local, Utc};
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};

use agent_core::workflow_models::{TriggerDef, WorkflowDef};
use agent_core::workflow_schedule::CronSchedule;
use agent_features::file_watch::{spawn_paths_watcher, WatcherHandle};

pub struct WorkflowScheduler {
    paused: StdMutex<HashSet<String>>,
    last_fired: StdMutex<HashMap<String, DateTime<Utc>>>,
    file_watchers: StdMutex<HashMap<PathBuf, WatcherHandle>>,
    events_tx: UnboundedSender<Vec<PathBuf>>,
    events_rx: StdMutex<Option<UnboundedReceiver<Vec<PathBuf>>>>,
}

impl Default for WorkflowScheduler {
    fn default() -> Self {
        Self::new()
    }
}

impl WorkflowScheduler {
    pub fn new() -> Self {
        Self::with_paused(Vec::new())
    }

    pub fn with_paused(paused: Vec<String>) -> Self {
        let (events_tx, events_rx) = unbounded_channel();
        Self {
            paused: StdMutex::new(paused.into_iter().collect()),
            last_fired: StdMutex::new(HashMap::new()),
            file_watchers: StdMutex::new(HashMap::new()),
            events_tx,
            events_rx: StdMutex::new(Some(events_rx)),
        }
    }

    pub fn take_events_receiver(&self) -> Option<UnboundedReceiver<Vec<PathBuf>>> {
        match self.events_rx.lock() {
            Ok(mut guard) => guard.take(),
            Err(poisoned) => poisoned.into_inner().take(),
        }
    }

    pub fn is_paused(&self, name: &str) -> bool {
        match self.paused.lock() {
            Ok(guard) => guard.contains(name),
            Err(_) => false,
        }
    }

    pub fn paused_names(&self) -> Vec<String> {
        match self.paused.lock() {
            Ok(guard) => {
                let mut names: Vec<String> = guard.iter().cloned().collect();
                names.sort();
                names
            }
            Err(_) => Vec::new(),
        }
    }

    pub fn pause(&self, name: &str) {
        match self.paused.lock() {
            Ok(mut guard) => {
                guard.insert(name.to_string());
            }
            Err(_) => log::warn!("workflow scheduler pause lock is poisoned"),
        }
    }

    pub fn resume(&self, name: &str) {
        match self.paused.lock() {
            Ok(mut guard) => {
                guard.remove(name);
            }
            Err(_) => log::warn!("workflow scheduler pause lock is poisoned"),
        }
    }

    pub fn next_run_at(&self, def: &WorkflowDef, now: DateTime<Utc>) -> Option<String> {
        if self.is_paused(&def.name) {
            return None;
        }
        match &def.trigger {
            TriggerDef::Cron { schedule } => CronSchedule::parse(schedule)
                .ok()
                .and_then(|cron| cron.next_after(&now))
                .map(|at| at.to_rfc3339()),
            _ => None,
        }
    }

    pub fn is_cron_due(&self, name: &str, schedule: &str, now: DateTime<Utc>) -> bool {
        if self.is_paused(name) {
            return false;
        }
        let Ok(cron) = CronSchedule::parse(schedule) else {
            log::warn!(
                "workflow '{}' has invalid cron schedule '{}'",
                name,
                schedule
            );
            return false;
        };
        let local_now = now.with_timezone(&Local).naive_local();
        if !cron.matches_local(&local_now) {
            return false;
        }
        let bucket = now.timestamp() / 60;
        let mut fired = match self.last_fired.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        match fired.get(name) {
            Some(last) if last.timestamp() / 60 == bucket => false,
            _ => {
                fired.insert(name.to_string(), now);
                true
            }
        }
    }

    pub fn collect_due_cron(&self, workflows: &[WorkflowDef], now: DateTime<Utc>) -> Vec<String> {
        let mut due = Vec::new();
        for def in workflows {
            if let TriggerDef::Cron { schedule } = &def.trigger {
                if self.is_cron_due(&def.name, schedule, now) {
                    due.push(def.name.clone());
                }
            }
        }
        due
    }

    pub fn sync_file_watchers(&self, roots: &[PathBuf]) {
        let mut watchers = match self.file_watchers.lock() {
            Ok(guard) => guard,
            Err(_) => {
                log::warn!("workflow scheduler watcher lock is poisoned");
                return;
            }
        };
        let stale: Vec<PathBuf> = watchers
            .keys()
            .filter(|root| !roots.iter().any(|candidate| candidate == *root))
            .cloned()
            .collect();
        for root in stale {
            if let Some(mut handle) = watchers.remove(&root) {
                handle.stop();
            }
        }
        for root in roots {
            if watchers.contains_key(root) {
                continue;
            }
            let sender = self.events_tx.clone();
            let handle =
                spawn_paths_watcher(vec![root.clone()], "workflow file watch", move |paths| {
                    if !paths.is_empty() {
                        let _ = sender.send(paths.to_vec());
                    }
                });
            watchers.insert(root.clone(), handle);
        }
    }

    pub fn stop_file_watchers(&self) {
        let handles: Vec<WatcherHandle> = match self.file_watchers.lock() {
            Ok(mut guard) => guard.drain().map(|(_, handle)| handle).collect(),
            Err(poisoned) => poisoned
                .into_inner()
                .drain()
                .map(|(_, handle)| handle)
                .collect(),
        };
        for mut handle in handles {
            handle.stop();
        }
    }

    pub fn has_file_watchers(&self) -> bool {
        match self.file_watchers.lock() {
            Ok(guard) => !guard.is_empty(),
            Err(_) => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Duration;

    fn cron_workflow(name: &str, schedule: &str) -> WorkflowDef {
        WorkflowDef {
            name: name.to_string(),
            description: String::new(),
            trigger: TriggerDef::Cron {
                schedule: schedule.to_string(),
            },
            steps: Vec::new(),
        }
    }

    #[test]
    fn pause_blocks_due_and_next_run_until_resumed() {
        let scheduler = WorkflowScheduler::new();
        let def = cron_workflow("hourly", "* * * * *");
        let now = Utc::now();

        assert!(!scheduler.is_paused("hourly"));
        assert!(scheduler.next_run_at(&def, now).is_some());
        assert!(scheduler.is_cron_due("hourly", "* * * * *", now));

        scheduler.pause("hourly");
        assert!(scheduler.is_paused("hourly"));
        assert!(scheduler.next_run_at(&def, now).is_none());
        assert!(scheduler
            .next_run_at(&def, now + Duration::minutes(1))
            .is_none());
        assert!(!scheduler.is_cron_due("hourly", "* * * * *", now + Duration::minutes(1)));

        scheduler.resume("hourly");
        assert!(!scheduler.is_paused("hourly"));
        assert!(scheduler.next_run_at(&def, now).is_some());
        assert!(scheduler.is_cron_due("hourly", "* * * * *", now + Duration::minutes(1)));
    }

    #[test]
    fn with_paused_restores_paused_names() {
        let scheduler = WorkflowScheduler::with_paused(vec!["b".to_string(), "a".to_string()]);
        assert!(scheduler.is_paused("a"));
        assert!(scheduler.is_paused("b"));
        assert_eq!(
            scheduler.paused_names(),
            vec!["a".to_string(), "b".to_string()]
        );
    }

    #[test]
    fn cron_triggers_once_per_minute_bucket() {
        let scheduler = WorkflowScheduler::new();
        let now = chrono::DateTime::parse_from_rfc3339("2026-01-01T00:00:00Z")
            .expect("timestamp")
            .with_timezone(&Utc);

        assert!(scheduler.is_cron_due("every-minute", "* * * * *", now));
        assert!(!scheduler.is_cron_due("every-minute", "* * * * *", now + Duration::seconds(15)));
        assert!(scheduler.is_cron_due("every-minute", "* * * * *", now + Duration::seconds(60)));
    }

    #[test]
    fn collect_due_cron_skips_paused_and_manual_workflows() {
        let scheduler = WorkflowScheduler::new();
        let now = Utc::now();
        let mut workflows = vec![
            cron_workflow("due", "* * * * *"),
            cron_workflow("paused", "* * * * *"),
        ];
        workflows.push(WorkflowDef {
            name: "manual".to_string(),
            description: String::new(),
            trigger: TriggerDef::Manual,
            steps: Vec::new(),
        });
        scheduler.pause("paused");

        let due = scheduler.collect_due_cron(&workflows, now);
        assert_eq!(due, vec!["due".to_string()]);
    }

    #[test]
    fn invalid_cron_never_triggers() {
        let scheduler = WorkflowScheduler::new();
        assert!(!scheduler.is_cron_due("broken", "not a cron", Utc::now()));
    }

    #[test]
    fn sync_file_watchers_registers_and_stops_roots() {
        let root =
            std::env::temp_dir().join(format!("workflow-scheduler-watch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::create_dir_all(&root);
        let scheduler = WorkflowScheduler::with_paused(Vec::new());
        let _receiver = scheduler.take_events_receiver();
        scheduler.sync_file_watchers(std::slice::from_ref(&root));
        assert!(scheduler.has_file_watchers());
        scheduler.sync_file_watchers(&[]);
        assert!(!scheduler.has_file_watchers());
        scheduler.sync_file_watchers(std::slice::from_ref(&root));
        scheduler.sync_file_watchers(std::slice::from_ref(&root));
        assert!(scheduler.has_file_watchers());
        scheduler.stop_file_watchers();
        assert!(!scheduler.has_file_watchers());
        let _ = std::fs::remove_dir_all(&root);
    }
}
