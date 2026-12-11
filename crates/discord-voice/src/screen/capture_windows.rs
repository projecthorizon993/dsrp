use super::{
	MAX_FRAME_HEIGHT, MAX_FRAME_WIDTH, MAX_SOURCE_BYTES, MAX_SOURCE_HEIGHT, MAX_SOURCE_WIDTH,
	MAX_SOURCES, bounded_name,
};
use crate::screen::convert::Picture;
use crate::screen::{AudioChunk, RawFrame, Settings as CaptureSettings, Source, SourceId};
use std::sync::{
	Arc,
	atomic::{AtomicBool, AtomicU64, Ordering},
	mpsc::SyncSender,
};
use std::time::{Duration, Instant};
use windows_capture::{
	capture::{CaptureControl, Context, GraphicsCaptureApiHandler},
	frame::Frame,
	graphics_capture_api::{GraphicsCaptureApi, InternalCaptureControl},
	monitor::Monitor,
	settings::{
		ColorFormat, CursorCaptureSettings, DirtyRegionSettings, DrawBorderSettings,
		MinimumUpdateIntervalSettings, SecondaryWindowSettings, Settings,
	},
	window::Window,
};

#[path = "audio_windows.rs"]
mod audio;

fn monitor_id(monitor: &Monitor) -> u64 {
	u64::try_from(monitor.as_raw_hmonitor() as usize).unwrap_or(0)
}

fn window_id(window: &Window) -> u64 {
	u64::try_from(window.as_raw_hwnd() as usize).unwrap_or(0)
}

pub(crate) fn sources() -> Result<Vec<Source>, &'static str> {
	let mut sources = Vec::with_capacity(MAX_SOURCES);
	for monitor in Monitor::enumerate().map_err(|_| "Displays could not be enumerated")? {
		let (Ok(width), Ok(height)) = (monitor.width(), monitor.height()) else {
			continue;
		};
		if width == 0 || height == 0 || width > MAX_SOURCE_WIDTH || height > MAX_SOURCE_HEIGHT {
			continue;
		}
		let name = monitor
			.name()
			.or_else(|_| monitor.device_string())
			.unwrap_or_else(|_| "Display".to_owned());
		sources.push(Source {
			id: SourceId::Display(monitor_id(&monitor)),
			name: bounded_name(name),
		});
		if sources.len() == MAX_SOURCES {
			return Ok(sources);
		}
	}

	for window in Window::enumerate().map_err(|_| "Windows could not be enumerated")? {
		let Ok(title) = window.title() else {
			continue;
		};
		let (Ok(width), Ok(height)) = (window.width(), window.height()) else {
			continue;
		};
		let (Ok(width), Ok(height)) = (u32::try_from(width), u32::try_from(height)) else {
			continue;
		};
		if title.trim().is_empty()
			|| width == 0
			|| height == 0
			|| width > MAX_SOURCE_WIDTH
			|| height > MAX_SOURCE_HEIGHT
		{
			continue;
		}
		sources.push(Source {
			id: SourceId::Window(window_id(&window)),
			name: bounded_name(title),
		});
		if sources.len() == MAX_SOURCES {
			break;
		}
	}
	Ok(sources)
}

#[derive(Clone)]
struct Flags {
	frames: SyncSender<RawFrame>,
	stop: Arc<AtomicBool>,
	pending: Arc<AtomicBool>,
	next_frame: Instant,
	interval: Duration,
	settings: CaptureSettings,
}

struct Handler(Flags);

impl GraphicsCaptureApiHandler for Handler {
	type Flags = Flags;
	type Error = &'static str;

	fn new(context: Context<Self::Flags>) -> Result<Self, Self::Error> {
		Ok(Self(context.flags))
	}

