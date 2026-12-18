//! Incoming typing uses existing conversation identities, never profile or directory requests.
use client_core::State;
use model::Id;
use std::time::Instant;

fn name(state: &State, channel: Id, user: Id) -> Option<&str> {
	state
		.channels
		.iter()
		.find(|entry| entry.id == channel)
		.and_then(|entry| entry.recipients.iter().find(|entry| entry.id == user))
		.map(|user| user.name.as_str())
		.or_else(|| {
			state
				.members
				.as_ref()
				.filter(|members| members.channel == channel)
				.and_then(|members| {
					members
						.slots
						.iter()
						.flatten()
						.filter_map(|slot| match slot {
							model::MemberSlot::Person(m) => Some(m),
							_ => None,
						})
						.find(|member| member.user.id == user)
				})
				.map(|member| member.nick.as_deref().unwrap_or(&member.user.name))
		})
		.or_else(|| {
			state
				.timeline
				.iter()
				.filter(|message| message.channel == channel)
				.find_map(|message| {
					if message.author.id == user {
						Some(message.author.name.as_str())
					} else {
						message
							.mentions
							.iter()
							.find(|entry| entry.id == user)
							.map(|user| user.name.as_str())
					}
				})
		})
}

/// Text runs for the indicator; `Some(user_id)` marks a typist name rendered in the strong weight.
fn segments(state: &State, channel: Id, now: Instant) -> Option<Vec<(String, Option<Id>)>> {
	if state.selected != Some(channel) {
		return None;
	}
	let mut names = Vec::new();
	let mut count = 0;
	for user in state.typing_users(now) {
		count += 1;
		if names.len() < 3
			&& let Some(name) = name(state, channel, user)
		{
			let name: String = name
				.chars()
				.take(40)
				.map(|c| if c.is_control() { ' ' } else { c })
				.collect();
			if !name.trim().is_empty() {
				names.push((user, name));
			}
		}
	}
	if count == 0 {
		return None;
	}
	let verb = if count == 1 {
		" is typing…"
	} else {
		" are typing…"
	};
	if names.is_empty() {
		return Some(vec![(
			if count == 1 {
				"Someone is typing…".into()
			} else {
				format!("{count} people are typing…")
			},
			None,
		)]);
	}
	let others = count - names.len();
	let mut out: Vec<(String, Option<Id>)> = Vec::with_capacity(names.len() * 2 + 2);
	let last_index = names.len() - 1 + usize::from(others > 0);
	for (index, (user, name)) in names.into_iter().enumerate() {
		if index > 0 {
			out.push((
				if index == last_index { " and " } else { ", " }.into(),
				None,
			));
		}
		out.push((name, Some(user)));
	}
	if others > 0 {
		out.push((
			format!(" and {others} other{}", if others == 1 { "" } else { "s" }),
			None,
		));
	}
	out.push((verb.into(), None));
	Some(out)
}

fn typist_color(
	state: &State,
	channel: Id,
	user: Id,
	background: egui::Color32,
	fallback: egui::Color32,
) -> egui::Color32 {
	if !tweaks() {
		return fallback;
	}
	state
		.forum_author_color(channel, user, false, &[])
		.map_or(fallback, |rgb| {
			crate::design::role_name_color(rgb, background, fallback)
		})
}

#[cfg(test)]
fn label(state: &State, channel: Id, now: Instant) -> Option<String> {
	segments(state, channel, now).map(|parts| parts.into_iter().map(|(text, _)| text).collect())
}

/// Height the timeline reserves for the indicator above the composer. The conversation keeps
/// the gap on idle frames, so typing never moves messages.
pub(super) const OVERLAY_HEIGHT: f32 = 22.0;
const TEXT_SIZE: f32 = 12.5;
const DOT_RADIUS: f32 = 2.5;
const DOT_STEP: f32 = 7.0;
const DOT_PERIOD: f64 = 1.2;

/// Whether the dots pulse. Defaults on; the `no_typing_animation` preference turns it off.
///
/// A process-wide flag for the same reason as `local_time`'s exact timestamps: the indicator is
/// painted from deep inside timeline rendering, and threading a preference down to one cosine is not
/// worth the churn. Set once per frame alongside the other preference syncs.
static ANIMATE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
static TWEAKS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Whether the typing indicator is allowed to animate.
pub fn animate() -> bool {
	ANIMATE.load(std::sync::atomic::Ordering::Relaxed)
}

/// Applies [`animate`]. Called once per frame alongside the other preference syncs.
pub fn set_animate(animate: bool) {
	ANIMATE.store(animate, std::sync::atomic::Ordering::Relaxed);
}

/// Whether `typingTweaks` (role-colored typist names) is enabled.
pub fn tweaks() -> bool {
	TWEAKS.load(std::sync::atomic::Ordering::Relaxed)
}

/// Applies [`tweaks`]. Called once per frame alongside the other preference syncs.
pub fn set_tweaks(tweaks: bool) {
	TWEAKS.store(tweaks, std::sync::atomic::Ordering::Relaxed);
}

