//! Plain-English descriptions of a printer's state, its queue and the
//! progress of a job, for a tile.

use crate::status::PrinterStatus;

/// How a message on a tile should be styled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Work is under way.
    Sending,
    /// All is well.
    Success,
    /// The job is waiting on something.
    Waiting,
    /// Something went wrong.
    Failure,
    /// The user offered something that can't be printed.
    Invalid,
}

/// A job's progress, as shown on its tile.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JobProgress {
    /// What to show, e.g. "Your job: 2nd of 3".
    pub text: String,
    /// How to style it.
    pub outcome: Outcome,
    /// Whether the job has finished, one way or another.
    pub finished: bool,
}

/// How seriously a printer's state needs attention.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Alert {
    /// The printer has stopped.
    Stopped,
    /// The printer isn't answering.
    Unreachable,
}

/// A printer's state, as shown on its tile.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StateSummary {
    /// What to show, e.g. "Stopped: out of paper"; empty if not yet known.
    pub text: String,
    /// Set when the printer needs attention.
    pub alert: Option<Alert>,
}

const REASONS: &[(&str, &str)] = &[
    ("connecting-to-device", "connecting"),
    ("cover-open", "cover open"),
    ("door-open", "door open"),
    ("input-tray-missing", "paper tray missing"),
    ("marker-supply-empty", "out of ink"),
    ("marker-supply-low", "ink low"),
    ("marker-waste-full", "waste ink full"),
    ("media-empty", "out of paper"),
    ("media-jam", "paper jam"),
    ("media-low", "paper low"),
    ("media-needed", "load paper"),
    ("moving-to-paused", "pausing"),
    ("offline", "offline"),
    ("other", "needs attention"),
    ("output-area-full", "output tray full"),
    ("output-tray-missing", "output tray missing"),
    ("paused", "paused"),
    ("shutdown", "shut down"),
    ("spool-area-full", "memory full"),
    ("toner-empty", "out of toner"),
    ("toner-low", "toner low"),
];

/// Describe one of a printer's `printer-state-reasons`.
///
/// Returns a short description, e.g. "out of paper", or `None` for reasons
/// that are only informational (`-report`) or `none`.
pub fn describe_reason(reason: &str) -> Option<String> {
    if reason == "none" || reason.ends_with("-report") {
        return None;
    }
    let keyword = reason
        .strip_suffix("-error")
        .or_else(|| reason.strip_suffix("-warning"))
        .unwrap_or(reason);
    let result = REASONS
        .iter()
        .find(|(known, _)| *known == keyword)
        .map_or_else(|| keyword.replace('-', " "), |(_, text)| (*text).to_owned());
    Some(result)
}

/// Summarise a printer's state for its tile.
///
/// When a stopped printer gives no recognisable reason, its own message is
/// shown instead.
pub fn describe_state(status: Option<&PrinterStatus>) -> StateSummary {
    let Some(status) = status else {
        return StateSummary {
            text: String::new(),
            alert: None,
        };
    };
    let name = match status.state {
        "idle" => "Ready",
        "processing" => "Printing",
        "stopped" => "Stopped",
        "unreachable" => "Not responding",
        other => other,
    };
    let reasons: Vec<String> = status
        .reasons
        .iter()
        .filter_map(|reason| describe_reason(reason))
        .collect();
    let detail = if reasons.is_empty() {
        status.message.clone().filter(|_| status.state == "stopped")
    } else {
        Some(reasons.join(", "))
    };
    let alert = match status.state {
        "stopped" => Some(Alert::Stopped),
        "unreachable" => Some(Alert::Unreachable),
        _ => None,
    };
    let text = match detail.filter(|detail| !detail.is_empty()) {
        Some(detail) => format!("{name}: {detail}"),
        None => name.to_owned(),
    };
    StateSummary { text, alert }
}

