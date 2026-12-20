use crate::design::LazyHover;
use crate::markdown::{FormatCache, Formatted, discord_url};
use client_core::State;
use egui::RichText;
use model::{Id, Message};
use std::{
	collections::{BTreeMap, BTreeSet},
	hash::{DefaultHasher, Hash, Hasher},
};

#[derive(Clone, Copy)]
enum TargetReveal {
	StayIfVisible,
	Center,
}

const REVEAL_SCROLL_SECS: f32 = 0.3;
/// Smooth return to the live edge from the jump-to-present control.
const PRESENT_SCROLL_SECS: f32 = 0.32;
/// Screens of history a reader must leave behind before the control appears.
const PRESENT_CONTROL_SCREENS: f32 = 6.0;

#[derive(Clone, Copy)]
struct RevealScroll {
	target: Id,
	from: f32,
	elapsed: f32,
}

#[derive(Default)]
pub struct TimelineView {
	polls: crate::polls::Cards,
	pub(super) poll_action: Option<(Id, client_core::polls::Action)>,
	pub(super) forward_request: Option<Id>,
	pub(super) sticker_request: Option<Id>,
	pub(super) browse_sticker: Option<model::Sticker>,
	pub(super) component_viewing: Option<(Id, u64)>,
	pub(super) components: crate::components::Components,
	pub(super) component_action: Option<crate::components::Action>,
	/// A private command response the reader dismissed this frame.
	pub(super) dismiss_ephemeral: Option<Id>,
	pub(super) extension_actions: std::sync::Arc<Vec<crate::extensions_ui::MenuAction>>,
	pub(super) extension_request: Option<(crate::extensions_ui::MenuAction, String)>,
	pub(super) user_action: Option<crate::user_menu::Action>,
	pub(super) restore_pending: Option<String>,
	pub(super) cancel_upload: bool,
	pending_heights: BTreeMap<String, f32>,
	pub(super) hide_media_links: bool,
	pub(super) instant_scrolling: bool,
	applied_hide_media_links: bool,
	pub(super) compact_messages: bool,
	applied_compact_messages: bool,
	pub(super) gif_favorite: Option<model::Gif>,
	pub(super) invite_requests: Vec<String>,
	pub(super) invite_action: Option<crate::invites::Action>,
	pub(super) edit_started: bool,
	pub(super) reply_started: bool,
	pub(super) quick_delete: Option<(Id, Id)>,
	pub(super) channel_reference: Option<Id>,
	pub(super) channel_reference_load: Option<Id>,
	pub(super) pending_channel_reference: Option<Id>,
	pub(super) reply_target: Option<Id>,
	pending_reveal: Option<TargetReveal>,
	reveal_scroll: Option<RevealScroll>,
	/// Animated return to the live edge: offset it started from and elapsed seconds.
	present_scroll: Option<(f32, f32)>,
	/// Where the jump-to-present control was painted this frame, for hit tests in tests.
	pub(super) present_control: Option<egui::Rect>,
	highlighted: Option<(Id, f64)>,
	target_browsing: bool,
	hold_read_ack: bool,
	initial_read_checked: bool,
	pub(super) unread_jump: bool,
	pub(super) load_newer: bool,
	pub(super) mark_read: Option<Id>,
	pub(super) mark_unread: Option<Id>,
	pub(super) auto_read_attempt: Option<Id>,
	at_current_latest: bool,
	/// The unread banner was raised during this visit; it stays until the reader leaves.
	unread_session: bool,
	/// Newest live-edge message the reader had on screen at the bottom during this visit.
	seen_latest: Option<Id>,
	/// Channel left this frame and the message to acknowledge there.
	pub(super) leave_read: Option<(Id, Id)>,
	/// The reader dismissed the unread banner while this was the channel's latest message.
	unread_dismissed: Option<Option<Id>>,
	/// The unread banner asked to acknowledge this channel up to its latest message.
	pub(super) mark_channel_read: Option<Id>,
	pub(super) reaction_picker: Option<(Id, egui::Rect, egui::Id)>,
	pub(super) reaction: Option<(Id, Option<model::ReactionEmoji>)>,
	pub(super) reaction_users: Option<(Id, model::ReactionEmoji, bool)>,
	/// Hover-bar reactions, most used first; `None` uses the defaults.
	pub(super) quick_reactions: Option<Vec<&'static str>>,
	/// Explicit preset for the double-click gesture; `None` disables it.
	pub(super) double_click_reaction: Option<&'static str>,
	pub(super) message_click_actions: bool,
	pub(super) show_all_message_buttons: bool,
	pub(super) irc_colors: bool,
	pub(super) better_role_dot: bool,
	pub(super) force_owner_crown: bool,
	pub(super) show_me_your_name: bool,
	pub(super) user_messages_pronouns: bool,
	pub(super) no_blocked_messages: bool,
	applied_no_blocked_messages: bool,
	pub(super) no_unblock_to_jump: bool,
	pub(super) quick_mention: bool,
	pub(super) quick_mention_insert: Option<String>,
	pub(super) quick_reply: bool,
	quick_reply_index: Option<usize>,
	pub(super) mention_avatars: bool,
	pub(super) view_raw: bool,
	pub(super) message_link_embeds: bool,
	pub(super) message_logger: bool,
	message_log: crate::vencord_mods::MessageLogger,
	pub(super) valid_reply: bool,
	reply_preview_cache: BTreeMap<Id, String>,
	pub(super) valid_user: bool,
	pub(super) super_reaction_tweaks: bool,
	pub(super) theme_attributes: bool,
	pub(super) image_zoom: bool,
	viewer_zoom: f32,
	viewer_lens_radius: f32,
	pub(super) unlocked_avatar_zoom: bool,
	pub(super) color_sighted: bool,
	pub(super) show_timeout_duration: bool,
	pub(super) silent_typing: bool,
	pub(super) i_love_spam: bool,
	applied_i_love_spam: bool,
	pub(super) add_attachments: bool,
	pub(super) full_user_in_chatbox: bool,
	pub(super) voice_messages: bool,
	/// A quick reaction the reader added this frame, for the usage ranking.
	pub(super) quick_reaction_used: Option<&'static str>,
	/// Requested pin change: channel, message, pinned.
	pub(super) pin_request: Option<(Id, Id, bool)>,
	/// Requested new thread: parent channel and the message that starts it.
	pub(super) thread_request: Option<(Id, Id)>,
	/// Channel whose Threads dialog a system row asked to open.
	pub(super) threads_request: Option<Id>,
	/// The starter message shown as a pseudo-row at the top of an exhausted thread.
	starter_row: Option<Id>,
	suppressed_deleted_highlight: BTreeSet<Id>,
	pub(super) remove_preserved: Option<Id>,
	toolbar: Option<(Id, egui::Rect)>,
	copy_feedback: Option<(egui::Id, f64)>,
	heights: BTreeMap<Id, (u64, f32)>,
	// Heights can remain resize estimates; only these bounded active-row IDs were
	// measured with the current dimensions and state revision.
	measured_rows: BTreeSet<Id>,
	#[cfg(test)]
	leading_rendered: usize,
	pub(super) reflow_frames: u64,
	pub(super) consecutive_reflows: u64,
	width: f32,
	rows: Vec<(Id, f32)>,
	revision: u64,
	layout_fingerprint: u64,
	channel: Option<Id>,
	anchor: Option<(Id, f32)>,
	scroll_offset: f32,
	following: bool,
	formatted: FormatCache,
	pending_formatted: FormatCache,
	// A fingerprint of the revealed content prevents a reload that resets model revisions from
	// revealing edits, without cloning payloads. Pruned with the active window: at most 500 records.
	revealed: BTreeMap<Id, Revealed>,
	pub(super) viewing: Option<(Id, Id)>,
	embed_viewing: Option<(Id, u64, model::Attachment)>,
	/// Fixture-only: viewer to open once its message has arrived in the timeline.
	pending_viewer: Option<(Id, Id)>,
	pub(super) download: crate::attachments::DownloadUi,
	pub(super) audio: crate::audio::AudioUi,
	pub(super) video: crate::video::VideoUi,
	pub(super) opening: Option<String>,
	pub(super) browser_opening: Option<String>,
	text_size: f32,
	font_revision: (usize, usize, u32),
	scale: f32,
	pub(super) load_older: bool,
	pub(super) latest: bool,
	pub(super) visible_authors: Vec<Id>,
	jump: bool,
	unread_boundary: Option<Id>,
}
struct Revealed {
	/// Fingerprint of the content, embeds and attachments that were revealed.
	content: u64,
	text: u32,
	media: bool,
}
impl Revealed {
	fn fingerprint(message: &Message) -> u64 {
		let mut hasher = DefaultHasher::new();
		message.content.hash(&mut hasher);
		message.embeds.hash(&mut hasher);
		message.attachments.hash(&mut hasher);
		hasher.finish()
	}
	fn new(message: &Message, text: u32, media: bool) -> Self {
		Self {
			content: Self::fingerprint(message),
			text,
			media,
		}
	}
	fn matches(&self, message: &Message) -> bool {
		self.content == Self::fingerprint(message)
	}
}
pub fn visible_range(rows: &[(Id, f32)], min: f32, max: f32) -> (usize, usize, f32) {
	let mut top = 0.0;
	let mut first = 0;
	while first < rows.len() && top + rows[first].1 <= min {
		top += rows[first].1;
		first += 1;
	}
	let mut end = first;
	let mut bottom = top;
	while end < rows.len() && bottom < max {
		bottom += rows[end].1;
		end += 1;
	}
	(first, end, top)
}
fn channel_welcome(ui: &mut egui::Ui, channel: &model::Channel, height: f32) {
	let colors = crate::design::palette(ui);
	let width = (ui.available_width() - 32.0).max(1.0);
	let heading = egui::WidgetText::from(
		crate::design::semibold(
			ui,
			crate::i18n::translate_args(
				"timeline-channel-welcome-title",
				&[("channel", &channel.name)],
			),
			28.0,
		)
		.color(colors.text_strong),
	)
	.into_galley(
		ui,
		Some(egui::TextWrapMode::Wrap),
		width,
		egui::TextStyle::Heading,
	);
	let description = egui::WidgetText::from(
		RichText::new(crate::i18n::translate(
			"timeline-channel-welcome-this-is-the-beginning-of-the-conversation",
		))
		.color(colors.muted),
	)
	.into_galley(
		ui,
		Some(egui::TextWrapMode::Wrap),
		width,
		egui::TextStyle::Body,
	);
	// Scroll contents have unbounded available height. Use the finite viewport and
	// measured, wrapped text so short channels sit above the composer at every width.
	let content_height = 32.0 + 64.0 + 16.0 + heading.size().y + 8.0 + description.size().y;
	ui.add_space((height - content_height).max(0.0));
	egui::Frame::NONE
		.inner_margin(egui::Margin::same(16))
		.show(ui, |ui| {
			let (badge, _) = ui.allocate_exact_size(egui::Vec2::splat(64.0), egui::Sense::hover());
			ui.painter()
				.circle_filled(badge.center(), 32.0, colors.raised);
			crate::icons::paint(
				ui.painter(),
				match channel.kind {
					5 => crate::icons::Icon::Megaphone,
					10..=12 => crate::icons::Icon::Thread,
					_ => crate::icons::Icon::Hash,
				},
				badge.shrink(14.0),
				colors.text_strong,
			);
			ui.add_space(16.0);
			ui.add(egui::Label::new(heading));
			ui.add_space(8.0);
			ui.add(egui::Label::new(description));
		});
}

fn loading_messages(ui: &mut egui::Ui) {
	let colors = crate::design::palette(ui);
	let height = ui.available_height();
	let (rect, response) = ui.allocate_exact_size(
		egui::vec2(ui.available_width(), height),
		egui::Sense::hover(),
	);
	response.widget_info(|| {
		egui::WidgetInfo::labeled(
			egui::Role::Label,
			false,
			crate::i18n::translate("timeline-loading-messages-loading-messages"),
		)
	});
	let painter = ui.painter().with_clip_rect(ui.clip_rect().intersect(rect));
	let fill = colors.muted.gamma_multiply(0.22);
	let text_width = (rect.width() - 88.0).clamp(0.0, 480.0);
	let rows = (height / 68.0).ceil().clamp(0.0, 128.0) as usize;
	for (index, length) in [0.85, 0.65, 0.95, 0.55]
		.into_iter()
		.cycle()
		.take(rows)
		.enumerate()
	{
		let origin = rect.min + egui::vec2(16.0, 12.0 + index as f32 * 68.0);
		painter.circle_filled(origin + egui::vec2(20.0, 20.0), 20.0, fill);
		for (y, width, height) in [
			(0.0, text_width.min(96.0), 12.0),
			(22.0, text_width * length, 10.0),
			(40.0, text_width * length * 0.7, 10.0),
		] {
			painter.rect_filled(
				egui::Rect::from_min_size(origin + egui::vec2(56.0, y), egui::vec2(width, height)),
				4,
				fill,
			);
		}
	}
}
fn ease_out_cubic(t: f32) -> f32 {
	let rest = 1.0 - t;
	1.0 - rest * rest * rest
}
fn centered_offset(rows: &[(Id, f32)], id: Id, viewport_h: f32, packed: f32) -> f32 {
	let row_top = anchor_offset(rows, id, 0.0);
	let row_h = rows
		.iter()
		.find(|(row, _)| *row == id)
		.map_or(0.0, |(_, height)| *height);
	(row_top - (viewport_h - row_h.min(viewport_h)) * 0.5)
		.clamp(0.0, (packed - viewport_h).max(0.0))
}
fn anchor_offset(rows: &[(Id, f32)], id: Id, inset: f32) -> f32 {
	if rows.is_empty() {
		return 0.0;
	}
	// Keep the next surviving message at the top; fall back to the previous one at the end.
	let index = rows
		.partition_point(|(row, _)| *row < id)
		.min(rows.len() - 1);
	let within = if rows[index].0 == id {
		// A short bottom-aligned page stores leading space as a negative inset.
		// Keep that space when older rows arrive; only the final scroll offset is nonnegative.
		inset.min(rows[index].1.max(0.0))
	} else {
		0.0
	};
	(rows[..index].iter().map(|(_, height)| *height).sum::<f32>() + within).max(0.0)
}
fn layout_key(message: &Message) -> u64 {
	// A layout fingerprint only; spoiler visibility uses exact text instead.
	let mut key = DefaultHasher::new();
	message.content.hash(&mut key);
	for user in &message.mentions {
		user.id.hash(&mut key);
		user.name.hash(&mut key);
	}
	message.author.name.hash(&mut key);
	message.author.kind.hash(&mut key);
	message.author.webhook.hash(&mut key);
	message.edited.hash(&mut key);
	message.reply_to.hash(&mut key);
	if let Some(interaction) = &message.interaction {
		interaction.user.id.hash(&mut key);
		interaction.user.name.hash(&mut key);
		interaction.command.hash(&mut key);
	}
	message.forwarded.hash(&mut key);
	message.reply_deleted.hash(&mut key);
	message.unsupported.hash(&mut key);
	message.extra_content.hash(&mut key);
	message.poll.hash(&mut key);
	message.sticker_items.hash(&mut key);
	message.components.hash(&mut key);
	message.kind.hash(&mut key);
	message.attachments.hash(&mut key);
	message.embeds.hash(&mut key);
	message.embeds_suppressed.hash(&mut key);
	match message.reactions.as_deref() {
		Some(reactions) => {
			true.hash(&mut key);
			for reaction in reactions {
				reaction.emoji.hash(&mut key);
			}
		}
		None => false.hash(&mut key),
	}
	key.finish()
}
pub(crate) const MESSAGE_LINE: f32 = 22.0;

/// Widest author name in a compact row; the body takes the rest beside it.
pub(crate) fn compact_author_width(available: f32) -> f32 {
	(available * 0.35).clamp(72.0, 150.0)
}

/// Match the first body-text baseline, including custom fonts and reading text sizes.
pub(crate) fn compact_header(
	ui: &mut egui::Ui,
	width: f32,
	font: egui::FontId,
	add: impl FnOnce(&mut egui::Ui),
) {
	let body = ui.painter().layout_no_wrap(
		" ".into(),
		egui::TextStyle::Body.resolve(ui.style()),
		egui::Color32::TRANSPARENT,
	);
	let header = ui
		.painter()
		.layout_no_wrap(" ".into(), font, egui::Color32::TRANSPARENT);
	let offset = body.rows[0].glyphs[0].pos.y - header.rows[0].glyphs[0].pos.y;
	let at = ui.next_widget_position();
	let mut header_ui = ui.new_child(
		egui::UiBuilder::new()
			.max_rect(egui::Rect::from_min_size(
				at + egui::vec2(0.0, offset),
				egui::vec2(width, body.size().y),
			))
			.layout(egui::Layout::left_to_right(egui::Align::Min)),
	);
	add(&mut header_ui);
	let used = header_ui.min_rect();
	// Negative font offsets must not move the next column's origin above this row.
	ui.advance_cursor_after_rect(egui::Rect::from_min_size(
		at,
		egui::vec2(
			used.width(),
			body.size().y.max(used.height()).max(used.bottom() - at.y),
		),
	));
}
const GROUPED_ROW_SAVINGS: f32 = 52.0;

/// Space above a new message group: cozy by default, tighter when compact spacing is on.
pub(crate) fn group_gap(compact_messages: bool) -> i8 {
	if compact_messages { 4 } else { 10 }
}

fn reserved_chrome(ui: &egui::Ui, message: &Message, width: f32) -> f32 {
	let reactions = crate::reactions::estimated_height(
		ui,
		message.reactions.as_deref(),
		(width - 88.0).max(40.0),
	);
	let components = 40.0 * (message.components.len().min(5) as f32);
	let stickers = 160.0 * (message.sticker_items.len().min(4) as f32);
	reactions
		+ components
		+ stickers
		+ message
			.poll
			.as_ref()
			.map_or(0.0, |p| 140.0 + 64.0 * p.answers.len() as f32)
}

pub(crate) fn fill_header_line(ui: &mut egui::Ui, compact: bool, text_line: egui::Rect) {
	let slack = MESSAGE_LINE - text_line.height();
	if !compact && slack > 0.0 && ui.min_rect().bottom() - text_line.bottom() < 1.0 {
		ui.expand_to_include_y(text_line.bottom() + slack);
	}
}
// Discord snowflakes carry milliseconds since 2015-01-01. All u64 IDs fit time's range.
fn timestamp(id: Id) -> time::OffsetDateTime {
	crate::local_time::local(
		time::OffsetDateTime::from_unix_timestamp(((id.0 >> 22) / 1000) as i64 + 1_420_070_400)
			.expect("snowflake timestamp is in range"),
	)
}

/// Whether a replied-message preview carries the time it was sent. See [`reply_timestamps`].
static REPLY_TIMESTAMPS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Whether the quoted message's sent time is shown on a reply preview.
///
/// A process-wide flag for the same reason as `local_time`'s exact timestamps: the reply row is
/// painted from inside `TimelineView`, which has no route to the saved preferences. Set once per
/// frame alongside the other preference syncs.
pub fn reply_timestamps() -> bool {
	REPLY_TIMESTAMPS.load(std::sync::atomic::Ordering::Relaxed)
}

/// Applies [`reply_timestamps`]. Called once per frame alongside the other preference syncs.
pub fn set_reply_timestamps(reply: bool) {
	REPLY_TIMESTAMPS.store(reply, std::sync::atomic::Ordering::Relaxed);
}

