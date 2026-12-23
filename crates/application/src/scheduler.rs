use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use chrono::{DateTime, Utc};
use klok_domain::{AlarmOccurrence, OccurrenceId, OccurrenceStatus};

use crate::{
    AppError,
    ports::{AlarmRepository, Clock, OccurrenceRepository, SchedulerPort},
};

/// Scheduler backend currently responsible for registering occurrences.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SchedulerBackend {
    /// In-process scheduler used while the Klok process is running.
    ProcessFallback,
    /// Linux `systemd --user` transient/persistent timer units.
    LinuxSystemdUser,
    /// Windows Task Scheduler tasks.
    WindowsTaskScheduler,
    /// No scheduler is available.
    Unsupported,
}

impl SchedulerBackend {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ProcessFallback => "process_fallback",
            Self::LinuxSystemdUser => "linux_systemd_user",
            Self::WindowsTaskScheduler => "windows_task_scheduler",
            Self::Unsupported => "unsupported",
        }
    }
}

/// Reliability capabilities advertised by a scheduler adapter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchedulerCapabilities {
    pub backend: SchedulerBackend,
    /// True when the operating system owns the registration.
    pub native: bool,
    /// True when registrations survive the Klok process exiting.
    pub survives_process_exit: bool,
    /// True only when the backend is known to wake the machine from suspend.
    /// Platform limitations mean this is normally false; never promise wake.
    pub wake_from_suspend: bool,
    /// Human-readable explanation shown in the UI.
    pub detail: String,
}

/// Instant at which an occurrence should trigger.
///
/// A snoozed occurrence keeps its original deterministic ID and scheduled
/// instant, but triggers at `snoozed_until_utc`.
pub fn trigger_at_utc(occurrence: &AlarmOccurrence) -> DateTime<Utc> {
    if occurrence.status() == OccurrenceStatus::Snoozed
        && let Some(until) = occurrence.snoozed_until_utc()
    {
        return until;
    }
    occurrence.scheduled_at_utc()
}

/// Result of reconciling stored alarms/occurrences with the scheduler.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ReconcileReport {
    pub now: Option<DateTime<Utc>>,
    /// Future occurrences currently registered in the scheduler.
    pub scheduled: Vec<OccurrenceId>,
    /// Occurrences removed from storage or scheduler as stale/orphaned.
    pub cancelled: Vec<OccurrenceId>,
    /// Occurrences that are due now and should be fired/handled.
    pub due: Vec<AlarmOccurrence>,
    /// Non-fatal scheduler failures that should be surfaced to the user/log.
    pub failures: Vec<String>,
}

impl ReconcileReport {
    pub fn all_ok(&self) -> bool {
        self.failures.is_empty()
    }
}

/// Reconciles persisted alarms and occurrences with the injected scheduler.
///
/// The pass is idempotent and safe to run after boot, login, resume, clock
/// changes and timezone changes:
/// - occurrences are always persisted before being registered;
/// - disabled alarms have pending occurrences cancelled;
/// - stale scheduled occurrences (for example after editing an alarm) are
///   cancelled and replaced by the freshly computed next occurrence;
/// - occurrences already due (scheduled/snoozed in the past, or still firing)
///   are returned in [`ReconcileReport::due`] so the shell can bring them up;
/// - scheduler entries no longer backed by a desired occurrence are cancelled.
///
/// Individual scheduler failures do not abort the pass; they are collected in
/// `failures` so the next reconciliation can retry.
#[derive(Clone)]
pub struct ReconcileAlarms {
    clock: Arc<dyn Clock>,
    alarms: Arc<dyn AlarmRepository>,
    occurrences: Arc<dyn OccurrenceRepository>,
    scheduler: Arc<dyn SchedulerPort>,
}

impl ReconcileAlarms {
    pub fn new(
        clock: Arc<dyn Clock>,
        alarms: Arc<dyn AlarmRepository>,
        occurrences: Arc<dyn OccurrenceRepository>,
        scheduler: Arc<dyn SchedulerPort>,
    ) -> Self {
        Self {
            clock,
            alarms,
            occurrences,
            scheduler,
        }
    }