/// Describe the length of a printer's queue, e.g. "3 jobs queued", or an
/// empty string if nothing is queued.
pub fn describe_queue(status: Option<&PrinterStatus>) -> String {
    match status.map_or(0, |status| status.queued) {
        0 => String::new(),
        1 => "1 job queued".to_owned(),
        queued => format!("{queued} jobs queued"),
    }
}

/// An English ordinal, e.g. "1st", "2nd", "11th", "23rd".
pub fn ordinal(n: usize) -> String {
    let suffix = match (n % 100, n % 10) {
        (11..=13, _) => "th",
        (_, 1) => "st",
        (_, 2) => "nd",
        (_, 3) => "rd",
        _ => "th",
    };
    format!("{n}{suffix}")
}

/// Describe where job `job_id` has got to.
///
/// Returns `None` if the status doesn't mention the job yet.
pub fn describe_job(status: Option<&PrinterStatus>, job_id: i32) -> Option<JobProgress> {
    let status = status?;
    let progress = |text: &str, outcome, finished| JobProgress {
        text: text.to_owned(),
        outcome,
        finished,
    };

    if let Some(position) = status.jobs.iter().position(|job| job.id == job_id) {
        let queued = status.queued.max(status.jobs.len());
        let result = match status.jobs[position].state {
            "processing" => progress("Printing your job", Outcome::Success, false),
            "pending-held" => progress("Your job is on hold", Outcome::Waiting, false),
            "processing-stopped" => progress("Your job has stopped", Outcome::Waiting, false),
            _ => progress(
                &format!("Your job: {} of {queued}", ordinal(position + 1)),
                Outcome::Success,
                false,
            ),
        };
        return Some(result);
    }

    let finished = status.finished.iter().find(|job| job.id == job_id)?;
    let result = match finished.state {
        "completed" => progress("Printed", Outcome::Success, true),
        "canceled" => progress("Your job was cancelled", Outcome::Failure, true),
        "aborted" => progress("Your job failed", Outcome::Failure, true),
        _ => progress("Finished", Outcome::Success, true),
    };
    Some(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::status::Job;

    fn status(state: &'static str) -> PrinterStatus {
        PrinterStatus {
            state,
            reasons: vec![],
            message: None,
            queued: 0,
            jobs: vec![],
            finished: vec![],
        }
    }

    fn job(id: i32, state: &'static str) -> Job {
        Job { id, state }
    }

    fn queue(state: &'static str) -> PrinterStatus {
        PrinterStatus {
            queued: 3,
            jobs: vec![job(5, "processing"), job(7, state), job(9, "pending")],
            ..status("processing")
        }
    }

    #[test]
    fn reasons_are_described_without_their_severity() {
        assert_eq!(
            describe_reason("media-empty-error").as_deref(),
            Some("out of paper")
        );
        assert_eq!(
            describe_reason("toner-low-warning").as_deref(),
            Some("toner low")
        );
        assert_eq!(describe_reason("paused").as_deref(), Some("paused"));
        assert_eq!(
            describe_reason("interpreter-resource-unavailable-error").as_deref(),
            Some("interpreter resource unavailable")
        );
    }

    #[test]
    fn informational_reasons_are_not_described() {
        assert_eq!(describe_reason("media-empty-report"), None);
        assert_eq!(describe_reason("none"), None);
    }

    #[test]
    fn an_unknown_state_is_empty() {
        assert_eq!(
            describe_state(None),
            StateSummary {
                text: String::new(),
                alert: None
            }
        );
    }

    #[test]
    fn states_are_named() {
        assert_eq!(
            describe_state(Some(&status("idle"))),
            StateSummary {
                text: "Ready".to_owned(),
                alert: None
            }
        );
        assert_eq!(
            describe_state(Some(&status("warming-up"))).text,
            "warming-up"
        );
        let unreachable = describe_state(Some(&status("unreachable")));
        assert_eq!(
            (unreachable.text.as_str(), unreachable.alert),
            ("Not responding", Some(Alert::Unreachable))
        );
    }

    #[test]
    fn reasons_are_joined_and_informational_ones_dropped() {
        let busy = PrinterStatus {
            reasons: vec!["toner-low-warning".to_owned(), "other-report".to_owned()],
            ..status("processing")
        };
        assert_eq!(describe_state(Some(&busy)).text, "Printing: toner low");
        let stopped = PrinterStatus {
            reasons: vec!["media-jam-error".to_owned(), "cover-open-error".to_owned()],
            ..status("stopped")
        };
        let summary = describe_state(Some(&stopped));
        assert_eq!(
            (summary.text.as_str(), summary.alert),
            ("Stopped: paper jam, cover open", Some(Alert::Stopped))
        );
    }

    #[test]
    fn a_stopped_printer_without_reasons_gives_its_message() {
        let with_message = |state| PrinterStatus {
            message: Some("Call for service".to_owned()),
            ..status(state)
        };
        assert_eq!(
            describe_state(Some(&with_message("stopped"))).text,
            "Stopped: Call for service"
        );
        assert_eq!(describe_state(Some(&with_message("idle"))).text, "Ready");
        assert_eq!(describe_state(Some(&status("stopped"))).text, "Stopped");
    }

    #[test]
    fn the_queue_is_counted() {
        let queued = |queued| PrinterStatus {
            queued,
            ..status("idle")
        };
        assert_eq!(describe_queue(None), "");
        assert_eq!(describe_queue(Some(&queued(0))), "");
        assert_eq!(describe_queue(Some(&queued(1))), "1 job queued");
        assert_eq!(describe_queue(Some(&queued(4))), "4 jobs queued");
    }

    #[test]
    fn ordinals_follow_english() {
        let result: Vec<String> = [1, 2, 3, 4, 11, 12, 13, 21, 22, 23, 101, 111]
            .into_iter()
            .map(ordinal)
            .collect();
        assert_eq!(
            result,
            [
                "1st", "2nd", "3rd", "4th", "11th", "12th", "13th", "21st", "22nd", "23rd",
                "101st", "111th"
            ]
        );
    }

    #[test]
    fn a_queued_job_shows_its_place() {
        let result = describe_job(Some(&queue("pending")), 7).unwrap();
        assert_eq!(
            result,
            JobProgress {
                text: "Your job: 2nd of 3".to_owned(),
                outcome: Outcome::Success,
                finished: false
            }
        );
        let alone = PrinterStatus {
            jobs: vec![job(7, "pending")],
            ..status("idle")
        };
        assert_eq!(
            describe_job(Some(&alone), 7).unwrap().text,
            "Your job: 1st of 1"
        );
    }

    #[test]
    fn a_job_in_a_special_state_says_so() {
        assert_eq!(
            describe_job(Some(&queue("processing")), 7).unwrap().text,
            "Printing your job"
        );
        let held = describe_job(Some(&queue("pending-held")), 7).unwrap();
        assert_eq!(
            (held.text.as_str(), held.outcome),
            ("Your job is on hold", Outcome::Waiting)
        );
        assert_eq!(
            describe_job(Some(&queue("processing-stopped")), 7)
                .unwrap()
                .text,
            "Your job has stopped"
        );
    }

    #[test]
    fn a_finished_job_reports_how_it_ended() {
        let finished = |state| {
            let status = PrinterStatus {
                finished: vec![job(7, state)],
                ..status("idle")
            };
            describe_job(Some(&status), 7).unwrap()
        };
        assert_eq!(
            finished("completed"),
            JobProgress {
                text: "Printed".to_owned(),
                outcome: Outcome::Success,
                finished: true
            }
        );
        assert_eq!(finished("canceled").outcome, Outcome::Failure);
        assert_eq!(finished("aborted").text, "Your job failed");
        assert_eq!(finished("canceled").text, "Your job was cancelled");
        assert_eq!(finished("whatever").text, "Finished");
    }

    #[test]
    fn an_unknown_job_is_not_described() {
        assert_eq!(describe_job(None, 7), None);
        assert_eq!(describe_job(Some(&queue("pending")), 99), None);
    }
}