static MENTION_AVATARS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn mention_avatars() -> bool {
	MENTION_AVATARS.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn set_mention_avatars(enabled: bool) {
	MENTION_AVATARS.store(enabled, std::sync::atomic::Ordering::Relaxed);
}

static VALID_USER: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn valid_user() -> bool {
	VALID_USER.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn set_valid_user(enabled: bool) {
	VALID_USER.store(enabled, std::sync::atomic::Ordering::Relaxed);
}

/// A clock today, a date before it. Local time, never a relative phrase: a preview sits above the
/// message it quotes, and "2 hours ago" there is stale the moment the conversation moves on.
///
/// Shared with the unread banner so the two cannot drift into different formats.
pub(crate) fn short_time(id: Id) -> String {
	let at = timestamp(id);
	let clock = format!("{:02}:{:02}", at.hour(), at.minute());
	if at.date() == crate::local_time::now().date() {
		clock
	} else {
		format!("{} {}, {clock}", at.month(), at.day())
	}
}
/// Discord's Nitro boost pink; not part of any theme palette.
const BOOST: egui::Color32 = egui::Color32::from_rgb(0xff, 0x73, 0xfa);
/// Gutter glyph and tint for a system message type, mirroring Discord's system rows.
fn system_icon(kind: u8, colors: &crate::design::Palette) -> (crate::icons::Icon, egui::Color32) {
	use crate::icons::Icon;
	match kind {
		1 | 7 => (Icon::ArrowRight, colors.positive),
		2 => (Icon::ArrowLeft, colors.danger),
		3 | 65 => (Icon::Phone, colors.positive),
		4 => (Icon::Pencil, colors.muted),
		5 => (Icon::Image, colors.muted),
		6 => (Icon::Pin, colors.muted),
		8..=11 => (Icon::Sparkle, BOOST),
		12 | 27..=31 => (Icon::Megaphone, colors.muted),
		14 | 15 => (Icon::Compass, colors.positive),
		16 | 17 => (Icon::Compass, colors.warning),
		18 | 21 => (Icon::Thread, colors.muted),
		22 => (Icon::AddPeople, colors.muted),
		24 | 36 | 38 => (Icon::ShieldWarning, colors.danger),
		37 | 39 | 62 => (Icon::ShieldWarning, colors.positive),
		58 => (Icon::Trash, colors.muted),
		59..=61 => (Icon::ShieldWarning, colors.danger),
		55 => (Icon::ScreenShare, colors.accent),
		67 => (Icon::Check, colors.positive),
		25 | 26 | 32 => (Icon::Crown, colors.warning),
		44 => (Icon::ShoppingCart, colors.accent),
		46 => (Icon::ChartBar, colors.muted),
		_ => (Icon::Help, colors.muted),
	}
}
/// "N messages · last activity" summary for a thread row, built from synced metadata only.
pub(crate) fn thread_activity(thread: &model::Channel) -> String {
	let count = match thread.message_count {
		Some(0) => crate::i18n::translate("timeline-thread-activity-no-replies"),
		Some(1) => crate::i18n::translate("timeline-thread-activity-one-message"),
		Some(n) => crate::i18n::translate_args(
			"timeline-thread-activity-many-messages",
			&[("count", &n.to_string())],
		),
		None => crate::i18n::translate("timeline-thread-activity-thread"),
	};
	let Some(last) = thread.last_message else {
		return count;
	};
	crate::i18n::translate_args(
		"timeline-thread-activity-last-active",
		&[
			("count", &count),
			("time", &crate::local_time::ago(timestamp(last))),
		],
	)
}
/// Discord-style card under a message that started a thread: name, activity, open affordance.
fn thread_card(
	ui: &mut egui::Ui,
	thread: &model::Channel,
	colors: &crate::design::Palette,
) -> egui::Response {
	let width = ui.available_width().min(520.0);
	let (rect, response) = ui.allocate_exact_size(egui::vec2(width, 56.0), egui::Sense::click());
	let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
	if ui.is_rect_visible(rect) {
		let hovered = response.hovered() || response.has_focus();
		let painter = ui.painter();
		painter.rect(
			rect,
			8.0,
			if hovered { colors.hover } else { colors.raised },
			egui::Stroke::new(1.0, colors.border),
			egui::StrokeKind::Inside,
		);
		let icon = egui::Rect::from_center_size(
			egui::pos2(rect.left() + 26.0, rect.center().y),
			egui::Vec2::splat(20.0),
		);
		crate::icons::paint(painter, crate::icons::Icon::Thread, icon, colors.muted);
		let text_left = rect.left() + 48.0;
		let text_right = rect.right() - 16.0;
		let open_width = painter
			.layout_no_wrap(
				"View thread ›".to_owned(),
				egui::FontId::proportional(13.0),
				colors.link,
			)
			.size()
			.x;
		painter.text(
			egui::pos2(text_right, rect.center().y),
			egui::Align2::RIGHT_CENTER,
			"View thread ›",
			egui::FontId::proportional(13.0),
			colors.link,
		);
		let name_width = (text_right - open_width - 12.0 - text_left).max(40.0);
		let name = egui::WidgetText::from(
			crate::design::semibold(ui, thread.name.as_str(), 14.5).color(colors.text_strong),
		)
		.into_galley(
			ui,
			Some(egui::TextWrapMode::Truncate),
			name_width,
			egui::FontSelection::Default,
		);
		painter.galley(
			egui::pos2(text_left, rect.top() + 9.0),
			name,
			colors.text_strong,
		);
		let activity = egui::WidgetText::from(
			RichText::new(thread_activity(thread))
				.size(12.5)
				.color(colors.muted),
		)
		.into_galley(
			ui,
			Some(egui::TextWrapMode::Truncate),
			name_width,
			egui::FontSelection::Default,
		);
		painter.galley(
			egui::pos2(text_left, rect.top() + 30.0),
			activity,
			colors.muted,
		);
	}
	response.on_hover_text(crate::i18n::translate_args(
		"timeline-open-thread",
		&[("thread", &thread.name)],
	))
}
/// The message a thread hangs off, shown above its replies like Discord's thread view.
fn starter_row(
	ui: &mut egui::Ui,
	message: &Message,
	state: &State,
	avatars: &mut crate::avatars::Avatars,
	width: f32,
) {
	let colors = crate::design::palette(ui);
	egui::Frame::NONE
		.inner_margin(egui::Margin {
			left: 16,
			right: 16,
			top: group_gap(false),
			bottom: 6,
		})
		.show(ui, |ui| {
			ui.set_min_width((width - 32.0).max(1.0));
			ui.spacing_mut().item_spacing = egui::vec2(16.0, 4.0);
			ui.horizontal_top(|ui| {
				avatars.show_plain(ui, &message.author, 40.0, state.demo);
				ui.vertical(|ui| {
					ui.set_width(ui.available_width());
					ui.allocate_ui_with_layout(
						egui::vec2(ui.available_width(), 22.0),
						egui::Layout::left_to_right(egui::Align::Center),
						|ui| {
							ui.spacing_mut().item_spacing.x = 8.0;
							crate::account_badge::name(
								ui,
								&message.author,
								state.message_author_name(message),
								15.5,
								(
									colors.text_strong,
									state.message_author_colors(message),
									colors.chat,
								),
								egui::Sense::hover(),
								0.0,
							);
							let time = timestamp(message.id);
							ui.label(
								RichText::new(format!("{:02}:{:02}", time.hour(), time.minute()))
									.size(12.0)
									.color(colors.muted),
							)
							.on_hover_text_with(|| format!("{time} UTC"));
						},
					);
					ui.add(
						egui::Label::new(RichText::new(message.display_text()).color(colors.text))
							.wrap()
							.selectable(false),
					);
				});
			});
			ui.add_space(10.0);
			// A labelled rule separates the starter from the replies that followed it.
			ui.horizontal(|ui| {
				ui.spacing_mut().item_spacing.x = 8.0;
				let (line, _) = ui.allocate_exact_size(
					egui::vec2((ui.available_width() - 220.0).max(24.0), 1.0),
					egui::Sense::hover(),
				);
				ui.painter().hline(
					line.x_range(),
					line.center().y,
					egui::Stroke::new(1.0, colors.border),
				);
				crate::icons::inline(ui, crate::icons::Icon::Thread, 14.0, colors.muted);
				ui.label(
					RichText::new(crate::i18n::translate(
						"timeline-starter-row-thread-started-from-this-message",
					))
					.size(12.0)
					.color(colors.muted),
				);
				let (line, _) = ui.allocate_exact_size(
					egui::vec2(ui.available_width(), 1.0),
					egui::Sense::hover(),
				);
				ui.painter().hline(
					line.x_range(),
					line.center().y,
					egui::Stroke::new(1.0, colors.border),
				);
			});
		});
}
/// Loaded and private (ephemeral) messages of the selected conversation in id order.
fn display_rows<'a>(state: &'a State) -> impl Iterator<Item = &'a Message> + 'a {
	let mut private: Vec<&Message> = state
		.interactions
		.ephemeral
		.iter()
		.filter(|message| Some(message.channel) == state.selected)
		.collect();
	private.sort_by_key(|message| message.id);
	let mut shared = state.timeline.display_iter().peekable();
	let mut private = private.into_iter().peekable();
	std::iter::from_fn(move || match (shared.peek(), private.peek()) {
		(Some(shared_next), Some(private_next)) if private_next.id < shared_next.id => {
			private.next()
		}
		(Some(_), _) => shared.next(),
		(None, _) => private.next(),
	})
}
/// A row payload, including retained deleted bodies and private command responses.
fn display_message(state: &State, id: Id) -> Option<&Message> {
	state.timeline.get_display(id).or_else(|| {
		state
			.interactions
			.ephemeral
			.iter()
			.find(|message| message.id == id && Some(message.channel) == state.selected)
	})
}
fn queue_missing_channel_reference(
	queued: &mut Option<Id>,
	formatted: &Formatted,
	state: &State,
	revealed: u32,
) {
	if queued.is_none() {
		*queued = formatted.missing_channel_reference(state, revealed);
	}
}
/// The curved gutter connector shared by reply and command-invocation headers.
fn reference_spine(ui: &mut egui::Ui, colors: &crate::design::Palette) {
	let (gutter, _) = ui.allocate_exact_size(egui::vec2(50.0, 18.0), egui::Sense::hover());
	let x = gutter.left() + 20.0;
	let y = gutter.center().y;
	let stroke = egui::Stroke::new(2.0, colors.muted.gamma_multiply(0.5));
	ui.painter().line_segment(
		[egui::pos2(x, gutter.bottom() + 2.0), egui::pos2(x, y + 5.0)],
		stroke,
	);
	ui.painter()
		.add(egui::epaint::QuadraticBezierShape::from_points_stroke(
			[
				egui::pos2(x, y + 5.0),
				egui::pos2(x, y),
				egui::pos2(x + 5.0, y),
			],
			false,
			egui::Color32::TRANSPARENT,
			stroke,
		));
	ui.painter().line_segment(
		[egui::pos2(x + 5.0, y), egui::pos2(gutter.right(), y)],
		stroke,
	);
}
fn grouped(previous: Option<&Message>, message: &Message, boundary: Option<Id>) -> bool {
	previous.is_some_and(|previous| {
		previous.author.id == message.author.id
			&& previous.author.account_label() == message.author.account_label()
			&& (previous.author.kind == model::AccountKind::VerifiedBot)
				== (message.author.kind == model::AccountKind::VerifiedBot)
			&& message.reply_to.is_none()
			&& message.interaction.is_none()
			&& !message.ephemeral
			&& !previous.ephemeral
			&& !message.unsupported
			&& !previous.unsupported
			&& !message.extra_content.any()
			&& !previous.extra_content.any()
			&& boundary != Some(message.id)
			&& timestamp(previous.id).date() == timestamp(message.id).date()
			&& (timestamp(message.id) - timestamp(previous.id)).whole_seconds() < 300
	})
}

pub(crate) fn mentions_viewer(message: &Message, state: &State) -> bool {
	let viewer = state.user.as_ref().map(|user| user.id);
	message.mention_everyone
		|| viewer.is_some_and(|viewer| message.mentions.iter().any(|mention| mention.id == viewer))
		|| (viewer.is_some()
			&& state
				.channel(message.channel)
				.and_then(|channel| channel.guild)
				.and_then(|guild| state.permissions.guilds.get(&guild))
				.and_then(|guild| guild.member.as_ref())
				.is_some_and(|member| {
					message
						.mention_roles
						.iter()
						.any(|role| member.roles.contains(role))
				}))
}
fn row_key(
	message: &Message,
	previous: Option<&Message>,
	boundary: Option<Id>,
	state: &State,
) -> u64 {
	let mut key = DefaultHasher::new();
	layout_key(message).hash(&mut key);
	grouped(previous, message, boundary).hash(&mut key);
	previous
		.is_none_or(|previous| timestamp(previous.id).date() != timestamp(message.id).date())
		.hash(&mut key);
	(boundary == Some(message.id)).hash(&mut key);
	crate::mentions::presentation_fingerprint(state, message).hash(&mut key);
	key.finish()
}
fn row_height_key(
	message: &Message,
	previous: Option<&Message>,
	boundary: Option<Id>,
	state: &State,
	deleted: bool,
) -> u64 {
	row_key(message, previous, boundary, state) ^ u64::from(deleted)
}
fn divider(ui: &mut egui::Ui, label: String, unread: bool, compact: bool) {
	let colors = crate::design::palette(ui);
	let color = if unread { colors.danger } else { colors.muted };
	ui.add_space(if compact { 8.0 } else { 16.0 });
	ui.horizontal(|ui| {
		ui.add_space(16.0);
		let font = egui::FontId::new(12.0, crate::design::semibold_family(ui.ctx()));
		let text = ui.painter().layout_no_wrap(label.clone(), font, color);
		let (rect, response) = ui.allocate_exact_size(
			egui::vec2((ui.available_width() - 16.0).max(0.0), 20.0),
			crate::select::band_sense(),
		);
		response
			.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, ui.is_enabled(), &label));
		let pos = egui::pos2(
			rect.center().x - text.size().x / 2.0,
			rect.center().y - text.size().y / 2.0,
		);
		let gap = (rect.width() - text.size().x - 24.0).max(0.0) / 2.0;
		for (a, b) in [
			(rect.left(), rect.left() + gap),
			(rect.right() - gap, rect.right()),
		] {
			ui.painter().line_segment(
				[
					egui::pos2(a, rect.center().y),
					egui::pos2(b, rect.center().y),
				],
				egui::Stroke::new(1.0, if unread { color } else { colors.border }),
			);
		}
		egui::text_selection::LabelSelectionState::label_text_selection(
			ui,
			&response,
			pos,
			text,
			color,
			egui::Stroke::NONE,
		);
		if response.hovered() {
			ui.ctx().set_cursor_icon(egui::CursorIcon::Default);
		}
	});
	ui.add_space(if compact { 2.0 } else { 4.0 });
}
/// A hover-bar reaction: its emoji, whether the reader already reacted, and whether it toggles now.
fn quick_reaction(
	state: &State,
	message: &Message,
	text: &str,
) -> (model::ReactionEmoji, bool, bool) {
	let emoji = model::ReactionEmoji {
		id: None,
		name: Some(text.to_owned()),
	};
	let reactions = state.reactions.display(message);
	let reacted = reactions
		.and_then(|items| items.iter().find(|r| r.emoji.same(&emoji)))
		.is_some_and(|r| r.me);
	let enabled = reactions.is_some()
		&& !state.reactions.busy()
		&& state.can_react(message.id, Some(&emoji), !reacted);
	(emoji, reacted, enabled)
}
fn action_button(ui: &mut egui::Ui, icon: crate::icons::Icon, label: &str) -> egui::Response {
	crate::icons::button_immediate(ui, icon, 28.0, label)
}

/// One transient confirmation for all direct copy actions; never retains copied text.
fn copy_action_button(
	ui: &mut egui::Ui,
	icon: crate::icons::Icon,
	label: &str,
	key: egui::Id,
	feedback: &mut Option<(egui::Id, f64)>,
	text: impl FnOnce() -> String,
) -> egui::Response {
	let now = ui.input(|input| input.time);
	if feedback.is_some_and(|(_, at)| now - at >= 1.5) {
		*feedback = None;
	}
	let age = feedback
		.filter(|(id, _)| *id == key)
		.map(|(_, at)| now - at);
	let (rect, response) = ui.allocate_exact_size(egui::Vec2::splat(28.0), egui::Sense::click());
	let clicked = response.clicked();
	if clicked {
		ui.ctx().copy_text(text());
		*feedback = Some((key, now));
	}
	let age = if clicked { Some(0.0) } else { age };
	let colors = crate::design::palette(ui);
	if response.hovered() || response.has_focus() {
		ui.painter().rect_filled(rect, 6, colors.hover);
	}
	let label = crate::i18n::translate(if age.is_some() {
		"updates-update-settings-copied"
	} else {
		label
	});
	let (icon, scale, color) = if let Some(age) = age {
		let t = (age as f32 / 0.2).clamp(0.0, 1.0);
		let scale =
			0.65 + 0.35 * (1.0 - (1.0 - t).powi(3)) + 0.12 * (std::f32::consts::PI * t).sin();
		if age < 0.2 {
			ui.ctx().request_repaint();
		} else {
			ui.ctx()
				.request_repaint_after(std::time::Duration::from_secs_f64(1.5 - age));
		}
		(crate::icons::Icon::Check, scale, colors.positive)
	} else {
		(
			icon,
			1.0,
			if response.hovered() || response.has_focus() {
				colors.text_strong
			} else {
				colors.muted
			},
		)
	};
	crate::icons::paint(
		ui.painter(),
		icon,
		egui::Rect::from_center_size(rect.center(), egui::Vec2::splat(16.8 * scale)),
		color,
	);
	response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &label));
	crate::icons::immediate_tooltip(response, &label)
}

#[cfg(all(debug_assertions, feature = "demo"))]
pub fn debug_copy_feedback_check() {
	let ctx = egui::Context::default();
	crate::design::apply(&ctx);
	let key = egui::Id::unique("debug-copy");
	let mut feedback = None;
	let mut frame = |time, events| {
		ctx.run_ui(
			egui::RawInput {
				time: Some(time),
				events,
				..Default::default()
			},
			|ui| {
				copy_action_button(
					ui,
					crate::icons::Icon::Copy,
					"message-menu-copy",
					key,
					&mut feedback,
					|| "Synthetic copied message".into(),
				);
			},
		)
	};
	let initial = frame(0.0, vec![]);
	let point = egui::pos2(14.0, 14.0);
	frame(
		0.1,
		vec![
			egui::Event::PointerMoved(point),
			egui::Event::PointerButton {
				pos: point,
				button: egui::PointerButton::Primary,
				pressed: true,
				modifiers: egui::Modifiers::SHIFT,
			},
		],
	)
	.drop_without_applying_deltas();
	let copied = frame(
		0.2,
		vec![egui::Event::PointerButton {
			pos: point,
			button: egui::PointerButton::Primary,
			pressed: false,
			modifiers: egui::Modifiers::SHIFT,
		}],
	);
	assert!(copied.platform_output.commands.iter().any(|command|
		matches!(command, egui::OutputCommand::CopyText(text) if text == "Synthetic copied message")));
	let settled = frame(0.5, vec![]);
	let expired = frame(1.8, vec![]);
	let icon = |output: &egui::FullOutput| {
		output
			.shapes
			.iter()
			.find_map(|shape| match &shape.shape {
				egui::Shape::Mesh(mesh) => Some((mesh.vertices[0].uv, mesh.calc_bounds().width())),
				_ => None,
			})
			.expect("copy action icon")
	};
	assert_ne!(
		icon(&initial).0,
		icon(&copied).0,
		"copy changes to a checkmark"
	);
	assert!(
		icon(&copied).1 < icon(&settled).1,
		"checkmark grows into place"
	);
	assert_eq!(
		icon(&initial).0,
		icon(&expired).0,
		"copy icon returns after confirmation"
	);
	assert!(settled.platform_output.commands.is_empty());
	assert!(expired.platform_output.commands.is_empty());
	for output in [initial, copied, settled, expired] {
		output.drop_without_applying_deltas();
	}
	println!("Copy action clipboard, animated checkmark and expiry checks passed.");
}

enum DeletedLocalAction {
	ToggleHighlight,
	Remove,
}