    pub async fn execute(&self) -> Result<ReconcileReport, AppError> {
        let now = self.clock.now_utc();
        let alarms = self.alarms.list().await?;

        let mut desired: BTreeMap<OccurrenceId, AlarmOccurrence> = BTreeMap::new();
        let mut due: Vec<AlarmOccurrence> = Vec::new();
        let mut cancelled_ids: BTreeSet<OccurrenceId> = BTreeSet::new();
        let mut stale_ids: BTreeSet<OccurrenceId> = BTreeSet::new();
        let mut failures = Vec::new();

        for alarm in &alarms {
            let existing = self.occurrences.list_by_alarm(alarm.id()).await?;
            let mut future_scheduled = Vec::new();

            for mut occurrence in existing {
                match occurrence.status() {
                    OccurrenceStatus::Scheduled => {
                        if !alarm.enabled() {
                            occurrence.cancel()?;
                            self.occurrences.save(&occurrence).await?;
                            cancelled_ids.insert(occurrence.id());
                        } else if occurrence.scheduled_at_utc() <= now {
                            due.push(occurrence);
                        } else {
                            future_scheduled.push(occurrence);
                        }
                    }
                    OccurrenceStatus::Snoozed => {
                        if !alarm.enabled() {
                            occurrence.cancel()?;
                            self.occurrences.save(&occurrence).await?;
                            cancelled_ids.insert(occurrence.id());
                        } else if trigger_at_utc(&occurrence) <= now {
                            due.push(occurrence);
                        } else {
                            desired.insert(occurrence.id(), occurrence);
                        }
                    }
                    OccurrenceStatus::Firing => {
                        if alarm.enabled() {
                            due.push(occurrence);
                        }
                    }
                    OccurrenceStatus::Fired
                    | OccurrenceStatus::Dismissed
                    | OccurrenceStatus::Missed
                    | OccurrenceStatus::Cancelled => {
                        stale_ids.insert(occurrence.id());
                    }
                }
            }

            if alarm.enabled() {
                let next = alarm.next_occurrence_after(now)?;

                for mut occurrence in future_scheduled {
                    let still_next = next
                        .as_ref()
                        .is_some_and(|next| next.id() == occurrence.id());
                    if still_next {
                        desired.insert(occurrence.id(), occurrence);
                    } else {
                        occurrence.cancel()?;
                        self.occurrences.save(&occurrence).await?;
                        cancelled_ids.insert(occurrence.id());
                    }
                }

                if let Some(next) = next {
                    let already_due = due.iter().any(|item| item.id() == next.id());
                    if !desired.contains_key(&next.id()) && !already_due {
                        self.occurrences.save(&next).await?;
                        desired.insert(next.id(), next);
                    }
                }
            } else {
                for mut occurrence in future_scheduled {
                    occurrence.cancel()?;
                    self.occurrences.save(&occurrence).await?;
                    cancelled_ids.insert(occurrence.id());
                }
            }
        }

        let desired_ids: BTreeSet<OccurrenceId> = desired.keys().copied().collect();

        // Remove stale and cancelled registrations first so the scheduler does
        // not keep entries whose persisted occurrence is no longer valid.
        for id in stale_ids.union(&cancelled_ids) {
            if let Err(error) = self.scheduler.cancel(*id) {
                failures.push(format!("falha ao cancelar {id}: {error}"));
            }
        }

        match self.scheduler.list_registered() {
            Ok(registered) => {
                for registered_id in registered {
                    if !desired_ids.contains(&registered_id) {
                        if let Err(error) = self.scheduler.cancel(registered_id) {
                            failures.push(format!(
                                "falha ao remover agendamento órfão {registered_id}: {error}"
                            ));
                        } else {
                            cancelled_ids.insert(registered_id);
                        }
                    }
                }
            }
            Err(error) => {
                failures.push(format!("falha ao listar agendamentos: {error}"));
            }
        }

        let mut desired_occurrences: Vec<AlarmOccurrence> = desired.into_values().collect();
        desired_occurrences.sort_by_key(|occurrence| (trigger_at_utc(occurrence), occurrence.id()));

        let mut scheduled = Vec::with_capacity(desired_occurrences.len());
        for occurrence in desired_occurrences {
            match self.scheduler.schedule(&occurrence) {
                Ok(()) => scheduled.push(occurrence.id()),
                Err(error) => failures.push(format!(
                    "falha ao agendar ocorrência {}: {error}",
                    occurrence.id()
                )),
            }
        }

        due.sort_by_key(|occurrence| (trigger_at_utc(occurrence), occurrence.id()));

        Ok(ReconcileReport {
            now: Some(now),
            scheduled,
            cancelled: cancelled_ids.into_iter().collect(),
            due,
            failures,
        })
    }
}
