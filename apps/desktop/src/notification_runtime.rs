//! Applies notification device choices to filtered messages and explicit call ringing state.
use client_core::{State, auth::AuthState};
use model::{
	Id, PresenceStatus,
	notification_preferences::{Device, Sound},
};
use std::time::{Duration, Instant};

pub enum Alert {
	Message {
		channel: Id,
		title: String,
		body: String,
		avatar_key: String,
		image_path: Option<String>,
	},
}
struct BadgePoll {
	live: bool,
	badges: bool,
	supported: bool,
	no_system_badge: bool,
}

#[derive(Default)]
pub struct Runtime {
	sounds: crate::notification_sounds::Sounds,
	options: Device,
	was_audible: bool,
	ring: Option<((Id, Sound), Instant)>,
	badge: Option<u32>,
	badge_check: Option<Instant>,
	badge_status: &'static str,
	no_system_badge: bool,
	dm_pings: ui::vencord_mods::OnePingPerDmTracker,
	pub last_xsoverlay_payload: Option<String>,
}
impl Runtime {
	fn ring_cue(&mut self, ringing: Option<(Id, Sound)>, now: Instant) -> Option<Sound> {
		if self.ring.map(|(key, _)| key) != ringing {
			if self.ring.is_some() {
				self.sounds.stop();
			}
			self.ring = ringing.map(|key| (key, now));
			return ringing.map(|(_, cue)| cue);
		}
		if let Some(((_, cue), played)) = &mut self.ring {
			let interval = if *cue == Sound::OutgoingRing {
				crate::notification_sounds::OUTGOING_RING_INTERVAL
			} else {
				crate::notification_sounds::RING_INTERVAL
			};
			if now.duration_since(*played) >= interval {
				*played = now;
				return Some(*cue);
			}
		}
		None
	}
	pub fn clear(&mut self, window: &winit::window::Window) {
		self.sounds.stop();
		self.ring = None;
		self.dm_pings = Default::default();
		self.last_xsoverlay_payload = None;
		if self.badge.is_some_and(|count| count > 0) {
			let _ = platform::badge::set(window, 0);
		}
		self.badge = None;
	}
	fn sync_badge(
		&mut self,
		mentions: u32,
		no_system_badge: bool,
		supported: bool,
		set: impl FnOnce(u32) -> Result<(), &'static str>,
	) {
		let count = ui::vencord_mods::effective_system_badge_count(
			mentions as usize,
			no_system_badge.into(),
		) as u32;
		if supported && self.badge != Some(count) {
			self.badge_status = set(count).err().unwrap_or("");
			self.badge = Some(count);
		}
	}
	fn poll_badge(
		&mut self,
		state: &State,
		poll: BadgePoll,
		ctx: &eframe::egui::Context,
		set: impl FnOnce(u32) -> Result<(), &'static str>,
	) {
		let BadgePoll {
			live,
			badges,
			supported,
			no_system_badge,
		} = poll;
		let no_system_badge_changed = self.no_system_badge != no_system_badge;
		self.no_system_badge = no_system_badge;
		// Counts only change while frames run, so an idle window needs no badge timer: a
		// throttled frame schedules one follow-up recount, and then the window can sleep.
		let since = self.badge_check.map(|time| time.elapsed());
		if since.is_none_or(|since| since >= Duration::from_secs(1))
			|| no_system_badge_changed
			|| !badges
			|| !live
		{
			self.badge_check = Some(Instant::now());
			let pings = if live && badges {
				state
					.channels
					.iter()
					.try_fold(0u32, |total, channel| {
						if total >= 100 {
							return None;
						}
						Some(
							total
								.saturating_add(state.mention_count(channel.id))
								.min(100),
						)
					})
					.unwrap_or(100)
			} else {
				0
			};
			self.sync_badge(pings, no_system_badge, supported, set);
		} else if let Some(since) = since {
			ctx.request_repaint_after(Duration::from_secs(1).saturating_sub(since));
		}
	}
	/// Returns a coalesced desktop alert request. Sound is independent of desktop alerts.
	pub fn poll(
		&mut self,
		state: &mut State,
		ui: &mut ui::MessagingUi,
		window: &winit::window::Window,
		ctx: &eframe::egui::Context,
		fixture: bool,
	) -> Option<Alert> {
		let live = !fixture && !state.demo && state.auth == AuthState::Authenticated;
		let audible = live && ui.own_presence.status != PresenceStatus::DoNotDisturb;
		let options = ui.notification_options;
		let badges = platform::badge::supported() && options.unread_badge;
		if options != self.options || (self.was_audible && !audible) {
			self.sounds.stop();
			self.options = options;
		}
		self.was_audible = audible;
		let focused = ctx.input(|i| {
			i.focused
				&& i.viewport().visible() != Some(false)
				&& i.viewport().minimized != Some(true)
		});
		let mut alert = None;
		let mut sound = None;
		while let Some(notification) = state.take_notification() {
			let current = focused && ui.viewing_latest(notification.channel);
			let is_dm = state
				.channel(notification.channel)
				.is_some_and(|channel| channel.guild.is_none());
			if current {
				self.dm_pings.mark_read(notification.channel.0);
			}
			let dm_allowed = !is_dm
				|| current || self
				.dm_pings
				.should_alert(notification.channel.0, ui.one_ping_per_dm.into());
			let cue = if current {
				Sound::CurrentChannel
			} else {
				Sound::Message
			};
			if audible && dm_allowed {
				if ui.notifications_enabled && !current {
					let image_path = state.user.as_ref().and_then(|user| {
						crate::avatars::notification_image_path(user.id, &notification.avatar_key)
					});
					alert = Some(Alert::Message {
						channel: notification.channel,
						title: notification.sender,
						body: notification.preview,
						avatar_key: notification.avatar_key,
						image_path,
					});
				}
				if options.allows(cue) {
					sound = Some(cue);
				}
			}
		}
		if let Some(Alert::Message { title, body, .. }) = &alert {
			self.last_xsoverlay_payload =
				ui::vencord_mods::format_xsoverlay_payload(title, body, ui.xs_overlay.into());
		}
		let incoming = state.voice.incoming.filter(|id| {
			audible && state.notification_allowed(*id) && options.allows(Sound::IncomingRing)
		});
		// Dialing is explicit local feedback, like mute/camera cues; DND only silences alerts.
		let outgoing = state
			.outgoing_ring()
			.filter(|_| live && options.allows(Sound::OutgoingRing));
		let ringing = incoming
			.map(|id| (id, self.incoming_ring(ui)))
			.or_else(|| outgoing.map(|id| (id, Sound::OutgoingRing)));
		if let Some(cue) = self.ring_cue(ringing, Instant::now()) {
			sound = Some(cue);
		}
		if self.ring.is_some() {
			ctx.request_repaint_after(Duration::from_millis(250));
		}
		// Explicit previews are allowed in the offline demo and intentionally ignore automatic mute choices.
		if let Some(preview) = ui.notification_preview.take() {
			sound = Some(preview);
		}
		if let Some(sound) = sound {
			self.sounds.play(sound, options.volume, ctx);
		}
		self.poll_badge(
			state,
			BadgePoll {
				live,
				badges,
				supported: platform::badge::supported(),
				no_system_badge: ui.no_system_badge,
			},
			ctx,
			|count| platform::badge::set(window, count),
		);
		ui.notification_sound_status = if self.sounds.status().is_empty() {
			self.badge_status
		} else {
			self.sounds.status()
		};
		alert
	}