fn deleted_message_actions(popup: egui::Popup<'_>, action: &mut Option<DeletedLocalAction>) {
	popup.show(|ui| {
		ui.set_min_width(160.0);
		if ui
			.button(crate::i18n::translate(
				"timeline-deleted-message-actions-toggle-deleted-highlight",
			))
			.clicked()
		{
			*action = Some(DeletedLocalAction::ToggleHighlight);
			ui.close();
		}
		if ui
			.button(crate::i18n::translate(
				"timeline-deleted-message-actions-remove-message",
			))
			.clicked()
		{
			*action = Some(DeletedLocalAction::Remove);
			ui.close();
		}
	});
}
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(crate) fn message_actions_with(
	popup: egui::Popup<'_>,
	(message, link, extension_actions, extension_request): (
		&Message,
		Option<&str>,
		&[crate::extensions_ui::MenuAction],
		&mut Option<(crate::extensions_ui::MenuAction, String)>,
	),
	actions: (bool, bool, bool, bool),
	selection: (
		Option<&mut Option<Id>>,
		Option<&mut Option<Id>>,
		&mut Option<Id>,
	),
	editing: (&mut Option<(Id, Id, String)>, &mut bool),
	deleting: &mut Option<(Id, Id)>,
	pin: (bool, bool, &mut Option<(Id, Id, bool)>),
	thread: (bool, &mut Option<(Id, Id)>),
	forward: (bool, &mut Option<Id>),
	view_reactions: Option<(
		model::ReactionEmoji,
		&mut Option<(Id, model::ReactionEmoji, bool)>,
	)>,
	quick_mention: (bool, &mut Option<String>),
	view_raw: bool,
	mut extras: Option<&mut dyn FnMut(&mut egui::Ui)>,
) {
	let (mark_read, mark_unread, reply) = selection;
	let (editing, edit_started) = editing;
	let (own, can_reply, can_edit, can_delete) = actions;
	let (can_pin, pinned, pin_request) = pin;
	let (can_thread, thread_request) = thread;
	let (quick_mention_enabled, quick_mention_insert) = quick_mention;
	popup.show(|ui| {
		ui.set_min_width(160.0);
		if !extension_actions.is_empty() {
			ui.menu_button(
				crate::i18n::translate("timeline-message-actions-extensions"),
				|ui| {
					for action in extension_actions {
						if ui.button(&action.label).clicked() {
							*extension_request =
								Some((action.clone(), message.display_text().into_owned()));
							ui.close();
						}
					}
				},
			);
			ui.separator();
		}
		if crate::select::has_selection(ui.ctx())
			&& ui
				.button(crate::i18n::translate("timeline-message-actions-copy"))
				.clicked()
		{
			crate::select::request_copy(ui.ctx());
			ui.close();
		}
		if ui
			.button(crate::i18n::translate("message-menu-copy"))
			.clicked()
		{
			ui.ctx().copy_text(message.display_text().into_owned());
			ui.close();
		}
		if let Some(link) = link
			&& ui
				.button(crate::i18n::translate(
					"timeline-message-actions-copy-message-link",
				))
				.clicked()
		{
			ui.ctx().copy_text(link.to_owned());
			ui.close();
		}
		if ui
			.button(crate::i18n::translate(
				"timeline-message-actions-copy-message-id",
			))
			.clicked()
		{
			ui.ctx().copy_text(message.id.to_string());
			ui.close();
		}
		if ui
			.add_enabled(
				can_reply,
				egui::Button::new(crate::i18n::translate("timeline-message-actions-reply")),
			)
			.clicked()
		{
			*reply = Some(message.id);
			ui.close();
		}
		if quick_mention_enabled && ui.button("Mention").clicked() {
			*quick_mention_insert = crate::vencord_mods::format_quick_mention(
				message.author.id.0,
				crate::vencord_mods::ModState::Enabled,
			);
			ui.close();
		}
		// `viewRaw`: the raw inspection payload leaves through the clipboard, the same lane
		// the other copy actions use, so it works without a permission prompt.
		if view_raw
			&& let Some(raw) = crate::vencord_mods::format_raw_message(
				&crate::vencord_mods::RawMessageInput {
					message_id: message.id.0,
					channel_id: message.channel.0,
					author_id: message.author.id.0,
					content: message.display_text().as_ref(),
					attachment_urls: &[],
				},
				crate::vencord_mods::ModState::Enabled,
			) && ui.button("View Raw").clicked()
		{
			ui.ctx().copy_text(raw);
			ui.close();
		}
		if ui
			.add_enabled(
				forward.0,
				egui::Button::new(crate::i18n::translate("timeline-message-actions-forward")),
			)
			.clicked()
		{
			*forward.1 = Some(message.id);
			ui.close();
		}
		if can_thread
			&& ui
				.button(crate::i18n::translate(
					"timeline-message-actions-create-thread",
				))
				.clicked()
		{
			*thread_request = Some((message.channel, message.id));
			ui.close();
		}
		if let Some((emoji, view)) = view_reactions
			&& ui
				.button(crate::i18n::translate(
					"timeline-message-actions-view-reactions",
				))
				.clicked()
		{
			*view = Some((message.id, emoji, true));
			ui.close();
		}
		if ui
			.add_enabled(
				mark_read.is_some(),
				egui::Button::new(crate::i18n::translate(
					"timeline-message-actions-mark-read-through-here",
				)),
			)
			.clicked()
		{
			if let Some(mark_read) = mark_read {
				*mark_read = Some(message.id);
			}
			ui.close();
		}
		if ui
			.add_enabled(
				mark_unread.is_some(),
				egui::Button::new(crate::i18n::translate(
					"timeline-message-actions-mark-unread",
				)),
			)
			.clicked()
		{
			if let Some(mark_unread) = mark_unread {
				*mark_unread = Some(message.id);
			}
			ui.close();
		}
		if ui
			.add_enabled(
				can_pin,
				egui::Button::new(crate::i18n::translate_if_key(if pinned {
					"timeline-message-actions-unpin-message"
				} else {
					"timeline-message-actions-pin-message"
				})),
			)
			.clicked()
		{
			*pin_request = Some((message.channel, message.id, !pinned));
			ui.close();
		}
		if own || can_delete {
			ui.separator();
		}
		if own
			&& ui
				.add_enabled(
					can_edit,
					egui::Button::new(crate::i18n::translate(
						"timeline-message-actions-edit-message",
					)),
				)
				.clicked()
		{
			*editing = Some((message.channel, message.id, message.content.clone()));
			*edit_started = true;
			ui.close();
		}
		if (own || can_delete)
			&& ui
				.add_enabled(
					can_delete,
					egui::Button::new(crate::i18n::translate(
						"timeline-message-actions-delete-message",
					)),
				)
				.clicked()
		{
			*deleting = Some((message.channel, message.id));
			ui.close();
		}
		if let Some(extras) = extras.as_mut() {
			extras(ui);
		}
	});
}
/// Flat strip painted over the timeline edge; `add` lays out its contents left to right.
fn overlay_bar(
	ui: &mut egui::Ui,
	rect: egui::Rect,
	fill: egui::Color32,
	radius: egui::CornerRadius,
	add: impl FnOnce(&mut egui::Ui),
) {
	if radius.sw == 0 {
		// Bottom bars cast a soft shadow upward onto the messages behind them.
		ui.painter().rect_filled(
			rect.expand2(egui::vec2(1.0, 0.0))
				.translate(egui::vec2(0.0, -1.0)),
			egui::CornerRadius {
				nw: 9,
				ne: 9,
				sw: 0,
				se: 0,
			},
			egui::Color32::from_black_alpha(48),
		);
	}
	ui.painter().rect_filled(rect, radius, fill);
	let mut bar = ui.new_child(
		egui::UiBuilder::new()
			.scope_id(ui.make_persistent_id(("timeline-overlay", radius.sw == 0)))
			.max_rect(rect.shrink2(egui::vec2(12.0, 0.0)))
			.layout(egui::Layout::left_to_right(egui::Align::Center)),
	);
	bar.spacing_mut().item_spacing.x = 8.0;
	add(&mut bar);
}
/// "Back to the live edge" control floating over the bottom-right of the conversation: a round
/// arrow, or an accent pill naming the messages that arrived below while the reader was away.
fn present_control(
	ui: &mut egui::Ui,
	area: egui::Rect,
	unread: bool,
	new_below: Option<&str>,
) -> (egui::Rect, bool) {
	let colors = crate::design::palette(ui);
	let size = 38.0;
	let galley = new_below.map(|label| {
		egui::WidgetText::from(crate::design::medium(ui, label, 14.0).color(colors.accent_text))
			.into_galley(
				ui,
				Some(egui::TextWrapMode::Truncate),
				(area.width() - 32.0 - size).max(size),
				egui::TextStyle::Body,
			)
	});
	let width = galley
		.as_ref()
		.map_or(size, |galley| 16.0 + galley.size().x + 6.0 + 18.0 + 12.0);
	let rect = egui::Rect::from_min_size(
		egui::pos2(
			area.right() - 16.0 - width,
			area.bottom() - crate::typing::OVERLAY_HEIGHT - 10.0 - size,
		),
		egui::vec2(width, size),
	);
	let response = ui.interact(
		rect,
		ui.make_persistent_id("timeline-present"),
		egui::Sense::click(),
	);
	let painter = ui.painter();
	let radius = egui::CornerRadius::same((size / 2.0) as u8);
	painter.rect_filled(
		rect.translate(egui::vec2(0.0, 1.5)),
		radius,
		egui::Color32::from_black_alpha(52),
	);
	let accent = unread || galley.is_some();
	let fill = if accent {
		colors.accent
	} else {
		colors.raised.to_opaque()
	};
	let fill = if response.hovered() {
		fill.gamma_multiply(1.12)
	} else {
		fill
	};
	painter.rect_filled(rect, radius, fill);
	if !accent {
		painter.rect_stroke(
			rect,
			radius,
			egui::Stroke::new(1.0, colors.border),
			egui::StrokeKind::Inside,
		);
	}
	let color = if accent {
		colors.accent_text
	} else {
		colors.text_strong
	};
	let arrow_center = if let Some(galley) = &galley {
		let text_pos = egui::pos2(rect.left() + 16.0, rect.center().y - galley.size().y / 2.0);
		painter.galley(text_pos, galley.clone(), color);
		egui::pos2(rect.right() - 12.0 - 9.0, rect.center().y)
	} else {
		rect.center()
	};
	crate::icons::paint(
		painter,
		crate::icons::Icon::ArrowDown,
		egui::Rect::from_center_size(arrow_center, egui::Vec2::splat(18.0)),
		color,
	);
	if response.has_focus() {
		painter.rect_stroke(
			rect.expand(2.0),
			egui::CornerRadius::same((size / 2.0 + 2.0) as u8),
			egui::Stroke::new(1.0, colors.accent),
			egui::StrokeKind::Outside,
		);
	}
	let name = crate::i18n::translate("timeline-present-control-jump-to-present");
	let name = new_below.map_or(name.clone(), |label| format!("{label} · {name}"));
	response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &name));
	let clicked = response
		.on_hover_text(if unread || new_below.is_some() {
			crate::i18n::translate("timeline-present-control-new-messages-below-jump-to-present")
		} else {
			crate::i18n::translate("timeline-present-control-jump-to-present")
		})
		.clicked();
	(rect, clicked)
}
/// Frameless text action with a trailing arrow glyph, for use inside [`overlay_bar`].
fn bar_button(
	ui: &mut egui::Ui,
	label: &str,
	icon: crate::icons::Icon,
	color: egui::Color32,
) -> egui::Response {
	// Right-to-left layouts place the first item at the right edge, so the glyph goes first.
	let rtl = ui.layout().horizontal_placement() == egui::Align::Max;
	let glyph = |ui: &mut egui::Ui| {
		crate::icons::inline(ui, icon, 14.0, color);
	};
	if rtl {
		glyph(ui);
	}
	ui.spacing_mut().item_spacing.x = 4.0;
	let response = ui.add(
		egui::Button::new(crate::design::medium(ui, label, 13.0).color(color))
			.frame(false)
			.small(),
	);
	if !rtl {
		glyph(ui);
	}
	ui.spacing_mut().item_spacing.x = 12.0;
	response
}

fn banner_rect(area: egui::Rect) -> egui::Rect {
	egui::Rect::from_min_size(
		egui::pos2(area.left() + 16.0, area.top()),
		egui::vec2((area.width() - 32.0).max(120.0), 28.0),
	)
}

/// Returns whether the reader asked to jump to unread or mark the channel read.
/// Discord's unread bar; `summary` is "N new messages since HH:MM" once the divider is loaded.
fn unread_banner(
	ui: &mut egui::Ui,
	rect: egui::Rect,
	jump: bool,
	summary: Option<&str>,
) -> (bool, bool) {
	let colors = crate::design::palette(ui);
	let mut jump_unread = false;
	let mut mark_read = false;
	let text = colors.accent_text;
	overlay_bar(
		ui,
		rect,
		colors.accent,
		egui::CornerRadius {
			nw: 0,
			ne: 0,
			sw: 8,
			se: 8,
		},
		|ui| {
			// Buttons first, so a long summary truncates into the space they leave.
			ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
				let mark = crate::i18n::translate("timeline-unread-banner-mark-as-read");
				if bar_button(ui, &mark, crate::icons::Icon::Check, text).clicked() {
					mark_read = true;
				}
				let jump_label = crate::i18n::translate("timeline-unread-banner-jump-to-unread");
				if jump && bar_button(ui, &jump_label, crate::icons::Icon::ArrowUp, text).clicked()
				{
					jump_unread = true;
				}
				ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
					ui.add(
						egui::Label::new(
							crate::design::medium(
								ui,
								summary.map_or_else(
									|| {
										crate::i18n::translate(
											"timeline-unread-banner-unread-messages",
										)
									},
									str::to_owned,
								),
								13.0,
							)
							.color(text),
						)
						.truncate(),
					);
				});
			});
		},
	);
	(jump_unread, mark_read)
}
/// Discord-style system row: muted sentence, strong clickable names, inline timestamp.
#[allow(clippy::too_many_arguments)]
fn show_system(
	ui: &mut egui::Ui,
	system: &model::SystemMessage,
	time: time::OffsetDateTime,
	state: &State,
	profile: &mut crate::profiles::ProfileSession,
	user_action: &mut Option<crate::user_menu::Action>,
	surface: &mut crate::select::Surface,
	// A "started a thread" row: the known thread, its channel, and where clicks go.
	thread: Option<(Option<Id>, Id)>,
	targets: (&mut Option<Id>, &mut Option<Id>),
) {
	let (open_thread, open_all) = targets;
	{
		let colors = crate::design::palette(ui);
		ui.horizontal_wrapped(|ui| {
			ui.spacing_mut().item_spacing = egui::vec2(0.0, 2.0);
			for segment in &system.segments {
				if !segment.strong {
					let (pos, galley, response) =
						egui::Label::new(RichText::new(&segment.text).color(colors.muted))
							.wrap()
							.selectable(false)
							.layout_in_ui(ui);
					surface.run(ui, &response, pos, galley, Vec::new());
					continue;
				}
				let text = crate::design::medium(ui, &segment.text, 15.0).color(colors.text_strong);
				let Some(user) = &segment.user else {
					// The thread name in a "started a thread" row opens the thread itself.
					if let Some((Some(id), _)) = thread {
						let response = ui
							.add(egui::Label::new(text).sense(egui::Sense::click()))
							.on_hover_cursor(egui::CursorIcon::PointingHand)
							.on_hover_text(crate::i18n::translate_args(
								"timeline-open-thread",
								&[("thread", &segment.text)],
							));
						surface.keep(&response);
						if response.clicked() {
							*open_thread = Some(id);
						}
						continue;
					}
					let (pos, galley, response) = egui::Label::new(text)
						.wrap()
						.selectable(false)
						.layout_in_ui(ui);
					surface.run(ui, &response, pos, galley, Vec::new());
					continue;
				};
				let response = ui
					.add(egui::Label::new(text).sense(egui::Sense::click()))
					.on_hover_cursor(egui::CursorIcon::PointingHand);
				surface.keep(&response);
				crate::user_menu::show(&response, state, user, profile, user_action);
				profile.person_click(ui, &response, None, user);
			}
			if let Some((_, parent)) = thread {
				let (pos, galley, response) = egui::Label::new(
					RichText::new(crate::i18n::translate("timeline-show-system-see-all"))
						.color(colors.muted),
				)
				.wrap()
				.selectable(false)
				.layout_in_ui(ui);
				surface.run(ui, &response, pos, galley, Vec::new());
				ui.add_space(4.0);
				let all = ui
					.add(
						egui::Label::new(
							crate::design::medium(
								ui,
								crate::i18n::translate("timeline-threads"),
								15.0,
							)
							.color(colors.text_strong),
						)
						.sense(egui::Sense::click()),
					)
					.on_hover_cursor(egui::CursorIcon::PointingHand)
					.on_hover_text(crate::i18n::translate(
						"timeline-show-system-open-this-channels-threads",
					));
				surface.keep(&all);
				if all.clicked() {
					*open_all = Some(parent);
				}
				let (pos, galley, response) =
					egui::Label::new(RichText::new(".").color(colors.muted))
						.wrap()
						.selectable(false)
						.layout_in_ui(ui);
				surface.run(ui, &response, pos, galley, Vec::new());
			}
			ui.add_space(8.0);
			let stamp = ui
				.label(
					RichText::new(format!("{:02}:{:02}", time.hour(), time.minute()))
						.size(12.0)
						.color(colors.muted),
				)
				.on_hover_text_with(|| format!("{time} UTC"));
			surface.exclude(stamp.rect);
		});
	}
}
impl TimelineView {
	pub(super) fn show_fullscreen_video(&mut self, ctx: &egui::Context, state: &State) -> bool {
		if self.video.is_fullscreen() {
			let current = self
				.video
				.active
				.as_ref()
				.and_then(|(channel, id, attachment)| {
					state
						.timeline
						.get(*id)
						.or_else(|| {
							state
								.interactions
								.ephemeral
								.iter()
								.find(|message| message.id == *id)
						})
						.filter(|message| {
							state.selected == Some(*channel)
								&& message.channel == *channel
								&& message.attachments.contains(attachment)
								&& (self.component_viewing
									== Some((
										message.id,
										egui::Id::unique((
											&message.components,
											&message.attachments,
										))
										.value(),
									)) || !crate::embeds::has_media_spoilers(message)
									|| self.revealed.get(id).is_some_and(|reveal| {
										reveal.media && reveal.matches(message)
									}))
						})
						.map(|message| (message, attachment.clone()))
				});
			if let Some((message, attachment)) = current {
				self.video.show_fullscreen(
					ctx,
					message,
					&attachment,
					&mut self.download,
					&mut self.opening,
					state.demo,
				);
				return true;
			} else {
				self.video.stop();
			}
		}
		false
	}

	/// Fixture-only: open the media viewer on one attachment.
	#[cfg(any(test, feature = "demo"))]
	pub(super) fn preview_image_viewer(&mut self, message: Id, attachment: Id) {
		self.pending_viewer = Some((message, attachment));
	}
	pub(super) fn viewing_latest(&self, channel: Id) -> bool {
		self.channel == Some(channel) && self.following && self.at_current_latest
	}
	/// An explicit "Mark unread" starts a new section at the chosen message.
	pub(super) fn reset_unread_divider(&mut self) {
		self.unread_boundary = None;
		self.unread_session = false;
		self.unread_dismissed = None;
		self.revision = u64::MAX;
	}
	/// Newest message the reader has already read during this visit, when it lies inside the
	/// divider's section: the banner counts only what arrived after it.
	fn read_through(&self) -> Option<Id> {
		self.unread_dismissed.flatten().filter(|read| {
			self.unread_boundary
				.is_some_and(|boundary| boundary <= *read)
		})
	}
	/// "12 new messages since 14:05" for the divider's section; "50+" when older unread
	/// messages are not loaded yet. Messages read during the visit are not counted again.
	fn unread_summary(&self, state: &State) -> Option<String> {
		let boundary = self.unread_boundary?;
		let read_through = self.read_through();
		let start = match read_through {
			Some(read) => state.timeline.iter().find(|m| m.id > read)?.id,
			None => boundary,
		};
		let count = state.timeline.iter().filter(|m| m.id >= start).count();
		let first_loaded = state.timeline.iter().next().map(|m| m.id) == Some(boundary);
		let marker_loaded = state
			.selected
			.and_then(|channel| state.read_marker(channel))
			.flatten()
			.is_some_and(|read| state.timeline.get(read).is_some());
		let more =
			read_through.is_none() && first_loaded && !marker_loaded && !state.older_exhausted;
		let time = short_time(start);
		Some(crate::i18n::translate_count(
			if more {
				"timeline-unread-banner-new-since-more"
			} else {
				"timeline-unread-banner-new-since"
			},
			count,
			&[("time", &time)],
		))
	}
	/// Leaving the latest page is deliberate reading; nothing is acknowledged automatically.
	pub(super) fn browse_away(&mut self) {
		self.target_browsing = true;
		self.following = false;
		self.jump = false;
		self.reveal_scroll = None;
		self.present_scroll = None;
		self.pending_reveal = None;
		self.auto_read_attempt = None;
		self.mark_read = None;
		self.mark_unread = None;
		self.seen_latest = None;
	}
	pub(super) fn follow_latest(&mut self, state: &State) {
		self.latest |= state.history_targeted
			|| state.history_before.is_some()
			|| state.history_after.is_some();
		self.target_browsing = false;
		self.hold_read_ack = false;
		self.auto_read_attempt = None;
		self.following = true;
		self.jump = true;
		self.anchor = None;
		self.reveal_scroll = None;
		self.present_scroll = None;
		self.pending_reveal = None;
	}
	pub(super) fn request_reply_target(&mut self, id: Id) {
		self.present_scroll = None;
		self.reply_target = Some(id);
		self.pending_reveal = Some(if self.following && self.at_current_latest {
			TargetReveal::StayIfVisible
		} else {
			TargetReveal::Center
		});
	}

	pub(super) fn should_hide_message(&self, state: &State, message: &Message) -> bool {
		let blocked = state.user_blocked(message.author.id) == Some(true);
		crate::vencord_mods::should_hide_blocked_message(blocked, self.no_blocked_messages.into())
	}

	pub(super) fn can_jump_to_reply(&self, state: &State, reply: Id) -> bool {
		if !state.can_open_reply_target(reply) {
			return false;
		}
		let blocked = state
			.timeline
			.get(reply)
			.is_some_and(|m| state.user_blocked(m.author.id) == Some(true));
		!blocked
			|| crate::vencord_mods::should_allow_jump_without_unblock(
				self.no_unblock_to_jump.into(),
			)
	}

	pub(super) fn step_quick_reply(&mut self, move_up: bool) -> Option<Id> {
		self.quick_reply_index = crate::vencord_mods::step_quick_reply_index(
			self.quick_reply_index,
			self.rows.len(),
			move_up,
			self.quick_reply.into(),
		);
		let target = self
			.quick_reply_index
			.and_then(|idx| self.rows.get(idx).map(|(id, _)| *id));
		if let Some(id) = target {
			self.reply_target = Some(id);
		}
		target
	}

	pub(super) fn log_message_edit(&mut self, id: Id, previous_content: &str) {
		self.message_log
			.log_edit(id.0, previous_content, self.message_logger.into());
	}