	fn on_frame_arrived(
		&mut self,
		frame: &mut Frame,
		control: InternalCaptureControl,
	) -> Result<(), Self::Error> {
		if self.0.stop.load(Ordering::Acquire) {
			control.stop();
			return Ok(());
		}
		let now = Instant::now();
		if now + Duration::from_millis(2) < self.0.next_frame
			|| self.0.pending.swap(true, Ordering::AcqRel)
		{
			return Ok(());
		}
		self.0.next_frame = (self.0.next_frame + self.0.interval).max(now + self.0.interval / 2);
		let (width, height) = (frame.width(), frame.height());
		if width == 0 || height == 0 || width > MAX_SOURCE_WIDTH || height > MAX_SOURCE_HEIGHT {
			self.0.stop.store(true, Ordering::Release);
			control.stop();
			return Err("Captured picture exceeds the capture limit");
		}
		let Some(row_bytes) = (width as usize).checked_mul(4) else {
			self.0.stop.store(true, Ordering::Release);
			control.stop();
			return Err("Captured frame dimensions are invalid");
		};
		let mut buffer = frame.buffer().map_err(|_| {
			self.0.stop.store(true, Ordering::Release);
			"Captured frame could not be read"
		})?;
		let stride = buffer.row_pitch() as usize;
		let Some(source_len) = stride.checked_mul(height as usize) else {
			self.0.stop.store(true, Ordering::Release);
			return Err("Captured frame stride is invalid");
		};
		if stride < row_bytes || source_len > MAX_SOURCE_BYTES {
			self.0.stop.store(true, Ordering::Release);
			return Err("Captured frame stride exceeds the capture limit");
		}
		let source = buffer.as_raw_buffer();
		if source.len() < source_len {
			self.0.stop.store(true, Ordering::Release);
			return Err("Captured frame buffer is incomplete");
		}
		let source = &source[..source_len];
		// A picture over the sharing budget — a display above 4K, a window spanning two
		// displays, or a 4K window whose border and title bar push its rectangle past the
		// budget — is fitted into the selected quality as it is copied out, so the queue, the
		// local preview and the encoder keep that bound instead of the share failing.
		let (picture_width, picture_height) = shared_picture(self.0.settings, width, height);
		let data = if (picture_width, picture_height) == (width, height) {
			let Some(data_len) = row_bytes.checked_mul(height as usize) else {
				self.0.stop.store(true, Ordering::Release);
				return Err("Captured frame dimensions are invalid");
			};
			let mut data = Vec::with_capacity(data_len);
			for row in source.chunks_exact(stride) {
				data.extend_from_slice(&row[..row_bytes]);
			}
			data
		} else {
			let picture = Picture {
				data: source,
				width,
				height,
				stride,
			};
			match picture.scaled(picture_width, picture_height) {
				Ok(data) => data,
				Err(reason) => {
					self.0.stop.store(true, Ordering::Release);
					control.stop();
					return Err(reason);
				}
			}
		};
		if self
			.0
			.frames
			.try_send(RawFrame {
				width: picture_width,
				height: picture_height,
				stride: picture_width as usize * 4,
				data,
			})
			.is_err()
		{
			self.0.pending.store(false, Ordering::Release);
		}
		Ok(())
	}

	fn on_closed(&mut self) -> Result<(), Self::Error> {
		self.0.stop.store(true, Ordering::Release);
		Ok(())
	}
}

pub(crate) struct Capture {
	control: Option<CaptureControl<Handler, &'static str>>,
	audio: Option<audio::Audio>,
}

impl Capture {
	pub(crate) fn start(
		settings: CaptureSettings,
		frames: SyncSender<RawFrame>,
		audio: Option<tokio::sync::mpsc::Sender<AudioChunk>>,
		stop: Arc<AtomicBool>,
		ready: Arc<AtomicBool>,
		audio_epoch: Arc<AtomicU64>,
		pending: Arc<AtomicBool>,
	) -> Result<Self, &'static str> {
		if settings.width == 0
			|| settings.height == 0
			|| settings.width > MAX_FRAME_WIDTH
			|| settings.height > MAX_FRAME_HEIGHT
			|| settings.fps == 0
		{
			return Err("Invalid screen capture settings");
		}
		let mut capture = match settings.source {
			SourceId::Display(id) => {
				let monitor = Monitor::enumerate()
					.map_err(|_| "Displays could not be enumerated")?
					.into_iter()
					.find(|monitor| monitor_id(monitor) == id)
					.ok_or("Selected display is no longer available")?;
				start_item(settings, monitor, frames, stop.clone(), pending)
			}
			SourceId::Window(id) => {
				let window = Window::enumerate()
					.map_err(|_| "Windows could not be enumerated")?
					.into_iter()
					.find(|window| window_id(window) == id)
					.ok_or("Selected window is no longer available")?;
				start_item(settings, window, frames, stop.clone(), pending)
			}
			#[allow(unreachable_patterns)] // Portal may be absent from platform-scoped models.
			_ => return Err("The desktop screen picker is available only on Linux"),
		}?;
		if let Some(send) = audio {
			capture.audio = Some(audio::Audio::start(send, stop, ready, audio_epoch)?);
		}
		Ok(capture)
	}

	pub(crate) fn failed(&self) -> bool {
		self.audio.as_ref().is_some_and(audio::Audio::failed)
	}
}