/// Whether the indicator has anything to say for this conversation right now.
pub(super) fn active(state: &State, channel: Id, now: Instant) -> bool {
	segments(state, channel, now).is_some()
}

/// Paints the indicator into `rect`, which the timeline reserves above the composer.
pub(super) fn overlay(
	ui: &mut egui::Ui,
	rect: egui::Rect,
	state: &State,
	channel: Id,
	now: Instant,
) {
	let colors = crate::design::palette(ui);
	let Some(segments) = segments(state, channel, now) else {
		return;
	};
	if !ui.is_rect_visible(rect) {
		return;
	}
	let response = ui.interact(
		rect,
		ui.make_persistent_id("typing-indicator"),
		egui::Sense::hover(),
	);
	let painter = ui.painter_at(rect);
	// Three pulsing dots, Discord style; the animation runs only while someone is typing and
	// this window has focus. A background window paints them at rest and asks for no frames.
	let focused = ui.input(|input| input.focused);
	// Animation needs both the window focused and the preference on. Without focus it would be
	// invisible anyway; the preference is what makes it stop on purpose.
	let pulsing = focused && animate();
	let time = ui.input(|input| input.time);
	let dots_left = rect.left() + DOT_RADIUS + 2.0;
	for index in 0..3 {
		let phase = (time / DOT_PERIOD - f64::from(index) * 0.18).fract();
		let pulse = if pulsing {
			(0.5 - 0.5 * (phase * std::f64::consts::TAU).cos()) as f32
		} else {
			0.5
		};
		let center = egui::pos2(dots_left + index as f32 * DOT_STEP, rect.center().y);
		painter.circle_filled(
			center,
			DOT_RADIUS - 0.5 + pulse * 0.6,
			colors.muted.gamma_multiply(0.35 + 0.65 * pulse),
		);
	}
	let text_left = dots_left + 2.0 * DOT_STEP + DOT_RADIUS + 8.0;
	let mut job = egui::text::LayoutJob::default();
	job.wrap.max_width = (rect.right() - text_left).max(0.0);
	job.wrap.max_rows = 1;
	job.wrap.break_anywhere = true;
	let strong = crate::design::semibold_family(ui.ctx());
	for (text, user) in &segments {
		job.append(
			text,
			0.0,
			egui::TextFormat {
				font_id: egui::FontId::new(
					TEXT_SIZE,
					if user.is_some() {
						strong.clone()
					} else {
						egui::FontFamily::Proportional
					},
				),
				color: match user {
					Some(user_id) => {
						typist_color(state, channel, *user_id, colors.chat, colors.text_strong)
					}
					None => colors.muted,
				},
				..Default::default()
			},
		);
	}
	let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
	let text_pos = egui::pos2(text_left, rect.center().y - galley.size().y / 2.0);
	painter.galley(text_pos, galley, colors.muted);
	response.widget_info(|| {
		let text: String = segments.iter().map(|(text, _)| text.as_str()).collect();
		egui::WidgetInfo::labeled(egui::Role::Label, true, text)
	});
	if let Some(deadline) = state.typing_deadline(now) {
		// Keep the dots moving until the earliest deadline, then go idle without repaints.
		// Unfocused, or with animation switched off, only the expiry itself is worth a frame: the
		// dots are static, so repainting every 80ms would burn a core to redraw an identical image.
		let frame = std::time::Duration::from_millis(80);
		let delay = deadline.saturating_duration_since(now);
		ui.ctx()
			.request_repaint_after(if pulsing { delay.min(frame) } else { delay });
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use client_core::{auth::AuthState, typing::Signal};
	use model::{Channel, Freshness, User};
	use std::time::{Duration, SystemTime};

	fn state() -> State {
		State {
			auth: AuthState::Authenticated,
			gateway_connected: true,
			freshness: Freshness::Fresh,
			selected: Some(Id(10)),
			user: Some(User {
				id: Id(99),
				name: "You".into(),
				avatar: None,
				webhook: false,
				kind: Default::default(),
				discriminator: 0,
				primary_guild: None,
			}),
			channels: vec![Channel {
				id: Id(10),
				guild: None,
				parent_id: None,
				kind: 1,
				position: 0,
				name: "Synthetic typing conversation".into(),
				last_message: None,
				member_list_id: None,
				tags: None,
				message_count: None,
				icon: None,
				recipients: vec![
					User {
						id: Id(1),
						name: "Alex".into(),
						avatar: None,
						webhook: false,
						kind: Default::default(),
						discriminator: 0,
						primary_guild: None,
					},
					User {
						id: Id(2),
						name: "Robin".into(),
						avatar: None,
						webhook: false,
						kind: Default::default(),
						discriminator: 0,
						primary_guild: None,
					},
					User {
						id: Id(3),
						name: "Long name\n".repeat(100),
						avatar: None,
						webhook: false,
						kind: Default::default(),
						discriminator: 0,
						primary_guild: None,
					},
				],
			}],
			..Default::default()
		}
	}

	#[test]
	fn bounded_names_and_expiry_render_without_idle_repaints_or_scope_leaks() {
		let now = Instant::now();
		let wall = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000);
		let mut state = state();
		for user in 1..=8 {
			state.observe_typing_at(
				Signal {
					channel: Id(10),
					user: Id(user),
					timestamp: 1_000,
				},
				wall,
				now,
			);
		}
		let text = label(&state, Id(10), now).unwrap();
		assert!(text.starts_with("Alex, Robin, Long name"));
		assert!(text.ends_with("and 5 others are typing…"));
		assert!(!text.contains('\n'));
		assert!(text.chars().count() < 160);
		assert!(label(&state, Id(11), now).is_none());
		for (width, focused) in [(160.0, true), (760.0, true), (760.0, false)] {
			let ctx = egui::Context::default();
			let mut row_height = None;
			for expired in [false, true] {
				let instant = if expired {
					now + Duration::from_secs(11)
				} else {
					now
				};
				for pass in 0..5 {
					let output = ctx.run_ui(
						egui::RawInput {
							focused,
							screen_rect: Some(egui::Rect::from_min_size(
								egui::Pos2::ZERO,
								egui::vec2(width, 100.0),
							)),
							..Default::default()
						},
						|ui| {
							let rect = egui::Rect::from_min_size(
								egui::pos2(0.0, 100.0 - OVERLAY_HEIGHT),
								egui::vec2(width, OVERLAY_HEIGHT),
							);
							overlay(ui, rect, &state, Id(10), instant);
							assert!(rect.width() <= width);
							assert_eq!(*row_height.get_or_insert(rect.height()), rect.height());
						},
					);
					assert!(output.platform_output.commands.is_empty());
					let rendered = output.shapes.iter().any(|shape| {
						matches!(&shape.shape,
                        egui::Shape::Text(text) if text.galley.job.text.contains("typing"))
					});
					assert_eq!(rendered, !expired);
					if pass == 4 {
						let delay = output.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
						if expired {
							assert_eq!(delay, Duration::MAX);
						} else if focused {
							// Animation frames only while the window has focus.
							assert!(delay > Duration::ZERO && delay <= Duration::from_millis(80));
						} else {
							assert!(
								delay > Duration::from_millis(80)
									&& delay <= Duration::from_secs(10),
								"an unfocused window must not ask for animation frames"
							);
						}
					}
					output.drop_without_applying_deltas();
				}
			}
		}
		state.gateway_connected = false;
		assert!(label(&state, Id(10), now).is_none());
		state.gateway_connected = true;
		state.selected = Some(Id(11));
		assert!(label(&state, Id(10), now).is_none());
		state.selected = Some(Id(10));
		state.freshness = Freshness::Stale;
		assert!(label(&state, Id(10), now).is_none());
	}

	#[test]
	fn unknown_typist_uses_generic_label_and_composer_keeps_draft_without_commands() {
		let now = Instant::now();
		let wall = SystemTime::now();
		let mut state = state();
		state.demo = true;
		let timestamp = wall
			.duration_since(SystemTime::UNIX_EPOCH)
			.unwrap()
			.as_secs();
		state.observe_typing_at(
			Signal {
				channel: Id(10),
				user: Id(8),
				timestamp,
			},
			wall,
			now,
		);
		assert_eq!(
			label(&state, Id(10), now).as_deref(),
			Some("Someone is typing…")
		);
		state.drafts.insert(Id(10), "My unsent draft".into());
		let mut messaging = crate::MessagingUi::default();
		let ctx = egui::Context::default();
		for pass in 0..3 {
			let mut commands = vec![];
			let mut output = ctx.run_ui(
				egui::RawInput {
					screen_rect: Some(egui::Rect::from_min_size(
						egui::Pos2::ZERO,
						egui::vec2(900.0, 500.0),
					)),
					..Default::default()
				},
				|ui| commands.extend(messaging.show(ui, &mut state)),
			);
			output.textures_delta.clear();
			assert!(commands.is_empty());
			assert!(output.platform_output.commands.is_empty());
			if pass > 0 {
				assert!(output.shapes.iter().any(|shape| matches!(&shape.shape,
                    egui::Shape::Text(text) if text.galley.job.text == "Someone is typing…")));
			}
			assert_eq!(state.drafts[&Id(10)], "My unsent draft");
			assert!(messaging.draft_changes.is_empty());
			output.drop_without_applying_deltas();
		}
	}

	#[test]
	fn typing_tweaks_flag_toggles_role_coloring_gate() {
		let _guard = crate::vencord_mods::FLAG_LOCK.lock().unwrap();
		let prev = tweaks();
		set_tweaks(false);
		assert!(!tweaks());
		set_tweaks(true);
		assert!(tweaks());
		set_tweaks(prev);
	}

	#[test]
	fn no_typing_animation_flag_reaches_the_dots() {
		let _guard = crate::vencord_mods::FLAG_LOCK.lock().unwrap();
		// `noTypingAnimation` inverts into the animate flag, so the two have to move together.
		let prev = animate();
		set_animate(true);
		assert!(animate());
		set_animate(false);
		assert!(!animate());
		set_animate(prev);
	}
}