	pub(super) fn log_message_delete(&mut self, id: Id, content: &str) {
		self.message_log
			.log_delete(id.0, content, self.message_logger.into())
	}

	pub(super) fn max_super_reaction_limit(&self) -> usize {
		crate::vencord_mods::max_super_reaction_animations(3, self.super_reaction_tweaks.into())
	}

	pub(super) fn theme_attributes_for(
		&self,
		message: &Message,
		own: bool,
	) -> Vec<(&'static str, String)> {
		crate::vencord_mods::message_theme_attributes(
			message.author.id.0,
			own,
			self.theme_attributes.into(),
		)
	}

	pub(super) fn apply_viewer_zoom_scroll(&mut self, scroll_delta: f32, shift_held: bool) {
		if self.viewer_zoom <= 0.0 {
			self.viewer_zoom = 1.0;
		}
		if self.viewer_lens_radius <= 0.0 {
			self.viewer_lens_radius = 120.0;
		}
		crate::vencord_mods::apply_image_zoom_scroll(
			&mut self.viewer_zoom,
			&mut self.viewer_lens_radius,
			scroll_delta,
			shift_held,
			self.image_zoom.into(),
		);
	}

	#[cfg(test)]
	pub fn show(
		&mut self,
		ui: &mut egui::Ui,
		state: &mut State,
		editing: &mut Option<(Id, Id, String)>,
		deleting: &mut Option<(Id, Id)>,
		(avatars, profile): (
			&mut crate::avatars::Avatars,
			&mut crate::profiles::ProfileSession,
		),
		upload: Option<&crate::pending::Upload>,
	) {
		let mut scroll = crate::scroll::Session::default();
		self.show_with_scroll(
			ui,
			state,
			editing,
			deleting,
			(avatars, profile),
			upload,
			&mut scroll,
		);
	}