trait NativeSource:
	TryInto<windows_capture::settings::GraphicsCaptureItemType> + Send + 'static
{
	fn dimensions(&self) -> Option<(u32, u32)>;
}

impl NativeSource for Monitor {
	fn dimensions(&self) -> Option<(u32, u32)> {
		self.width().ok().zip(self.height().ok())
	}
}

impl NativeSource for Window {
	fn dimensions(&self) -> Option<(u32, u32)> {
		self.width()
			.ok()
			.and_then(|width| u32::try_from(width).ok())
			.zip(
				self.height()
					.ok()
					.and_then(|height| u32::try_from(height).ok()),
			)
	}
}

/// The picture handed downstream: the captured size, or the selected quality that an
/// over-budget source is fitted into with its aspect ratio kept.
fn shared_picture(settings: CaptureSettings, width: u32, height: u32) -> (u32, u32) {
	if width <= MAX_FRAME_WIDTH && height <= MAX_FRAME_HEIGHT {
		return (width, height);
	}
	let scale = (f64::from(settings.width) / f64::from(width))
		.min(f64::from(settings.height) / f64::from(height));
	let fitted_width = (((f64::from(width) * scale).round() as u32) & !1)
		.clamp(2, settings.width.min(MAX_FRAME_WIDTH));
	let fitted_height = (((f64::from(height) * scale).round() as u32) & !1)
		.clamp(2, settings.height.min(MAX_FRAME_HEIGHT));
	(fitted_width, fitted_height)
}

fn start_item<T>(
	settings: CaptureSettings,
	item: T,
	frames: SyncSender<RawFrame>,
	stop: Arc<AtomicBool>,
	pending: Arc<AtomicBool>,
) -> Result<Capture, &'static str>
where
	T: NativeSource,
{
	let Some((width, height)) = item.dimensions() else {
		return Err("Selected source dimensions are unavailable");
	};
	// A window rectangle includes its border and title bar, so a 4K window measures more than
	// 4K. Only the source bound applies here; the captured picture is fitted into the selected
	// quality when it arrives.
	if width == 0 || height == 0 || width > MAX_SOURCE_WIDTH || height > MAX_SOURCE_HEIGHT {
		return Err("Selected screen or window is too large to share");
	}
	let flags = Flags {
		frames,
		stop,
		pending,
		next_frame: Instant::now(),
		interval: Duration::from_secs_f64(1.0 / f64::from(settings.fps)),
		settings,
	};
	let native = Settings::new(
		item,
		if settings.cursor {
			CursorCaptureSettings::Default
		} else {
			CursorCaptureSettings::WithoutCursor
		},
		// Hide the border where supported; older Windows must keep the system default.
		if GraphicsCaptureApi::is_border_settings_supported().unwrap_or(false) {
			DrawBorderSettings::WithoutBorder
		} else {
			DrawBorderSettings::Default
		},
		SecondaryWindowSettings::Default,
		MinimumUpdateIntervalSettings::Default,
		DirtyRegionSettings::Default,
		ColorFormat::Bgra8,
		flags,
	);
	let control =
		Handler::start_free_threaded(native).map_err(|_| "Screen capture could not be started")?;
	Ok(Capture {
		control: Some(control),
		audio: None,
	})
}

impl Drop for Capture {
	fn drop(&mut self) {
		self.audio.take();
		if let Some(control) = self.control.take() {
			let _ = control.stop();
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn quality(width: u32, height: u32) -> CaptureSettings {
		CaptureSettings {
			source: SourceId::Display(1),
			width,
			height,
			fps: 30,
			cursor: true,
			audio: false,
		}
	}

	#[test]
	fn over_budget_sources_fit_into_the_selected_quality() {
		assert_eq!(
			shared_picture(quality(3840, 2160), 3840, 2191),
			(3786, 2160)
		);
		assert_eq!(shared_picture(quality(1920, 1080), 5120, 1440), (1920, 540));
		assert_eq!(
			shared_picture(quality(1920, 1080), 7680, 4320),
			(1920, 1080)
		);
		assert_eq!(
			shared_picture(quality(1920, 1080), 3840, 2160),
			(3840, 2160)
		);
	}
}
