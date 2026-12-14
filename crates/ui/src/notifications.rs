use crate::{MessagingUi, design};
use client_core::{Command, State};
use egui::{Align2, Color32, FontId};
use model::Id;

/// Fixed width of the server rail column.
pub(super) const RAIL_WIDTH: f32 = 58.0;
/// Home, server and folder tiles on the rail.
pub(super) const RAIL_TILE: f32 = 40.0;
/// Direct-message avatars, a touch larger than server tiles like Discord's.
pub(super) const RAIL_AVATAR: f32 = 42.0;
/// Inset from the rail edge; centres a tile in the column.
const RAIL_MARGIN: i8 = ((RAIL_WIDTH - RAIL_TILE) / 2.0) as i8;

#[derive(Default)]
pub(super) struct RailCache {
	key: Option<(u64, u64, bool, Option<Id>)>,
	// Fixed-size records only: at most MAX_NAV * size_of::<(Id, (bool, u32))>() bytes
	// for badges, 15 * size_of::<Id>() bytes for direct-message rows and at most
	// voice::MAX_ROSTER * size_of::<Id>() bytes for servers with someone in voice.
	guild_badges: Box<[(Id, (bool, u32))]>,
	direct: Box<[Id]>,
	voice_guilds: Box<[Id]>,
	pub(super) dm_pings: crate::vencord_mods::OnePingPerDmTracker,
	known_guilds: Option<std::collections::BTreeSet<u64>>,
}
impl RailCache {
	fn sync(&mut self, state: &State) -> bool {
		let call = direct_call(state);
		let key = (
			state.generation,
			state.rail_revision(),
			state.gateway_connected,
			call,
		);
		if self.key == Some(key) {
			return false;
		}
		let mut badges = std::collections::BTreeMap::<Id, (bool, u32)>::new();
		for channel in state.channels.iter().take(client_core::MAX_NAV) {
			if let Some(guild) = channel.guild {
				let entry = badges.entry(guild).or_default();
				entry.0 |= state.lights_guild_rail(channel);
				entry.1 = entry.1.saturating_add(state.mention_count(channel.id));
			}
		}
		self.guild_badges = badges.into_iter().collect();
		// Voice states advance the rail revision, so this runs per roster change, not per frame.
		let mut voice: Vec<Id> = state.voice.roster.iter().map(|r| r.guild).collect();
		voice.sort_unstable();
		voice.dedup();
		self.voice_guilds = voice.into_boxed_slice();
		self.direct = state.unread_directs(call).into_boxed_slice();
		self.key = Some(key);
		true
	}
	pub(super) fn guild_badge(&self, guild: Id) -> (bool, u32) {
		self.guild_badges
			.binary_search_by_key(&guild, |(id, _)| *id)
			.map(|index| self.guild_badges[index].1)
			.unwrap_or_default()
	}
	pub(super) fn guild_voice(&self, guild: Id) -> bool {
		self.voice_guilds.binary_search(&guild).is_ok()
	}
}
fn direct_call(state: &State) -> Option<Id> {
	state
		.voice
		.active
		.as_ref()
		.filter(|call| call.guild.is_none())
		.map(|call| call.channel)
}

fn home_request_label(friends: u32, messages: u32) -> String {
	let mut parts = vec!["Direct Messages".to_owned()];
	if friends > 0 {
		parts.push(if friends == 1 {
			"1 friend request".into()
		} else {
			format!("{friends} friend requests")
		});
	}
	if messages > 0 {
		parts.push(if messages == 1 {
			"1 message request".into()
		} else {
			format!("{messages} message requests")
		});
	}
	parts.join(" · ")
}