	#[allow(clippy::too_many_arguments)]
	pub fn show_with_scroll(
		&mut self,
		ui: &mut egui::Ui,
		state: &mut State,
		editing: &mut Option<(Id, Id, String)>,
		deleting: &mut Option<(Id, Id)>,
		(avatars, profile): (
			&mut crate::avatars::Avatars,
			&mut crate::profiles::ProfileSession,
		),
		upload: Option<&crate::pending::Upload>,
		session: &mut crate::scroll::Session,
	) {
		let width = ui.available_width();
		set_mention_avatars(self.mention_avatars);
		set_valid_user(self.valid_user);
		let channel_changed = self.channel != state.selected;
		if channel_changed {
			if let Some(previous) = self.channel {
				let cursor = if self.following {
					client_core::ReadingCursor {
						message: None,
						inset: 0.0,
					}
				} else {
					client_core::ReadingCursor {
						message: self.anchor.map(|(id, _)| id),
						inset: self.anchor.map(|(_, inset)| inset).unwrap_or(0.0),
					}
				};
				state.remember_reading(previous, cursor);
			}
			let restored = state.selected.and_then(|id| state.reading(id));
			let following = restored.is_none_or(|cursor| cursor.message.is_none());
			*self = Self {
				extension_actions: self.extension_actions.clone(),
				quick_reactions: self.quick_reactions.clone(),
				double_click_reaction: self.double_click_reaction,
				message_click_actions: self.message_click_actions,
				show_all_message_buttons: self.show_all_message_buttons,
				compact_messages: self.compact_messages,
				hide_media_links: self.hide_media_links,
				instant_scrolling: self.instant_scrolling,
				irc_colors: self.irc_colors,
				better_role_dot: self.better_role_dot,
				force_owner_crown: self.force_owner_crown,
				show_me_your_name: self.show_me_your_name,
				user_messages_pronouns: self.user_messages_pronouns,
				no_unblock_to_jump: self.no_unblock_to_jump,
				quick_mention: self.quick_mention,
				quick_reply: self.quick_reply,
				mention_avatars: self.mention_avatars,
				view_raw: self.view_raw,
				message_link_embeds: self.message_link_embeds,
				message_logger: self.message_logger,
				valid_reply: self.valid_reply,
				valid_user: self.valid_user,
				super_reaction_tweaks: self.super_reaction_tweaks,
				theme_attributes: self.theme_attributes,
				image_zoom: self.image_zoom,
				unlocked_avatar_zoom: self.unlocked_avatar_zoom,
				color_sighted: self.color_sighted,
				show_timeout_duration: self.show_timeout_duration,
				silent_typing: self.silent_typing,
				i_love_spam: self.i_love_spam,
				add_attachments: self.add_attachments,
				full_user_in_chatbox: self.full_user_in_chatbox,
				voice_messages: self.voice_messages,
				suppressed_deleted_highlight: std::mem::take(
					&mut self.suppressed_deleted_highlight,
				),
				channel: state.selected,
				following,
				anchor: restored.and_then(|cursor| cursor.message.map(|id| (id, cursor.inset))),
				download: std::mem::take(&mut self.download),
				opening: self.opening.take(),
				browser_opening: self.browser_opening.take(),
				pending_viewer: self.pending_viewer.take(),
				jump: following,
				leave_read: self.channel.zip(self.seen_latest),
				..Self::default()
			};
		}
		if !self.initial_read_checked
			&& state.freshness == model::Freshness::Fresh
			&& !state.history_pending
			&& let Some(channel) = state.selected
			&& let Some(unread) = state.unread(channel)
		{
			self.initial_read_checked = true;
			if unread {
				self.mark_read = None;
				let arrived_on_live_edge = self.following
					&& state
						.channel(channel)
						.is_some_and(|channel| channel.supports_text())
					&& state.timeline.iter().next().is_some();
				if arrived_on_live_edge {
					self.hold_read_ack = true;
				}
			}
		}
		let can_load_newer = state.can_load_newer();
		if state
			.selected
			.is_some_and(|channel| state.missed(channel) == Some(false))
		{
			self.hold_read_ack = false;
		}
		if self.quick_reply && !egui::Popup::is_any_open(ui.ctx()) {
			let move_up = ui.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::ArrowUp));
			let move_down = ui.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::ArrowDown));
			if move_up {
				self.step_quick_reply(true);
			} else if move_down {
				self.step_quick_reply(false);
			}
		}
		if self.unread_jump || self.load_newer {
			self.browse_away();
		}
		// Incoming messages being watched at the live edge are not a new unread section.
		// Keep service read state unchanged while its acknowledgement is in flight.
		let watching_latest = self.following
			&& self.at_current_latest
			&& state.live_edge_latest().is_some()
			&& ui.input(|input| input.focused);
		let first_unread = state
			.selected
			.and_then(|channel| state.read_marker(channel))
			.and_then(|read| {
				state
					.timeline
					.iter()
					.find(|m| read.is_none_or(|id| m.id > id))
					.map(|m| m.id)
			});
		let kept = self
			.unread_boundary
			.filter(|id| state.timeline.get(*id).is_some());
		// The divider is fixed for the visit. Acknowledging moves the read marker to the latest
		// message, so the next arrival would otherwise look like a new first unread message;
		// only older unread history loading above it may move the divider up. Once the reader
		// has read past it, messages that then arrive unseen start a new section.
		let unseen_after_read = first_unread.filter(|first| {
			!watching_latest
				&& self
					.read_through()
					.is_some_and(|read| kept.is_some_and(|kept| kept <= read) && *first > read)
		});
		let boundary = match kept {
			Some(_) if unseen_after_read.is_some() => unseen_after_read,
			Some(kept) => Some(first_unread.map_or(kept, |first| first.min(kept))),
			None => first_unread.filter(|_| !watching_latest),
		};
		if self.unread_boundary != boundary {
			self.unread_boundary = boundary;
			self.revision = u64::MAX;
		}
		let text_size = egui::TextStyle::Body.resolve(ui.style()).size;
		let font_revision = crate::fonts::revision(ui.ctx());
		let scale = ui.ctx().pixels_per_point();
		let width_changed = (self.width - width).abs() > 1.0;
		let content_dimensions_changed = self.text_size != text_size
			|| self.font_revision != font_revision
			|| self.scale != scale
			|| self.hide_media_links != self.applied_hide_media_links
			|| self.compact_messages != self.applied_compact_messages
			|| self.no_blocked_messages != self.applied_no_blocked_messages
			|| self.i_love_spam != self.applied_i_love_spam;
		let dimensions_changed = width_changed || content_dimensions_changed;
		self.applied_hide_media_links = self.hide_media_links;
		self.applied_compact_messages = self.compact_messages;
		self.applied_no_blocked_messages = self.no_blocked_messages;
		self.applied_i_love_spam = self.i_love_spam;
		// A thread's starter joins the rows only once the whole thread history is loaded.
		let starter = state.thread_starter().filter(|_| {
			state.freshness == model::Freshness::Fresh
				&& !state.history_pending
				&& !state.history_targeted
				&& state.history_before.is_none()
				&& state.history_after.is_none()
				&& state.older_exhausted
		});
		let starter_id = starter.map(|m| m.id);
		let mut layout_changed = false;
		if self.revision != state.revision {
			// Member/presence and other unrelated updates must not restore the scroll
			// anchor or reintroduce estimates for already settled message geometry.
			let mut fingerprint = DefaultHasher::new();
			let mut previous = None;
			for message in starter
				.into_iter()
				.chain(display_rows(state))
				.filter(|m| !self.should_hide_message(state, m))
			{
				let deleted = state.timeline.is_deleted(message.id);
				message.id.hash(&mut fingerprint);
				row_key(message, previous, self.unread_boundary, state).hash(&mut fingerprint);
				deleted.hash(&mut fingerprint);
				previous = Some(message);
			}
			let fingerprint = fingerprint.finish();
			layout_changed = self.layout_fingerprint != fingerprint;
			self.layout_fingerprint = fingerprint;
		}
		let changed = self.revision == u64::MAX
			|| layout_changed
			|| dimensions_changed
			|| self.starter_row != starter_id;
		self.starter_row = starter_id;
		if changed || self.revision != state.revision || self.width != width {
			self.measured_rows.clear();
		}
		let mut offset = None;
		let mut lead_rows = None;
		if changed {
			if content_dimensions_changed {
				self.heights.clear();
				self.pending_heights.clear();
			}
			// Keep measured heights as estimates during resize. Visible rows are
			// remeasured below; resetting everything makes the scroll extent jump.
			self.width = width;
			self.text_size = text_size;
			self.font_revision = font_revision;
			self.scale = scale;
			let row_ids: Vec<_> = starter_id
				.into_iter()
				.chain(
					display_rows(state)
						.filter(|m| !self.should_hide_message(state, m))
						.map(|message| message.id),
				)
				.collect();
			self.heights
				.retain(|id, _| row_ids.binary_search(id).is_ok());
			self.suppressed_deleted_highlight
				.retain(|id| row_ids.binary_search(id).is_ok());
			self.formatted
				.retain(|id| display_message(state, id).is_some());
			self.toolbar = self
				.toolbar
				.filter(|(id, _)| display_message(state, *id).is_some());
			self.revealed.retain(|id, content| {
				display_message(state, *id).is_some_and(|m| content.matches(m))
			});
			let mut previous = None;
			let mut lead_basis = 0.0;
			let mut stale_heights = Vec::new();
			self.rows = starter
				.into_iter()
				.chain(display_rows(state))
				.filter(|m| !self.should_hide_message(state, m))
				.map(|m| {
					let prior = previous;
					let deleted = state.timeline.is_deleted(m.id);
					let key = row_height_key(m, prior, self.unread_boundary, state, deleted);
					previous = Some(m);
					let lines = m
						.content
						.lines()
						.map(|line| {
							(line.chars().count() as f32 / ((width - 80.0) / 8.0).max(1.0))
								.ceil()
								.max(1.0)
						})
						.sum::<f32>();
					let mut estimate = (if m.embeds_suppressed {
						0.0
					} else {
						crate::embeds::estimated_height(&m.embeds)
							+ crate::invites::estimated_height(m)
					}) + crate::attachments::estimated_height(
						&m.attachments,
						(width - 88.0).max(1.0),
					) + 58.0 + 18.0 * lines.min(128.0);
					if self.compact_messages || grouped(prior, m, self.unread_boundary) {
						estimate = (estimate - GROUPED_ROW_SAVINGS).max(24.0);
					}
					estimate += reserved_chrome(ui, m, width);
					let height = match self.heights.get(&m.id) {
						Some((old_key, height)) if *old_key == key => *height,
						Some(_) => {
							stale_heights.push(m.id);
							estimate
						}
						None => estimate,
					};
					lead_basis += if height * 8.0 < estimate {
						estimate
					} else {
						height
					};
					(m.id, height)
				})
				.collect();
			for id in stale_heights {
				self.heights.remove(&id);
			}
			lead_rows = Some(lead_basis);
			if !self.following
				&& let Some((id, inset)) = self.anchor
			{
				offset = Some(anchor_offset(&self.rows, id, inset));
			}
		}
		self.revision = state.revision;
		let history_available = state
			.selected
			.is_some_and(|channel| state.can_read_history(channel));
		let empty = state.timeline.display_iter().next().is_none()
			&& !state
				.pending
				.iter()
				.any(|p| Some(p.channel) == state.selected);
		// An empty historical page or a pending refresh is not proof of a new channel.
		let welcome = empty
			&& history_available
			&& state.freshness == model::Freshness::Fresh
			&& !state.history_pending
			&& !state.history_targeted
			&& state.history_before.is_none()
			&& state.history_after.is_none()
			&& state.older_exhausted
			&& state
				.selected
				.and_then(|id| state.channel(id))
				.is_some_and(|channel| channel.guild.is_some() && channel.supports_text());
		if !history_available {
			ui.weak(crate::i18n::translate(
				"timeline-show-with-scroll-message-history-is-unavailable-with-current-permission-information",
			));
		}
		if history_available && state.freshness == model::Freshness::Loading && empty {
			let area = ui.available_rect_before_wrap().intersect(ui.clip_rect());
			loading_messages(ui);
			session.bind(ui, ui.scope_id().with(("timeline", state.selected)), area);
			let latest = state
				.selected
				.and_then(|channel| state.channel(channel))
				.and_then(|channel| channel.last_message);
			if state.show_missed_banner() && self.unread_dismissed != Some(latest) {
				let (jump_unread, mark_read) =
					unread_banner(ui, banner_rect(area), state.can_jump_unread(), None);
				if jump_unread {
					self.unread_jump = true;
					self.browse_away();
				}
				if jump_unread || mark_read {
					self.unread_dismissed = Some(latest);
				}
				if mark_read {
					self.hold_read_ack = false;
					self.mark_channel_read = state.selected;
				}
			}
			return;
		} else if empty && history_available && !welcome {
			ui.label(crate::i18n::translate_if_key(match state.freshness {
				model::Freshness::Loading => "timeline-show-with-scroll-loading-messages",
				model::Freshness::Unavailable => {
					"timeline-show-with-scroll-you-cannot-view-this-conversation"
				}
				model::Freshness::Stale => {
					"timeline-show-with-scroll-history-is-not-available-yet-use-reload-to-try-again"
				}
				model::Freshness::Fresh => {
					"timeline-show-with-scroll-no-messages-yet-start-the-conversation-below"
				}
			}));
		}
		let area = ui.available_rect_before_wrap().intersect(ui.clip_rect());
		let autoscroll_delta =
			session.bind(ui, ui.scope_id().with(("timeline", state.selected)), area);
		if autoscroll_delta > 0.0 {
			self.following = false;
		}
		let total: f32 = self.rows.iter().map(|(_, height)| height).sum();
		// The typing indicator floats in the reserved strip above the composer; the gap keeps
		// it from covering the last message, and stays there when nobody is typing.
		let end_padding = 8.0 + crate::typing::OVERLAY_HEIGHT;
		self.pending_heights.retain(|nonce, _| {
			state
				.pending
				.iter()
				.any(|p| &p.nonce == nonce && Some(p.channel) == state.selected)
		});
		let pending_rows: Vec<_> = state
			.pending
			.iter()
			.filter(|p| Some(p.channel) == state.selected)
			.map(|p| {
				let height = self
					.pending_heights
					.get(&p.nonce)
					.copied()
					.unwrap_or_else(|| {
						80.0 + p
							.content
							.lines()
							.map(|line| {
								(line.chars().count() as f32 / ((width - 88.0) / 8.0).max(1.0))
									.ceil()
									.max(1.0) * 20.0
							})
							.sum::<f32>() + if p.attachments.is_empty() { 0.0 } else { 320.0 }
					});
				self.pending_heights
					.entry(p.nonce.clone())
					.or_insert(height);
				(p, height)
			})
			.collect();
		let pending_height = pending_rows.iter().map(|(_, height)| *height).sum::<f32>();
		let packed = total + pending_height + end_padding;
		let lead_packed = lead_rows.unwrap_or(total) + pending_height + end_padding;
		if state.freshness == model::Freshness::Fresh && !state.history_pending {
			if let Some(target) = state.search_target.take() {
				let saved = state
					.restore_scroll
					.then(|| {
						state
							.selected
							.and_then(|channel| state.reading(channel))
							.filter(|cursor| cursor.message == Some(target))
					})
					.flatten();
				state.restore_scroll = false;
				let reveal = self.pending_reveal.take().unwrap_or(TargetReveal::Center);
				if state.timeline.get(target).is_some() {
					if saved.is_none() {
						self.highlighted = Some((target, ui.input(|input| input.time) + 2.0));
					}
					let viewport_h = area.height();
					let current_offset = self
						.scroll_offset
						.clamp(0.0, (packed - viewport_h).max(0.0));
					let (first, end, _) =
						visible_range(&self.rows, current_offset, current_offset + viewport_h);
					let visible = self.rows[first..end].iter().any(|(id, _)| *id == target);
					let stay = saved.is_none()
						&& match reveal {
							TargetReveal::StayIfVisible => visible,
							TargetReveal::Center => false,
						};
					if !stay {
						self.target_browsing = true;
						self.mark_read = None;
						self.following = false;
						self.jump = false;
						let to = if let Some(cursor) = saved {
							anchor_offset(&self.rows, target, cursor.inset)
								.clamp(0.0, (packed - viewport_h).max(0.0))
						} else {
							centered_offset(&self.rows, target, viewport_h, packed)
						};
						if saved.is_some()
							|| self.instant_scrolling
							|| (to - current_offset).abs() < 1.0
						{
							offset = Some(to);
							self.reveal_scroll = None;
						} else {
							self.reveal_scroll = Some(RevealScroll {
								target,
								from: current_offset,
								elapsed: 0.0,
							});
						}
					}
				} else {
					self.target_browsing = true;
					self.mark_read = None;
					state.status =
						"Message was not returned; it may have been removed or become unavailable";
				}
			} else {
				state.restore_scroll = false;
			}
		}
		if let Some((_, until)) = self.highlighted {
			let remaining = until - ui.input(|input| input.time);
			if remaining > 0.0 {
				ui.ctx()
					.request_repaint_after(std::time::Duration::from_secs_f64(remaining));
			} else {
				self.highlighted = None;
			}
		}
		let mut scroll = egui::ScrollArea::vertical()
			.id_salt(("timeline", state.selected))
			.auto_shrink([false, false])
			.animated(!self.instant_scrolling)
			.stick_to_bottom(self.following);
		let live_edge_offset =
			(total + end_padding + pending_rows.iter().map(|(_, height)| height).sum::<f32>()
				- ui.available_height())
			.max(0.0);
		let mut jumped_to = None;
		if std::mem::take(&mut self.jump) && self.following {
			self.reveal_scroll = None;
			self.present_scroll = None;
			offset = Some(live_edge_offset);
			jumped_to = Some(live_edge_offset);
		}
		if self.following {
			// egui sticks after painting; use this frame's height while the call panel resizes.
			offset = Some(live_edge_offset);
		}
		let wheel = ui.input(|input| input.smooth_scroll_delta());
		let user_scroll = wheel.y + autoscroll_delta;
		if user_scroll != 0.0 && self.reveal_scroll.take().is_some() {
			offset = None;
		}
		if user_scroll != 0.0 {
			self.present_scroll = None;
		}
		// Jump to present glides back to the live edge instead of teleporting there.
		if let Some((from, elapsed)) = &mut self.present_scroll {
			*elapsed += ui.input(|input| input.stable_dt).clamp(1.0 / 240.0, 0.05);
			let t = *elapsed / PRESENT_SCROLL_SECS;
			if t >= 1.0 {
				offset = Some(live_edge_offset);
				self.present_scroll = None;
				self.follow_latest(state);
				self.jump = false;
			} else {
				offset = Some(*from + (live_edge_offset - *from) * ease_out_cubic(t));
			}
			ui.ctx().request_repaint();
		}
		if let Some(motion) = &mut self.reveal_scroll {
			motion.elapsed += ui.input(|input| input.stable_dt).clamp(1.0 / 240.0, 0.05);
			let t = motion.elapsed / REVEAL_SCROLL_SECS;
			let to = centered_offset(&self.rows, motion.target, area.height(), packed);
			if t >= 1.0 {
				offset = Some(to);
				self.reveal_scroll = None;
			} else {
				offset = Some(motion.from + (to - motion.from) * ease_out_cubic(t));
				ui.ctx().request_repaint();
			}
		}
		if autoscroll_delta != 0.0 {
			// Set the viewport before virtualization. A global scroll delta can be consumed
			// by nested embed scroll areas and moves past the rows laid out this frame.
			let max_offset = live_edge_offset;
			let next =
				(offset.unwrap_or(self.scroll_offset) - autoscroll_delta).clamp(0.0, max_offset);
			offset = Some(next);
			if next != self.scroll_offset {
				ui.ctx().request_repaint();
			}
		}
		if let Some(offset) = offset {
			scroll = scroll.vertical_scroll_offset(offset);
		}
		self.visible_authors.clear();
		#[cfg(test)]
		{
			self.leading_rendered = 0;
		}
		let mut measurements = Vec::new();
		let mut selected_reply = None;
		// ScrollArea consumes wheel input while applying it; retain the viewing gesture.
		let scroll_delta = wheel.y + autoscroll_delta;
		let allow_hover = !session.holding()
			&& !ui.input(|input| input.is_scrolling())
			&& ui.ctx().dragged_id().is_none();
		let output = scroll.show_viewport(ui, |ui, viewport| {
			ui.spacing_mut().item_spacing.y = 0.0;
			if welcome && let Some(channel) = state.selected.and_then(|id| state.channel(id)) {
				channel_welcome(ui, channel, viewport.height() - end_padding);
			}
			let lead = if welcome {
				0.0
			} else {
				(viewport.height() - lead_packed).max(0.0)
			};
			ui.add_space(lead);
			let overscan = 100.0;
			let (first, _, top) = visible_range(
				&self.rows,
				(viewport.min.y - overscan - lead).max(0.0),
				(viewport.max.y + 100.0 - lead).max(0.0),
			);
			let (anchor, _, anchor_top) = visible_range(
				&self.rows,
				(viewport.min.y - lead).max(0.0),
				(viewport.max.y - lead).max(0.0),
			);
			let content_top = ui.cursor().top();
			let clip = ui.clip_rect();
			// Measure leading overscan without changing the visible rows or parent bounds.
			// Its new heights take effect together with anchor restoration next pass.
			// The scroll content's box is only one viewport tall. A child that starts
			// there and then skips to `top` lays those rows past the box, so they
			// collapse and the live edge snaps when the real height comes back.
			let origin = ui.cursor().min;
			let mut leading = ui.new_child(
				egui::UiBuilder::new()
					.id_salt("leading-measurements")
					.max_rect(egui::Rect::from_min_size(
						origin,
						egui::vec2(
							ui.available_width(),
							(top + viewport.height() + overscan).max(ui.available_height()),
						),
					)),
			);
			leading.set_clip_rect(clip.with_max_y(clip.min.y));
			leading.add_space(top);
			ui.add_space(anchor_top);
			let keyboard_focus = ui
				.memory(|m| m.focused())
				.and_then(|id| ui.ctx().read_response(id));
			let retained_toolbar = self.toolbar.filter(|(_, rect)| {
				egui::Popup::is_any_open(ui.ctx())
					|| keyboard_focus
						.as_ref()
						.is_some_and(|r| rect.contains_rect(r.rect))
			});
			let reuse_leading = keyboard_focus.is_none()
				&& retained_toolbar.is_none()
				&& !egui::Popup::is_any_open(ui.ctx())
				&& !crate::select::has_selection(ui.ctx())
				&& !ui.input(|input| input.pointer.any_down() || input.pointer.any_released());
			let mut end = first;
			for index in first..self.rows.len() {
				let row_id = ui.make_persistent_id(self.rows[index].0.0);
				let ui = if index < anchor {
					&mut leading
				} else {
					&mut *ui
				};
				if index >= anchor && ui.cursor().top() > content_top + viewport.max.y + 100.0 {
					break;
				}
				end = index + 1;
				let id = self.rows[index].0;
				if Some(id) == self.starter_row
					&& let Some(starter) = state.thread_starter()
				{
					let response = ui
						.scope_builder(egui::UiBuilder::new().scope_id(row_id), |ui| {
							starter_row(ui, starter, state, avatars, width);
						})
						.response;
					measurements.push((
						id,
						row_height_key(
							starter,
							None,
							self.unread_boundary,
							state,
							state.timeline.is_deleted(id),
						),
						response.rect.height(),
					));
					continue;
				}
				let can_mark_read = state.can_mark_read(id);
				let can_mark_unread = state.can_mark_unread(id);
				let Some(message) = display_message(state, id) else {
					continue;
				};
				if !message.author.webhook
					&& self.visible_authors.len() < client_core::member_search::LIMIT
					&& !self.visible_authors.contains(&message.author.id)
				{
					self.visible_authors.push(message.author.id);
				}
				let previous = index
					.checked_sub(1)
					.and_then(|i| display_message(state, self.rows[i].0));
				let deleted = state.timeline.is_deleted(id);
				// ponytail: reuse only settled ordinary text; dynamic media, references,
				// spoilers and reactions need explicit layout invalidation before caching.
				if index < anchor
					&& reuse_leading
					&& self.measured_rows.contains(&id)
					&& message.kind == 0
					&& !message.unsupported
					&& !message.extra_content.any()
					&& message.reply_to.is_none()
					&& message.interaction.is_none()
					&& message.attachments.is_empty()
					&& message.embeds.is_empty()
					&& message.components.is_empty()
					&& !message.content.contains(['<', '|', '/'])
					&& state
						.reactions
						.display(message)
						.is_some_and(<[_]>::is_empty)
					&& state.interactions.pending.is_none()
					&& let Some(&(key, height)) = self.heights.get(&id)
					&& key
						== row_height_key(message, previous, self.unread_boundary, state, deleted)
				{
					ui.add_space(height);
					// Keep one result per row: visible height updates below zip by index.
					measurements.push((id, key, height));
					continue;
				}
				#[cfg(test)]
				if index < anchor {
					self.leading_rendered += 1;
				}

				let compact =
					self.compact_messages || grouped(previous, message, self.unread_boundary);
				let new_day = previous
					.is_none_or(|previous| timestamp(previous.id).date() != timestamp(id).date());
				let response = ui.scope_builder(egui::UiBuilder::new().scope_id(row_id), |ui| {
					if new_day {
						let date = timestamp(id);
						divider(
							ui,
							format!("{} {}, {}", date.month(), date.day(), date.year()),
							false,
							self.compact_messages,
						);
					}
					if self.unread_boundary == Some(id) {
						divider(ui, "New messages".into(), true, self.compact_messages);
					}
					let colors = crate::design::palette(ui);
					let background = ui.painter().add(egui::Shape::Noop);
					let mut time_rect = None;
					// A reaction claims its own right click: the row menu must stay closed.
					let mut reaction_menu = false;
					// A double-click away from text, links and media uses the selected reaction preset.
					let mut double_click = None;
					let row = egui::Frame::NONE
						.inner_margin(egui::Margin {
							left: 16,
							right: 16,
							top: if self.compact_messages {
								3
							} else if compact {
								1
							} else {
								group_gap(self.compact_messages)
							},
							bottom: 1,
						})
						.show(ui, |ui| {
							let mut surface = crate::select::Surface::new(ui, "row");
							ui.spacing_mut().item_spacing =
								egui::vec2(16.0, if self.compact_messages { 2.0 } else { 4.0 });
							if let Some(interaction) = message
								.interaction
								.as_deref()
								.filter(|_| message.reply_to.is_none())
							{
								ui.horizontal(|ui| {
									ui.spacing_mut().interact_size.y = 18.0;
									ui.spacing_mut().item_spacing.x = 6.0;
									reference_spine(ui, &colors);
									let avatar =
										avatars.show(ui, &interaction.user, 16.0, state.demo);
									surface.keep(&avatar);
									let name = ui.add(
										egui::Label::new(
											RichText::new(&interaction.user.name)
												.size(13.0)
												.family(crate::design::semibold_family(ui.ctx()))
												.color(colors.text),
										)
										.truncate(),
									);
									surface.keep(&name);
									let used = ui.add(
										egui::Label::new(
											RichText::new(crate::i18n::translate(
												"timeline-command-used",
											))
											.size(13.0)
											.color(colors.muted),
										)
										.truncate(),
									);
									surface.keep(&used);
									let label = if interaction.command.is_empty() {
										crate::i18n::translate("timeline-command-a-command")
									} else {
										format!("/{}", interaction.command)
									};
									let command = egui::Frame::NONE
										.fill(colors.mention_bg)
										.corner_radius(3)
										.inner_margin(egui::Margin::symmetric(4, 0))
										.show(ui, |ui| {
											ui.add(
												egui::Label::new(
													RichText::new(label)
														.size(13.0)
														.family(crate::design::semibold_family(
															ui.ctx(),
														))
														.color(colors.mention_text),
												)
												.truncate(),
											)
										})
										.inner;
									surface.keep(&command);
								});
							}
							// A poll result's reference opens through its result card instead.
							if let Some(reply) = message.reply_to.filter(|_| message.kind != 46) {
								ui.horizontal(|ui| {
									ui.spacing_mut().interact_size.y = 18.0;
									ui.spacing_mut().item_spacing.x = 6.0;
									reference_spine(ui, &colors);
									// Reuse only loaded content; never fetch a thread while painting.
									if message.reply_deleted || state.timeline.is_deleted(reply) {
										let deleted = ui.add(
											egui::Label::new(
												RichText::new(crate::i18n::translate(
													"timeline-show-with-scroll-message-deleted",
												))
												.size(13.0)
												.italics()
												.color(colors.muted),
											)
											.truncate(),
										);
										surface.keep(&deleted);
									} else {
										ui.scope(|ui| {
											ui.visuals_mut().disabled_alpha = 1.0;
											ui.add_enabled_ui(
												self.can_jump_to_reply(state, reply),
												|ui| {
													let mut preview =
														egui::text::LayoutJob::default();
													let mut preview_emojis = Vec::new();
													let mut attachment_icon = None;
													if let Some(original) =
														state.timeline.get(reply)
													{
														if self.valid_reply
															&& !original.content.trim().is_empty()
														{
															self.reply_preview_cache.insert(
																reply,
																original.content.clone(),
															);
														}
														let reply_avatar = avatars.show(
															ui,
															&original.author,
															16.0,
															state.demo,
														);
														if reply_avatar.clicked() {
															self.request_reply_target(reply);
														}
														surface.keep(&reply_avatar);
														attachment_icon = (!original
															.attachments
															.is_empty())
														.then(|| {
															if original.attachments.iter().any(
																|attachment| {
																	attachment.is_image()
																		|| attachment.is_video()
																},
															) {
																crate::icons::Icon::Image
															} else {
																crate::icons::Icon::File
															}
														});
														preview.append(
															&format!(
																"@{}  ",
																state.message_author_name(original)
															),
															0.0,
															egui::TextFormat {
																font_id: egui::FontId::new(
																	13.0,
																	crate::design::semibold_family(
																		ui.ctx(),
																	),
																),
																color: colors.muted,
																..Default::default()
															},
														);
														// `replyTimestamp`: the time the quoted message was
														// sent, so a preview reads as a quotation rather than
														// an unattributed line. Only ever from loaded
														// content - the reply target may not be in this
														// session's window, and fetching it to fill in a
														// timestamp is not worth a request.
														if reply_timestamps() {
															preview.append(
																&format!(
																	"{}  ",
																	short_time(original.id)
																),
																0.0,
																egui::TextFormat {
																	font_id:
																		egui::FontId::proportional(
																			13.0,
																		),
																	color: colors.muted,
																	..Default::default()
																},
															);
														}
														if crate::embeds::has_spoilers(original) {
															preview.append(
																"Spoiler",
																0.0,
																egui::TextFormat {
																	font_id:
																		egui::FontId::proportional(
																			13.0,
																		),
																	color: colors.muted,
																	..Default::default()
																},
															);
														} else if attachment_icon.is_some()
															&& original.content.trim().is_empty()
														{
															preview.append(
																&crate::i18n::translate(
																	"timeline-show-with-scroll-click-to-see-attachment",
																),
																0.0,
																egui::TextFormat {
																	font_id:
																		egui::FontId::proportional(
																			13.0,
																		),
																	color: colors.muted,
																	italics: true,
																	..Default::default()
																},
															);
														} else {
															let source =
																crate::mentions::MentionSource {
																	state,
																	channel: original.channel,
																};
															let formatted = self
																.formatted
																.get(reply, &original.content);
															queue_missing_channel_reference(
																&mut self.channel_reference_load,
																formatted,
																state,
																u32::MAX,
															);
															preview_emojis = formatted
																.append_inline_preview(
																	&mut preview,
																	ui,
																	&original.mentions,
																	Some(&source),
																	crate::mentions::known_roles(
																		state,
																		original.channel,
																	),
																	&state.channels,
																);
														}
													} else if let Some(cached) =
														crate::vencord_mods::resolve_reply_preview(
															None,
															self.reply_preview_cache
																.get(&reply)
																.map(String::as_str),
															self.valid_reply.into(),
														) {
														preview.append(
															cached,
															0.0,
															egui::TextFormat {
																font_id: egui::FontId::proportional(
																	13.0,
																),
																color: colors.muted,
																..Default::default()
															},
														);
													} else {
														preview.append(
															"Earlier message · View original",
															0.0,
															egui::TextFormat {
																font_id: egui::FontId::proportional(
																	13.0,
																),
																color: colors.muted,
																..Default::default()
															},
														);
													}
													let accessible = Formatted::inline_preview_text(
														&preview,
														&preview_emojis,
													);
													// Keep room for the trailing attachment glyph when truncating.
													let icon_size = 16.0;
													let label_width = ui.available_width()
														- attachment_icon.map_or(0.0, |_| {
															icon_size + ui.spacing().item_spacing.x
														});
													let (
														preview_pos,
														preview_galley,
														reply_preview,
													) = ui.allocate_ui(
														egui::vec2(
															label_width.max(0.0),
															ui.available_height(),
														),
														|ui| {
															egui::Label::new(preview)
																.truncate()
																.sense(egui::Sense::click())
																.layout_in_ui(ui)
														},
													)
													.inner;
													if let Some(icon) = attachment_icon {
														crate::icons::inline(
															ui,
															icon,
															icon_size,
															colors.muted,
														);
													}
													reply_preview.widget_info(|| {
														egui::WidgetInfo::labeled(
															egui::Role::Link,
															ui.is_enabled(),
															&accessible,
														)
													});
													surface.embed(
														&reply_preview,
														preview_pos,
														preview_galley.clone(),
													);
													Formatted::paint_inline_preview_emojis(
														ui,
														preview_pos,
														&preview_galley,
														&preview_emojis,
													);
													let reply_preview = reply_preview
														.on_hover_cursor(
															egui::CursorIcon::PointingHand,
														)
														.on_hover_text(crate::i18n::translate(
															"timeline-show-with-scroll-view-original-message",
														))
														.on_disabled_hover_text(
															crate::i18n::translate(
																"timeline-show-with-scroll-wait-for-readable-current-message-history",
															),
														);
													surface.keep(&reply_preview);
													if reply_preview.clicked() {
														self.request_reply_target(reply);
													}
												},
											);
										});
									}
								});
							}
							let system = message.system_message();
							let mut author_colors = state.message_author_colors(message);
							if author_colors.is_none()
								&& let Some([r, g, b]) = crate::vencord_mods::irc_user_color(
									message.author.id.0,
									self.irc_colors.into(),
								) {
								let rgb = (u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b);
								author_colors = Some(model::server_roles::Colors {
									primary: rgb,
									secondary: None,
									tertiary: None,
								});
							}
							let name_color = author_colors.map_or(colors.text_strong, |role| {
								crate::design::role_name_color(
									role.primary,
									colors.chat,
									colors.text_strong,
								)
							});
							let mut body_bottom = f32::NAN;
							// Hovering the avatar underlines the author, like hovering the name.
							let mut avatar_hot = false;
							ui.horizontal_top(|ui| {
								if system.is_some() {
									let (gutter, _) = ui.allocate_exact_size(
										egui::vec2(40.0, MESSAGE_LINE),
										egui::Sense::hover(),
									);
									let (icon, tint) = system_icon(message.kind, &colors);
									crate::icons::paint(
										ui.painter(),
										icon,
										egui::Rect::from_center_size(
											gutter.center() + egui::vec2(0.0, 1.5),
											egui::Vec2::splat(18.0),
										),
										tint,
									);
								} else if self.compact_messages {
									// Compact rows drop the avatar gutter: time, author, then
									// the body in its own column so wrapped lines never run under the name.
									let body_spacing = ui.spacing().item_spacing.x;
									ui.spacing_mut().item_spacing.x = 8.0;
									let time = timestamp(id);
									compact_header(
										ui,
										ui.available_width(),
										egui::FontId::proportional(12.0),
										|ui| {
											let time = ui
												.label(
													RichText::new(format!(
														"{:02}:{:02}",
														time.hour(),
														time.minute()
													))
													.size(12.0)
													.color(colors.muted),
												)
												.on_hover_text_with(|| format!("{} UTC", time));
											surface.exclude(time.rect);
										},
									);
									let width = compact_author_width(ui.available_width());
									compact_header(
										ui,
										width,
										egui::FontId::new(
											15.5,
											crate::design::medium_family(ui.ctx()),
										),
										|ui| {
											ui.set_max_width(width);
											let author = crate::account_badge::name(
												ui,
												&message.author,
												state.message_author_name(message),
												15.5,
												(colors.text_strong, author_colors, colors.chat),
												egui::Sense::click(),
												0.0,
											)
											.on_hover_cursor(egui::CursorIcon::PointingHand);
											if author.hovered() {
												ui.painter().hline(
													author.rect.x_range(),
													author.rect.bottom() - 1.0,
													egui::Stroke::new(1.0, name_color),
												);
											}
											crate::user_menu::show(
												&author,
												state,
												&message.author,
												profile,
												&mut self.user_action,
											);
											profile.person_click(
												ui,
												&author,
												None,
												&message.author,
											);
											surface.keep(&author);
										},
									);
									ui.spacing_mut().item_spacing.x = body_spacing;
								} else if compact {
									time_rect = Some(
										ui.allocate_exact_size(
											egui::vec2(40.0, MESSAGE_LINE),
											egui::Sense::hover(),
										)
										.0,
									);
								} else {
									let avatar = avatars
										.show(ui, &message.author, 40.0, state.demo)
										.on_hover_cursor(egui::CursorIcon::PointingHand);
									avatar_hot = avatar.hovered();
									crate::user_menu::show(
										&avatar,
										state,
										&message.author,
										profile,
										&mut self.user_action,
									);
									profile.person_click(ui, &avatar, None, &message.author);
									surface.keep(&avatar);
								}
								ui.vertical(|ui| {
									ui.set_width(ui.available_width());
									let mut text_line = egui::Rect::NOTHING;
									if !compact && system.is_none() {
										ui.allocate_ui_with_layout(
											egui::vec2(ui.available_width(), MESSAGE_LINE),
											egui::Layout::left_to_right(egui::Align::Center),
											|ui| {
												ui.spacing_mut().item_spacing.x = 8.0;
												let display_name =
													state.message_author_name(message);
												let shown_name = if self.show_me_your_name {
													crate::vencord_mods::format_display_with_username(
														display_name,
														&message.author.name,
														crate::vencord_mods::ModState::Enabled,
													)
												} else {
													display_name.to_owned()
												};
												let author = crate::account_badge::name(
													ui,
													&message.author,
													&shown_name,
													15.5,
													(
														colors.text_strong,
														author_colors,
														colors.chat,
													),
													egui::Sense::click(),
													48.0,
												)
												.on_hover_cursor(egui::CursorIcon::PointingHand);
												if self.better_role_dot
													&& let Some(role) = author_colors && let Some(
													_hex,
												) =
													crate::vencord_mods::role_dot_hex(
														role.primary,
														crate::vencord_mods::ModState::Enabled,
													) {
													let (dot, _) = ui.allocate_exact_size(
														egui::vec2(8.0, 8.0),
														egui::Sense::hover(),
													);
													ui.painter().circle_filled(
														dot.center(),
														4.0,
														name_color,
													);
												}
												if self.force_owner_crown
													&& let Some(guild_id) = state
														.channel(message.channel)
														.and_then(|c| c.guild) && let Some(guild) =
													state.permissions.guilds.get(&guild_id) && guild
													.owner
													== Some(message.author.id)
												{
													ui.label(
														RichText::new("♛")
															.size(12.0)
															.color(colors.accent),
													);
												}
												if self.user_messages_pronouns
													&& let Some(pronouns) =
														crate::vencord_mods::extract_pronouns(
															&message.content,
															crate::vencord_mods::ModState::Enabled,
														) {
													ui.label(
														RichText::new(pronouns)
															.size(11.0)
															.color(colors.muted),
													);
												}
												if self.show_timeout_duration
													&& state
														.user
														.as_ref()
														.is_some_and(|u| u.id == message.author.id)
													&& let Some(guild_id) = state
														.channel(message.channel)
														.and_then(|c| c.guild) && let Some(until) = state
													.permissions
													.guilds
													.get(&guild_id)
													.and_then(|g| g.member.as_ref())
													.and_then(|m| m.timeout_until)
												{
													let now =
														crate::local_time::now().unix_timestamp();
													if let Some(dur) =
														crate::vencord_mods::format_timeout_remaining(
															until - now,
															crate::vencord_mods::ModState::Enabled,
														) {
														ui.label(
															RichText::new(format!("⏱ {dur}"))
																.size(11.0)
																.color(colors.muted),
														);
													}
												}
												if avatar_hot || author.hovered() {
													let line = author.rect.bottom() - 1.0;
													ui.painter().hline(
														author.rect.x_range(),
														line,
														egui::Stroke::new(1.0, name_color),
													);
												}
												crate::user_menu::show(
													&author,
													state,
													&message.author,
													profile,
													&mut self.user_action,
												);
												profile.person_click(
													ui,
													&author,
													None,
													&message.author,
												);
												surface.keep(&author);
												let time = timestamp(id);
												let time = ui
													.label(
														RichText::new(format!(
															"{:02}:{:02}",
															time.hour(),
															time.minute()
														))
														.size(12.0)
														.color(colors.muted),
													)
													.on_hover_text_with(|| format!("{} UTC", time));
												surface.exclude(time.rect);
											},
										);
									}
									if let Some(system) = &system {
										// Only a thread-start row carries the thread affordances.
										let thread = (message.kind == 18 && system.content_shown)
											.then(|| {
												(
													state.thread_of(message).map(|c| c.id),
													message.channel,
												)
											});
										show_system(
											ui,
											system,
											timestamp(id),
											state,
											profile,
											&mut self.user_action,
											&mut surface,
											thread,
											(
												&mut self.channel_reference,
												&mut self.threads_request,
											),
										);
									}
									let body = egui::Frame::NONE
										.inner_margin(egui::Margin {
											left: if message.forwarded { 16 } else { 0 },
											..Default::default()
										})
										.show(ui, |ui| {
											if message.forwarded {
												ui.label(
													RichText::new(crate::i18n::translate(
														"timeline-show-with-scroll-forwarded",
													))
													.size(13.0)
													.italics()
													.color(colors.muted),
												);
												ui.add_space(4.0);
											}
											let body_color = if deleted
												&& !self.suppressed_deleted_highlight.contains(&id)
											{
												Some(colors.danger)
											} else {
												None
											};
											let formatted =
												self.formatted.get(id, &message.content);
											let reveal = self
												.revealed
												.get(&id)
												.filter(|reveal| reveal.matches(message));
											let before = reveal.map_or((0, false), |reveal| {
												(reveal.text, reveal.media)
											});
											let mut text =
												if formatted.spoilers { before.0 } else { 0 };
											queue_missing_channel_reference(
												&mut self.channel_reference_load,
												formatted,
												state,
												text,
											);
											let mut media = before.1;
											let content_shown =
												system.as_ref().is_some_and(|s| s.content_shown);
											if !content_shown
												&& !(self.hide_media_links
													&& crate::embeds::standalone_media_links(
														message,
													)) {
												let jumbo = formatted.jumbo();
												text_line = ui
													.scope(|ui| {
														if jumbo {
															crate::design::jumbo_emoji(ui);
														}
														if let Some(color) = body_color {
															ui.visuals_mut().override_text_color =
																Some(color);
														}
														if deleted && message.content.is_empty() {
															ui.label(
																RichText::new(
																	crate::i18n::translate(
																		"timeline-show-with-scroll-deleted-message-had-no-text",
																	),
																)
																.size(16.0)
																.color(
																	body_color
																		.unwrap_or(colors.text),
																),
															);
														} else {
															let source =
																crate::mentions::MentionSource {
																	state,
																	channel: message.channel,
																};
															formatted.show_references(
																ui,
																&mut self.opening,
																&message.mentions,
																Some(&source),
																profile,
																(
																	&state.channels,
																	&mut self.channel_reference,
																	&state.guilds,
																	crate::mentions::known_roles(
																		state,
																		message.channel,
																	),
																),
																(avatars, state.demo, &mut text),
																&mut surface,
																crate::design::MessageCardSurface::Conversation,
															);
														}
													})
													.response
													.rect;
											}
											if formatted.limited {
												ui.label(
													RichText::new(crate::i18n::translate(
														"timeline-show-with-scroll-display-limited-copy-message-for-the-full-text",
													))
													.small()
													.color(colors.muted),
												);
											}
											if crate::embeds::has_media_spoilers(message) && !media
											{
												let reveal = ui.button(crate::i18n::translate(
													"timeline-show-with-scroll-reveal-spoiler-media",
												));
												surface.keep(&reveal);
												if reveal.clicked() {
													media = true;
												}
											} else {
												let invite_top = ui.cursor().top();
												crate::invites::show(
													ui,
													message,
													state,
													avatars,
													&mut self.invite_requests,
													&mut self.invite_action,
												);
												surface.exclude(egui::Rect::from_min_max(
													egui::pos2(ui.max_rect().left(), invite_top),
													egui::pos2(
														ui.max_rect().right(),
														ui.min_rect().bottom(),
													),
												));
												let embed_top = ui.cursor().top();
												let poll =
													message.reply_to.filter(|_| message.kind == 46);
												if crate::embeds::poll_result(
													ui,
													message,
													poll.is_some_and(|id| {
														state.can_open_reply_target(id)
													}),
												) && let Some(poll) = poll
												{
													self.request_reply_target(poll);
												}
												if let Some(gif) = crate::embeds::show(
													ui,
													message,
													&mut self.formatted,
													avatars,
													&mut self.opening,
													&mut self.download,
													profile,
													state,
													crate::design::MessageCardSurface::Conversation,
												) {
													self.gif_favorite = Some(gif);
												}
												if self.message_link_embeds {
													for token in message.content.split_whitespace()
													{
														if let Some((
															_guild_id,
															_channel_id,
															msg_id,
														)) = crate::vencord_mods::parse_message_link(
															token,
															crate::vencord_mods::ModState::Enabled,
														) {
															let linked_text = state
																.timeline
																.get(Id(msg_id))
																.map(|m| {
																	format!(
																		"{}: {}",
																		state
																			.message_author_name(m),
																		m.content
																	)
																})
																.unwrap_or_else(|| {
																	format!(
																		"Linked message #{msg_id}"
																	)
																});
															let link_card = ui.add(
																egui::Button::new(
																	RichText::new(linked_text)
																		.small()
																		.color(colors.muted),
																)
																.frame(true),
															);
															surface.keep(&link_card);
															if link_card.clicked()
																&& state
																	.timeline
																	.get(Id(msg_id))
																	.is_some()
															{
																self.request_reply_target(Id(
																	msg_id,
																));
															}
														}
													}
												}
												surface.exclude(egui::Rect::from_min_max(
													egui::pos2(ui.max_rect().left(), embed_top),
													egui::pos2(
														ui.max_rect().right(),
														ui.min_rect().bottom(),
													),
												));
												if !message.extra_content.components_v2 {
													let previous_view = self.viewing;
													crate::attachments::show(
														ui,
														message,
														avatars,
														&mut self.viewing,
														&mut self.opening,
														&mut self.download,
														&mut self.audio,
														&mut self.video,
														state.demo,
														&mut surface,
														crate::design::MessageCardSurface::Conversation,
													);
													if self.viewing != previous_view {
														self.component_viewing = None;
														self.embed_viewing = None;
													}
												}
											}
											if before != (text, media) {
												if text == 0 && !media {
													self.revealed.remove(&id);
												} else {
													self.revealed.insert(
														id,
														Revealed::new(message, text, media),
													);
												}
												self.heights.remove(&id);
												ui.ctx().request_repaint();
											}
											if message.edited {
												let edit_count = self
													.message_log
													.edit_history(id.0, self.message_logger.into())
													.len();
												let label = if edit_count > 0 {
													format!(
														"{} ({edit_count} logged)",
														crate::i18n::translate(
															"timeline-show-with-scroll-edited",
														)
													)
												} else {
													crate::i18n::translate(
														"timeline-show-with-scroll-edited",
													)
												};
												ui.label(
													RichText::new(label)
														.small()
														.color(colors.muted),
												);
											}
											if deleted
												&& let Some(logged) =
													self.message_log.deleted_content(
														id.0,
														self.message_logger.into(),
													) {
												ui.label(
													RichText::new(format!("[deleted: {logged}]"))
														.small()
														.color(colors.muted),
												);
											}
											if !message.components.is_empty() {
												let shown = ui.scope(|ui| {
													self.components.show(
														ui,
														message,
														state,
														avatars,
														&mut self.opening,
														&mut crate::components::MediaUi {
															component_viewing: &mut self
																.component_viewing,
															viewing: &mut self.viewing,
															download: &mut self.download,
															audio: &mut self.audio,
															video: &mut self.video,
														},
													)
												});
												surface.exclude(shown.response.rect);
												if shown.inner.is_some() {
													self.component_action = shown.inner;
												}
											}
											if state.interactions.pending.as_ref().is_some_and(
												|pending| pending.message == Some(message.id),
											) {
												ui.small(crate::i18n::translate(
													"timeline-show-with-scroll-application-interaction-pending",
												));
											}
											if !message.components.is_empty()
												&& let Some(error) = state.interactions.error
											{
												ui.colored_label(colors.danger, error);
											}
											if message.ephemeral {
												ui.horizontal(|ui| {
													ui.spacing_mut().item_spacing.x = 4.0;
													let (icon, _) = ui.allocate_exact_size(
														egui::Vec2::splat(16.0),
														egui::Sense::hover(),
													);
													crate::icons::paint(
														ui.painter(),
														crate::icons::Icon::EyeSlash,
														icon,
														colors.muted,
													);
													ui.label(
														RichText::new(crate::i18n::translate(
															"timeline-show-with-scroll-only-you-can-see-this",
														))
														.size(13.0)
														.color(colors.muted),
													);
													let dismiss = ui
														.add(
															egui::Button::new(
																RichText::new(
																	crate::i18n::translate(
																		"timeline-show-with-scroll-dismiss-message",
																	),
																)
																.size(13.0)
																.color(colors.link),
															)
															.frame(false),
														)
														.on_hover_cursor(
															egui::CursorIcon::PointingHand,
														);
													surface.keep(&dismiss);
													if dismiss.clicked() {
														self.dismiss_ephemeral = Some(id);
													}
												});
											}

											for sticker in &message.sticker_items {
												let response = ui
													.push_id(sticker.id, |ui| {
														crate::stickers::message(
															ui,
															sticker,
															state,
															avatars,
															&mut self.sticker_request,
															&mut self.browse_sticker,
														)
													})
													.inner;
												surface.keep(&response);
											}
											if message.poll.is_some() {
												let shown = ui.scope(|ui| {
													self.polls.show(ui, state, message, avatars)
												});
												surface.exclude(shown.response.rect);
												if let Some(action) = shown.inner {
													self.poll_action = Some((message.id, action));
												}
											}
											let unknown_system = message.unsupported
												&& message.system_summary().is_none();
											if unknown_system
												|| (message.extra_content.poll
													&& message.poll.is_none()) || ((message
												.extra_content
												.sticker_items
												|| message.extra_content.stickers)
												&& message.sticker_items.is_empty()) || ((message
												.extra_content
												.components
												|| message.extra_content.components_v2)
												&& message.components.is_empty())
											{
												if unknown_system {
													ui.label(
														RichText::new(format!(
															"Unsupported message type {} · Preview unavailable",
															message.kind
														))
														.small()
														.color(colors.muted),
													);
												}
												for (present, label) in [
													(
														message.extra_content.poll
															&& message.poll.is_none(),
														"Poll · Preview unavailable",
													),
													(
														(message.extra_content.sticker_items
															|| message.extra_content.stickers)
															&& message.sticker_items.is_empty(),
														"Sticker · Preview unavailable",
													),
													(
														(message.extra_content.components
															|| message.extra_content.components_v2)
															&& message.components.is_empty(),
														"Components · Preview unavailable",
													),
												] {
													if present {
														ui.label(
															RichText::new(label)
																.small()
																.color(colors.muted),
														);
													}
												}
												let target = state
													.channels
													.iter()
													.find(|c| {
														c.id == message.channel
															&& state.can_view(c.id)
													})
													.and_then(|c| discord_url(c, Some(message.id)));
												let open = ui.add_enabled(
													target.is_some(),
													egui::Button::new(crate::i18n::translate(
														"timeline-show-with-scroll-open-in-discord",
													)),
												);
												surface.keep(&open);
												if open.clicked() {
													self.browser_opening = target;
												}
											}
										});
									body_bottom = body.response.rect.bottom();
									if message.forwarded {
										let rail = egui::Rect::from_min_max(
											body.response.rect.min,
											egui::pos2(
												body.response.rect.left() + 3.0,
												body.response.rect.bottom(),
											),
										);
										ui.painter().rect_filled(rail, 2.0, colors.selected);
									}
									// A "started a thread" row already links the thread inline.
									if system.is_none()
										&& let Some(thread) = state.thread_of(message)
									{
										let card = thread_card(ui, thread, &colors);
										surface.keep(&card);
										if card.clicked() {
											self.channel_reference = Some(thread.id);
										}
									}
									let reactions_top = ui.cursor().top();
									let _super_reaction_limit = self.max_super_reaction_limit();
									if deleted {
										crate::reactions::show_frozen(
											ui,
											state.reactions.display(message),
											(avatars, state.demo),
										);
									} else if let Some(action) = crate::reactions::show(
										ui,
										state.reactions.display(message),
										state.gateway_connected
											&& state.freshness == model::Freshness::Fresh
											&& state.can_read_history(message.channel),
										state.reactions.busy(),
										(state.history_pending && state.history_before.is_none())
											|| state.reactions.invalidated(message.id),
										(avatars, state.demo),
										message.id,
										state.reactions.users.as_ref(),
										|emoji, add| state.can_react(id, Some(emoji), add),
									) {
										match action {
											crate::reactions::Action::Reload => {
												self.reaction = Some((id, None));
											}
											crate::reactions::Action::Toggle(emoji) => {
												self.reaction = Some((id, Some(emoji)));
											}
											crate::reactions::Action::Inspect(emoji, open) => {
												reaction_menu |= open;
												self.reaction_users = Some((id, emoji, open));
											}
										}
									}
									surface.exclude(egui::Rect::from_min_max(
										egui::pos2(ui.max_rect().left(), reactions_top),
										egui::pos2(ui.max_rect().right(), ui.min_rect().bottom()),
									));
									fill_header_line(ui, compact, text_line);
								});
							});
							let mut cover = ui.min_rect();
							if body_bottom.is_finite() {
								cover.max.y = body_bottom;
							}
							double_click = ui
								.input(|input| {
									input
										.pointer
										.button_double_clicked(egui::PointerButton::Primary)
										.then(|| input.pointer.interact_pos())
										.flatten()
								})
								.filter(|pos| surface.blank_at(*pos));
							surface.cover(cover);
							surface.finish(ui);
						});
					let rect = row.response.rect;
					let own = state
						.user
						.as_ref()
						.is_some_and(|user| user.id == message.author.id);
					if let Some(pos) = double_click
						&& !deleted && rect.contains(pos)
						&& self
							.toolbar
							.is_none_or(|(_, toolbar)| !toolbar.contains(pos))
						&& ui.ctx().layer_id_at(pos) == Some(ui.layer_id())
						&& !egui::Popup::is_any_open(ui.ctx())
					{
						// The explicit reading preference keeps the gesture when both mods are on.
						if let Some(text) = self.double_click_reaction {
							let (emoji, reacted, enabled) = quick_reaction(state, message, text);
							if enabled {
								// The second click selected the nearest word in the blank band.
								crate::select::clear(ui.ctx());
								self.reaction = Some((id, Some(emoji)));
								if !reacted {
									self.quick_reaction_used = Some(text);
								}
							}
						} else {
							match crate::vencord_mods::message_double_click_action(
								own,
								self.message_click_actions.into(),
							) {
								crate::vencord_mods::MessageDoubleClickAction::EditOwn
									if !message.unsupported
										&& state.can_edit(message.channel, id) =>
								{
									crate::select::clear(ui.ctx());
									*editing = Some((message.channel, id, message.content.clone()));
									self.edit_started = true;
								}
								crate::vencord_mods::MessageDoubleClickAction::ReplyOther
									if state.can_send(message.channel) && !message.ephemeral =>
								{
									crate::select::clear(ui.ctx());
									selected_reply = Some(id);
								}
								_ => {}
							}
						}
					}
					let mentioned = mentions_viewer(message, state);
					// Mentions mark the row in the warning colour; a private command response in
					// the house accent, as in the official client.
					let marked = if mentioned {
						Some(colors.warning)
					} else if message.ephemeral {
						Some(colors.accent)
					} else {
						None
					};
					if let Some(mark) = marked {
						ui.painter().set(
							background,
							egui::Shape::rect_filled(
								rect,
								0.0,
								crate::design::row_highlight(ui, mark, 0.10),
							),
						);
						ui.painter().rect_filled(
							egui::Rect::from_min_size(rect.min, egui::vec2(3.0, rect.height())),
							0.0,
							mark,
						);
					}
					let attrs = self.theme_attributes_for(message, own);
					if !attrs.is_empty() {
						ui.data_mut(|data| {
							data.insert_temp(row_id.with("theme-attributes"), attrs);
						});
					}
					let focus = ui.interact(
						rect,
						ui.scope_id().with("message-focus"),
						egui::Sense::focusable_noninteractive(),
					);
					focus.widget_info(|| {
						egui::WidgetInfo::labeled(
							egui::Role::Label,
							true,
							format!(
								"Message by {}. {}Tab for actions.",
								message.author.name,
								if mentioned { "Mentions you. " } else { "" },
							),
						)
					});
					let retained = retained_toolbar.is_some_and(|(active, _)| active == id);
					// The floating toolbar overlaps the row above; pointer inside it keeps this row active.
					let toolbar_hover = self
						.toolbar
						.filter(|(active, toolbar)| {
							*active == id && ui.rect_contains_pointer(*toolbar)
						})
						.is_some();
					let other_toolbar_hover = self
						.toolbar
						.filter(|(active, toolbar)| {
							*active != id && ui.rect_contains_pointer(*toolbar)
						})
						.is_some();
					let hovered = allow_hover
						&& (ui.rect_contains_pointer(rect) || toolbar_hover)
						&& !other_toolbar_hover
						&& !egui::Popup::is_any_open(ui.ctx())
						&& retained_toolbar.is_none_or(|(active, _)| active == id);
					let context_menu = (ui.rect_contains_pointer(rect) || toolbar_hover)
						&& !other_toolbar_hover
						&& !reaction_menu && !egui::Popup::is_any_open(ui.ctx())
						&& (ui.input(|i| i.pointer.secondary_clicked())
							|| crate::select::open_menu(ui.ctx()));
					let active_chrome = context_menu
						|| hovered || focus.has_focus()
						|| keyboard_focus.as_ref().is_some_and(|r| r.id == focus.id)
						|| retained;
					let shift = ui.input(|input| input.modifiers.shift);
					let show_all_buttons = crate::vencord_mods::should_show_all_message_buttons(
						shift,
						self.show_all_message_buttons.into(),
					);
					if active_chrome || show_all_buttons {
						if active_chrome {
							ui.painter().set(
								background,
								egui::Shape::rect_filled(
									rect,
									0.0,
									if let Some(mark) = marked {
										crate::design::row_highlight(ui, mark, 0.16)
									} else {
										crate::design::row_highlight(ui, colors.hover, 0.7)
									},
								),
							);
							if let Some(rect) = time_rect {
								let time = timestamp(id);
								ui.painter().text(
									rect.center(),
									egui::Align2::CENTER_CENTER,
									format!("{:02}:{:02}", time.hour(), time.minute()),
									egui::FontId::proportional(11.0),
									colors.muted,
								);
								ui.interact(
									rect,
									ui.scope_id().with("timestamp"),
									egui::Sense::hover(),
								)
								.on_hover_text_with(|| format!("{} UTC", time));
							}
						}
						if deleted {
							let toolbar_rect = egui::Rect::from_min_size(
								egui::pos2(rect.right() - 46.0, rect.top() - 10.0),
								egui::vec2(36.0, 28.0),
							);
							let mut toolbar = ui.new_child(
								egui::UiBuilder::new()
									.id_salt("hover-actions")
									.max_rect(toolbar_rect)
									.layout(egui::Layout::left_to_right(egui::Align::Center)),
							);
							toolbar.spacing_mut().item_spacing = egui::vec2(2.0, 0.0);
							toolbar.spacing_mut().button_padding = egui::vec2(4.0, 2.0);
							toolbar.spacing_mut().interact_size.y = 28.0;
							toolbar
								.painter()
								.rect_filled(toolbar_rect, 6.0, colors.raised);
							toolbar.painter().rect_stroke(
								toolbar_rect,
								6.0,
								egui::Stroke::new(1.0, colors.border),
								egui::StrokeKind::Inside,
							);
							let menu = action_button(
								&mut toolbar,
								crate::icons::Icon::More,
								"profiles-show-more",
							);
							menu.widget_info(|| {
								egui::WidgetInfo::labeled(
									egui::Role::Button,
									toolbar.is_enabled(),
									crate::i18n::translate_args(
										"timeline-deleted-message-actions-for",
										&[("user", &message.author.name)],
									),
								)
							});
							let mut popup = egui::Popup::menu(&menu);
							if context_menu {
								popup = popup.open_memory(Some(egui::SetOpenCommand::Bool(true)));
							}
							if context_menu
								|| (!menu.clicked()
									&& egui::Popup::position_of_id(toolbar.ctx(), popup.get_id())
										.is_some())
							{
								popup = popup.at_pointer_fixed();
							}
							let mut action = None;
							deleted_message_actions(popup, &mut action);
							match action {
								Some(DeletedLocalAction::ToggleHighlight) => {
									if !self.suppressed_deleted_highlight.remove(&id) {
										self.suppressed_deleted_highlight.insert(id);
									}
								}
								Some(DeletedLocalAction::Remove) => {
									self.remove_preserved = Some(id);
								}
								None => {}
							}
							self.toolbar = Some((id, toolbar_rect));
						} else {
							let react = state.can_react(id, None, true)
								|| message.reactions.as_ref().is_some_and(|items| {
									items
										.iter()
										.any(|r| state.can_react(id, Some(&r.emoji), true))
								});
							let can_pin = state.can_pin(message.channel, id);
							let can_delete = state.can_delete(message.channel, id);
							let link = state
								.channel(message.channel)
								.and_then(|channel| discord_url(channel, Some(id)));
							let quick_count = if react && !shift {
								self.quick_reactions
									.as_ref()
									.map_or(crate::reactions::QUICK_DEFAULTS.len(), Vec::len)
							} else {
								0
							};
							let buttons = quick_count
								+ 4 + usize::from(own) + if show_all_buttons {
								2 + usize::from(link.is_some())
									+ usize::from(can_delete) + usize::from(can_mark_unread)
									+ usize::from(can_pin)
							} else {
								0
							};
							let width = buttons as f32 * 30.0;
							let toolbar_rect = egui::Rect::from_min_size(
								egui::pos2(
									(rect.right() - 16.0 - width).max(rect.left()),
									rect.top() - 10.0,
								),
								egui::vec2(width, 28.0),
							);
							// A child overlay keeps hover from changing wrapping or cached row heights.
							let mut toolbar = ui.new_child(
								egui::UiBuilder::new()
									.id_salt("hover-actions")
									.max_rect(toolbar_rect)
									.layout(egui::Layout::left_to_right(egui::Align::Center)),
							);
							toolbar.spacing_mut().item_spacing = egui::vec2(2.0, 0.0);
							toolbar.spacing_mut().button_padding = egui::vec2(4.0, 2.0);
							toolbar.spacing_mut().interact_size.y = 28.0;
							toolbar
								.painter()
								.rect_filled(toolbar_rect, 6.0, colors.raised);
							toolbar.painter().rect_stroke(
								toolbar_rect,
								6.0,
								egui::Stroke::new(1.0, colors.border),
								egui::StrokeKind::Inside,
							);
							if react && !shift {
								let quick = self
									.quick_reactions
									.as_deref()
									.unwrap_or(crate::reactions::QUICK_DEFAULTS.as_slice());
								let mut last = None;
								for (index, text) in quick.iter().copied().enumerate() {
									let (emoji, reacted, enabled) =
										quick_reaction(state, message, text);
									let response = toolbar
										.push_id(("quick-reaction", index), |ui| {
											ui.add_enabled_ui(enabled, |ui| {
												crate::reactions::quick_button(ui, text, reacted)
											})
											.inner
										})
										.inner;
									last = Some(response.rect);
									if response.clicked() {
										self.reaction = Some((id, Some(emoji)));
										if !reacted {
											self.quick_reaction_used = Some(text);
										}
									}
								}
								if let Some(last) = last {
									let x = last.right() + 1.0;
									toolbar.painter().vline(
										x,
										last.y_range().shrink(6.0),
										egui::Stroke::new(1.0, colors.border),
									);
								}
							}
							if let Some((anchor, trigger)) = crate::reactions::add_button(
								&mut toolbar,
								react,
								state.reactions.busy(),
							) {
								self.reaction_picker = Some((id, anchor, trigger));
							}
							let can_reply = state.can_send(message.channel) && !message.ephemeral;
							let can_edit =
								!message.unsupported && state.can_edit(message.channel, id);
							if toolbar
								.add_enabled_ui(can_reply, |ui| {
									action_button(
										ui,
										crate::icons::Icon::Reply,
										"timeline-message-actions-reply",
									)
								})
								.inner
								.clicked()
							{
								selected_reply = Some(id);
							}
							if toolbar
								.add_enabled_ui(state.can_forward(id), |ui| {
									action_button(
										ui,
										crate::icons::Icon::Forward,
										"timeline-message-actions-forward",
									)
								})
								.inner
								.clicked()
							{
								self.forward_request = Some(id);
							}
							if own
								&& toolbar
									.add_enabled_ui(can_edit, |ui| {
										action_button(
											ui,
											crate::icons::Icon::Pencil,
											"timeline-message-actions-edit-message",
										)
									})
									.inner
									.clicked()
							{
								*editing = Some((message.channel, id, message.content.clone()));
								self.edit_started = true;
							}
							if show_all_buttons {
								let pinned = state.is_pinned(message.channel, id);
								if can_pin
									&& action_button(
										&mut toolbar,
										crate::icons::Icon::Pin,
										if pinned {
											"timeline-message-actions-unpin-message"
										} else {
											"timeline-message-actions-pin-message"
										},
									)
									.clicked()
								{
									self.pin_request = Some((message.channel, id, !pinned));
								}
								if can_mark_unread
									&& action_button(
										&mut toolbar,
										crate::icons::Icon::Inbox,
										"timeline-message-actions-mark-unread",
									)
									.clicked()
								{
									self.mark_unread = Some(id);
								}
								if let Some(link) = &link {
									copy_action_button(
										&mut toolbar,
										crate::icons::Icon::Link,
										"timeline-message-actions-copy-message-link",
										egui::Id::unique(("copy-link", state.generation, id)),
										&mut self.copy_feedback,
										|| link.clone(),
									);
								}
								copy_action_button(
									&mut toolbar,
									crate::icons::Icon::Copy,
									"message-menu-copy",
									egui::Id::unique(("copy-message", state.generation, id)),
									&mut self.copy_feedback,
									|| message.display_text().into_owned(),
								);
								copy_action_button(
									&mut toolbar,
									crate::icons::Icon::Hash,
									"timeline-message-actions-copy-message-id",
									egui::Id::unique(("copy-id", state.generation, id)),
									&mut self.copy_feedback,
									|| id.to_string(),
								);
							}
							if can_delete
								&& show_all_buttons && toolbar
								.push_id("quick-delete", |ui| {
									action_button(
										ui,
										crate::icons::Icon::Trash,
										"timeline-message-actions-delete-message",
									)
								})
								.inner
								.clicked()
							{
								self.quick_delete = Some((message.channel, id));
							}
							let menu = action_button(
								&mut toolbar,
								crate::icons::Icon::More,
								"profiles-show-more",
							);
							menu.widget_info(|| {
								egui::WidgetInfo::labeled(
									egui::Role::Button,
									toolbar.is_enabled(),
									crate::i18n::translate_args(
										"timeline-message-actions-for",
										&[("user", &message.author.name)],
									),
								)
							});
							let mut popup = egui::Popup::menu(&menu).id(egui::Id::unique((
								"message-menu",
								state.generation,
								id,
							)));
							if context_menu {
								popup = popup.open_memory(Some(egui::SetOpenCommand::Bool(true)));
							}
							if context_menu
								|| (!menu.clicked()
									&& egui::Popup::position_of_id(toolbar.ctx(), popup.get_id())
										.is_some())
							{
								popup = popup.at_pointer_fixed();
							}
							message_actions_with(
								popup,
								(
									message,
									link.as_deref(),
									&self.extension_actions,
									&mut self.extension_request,
								),
								(own, can_reply, can_edit, can_delete),
								(
									can_mark_read.then_some(&mut self.mark_read),
									can_mark_unread.then_some(&mut self.mark_unread),
									&mut selected_reply,
								),
								(editing, &mut self.edit_started),
								deleting,
								(
									can_pin,
									state.is_pinned(message.channel, id),
									&mut self.pin_request,
								),
								(
									state.can_create_thread(message.channel)
										&& state.thread_of(message).is_none(),
									&mut self.thread_request,
								),
								(state.can_forward(id), &mut self.forward_request),
								message
									.reactions
									.as_ref()
									.filter(|_| state.can_read_history(message.channel))
									.and_then(|items| items.first())
									.map(|reaction| {
										(reaction.emoji.clone(), &mut self.reaction_users)
									}),
								(self.quick_mention, &mut self.quick_mention_insert),
								self.view_raw,
								None,
							);
							self.toolbar = Some((id, toolbar_rect));
						}
					}
					if selected_reply.or(state.reply_target()) == Some(id)
						|| self.highlighted.is_some_and(|(target, _)| target == id)
					{
						ui.painter().set(
							background,
							egui::Shape::rect_filled(
								rect,
								0.0,
								crate::design::row_highlight(ui, colors.accent, 0.25),
							),
						);
					}
				});
				measurements.push((
					id,
					row_height_key(message, previous, self.unread_boundary, state, deleted),
					response.response.rect.height(),
				));
			}
			let used: f32 = self.rows[..end].iter().map(|(_, height)| *height).sum();
			ui.add_space((total - used).max(0.0));
			for (index, (pending, height)) in pending_rows.iter().enumerate() {
				let compact = index > 0
					|| state.timeline.iter().next_back().is_some_and(|previous| {
						let now = crate::local_time::now();
						state
							.user
							.as_ref()
							.is_some_and(|user| user.id == previous.author.id)
							&& !previous.unsupported
							&& !previous.extra_content.any()
							&& timestamp(previous.id).date() == now.date()
							&& (now - timestamp(previous.id)).whole_seconds() < 300
					});
				let top = ui.cursor().top() - content_top;
				if top + height < viewport.min.y - 100.0 || top > viewport.max.y + 100.0 {
					ui.add_space(*height);
					continue;
				}
				let response = ui.push_id(("pending", &pending.nonce), |ui| {
					crate::pending::show(
						ui,
						pending,
						(
							compact,
							group_gap(self.compact_messages),
							self.compact_messages,
						),
						state,
						(
							avatars,
							&mut self.opening,
							profile,
							&mut self.channel_reference,
							&mut self.pending_formatted,
						),
						upload,
						(&mut self.restore_pending, &mut self.cancel_upload),
					);
				});
				let measured = response.response.rect.height();
				if (measured - height).abs() > 1.0 {
					ui.ctx().request_discard("Pending message height settled");
					ui.ctx().request_repaint();
				}
				self.pending_heights.insert(pending.nonce.clone(), measured);
			}
			// Only the end of the conversation has extra space; it scrolls with the messages.
			ui.add_space(end_padding);
			// Visible rows occupy their measured height immediately; leading overscan
			// still occupies its old height until the next anchored pass.
			for (index, (_, _, height)) in (first..end).zip(&measurements) {
				if index >= anchor {
					self.rows[index].1 = *height;
				}
			}
			viewport.min.y
		});
		self.scroll_offset = output.state.clamped_offset().y;
		if jumped_to.is_some_and(|target| (self.scroll_offset - target).abs() > 1.0) {
			self.jump = false;
			ui.ctx().request_discard("Timeline live edge settled");
		}
		// ScrollArea applies wheel input after laying out its contents. Preserve that
		// movement when new row measurements rebuild the timeline on the next pass.
		let spare = if welcome {
			0.0
		} else {
			(output.inner_rect.height() - lead_packed).max(0.0)
		};
		let lead = spare;
		let (anchor, _, anchor_top) = visible_range(
			&self.rows,
			(output.state.clamped_offset().y - lead).max(0.0),
			(output.state.clamped_offset().y + output.inner_rect.height() - lead).max(0.0),
		);
		self.anchor = self
			.rows
			.get(anchor)
			.map(|(id, _)| (*id, output.state.clamped_offset().y - lead - anchor_top));
		if selected_reply.is_some() {
			state.reply = selected_reply.map(client_core::Reply::to);
			self.reply_started = true;
		}
		let distance_from_bottom =
			(output.content_size.y - output.state.clamped_offset().y - output.inner_rect.height())
				.max(0.0);
		let whole_conversation_visible =
			state.older_exhausted && packed <= output.inner_rect.height() + 3.0;
		let at_bottom = distance_from_bottom <= 3.0 || whole_conversation_visible;
		// The live edge counts even when service latest metadata outlived a deleted message;
		// otherwise the unread banners could never resolve for that channel.
		self.at_current_latest = state.live_edge_latest().is_some()
			|| state.timeline.iter().next_back().is_some_and(|message| {
				state.channels.iter().any(|channel| {
					Some(channel.id) == state.selected && channel.last_message == Some(message.id)
				})
			});
		let channel_latest = state
			.selected
			.and_then(|channel| state.channel(channel))
			.and_then(|channel| channel.last_message);
		let scrolled_toward_bottom = ui.input(|input| {
			(scroll_delta < 0.0
				&& (session.holding()
					|| input
						.pointer
						.hover_pos()
						.is_some_and(|pos| output.inner_rect.contains(pos))))
				|| (input.pointer.any_down() && output.state.clamped_offset().y > output.inner)
		});
		if at_bottom && (can_load_newer || self.at_current_latest) {
			if can_load_newer {
				if scrolled_toward_bottom {
					self.load_newer = true;
					self.browse_away();
					if autoscroll_delta == 0.0 {
						ui.ctx().request_repaint();
					}
				}
			} else if scrolled_toward_bottom {
				self.target_browsing = false;
				self.hold_read_ack = false;
				// Scrolling down to the live edge reads the section, so its banner goes away.
				self.unread_dismissed = Some(channel_latest);
				if state.history_targeted || state.history_after.is_some() {
					self.latest = true;
				}
				if autoscroll_delta == 0.0 {
					ui.ctx().request_repaint();
				}
			}
		}
		let was_following = self.following;
		self.following = at_bottom && !self.target_browsing;
		if self.following
			&& self.at_current_latest
			&& !state.history_targeted
			&& state.history_after.is_none()
			&& ui.input(|i| i.focused)
			&& let Some(latest) = state.live_edge_latest()
		{
			self.seen_latest = Some(latest);
			// A focused reader at the live edge reads each arrival as it lands: nothing they
			// watched may raise the banner or add to its count. An unacknowledged join keeps
			// its banner until the reader scrolls toward the bottom or marks it read.
			if !self.hold_read_ack && ui.is_enabled() {
				self.unread_dismissed = Some(channel_latest);
			}
		}
		if self.following
			&& !self.hold_read_ack
			&& ui.is_enabled()
			&& self.mark_unread.is_none()
			&& !state.history_targeted
			&& state.history_after.is_none()
			&& ui.input(|i| i.focused)
			&& let Some(latest) = state.live_edge_latest()
			&& self.auto_read_attempt != Some(latest)
			&& self.at_current_latest
			&& state.can_mark_read(latest)
		{
			// One automatic attempt per viewed latest message; failed ACKs remain manually retryable.
			self.auto_read_attempt = Some(latest);
			self.mark_read = Some(latest);
		}
		let mut reflow = false;
		for (id, key, height) in measurements {
			self.measured_rows.insert(id);
			if self
				.heights
				.get(&id)
				.is_none_or(|(old_key, old)| *old_key != key || (*old - height).abs() > 1.0)
			{
				self.heights.insert(id, (key, height));
				reflow = true;
			}
		}
		if reflow {
			self.reflow_frames = self.reflow_frames.saturating_add(1);
			self.consecutive_reflows = self.consecutive_reflows.saturating_add(1);
			self.revision = u64::MAX;
			let user_scrolling = scroll_delta != 0.0 || session.holding();
			if was_following && !user_scrolling {
				self.following = true;
				self.jump = true;
				// An anchored reader keeps this frame's places. The next frame
				// applies the new leading height through the scroll anchor.
				if !dimensions_changed || channel_changed {
					ui.ctx().request_discard("Timeline message heights settled");
				}
			}
			ui.ctx().request_repaint();
		}
		if !reflow {
			self.consecutive_reflows = 0;
		}
		// Explicit upward input requests one page even when a short view cannot scroll.
		// Idle layout still never drains history merely to fill the viewport.
		self.load_older = output.state.clamped_offset().y < 160.0
			&& ui.input(|i| {
				scroll_delta > 0.0
					&& (session.holding()
						|| i.pointer
							.hover_pos()
							.is_some_and(|pos| output.inner_rect.contains(pos)))
			}) && state.can_load_older();
		if self.load_older {
			self.browse_away();
		}
		// Discord-style overlays: an unread strip hangs from the top edge, the typing indicator
		// floats in the reserved strip above the composer, and a round control offers the way
		// back to the live edge. They are painted after the scroll area so they sit above the
		// messages and win the hit-test.
		let area = output.inner_rect;
		let now = std::time::Instant::now();
		let typing = state
			.selected
			.filter(|channel| crate::typing::active(state, *channel, now));
		// The bottom edge fades into the composer: one continuous ramp from nothing down to the
		// chat surface, with no flat band anywhere in it. While someone is typing the ramp runs
		// tall enough to carry the indicator, and denser once the reader has scrolled away from
		// the live edge, so the line stays legible over the messages behind it.
		//
		// A see-through surface (window transparency or a background image) cannot hide messages
		// without also tinting what shows through, so its ramp only ever reaches the surface's
		// own tint, and at the live edge, where the reserved strip is empty, it is skipped.
		let surface = crate::design::section_surface(
			ui,
			crate::design::window_palette(ui).chat,
			crate::design::ImageSection::MessageList,
		);
		let see_through = surface.a() < 255;
		let fade_height = if see_through && self.following {
			0.0
		} else if typing.is_some() {
			crate::typing::OVERLAY_HEIGHT + 8.0
		} else {
			20.0
		};
		let dense = if see_through {
			surface
		} else if self.following {
			surface.gamma_multiply(0.88)
		} else {
			surface.to_opaque()
		};
		let fade_rect = egui::Rect::from_min_max(
			egui::pos2(area.left(), (area.bottom() - fade_height).max(area.top())),
			area.right_bottom(),
		);
		let mut fade = egui::Mesh::default();
		// Stacked strips approximate a smooth ease instead of a straight ramp, which reads as a
		// visible edge where it starts.
		const FADE_STEPS: usize = 12;
		for step in 0..=FADE_STEPS {
			let t = step as f32 / FADE_STEPS as f32;
			let y = fade_rect.top() + fade_rect.height() * t;
			let color = dense.gamma_multiply(t * t * (3.0 - 2.0 * t));
			fade.colored_vertex(egui::pos2(fade_rect.left(), y), color);
			fade.colored_vertex(egui::pos2(fade_rect.right(), y), color);
			if step > 0 {
				let base = (step as u32 - 1) * 2;
				fade.add_triangle(base, base + 1, base + 3);
				fade.add_triangle(base, base + 3, base + 2);
			}
		}
		ui.painter()
			.with_clip_rect(area)
			.add(egui::Shape::mesh(fade));
		if let Some(channel) = typing {
			crate::typing::overlay(
				ui,
				egui::Rect::from_min_max(
					egui::pos2(
						area.left() + 16.0,
						(area.bottom() - crate::typing::OVERLAY_HEIGHT).max(area.top()),
					),
					egui::pos2(area.right() - 16.0, area.bottom()),
				),
				state,
				channel,
				now,
			);
		}
		let browsing_history = state.history_targeted
			|| state.history_before.is_some()
			|| state.history_after.is_some();
		let missed = state.show_missed_banner();
		let opening_unread =
			missed && state.freshness == model::Freshness::Loading && state.history_pending;
		let raise_unread = missed
			&& (state.timeline.iter().next().is_some() || opening_unread)
			&& (opening_unread
				|| self.hold_read_ack
				|| !(self.following
					&& self.at_current_latest
					&& state.live_edge_latest().is_some()
					&& ui.input(|input| input.focused)));
		// Once raised, the banner stays with its divider for the rest of the visit, unless the
		// reader dismissed it and nothing newer has arrived since.
		let dismissed = self.unread_dismissed == Some(channel_latest);
		let kept_unread = self.unread_session && self.unread_boundary.is_some() && !dismissed;
		let show_unread = (raise_unread || kept_unread) && !dismissed;
		let can_jump_unread = show_unread && (state.can_jump_unread() || kept_unread);
		// Latest-message metadata can outlive a deleted message. A complete, visible
		// latest page has nowhere useful to jump; targeted pages still need navigation.
		// Older history needs no bar of its own: the round control leads back to the present.
		if show_unread
			&& (!whole_conversation_visible
				|| browsing_history
				|| opening_unread
				|| self.hold_read_ack
				|| kept_unread)
		{
			self.unread_session |= self.unread_boundary.is_some();
			let summary = self.unread_summary(state);
			let (jump_unread, mark_read) =
				unread_banner(ui, banner_rect(area), can_jump_unread, summary.as_deref());
			if jump_unread {
				if state.can_jump_unread() {
					self.unread_jump = true;
					self.browse_away();
				} else if let Some(boundary) = self.unread_boundary {
					// The section was acknowledged during this visit; its divider is still loaded.
					self.request_reply_target(boundary);
				}
				// The reader is at the section now; only later arrivals bring the banner back.
				self.unread_dismissed = Some(channel_latest);
			}
			if mark_read {
				self.unread_dismissed = Some(channel_latest);
				self.hold_read_ack = false;
				self.mark_channel_read = state.selected;
			}
		}
		// Older pages appended to the live timeline keep their cursor after loading; that
		// alone must not raise the bar the moment a reader nudges upward. Only pages that are
		// detached from the live edge (targeted or forward history) show it immediately.
		let detached_page = state.history_targeted || state.history_after.is_some();
		let unread = state
			.selected
			.is_some_and(|channel| state.missed(channel) == Some(true));
		// Messages that landed at the live edge after the reader last had it on screen.
		let new_below = if self.following || browsing_history || !self.at_current_latest {
			0
		} else {
			self.seen_latest
				.or(self.unread_dismissed.flatten())
				.map_or(0, |seen| {
					state.timeline.iter().filter(|m| m.id > seen).count()
				})
		};
		self.present_control = None;
		if (!self.following && distance_from_bottom > PRESENT_CONTROL_SCREENS * area.height())
			|| (self.target_browsing && !(at_bottom && unread))
			|| detached_page
			|| new_below > 0
		{
			// A control on the right edge, not a bar across the conversation: it says the
			// same thing with far less furniture and never covers a message being read.
			let label = (new_below > 0).then(|| {
				crate::i18n::translate_count(
					"timeline-present-control-new-messages",
					new_below,
					&[],
				)
			});
			let (rect, present) = present_control(ui, area, unread, label.as_deref());
			self.present_control = Some(rect);
			if present {
				if browsing_history {
					self.latest = true;
				}
				if distance_from_bottom > 0.5 && !browsing_history && !self.instant_scrolling {
					// Glide back so the reader keeps their place in the conversation.
					self.target_browsing = false;
					self.present_scroll = Some((output.state.clamped_offset().y, 0.0));
				} else {
					self.follow_latest(state);
				}
				ui.ctx().request_repaint();
			}
		}
		if let Some((message_id, attachment_id)) = self.pending_viewer
			&& state.timeline.get(message_id).is_some()
		{
			self.pending_viewer = None;
			self.embed_viewing = None;
			self.viewing = Some((message_id, attachment_id));
		}
		self.show_fullscreen_video(ui.ctx(), state);
		if let Some((message, media)) = self.download.embed_view_request.take()
			&& let Some(source) = display_message(state, message)
		{
			self.viewing = None;
			self.component_viewing = None;
			self.embed_viewing = Some((
				message,
				Revealed::fingerprint(source),
				model::Attachment {
					id: Id(0),
					filename: "Embed image.png".into(),
					description: None,
					content_type: Some("image/png".into()),
					size: 0,
					media,
					spoiler: false,
					duration_ms: None,
					waveform: Vec::new(),
				},
			));
		}
		if self.embed_viewing.is_some() || self.viewing.is_some() {
			let (scroll_delta, shift_held) =
				ui.input(|i| (i.smooth_scroll_delta.y, i.modifiers.shift));
			if scroll_delta != 0.0 {
				self.apply_viewer_zoom_scroll(scroll_delta, shift_held);
			}
		}
		if let Some((message, fingerprint, image)) = &self.embed_viewing {
			let allowed = !state.timeline.is_deleted(*message)
				&& display_message(state, *message).is_some_and(|source| {
					!source.embeds_suppressed
						&& Revealed::fingerprint(source) == *fingerprint
						&& (!crate::embeds::has_media_spoilers(source)
							|| self
								.revealed
								.get(message)
								.is_some_and(|reveal| reveal.media && reveal.matches(source)))
				});
			if !allowed
				|| crate::attachments::viewer(
					ui,
					std::slice::from_ref(image),
					image.id,
					avatars,
					&mut self.download,
					&mut self.opening,
					state.demo,
				)
				.is_none()
			{
				self.embed_viewing = None;
			}
		}
		if let Some((message_id, attachment_id)) = self.viewing {
			let message = state
				.timeline
				.get(message_id)
				.or_else(|| {
					state
						.interactions
						.ephemeral
						.iter()
						.find(|message| message.id == message_id)
				})
				.filter(|m| {
					if let Some(identity) = self.component_viewing {
						identity
							== (
								m.id,
								egui::Id::unique((&m.components, &m.attachments)).value(),
							)
					} else {
						!crate::embeds::has_media_spoilers(m)
							|| self
								.revealed
								.get(&m.id)
								.is_some_and(|reveal| reveal.media && reveal.matches(m))
					}
				});
			self.viewing = message.and_then(|m| {
				crate::attachments::viewer(
					ui,
					if self.component_viewing.is_some() {
						m.attachments
							.iter()
							.find(|a| a.id == attachment_id)
							.map(std::slice::from_ref)
							.unwrap_or(&[])
					} else {
						&m.attachments
					},
					attachment_id,
					avatars,
					&mut self.download,
					&mut self.opening,
					state.demo,
				)
				.map(|id| (message_id, id))
			});
		}
	}
}
/// Offline exercise of unread navigation, reply history and returning to the live edge.
#[cfg(feature = "demo")]
pub fn debug_unread_navigation_check(state: &mut State) {
	use client_core::{Command, Envelope, Event, read_state};
	let channel = state.selected.unwrap();
	let template = state.timeline.iter().next().unwrap().clone();
	let message = |id| Message {
		poll: None,
		id: Id(id),
		content: format!("Synthetic message {id}"),
		reply_to: None,
		..template.clone()
	};
	let apply = |state: &mut State, event| {
		state.apply(Envelope {
			generation: state.generation,
			event,
		});
	};
	let page = |state: &mut State, start, end| {
		apply(
			state,
			Event::History {
				channel,
				request: state.request,
				older: state.history_before.is_some(),
				messages: (start..=end).map(&message).collect(),
			},
		);
	};
	let ctx = egui::Context::default();
	let mut view = TimelineView {
		instant_scrolling: true,
		..Default::default()
	};
	let frame = |view: &mut TimelineView, state: &mut State| {
		for _ in 0..5 {
			ctx.run_ui(
				egui::RawInput {
					focused: true,
					screen_rect: Some(egui::Rect::from_min_size(
						egui::Pos2::ZERO,
						egui::vec2(900.0, 600.0),
					)),
					..Default::default()
				},
				|ui| {
					view.show_with_scroll(
						ui,
						state,
						&mut None,
						&mut None,
						(
							&mut crate::avatars::Avatars::default(),
							&mut crate::profiles::ProfileSession::default(),
						),
						None,
						&mut crate::scroll::Session::default(),
					);
				},
			)
			.drop_without_applying_deltas();
		}
	};
	state.history(None);
	page(state, 451, 500);
	state
		.apply_read_state(read_state::Event::Ack {
			channel,
			message: Some(Id(499)),
			manual: true,
			mention_count: Some(0),
			version: None,
		})
		.unwrap();
	frame(&mut view, state);
	let count = state.timeline.row_count();
	assert!(
		state.open_unread().is_none(),
		"Loaded unread must scroll locally"
	);
	assert_eq!(state.search_target, Some(Id(500)));
	assert_eq!(state.timeline.row_count(), count);
	view.browse_away();
	frame(&mut view, state);
	assert_eq!(view.highlighted.map(|(id, _)| id), Some(Id(500)));
	view.follow_latest(state);
	frame(&mut view, state);
	assert_eq!(view.mark_read.take(), Some(Id(500)));
	let Command::MarkRead { request, .. } = state.prepare_mark_read(Id(500)).unwrap() else {
		panic!("Expected read acknowledgement");
	};
	state
		.apply_read_state(read_state::Event::Result {
			channel,
			message: Id(500),
			request,
			result: Ok(()),
		})
		.unwrap();

	// Opening an unloaded reply preserves the read marker and only offers history navigation.
	state.reply = Some(client_core::Reply::to(Id(100)));
	assert!(state.open_reply_target(Id(100)).is_some());
	page(state, 51, 100);
	frame(&mut view, state);
	assert_eq!(state.missed(channel), Some(false));
	assert!(!state.show_missed_banner());
	assert!(state.can_load_newer() && view.present_control.is_some());
	assert!(view.mark_read.is_none());
	let Command::History { after, .. } = state.newer_history().unwrap() else {
		panic!("History");
	};
	assert_eq!(after, Some(Id(100)));
	page(state, 101, 150);
	apply(
		state,
		Event::Delete {
			channel,
			id: Id(150),
		},
	);
	let Command::History { after, .. } = state.newer_history().unwrap() else {
		panic!("History");
	};
	assert_eq!(
		after,
		Some(Id(150)),
		"Deleted trailing rows must not rewind pagination"
	);

	// Older pagination must not disable acknowledgement at the retained live edge.
	state.history(None);
	page(state, 451, 500);
	view.follow_latest(state);
	frame(&mut view, state);
	assert!(state.older_history().is_some());
	page(state, 401, 450);
	apply(state, Event::Message(message(501)));
	frame(&mut view, state);
	assert_eq!(view.mark_read.take(), Some(Id(501)));
	assert_eq!(state.live_edge_latest(), Some(Id(501)));
	apply(state, Event::Message(message(502)));

	// Once the bounded window evicts its newest end, live arrivals cannot bridge the gap.
	for end in (50..=400).rev().step_by(50) {
		assert!(state.older_history().is_some());
		page(state, end - 49, end);
	}
	assert!(state.history_targeted);
	assert!(state.live_edge_latest().is_none());
	apply(
		state,
		Event::Delete {
			channel,
			id: Id(100),
		},
	);
	apply(state, Event::Message(message(503)));
	assert!(state.timeline.get(Id(503)).is_none());
	view.follow_latest(state);
	assert!(
		view.latest,
		"Sending from detached history must request the present page"
	);
	assert_eq!(state.missed(channel), Some(true));
	assert_eq!(
		centered_offset(&[(Id(1), 2000.0)], Id(1), 600.0, 2000.0),
		0.0
	);
}

