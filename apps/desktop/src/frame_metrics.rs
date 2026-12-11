//! Opt-in frame callback timing diagnostics and `--demo-frame-sample` reporting.

use eframe::egui;
use std::time::{Duration, Instant};

pub(crate) fn parse_frame_sample(
	demo: bool,
	value: &str,
) -> Result<(Duration, Duration), &'static str> {
	let invalid = "Use --demo --demo-friends --demo-frame-sample=WARMUP,SAMPLE (whole seconds, warmup 1..600, sample 1..600)";
	let (warmup, sample) = value
		.strip_prefix('=')
		.and_then(|value| value.split_once(','))
		.ok_or(invalid)?;
	let warmup = warmup.parse::<u64>().map_err(|_| invalid)?;
	let sample = sample.parse::<u64>().map_err(|_| invalid)?;
	if !demo || !(1..=600).contains(&warmup) || !(1..=600).contains(&sample) {
		return Err(invalid);
	}
	Ok((Duration::from_secs(warmup), Duration::from_secs(sample)))
}

pub(crate) struct FrameSample {
	pub(crate) ready: Instant,
	duration: Duration,
	started: Option<Instant>,
	pub(crate) complete: bool,
}

/// Opt-in aggregate callback wall time; excludes tessellation/presentation, not a CPU timer.
/// Sample mode emits two bounded records and never schedules repaints.
pub(crate) struct FrameMetrics {
	enabled: bool,
	started: Option<Instant>,
	pub(crate) sample: Option<FrameSample>,
	pub(crate) frames: u64,
	inputless: u64,
	viewport_focused: u64,
	search_focused: u64,
	viewport_size: Option<[f32; 2]>,
	pixels_per_point: f32,
	max_micros: u64,
	buckets: [u64; 8],
	pub(crate) reflows: (u64, u64),
}

impl Default for FrameMetrics {
	fn default() -> Self {
		Self::new(None)
	}
}

impl FrameMetrics {
	pub(crate) fn new(sample: Option<(Duration, Duration)>) -> Self {
		Self {
			enabled: sample.is_some()
				|| std::env::var_os("SEREIN_FRAME_DIAGNOSTICS").is_some_and(|v| v == "1"),
			started: None,
			sample: sample.map(|(warmup, duration)| FrameSample {
				ready: Instant::now() + warmup,
				duration,
				started: None,
				complete: false,
			}),
			frames: 0,
			inputless: 0,
			viewport_focused: 0,
			search_focused: 0,
			viewport_size: None,
			pixels_per_point: 0.0,
			max_micros: 0,
			buckets: [0; 8],
			reflows: (0, 0),
		}
	}

	pub(crate) fn sample_active_at(&mut self, now: Instant) -> bool {
		let viewport_size = self.viewport_size;
		let pixels_per_point = self.pixels_per_point;
		let Some(sample) = &mut self.sample else {
			return true;
		};
		if sample.complete || now < sample.ready {
			return false;
		}
		let started = *sample.started.get_or_insert_with(|| {
			Self::sample_record(serde_json::json!({
				"serein_frame_sample": "start",
				"viewport_size": viewport_size,
				"pixels_per_point": pixels_per_point,
			}));
			now
		});
		let elapsed = now.duration_since(started);
		if elapsed < sample.duration {
			return true;
		}
		sample.complete = true;
		Self::sample_record(serde_json::json!({
			"serein_frame_sample": "complete",
			"elapsed_ms": elapsed.as_millis(),
			"callbacks": self.frames,
			"without_input": self.inputless,
			"viewport_focused": self.viewport_focused,
			"search_focused": self.search_focused,
			"viewport_size": viewport_size,
			"pixels_per_point": pixels_per_point,
			"callback_wall_us_limits": [1000, 2000, 4000, 8000, 16000, 32000, 64000],
			"callback_wall_us_buckets": self.buckets,
			"max_callback_wall_us": self.max_micros,
		}));
		false
	}

	fn sample_record(record: serde_json::Value) {
		use std::io::Write;
		let mut output = std::io::stdout().lock();
		let _ = writeln!(output, "{record}");
		let _ = output.flush();
	}

	pub(crate) fn begin(&mut self, ctx: &egui::Context, search_focused: bool) {
		self.started = None;
		if !self.enabled {
			return;
		}
		if self.sample.is_some() {
			self.viewport_size = ctx.input(|i| {
				i.viewport()
					.inner_rect
					.map(|rect| [rect.width(), rect.height()])
			});
			self.pixels_per_point = ctx.pixels_per_point();
		}
		let now = Instant::now();
		if self.sample_active_at(now) {
			self.started = Some(now);
			self.inputless += u64::from(ctx.input(|i| i.events.is_empty()));
			self.viewport_focused += u64::from(ctx.input(|i| i.focused));
			self.search_focused += u64::from(search_focused);
		}
	}

	pub(crate) fn finish(&mut self) {
		if let Some(started) = self.started.take() {
			let micros = started.elapsed().as_micros();
			let bucket = [1000, 2000, 4000, 8000, 16000, 32000, 64000]
				.partition_point(|limit| *limit < micros);
			self.buckets[bucket] += 1;
			self.max_micros = self
				.max_micros
				.max(u64::try_from(micros).unwrap_or(u64::MAX));
			self.frames += 1;
		}
	}
}

impl Drop for FrameMetrics {
	fn drop(&mut self) {
		if self.enabled && self.sample.is_none() {
			use std::io::Write;
			let _ = writeln!(
				std::io::stderr(),
				// Preserve the legacy diagnostic label; elapsed callback time is wall time.
				"[Serein frames] callbacks={} without_input={} cpu_us_buckets(1000,2000,4000,8000,16000,32000,64000,above)={:?} reflows(total,consecutive)={:?}",
				self.frames,
				self.inputless,
				self.buckets,
				self.reflows
			);
		}
	}
}