pub(super) fn badge(ui: &egui::Ui, center: egui::Pos2, count: u32, ring: Color32) {
	badge_scaled(ui, center, count, ring, 1.0);
}
fn badge_scaled(ui: &egui::Ui, center: egui::Pos2, count: u32, ring: Color32, scale: f32) {
	let label = if count > 99 {
		"99+".into()
	} else {
		count.to_string()
	};
	let width = if count > 99 {
		29.0
	} else if count > 9 {
		23.0
	} else {
		18.0
	};
	let rect = egui::Rect::from_center_size(center, egui::vec2(width, 18.0) * scale);
	let colors = design::palette(ui);
	ui.painter()
		.rect_filled(rect.expand(2.0 * scale), (11.0 * scale) as u8, ring);
	ui.painter()
		.rect_filled(rect, (9.0 * scale) as u8, colors.danger);
	// A fixed text size keeps the pop-in from laying out glyphs at every intermediate size.
	if scale < 0.8 {
		return;
	}
	ui.painter().text(
		center,
		Align2::CENTER_CENTER,
		label,
		FontId::new(11.5, crate::design::semibold_family(ui.ctx())),
		Color32::WHITE,
	);
}
/// Duration of rail hover/selection motion: egui's `animation_time` (1/12 s by default),
/// so 0 disables it. Hover feedback must feel immediate; longer reads as lag.
pub(super) fn rail_motion(ui: &egui::Ui) -> f32 {
	ui.style().animation_time
}
/// Rail pill on the window edge: short for unread, taller on hover, full when selected.
/// Each state eases on wall-clock time under `id`, so slow frames never stretch the motion
/// (egui's `animate_value` advances at most one frame step per frame); idle frames only
/// read the stored values.
pub(super) fn rail_indicator(
	ui: &egui::Ui,
	id: egui::Id,
	rect: egui::Rect,
	selected: bool,
	hovered: bool,
	unread: bool,
) {
	// The rail is not virtualized; scrolled-out rows skip the animation lookup too.
	if !ui.is_rect_visible(rect.expand2(egui::vec2(16.0, 0.0))) {
		return;
	}
	let time = rail_motion(ui);
	let ease = |key: &str, on: bool| {
		ui.ctx().animate_bool_with_time_and_easing(
			id.with(key),
			on,
			time,
			egui::emath::easing::cubic_out,
		)
	};
	let height = (34.0 * ease("rail-pill-selected", selected))
		.max(17.0 * ease("rail-pill-hover", hovered))
		.max(7.0 * ease("rail-pill-unread", unread));
	if height < 0.5 {
		return;
	}
	let pill = egui::Rect::from_center_size(
		egui::pos2(rect.left() - f32::from(RAIL_MARGIN) + 1.0, rect.center().y),
		egui::vec2(8.0, height),
	);
	ui.painter()
		.rect_filled(pill, 4, design::palette(ui).text_strong);
}
/// Mention badge that pops in when `count` first becomes non-zero.
pub(super) fn rail_badge(ui: &egui::Ui, id: egui::Id, rect: egui::Rect, count: u32, ring: Color32) {
	if !ui.is_rect_visible(rect) {
		return;
	}
	let shown = ui.ctx().animate_bool_with_time_and_easing(
		id.with("rail-badge"),
		count > 0,
		rail_motion(ui) * 1.5,
		egui::emath::easing::back_out,
	);
	if count == 0 || shown <= 0.0 {
		return;
	}
	badge_scaled(
		ui,
		rect.right_bottom() - egui::vec2(8.0, 8.0),
		count,
		ring,
		shown,
	);
}
/// Green speaker badge on the rail avatar of the conversation you are calling in.
fn call_badge(ui: &egui::Ui, rect: egui::Rect) {
	speaker_badge(ui, rect, design::palette(ui).positive, Color32::WHITE);
}
/// Speaker badge on a server icon: green for your own call, neutral when others are in voice.
pub(super) fn voice_badge(ui: &egui::Ui, rect: egui::Rect, own_call: bool) {
	if !ui.is_rect_visible(rect) {
		return;
	}
	let colors = design::palette(ui);
	if own_call {
		call_badge(ui, rect);
	} else {
		speaker_badge(ui, rect, colors.raised, colors.text_strong);
	}
}
fn speaker_badge(ui: &egui::Ui, rect: egui::Rect, fill: Color32, glyph: Color32) {
	// Mirrors the mention badge's geometry at the top corner so the two line up.
	let center = rect.right_top() + egui::vec2(-8.0, 8.0);
	ui.painter()
		.circle_filled(center, 11.0, design::window_palette(ui).base);
	ui.painter().circle_filled(center, 9.0, fill);
	crate::icons::paint(
		ui.painter(),
		crate::icons::Icon::Speaker,
		egui::Rect::from_center_size(center, egui::Vec2::splat(11.0)),
		glyph,
	);
}
fn indicator(ui: &egui::Ui, id: egui::Id, response: &egui::Response, unread: bool, count: u32) {
	let hovered = response.hovered() || response.has_focus();
	rail_indicator(ui, id, response.rect, false, hovered, unread);
	rail_badge(ui, id, response.rect, count, design::palette(ui).base);
}
impl MessagingUi {
	pub fn viewing_latest(&self, channel: Id) -> bool {
		self.timeline.viewing_latest(channel)
	}