#[cfg(test)]
#[path = "pending_tests.rs"]
mod pending_tests;

/// Offline check that the gesture uses its saved preset instead of recommendations.
#[cfg(all(debug_assertions, feature = "demo"))]
impl crate::MessagingUi {
	pub fn debug_double_click_reaction_check(mut state: State, mut message: Message) {
		state.timeline.clear();
		state.read_state.reset();
		state.selected = Some(message.channel);
		message.content = "preset-check".into();
		message.attachments.clear();
		message.embeds.clear();
		message.reactions = Some(vec![]);
		let id = message.id;
		state.user = Some(message.author.clone());
		state.timeline.insert(message, false, false).unwrap();
		let ctx = egui::Context::default();
		crate::design::apply(&ctx);
		let preferences = model::ReadingPreferences {
			double_click_reaction_enabled: true,
			double_click_reaction: 3,
			..Default::default()
		};
		let mut view = TimelineView {
			quick_reactions: Some(vec!["🚀", "👍", "😂"]),
			double_click_reaction: Some(preferences.double_click_emoji()),
			..Default::default()
		};
		let mut avatars = crate::avatars::Avatars::default();
		let mut time = 0.0;
		let mut scroll = crate::scroll::Session::default();
		let modifiers = std::cell::Cell::new(egui::Modifiers::NONE);
		let labels = std::cell::RefCell::new(Vec::<String>::new());
		let menu_id = egui::Id::unique(("message-menu", state.generation, id));
		let mut render = |view: &mut TimelineView, mut events: Vec<egui::Event>| {
			events.insert(0, egui::Event::ModifiersChanged(modifiers.get()));
			time += 1.0 / 60.0;
			let output = ctx.run_ui(
				egui::RawInput {
					screen_rect: Some(egui::Rect::from_min_size(
						egui::Pos2::ZERO,
						egui::vec2(900.0, 600.0),
					)),
					time: Some(time),
					events,
					..Default::default()
				},
				|ui| {
					view.show_with_scroll(
						ui,
						&mut state,
						&mut None,
						&mut None,
						(
							&mut avatars,
							&mut crate::profiles::ProfileSession::default(),
						),
						None,
						&mut scroll,
					);
				},
			);
			let y = output.shapes.iter().find_map(|shape| match &shape.shape {
				egui::Shape::Text(text) if text.galley.text() == "preset-check" => {
					Some(text.pos.y + text.galley.size().y * 0.5)
				}
				_ => None,
			});
			*labels.borrow_mut() = output
				.shapes
				.iter()
				.filter_map(|shape| match &shape.shape {
					egui::Shape::Text(text) => Some(text.galley.text().to_owned()),
					_ => None,
				})
				.collect();
			output.drop_without_applying_deltas();
			y
		};
		for _ in 0..5 {
			render(&mut view, vec![]);
		}
		let pos = egui::pos2(450.0, render(&mut view, vec![]).expect("message laid out"));
		assert!(!model::ReadingPreferences::default().double_click_reaction_enabled);
		for enabled in [false, true] {
			view.double_click_reaction = enabled.then_some(preferences.double_click_emoji());
			for _ in 0..30 {
				render(&mut view, vec![]);
			}
			for _ in 0..2 {
				for pressed in [true, false] {
					render(
						&mut view,
						vec![
							egui::Event::PointerMoved(pos),
							egui::Event::PointerButton {
								pos,
								button: egui::PointerButton::Primary,
								pressed,
								modifiers: egui::Modifiers::NONE,
							},
						],
					);
				}
			}
			if !enabled {
				assert!(
					view.reaction.is_none(),
					"disabled double-click must not react"
				);
			}
		}
		assert_eq!(
			view.reaction,
			Some((
				id,
				Some(model::ReactionEmoji {
					id: None,
					name: Some("🎉".into())
				})
			))
		);
		modifiers.set(egui::Modifiers::SHIFT);
		render(&mut view, vec![egui::Event::PointerMoved(pos)]);
		let more = view.toolbar.expect("Shift toolbar").1.right_center() - egui::vec2(14.0, 0.0);
		render(&mut view, vec![egui::Event::PointerMoved(more)]);
		render(&mut view, vec![]);
		assert!(
			labels
				.borrow()
				.iter()
				.any(|label| label == &crate::i18n::translate("profiles-show-more")),
			"action label appears without waiting for the tooltip delay: {:?} {:?}",
			labels.borrow(),
			view.toolbar
		);
		for pressed in [true, false] {
			render(
				&mut view,
				vec![egui::Event::PointerButton {
					pos: more,
					button: egui::PointerButton::Primary,
					pressed,
					modifiers: egui::Modifiers::SHIFT,
				}],
			);
		}
		assert!(
			egui::Popup::is_id_open(&ctx, menu_id),
			"Shift-click opens More"
		);
		render(&mut view, vec![]);
		assert!(
			egui::Popup::is_id_open(&ctx, menu_id),
			"More stays open with Shift held"
		);
		modifiers.set(egui::Modifiers::NONE);
		render(&mut view, vec![]);
		assert!(
			egui::Popup::is_id_open(&ctx, menu_id),
			"More stays open after releasing Shift"
		);
		println!("Immediate message labels and Shift menu checks passed.");
		println!("Double-click uses the saved reaction independently of recommendations");
	}

