//! Bounded startup phase timings for the `startupTimings` mod.
//!
//! The desktop host owns process startup, so this records real phase durations and
//! emits one diagnostic line through the client's existing run-log sink.
use std::time::Instant;

#[derive(Debug)]
pub struct StartupTimings {
	started: Instant,
	last: Instant,
	phases: Vec<(&'static str, u64)>,
	/// Total wall-clock time from the first construction phase, in milliseconds.
	elapsed: u64,
	reported: bool,
	/// The first painted frame is recorded once; later frames must not grow the phase list.
	frame_seen: bool,
}

impl StartupTimings {
	/// Starts timing from the first observable desktop construction phase.
	#[must_use]
	pub fn new() -> Self {
		let now = Instant::now();
		Self {
			started: now,
			last: now,
			phases: Vec::new(),
			elapsed: 0,
			reported: false,
			frame_seen: false,
		}
	}

	/// Records the duration since the previous startup phase.
	pub fn record(&mut self, phase: &'static str) {
		if self.frame_seen {
			return;
		}
		let now = Instant::now();
		let duration = u64::try_from(now.duration_since(self.last).as_millis()).unwrap_or(u64::MAX);
		self.last = now;
		self.phases.push((phase, duration));
	}

	/// Elapsed milliseconds since the first construction phase.
	#[must_use]
	pub fn elapsed_ms(&self) -> u64 {
		u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX)
	}

	/// Formats a summary when at least one phase was recorded.
	#[must_use]
	pub fn summary(&self) -> Option<String> {
		if self.phases.is_empty() {
			return None;
		}
		ui::vencord_mods::summarize_startup_timings(
			&self.phases,
			ui::vencord_mods::ModState::Enabled,
		)
	}

	/// Records the first painted UI frame as the final startup phase.
	///
	/// The frame boundary is the only place the desktop host can observe the end of startup, so
	/// the host calls this on every frame and it does its work exactly once. The phase is written
	/// before the guard closes, otherwise the very record this adds would be dropped.
	pub fn first_frame(&mut self) {
		if self.frame_seen {
			return;
		}
		self.elapsed = self.elapsed_ms();
		let now = Instant::now();
		let duration = u64::try_from(now.duration_since(self.last).as_millis()).unwrap_or(u64::MAX);
		self.last = now;
		self.phases.push(("frame", duration));
		self.frame_seen = true;
	}

	/// Writes one summary line to the run log and returns it. Later calls are no-ops.
	pub fn report_once(&mut self, enabled: bool) -> Option<String> {
		if self.reported {
			return None;
		}
		let summary = enabled.then(|| self.summary()).flatten()?;
		let line = format!("{summary}; wall clock {} ms", self.elapsed);
		client_core::runlog::record("startup", &line);
		self.reported = true;
		Some(line)
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	/// The run log's destination is a process global shared with the client-core tests in the
	/// same binary, so these two tests (and those) must not run at the same time.
	static RUNLOG_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

	#[test]
	fn startup_timings_report_once_and_respect_disabled_state() {
		let _guard = RUNLOG_LOCK.lock().unwrap();
		let directory =
			std::env::temp_dir().join(format!("dsrp-startup-timings-{}", std::process::id()));
		let _ = std::fs::remove_dir_all(&directory);
		client_core::runlog::use_directory(Some(directory.clone()));

		let mut disabled = StartupTimings::new();
		disabled.record("state");
		disabled.record("ui");
		assert!(disabled.summary().is_some());
		assert_eq!(disabled.report_once(false), None);
		assert!(!disabled.reported);

		let mut enabled = StartupTimings::new();
		enabled.record("fonts");
		enabled.record("runtime");
		enabled.record("desktop");
		let summary = enabled
			.report_once(true)
			.expect("enabled startup timings report once");
		assert!(summary.starts_with("Startup total: "), "{summary}");
		assert_eq!(enabled.report_once(true), None);

		let log = std::fs::read_to_string(directory.join("dsrp-run.log"))
			.expect("run log written to the configured directory");
		assert!(log.contains("startup\t"), "{log}");
		assert!(log.contains(&summary), "{log}");

		let _ = std::fs::remove_dir_all(&directory);
		client_core::runlog::use_directory(None);
	}

	#[test]
	fn first_frame_is_recorded_once_and_stops_growth() {
		let _guard = RUNLOG_LOCK.lock().unwrap();
		let directory =
			std::env::temp_dir().join(format!("dsrp-startup-frame-{}", std::process::id()));
		let _ = std::fs::remove_dir_all(&directory);
		client_core::runlog::use_directory(Some(directory.clone()));

		let mut timings = StartupTimings::new();
		timings.record("context");
		timings.first_frame();
		timings.first_frame();
		timings.record("late");
		assert_eq!(
			timings.phases.len(),
			2,
			"only construction phases plus the frame"
		);
		assert_eq!(timings.phases[1].0, "frame");
		let line = timings
			.report_once(true)
			.expect("the frame phase closes the report");
		assert!(line.contains("wall clock "), "{line}");

		let _ = std::fs::remove_dir_all(&directory);
		client_core::runlog::use_directory(None);
	}
}