	/// Returns whether the secret ringtone should be used for incoming calls outside special events.
	#[must_use]
	pub fn use_secret_ringtone(&self, ui: &ui::MessagingUi, is_special_event: bool) -> bool {
		ui::vencord_mods::should_use_secret_ringtone(is_special_event, ui.secret_ring_tone.into())
	}

	/// Secret ringtone variant selected for an incoming call; normal when disabled.
	#[must_use]
	pub fn incoming_ring(&self, ui: &ui::MessagingUi) -> Sound {
		if !self.use_secret_ringtone(ui, false) {
			return Sound::IncomingRing;
		}
		if ui.secret_ring_tone_only_snow {
			Sound::SecretIncomingRingSnow
		} else {
			Sound::SecretIncomingRing
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn state_with_mentions(count: u32) -> State {
		let mut state = test_support::demo_state();
		let channel = state
			.channels
			.iter()
			.find(|channel| channel.guild.is_none() && channel.supports_text())
			.unwrap()
			.id;
		state
			.apply_read_state(client_core::read_state::Event::Ack {
				channel,
				message: None,
				manual: true,
				mention_count: Some(count),
				version: Some(1),
			})
			.unwrap();
		assert_eq!(state.mention_count(channel), count);
		state
	}

	#[test]
	fn ringtone_timer_repeats_each_cue_and_stops_on_clear() {
		let mut runtime = Runtime::default();
		let now = Instant::now();
		let outgoing = Some((Id(2), Sound::OutgoingRing));
		assert_eq!(runtime.ring_cue(outgoing, now), Some(Sound::OutgoingRing));
		assert_eq!(
			runtime.ring_cue(outgoing, now + Duration::from_secs(2)),
			None
		);
		assert_eq!(
			runtime.ring_cue(outgoing, now + Duration::from_secs(3)),
			Some(Sound::OutgoingRing)
		);
		let incoming = Some((Id(2), Sound::IncomingRing));
		assert_eq!(
			runtime.ring_cue(incoming, now + Duration::from_secs(3)),
			Some(Sound::IncomingRing)
		);
		assert_eq!(
			runtime.ring_cue(incoming, now + Duration::from_secs(6)),
			None
		);
		assert_eq!(
			runtime.ring_cue(incoming, now + Duration::from_secs(9)),
			Some(Sound::IncomingRing)
		);
		assert_eq!(runtime.ring_cue(None, now + Duration::from_secs(9)), None);
		assert!(runtime.ring.is_none());
		assert_eq!(runtime.ring_cue(None, now + Duration::from_secs(15)), None);
	}

	#[test]
	fn system_badge_preference_recounts_immediately_with_recent_check() {
		let ctx = eframe::egui::Context::default();
		let state = state_with_mentions(7);
		let mut runtime = Runtime::default();
		let mut applied = vec![];
		runtime.poll_badge(
			&state,
			BadgePoll {
				live: true,
				badges: true,
				supported: true,
				no_system_badge: false,
			},
			&ctx,
			|count| {
				applied.push(count);
				Ok(())
			},
		);
		for no_system_badge in [true, false] {
			runtime.badge_check = Some(Instant::now());
			runtime.poll_badge(
				&state,
				BadgePoll {
					live: true,
					badges: true,
					supported: true,
					no_system_badge,
				},
				&ctx,
				|count| {
					applied.push(count);
					Ok(())
				},
			);
		}
		assert_eq!(applied, [7, 0, 7]);
	}

	#[test]
	fn badge_poll_preserves_unread_off_not_live_and_unsupported_behavior() {
		let ctx = eframe::egui::Context::default();
		let state = state_with_mentions(7);
		for (live, badges, supported, expected) in [
			(true, false, true, Some(0)),
			(false, true, true, Some(0)),
			(true, false, false, None),
		] {
			let mut runtime = Runtime::default();
			let mut applied = vec![];
			runtime.poll_badge(
				&state,
				BadgePoll {
					live,
					badges,
					supported,
					no_system_badge: false,
				},
				&ctx,
				|count| {
					applied.push(count);
					Ok(())
				},
			);
			assert_eq!(applied.as_slice(), expected.as_slice());
		}
	}

	#[test]
	fn runtime_vencord_mods_respect_enabled_and_disabled_states() {
		let mut runtime = Runtime::default();
		let disabled = ui::MessagingUi::default();
		assert!(!runtime.use_secret_ringtone(&disabled, false));
		assert!(
			runtime
				.dm_pings
				.should_alert(77, disabled.one_ping_per_dm.into())
		);
		assert!(
			runtime
				.dm_pings
				.should_alert(77, disabled.one_ping_per_dm.into())
		);
		assert_eq!(
			ui::vencord_mods::format_xsoverlay_payload("Title", "Body", disabled.xs_overlay.into()),
			None
		);

		let mut enabled = ui::MessagingUi::default();
		enabled.secret_ring_tone = true;
		enabled.secret_ring_tone_only_snow = true;
		enabled.one_ping_per_dm = true;
		enabled.xs_overlay = true;
		assert!(runtime.use_secret_ringtone(&enabled, false));
		assert!(!runtime.use_secret_ringtone(&enabled, true));
		assert_eq!(runtime.incoming_ring(&disabled), Sound::IncomingRing);
		assert_eq!(
			runtime.incoming_ring(&enabled),
			Sound::SecretIncomingRingSnow
		);
		enabled.secret_ring_tone_only_snow = false;
		assert_eq!(runtime.incoming_ring(&enabled), Sound::SecretIncomingRing);
		assert!(
			runtime
				.dm_pings
				.should_alert(88, enabled.one_ping_per_dm.into())
		);
		assert!(
			!runtime
				.dm_pings
				.should_alert(88, enabled.one_ping_per_dm.into())
		);
		runtime.dm_pings.mark_read(88);
		assert!(
			runtime
				.dm_pings
				.should_alert(88, enabled.one_ping_per_dm.into())
		);
		assert!(
			ui::vencord_mods::format_xsoverlay_payload("Title", "Body", enabled.xs_overlay.into())
				.is_some()
		);
	}
}