	#[test]
	fn vencord_timeline_mods_enabled_vs_disabled() {
		let _guard = crate::vencord_mods::FLAG_LOCK.lock().unwrap();
		let mut view = TimelineView::default();
		let mut state = State::default();
		let mut blocked_msg = text_message(100);
		blocked_msg.author.id = Id(777);
		state.apply_user_action_event(client_core::user_actions::Event::Relationship {
			user: Id(777),
			blocked: Some(true),
			friend: None,
			incoming: None,
			outgoing: None,
			name: None,
		});

		// 1. no_blocked_messages
		assert!(!view.should_hide_message(&state, &blocked_msg));
		view.no_blocked_messages = true;
		assert!(view.should_hide_message(&state, &blocked_msg));
		view.no_blocked_messages = false;

		// 2. no_unblock_to_jump
		state.selected = Some(blocked_msg.channel);
		state.channels.push(model::Channel {
			id: blocked_msg.channel,
			guild: None,
			parent_id: None,
			position: 0,
			name: "dm".into(),
			kind: 1,
			recipients: vec![],
			member_list_id: None,
			tags: None,
			message_count: None,
			icon: None,
			last_message: None,
		});
		state.freshness = model::Freshness::Fresh;
		state
			.timeline
			.insert(blocked_msg.clone(), false, false)
			.unwrap();
		assert!(!view.can_jump_to_reply(&state, blocked_msg.id));
		view.no_unblock_to_jump = true;
		assert!(view.can_jump_to_reply(&state, blocked_msg.id));
		view.no_unblock_to_jump = false;

		// 3. quick_mention
		assert_eq!(
			crate::vencord_mods::format_quick_mention(777, view.quick_mention.into()),
			None
		);
		view.quick_mention = true;
		assert_eq!(
			crate::vencord_mods::format_quick_mention(777, view.quick_mention.into()).as_deref(),
			Some("<@777> ")
		);

		// 4. quick_reply
		view.rows = vec![(Id(1), 40.0), (Id(2), 40.0)];
		assert_eq!(view.step_quick_reply(true), None);
		view.quick_reply = true;
		assert_eq!(view.step_quick_reply(true), Some(Id(2)));
		assert_eq!(view.step_quick_reply(true), Some(Id(1)));
		assert_eq!(view.step_quick_reply(false), Some(Id(2)));
		assert_eq!(view.step_quick_reply(false), None);

		// 5. mention_avatars & 10. valid_user
		set_mention_avatars(false);
		assert!(!mention_avatars());
		view.mention_avatars = true;
		set_mention_avatars(view.mention_avatars);
		assert!(mention_avatars());
		set_mention_avatars(false);

		set_valid_user(false);
		assert_eq!(
			crate::vencord_mods::resolve_unknown_mention(42, Some("alice"), valid_user().into()),
			"@42"
		);
		view.valid_user = true;
		set_valid_user(view.valid_user);
		assert_eq!(
			crate::vencord_mods::resolve_unknown_mention(42, Some("alice"), valid_user().into()),
			"@alice"
		);
		set_valid_user(false);

		// 7. message_link_embeds
		let link = "https://discord.com/channels/1/2/3";
		assert_eq!(
			crate::vencord_mods::parse_message_link(link, view.message_link_embeds.into()),
			None
		);
		view.message_link_embeds = true;
		assert_eq!(
			crate::vencord_mods::parse_message_link(link, view.message_link_embeds.into()),
			Some((Some(1), 2, 3))
		);

		// 8. message_logger
		view.log_message_edit(Id(10), "before");
		view.log_message_delete(Id(11), "gone");
		assert!(
			view.message_log
				.edit_history(10, view.message_logger.into())
				.is_empty()
		);
		assert_eq!(
			view.message_log
				.deleted_content(11, view.message_logger.into()),
			None
		);
		view.message_logger = true;
		view.log_message_edit(Id(10), "before");
		view.log_message_delete(Id(11), "gone");
		assert_eq!(
			view.message_log
				.edit_history(10, view.message_logger.into()),
			&["before".to_owned()]
		);
		assert_eq!(
			view.message_log
				.deleted_content(11, view.message_logger.into()),
			Some("gone")
		);

		// 9. valid_reply
		assert_eq!(
			crate::vencord_mods::resolve_reply_preview(
				None,
				Some("cached"),
				view.valid_reply.into()
			),
			None
		);
		view.valid_reply = true;
		assert_eq!(
			crate::vencord_mods::resolve_reply_preview(
				None,
				Some("cached"),
				view.valid_reply.into()
			),
			Some("cached")
		);

		// 11. super_reaction_tweaks
		assert_eq!(view.max_super_reaction_limit(), usize::MAX);
		view.super_reaction_tweaks = true;
		assert_eq!(view.max_super_reaction_limit(), 3);

		// 12. theme_attributes
		assert!(view.theme_attributes_for(&blocked_msg, true).is_empty());
		view.theme_attributes = true;
		assert_eq!(view.theme_attributes_for(&blocked_msg, true).len(), 2);

		// 13. image_zoom
		view.apply_viewer_zoom_scroll(4.0, false);
		assert_eq!(view.viewer_zoom, 1.0);
		view.image_zoom = true;
		view.apply_viewer_zoom_scroll(4.0, false);
		assert!(view.viewer_zoom > 1.0);

		// 16. show_timeout_duration
		assert_eq!(
			crate::vencord_mods::format_timeout_remaining(90, view.show_timeout_duration.into()),
			None
		);
		view.show_timeout_duration = true;
		assert_eq!(
			crate::vencord_mods::format_timeout_remaining(90, view.show_timeout_duration.into())
				.as_deref(),
			Some("1m 30s")
		);
	}
}

#[cfg(test)]
mod tests;