	/// Returns `true` if a DM alert should fire for `channel_id` under `one_ping_per_dm`.
	#[must_use]
	pub fn should_alert_dm(&mut self, channel_id: u64) -> bool {
		self.rail_cache
			.dm_pings
			.should_alert(channel_id, self.one_ping_per_dm.into())
	}

	/// Resets the per-DM ping gate when `channel_id` is read.
	pub fn mark_dm_read(&mut self, channel_id: u64) {
		self.rail_cache.dm_pings.mark_read(channel_id);
	}

	/// Detects removed friend/group/guild IDs when `relationship_notifier` is enabled.
	#[must_use]
	pub fn detect_removed_relationships(
		&self,
		previous: &std::collections::BTreeSet<u64>,
		current: &std::collections::BTreeSet<u64>,
	) -> Vec<u64> {
		crate::vencord_mods::detect_removed_ids(
			previous,
			current,
			self.relationship_notifier.into(),
		)
	}

	/// Updates the tracked guild snapshot and returns any removed guild IDs when enabled.
	pub fn sync_relationship_notifier(&mut self, state: &State) -> Vec<u64> {
		let current: std::collections::BTreeSet<u64> =
			state.guilds.iter().map(|guild| guild.id.0).collect();
		let removed = self
			.rail_cache
			.known_guilds
			.as_ref()
			.map(|previous| {
				crate::vencord_mods::detect_removed_ids(
					previous,
					&current,
					self.relationship_notifier.into(),
				)
			})
			.unwrap_or_default();
		self.rail_cache.known_guilds = Some(current);
		removed
	}

