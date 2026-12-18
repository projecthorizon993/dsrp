//! A small append-only diagnostics log for events a user can report but not see.
//!
//! Gateway close codes and session-ending failures decide whether the client
//! reconnects, and the UI reports neither. The env-var diagnostics print to
//! stderr, which a windowed application has no console to write to, so these
//! events otherwise leave no trace at all. This sink records them next to the
//! client's other on-disk state so a bug report can be matched to a cause.
//!
//! Writing is best effort. A full disk, a read-only directory or a revoked
//! permission must never affect the session, so every failure here is dropped.

use std::{
	fs::OpenOptions,
	io::Write,
	path::PathBuf,
	sync::atomic::{AtomicBool, Ordering},
	sync::{OnceLock, RwLock},
	time::{SystemTime, UNIX_EPOCH},
};

const FILE_NAME: &str = "dsrp-run.log";
/// Cap the file so a long-running client cannot grow it without limit.
const MAX_BYTES: u64 = 4 * 1024 * 1024;

/// Directory the owner resolved once at startup, if logging is wanted.
fn target() -> &'static RwLock<Option<PathBuf>> {
	static TARGET: OnceLock<RwLock<Option<PathBuf>>> = OnceLock::new();
	TARGET.get_or_init(|| RwLock::new(None))
}

/// Whether noisy gateway and tooling chatter is kept out of the log (`consoleJanitor`).
static JANITOR: AtomicBool = AtomicBool::new(false);

fn janitor() -> &'static AtomicBool {
	&JANITOR
}

/// Apply the `consoleJanitor` preference. Called once per frame with the UI value.
pub fn set_console_janitor(enabled: bool) {
	janitor().store(enabled, Ordering::Relaxed);
}

/// Whether the `consoleJanitor` preference currently suppresses noisy lines.
#[must_use]
pub fn console_janitor() -> bool {
	janitor().load(Ordering::Relaxed)
}

/// Whether a line is the kind of chatter `consoleJanitor` removes.
///
/// The rule lives here, next to the sink it guards, and the UI's mod wrapper
/// delegates to it so one implementation serves both.
#[must_use]
pub fn is_noise_line(message: &str) -> bool {
	const NOISE: &[&str] = &["[GatewaySocket]", "[Experiments]", "DevTools"];
	NOISE.iter().any(|prefix| message.contains(prefix))
}

/// Point the log at `directory`, or disable it when `directory` is `None`.
///
/// The owner owns data-directory resolution, so it passes the result in rather
/// than this module growing a dependency on the store.
pub fn use_directory(directory: Option<PathBuf>) {
	if let Ok(mut target) = target().write() {
		*target = directory;
	}
}

/// Path of the active log file, for surfacing it in a bug report.
pub fn path() -> Option<PathBuf> {
	target().read().ok()?.clone()
}

/// Record one diagnostic line. Callers must not depend on this succeeding.
///
/// The timestamp is milliseconds since the Unix epoch rather than a formatted
/// date, so the log needs no date-time dependency.
pub fn record(component: &str, message: &str) {
	if console_janitor() && is_noise_line(message) {
		return;
	}
	let Ok(target) = target().read() else { return };
	let Some(directory) = target.as_ref() else {
		return;
	};
	if std::fs::create_dir_all(directory).is_err() {
		return;
	}
	let path = directory.join(FILE_NAME);
	// Rotate by truncating once the cap is reached. The log is diagnostic, so
	// losing the oldest lines beats growing the file without limit.
	if std::fs::metadata(&path).is_ok_and(|meta| meta.len() >= MAX_BYTES) {
		let _ = std::fs::write(&path, b"");
	}
	let Ok(mut file) = OpenOptions::new().create(true).append(true).open(&path) else {
		return;
	};
	let millis = SystemTime::now()
		.duration_since(UNIX_EPOCH)
		.map_or(0, |d| d.as_millis());
	// Newlines inside a message would forge extra entries in the log.
	let message = message.replace(['\r', '\n'], " ");
	let _ = writeln!(file, "{millis}\t{component}\t{message}");
}

#[cfg(test)]
mod tests {
	use super::*;

	/// `TARGET` and `JANITOR` are process globals, and cargo runs these tests on parallel
	/// threads. Without this lock one test's `use_directory` redirects the other's
	/// `record`, and each then fails to find its own file.
	static LOG_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

	fn log_directory(name: &str) -> PathBuf {
		let directory =
			std::env::temp_dir().join(format!("dsrp-runlog-{name}-{}", std::process::id()));
		let _ = std::fs::remove_dir_all(&directory);
		directory
	}

	#[test]
	fn console_janitor_keeps_noise_out_of_the_real_log() {
		let _guard = LOG_LOCK.lock().unwrap();
		let directory = log_directory("janitor");
		use_directory(Some(directory.clone()));

		set_console_janitor(false);
		assert!(!console_janitor());
		assert!(!is_noise_line("cache saved"));
		assert!(is_noise_line("[GatewaySocket] close 4004"));
		record("gateway", "[GatewaySocket] close 4004");
		record("cache", "cache saved");

		set_console_janitor(true);
		record("gateway", "[GatewaySocket] close 4004");
		record("cache", "cache saved");

		let log = std::fs::read_to_string(directory.join(FILE_NAME))
			.expect("run log written to the configured directory");
		assert_eq!(
			log.matches("[GatewaySocket] close 4004").count(),
			1,
			"{log}"
		);
		assert_eq!(log.matches("cache saved").count(), 2, "{log}");

		let _ = std::fs::remove_dir_all(&directory);
		use_directory(None);
		set_console_janitor(false);
	}

	#[test]
	fn newlines_cannot_forge_extra_entries() {
		let _guard = LOG_LOCK.lock().unwrap();
		let directory = log_directory("newline");
		use_directory(Some(directory.clone()));
		set_console_janitor(false);
		record("check", "first\nsecond");
		let log = std::fs::read_to_string(directory.join(FILE_NAME)).expect("log written");
		assert_eq!(log.lines().count(), 1, "{log}");
		assert!(log.contains("first second"), "{log}");
		let _ = std::fs::remove_dir_all(&directory);
		use_directory(None);
	}
}