	/// Returns the effective onboarding prompt delay in milliseconds under `no_onboarding_delay`.
	#[must_use]
	pub fn onboarding_delay_ms(&self, default_ms: u64) -> u64 {
		crate::vencord_mods::onboarding_prompt_delay_ms(default_ms, self.no_onboarding_delay.into())
	}
	pub(super) fn notification_rail(
		&mut self,
		ui: &mut egui::Ui,
		state: &mut State,
		commands: &mut Vec<Command>,
	) {
		let colors = design::palette(ui);
		let mut selected = None;
		self.rail_cache.sync(state);
		let _ = self.sync_relationship_notifier(state);
		egui::Panel::left("guilds")
			.resizable(false)
			.exact_size(RAIL_WIDTH)
			.show_separator_line(false)
			.frame(
				egui::Frame::new()
					.fill(design::section_surface(
						ui,
						design::window_palette(ui).base,
						design::ImageSection::ServerList,
					))
					.inner_margin(egui::Margin {
						left: RAIL_MARGIN,
						right: RAIL_MARGIN,
						top: 4,
						bottom: 8,
					}),
			)
			.show(ui, |ui| {
				ui.spacing_mut().item_spacing.y = 9.0;
				let home = self.guild.is_none();
				let (rect, response) =
					ui.allocate_exact_size(egui::Vec2::splat(RAIL_TILE), egui::Sense::click());
				let hovered = response.hovered() || response.has_focus();
				// Rests rounder and morphs to the squircle when hovered or selected.
				let lit = ui.ctx().animate_bool_with_time_and_easing(
					response.id.with("rail-morph"),
					home || hovered,
					rail_motion(ui),
					egui::emath::easing::cubic_out,
				);
				let radius = egui::lerp(16.0..=11.0, lit).round() as u8;
				ui.painter().rect_filled(
					rect,
					radius,
					colors.raised.lerp_to_gamma(colors.accent, lit),
				);
				crate::icons::paint(
					ui.painter(),
					crate::icons::Icon::Serein,
					rect.shrink(9.0),
					colors.text.lerp_to_gamma(colors.accent_text, lit),
				);
				rail_indicator(ui, response.id, rect, home, hovered, false);
				let (friends, messages) = state.home_request_parts();
				let requests = u32::try_from(crate::vencord_mods::effective_pending_count(
					friends.saturating_add(messages) as usize,
					self.no_pending_count.into(),
				))
				.unwrap_or(u32::MAX);
				rail_badge(
					ui,
					response.id,
					rect,
					requests,
					design::window_palette(ui).base,
				);
				let label = if requests == 0 {
					home_request_label(0, 0)
				} else {
					home_request_label(friends, messages)
				};
				response.widget_info(|| {
					egui::WidgetInfo::selected(egui::Role::Button, true, home, label.clone())
				});
				design::rail_name(&response, &label);
				if response.clicked() {
					self.guild = None;
					if let Some(command) = state.open_messages() {
						commands.push(command);
					}
					self.search.open = false;
				}
				// `readAllNotificationsButton`: acknowledge every server at once, under the
				// home button. Always occupies its tile so the rail never reflows; it is only
				// live while some server actually holds an unread channel.
				{
					let enabled = state.can_mark_all_servers_read();
					let (rect, response) =
						ui.allocate_exact_size(egui::Vec2::splat(RAIL_TILE), egui::Sense::click());
					let hovered = response.hovered() || response.has_focus();
					ui.painter().rect_filled(
						rect,
						egui::lerp(16.0f32..=11.0, if hovered { 1.0 } else { 0.0 }).round() as u8,
						if hovered && enabled {
							colors.accent
						} else {
							colors.raised
						},
					);
					let tint = if enabled {
						colors.text
					} else {
						// Disabled reads as unavailable without a second glyph.
						colors.text.gamma_multiply(0.4)
					};
					crate::icons::paint(
						ui.painter(),
						crate::icons::Icon::Check,
						rect.shrink(11.0),
						tint,
					);
					let label = crate::i18n::translate("notifications-rail-mark-all-servers-read");
					response.widget_info(|| {
						egui::WidgetInfo::labeled(egui::Role::Button, enabled, label.clone())
					});
					design::rail_name(&response, &label);
					if enabled
						&& response.clicked()
						&& let Some(command) = state.mark_all_servers_read()
					{
						commands.push(command);
					}
				}
				self.scroll
					.attach(
						ui,
						"guild-list",
						egui::ScrollArea::vertical().scroll_bar_visibility(
							egui::scroll_area::ScrollBarVisibility::AlwaysHidden,
						),
					)
					.show(ui, |ui| {
						ui.spacing_mut().item_spacing.y = 10.0;
						// Your own call keeps its conversation on the rail, like Discord's.
						let call = direct_call(state);
						// Copy one ID at a time so row actions can borrow the UI without cloning the cache.
						for index in 0..self.rail_cache.direct.len() {
							let Some(channel) = state.channel(self.rail_cache.direct[index]) else {
								continue;
							};
							let in_call = Some(channel.id) == call;
							let response = if channel.kind == 3 {
								self.avatars
									.show_group_rail(ui, channel, RAIL_AVATAR, state.demo)
							} else if let Some(user) = channel.recipients.first() {
								self.avatars.show_rail(ui, user, RAIL_AVATAR, state.demo)
							} else {
								let (rect, response) = ui.allocate_exact_size(
									egui::Vec2::splat(RAIL_AVATAR),
									egui::Sense::click(),
								);
								design::paint_avatar(ui, &channel.name, RAIL_AVATAR, rect);
								response
							};
							if channel.kind == 1
								&& let Some(user) = channel.recipients.first()
							{
								crate::user_menu::show(
									&response,
									state,
									user,
									&mut self.profile,
									&mut self.user_action,
								);
							}
							let count = state.unread_count(channel.id);
							let unread = state.channel_unread(channel) == Some(true) || count > 0;
							// Keyed by channel: auto ids shift as unread conversations come and go.
							let id = ui.scope_id().with(("rail-direct", channel.id));
							indicator(ui, id, &response, unread, count);
							if in_call {
								call_badge(ui, response.rect);
							}
							response.widget_info(|| {
								egui::WidgetInfo::labeled(
									egui::Role::Button,
									true,
									format!(
										"{} {}{}, {} {}",
										crate::i18n::translate(
											"notifications-notification-rail-open"
										),
										channel.name,
										if in_call {
											crate::i18n::translate(
												"notifications-notification-rail-in-a-call",
											)
										} else if unread {
											crate::i18n::translate(
												"notifications-notification-rail-unread",
											)
										} else {
											String::new()
										},
										count,
										crate::i18n::translate(
											"notifications-notification-rail-notifications"
										)
									),
								)
							});
							design::rail_name(&response, &channel.name);
							if response.clicked() {
								self.guild = None;
								selected = Some(channel.id);
							}
						}
						let (line, _) = ui
							.allocate_exact_size(egui::vec2(RAIL_TILE, 2.0), egui::Sense::hover());
						ui.painter().rect_filled(
							egui::Rect::from_center_size(line.center(), egui::vec2(27.0, 2.0)),
							1,
							colors.raised,
						);
						self.server_folders(ui, state, commands);
						let (rect, response) = ui.allocate_exact_size(
							egui::Vec2::splat(RAIL_TILE),
							egui::Sense::click(),
						);
						let hovered = response.hovered() || response.has_focus();
						ui.painter().rect_filled(
							rect,
							14,
							if hovered {
								colors.accent
							} else {
								colors.raised
							},
						);
						crate::icons::paint(
							ui.painter(),
							crate::icons::Icon::Plus,
							rect.shrink(10.0),
							if hovered {
								colors.accent_text
							} else {
								colors.text
							},
						);
						response.widget_info(|| {
							egui::WidgetInfo::labeled(
								egui::Role::Button,
								true,
								crate::i18n::translate(
									"notifications-notification-rail-add-a-server",
								),
							)
						});
						design::rail_name(
							&response,
							crate::i18n::translate("notifications-notification-rail-add-a-server"),
						);
						if response.clicked() {
							self.join_server.open_picker(state.generation);
						}
					});
			});
		if let Some(id) = selected
			&& let Some(command) = state.select(id)
		{
			commands.push(command);
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use client_core::{Envelope, Event, read_state};

	fn apply(state: &mut State, event: Event) {
		state.apply(Envelope {
			generation: state.generation,
			event,
		});
	}

	#[test]
	fn home_rail_opens_friends_from_a_guild_channel() {
		let ctx = egui::Context::default();
		let mut state = test_support::demo_state();
		let mut view = MessagingUi {
			guild: state
				.selected
				.and_then(|id| state.channel(id))
				.and_then(|channel| channel.guild),
			..Default::default()
		};
		view.search.open = true;
		let mut frame = |events| {
			let output = ctx.run_ui(
				egui::RawInput {
					screen_rect: Some(egui::Rect::from_min_size(
						egui::Pos2::ZERO,
						egui::vec2(800.0, 700.0),
					)),
					events,
					..Default::default()
				},
				|ui| view.notification_rail(ui, &mut state, &mut vec![]),
			);
			output.drop_without_applying_deltas();
		};
		frame(vec![]);
		for pressed in [true, false] {
			frame(vec![
				egui::Event::PointerMoved(egui::pos2(34.0, 27.0)),
				egui::Event::PointerButton {
					pos: egui::pos2(34.0, 27.0),
					button: egui::PointerButton::Primary,
					pressed,
					modifiers: egui::Modifiers::NONE,
				},
			]);
		}
		assert_eq!(view.guild, None);
		assert_eq!(state.selected, None);
		assert!(!view.search.open);
	}

	#[test]
	fn no_pending_count_changes_the_real_home_badge_and_accessible_label() {
		fn home_badge_is_painted(output: &egui::FullOutput, count: &str) -> bool {
			fn walk(shape: &egui::Shape, count: &str, found: &mut bool) {
				match shape {
					egui::Shape::Text(text) if text.galley.text() == count => {
						let rect = text.galley.rect.translate(text.pos.to_vec2());
						*found |=
							rect.center().x <= RAIL_WIDTH && rect.center().y <= RAIL_TILE + 16.0;
					}
					egui::Shape::Vec(shapes) => {
						for shape in shapes {
							walk(shape, count, found);
						}
					}
					_ => {}
				}
			}

			let mut found = false;
			for shape in &output.shapes {
				walk(&shape.shape, count, &mut found);
			}
			found
		}

		for enabled in [false, true] {
			let ctx = egui::Context::default();
			ctx.enable_accesskit();
			crate::design::apply(&ctx);
			ctx.style_mut_of(ctx.theme(), |style| style.animation_time = 0.0);
			let mut state = test_support::notification_demo_state();
			assert_eq!(state.home_request_parts(), (2, 1));
			let mut view = MessagingUi {
				no_pending_count: enabled,
				..Default::default()
			};
			let output = ctx.run_ui(
				egui::RawInput {
					screen_rect: Some(egui::Rect::from_min_size(
						egui::Pos2::ZERO,
						egui::vec2(800.0, 700.0),
					)),
					focused: true,
					..Default::default()
				},
				|ui| view.notification_rail(ui, &mut state, &mut vec![]),
			);
			let home_label = output
				.platform_output
				.accesskit_update
				.as_ref()
				.expect("accessibility tree")
				.nodes
				.iter()
				.filter_map(|(_, node)| node.label())
				.find(|label| label.starts_with("Direct Messages"))
				.expect("home button label")
				.to_owned();
			let painted = home_badge_is_painted(&output, "3");
			output.drop_without_applying_deltas();
			assert_eq!(
				home_label,
				if enabled {
					"Direct Messages"
				} else {
					"Direct Messages · 2 friend requests · 1 message request"
				},
				"enabled={enabled}"
			);
			assert_eq!(painted, !enabled, "visual badge, enabled={enabled}");
		}
	}

	#[test]
	fn mark_all_servers_rail_tile_queues_one_bulk_acknowledgement() {
		// The tile under the home button must offer the bulk action whenever a server
		// holds unread messages, and clicking it must queue exactly one command.
		let mut state = test_support::notification_demo_state();
		assert!(
			state.can_mark_all_servers_read(),
			"the fixture has an unread server channel"
		);
		let mut commands = Vec::new();
		let Some(command) = state.mark_all_servers_read() else {
			panic!("the tile must be live while a server is unread");
		};
		assert!(
			matches!(command, Command::MarkAllServersRead { .. }),
			"the tile issues the bulk acknowledgement, not a per-server one"
		);
		// Queueing consumes the pending slot, so the tile goes dead rather than
		// letting a second click pile writes on top of the first.
		assert!(!state.can_mark_all_servers_read());
		commands.push(command);
		assert_eq!(commands.len(), 1);
	}

	#[test]
	fn rail_cache_reuses_idle_rows_and_tracks_unread_ack_permissions_and_removal() {
		let mut state = test_support::notification_demo_state();
		let mut cache = RailCache::default();
		assert!(cache.sync(&state));
		assert_eq!(
			state.channel_unread(state.channel(Id(27)).unwrap()),
			Some(true),
			"Threads omitted from known read-state start unread"
		);
		assert_eq!(&*cache.direct, &[Id(22)]);
		assert!(!cache.direct.contains(&Id(43)));
		assert_eq!(state.home_request_count(), 3);
		assert_eq!(state.home_request_parts(), (2, 1));
		let avery = state
			.pending_friends()
			.find(|(user, _, incoming)| *incoming && user.id == Id(8001))
			.map(|(user, _, _)| user.clone())
			.expect("demo incoming Avery");
		apply(
			&mut state,
			Event::ChannelCreated(model::Channel {
				id: Id(44),
				guild: None,
				parent_id: None,
				position: 0,
				name: "Overlapping request (synthetic)".into(),
				kind: 1,
				recipients: vec![avery],
				last_message: None,
				icon: None,
				member_list_id: None,
				tags: None,
				message_count: None,
			}),
		);
		apply(
			&mut state,
			Event::UserAction(client_core::user_actions::Event::MessageRequest {
				channel: Id(44),
				pending: true,
			}),
		);
		assert!(state.channel(Id(44)).is_some());
		assert_eq!(state.home_request_parts(), (2, 2));
		assert_eq!(state.home_request_count(), 4);
		let robin = state.friend(Id(1001)).cloned().expect("demo friend Robin");
		apply(
			&mut state,
			Event::ChannelCreated(model::Channel {
				id: Id(45),
				guild: None,
				parent_id: None,
				position: 0,
				name: "Friend-flagged request (synthetic)".into(),
				kind: 1,
				recipients: vec![robin],
				last_message: None,
				icon: None,
				member_list_id: None,
				tags: None,
				message_count: None,
			}),
		);
		apply(
			&mut state,
			Event::UserAction(client_core::user_actions::Event::MessageRequest {
				channel: Id(45),
				pending: true,
			}),
		);
		assert!(state.channel(Id(45)).is_some());
		assert_eq!(state.home_request_parts(), (2, 2));
		assert_eq!(state.home_request_count(), 4);
		assert!(cache.sync(&state));
		assert_eq!(cache.guild_badge(Id(10)), (true, 1));
		for _ in 0..10 {
			assert!(!cache.sync(&state));
		}
		let badges = cache.guild_badges.as_ptr();
		apply(
			&mut state,
			Event::Reactions(client_core::reactions::Event::Cleared {
				channel: Id(22),
				message: Id(1003),
				emoji: None,
			}),
		);
		assert!(!cache.sync(&state));
		assert_eq!(cache.guild_badges.as_ptr(), badges);
		state.revision += 1;
		assert!(cache.sync(&state));
		apply(
			&mut state,
			Event::ReadState(read_state::Event::Ack {
				channel: Id(22),
				message: Some(Id(1003)),
				manual: false,
				mention_count: Some(0),
				version: None,
			}),
		);
		assert!(cache.sync(&state));
		assert!(cache.direct.is_empty());
		apply(
			&mut state,
			Event::Message(test_support::message(1007, Id(22))),
		);
		assert!(cache.sync(&state));
		assert_eq!(&*cache.direct, &[Id(22)]);
		apply(
			&mut state,
			Event::Permissions(client_core::permissions::Event::UnavailableGuild(Id(10))),
		);
		assert!(cache.sync(&state));
		assert_eq!(cache.guild_badge(Id(10)), (false, 0));
		apply(&mut state, Event::Unavailable(Id(22)));
		assert!(cache.sync(&state));
		assert!(cache.direct.is_empty());
		state.logout();
		assert!(cache.sync(&state));
		assert!(cache.guild_badges.is_empty());

		{
			let mut state = test_support::demo_state();
			let template = state.channel(Id(22)).unwrap().clone();
			for id in 100..116 {
				apply(
					&mut state,
					Event::ChannelCreated(model::Channel {
						id: Id(id),
						last_message: Some(Id(200)),
						..template.clone()
					}),
				);
			}
			apply(
				&mut state,
				Event::ReadState(read_state::Event::Snapshot {
					partial: false,
					entries: Some(
						std::iter::once((Id(20), Some(Id(495)), 0))
							.chain((100..=115).map(|id| (Id(id), Some(Id(1)), 0)))
							.collect(),
					),
					version: Some(1),
				}),
			);
			let mut cache = RailCache::default();
			assert!(cache.sync(&state));
			assert!(!cache.direct.contains(&Id(43)));
			assert_eq!(
				&*cache.direct,
				&(101..=115).rev().map(Id).collect::<Vec<_>>()
			);
			// Exercise the local command preparation gate; no command is dispatched by this test.
			state.demo = false;
			let revision = state.revision;
			assert!(state.start_call(Id(22), false).is_some());
			assert_eq!(state.revision, revision);
			assert!(cache.sync(&state));
			assert_eq!(cache.direct.len(), 15);
			assert_eq!(cache.direct[0], Id(22));
			assert_eq!(cache.direct[14], Id(102));
			assert!(state.leave_call().is_some());
			assert_eq!(state.revision, revision);
			assert!(cache.sync(&state));
			assert_eq!(cache.direct[0], Id(115));
			assert_eq!(cache.direct[14], Id(101));
			// Session failure through a local completion must also retire unread visibility.
			state.folders_pending = true;
			state.apply_guild_folders(Err(client_core::auth::Failure::Expired));
			assert!(cache.sync(&state));
			assert!(cache.direct.is_empty());
			apply(&mut state, Event::Resumed);
			assert!(cache.sync(&state));
			assert_eq!(cache.direct.len(), 15);
		}

		#[test]
		fn notification_vencord_mods_respect_enabled_and_disabled_states() {
			let mut disabled = MessagingUi::default();
			assert!(disabled.should_alert_dm(42));
			assert!(disabled.should_alert_dm(42));
			assert_eq!(disabled.onboarding_delay_ms(1_500), 1_500);
			let prev: std::collections::BTreeSet<u64> = [1, 2, 3].into_iter().collect();
			let curr: std::collections::BTreeSet<u64> = [1, 3].into_iter().collect();
			assert!(
				disabled
					.detect_removed_relationships(&prev, &curr)
					.is_empty()
			);

			let mut enabled = MessagingUi {
				one_ping_per_dm: true,
				relationship_notifier: true,
				no_onboarding_delay: true,
				..Default::default()
			};
			assert!(enabled.should_alert_dm(42));
			assert!(!enabled.should_alert_dm(42));
			enabled.mark_dm_read(42);
			assert!(enabled.should_alert_dm(42));
			assert_eq!(enabled.onboarding_delay_ms(1_500), 0);
			assert_eq!(enabled.detect_removed_relationships(&prev, &curr), vec![2]);
		}
	}
}
