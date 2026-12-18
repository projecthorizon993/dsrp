#![allow(clippy::items_after_test_module)]
//! Native egui views; emits commands without owning transports or session credentials.
mod account_badge;
mod account_menu;
#[cfg(test)]
mod appearance_transparency_tests;
mod archives;
mod audio;
mod forwarding;
mod role_names;
pub use audio::{AudioCommand, AudioState, AudioUi};
mod video;
pub use video::{VideoCommand, VideoState, VideoUi};
mod attachments;
pub mod external_upload;
pub mod vencord_mods;
pub use attachments::DownloadUi;
mod avatars;
#[cfg(feature = "demo")]
pub use avatars::media::debug_heic_layout_check;
pub use avatars::media::{Lane, MAX_FRAMES, Motion, Rendition, Size, fit_edge, is_motion_video};
pub use avatars::{EMBED_EDGE, GifFrames};
mod categories;
#[cfg(feature = "demo")]
pub use categories::debug_thread_navigation_check;
#[cfg(feature = "demo")]
pub use timeline::debug_unread_navigation_check;
mod channel_marks;
mod channel_menu;
mod channel_permissions;
#[cfg(test)]
mod channel_welcome_tests;
pub mod clean_links;
mod components;
mod composer_text;
#[cfg(any(test, all(debug_assertions, feature = "demo")))]
mod recovery_demo;
#[cfg(all(debug_assertions, feature = "demo"))]
pub use recovery_demo::check as debug_resume_send_check;
pub mod design;
mod embeds;
mod extension_account_actions;
mod extension_actions;
mod extension_admin_actions;
mod extension_app;
mod extension_server_actions;
mod extensions_ui;
pub mod proxy_auth;
mod rich_presence;
mod theme_editor;
mod thread_create;
pub use extensions_ui::{ExtensionContext, ExtensionEntry, ExtensionRequest, ExtensionUi};
pub mod emoji;
pub mod emoji_details;
mod emoji_picker;
mod emoticons;
pub mod fonts;
pub mod i18n;
#[cfg(all(debug_assertions, feature = "demo"))]
pub fn debug_channel_creation(state: client_core::State) {
	channel_menu::debug_creation(state);
}
mod channel_pill;
mod formatting;
mod forum;
mod forum_settings;
mod friends;
mod group_menu;
mod guild_folders;
mod highlight;
pub mod icons;
mod interface_tweaks;
mod invites;
pub mod local_time;
mod member_search;
mod mentions;
mod messaging_permissions;
mod notification_settings;
mod notifications;
mod pending;
mod post_menu;
mod profiles;
mod slash_builtin;
mod slash_commands;
mod stickers;
/// Synthetic global profile used exclusively by the desktop's offline command adapter.
#[cfg(any(test, feature = "demo"))]
pub fn synthetic_own_profile(user: &model::User) -> model::UserProfile {
	profiles::synthetic(user, None)
}
mod contact_editor;
pub mod dialog;
mod join_server;
mod keybinds;
mod onboarding;
mod polls;
mod profile_edit;
mod reactions;
mod reading;
mod registered_games;
pub mod screen;
pub mod scroll;
mod search;
#[cfg(test)]
mod search_navigation_tests;
pub mod select;
mod server_admin;
mod server_audit_log;
mod server_integrations;
mod server_invite;
mod server_invites;
mod server_menu;
#[cfg(test)]
mod server_notification_tests;
mod server_notifications;
mod server_roles;
mod server_settings;
mod server_stickers;
mod settings;
mod shortcuts;
mod switcher;
mod thumbhash;
#[cfg(feature = "demo")]
pub use polls::debug_poll_check;
mod timeline;
/// The reply-preview timestamp flag, re-exported so the desktop can set it without the rest of the
/// timeline becoming public API.
pub use timeline::{reply_timestamps, set_reply_timestamps};
mod markdown;
/// The code-block gap flag, re-exported so the desktop can set it without the markdown module
/// becoming public API.
pub use markdown::{fix_codeblock_gap, set_fix_codeblock_gap};
/// The code-block unindent flag, re-exported so the desktop can set it without the markdown module
/// becoming public API.
pub use markdown::{set_unindent, unindent};
#[cfg(test)]
mod title_bar_tests;
pub mod toasts;
pub mod typing;
pub mod updates;
mod user_direct;
mod user_menu;
mod verification;
mod voice;
use client_core::{Command, MAX_DRAFT_BYTES, NavStep, State};
use egui::{RichText, TextEdit};
use model::{Freshness, Id};
pub use verification::VerificationUi;
pub use voice::StageFocus;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct VoiceGain {
	pub input_percent: u16,
	pub output_percent: u16,
}
impl Default for VoiceGain {
	fn default() -> Self {
		Self {
			input_percent: 100,
			output_percent: 100,
		}
	}
}

pub struct AttachmentPaste {
	pub target: egui::Id,
	pub text: Option<String>,
	pub image: Option<std::sync::Arc<egui::ColorImage>>,
}

fn oversized_text(limit: u64) -> String {
	crate::i18n::translate_args(
		"public-upload-oversized",
		&[("limit", &attachments::format_size(limit))],
	)
}

fn thread_member_rows<'a>(
	state: &'a State,
	list: &'a model::MemberList,
) -> Vec<(std::borrow::Cow<'a, model::MemberSlot>, Option<u64>)> {
	use std::borrow::Cow;
	let mut members: Vec<_> = list
		.slots
		.iter()
		.flatten()
		.filter_map(|slot| {
			let model::MemberSlot::Person(member) = slot else {
				return None;
			};
			let offline = !profiles::member_presence(state, member, list.guild)
				.0
				.is_some_and(|status| matches!(status, "online" | "idle" | "dnd"));
			let role = list
				.guild
				.and_then(|guild| state.member_roles(guild, member).0)
				.filter(|_| !offline);
			Some((slot, offline, role))
		})
		.collect();
	members.sort_by(|a, b| {
		a.1.cmp(&b.1).then_with(|| match (a.2, b.2) {
			(Some(a), Some(b)) => b.cmp_hierarchy(a),
			(Some(_), None) => std::cmp::Ordering::Less,
			(None, Some(_)) => std::cmp::Ordering::Greater,
			_ => std::cmp::Ordering::Equal,
		})
	});
	let mut rows = Vec::with_capacity(members.len() * 2);
	for group in members.chunk_by(|a, b| a.1 == b.1 && a.2.map(|r| r.id) == b.2.map(|r| r.id)) {
		let id = if group[0].1 {
			"offline".into()
		} else {
			group[0]
				.2
				.map_or_else(|| "online".into(), |role| role.id.to_string())
		};
		rows.push((
			Cow::Owned(model::MemberSlot::Group(id)),
			Some(group.len() as u64),
		));
		rows.extend(group.iter().map(|row| (Cow::Borrowed(row.0), None)));
	}
	rows
}

struct SubmittedEdit {
	channel: Id,
	message: Id,
	draft: String,
	content: String,
}

#[derive(Default)]
pub struct MessagingUi {
	poll_creator: polls::Creator,
	pub language: i18n::Language,
	forwarding: forwarding::ForwardDialog,
	pub convert_emoticons: bool,
	pub image_share_requested: Option<(u64, Id, Vec<model::ImageShare>, String)>,
	pub interaction_file_request: Option<String>,
	interaction_components: components::Components,
	pub verification: VerificationUi,
	onboarding: onboarding::OnboardingUi,
	pub extensions: ExtensionUi,
	friends: friends::Friends,
	account_menu: account_menu::AccountMenu,
	pub own_presence: model::OwnPresence,
	/// When the custom status clears itself, in milliseconds since the Unix epoch. The
	/// deadline is local: Discord carries it in account settings, which this client does
	/// not write, so the host enforces it and republishes the cleared presence.
	pub own_presence_expires: Option<u64>,
	pub own_presence_changed: bool,
	pub own_presence_status: &'static str,
	group_menu: group_menu::GroupMenu,
	server_menu: server_menu::ServerMenu,
	channel_menu: channel_menu::ChannelMenu,
	pub channel_preferences: model::ChannelPreferences,
	pub channel_preferences_changed: bool,
	pub channel_preferences_loaded: bool,
	pub channel_preferences_load_pending: bool,
	pub channel_preferences_reload: bool,
	pub channel_preferences_save_pending: bool,
	pub channel_preferences_status: &'static str,
	/// Saved per-server channels still need to reach this session's navigation memory.
	last_channels_seed: bool,
	last_channel_recorded: Option<Id>,
	join_server: join_server::JoinDialog,
	folder_ui: guild_folders::FolderUi,
	rail_cache: notifications::RailCache,
	composer_layout: composer_text::Layout,
	channel_cache: categories::Cache,
	channel_move: Option<(Id, client_core::channel_actions::Action)>,
	search: search::SearchUi,
	settings: settings::Settings,
	server_settings: server_settings::Editor,
	server_icon_sequence: u64,
	server_emoji_sequence: u64,
	server_sticker_sequence: u64,
	server_role_icon_sequence: u64,
	switcher: switcher::Switcher,
	focus_switched_composer: bool,
	#[cfg(feature = "demo")]
	preview_slash_commands: bool,
	switcher_frame: bool,
	archives: archives::ArchivesUi,
	archive_parent: Option<Id>,
	thread_create: thread_create::ThreadCreateUi,
	forum: forum::ForumUi,
	scroll: scroll::Session,
	side_press: scroll::SidePress,
	timeline: timeline::TimelineView,
	edit_modified: Option<(Id, Id, bool)>,
	edit_undo_cleared: bool,
	edit_widget_id: Option<egui::Id>,
	edit_closed_channel: Option<Id>,
	avatars: avatars::Avatars,
	profile: profiles::ProfileSession,
	profile_image: Option<(u64, model::Attachment)>,
	user_action: Option<user_menu::Action>,
	pending_mention: Option<Id>,
	contact_editor: contact_editor::ContactEditor,
	profile_link: Option<String>,
	profile_formatted: markdown::FormatCache,
	pub reading_preferences: model::ReadingPreferences,
	pub show_hidden_channels: bool,
	/// Folds the home list's message requests away; session-local like hover state.
	message_requests_collapsed: bool,
	/// Custom emoji that need Nitro stay out of `:` suggestions and are locked in pickers.
	pub hide_nitro_emojis: bool,
	/// Report every entitlement as present on this device.
	///
	/// Mirrors the `local_nitro` preference and is what [`client_core::State::set_local_premium`] is
	/// driven from, so the entitlement gates follow the same savings path as every other device
	/// preference.
	pub local_nitro: bool,
	/// The typing indicator holds still instead of pulsing.
	pub no_typing_animation: bool,
	/// Elapsed time is reported exactly rather than rounded.
	pub exact_timestamps: bool,
	/// Filter text on the built-in mods page.
	pub builtin_mod_query: String,
	pub hide_title_bar: bool,
	pub hide_window_decorations: bool,
	pub custom_font: fonts::Settings,
	/// Which GPU renders the window; the running adapter only changes on restart.
	pub gpu_preference: model::GpuPreference,
	/// Adapter currently in use, shown next to the preference for bug reports.
	pub gpu_adapter: String,
	pub reading_status: &'static str,
	pub reading_save_requested: bool,
	pub minimize_to_tray: bool,
	pub tray_available: bool,
	pub tray_status: &'static str,
	pub startup_enabled: bool,
	pub startup_minimized: bool,
	pub startup_available: bool,
	pub startup_busy: bool,
	pub startup_status: &'static str,
	pub startup_disable_requested: bool,
	pub discord_activity_sharing: Option<bool>,
	pub discord_activity_sharing_busy: bool,
	pub discord_activity_sharing_retry: bool,
	/// false checks the account setting; true explicitly enables it.
	pub discord_activity_sharing_request: Option<bool>,
	pub share_game_activity: bool,
	pub own_game: Option<String>,
	pub game_activity_status: &'static str,
	/// Edited on the Registered Games page; the desktop app persists and applies the list.
	pub registered_games: Vec<model::registered_games::RegisteredGame>,
	/// The game the local process scan reports while activity sharing is on.
	pub running_game: Option<model::registered_games::RunningGame>,
	/// Set by "Add it!"; the desktop app answers in `running_processes`.
	pub running_processes_request: bool,
	pub running_processes: Option<Vec<String>>,
	reading_sidebar_applied: Option<u16>,
	reading_sidebar_constrained: bool,
	reading_zoom_pending: bool,
	/// Slider value while the pointer is still down; zoom is applied on release so the
	/// slider does not rescale under the cursor mid-drag.
	reading_zoom_draft: Option<u16>,
	friend_removal: Option<(u64, model::User)>,
	user_direct: Option<user_direct::Pending>,
	members_narrow_open: bool,
	/// Only the open member request's revealed prefix; member data stays in the bounded core cache.
	member_extent: Option<((u64, Id, u64), usize)>,
	guild: Option<Id>,
	navigation_channel: Option<Id>,
	/// One-time `keepCurrentChannel` restore attempt for this session.
	last_channel_restored: bool,
	pub logout_requested: bool,
	/// Accounts remembered on this device, most recently used first.
	pub accounts: Vec<model::SavedAccount>,
	/// Switch to this saved account; the host ends the session and reads its saved token.
	pub switch_account_requested: Option<Id>,
	/// End the session and return to the sign-in screen to remember one more account.
	pub add_account_requested: bool,
	/// Drop one saved account: its token, cached history and drafts.
	pub forget_account_requested: Option<Id>,
	pub reconnect_requested: bool,
	pub draft_changes: Vec<Id>,
	pub draft_restore_pending: bool,
	pub attachment: Option<(String, u64)>,
	pub attachment_files: Vec<(String, u64)>,
	pub remove_attachment_index: Option<usize>,
	/// Downscaled pixels per selected file (`None` for non-images), produced off the render thread.
	pub attachment_previews: Vec<Option<std::sync::Arc<egui::ColorImage>>>,
	/// GPU copies of `attachment_previews`, keyed by the pixel buffer they were uploaded from.
	attachment_textures: Vec<Option<(usize, egui::TextureHandle)>>,
	pub attach_requested: bool,
	pub host_attachment_requested: Option<usize>,
	pub attachment_paste_requested: Option<AttachmentPaste>,
	pub pasted_text: Option<(Id, egui::Id, String)>,
	paste_key_handled: bool,
	pasted_text_frame: Option<u64>,
	pub remove_attachment_requested: bool,
	pub cancel_upload_requested: bool,
	pub upload_busy: bool,
	/// New attachments cannot be selected right now. Loading files and an upload in flight
	/// do not set this: further files join the composer and sending waits instead.
	pub attach_busy: bool,
	/// Selected files still being inspected; shown as loading tiles in the upload tray.
	pub attachment_loading: usize,
	pub external_upload: external_upload::ExternalUpload,
	/// Transient problem and progress notices. Nothing here outlives its deadline.
	pub toasts: toasts::Toasts,
	pending_upload: Option<pending::Upload>,
	pub clear_cache_requested: bool,
	pub voice_available: bool,
	pub voice_switch_ready: bool,
	voice_switch: Option<voice::CallSwitch>,
	pub screen: screen::ScreenUi,
	pub voice_camera_available: bool,
	pub voice_camera_status: &'static str,
	pub voice_cameras: Vec<(String, String)>,
	pub voice_camera_device: Option<String>,
	pub voice_refresh_cameras: bool,
	pub voice_camera_device_status: &'static str,
	pub voice_camera_devices_loading: bool,
	pub voice_camera_preview: Option<egui::TextureHandle>,
	pub camera_test_requested: bool,
	pub camera_test_available: bool,
	pub camera_test_status: &'static str,
	pub camera_test_texture: Option<egui::TextureHandle>,
	/// Decoded remote cameras by user; the desktop bounds and replaces them.
	pub voice_remote_video: Vec<(Id, egui::TextureHandle)>,
	/// Latest picture of the screen share this device chose to watch.
	pub voice_stream_view: Option<egui::TextureHandle>,
	pub voice_stream_status: &'static str,
	/// Session-only stream playback level; unset is 100%. Mute preserves the level.
	voice_stream_volume: Option<u16>,
	voice_stream_muted: bool,
	/// Enlarged stage tile; cleared when it stops showing video or on Escape.
	pub voice_focus: Option<voice::StageFocus>,
	/// Screen share currently owning the client surface, its prior window mode and focus target.
	voice_fullscreen: Option<(voice::StageFocus, egui::Context, bool, egui::Id)>,
	/// Native window transition for the desktop to apply after this UI frame.
	voice_fullscreen_request: Option<bool>,
	/// Whether the other participants stay visible as a strip under the enlarged tile.
	pub voice_focus_participants: bool,
	/// How far the call stage's hover chrome (and tile name badges) has faded out: 0 shown.
	voice_chrome_hidden: f32,
	/// Session-only visibility of the selected guild voice channel's chat.
	pub voice_chat_open: bool,
	/// Tile click to start (`Some(user)`) or stop (`None`) watching, applied by the stage.
	watch_request: Option<Option<Id>>,
	ring_request: Option<(Id, u64, Id, bool)>,
	stream_preview_open: Option<((Id, Id, Id), u64)>,
	stream_preview_request: Option<(Id, Id, Id)>,
	stream_preview_watch: Option<(Id, Id)>,
	pub voice_inputs: Vec<(String, String)>,
	pub voice_outputs: Vec<(String, String)>,
	pub voice_input: Option<String>,
	pub voice_output: Option<String>,
	pub voice_gain: VoiceGain,
	voice_user_volumes: Option<Box<[(u64, u16); 64]>>,
	/// Speakers silenced on this device only; never sent to Discord.
	voice_user_muted: Vec<u64>,
	pub voice_refresh_devices: bool,
	pub voice_device_status: &'static str,
	pub voice_microphone_unavailable: bool,
	pub voice_push_to_talk: bool,
	/// Device-local voice intent, retained between calls and restarts.
	pub voice_muted: bool,
	pub voice_deafened: bool,
	pub voice_processing: model::voice_settings::VoiceProcessing,
	pub voice_preview_requested: bool,
	pub voice_preview_level: Option<f32>,
	pub voice_preview_status: &'static str,
	/// Device-local application shortcuts; the desktop host mirrors the global binding.
	pub keybinds: model::Keybinds,
	keybind_capture: Option<model::KeybindAction>,
	pub global_keybind_status: &'static str,
	/// Server folders the owner left open; restored from device preferences at startup.
	pub expanded_folders: Vec<u64>,
	pub voice_ptt_active: bool,
	pub voice_ptm_active: bool,
	pub voice_privacy_code: Option<String>,
	/// Latest media activity, capped at 64 IDs (512 bytes) by the voice host.
	pub voice_speaking: Vec<Id>,
	pub notifications_enabled: bool,
	pub notification_options: model::notification_preferences::Device,
	pub notification_preview: Option<model::notification_preferences::Sound>,
	pub notification_sound_status: &'static str,
	pub notification_test_available: bool,
	pub notification_test_requested: bool,
	pub notification_status: &'static str,
	pub storage_status: &'static str,
	/// Release channel and version shown in the title bar.
	pub build: design::Build,
	pub updates: updates::Updates,
	pub updates_save_failed: bool,
	/// Header pin button rect while the pins popout is open.
	pins_anchor: Option<egui::Rect>,
	editing: Option<(Id, Id, String)>,
	composer_edit: Option<(Id, Id)>,
	edit_sent: Option<SubmittedEdit>,
	deleting: Option<(Id, Id)>,
	ime_active: bool,
	mention_menu: mentions::Menu,
	slash_commands: slash_commands::Menu,
	slash_direct: Option<slash_builtin::PendingMessage>,
	mention_lookup: member_search::Search,
	emoji_picker: emoji_picker::Picker,
	reaction_picker: emoji_picker::Picker,
	/// Set when the user picks a theme preset; the host persists it.
	pub theme_variant_changed: Option<design::Variant>,
	pub primary_color: Option<[u8; 3]>,
	pub transparency_blur: bool,
	pub transparency: u8,
	pub blur: u8,
	/// Copy a Unicode emoji as its `:shortcode:` rather than as the raw glyph.
	pub copy_emoji_markdown: bool,
	/// Leave server emoji out of the composer's `:` suggestions.
	pub no_server_emojis: bool,
	/// Paint server folder tiles without the mosaic of server icons.
	pub plain_folder_icon: bool,
	/// Carry the sent time on a replied-message preview.
	pub reply_timestamp: bool,
	/// Backs the `fixCodeblockGap` mod on the Built-in Mods page.
	pub fix_codeblock_gap: bool,
	/// Backs the `unindent` mod on the Built-in Mods page.
	pub unindent: bool,
	pub clear_urls: bool,
	pub anonymise_file_names: bool,
	pub reverse_image_search: bool,
	pub view_raw: bool,
	pub text_replace: bool,
	pub replace_google_search: bool,
	pub better_folders: bool,
	pub better_gif_picker: bool,
	pub better_upload_button: bool,
	pub bigger_stream_preview: bool,
	pub message_click_actions: bool,
	pub no_blocked_messages: bool,
	pub no_pending_count: bool,
	pub no_profile_themes: bool,
	pub one_ping_per_dm: bool,
	pub override_forum_defaults: bool,
	pub silent_typing: bool,
	pub typing_tweaks: bool,
	pub send_timestamps: bool,
	pub custom_commands: bool,
	pub no_masked_url_paste: bool,
	pub always_trust: bool,
	pub i_love_spam: bool,
	pub irc_colors: bool,
	pub color_sighted: bool,
	pub show_timeout_duration: bool,
	pub member_count: bool,
	pub permissions_viewer: bool,
	pub view_icons: bool,
	pub hide_attachments: bool,
	pub blur_nsfw: bool,
	pub no_mosaic: bool,
	pub message_latency: bool,
	pub quick_mention: bool,
	pub show_all_message_buttons: bool,
	pub more_quick_reactions: bool,
	pub mention_avatars: bool,
	pub user_messages_pronouns: bool,
	pub force_owner_crown: bool,
	pub better_role_dot: bool,
	pub show_me_your_name: bool,
	pub sort_friend_requests: bool,
	pub preview_message: bool,
	pub gif_paste: bool,
	pub sticker_paste: bool,
	pub better_gif_alt_text: bool,
	pub image_link: bool,
	pub unsuppress_embeds: bool,
	pub no_unblock_to_jump: bool,
	pub open_in_app: bool,
	pub fake_profile_themes: bool,
	pub fav_emoji_first: bool,
	pub disable_call_idle: bool,
	pub custom_idle: bool,
	pub streamer_mode_on_stream: bool,
	pub vc_double_click: bool,
	pub no_onboarding_delay: bool,
	pub no_f_one: bool,
	pub account_panel_server_profile: bool,
	pub add_attachments: bool,
	pub ar_rpc: bool,
	pub auto_dnd_while_playing: bool,
	pub better_role_context: bool,
	pub better_sessions: bool,
	pub better_settings: bool,
	pub client_theme: bool,
	pub console_janitor: bool,
	pub copy_file_contents: bool,
	pub dearrow: bool,
	pub experiments: bool,
	pub expression_cloner: bool,
	pub fix_spotify_embeds: bool,
	pub fix_youtube_embeds: bool,
	pub friend_invites: bool,
	pub full_search_context: bool,
	pub full_user_in_chatbox: bool,
	pub game_activity_toggle: bool,
	pub gif_provider_switcher: bool,
	pub greet_sticker_picker: bool,
	pub ignore_activities: bool,
	pub image_zoom: bool,
	pub implicit_relationships: bool,
	pub keep_current_channel: bool,
	pub loading_quotes: bool,
	pub message_link_embeds: bool,
	pub message_logger: bool,
	pub music_rich_presence: bool,
	pub mutual_group_dms: bool,
	pub new_guild_settings: bool,
	pub no_system_badge: bool,
	pub oneko: bool,
	pub pause_invites_forever: bool,
	pub permission_free_will: bool,
	pub petpet: bool,
	pub picture_in_picture: bool,
	pub pin_dms: bool,
	pub quick_reply: bool,
	pub relationship_notifier: bool,
	pub review_db: bool,
	pub secret_ring_tone: bool,
	/// `secretRingTone` option: choose the Snow Halation secret ringtone instead of Beat.
	pub secret_ring_tone_only_snow: bool,
	pub server_info: bool,
	pub server_list_indicators: bool,
	pub shiki_codeblocks: bool,
	pub show_hidden_things: bool,
	pub spotify_controls: bool,
	pub spotify_crack: bool,
	pub spotify_share_commands: bool,
	pub startup_timings: bool,
	pub super_reaction_tweaks: bool,
	pub theme_attributes: bool,
	pub translate: bool,
	pub unlocked_avatar_zoom: bool,
	pub usrbg: bool,
	pub valid_reply: bool,
	pub valid_user: bool,
	pub vc_narrator: bool,
	pub voice_download: bool,
	pub voice_messages: bool,
	pub xs_overlay: bool,
	pub youtube_adblock: bool,
	interface_tweaks: std::sync::Arc<std::collections::BTreeSet<extensions::InterfaceTweak>>,
}

/// Context strip (reply/edit) drawn as the rounded top of the composer block.
fn composer_cap(
	ui: &mut egui::Ui,
	colors: &design::Palette,
	add_contents: impl FnOnce(&mut egui::Ui),
) -> egui::Rect {
	design::glass_frame(
		ui,
		design::mix(colors.raised, colors.base, 0.45),
		egui::Margin {
			left: 16,
			right: 8,
			top: 5,
			bottom: 5,
		},
	)
	.corner_radius(egui::CornerRadius {
		nw: 8,
		ne: 8,
		sw: 0,
		se: 0,
	})
	.show(ui, |ui| {
		ui.set_min_width((ui.available_width()).max(0.0));
		ui.horizontal(|ui| add_contents(ui));
	})
	.response
	.rect
}

fn mention_switch(ui: &mut egui::Ui, colors: &design::Palette, on: &mut bool) {
	let font = egui::FontId::new(12.0, design::semibold_family(ui.ctx()));
	let padding = egui::vec2(6.0, 3.0);
	let hit =
		ui.painter()
			.layout_no_wrap("@ OFF".to_owned(), font.clone(), colors.muted)
			.size() + 2.0 * padding;
	let (rect, mut response) = ui.allocate_exact_size(hit, egui::Sense::click());
	if response.clicked() {
		*on = !*on;
		response.mark_changed();
	}
	let label = if *on { "@ ON" } else { "@ OFF" };
	let color = if *on { colors.link } else { colors.muted };
	let hover = if *on {
		"Click to disable pinging the original author."
	} else {
		"Click to enable pinging the original author."
	};
	if response.hovered() || response.has_focus() {
		ui.painter().rect_filled(rect, 6, colors.hover);
	}
	let galley = ui.painter().layout_no_wrap(label.to_owned(), font, color);
	ui.painter()
		.galley(rect.center() - galley.size() / 2.0, galley, color);
	response.widget_info(|| {
		egui::WidgetInfo::selected(
			egui::Role::CheckBox,
			ui.is_enabled(),
			*on,
			crate::i18n::translate("lib-mention-switch-ping-the-original-author"),
		)
	});
	response.on_hover_text(hover);
}

enum MentionWrite {
	Inserted,
	DidNotFit,
}

impl MessagingUi {
	fn external_link_confirmation_required(&self) -> bool {
		self.reading_preferences.confirm_external_links
			&& !crate::vencord_mods::should_bypass_trust_prompt(self.always_trust.into())
	}

	pub fn interaction_modal_id(&self) -> Option<Id> {
		self.interaction_components.modal_id()
	}
	pub fn set_interaction_files(&mut self, custom_id: &str, files: Vec<(usize, String)>) {
		self.interaction_components.set_files(custom_id, files);
	}

	/// Feed the frame's middle button before `show`. Never fed means never pressed.
	/// A bound middle button does not also start autoscroll.
	pub fn middle_button(&mut self, middle: scroll::Middle) {
		if self.button_claimed(egui::PointerButton::Middle) {
			self.scroll.middle(scroll::Middle::default());
		} else {
			self.scroll.middle(middle);
		}
	}

	/// Feed mouse 4 / mouse 5 edge presses before `show`. Flags OR so a second feed cannot clear a press.
	pub fn side_buttons(&mut self, side: scroll::SidePress) {
		self.side_press.back |= side.back;
		self.side_press.forward |= side.forward;
	}

	fn drain_side_press(&mut self) -> scroll::SidePress {
		let press = self.side_press;
		self.side_press = scroll::SidePress::default();
		press
	}

	/// True while a drive needs the cursor position, including outside the window.
	pub fn tracking_pointer(&self) -> bool {
		self.scroll.tracking()
	}

	/// Returns whether the configured push-to-talk chord is held in the focused window.
	pub fn push_to_talk_down(&self, ctx: &egui::Context) -> bool {
		self.voice_hold_down(ctx, model::KeybindAction::PushToTalk)
	}

	/// Returns whether the configured push-to-mute chord is held in the focused window.
	pub fn push_to_mute_down(&self, ctx: &egui::Context) -> bool {
		self.voice_hold_down(ctx, model::KeybindAction::PushToMute)
	}

	/// Text entry suppresses held keys, but a held mouse button is never typing.
	fn voice_hold_down(&self, ctx: &egui::Context, action: model::KeybindAction) -> bool {
		let chord = self.keybinds.chord(action);
		if !model::keybinds::is_mouse_button(&chord.key) && ctx.egui_wants_keyboard_input() {
			return false;
		}
		ctx.input(|input| input.focused && crate::keybinds::down(input, chord))
	}

	/// Whether egui must see mouse 3–5: one is bound, or a binding is being recorded.
	/// Otherwise the host strips them for autoscroll and history navigation.
	pub fn wants_mouse_buttons(&self) -> bool {
		[
			egui::PointerButton::Middle,
			egui::PointerButton::Extra1,
			egui::PointerButton::Extra2,
		]
		.into_iter()
		.any(|button| self.button_claimed(button))
	}

	/// Whether a binding claims `button`, or a capture may, instead of its built-in role.
	fn button_claimed(&self, button: egui::PointerButton) -> bool {
		self.keybind_capture.is_some()
			|| model::KeybindAction::ALL.into_iter().any(|action| {
				crate::keybinds::button_from_name(&self.keybinds.chord(action).key) == Some(button)
			})
	}

	/// Returns focused-window mute/deafen presses that were not claimed by a native global hotkey.
	pub fn voice_toggle_pressed(&self, ctx: &egui::Context, global_mask: u8) -> u8 {
		if !ctx.input(|input| input.focused) {
			return 0;
		}
		let wants_kb = ctx.egui_wants_keyboard_input();
		ctx.input_mut(|input| {
			let mut toggles = 0;
			let mute_chord = self.keybinds.chord(model::KeybindAction::ToggleMute);
			if global_mask & 1 == 0
				&& (!wants_kb || model::keybinds::is_mouse_button(&mute_chord.key))
				&& crate::keybinds::pressed(input, mute_chord)
			{
				toggles |= 1;
			}
			let deafen_chord = self.keybinds.chord(model::KeybindAction::ToggleDeafen);
			if global_mask & 2 == 0
				&& (!wants_kb || model::keybinds::is_mouse_button(&deafen_chord.key))
				&& crate::keybinds::pressed(input, deafen_chord)
			{
				toggles |= 2;
			}
			toggles
		})
	}

	/// Pending profile picture selection: (generation, own user, editor revision).
	pub fn take_profile_picture_request(&mut self) -> Option<(u64, Id, u64)> {
		self.settings.editor.avatar_request.take()
	}
	pub fn accept_profile_picture(
		&mut self,
		ctx: &egui::Context,
		request: (u64, Id, u64),
		result: Result<Option<(String, egui::ColorImage)>, &'static str>,
	) {
		if let Err(error) = self.settings.editor.accept_avatar(ctx, request, result) {
			self.toasts.push(design::Level::Error, error);
		}
	}
	pub fn take_group_icon_request(&mut self) -> Option<(u64, Id, u64)> {
		self.group_menu.icon_request.take()
	}
	pub fn accept_group_icon(
		&mut self,
		ctx: &egui::Context,
		request: (u64, Id, u64),
		result: Result<Option<(String, egui::ColorImage)>, &'static str>,
	) {
		self.group_menu.accept_icon(ctx, request, result);
	}
	pub fn take_create_server_icon_request(&mut self) -> Option<(u64, Id, u64)> {
		self.join_server.take_icon_request()
	}
	pub fn accept_create_server_icon(
		&mut self,
		ctx: &egui::Context,
		request: (u64, Id, u64),
		result: Result<Option<(String, egui::ColorImage)>, &'static str>,
	) {
		self.join_server.accept_icon(ctx, request, result);
	}
	pub fn timeline_reflows(&self) -> (u64, u64) {
		(
			self.timeline.reflow_frames,
			self.timeline.consecutive_reflows,
		)
	}
	/// Fixture-only: keep the synthetic slash picker visible without window focus.
	#[cfg(feature = "demo")]
	pub fn preview_slash_commands(&mut self) {
		self.preview_slash_commands = true;
	}
	/// Fixture-only: show the forum list as `layout`.
	#[cfg(feature = "demo")]
	pub fn preview_forum_layout(&mut self, layout: model::forum::Layout) {
		self.forum.preview_layout(layout);
	}
	/// Fixture-only: open the settings dialog of `channel` at startup.
	#[cfg(feature = "demo")]
	pub fn preview_channel_settings(&mut self, channel: Id, generation: u64) {
		self.channel_menu.preview_settings(channel, generation);
	}
	#[cfg(feature = "demo")]
	pub fn preview_channel_creation(&mut self, channel: Id, generation: u64) {
		self.channel_menu.preview_creation(channel, generation);
	}
	/// Fixture-only: filter the forum list by `tags`, optionally with the post composer open.
	#[cfg(feature = "demo")]
	pub fn preview_forum(&mut self, forum: Id, tags: &[Id], draft: Option<&str>) {
		self.forum.preview(forum, tags, draft);
	}
	/// Fixture-only: open the server invite dialog at startup, as the rail menu would.
	#[cfg(any(test, feature = "demo"))]
	pub fn preview_server_invite(&mut self, state: &mut State, guild: Id) {
		if let Some(channel) = state.invite_channel(guild) {
			self.guild = Some(guild);
			self.server_menu.open_invite(state, guild, channel);
		}
	}
	/// Fixture-only: open the Threads dialog for `parent` at startup, as the header control would.
	#[cfg(any(test, feature = "demo"))]
	pub fn preview_threads(&mut self, parent: Id) {
		self.archive_parent = Some(parent);
	}
	/// Fixture-only entry point: opens People and the profile card for `user` as if clicked.
	#[cfg(any(test, feature = "demo"))]
	pub fn preview_profile(&mut self, user: model::User) {
		self.members_narrow_open = true;
		self.profile.command_open(user);
	}
	#[cfg(any(test, feature = "demo"))]
	pub fn preview_full_profile(&mut self, user: model::User) {
		self.profile.open_full(user);
	}
	/// Fixture-only entry point: opens the emoji popout as if the composer button was clicked.
	/// Fixture-only entry point: stage a synthetic attachment as if it had been selected.
	/// Repeated calls build up a batch, like choosing several files.
	#[cfg(any(test, feature = "demo"))]
	pub fn preview_attachment(
		&mut self,
		filename: &str,
		bytes: u64,
		preview: Option<egui::ColorImage>,
	) {
		if self.attachment.is_none() {
			self.attachment = Some((filename.to_owned(), bytes));
		}
		self.attachment_files.push((filename.to_owned(), bytes));
		self.attachment_previews
			.resize(self.attachment_files.len() - 1, None);
		self.attachment_previews
			.push(preview.map(std::sync::Arc::new));
	}
	/// Every selected file; older callers and tests may stage only the first one.
	fn selected_files(&self) -> Vec<(String, u64)> {
		if self.attachment_files.is_empty() {
			self.attachment.iter().cloned().collect()
		} else {
			self.attachment_files.clone()
		}
	}
	pub(crate) fn prepare_send_names(&self, channel: Id) -> Vec<String> {
		self.selected_files()
			.iter()
			.enumerate()
			.map(|(index, (name, _))| {
				vencord_mods::anonymise_file_name(
					name,
					index as u64 ^ channel.0,
					self.anonymise_file_names.into(),
				)
			})
			.collect()
	}
	/// Textures for `attachment_previews`, uploaded once per pixel buffer and reused per frame.
	fn attachment_textures(&mut self, ctx: &egui::Context) -> Vec<Option<egui::TextureHandle>> {
		let count = self.selected_files().len();
		self.attachment_textures.resize(count, None);
		(0..count)
			.map(|index| {
				let image = self.attachment_previews.get(index).cloned().flatten();
				let Some(image) = image else {
					self.attachment_textures[index] = None;
					return None;
				};
				let key = std::sync::Arc::as_ptr(&image) as usize;
				if self.attachment_textures[index]
					.as_ref()
					.is_none_or(|(k, _)| *k != key)
				{
					let handle = ctx.load_texture(
						format!("attachment-preview-{index}"),
						egui::ImageData::Color(image),
						egui::TextureOptions::LINEAR,
					);
					self.attachment_textures[index] = Some((key, handle));
				}
				self.attachment_textures[index]
					.as_ref()
					.map(|(_, handle)| handle.clone())
			})
			.collect()
	}
	/// Moves staged files and thumbnails into the optimistic row for `command`.
	pub fn stage_pending_upload(&mut self, ctx: &egui::Context, command: &Command) {
		let files = self.selected_files();
		if let Command::Send { nonce, .. } = command
			&& !files.is_empty()
		{
			let textures = self.attachment_textures(ctx);
			self.pending_upload = Some(pending::Upload {
				nonce: nonce.clone(),
				files: files
					.into_iter()
					.zip(textures)
					.map(|((_, bytes), preview)| pending::UploadFile { bytes, preview })
					.collect(),
				progress: None,
			});
			self.attachment = None;
			self.attachment_files.clear();
			self.attachment_previews.clear();
			self.attachment_textures.clear();
			self.upload_busy = true;
		}
	}
	/// Synthetic pending state only; no command is dispatched or file uploaded.
	#[cfg(any(test, feature = "demo"))]
	pub fn preview_sending(&mut self, ctx: &egui::Context, state: &mut State) {
		if !state.demo {
			return;
		}
		let Some(channel) = state.selected else {
			return;
		};
		state
			.drafts
			.insert(channel, "Here’s the attachment — sending it now.".into());
		let files = self.selected_files();
		let names: Vec<&str> = files.iter().map(|(name, _)| name.as_str()).collect();
		if let Some(command) = state.prepare_send_with_attachments(&names) {
			self.stage_pending_upload(ctx, &command);
			if let Some(upload) = &mut self.pending_upload {
				let bytes = upload.bytes();
				upload.progress = Some((bytes * 42 / 100, bytes));
			}
		}
	}
	/// Byte counts describe data supplied to HTTP, never message delivery.
	pub fn update_upload_progress(&mut self, progress: Option<(u64, u64)>, sending: bool) {
		if let Some(upload) = &mut self.pending_upload {
			upload.progress = if sending {
				Some((upload.bytes(), upload.bytes()))
			} else {
				progress
			};
		}
	}
	/// A local Rich Presence client asked to show an invite. It is only prefilled here:
	/// the user still confirms the lookup and the join.
	pub fn open_rpc_invite(&mut self, generation: u64, code: String) {
		if invites::input_code(&code).is_some() {
			self.join_server.open_with(generation, code);
		}
	}
	/// Fixture-only: open the join-server dialog at startup.
	#[cfg(any(test, feature = "demo"))]
	pub fn preview_join_server(&mut self, generation: u64) {
		self.join_server.open(generation);
	}
	/// Fixture-only: show the native verification flow without contacting a provider.
	#[cfg(any(test, feature = "demo"))]
	pub fn preview_verification(&mut self, state: &mut State) {
		if !state.demo {
			return;
		}
		let code = "synthetic-verification".to_owned();
		state.invites.insert(
			code.clone(),
			(
				std::time::Instant::now(),
				Some(Ok(model::InvitePreview {
					guild: Id(424242),
					embed: model::Embed {
						title: Some("Serein community".into()),
						..Default::default()
					},
				})),
			),
		);
		state.invite_join = Default::default();
		state.invite_join.code = code;
		state.invite_join.pending = true;
		state.apply(client_core::Envelope {
			generation: state.generation,
			event: client_core::Event::InviteChallenge {
				request: 0,
				challenge: Box::new(
					client_core::captcha::Challenge::new(
						"synthetic-preview".into(),
						None,
						None,
						None,
						false,
					)
					.expect("valid synthetic challenge"),
				),
			},
		});
	}
	/// Fixture-only: open the screen-share picker for the fixture call at startup.
	#[cfg(any(test, feature = "demo"))]
	pub fn preview_screen_share(&mut self, state: &State) {
		self.screen.launch(state);
	}
	/// Fixture-only: open the pinned messages popout on the next frame.
	#[cfg(any(test, feature = "demo"))]
	pub fn preview_pins(&mut self) {
		self.search.preview_pins();
	}
	/// Fixture-only: open the account popout above the footer card at startup.
	#[cfg(any(test, feature = "demo"))]
	pub fn preview_account_menu(&mut self, generation: u64) {
		self.account_menu.preview(generation);
	}
	#[cfg(any(test, feature = "demo"))]
	pub fn preview_server_notifications(&mut self, state: &mut State, guild: Id) {
		self.guild = Some(guild);
		self.navigation_channel = state.selected;
		self.server_menu.open_notifications(state, guild);
	}
	#[cfg(any(test, feature = "demo"))]
	pub fn preview_custom_status(&mut self, generation: u64) {
		let draft = self.own_presence.custom_status.clone();
		self.account_menu.preview_editor(generation, draft);
	}
	#[cfg(any(test, feature = "demo"))]
	pub fn preview_sticker_picker(&mut self) {
		self.emoji_picker.open_stickers(None);
	}
	#[cfg(any(test, feature = "demo"))]
	pub fn preview_emoji_picker(&mut self) {
		self.emoji_picker.preview();
	}
	/// Fixture-only: open the media viewer on `attachment` of `message` at startup.
	#[cfg(any(test, feature = "demo"))]
	pub fn preview_image_viewer(&mut self, message: model::Id, attachment: model::Id) {
		self.timeline.preview_image_viewer(message, attachment);
	}
	/// Fixture-only: opens the GIFs tab at `section` (`""`, `favorites`, `trending` or a query).
	#[cfg(any(test, feature = "demo"))]
	pub fn preview_gif_picker(&mut self, section: &str) {
		self.emoji_picker.preview_gifs(section);
	}
	/// Fixture-only entry point: opens the search pane and submits `query` on the first frame.
	#[cfg(any(test, feature = "demo"))]
	pub fn preview_search(&mut self, query: &str) {
		self.search.preview(query);
	}
	pub fn downloads(&mut self) -> &mut DownloadUi {
		&mut self.timeline.download
	}
	pub fn audio(&mut self) -> &mut AudioUi {
		&mut self.timeline.audio
	}
	pub fn video(&mut self) -> &mut VideoUi {
		&mut self.timeline.video
	}
	pub fn take_voice_fullscreen_request(&mut self) -> Option<bool> {
		self.voice_fullscreen_request.take()
	}
	pub fn clear_avatars(&mut self) {
		self.avatars = avatars::Avatars::default();
	}
	pub fn take_avatar_requests(&mut self) -> Vec<String> {
		self.avatars.take_requests()
	}
	/// Next idle animation/inline texture release; see `take_avatar_requests`.
	pub fn avatar_release_at(&self) -> Option<std::time::Instant> {
		self.avatars.next_release()
	}
	pub fn accept_gif_animation(&mut self, key: String, frames: GifFrames) {
		self.avatars.accept_animation(key, frames);
	}
	pub fn accept_avatar(
		&mut self,
		ctx: &egui::Context,
		key: String,
		image: Option<egui::ColorImage>,
	) {
		self.avatars.accept(ctx, key, image);
	}
	pub fn clear(&mut self) {
		// The native window must not stay in media fullscreen after the account is gone.
		self.exit_voice_fullscreen();
		self.timeline.video.exit_fullscreen();
		let video_fullscreen_request = self.timeline.video.fullscreen_request.take();
		// Window preferences belong to the application, not the account being cleared.
		*self = Self {
			build: self.build,
			voice_fullscreen_request: self.voice_fullscreen_request.take(),
			// The switcher roster belongs to the device, not to the account being cleared.
			accounts: std::mem::take(&mut self.accounts),
			updates: std::mem::take(&mut self.updates),
			minimize_to_tray: self.minimize_to_tray,
			tray_available: self.tray_available,
			tray_status: self.tray_status,
			startup_enabled: self.startup_enabled,
			startup_minimized: self.startup_minimized,
			startup_available: self.startup_available,
			startup_busy: self.startup_busy,
			startup_status: self.startup_status,
			startup_disable_requested: self.startup_disable_requested,
			..Self::default()
		};
		self.timeline.video.fullscreen_request = video_fullscreen_request;
	}
	pub fn restore_channel_preferences(&mut self, preferences: model::ChannelPreferences) {
		if !self.channel_preferences_changed && preferences.is_valid() {
			self.channel_preferences = preferences;
			self.channel_preferences_loaded = true;
			self.channel_preferences_status = "";
			self.last_channels_seed = true;
			self.last_channel_recorded = None;
			self.channel_cache.invalidate();
		}
	}
	/// Direct messages and servers each remember whether the wide member list is open.
	fn members_preference(&mut self, state: &State) -> &mut bool {
		if state
			.selected
			.and_then(|id| state.channel(id))
			.is_some_and(|channel| channel.guild.is_none())
		{
			&mut self.reading_preferences.show_members_dms
		} else {
			&mut self.reading_preferences.show_members
		}
	}
	/// Servers reopen to their last text channel across restarts, not only within a session.
	fn sync_last_channels(&mut self, state: &mut State) {
		if !self.channel_preferences_loaded {
			return;
		}
		if std::mem::take(&mut self.last_channels_seed) {
			state.seed_viewed_channels(&self.channel_preferences.last_channels);
		}
		if state.selected == self.last_channel_recorded {
			return;
		}
		self.last_channel_recorded = state.selected;
		if let Some(channel) = state
			.selected
			.and_then(|id| state.channel(id))
			.filter(|channel| !matches!(channel.kind, 2 | 10..=13))
			&& let Some(guild) = channel.guild
		{
			self.channel_preferences_changed |=
				self.channel_preferences.remember_channel(guild, channel.id);
		}
	}
	pub fn has_edit(&self) -> bool {
		self.editing.is_some()
	}
	pub fn has_edit_in(&self, channel: Option<Id>) -> bool {
		self.editing
			.as_ref()
			.is_some_and(|(edit_channel, _, _)| Some(*edit_channel) == channel)
	}
	pub fn messages_deleted(&mut self, ctx: &egui::Context, channel: Id, ids: &[Id]) {
		if ids.len() > 100 {
			return;
		}
		if self
			.deleting
			.is_some_and(|(c, id)| c == channel && ids.contains(&id))
		{
			self.deleting = None;
		}
		let Some((edit_channel, message, _)) = &self.editing else {
			return;
		};
		if *edit_channel != channel || !ids.contains(message) {
			return;
		}
		let untouched = self
			.edit_modified
			.is_some_and(|(c, id, modified)| c == channel && id == *message && !modified);
		if let Some(id) = self.edit_widget_id {
			if untouched {
				egui::text_edit::TextEditState::default().store(ctx, id);
			} else if let Some(mut editor) = egui::text_edit::TextEditState::load(ctx, id) {
				editor.clear_undoer();
				editor.store(ctx, id);
			}
		}
		self.edit_sent = None;
		self.edit_undo_cleared = true;
		if untouched {
			self.editing = None;
			self.edit_modified = None;
			self.edit_widget_id = None;
			self.edit_closed_channel = Some(channel);
		}
	}
	/// Preserves raw active text on failed edits and reconciles unavailable messages.
	fn reconcile_edit(&mut self, state: &mut State) {
		let Some((channel, id, content)) = &self.editing else {
			self.edit_modified = None;
			self.edit_undo_cleared = false;
			return;
		};
		// Keep the raw editor text on rejection/interruption; the recovery queue holds
		// the transformed payload, which must not replace the user's draft.
		if let Some(index) = state
			.message_actions
			.failed_edits
			.iter()
			.position(|(c, message, _)| c == channel && message == id)
		{
			state.message_actions.failed_edits.remove(index);
			self.edit_sent = None;
		}
		if self
			.edit_modified
			.is_none_or(|(c, message, _)| c != *channel || message != *id)
		{
			self.edit_undo_cleared = false;
			let modified = state
				.timeline
				.get(*id)
				.filter(|message| message.channel == *channel)
				.is_none_or(|message| message.content != *content);
			self.edit_modified = Some((*channel, *id, modified));
		}
		if state.selected == Some(*channel)
			&& state.timeline.get(*id).is_none()
			&& self.edit_modified.is_some_and(|(_, _, modified)| !modified)
		{
			self.editing = None;
			self.edit_modified = None;
			self.edit_sent = None;
		}
	}
	/// Window title strip: traffic-light inset, centred context title and session state.
	fn title_bar(
		&mut self,
		ui: &mut egui::Ui,
		state: &mut State,
		commands: &mut Vec<Command>,
		title: &str,
	) {
		let colors = design::palette(ui);
		egui::Panel::top("title-bar")
			.exact_size(design::TITLE_BAR_HEIGHT)
			.show_separator_line(false)
			.frame(egui::Frame::new().fill(design::section_surface(
				ui,
				design::window_palette(ui).base,
				design::ImageSection::TopBar,
			)))
			.show(ui, |ui| {
				// Caption text belongs to the window drag region, not text selection.
				ui.style_mut().interaction.selectable_labels = false;
				let rect = ui.max_rect();
				design::window_drag(ui, rect);
				let title_rect = egui::Rect::from_center_size(
					rect.center(),
					egui::vec2(rect.width() * 0.3, rect.height()),
				);
				ui.scope_builder(
					egui::UiBuilder::new()
						.max_rect(egui::Rect::from_min_max(
							egui::pos2(rect.left() + design::TRAFFIC_LIGHT_INSET + 8.0, rect.top()),
							egui::pos2(title_rect.left() - 10.0, rect.bottom()),
						))
						.layout(egui::Layout::left_to_right(egui::Align::Center)),
					|ui| {
						ui.spacing_mut().item_spacing.x = 4.0;
						if ui
							.add_enabled_ui(
								self.settings.open
									|| self.server_settings.is_open()
									|| state.trail.can_go_back(),
								|ui| icons::button(ui, icons::Icon::ArrowLeft, 28.0, "Back"),
							)
							.inner
							.clicked()
						{
							self.navigate_history(state, commands, true);
						}
						if ui
							.add_enabled_ui(
								!self.settings.open
									&& !self.server_settings.is_open()
									&& state.trail.can_go_forward(),
								|ui| icons::button(ui, icons::Icon::ArrowRight, 28.0, "Forward"),
							)
							.inner
							.clicked()
						{
							self.navigate_history(state, commands, false);
						}
					},
				);
				ui.scope_builder(
					egui::UiBuilder::new().max_rect(title_rect).layout(
						egui::Layout::centered_and_justified(egui::Direction::LeftToRight),
					),
					|ui| {
						ui.add(
							egui::Label::new(design::semibold(ui, title, 13.0).color(colors.text))
								.truncate(),
						);
					},
				);

				ui.scope_builder(
					egui::UiBuilder::new()
						.max_rect(egui::Rect::from_min_max(
							egui::pos2(title_rect.right() + 10.0, rect.top()),
							rect.right_bottom() - egui::vec2(12.0, 0.0),
						))
						.layout(egui::Layout::right_to_left(egui::Align::Center)),
					|ui| {
						design::window_controls(ui);
						ui.spacing_mut().item_spacing.x = 10.0;
						if self.updates.available || self.updates.ready {
							let (label, icon) = if self.updates.ready {
								(
									"updates-shows-update-banner-restart-to-update",
									icons::Icon::Reload,
								)
							} else if self.updates.busy {
								(
									"updates-shows-update-banner-updating",
									icons::Icon::Download,
								)
							} else {
								(
									"updates-shows-update-banner-update-available",
									icons::Icon::Download,
								)
							};
							let label = crate::i18n::translate(label);
							let font = egui::FontId::new(12.0, design::medium_family(ui.ctx()));
							let galley =
								ui.painter()
									.layout_no_wrap(label.clone(), font, colors.accent);
							let icon_size = 13.0;
							let gap = 5.0;
							let pad = egui::vec2(6.0, 2.0);
							let size = egui::vec2(
								galley.size().x + icon_size + gap + pad.x * 2.0,
								galley.size().y.max(icon_size) + pad.y * 2.0,
							);
							let (rect, response) =
								ui.allocate_exact_size(size, egui::Sense::click());
							ui.painter().rect_filled(
								rect,
								255,
								colors.accent.gamma_multiply(if response.hovered() {
									0.24
								} else {
									0.16
								}),
							);
							let icon_rect = egui::Rect::from_center_size(
								egui::pos2(rect.left() + pad.x + icon_size / 2.0, rect.center().y),
								egui::Vec2::splat(icon_size),
							);
							icons::paint(ui.painter(), icon, icon_rect, colors.accent);
							ui.painter().galley(
								egui::pos2(
									icon_rect.right() + gap,
									rect.center().y - galley.size().y / 2.0,
								),
								galley,
								colors.accent,
							);
							if response
								.on_hover_text(crate::i18n::translate_if_key(&self.updates.status))
								.clicked()
							{
								self.open_update_settings();
							}
						} else {
							design::build_badge(ui, self.build);
						}
						if state.demo && !self.updates.available && !self.updates.ready {
							egui::Frame::new()
								.stroke(egui::Stroke::new(1.0, colors.border))
								.corner_radius(10)
								.inner_margin(egui::Margin::symmetric(8, 3))
								.show(ui, |ui| {
									ui.label(
										design::semibold(
											ui,
											crate::i18n::translate("lib-title-bar-offline-preview"),
											10.0,
										)
										.color(colors.muted),
									);
								})
								.response
								.on_hover_text(crate::i18n::translate(
									"lib-title-bar-synthetic-data-no-network-or-local-storage",
								));
						}
						if !state.demo
							&& state.auth != client_core::auth::AuthState::Authenticated
							&& ui
								.small_button(crate::i18n::translate("lib-title-bar-sign-in-again"))
								.clicked()
						{
							self.reconnect_requested = true;
						}
					},
				);
			});
	}
	fn navigate_history(&mut self, state: &mut State, commands: &mut Vec<Command>, back: bool) {
		if self.timeline.video.is_fullscreen()
			|| self.is_voice_fullscreen()
			|| self.channel_menu.is_open()
		{
			return;
		}
		if self.settings.open {
			if back {
				self.settings.open = false;
			}
		} else if self.server_settings.is_open() {
			if back {
				let _ = self.server_settings.navigate_away(state);
			}
		} else if let Some(NavStep {
			command: Some(command),
		}) = if back {
			state.navigate_back()
		} else {
			state.navigate_forward()
		} {
			commands.push(command);
		}
	}
	fn member_rows(&mut self, ui: &mut egui::Ui, state: &mut State, commands: &mut Vec<Command>) {
		let colors = design::palette(ui);
		let language = self.language;
		let cached = state.members_cached();
		let Some(list) = state
			.members
			.as_ref()
			.filter(|list| Some(list.channel) == state.selected)
		else {
			ui.add_space(8.0);
			ui.label(
				RichText::new(language.text("choose-conversation-people")).color(colors.muted),
			);
			return;
		};
		let has_entry = list.slots.iter().any(|slot| slot.is_some()) || cached;
		if list.guild.is_none()
			&& state
				.channel(list.channel)
				.is_some_and(|channel| channel.kind == 3)
			&& (list.freshness == Freshness::Fresh || has_entry)
		{
			let text = format!("{} — {}", language.text("members-heading"), list.total);
			egui::Frame::new()
				.inner_margin(egui::Margin::same(8))
				.show(ui, |ui| {
					ui.add(
						egui::Label::new(design::medium(ui, &text, 12.0).color(colors.muted))
							.truncate(),
					)
					.on_hover_text(&text);
				});
		}
		if !has_entry {
			ui.add_space(8.0);
			if list.freshness != Freshness::Fresh {
				let text = if list.freshness == Freshness::Unavailable {
					language.text("people-unavailable")
				} else {
					language.text("loading-people")
				};
				ui.label(RichText::new(text).small().color(colors.muted));
			} else {
				ui.label(
					RichText::new(language.text("no-people"))
						.small()
						.color(colors.muted),
				);
			}
		}
		// Thread snapshots contain people only; paged channel lists supply their own headers.
		let thread_rows = (!list.lazy
			&& state
				.channel(list.channel)
				.is_some_and(|channel| matches!(channel.kind, 10..=12)))
		.then(|| thread_member_rows(state, list));
		let channel = list.channel;
		let lazy = list.lazy;
		let start = list.start;
		let guild = list.guild;
		let voice_users = profiles::voice_users(state);
		let guild_or_channel = guild.unwrap_or(channel);
		let member_key = (state.generation, guild_or_channel, list.request);
		let reset_scroll = self.member_extent.is_none_or(|(key, _)| key != member_key);
		if reset_scroll {
			self.member_extent = Some((member_key, 100));
		}
		let total = list.total.min(250_000) as usize;
		let row_count = if lazy {
			self.member_extent.unwrap().1.min(total)
		} else {
			thread_rows.as_ref().map_or(list.slots.len(), Vec::len)
		};
		let row_spacing = ui.spacing().item_spacing.y;
		ui.spacing_mut().item_spacing.y = 0.0;
		let mut visible = 0usize..0;
		let mut area = egui::ScrollArea::vertical().auto_shrink([false, false]);
		if reset_scroll {
			area = area.vertical_scroll_offset(0.0);
		}
		let output = self
			.scroll
			.attach(ui, ("people", guild_or_channel, list.request), area)
			.show_rows(ui, 42.0, row_count, |ui, range| {
				visible = range.clone();
				for index in range {
					let slot = if lazy {
						state.member_slot(index).or_else(|| {
							if index >= start {
								list.slots.get(index - start).and_then(|slot| slot.as_ref())
							} else {
								None
							}
						})
					} else if let Some(rows) = &thread_rows {
						rows.get(index).map(|row| row.0.as_ref())
					} else {
						list.slots.get(index).and_then(|s| s.as_ref())
					};
					match slot {
						Some(model::MemberSlot::Group(id)) => {
							let name = match id.as_str() {
								"online" => language.text("status-online"),
								"offline" => language.text("status-offline"),
								_ => {
									let role = id.parse::<u64>().ok().and_then(|role_id| {
										guild.and_then(|guild| {
											state.guild_roles(guild).and_then(|roles| {
												roles.iter().find(|role| role.id == Id(role_id))
											})
										})
									});
									match role {
										Some(role) if !role.name.is_empty() => role.name.clone(),
										_ => language.text("role"),
									}
								}
							};
							let text = list
								.groups
								.iter()
								.find(|(group_id, _)| group_id == id)
								.map(|(_, count)| *count)
								.or_else(|| thread_rows.as_ref().and_then(|rows| rows[index].1))
								.map(|count| format!("{name} - {count}"))
								.unwrap_or(name);
							let (rect, _) = ui.allocate_exact_size(
								egui::vec2(ui.available_width(), 42.0),
								egui::Sense::hover(),
							);
							let mut header = ui.new_child(
								egui::UiBuilder::new()
									.max_rect(egui::Rect::from_min_max(
										rect.left_top() + egui::vec2(8.0, 16.0),
										rect.right_bottom() - egui::vec2(8.0, 0.0),
									))
									.layout(egui::Layout::left_to_right(egui::Align::Center)),
							);
							header
								.add(
									egui::Label::new(crate::role_names::galley(
										&header,
										&text,
										egui::FontId::new(12.0, design::medium_family(ui.ctx())),
										// Group headers stay neutral; role colours belong to names.
										None,
										colors.sidebar,
										colors.text,
										header.available_width(),
									))
									.truncate(),
								)
								.on_hover_text(&text);
						}
						Some(model::MemberSlot::Person(member)) => {
							let name = member
								.nick
								.as_deref()
								.filter(|nick| !nick.is_empty())
								.unwrap_or_else(|| state.user_display_name(&member.user));
							let (status, custom, activities, clients) =
								profiles::member_presence(state, member, guild);
							let subtitle = profiles::subtitle(custom, activities);
							let in_voice = voice_users.contains(&member.user.id);
							let voice_label = in_voice.then(|| language.text("member-in-voice"));
							let online =
								status.is_some_and(|s| matches!(s, "online" | "idle" | "dnd"));
							let (rect, response) = ui.allocate_exact_size(
								egui::vec2(ui.available_width(), 42.0),
								egui::Sense::click(),
							);
							response.widget_info(|| {
								egui::WidgetInfo::labeled(
									egui::Role::Button,
									true,
									format!(
										"{name}, {}{}{}",
										status.map_or_else(
											|| crate::i18n::translate(
												"friends-presence-unavailable"
											),
											profiles::presence_label,
										),
										subtitle
											.as_ref()
											.map_or_else(String::new, |text| format!(", {text}")),
										voice_label
											.as_ref()
											.map_or_else(String::new, |text| format!(", {text}"))
									),
								)
							});
							let row = rect.shrink2(egui::vec2(0.0, 1.0));
							if response.hovered() || response.has_focus() {
								ui.painter().rect_filled(
									row,
									6,
									design::row_highlight(ui, colors.hover, 1.0),
								);
							}
							let mut inner = ui.new_child(
								egui::UiBuilder::new()
									.max_rect(row.shrink2(egui::vec2(8.0, 4.0)))
									.layout(egui::Layout::left_to_right(egui::Align::Center)),
							);
							inner.spacing_mut().item_spacing.x = 12.0;
							let animate_avatar = ui.rect_contains_pointer(rect);
							inner.push_id(member.user.id.0, |ui| {
								let avatar = self
									.avatars
									.with_avatar_animation(animate_avatar, |avatars| {
										avatars.show(ui, &member.user, 32.0, state.demo)
									});
								user_menu::show(
									&avatar,
									state,
									&member.user,
									&mut self.profile,
									&mut self.user_action,
								);
								if let Some(status) = status {
									profiles::presence_badge(
										ui,
										avatar.rect,
										status,
										clients,
										colors.sidebar,
									);
								}
								let role_colors = online
									.then(|| {
										guild.and_then(|guild| {
											state
												.member_roles(guild, member)
												.1
												.map(|role| role.colors())
										})
									})
									.flatten();
								let text_color = if online { colors.text } else { colors.muted };
								let mut show_name = |ui: &mut egui::Ui| {
									ui.allocate_ui_with_layout(
										egui::vec2(ui.available_width(), 18.0),
										egui::Layout::left_to_right(egui::Align::Center),
										|ui| {
											ui.spacing_mut().item_spacing.x = 5.0;
											let server_tag = member.user.primary_guild.as_deref();
											let trailing =
												profiles::server_tag_width(ui, server_tag)
													+ if server_tag.is_some() { 5.0 } else { 0.0 };
											account_badge::name(
												ui,
												&member.user,
												name,
												15.0,
												(
													text_color,
													role_colors,
													if response.hovered() || response.has_focus() {
														colors.hover
													} else {
														colors.sidebar
													},
												),
												egui::Sense::hover(),
												trailing,
											);
											if let Some(tag) = server_tag {
												profiles::server_tag(
													ui,
													tag,
													&mut self.avatars,
													state.demo,
												);
											}
										},
									);
								};
								if subtitle.is_some() || in_voice {
									ui.vertical(|ui| {
										ui.spacing_mut().item_spacing.y = 1.0;
										ui.spacing_mut().interact_size.y = 0.0;
										show_name(ui);
										ui.allocate_ui_with_layout(
											egui::vec2(ui.available_width(), 14.0),
											egui::Layout::left_to_right(egui::Align::Center),
											|ui| {
												ui.spacing_mut().item_spacing.x = 4.0;
												profiles::voice_badge(
													ui,
													in_voice,
													subtitle.is_some(),
												);
												if let Some(subtitle) = subtitle {
													if activities
														.first()
														.is_some_and(profiles::is_spotify)
													{
														icons::inline(
															ui,
															icons::Icon::Spotify,
															12.0,
															colors.positive,
														);
													}
													ui.add(
														egui::Label::new(
															RichText::new(subtitle)
																.size(12.0)
																.color(colors.muted),
														)
														.truncate()
														.selectable(false),
													);
												}
											},
										);
									});
								} else {
									show_name(ui);
								}
								user_menu::show(
									&response,
									state,
									&member.user,
									&mut self.profile,
									&mut self.user_action,
								);
								self.profile.person_click(
									ui,
									&response,
									Some(&avatar),
									&member.user,
								);
							});
						}
						None => {
							ui.allocate_exact_size(
								egui::vec2(ui.available_width(), 42.0),
								egui::Sense::hover(),
							);
						}
					}
				}
			});
		ui.spacing_mut().item_spacing.y = row_spacing;
		if lazy && !visible.is_empty() {
			let first = visible.start;
			let mut last = visible.end.saturating_sub(1);
			if row_count < total
				&& output.state.clamped_offset().y > 0.0
				&& output.state.clamped_offset().y + output.inner_rect.height()
					>= output.content_size.y - 1.0
			{
				// Keep requesting the next chunk while at the bottom, without exposing
				// another page of empty rows before its first entry arrives.
				last = row_count;
				if state.member_slot(row_count).is_some()
					|| row_count
						.checked_sub(start)
						.is_some_and(|index| list.slots.get(index).is_some_and(Option::is_some))
				{
					self.member_extent = Some((member_key, (row_count + 100).min(total)));
					ui.ctx().request_repaint();
				}
			}
			if let Some(cmd) = state.focus_member_ranges(first, last) {
				commands.push(cmd);
			}
		}
	}
	/// Channel sidebar: context header, scrolling list and the account card.
	fn sidebar(
		&mut self,
		ui: &mut egui::Ui,
		state: &mut State,
		title: &str,
		commands: &mut Vec<Command>,
	) {
		let colors = design::palette(ui);
		let language = self.language;
		egui::Panel::top("sidebar-header")
			.exact_size(48.0)
			.show_separator_line(false)
			.frame(egui::Frame::new().inner_margin(egui::Margin::symmetric(16, 0)))
			.show(ui, |ui| {
				let rect = ui.max_rect();
				ui.horizontal_centered(|ui| {
					if let Some(guild) = self.guild {
						self.server_menu.header(ui, state, guild, title);
						return;
					}
					ui.add(
						egui::Label::new(
							design::semibold(ui, title, 15.0).color(colors.text_strong),
						)
						.truncate()
						.selectable(false),
					);
				});
				ui.painter().hline(
					rect.x_range().expand(16.0),
					rect.bottom(),
					egui::Stroke::new(1.0, colors.border),
				);
			});
		egui::Frame::new()
			.inner_margin(egui::Margin {
				left: 8,
				right: 8,
				top: 8,
				bottom: 0,
			})
			.show(ui, |ui| {
				let ctx = ui.ctx().clone();
				if self.guild.is_none() {
					// Search and Friends share one row; Friends is the compact glyph beside it.
					ui.horizontal(|ui| {
						ui.spacing_mut().item_spacing.x = 6.0;
						let find = ui
							.add_enabled_ui(
								!self.ime_active
									&& !ctx.input(|input| {
										input
											.events
											.iter()
											.any(|event| matches!(event, egui::Event::Ime(_)))
									}),
								|ui| {
									ui.add_sized(
										[(ui.available_width() - 36.0).max(60.0), 30.0],
										egui::Button::new(language.text("find-conversation"))
											.truncate(),
									)
								},
							)
							.inner
							.on_hover_text(language.text("find-conversation-tooltip"));
						find.widget_info(|| {
							egui::WidgetInfo::labeled(
								egui::Role::Button,
								ui.is_enabled(),
								language.text("find-conversation"),
							)
						});
						if find.clicked() {
							self.switcher.open(&ctx);
						}
						let friends = state.selected.is_none();
						let (rect, response) =
							ui.allocate_exact_size(egui::vec2(30.0, 30.0), egui::Sense::click());
						let hovered = response.hovered() || response.has_focus();
						if friends || hovered {
							ui.painter().rect_filled(
								rect,
								6,
								if friends {
									colors.selected
								} else {
									colors.hover
								},
							);
						}
						icons::paint(
							ui.painter(),
							icons::Icon::People,
							rect.shrink(7.0),
							if friends || hovered {
								colors.text_strong
							} else {
								colors.muted
							},
						);
						response.widget_info(|| {
							egui::WidgetInfo::selected(
								egui::Role::Button,
								true,
								friends,
								language.text("friends"),
							)
						});
						if response.on_hover_text(language.text("friends")).clicked() {
							state.open_home();
							self.guild = None;
							self.search.open = false;
						}
					});
					ui.add_space(8.0);
				}
				if let Some(guild) = self.guild
					&& state.can_open_member_settings(guild)
					&& state.server_members_shortcut(guild)
					&& ui
						.add_sized(
							[ui.available_width(), 32.0],
							egui::Button::new(language.text("members")).frame(false),
						)
						.clicked() && let Some(command) =
					self.preview_server_admin(state, guild, "members")
				{
					commands.push(command);
				}
				if !self.channel_preferences_status.is_empty() {
					ui.colored_label(
						design::palette(ui).warning,
						crate::i18n::translate_if_key(self.channel_preferences_status),
					);
					if ui.button(language.text("retry-shortcuts")).clicked() {
						if self.channel_preferences_loaded {
							self.channel_preferences_changed = true;
						} else {
							self.channel_preferences_reload = true;
						}
					}
				}
				if let Some(command) = state.request_sidebar_forum_posts(self.guild) {
					commands.push(command);
				}
				let select = self.channel_list(ui, state);
				if let Some((guild, channel, user)) = self.stream_preview_request.take()
					&& let Some(command) = state.request_stream_preview(guild, channel, user)
				{
					commands.push(command);
				}
				self.apply_stream_preview_watch(state, commands);
				self.apply_watch_request(state);
				if let Some((channel, action)) = self.channel_move.take()
					&& let Some(command) = state.request_channel_action(channel, action)
				{
					commands.push(command);
				}
				if let Some(id) = select
					&& let Some(command) = state.select(id)
				{
					commands.push(command);
				}
				if let Some(parent) = self.archive_parent.take()
					&& let Some(command) =
						state.request_archives(parent, model::archives::Kind::Public, None)
				{
					self.search.open = false;
					self.archives.focus = true;
					commands.push(command);
				}
			});
	}
	/// Account card; while in a call it grows upward with the call header and quick actions.
	fn account_card(&mut self, ui: &mut egui::Ui, state: &mut State, commands: &mut Vec<Command>) {
		let colors = design::palette(ui);
		let language = self.language;
		let mut anchor = None;
		let in_call = state.voice.active.is_some();
		let (card_fill, card_edge) = design::account_card_surface(ui);
		// A see-through card has no coat of its own; the presence ring cuts out the strip's.
		let ring = if card_fill.a() == 0 {
			design::section_surface(
				ui,
				design::window_palette(ui).base,
				design::ImageSection::ServerList,
			)
		} else {
			card_fill
		};
		let card = egui::Frame::new()
			.fill(card_fill)
			.corner_radius(8)
			.inner_margin(0)
			.show(ui, |ui| {
				ui.set_width(ui.available_width());
				ui.spacing_mut().item_spacing.y = 0.0;
				let divider = |ui: &mut egui::Ui| {
					let (line, _) = ui.allocate_exact_size(
						egui::vec2(ui.available_width(), 1.0),
						egui::Sense::hover(),
					);
					ui.painter().rect_filled(line, 0, colors.border);
				};
				if self.shows_update_banner() {
					self.update_banner(ui);
					divider(ui);
				}
				if !state.demo
					&& state.auth == client_core::auth::AuthState::Authenticated
					&& !state.gateway_connected
				{
					let first = !self.shows_update_banner();
					self.reconnecting_banner(ui, first);
					divider(ui);
				}
				if in_call {
					self.voice_card_section(ui, state, commands);
					divider(ui);
				}
				egui::Frame::new()
					.inner_margin(egui::Margin::symmetric(8, 6))
					.show(ui, |ui| {
						ui.set_width(ui.available_width());
						ui.horizontal(|ui| {
							ui.spacing_mut().item_spacing.x = 8.0;
							if let Some(user) = &state.user {
								let avatar = self.avatars.show(ui, user, 32.0, state.demo);
								avatar.widget_info(|| {
									egui::WidgetInfo::labeled(
										egui::Role::Button,
										true,
										language.text("profile-and-status"),
									)
								});
								if avatar.has_focus() {
									ui.painter().rect_stroke(
										avatar.rect.expand(2.0),
										4,
										egui::Stroke::new(1.0, colors.accent),
										egui::StrokeKind::Inside,
									);
								}
								user_menu::show(
									&avatar,
									state,
									user,
									&mut self.profile,
									&mut self.user_action,
								);
								design::presence_dot(
									ui,
									avatar.rect,
									profiles::presence_color(self.own_presence.status.wire()),
									ring,
								);
								anchor =
									Some(avatar.on_hover_text(language.text("profile-and-status")));
							}
							ui.with_layout(
								egui::Layout::right_to_left(egui::Align::Center),
								|ui| {
									ui.spacing_mut().item_spacing.x = 2.0;
									let settings = icons::button(
										ui,
										icons::Icon::Gear,
										32.0,
										&language.text("user-settings"),
									);
									if settings.clicked() {
										self.settings.open = true;
										egui::Popup::close_all(ui.ctx());
									}
									self.mute_toggle_with_settings(ui, state, commands, true);
									ui.add_space(4.0);
									self.mute_toggle_with_settings(ui, state, commands, false);
									ui.with_layout(
										egui::Layout::left_to_right(egui::Align::Center),
										|ui| {
											let identity = ui
												.vertical(|ui| {
													ui.spacing_mut().item_spacing.y = 0.0;
													ui.add(
														egui::Label::new(
															design::semibold(
																ui,
																state.user.as_ref().map_or_else(
																	|| {
																		language
																			.text("your-account")
																	},
																	|u| u.name.clone(),
																),
																14.0,
															)
															.color(colors.text_strong),
														)
														.truncate()
														.selectable(false),
													);
													ui.add(
														egui::Label::new(
															RichText::new(
																if !self
																	.own_presence
																	.custom_status
																	.is_empty()
																{
																	self.own_presence
																		.custom_status
																		.clone()
																} else if let Some(game) = self
																	.own_game
																	.as_deref()
																	.filter(|_| {
																		self.share_game_activity
																	}) {
																	game.to_owned()
																} else if state.demo {
																	language.text("offline-preview")
																} else if state.gateway_connected {
																	language.text(account_menu::presence_status_key(self.own_presence.status))
																} else {
																	language.text("reconnecting")
																},
															)
															.size(12.0)
															.color(colors.muted),
														)
														.truncate()
														.selectable(false),
													);
												})
												.response;
											let identity = ui
												.interact(
													identity.rect,
													ui.scope_id().with("account-identity"),
													egui::Sense::click(),
												)
												.on_hover_text(language.text("profile-and-status"));
											identity.widget_info(|| {
												egui::WidgetInfo::labeled(
													egui::Role::Button,
													true,
													language.text("profile-and-status"),
												)
											});
											if let Some(avatar) = anchor.take() {
												if identity.has_focus() {
													ui.painter().rect_stroke(
														identity.rect.expand(2.0),
														4,
														egui::Stroke::new(1.0, colors.accent),
														egui::StrokeKind::Inside,
													);
												}
												anchor = Some(avatar.union(identity));
											}
										},
									);
								},
							);
						});
					});
			});
		// Painted over the frame rather than as its stroke, so the card keeps the composer's height.
		ui.painter()
			.rect_stroke(card.response.rect, 8, card_edge, egui::StrokeKind::Inside);
		if let Some(anchor) = anchor {
			self.account_menu(&anchor, state, commands);
		}
	}
	/// Conversation header: channel identity on the left, tools and search on the right.
	#[allow(clippy::too_many_arguments)]
	fn channel_header(
		&mut self,
		ui: &mut egui::Ui,
		state: &mut State,
		selected_voice: bool,
		show_members: bool,
		wide_members: bool,
		search_open: bool,
		commands: &mut Vec<Command>,
	) {
		let colors = design::palette(ui);
		egui::Panel::top("channel-header")
			.exact_size(48.0)
			.show_separator_line(false)
			.frame(
				egui::Frame::new()
					// Like the composer, the header shares the conversation's single coat.
					.fill(if design::has_section_background(ui) {
						design::section_surface(
							ui,
							design::window_palette(ui).chat,
							design::ImageSection::TopBar,
						)
					} else if search_open {
						// Spanning the search pane, the header sits outside the central panel,
						// so it paints the chat coat that panel would otherwise provide.
						design::window_palette(ui).chat
					} else {
						egui::Color32::TRANSPARENT
					})
					.inner_margin(egui::Margin::symmetric(16, 0)),
			)
			.show(ui, |ui| {
				let rect = ui.max_rect();
				ui.painter().hline(
					rect.x_range().expand(16.0),
					rect.bottom(),
					egui::Stroke::new(1.0, colors.border),
				);
				self.channel_header_row(
					ui,
					state,
					selected_voice,
					show_members,
					wide_members,
					commands,
				);
			});
	}

	/// The header's avatar, name and actions; the DM call stage draws it over the call.
	pub(crate) fn channel_header_row(
		&mut self,
		ui: &mut egui::Ui,
		state: &mut State,
		selected_voice: bool,
		show_members: bool,
		wide_members: bool,
		commands: &mut Vec<Command>,
	) {
		let colors = design::palette(ui);
		let language = self.language;
		let channel = state.selected.and_then(|id| state.channel(id)).cloned();
		let dm = channel
			.as_ref()
			.is_some_and(|c| c.kind == 1 && c.guild.is_none());
		let shortcuts_available = self.shortcuts_available(state);
		ui.horizontal_centered(|ui| {
			ui.spacing_mut().item_spacing.x = 8.0;
			let voice_chat_label = language.text(if self.voice_chat_open {
				"hide-chat"
			} else {
				"show-chat"
			});
			match channel.as_ref() {
				Some(c) if c.guild.is_none() && c.kind == 3 => {
					let avatar = self.avatars.show_group(ui, c, 24.0, state.demo);
					self.group_menu.context(
						&avatar,
						state,
						c,
						shortcuts::ShortcutView::new(
							&self.channel_preferences,
							shortcuts_available,
						),
					);
				}
				Some(c) if c.guild.is_none() => {
					if let Some(user) = c.recipients.first() {
						// Header avatar identifies the conversation; the profile is a
						// context-menu action, not a click target.
						let avatar = self.avatars.show_plain(ui, user, 24.0, state.demo);
						if dm {
							user_menu::show_with_pin(
								&avatar,
								state,
								user,
								&mut self.profile,
								&mut self.user_action,
								Some(shortcuts::ShortcutView::new(
									&self.channel_preferences,
									shortcuts_available,
								)),
							);
						}
						let (status, _, _, clients) = profiles::presence(state, user.id, None);
						if dm && let Some(status) = status {
							profiles::presence_badge(
								ui,
								avatar.rect,
								status,
								clients,
								colors.sidebar,
							);
						}
					} else {
						icons::inline(ui, icons::Icon::People, 22.0, colors.muted);
					}
				}
				Some(c) => {
					let icon = match c.kind {
						2 | 13 => icons::Icon::Speaker,
						5 => icons::Icon::Megaphone,
						15 | 16 => icons::Icon::Forum,
						10..=12 => icons::Icon::Thread,
						_ => icons::Icon::Hash,
					};
					icons::inline(ui, icon, 22.0, colors.muted);
				}
				None => {}
			}
			ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
				ui.spacing_mut().item_spacing.x = 4.0;
				if selected_voice
					&& icons::toggle(
						ui,
						icons::Icon::Forum,
						32.0,
						self.voice_chat_open,
						&voice_chat_label,
					)
					.clicked()
				{
					self.voice_chat_open = !self.voice_chat_open;
					self.focus_switched_composer = self.voice_chat_open;
				}
				if let Some(c) = channel
					.as_ref()
					.filter(|c| c.guild.is_none() && c.kind == 3)
				{
					self.group_menu.dropdown(
						ui,
						state,
						c,
						shortcuts::ShortcutView::new(
							&self.channel_preferences,
							shortcuts_available,
						),
					);
				}
				if state.selected.is_some() && !selected_voice {
					if self.search.open && !self.search.pins() {
						ui.allocate_ui_with_layout(
							egui::vec2(240.0_f32.min(ui.available_width() * 0.5).max(120.0), 28.0),
							egui::Layout::left_to_right(egui::Align::Center),
							|ui| self.search.header_input(ui, state, commands),
						);
					} else {
						// Search pill.
						let (pill, response) =
							ui.allocate_exact_size(egui::vec2(144.0, 28.0), egui::Sense::click());
						let enabled = state.can_search();
						response.widget_info(|| {
							egui::WidgetInfo::labeled(
								egui::Role::Button,
								enabled,
								language.text("search"),
							)
						});
						ui.painter().rect_filled(pill, 6, colors.raised);
						let pill_text = if enabled {
							colors.muted
						} else {
							colors.muted.gamma_multiply(0.5)
						};
						ui.painter().text(
							pill.left_center() + egui::vec2(10.0, 0.0),
							egui::Align2::LEFT_CENTER,
							language.text("search"),
							egui::FontId::proportional(13.0),
							pill_text,
						);
						icons::paint(
							ui.painter(),
							icons::Icon::Search,
							egui::Rect::from_center_size(
								pill.right_center() - egui::vec2(14.0, 0.0),
								egui::Vec2::splat(16.0),
							),
							pill_text,
						);
						if enabled
							&& response
								.on_hover_text(language.text("search-conversation"))
								.clicked()
						{
							if state.archives.is_some() {
								commands.push(state.clear_archives());
							}
							self.search.toggle(false);
						}
					}
					ui.add_space(4.0);
					if icons::toggle(
						ui,
						icons::Icon::People,
						32.0,
						show_members,
						&language.text("show-member-list"),
					)
					.clicked()
					{
						if wide_members {
							let shown = self.members_preference(state);
							*shown = !*shown;
						} else {
							self.members_narrow_open = !self.members_narrow_open;
						}
					}
					let pins_open = self.search.open && self.search.pins();
					let pins = ui
						.add_enabled_ui(state.can_search() || pins_open, |ui| {
							icons::toggle(
								ui,
								icons::Icon::Pin,
								32.0,
								pins_open,
								&language.text("pinned-messages"),
							)
						})
						.inner;
					if pins.clicked()
						&& self.search.toggle(true)
						&& let Some(command) = state.request_pins()
					{
						commands.push(command);
					}
					self.pins_anchor =
						(self.search.open && self.search.pins()).then_some(pins.rect);
					if let Some(c) = channel
						.as_ref()
						.filter(|c| c.guild.is_some() && matches!(c.kind, 0 | 5 | 15 | 16))
					{
						let allowed = state.can_archive(c.id, model::archives::Kind::Public);
						let archive = ui
							.add_enabled_ui(allowed, |ui| {
								icons::button(
									ui,
									icons::Icon::Thread,
									32.0,
									&language.text("threads"),
								)
							})
							.inner;
						if archive.clicked() {
							self.archive_parent = Some(c.id);
						}
					}
					let can_reload = state.selected.is_some_and(|id| {
						if state.is_forum(id) {
							state.can_load_posts(id) && !state.posts.loading
						} else {
							state.freshness != Freshness::Loading && state.can_read_history(id)
						}
					});
					let can_reconnect = state.auth == client_core::auth::AuthState::Authenticated
						&& !state.gateway_connected;
					let reload = ui
						.add_enabled_ui(can_reload || can_reconnect, |ui| {
							icons::button(
								ui,
								icons::Icon::Reload,
								32.0,
								&language.text("reload-history"),
							)
						})
						.inner;
					if reload.clicked() {
						if can_reconnect {
							self.reconnect_requested = true;
						}
						if can_reload {
							commands.push(state.history(None));
							self.timeline.follow_latest(state);
						}
					}
				}
				if let Some(channel) = state.selected.filter(|_| {
					channel
						.as_ref()
						.is_some_and(|c| c.guild.is_none() && matches!(c.kind, 1 | 3))
				}) {
					self.voice_settings(ui, state.demo, state.voice.active.is_some());
					self.call_button(ui, state, channel, commands);
				}
				ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
					// Centre the name block in the fixed-height header even without a subtitle.
					let name = channel.as_ref().map_or_else(
						|| language.text("direct-messages"),
						|c| state.conversation_name(c).to_owned(),
					);
					let subtitle = channel
						.as_ref()
						.filter(|_| dm)
						.and_then(|c| c.recipients.first())
						.and_then(|user| {
							let (_, custom, activities, _) =
								profiles::presence(state, user.id, None);
							profiles::subtitle(custom, activities)
						});
					let in_call = state.voice.active.as_ref().is_some_and(|call| {
						Some(call.channel) == state.selected
							&& matches!(
								call.phase,
								client_core::voice::Phase::Connected
									| client_core::voice::Phase::Waiting
							)
					});
					// The "In a call" label beside the name already says it while we share the call.
					let in_voice = !in_call
						&& channel
							.as_ref()
							.filter(|_| dm)
							.and_then(|channel| channel.recipients.first())
							.is_some_and(|user| profiles::user_in_voice(state, user.id));
					let name_height = ui
						.painter()
						.layout_no_wrap(
							name.to_owned(),
							egui::FontId::new(16.0, design::semibold_family(ui.ctx())),
							colors.text_strong,
						)
						.size()
						.y;
					let subtitle_height = subtitle.as_ref().map_or(0.0, |text| {
						1.0 + ui
							.painter()
							.layout_no_wrap(
								text.clone(),
								egui::FontId::proportional(12.0),
								colors.muted,
							)
							.size()
							.y
					});
					let subtitle_height = if in_voice {
						subtitle_height.max(16.0)
					} else {
						subtitle_height
					};
					ui.vertical(|ui| {
						ui.add_space(
							((ui.available_height() - name_height - subtitle_height) / 2.0)
								.max(0.0),
						);
						ui.spacing_mut().item_spacing.y = 1.0;
						// Keep the status row at its text height so the measured centring holds.
						ui.spacing_mut().interact_size.y = 0.0;
						ui.add(
							egui::Label::new(
								design::semibold(ui, name, 16.0).color(colors.text_strong),
							)
							.truncate(),
						);
						{
							if subtitle.is_some() || in_voice {
								ui.horizontal(|ui| {
									ui.spacing_mut().item_spacing.x = 4.0;
									profiles::voice_badge(ui, in_voice, subtitle.is_some());
									if let Some(text) = subtitle {
										ui.add(
											egui::Label::new(
												RichText::new(&text).size(12.0).color(colors.muted),
											)
											.truncate(),
										)
										.on_hover_text(text);
									}
								});
							}
						}
					});
					if in_call {
						ui.add_space(4.0);
						icons::inline(ui, icons::Icon::InCall, 16.0, colors.positive);
						ui.add(
							egui::Label::new(
								design::medium(ui, language.text("in-a-call"), 14.0)
									.color(colors.positive),
							)
							.selectable(false),
						);
					}
				});
			});
		});
	}
	fn clear_draft(&mut self, state: &mut State, channel: Id) {
		if self.draft_restore_pending {
			// Preserve an explicit clear until the outstanding disk snapshot is merged.
			state.drafts.insert(channel, String::new());
		} else {
			state.drafts.remove(&channel);
		}
		self.draft_changes.push(channel);
	}
	fn restore_pending(&mut self, state: &mut State, channel: Id, nonce: &str) {
		if let Some(index) = state.pending.iter().position(|p| {
			p.nonce == nonce && p.channel == channel && p.delivery != model::Delivery::Sending
		}) {
			if !state.drafts.contains_key(&channel) && state.drafts.len() >= 64 {
				state.status =
					"Draft budget full. Clear an existing draft before restoring pending text";
			} else if state.drafts.get(&channel).is_none_or(String::is_empty) {
				let pending = state.pending.remove(index);
				if !pending.attachments.is_empty() {
					state.status = "Text restored; reselect the attachment before sending again";
				}
				state.drafts.insert(channel, pending.content);
				self.draft_changes.push(channel);
			} else {
				state.status = "Keep or clear the existing draft before restoring pending text";
			}
		}
	}
	fn submit_composer(
		&mut self,
		state: &mut State,
		ctx: &egui::Context,
		commands: &mut Vec<Command>,
	) {
		let Some(channel) = state.selected else {
			return;
		};
		if self.upload_busy || self.image_share_requested.is_some() || !state.can_send(channel) {
			return;
		}
		let draft = state.drafts.get(&channel).map_or("", String::as_str);
		if self.selected_files().is_empty()
			&& let Some(assets) = model::ImageShare::markdown_only(draft)
		{
			if !state.can_attach(channel) {
				state.status =
					"Attaching images is unavailable here; add text to send a named link.";
				return;
			}
			self.image_share_requested =
				Some((state.generation, channel, assets, draft.to_owned()));
			return;
		}
		let clean_links = self.interface_tweak_on(extensions::InterfaceTweak::CleanOutgoingLinks);
		let clear_urls = self.clear_urls;
		let now_unix = std::time::SystemTime::now()
			.duration_since(std::time::UNIX_EPOCH)
			.map_or(0_i64, |d| i64::try_from(d.as_secs()).unwrap_or(0));
		if let Some(friend_cmd) =
			vencord_mods::parse_friend_invite_command(draft, self.friend_invites.into())
		{
			state.status = match friend_cmd {
				vencord_mods::FriendInviteCommand::Create => {
					"Friend invite links require Discord's friend-invite endpoint."
				}
				vencord_mods::FriendInviteCommand::View => {
					"No active friend invite links cached in this session."
				}
				vencord_mods::FriendInviteCommand::Revoke => {
					"Friend invite revocation requires Discord's friend-invite endpoint."
				}
			};
			self.clear_draft(state, channel);
			return;
		}
		if self.spotify_share_commands
			&& let Some(rest) = draft.trim().strip_prefix("/spotify ")
			&& let Some((kind, url)) = rest.trim().split_once(char::is_whitespace)
			&& let Some(formatted) =
				vencord_mods::format_spotify_share(kind, url, self.spotify_share_commands.into())
		{
			state.drafts.insert(channel, formatted);
		}
		let user_name = state
			.user
			.as_ref()
			.map(|u| u.name.clone())
			.unwrap_or_default();
		let channel_name = state
			.channel(channel)
			.map(|c| state.conversation_name(c).to_owned())
			.unwrap_or_default();
		let needs_transform = self.convert_emoticons
			|| clean_links
			|| clear_urls
			|| self.text_replace
			|| self.send_timestamps
			|| self.custom_commands;
		let original_draft = if needs_transform {
			let convert_emoticons = self.convert_emoticons;
			let text_replace = self.text_replace;
			let send_timestamps = self.send_timestamps;
			let custom_commands = self.custom_commands;
			state.drafts.get_mut(&channel).map(|draft| {
				let mut converted = if convert_emoticons {
					emoticons::convert(draft)
				} else {
					draft.clone()
				};
				if let Some(expanded) = vencord_mods::expand_custom_command(
					&converted,
					&[],
					&user_name,
					&channel_name,
					custom_commands.into(),
				) {
					converted = expanded;
				}
				if text_replace {
					converted =
						vencord_mods::apply_text_replace(&converted, &[], text_replace.into());
				}
				if send_timestamps && now_unix > 0 {
					let rewritten: Vec<String> = converted
						.split(' ')
						.map(|word| {
							vencord_mods::parse_relative_timestamp(
								word,
								now_unix,
								vencord_mods::TimestampStyle::ShortDateTime,
								send_timestamps.into(),
							)
							.unwrap_or_else(|| word.to_owned())
						})
						.collect();
					converted = rewritten.join(" ");
				}
				if clean_links && let Some(cleaned) = clean_links::clean(&converted) {
					converted = cleaned;
				}
				if let Some(cleaned) = vencord_mods::clear_urls(&converted, clear_urls.into()) {
					converted = cleaned;
				}
				std::mem::replace(draft, converted)
			})
		} else {
			None
		};
		let attachment_names = self.prepare_send_names(channel);
		let attachment_refs: Vec<&str> = attachment_names.iter().map(String::as_str).collect();
		if let Some(command) = state.prepare_send_with_attachments(&attachment_refs) {
			// Consume this selection once, before desktop dispatch.
			self.stage_pending_upload(ctx, &command);
			self.timeline.follow_latest(state);
			commands.push(command);
		} else if let Some(original) = original_draft {
			state.drafts.insert(channel, original);
		}
	}
	/// Submits message drafts or edits after applying the device conversion preference.
	/// Accept or ignore a pending message request, as in Discord's request conversation view.
	fn message_request_bar(&mut self, ui: &mut egui::Ui, state: &State, channel: Id) {
		let colors = design::palette(ui);
		let language = self.language;
		let enabled = !state.user_action_pending();
		ui.add_space(6.0);
		egui::Frame::new()
			.fill(colors.raised)
			.stroke(egui::Stroke::new(1.0, colors.border))
			.corner_radius(8)
			.inner_margin(egui::Margin::symmetric(14, 10))
			.show(ui, |ui| {
				ui.set_width(ui.available_width());
				let button = |ui: &mut egui::Ui, label: String, fill, text| {
					ui.add_enabled(
						enabled,
						egui::Button::new(design::medium(ui, &label, 14.0).color(text))
							.fill(fill)
							.stroke(egui::Stroke::NONE)
							.corner_radius(6)
							.min_size(egui::vec2(88.0, 32.0)),
					)
					.clicked()
				};
				ui.horizontal(|ui| {
					ui.spacing_mut().item_spacing.x = 8.0;
					let actions = 2.0 * 88.0 + 8.0 + 16.0;
					ui.allocate_ui_with_layout(
						egui::vec2((ui.available_width() - actions).max(120.0), 0.0),
						egui::Layout::top_down(egui::Align::Min),
						|ui| {
							ui.spacing_mut().item_spacing.y = 2.0;
							ui.label(
								design::semibold(ui, language.text("message-request-title"), 15.0)
									.color(colors.text_strong),
							);
							ui.add(
								egui::Label::new(
									RichText::new(language.text("message-request-banner"))
										.size(13.0)
										.color(colors.muted),
								)
								.wrap(),
							);
						},
					);
					ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
						if button(
							ui,
							language.text("message-request-ignore"),
							colors.hover,
							colors.text_strong,
						) {
							self.user_action = Some(user_menu::Action::MessageRequest {
								channel,
								accept: false,
							});
						}
						if button(
							ui,
							language.text("message-request-accept"),
							colors.accent,
							colors.accent_text,
						) {
							self.user_action = Some(user_menu::Action::MessageRequest {
								channel,
								accept: true,
							});
						}
					});
				});
			});
		ui.add_space(8.0);
	}
	fn attachment_control(
		&mut self,
		attach: &egui::Response,
		state: &State,
		channel: Id,
		can_attach: bool,
		can_create_poll: bool,
	) {
		// Poll-only composers still need the original menu when file attachment is unavailable.
		let better_upload_button = self.better_upload_button && can_attach;
		let keyboard_menu = better_upload_button
			&& attach.has_focus()
			&& attach
				.ctx
				.input_mut(|input| input.consume_key(egui::Modifiers::SHIFT, egui::Key::F10));
		let menu_requested = attach.secondary_clicked() || keyboard_menu;
		let action =
			vencord_mods::upload_button_action(menu_requested, better_upload_button.into());
		if action == vencord_mods::UploadButtonAction::OpenFilePicker && attach.clicked() {
			self.attach_requested = true;
		}
		let popup = egui::Popup::menu(attach).id(attach.id.with((
			"composer-add",
			state.generation,
			channel,
		)));
		let popup = if better_upload_button {
			let open = match action {
				vencord_mods::UploadButtonAction::OpenFilePicker => attach
					.clicked()
					.then_some(egui::SetOpenCommand::Bool(false)),
				vencord_mods::UploadButtonAction::OpenMenu => {
					menu_requested.then_some(egui::SetOpenCommand::Bool(true))
				}
			};
			popup.open_memory(open)
		} else {
			popup
		};
		popup.show(|ui| {
			ui.set_min_width(200.0);
			ui.spacing_mut().button_padding = egui::vec2(8.0, 6.0);
			// Discord-style rows: the glyph follows the row's text colour, so it dims when disabled.
			let item = |icon: icons::Icon, key: &str| {
				egui::Button::new((
					egui::Atom::paint(egui::Vec2::splat(18.0), move |ui, args| {
						icons::paint(ui.painter(), icon, args.rect, args.fallback_text_color);
					}),
					crate::i18n::translate(key),
				))
			};
			if ui
				.add_enabled(
					can_attach,
					item(icons::Icon::File, "lib-ime-updates-text-attach-files"),
				)
				.clicked()
			{
				self.attach_requested = true;
				ui.close();
			}
			if ui
				.add_enabled(
					can_create_poll,
					item(icons::Icon::ChartBar, "lib-ime-updates-text-create-a-poll"),
				)
				.clicked()
			{
				self.poll_creator.open(state, channel);
				ui.close();
			}
		});
	}

	fn composer(
		&mut self,
		ui: &mut egui::Ui,
		state: &mut State,
		channel: Id,
		ctx: &egui::Context,
		commands: &mut Vec<Command>,
	) {
		let had_edit = self.editing.is_some();
		self.reconcile_edit(state);
		let closed_here = self.edit_closed_channel.take() == Some(channel);
		if closed_here || (had_edit && self.editing.is_none()) {
			egui::text_edit::TextEditState::default()
				.store(ctx, ui.make_persistent_id("message-edit"));
			ui.weak(crate::i18n::translate(
				"lib-composer-message-deleted-the-unchanged-edit-was-closed",
			));
			ctx.request_repaint();
			return;
		}
		let colors = crate::design::palette(ui);
		let keyboard_enabled = !self.switcher_frame
			&& !self.switcher.is_open()
			&& ctx.memory(|memory| memory.top_modal_layer().is_none());
		fn ime_updates_text(event: &egui::Event) -> bool {
			match event {
				egui::Event::Ime(
					egui::ImeEvent::Preedit { text, .. } | egui::ImeEvent::Commit(text),
				) => !text.is_empty(),
				egui::Event::Ime(egui::ImeEvent::DeleteSurrounding { .. }) => true,
				_ => false,
			}
		}
		if keyboard_enabled
			&& self.editing.is_none()
			&& !self.ime_active
			&& !egui::Popup::is_any_open(ctx)
			&& ctx.memory(|memory| memory.has_focus(ui.make_persistent_id("message-input")))
			&& state.drafts.get(&channel).is_none_or(String::is_empty)
			&& ctx.input_mut(|input| {
				!input.events.iter().any(ime_updates_text)
					&& crate::keybinds::pressed_exact(
						input,
						self.keybinds.chord(model::KeybindAction::EditLastMessage),
					)
			}) && let Some(message) = state
			.timeline
			.iter()
			.rev()
			.find(|message| !message.unsupported && state.can_edit(channel, message.id))
		{
			self.editing = Some((channel, message.id, message.content.clone()));
			self.edit_modified = None;
			self.composer_edit = None;
		}
		let editing_key = self
			.editing
			.as_ref()
			.filter(|(c, _, _)| *c == channel)
			.map(|(c, id, _)| (*c, *id));
		let editing_here = editing_key.is_some();
		if let Some((_, id)) = editing_key {
			if state.timeline.get(id).is_some() {
				self.edit_undo_cleared = false;
			} else if !self.edit_undo_cleared {
				let editor_id = ui.make_persistent_id("message-edit");
				if let Some(mut editor) = egui::text_edit::TextEditState::load(ctx, editor_id) {
					editor.clear_undoer();
					editor.store(ctx, editor_id);
				}
				self.edit_undo_cleared = true;
			}
		}
		if !editing_here && !state.can_compose(channel) {
			if self.pending_mention.take().is_some() {
				state.status = "You don't have permission to mention anyone in this channel.";
			}
			// Returning to an edit must restore its focus after visiting a read-only channel.
			self.composer_edit = None;
			self.mention_menu = mentions::Menu::default();
			self.slash_commands.suspend(state, channel);
			self.emoji_picker = emoji_picker::Picker::default();
			self.ime_active = false;
			self.focus_switched_composer = false;
			let gated = state
				.channel(channel)
				.and_then(|c| c.guild)
				.filter(|guild| state.needs_onboarding(*guild));
			if let Some(guild) = gated {
				design::glass_frame(ui, colors.raised, egui::Margin::same(12))
					.corner_radius(8)
					.show(ui, |ui| {
						ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
							if dialog::action(
								ui,
								"lib-composer-onboarding-complete",
								dialog::Action::Primary,
							)
							.clicked()
							{
								state.open_onboarding(guild);
							}
							let hint =
								crate::i18n::translate(if state.verification_pending(guild) {
									"lib-composer-onboarding-rules-pending"
								} else {
									"lib-composer-onboarding-incomplete"
								});
							ui.with_layout(
								egui::Layout::left_to_right(egui::Align::Center),
								|ui| {
									ui.add(
										egui::Label::new(
											egui::RichText::new(&hint).color(colors.muted),
										)
										.truncate(),
									)
									.on_hover_text(&hint);
								},
							);
						});
					});
				return;
			}
			design::glass_frame(ui, colors.raised, egui::Margin::same(12))
				.corner_radius(8)
				.show(ui, |ui| {
					let mut hint =
						"You don't have permission to send messages in this channel.".to_owned();
					ui.add_enabled(
						false,
						TextEdit::singleline(&mut hint)
							.align(egui::Align2::LEFT_CENTER)
							.desired_width(f32::INFINITY)
							.frame(egui::Frame::NONE),
					);
				});
			return;
		}
		let focus_edit =
			keyboard_enabled && editing_key.is_some() && self.composer_edit != editing_key;
		let focus_composer = keyboard_enabled
			&& (std::mem::take(&mut self.focus_switched_composer)
				|| (self.composer_edit != editing_key
					&& (editing_here || self.composer_edit.is_some_and(|(c, _)| c == channel))));
		if self.composer_edit != editing_key {
			self.composer_edit = editing_key;
			self.ime_active = false;
			self.mention_menu = mentions::Menu::default();
			self.emoji_picker = emoji_picker::Picker::default();
		}
		let mut cancel_edit = false;
		if ctx.input(|input| !input.raw.hovered_files.is_empty()) {
			let available = state.can_attach(channel) && !self.attach_busy && !editing_here;
			egui::Frame::new()
				.fill(colors.accent.gamma_multiply(0.12))
				.stroke(egui::Stroke::new(1.5, colors.accent))
				.corner_radius(12)
				.inner_margin(20)
				.show(ui, |ui| {
					ui.set_min_width((ui.available_width() - 2.0).max(0.0));
					ui.label(design::semibold(
						ui,
						crate::i18n::translate_if_key(if available {
							"lib-ime-updates-text-drop-files-to-attach"
						} else {
							"lib-ime-updates-text-attachments-unavailable-right-now"
						}),
						18.0,
					));
					ui.add_space(6.0);
					ui.label(
						egui::RichText::new(crate::i18n::translate_if_key(if available {
							"lib-ime-updates-text-up-to-10-files-500-mb-max-account-limit-applies"
						} else {
							"lib-ime-updates-text-return-to-an-available-conversation-after-the-current-operation-finishes"
						}))
						.color(colors.muted),
					);
				});
			ui.add_space(8.0);
		}
		// Reply/edit context sits flush on top of the input as one rounded block, like Discord.
		let mut cap_top: Option<f32> = None;
		if editing_here {
			let unavailable = editing_key.is_some_and(|(_, id)| state.timeline.get(id).is_none());
			let cap = composer_cap(ui, &colors, |ui| {
				ui.label(
					RichText::new(crate::i18n::translate_if_key(if unavailable {
						"lib-ime-updates-text-message-unavailable-unsent-edit"
					} else {
						"lib-ime-updates-text-editing-message"
					}))
					.size(13.0)
					.color(colors.muted),
				);
				if self.edit_sent.is_some() {
					ui.label(
						RichText::new(crate::i18n::translate(
							"lib-ime-updates-text-save-requested-check-the-connection-before-retrying",
						))
						.size(12.0)
						.color(colors.muted),
					);
				}
				ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
					cancel_edit = icons::button(
						ui,
						icons::Icon::Close,
						22.0,
						&crate::i18n::translate("lib-ime-updates-text-cancel-edit"),
					)
					.clicked();
					if unavailable
						&& ui
							.add(
								egui::Button::new(
									RichText::new(crate::i18n::translate(
										"lib-ime-updates-text-copy-edit-text",
									))
									.size(12.0)
									.color(colors.muted),
								)
								.frame(false),
							)
							.clicked() && let Some((_, _, text)) = &self.editing
					{
						ui.ctx().copy_text(text.clone());
					}
				});
			});
			cap_top = Some(cap.top());
		} else if let Some(reply) = state.reply {
			let author = state
				.timeline
				.get(reply.target())
				.map_or("an earlier message", |message| message.author.name.as_str())
				.to_owned();
			let cap = composer_cap(ui, &colors, |ui| {
				ui.spacing_mut().item_spacing.x = 0.0;
				ui.label(
					RichText::new(crate::i18n::translate("lib-ime-updates-text-replying-to"))
						.size(13.0)
						.color(colors.muted),
				);
				ui.add_space(4.0);
				ui.label(design::semibold(ui, author.as_str(), 13.0).color(colors.text_strong));
				ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
					ui.spacing_mut().item_spacing.x = 6.0;
					if icons::button(
						ui,
						icons::Icon::Close,
						22.0,
						&crate::i18n::translate("lib-ime-updates-text-cancel-reply"),
					)
					.clicked()
					{
						state.reply = None;
					}
					if let Some(reply) = state.reply.as_mut() {
						mention_switch(ui, &colors, &mut reply.mention);
					}
					if ui
						.add_enabled(
							state.can_open_reply_target(reply.target()),
							egui::Button::new(
								RichText::new(crate::i18n::translate(
									"lib-ime-updates-text-view-original",
								))
								.size(12.0)
								.color(colors.muted),
							)
							.frame(false),
						)
						.on_disabled_hover_text(crate::i18n::translate_if_key(
							if state.timeline.is_deleted(reply.target()) {
								"lib-ime-updates-text-the-original-message-was-deleted"
							} else {
								"lib-ime-updates-text-wait-for-readable-current-message-history"
							},
						))
						.clicked()
					{
						self.timeline.request_reply_target(reply.target());
					}
				});
			});
			cap_top = Some(cap.top());
		}
		let full = state.draft_bytes() >= MAX_DRAFT_BYTES
			|| (!state.drafts.contains_key(&channel) && state.drafts.len() >= 64);
		if full && !editing_here {
			ui.label(crate::i18n::translate(
				"lib-ime-updates-text-draft-budget-full-clear-an-existing-draft-to-continue",
			));
			if state.drafts.contains_key(&channel)
				&& ui
					.button(crate::i18n::translate(
						"lib-ime-updates-text-clear-this-draft",
					))
					.clicked()
			{
				self.clear_draft(state, channel);
			}
			return;
		}
		// Wayland/Fcitx can repeatedly emit empty preedits while idle. Only real
		// composition blocks shortcuts; dismissing an active composition still does.
		let ime_this_frame = keyboard_enabled
			&& (self.ime_active || ctx.input(|i| i.events.iter().any(ime_updates_text)));
		if keyboard_enabled {
			ctx.input(|i| {
				for event in &i.events {
					if let egui::Event::Ime(event) = event {
						match event {
							egui::ImeEvent::Preedit { text, .. } => {
								self.ime_active = !text.is_empty()
							}
							egui::ImeEvent::Commit(_) => self.ime_active = false,
							_ => {}
						}
					}
				}
			});
		}
		let composer_id = ui.make_persistent_id(if editing_here {
			"message-edit"
		} else {
			"message-input"
		});
		if editing_here {
			self.edit_widget_id = Some(composer_id);
		}
		// Typing while nothing has keyboard focus starts writing in the composer, like Discord.
		// Focus moves before the editor runs this frame, so it also receives the typed text.
		let typed = keyboard_enabled
			&& !egui::Popup::is_any_open(ctx)
			&& ctx.memory(|m| m.focused().is_none())
			&& ctx.input(|i| {
				i.events.iter().any(|event| match event {
					egui::Event::Paste(_) | egui::Event::PasteImage(_) => true,
					egui::Event::Key {
						key: egui::Key::V,
						pressed: false,
						modifiers,
						..
					} => !modifiers.shift && (modifiers.ctrl || modifiers.command),
					egui::Event::Text(text) => {
						!i.modifiers.command
							&& !i.modifiers.ctrl && text
							.chars()
							.any(|c| !c.is_control() && !c.is_whitespace())
					}
					_ => false,
				})
			});
		if focus_composer || typed {
			ctx.memory_mut(|m| m.request_focus(composer_id));
		}
		if focus_edit || (focus_composer && !editing_here) {
			let mut edit_state = egui::text_edit::TextEditState::default();
			let count = if editing_here {
				self.editing
					.as_ref()
					.map_or(0, |(_, _, content)| content.chars().count())
			} else {
				state
					.drafts
					.get(&channel)
					.map_or(0, |draft| draft.chars().count())
			};
			edit_state
				.cursor
				.set_char_range(Some(egui::text::CCursorRange::one(
					egui::text::CCursor::new(count),
				)));
			edit_state.store(ctx, composer_id);
		}
		let pasted_text = self.pasted_text.take();
		let paste_key_released = ctx.input(|input| {
			input.events.iter().any(|event| {
				matches!(
					event,
					egui::Event::Key {
						key: egui::Key::V,
						pressed: false,
						..
					}
				)
			})
		});
		let paste_enabled = keyboard_enabled
			&& !editing_here
			&& self.slash_commands.active.is_none()
			&& !self.ime_active
			&& !ime_this_frame
			&& ctx.memory(|m| m.has_focus(composer_id));
		if let Some((paste_channel, target, text)) = pasted_text {
			if paste_enabled && paste_channel == channel && target == composer_id {
				let paste_text = if (text.trim().starts_with("http://")
					|| text.trim().starts_with("https://"))
					&& let Some(edit_state) = egui::text_edit::TextEditState::load(ctx, composer_id)
					&& let Some(range) = edit_state.cursor.char_range()
					&& !range.is_empty()
					&& let Some(draft) = state.drafts.get(&channel)
				{
					let [min, max] = range.sorted_cursors();
					let chars: Vec<char> = draft.chars().collect();
					let start = min.index.0.min(chars.len());
					let end = max.index.0.min(chars.len());
					let selected: String = chars[start..end].iter().collect();
					vencord_mods::paste_url_with_selection(
						&selected,
						&text,
						self.no_masked_url_paste.into(),
					)
				} else {
					text
				};
				ctx.input_mut(|i| i.events.push(egui::Event::Paste(paste_text)));
				self.pasted_text_frame = Some(ctx.cumulative_frame_nr());
			} else {
				state.status = "Paste cancelled; focus the message and paste again";
			}
		} else if paste_enabled && self.pasted_text_frame != Some(ctx.cumulative_frame_nr()) {
			let mut request = AttachmentPaste {
				target: composer_id,
				text: None,
				image: None,
			};
			let mut requested = false;
			ctx.input_mut(|input| {
				// eframe consumes native paste key-down. File-only clipboards can emit
				// no Paste event, so the matching key-up is also a paste trigger.
				let shortcut = input.events.iter().any(|event| {
					matches!(event,
					egui::Event::Key { key: egui::Key::V, pressed, repeat: false, modifiers, .. }
					if !modifiers.shift && (modifiers.ctrl || modifiers.command || modifiers.alt)
						&& (*pressed || !self.paste_key_handled))
				});
				let has_paste = input.events.iter().any(|event| {
					matches!(event, egui::Event::Paste(_) | egui::Event::PasteImage(_))
				});
				if has_paste || shortcut {
					requested = true;
					self.paste_key_handled = true;
					input.events.retain_mut(|event| match event {
						egui::Event::Paste(text) => {
							request.text = Some(std::mem::take(text));
							false
						}
						egui::Event::PasteImage(image) => {
							request.image = Some(image.clone());
							false
						}
						egui::Event::Key {
							key: egui::Key::V, ..
						} => false,
						// Option+V can also produce a platform text character.
						egui::Event::Text(_) if shortcut => false,
						_ => true,
					});
				}
			});
			if requested {
				if request
					.text
					.as_ref()
					.is_some_and(|text| text.len() > MAX_DRAFT_BYTES)
				{
					state.status = "Pasted text exceeds the draft limit";
				} else if request
					.image
					.as_ref()
					.is_some_and(|image| image.pixels.len() > 4 * 1024 * 1024)
				{
					state.status = "Paste an image with at most 4 million pixels";
				} else {
					self.attachment_paste_requested = Some(request);
					self.upload_busy = true;
				}
			}
		}
		if paste_key_released {
			self.paste_key_handled = false;
		}
		if !editing_here
			&& state
				.drafts
				.get(&channel)
				.is_some_and(|draft| draft.starts_with('/'))
			&& let Some(command) = state.request_application_commands(channel, false)
		{
			commands.push(command);
		}
		let composer_content = if editing_here {
			self.editing
				.as_ref()
				.map_or("", |(_, _, text)| text.as_str())
		} else {
			state.drafts.get(&channel).map_or("", String::as_str)
		};
		let effective = if editing_here {
			composer_content
		} else {
			model::message_options::content(composer_content).0
		};
		let count_before = effective.chars().count();
		let max_content = state.content_limit();
		emoji_picker::set_content_limit(max_content);
		let new_content_valid =
			model::message_options::valid(composer_content, max_content, self.attachment.is_some());
		// Discord refuses any file over the account's limit, so such a message is never sent.
		let upload_limit = state.upload_limit();
		let oversized = !editing_here
			&& self
				.selected_files()
				.iter()
				.any(|(_, bytes)| *bytes > upload_limit);
		// Suggestion rows can take focus on press; keep the editor alive until release
		// so the shared member/channel/emoji popup can finish the click.
		let suggestion_pointer = self.mention_menu.pointer_interacting(ctx, channel)
			|| (self.slash_commands.active.is_none()
				&& self.slash_commands.pointer_interacting(ctx, channel));
		if keyboard_enabled && !self.ime_active && !ime_this_frame && suggestion_pointer {
			ctx.memory_mut(|memory| memory.request_focus(composer_id));
		}
		let mention_enabled = keyboard_enabled
			&& !self.ime_active
			&& !ime_this_frame
			&& ctx.memory(|m| m.has_focus(composer_id));
		self.slash_commands.refresh(
			state,
			channel,
			composer_content,
			!editing_here
				&& keyboard_enabled
				&& !self.ime_active
				&& !ime_this_frame
				&& (mention_enabled || self.slash_commands.active.is_some()),
		);
		let slash_pick = if !editing_here
			&& keyboard_enabled
			&& !self.ime_active
			&& !ime_this_frame
			&& (mention_enabled || self.slash_commands.form_has_focus(ctx))
		{
			self.slash_commands.keys(ctx)
		} else {
			None
		};
		let mention_users = if mention_enabled || composer_content.contains("<@") {
			mentions::known_users(state, channel)
		} else {
			Vec::new()
		};
		let mass_mentions =
			state.permission(channel, model::permissions::MENTION_EVERYONE) == Some(true);
		let cursor = egui::text_edit::TextEditState::load(ctx, composer_id)
			.and_then(|s| s.cursor.char_range())
			.filter(|r| r.is_empty())
			.map(|r| r.primary.index.0);
		self.mention_menu.hide_nitro_emojis = self.hide_nitro_emojis;
		self.mention_menu.no_server_emojis = self.no_server_emojis;
		self.mention_menu.refresh(
			state,
			channel,
			composer_content,
			cursor.filter(|_| mention_enabled),
			&mention_users,
		);
		let mention_pick = if mention_enabled {
			self.mention_menu.keys(ctx)
		} else {
			None
		};
		let mut editing = if editing_here {
			self.editing.take()
		} else {
			None
		};
		let demo = state.demo;
		let enter = keyboard_enabled
			&& !self.ime_active
			&& !ime_this_frame
			&& ctx.memory(|m| m.has_focus(composer_id))
			&& ctx.input_mut(|i| {
				crate::keybinds::pressed_exact(
					i,
					self.keybinds.chord(model::KeybindAction::SendMessage),
				)
			});
		let placeholder = state.channel(channel).map_or_else(
			|| "Message".to_owned(),
			|c| {
				if c.guild.is_some() {
					format!("Message #{}", c.name)
				} else {
					format!("Message @{}", state.conversation_name(c))
				}
			},
		);
		let can_attach = !editing_here
			&& self.slash_commands.active.is_none()
			&& state.can_attach(channel)
			&& !self.attach_busy
			&& self.attachment_files.len() + self.attachment_loading < 10;
		let can_create_poll =
			!editing_here && self.slash_commands.active.is_none() && state.can_create_poll(channel);
		let application_command = !editing_here && self.slash_commands.active.is_some();
		let can_send = if let Some((edit_channel, message)) = editing_key {
			state.freshness == Freshness::Fresh
				&& state.can_edit(edit_channel, message)
				&& count_before > 0
		} else if application_command {
			self.slash_commands.can_submit(state, channel)
		} else {
			state.can_send(channel)
				&& (self.attachment.is_none() || state.can_attach(channel))
				&& !self.upload_busy
				&& !(state.demo && self.attachment.is_some())
				&& new_content_valid
				&& !oversized
		};
		let preview_draft = state.drafts.get(&channel).map_or("", String::as_str);
		if !editing_here
			&& vencord_mods::should_show_message_preview(preview_draft, self.preview_message.into())
		{
			design::glass_frame(ui, colors.raised, egui::Margin::symmetric(10, 6))
				.corner_radius(6)
				.show(ui, |ui| {
					ui.horizontal_wrapped(|ui| {
						ui.label(
							RichText::new("Preview:")
								.size(11.5)
								.strong()
								.color(colors.muted),
						);
						ui.label(RichText::new(preview_draft).size(13.0).color(colors.text));
					});
				});
			ui.add_space(4.0);
		}
		if cap_top.is_some() {
			// The cap and the input form one block: undo the automatic vertical item gap.
			ui.add_space(-ui.spacing().item_spacing.y);
		}
		design::glass_frame(ui, colors.raised, egui::Margin::symmetric(10, 6))
            .corner_radius(if cap_top.is_some() {
                egui::CornerRadius { nw: 0, ne: 0, sw: 8, se: 8 }
            } else {
                egui::CornerRadius::same(8)
            })
            .show(ui, |ui| {
                // Outer frame bounds for the autocomplete popout: undo the inner margin and
                // include the reply/edit cap so the popout never covers it.
                let composer_anchor = egui::Rect::from_min_max(
                    egui::pos2(ui.max_rect().left() - 10.0, cap_top.unwrap_or(ui.max_rect().top() - 6.0)),
                    egui::pos2(ui.max_rect().right() + 10.0, ui.max_rect().top()),
                );
                if !editing_here && (self.attachment.is_some() || self.attachment_loading > 0) {
                    self.attachment_tray(ui, state.can_send(channel), upload_limit);
                }
                // Tall drafts stack the actions in bottom-aligned columns so the text keeps the
                // width. Last pass's visible draft height decides.
                let stack_id = composer_id.with("stacked-actions");
                let (stacked, draft_height) = ctx.data(|d| d.get_temp::<(bool, f32)>(stack_id)).unwrap_or_default();
                let column = |ui: &mut egui::Ui, add: &mut dyn FnMut(&mut egui::Ui)| {
                    if stacked {
                        ui.allocate_ui_with_layout(
                            egui::vec2(28.0, draft_height),
                            egui::Layout::bottom_up(egui::Align::Center),
                            |ui| {
                                ui.spacing_mut().item_spacing.y = 4.0;
                                add(ui);
                            },
                        );
                    } else {
                        add(ui);
                    }
                };
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    column(ui, &mut |ui| {
                    // An active application command shows its app in place of the attach button.
                    let attach = if !editing_here && self.slash_commands.composer_badge(ui, state, &mut self.avatars) {
                        None
                    } else {
                        Some(ui
                            .add_enabled_ui(can_attach || can_create_poll, |ui| {
                                icons::button(ui, icons::Icon::Attach, 28.0, &crate::i18n::translate("lib-ime-updates-text-attach-files"))
                            })
                            .inner
                            .on_hover_text(crate::i18n::translate("lib-ime-updates-text-choose-drop-or-paste-files-ctrl-cmd-option-v-up")))
                    };
                    if !editing_here {
                        self.extensions.composer_menu(ui, state);
                    }
                    if let Some(attach) = attach {
                        self.attachment_control(
                            &attach,
                            state,
                            channel,
                            can_attach,
                            can_create_poll,
                        );
                    }
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        let mut actions = None;
                        column(ui, &mut |ui| {
                        let send_button = ui
                            .add_enabled_ui(can_send, |ui| {
                                icons::button(
                                    ui,
                                    icons::Icon::Send,
                                    28.0,
                                    &crate::i18n::translate_if_key(if editing_here { "lib-ime-updates-text-save-edit" } else if application_command { "lib-ime-updates-text-send-command" } else { "lib-ime-updates-text-send-message" }),
                                )
                            })
                            .inner;
                        let send = enter || send_button.clicked();
                        if count_before + 200 >= max_content {
                            ui.label(
                                RichText::new(format!("{}", max_content.saturating_sub(count_before)))
                                    .size(11.0)
                                    .color(if count_before >= max_content { colors.danger } else { colors.muted }),
                            );
                        }
                        let pick = ui
                            .add_enabled_ui(!application_command && !self.ime_active && !ime_this_frame, |ui| {
                                self.emoji_picker.hide_nitro_emojis = self.hide_nitro_emojis;
                                self.emoji_picker
                                    .show(ui, state, channel, &mut self.avatars, commands)
                            })
                            .inner;
                        // A chosen GIF is its own message; the typed draft stays untouched.
                        if self.emoji_picker.is_open() {
                            self.reaction_picker.dismiss(state, commands);
                        }
                        let pick = match pick {
                            Some(emoji_picker::Pick::Insert(text)) => {
                                self.reaction_picker.record(&text);
                                Some(text)
                            },
                            Some(emoji_picker::Pick::React(_, _) | emoji_picker::Pick::Choose(_)) => None,
                            Some(emoji_picker::Pick::Sticker(sticker)) => {
                                if editing_here {
                                    state.status = "Finish or cancel the edit before sending a sticker.";
                                    None
                                } else if vencord_mods::should_paste_sticker_link(self.sticker_paste.into()) {
                                    Some(format!("https://media.discordapp.net/stickers/{}.png ", sticker.id.0))
                                } else if self.upload_busy {
                                    state.status = "Wait for the upload before sending a sticker.";
                                    None
                                } else {
                                    if let Some(command) = state.prepare_sticker_send(&sticker) {
                                        self.timeline.follow_latest(state);
                                        commands.push(command);
                                    }
                                    None
                                }
                            },
                            Some(emoji_picker::Pick::Send(url)) => {
                                if editing_here {
                                    state.status = "Finish or cancel the edit before sending a GIF.";
                                    None
                                } else if vencord_mods::should_paste_gif_link(self.gif_paste.into()) {
                                    Some(format!("{url} "))
                                } else if self.upload_busy || !state.can_send(channel) {
                                    state.status = "Sending is unavailable with the current connection or permissions";
                                    None
                                } else {
                                    let saved = state.drafts.insert(channel, url);
                                    let command = state.prepare_send();
                                    match saved {
                                        Some(saved) => {
                                            state.drafts.insert(channel, saved);
                                        }
                                        None => {
                                            state.drafts.remove(&channel);
                                        }
                                    }
                                    if let Some(command) = command {
                                        self.timeline.follow_latest(state);
                                        commands.push(command);
                                    }
                                    None
                                }
                            }
                            None => None,
                        };
                        actions = Some((send, pick));
                        });
                        let (send, pick) = actions.expect("composer actions ran");
                        let edit = ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            ui.vertical(|ui| {
                                ui.set_width(ui.available_width());
                        if application_command {
                            return ui.scope(|ui| {
                                ui.add_enabled_ui(keyboard_enabled, |ui| {
                                    self.slash_commands.composer(ui, state, channel, self.keybinds.chord(model::KeybindAction::SendMessage));
                                });
                                if self.slash_commands.active.is_none() {
                                    ctx.memory_mut(|memory| memory.request_focus(composer_id));
                                }
                                self.slash_commands.show(ui, composer_anchor, state, channel, &mut self.avatars);
                            }).response;
                        }
                        let composer_escape = keyboard_enabled
                            && !self.ime_active
                            && !ime_this_frame
                            && ctx.memory(|m| {
                                m.has_focus(composer_id) || m.had_focus_last_frame(composer_id)
                            });
                        cancel_edit |= editing_here
                            && composer_escape
                            && ctx.input_mut(|i| {
                                i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)
                            });
                        if !editing_here
                            && state.reply.is_some()
                            && composer_escape
                            && ctx.input_mut(|i| {
                                i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)
                            })
                        {
                            state.reply = None;
                        }
                        let remaining = if editing_here { max_content * 4 } else { MAX_DRAFT_BYTES.saturating_sub(state.draft_bytes()) };
                        // Temporarily own the buffer so suggestions can borrow the current
                        // permission state without cloning the draft or server catalogs.
                        let restore_empty_draft = self.draft_restore_pending && state.drafts.contains_key(&channel);
                        let mut new_draft = if editing_here { String::new() } else {
                            state.drafts.remove(&channel).unwrap_or_default()
                        };
                        let draft = if let Some((_, _, content)) = &mut editing {
                            content
                        } else {
                            &mut new_draft
                        };
						let mut mention_changed = false;
						match self.apply_pending_mention(ctx, composer_id, draft, remaining, editing_here) {
							None => {}
							Some(MentionWrite::Inserted) => mention_changed = true,
							Some(MentionWrite::DidNotFit) => {
								state.status = "Mention will not fit. Shorten this message or free draft space.";
							}
						}
						if let Some(pick) = pick {
                            let mut edit_state =
                                egui::text_edit::TextEditState::load(ctx, composer_id).unwrap_or_default();
                            let range = edit_state.cursor.char_range();
                            if let Some(cursor) = emoji_picker::insert(draft, &pick, range, remaining, editing_here) {
                                edit_state
                                    .cursor
                                    .set_char_range(Some(egui::text::CCursorRange::one(
                                        egui::text::CCursor::new(cursor),
                                    )));
                                edit_state.store(ctx, composer_id);
                                mention_changed = true;
                            } else {
                                state.status =
                                    "Emoji will not fit. Shorten this message or free draft space.";
                            }
                        }
                        if let Some(pick) = slash_pick
                            && let Some(cursor) = self.slash_commands.accept(pick, draft, remaining) {
                            let mut edit_state = egui::text_edit::TextEditState::load(ctx, composer_id).unwrap_or_default();
                            edit_state.cursor.set_char_range(Some(egui::text::CCursorRange::one(egui::text::CCursor::new(cursor))));
                            edit_state.store(ctx, composer_id);
                            mention_changed = true;
                        }
                        if let Some(pick) = mention_pick
                            && let Some(cursor) = mentions::insert(draft, pick, editing_here)
                        {
                            let mut edit_state =
                                egui::text_edit::TextEditState::load(ctx, composer_id).unwrap_or_default();
                            edit_state
                                .cursor
                                .set_char_range(Some(egui::text::CCursorRange::one(
                                    egui::text::CCursor::new(cursor),
                                )));
                            edit_state.store(ctx, composer_id);
                            mention_changed = true;
                        }
						if mention_enabled
							&& let Some(cursor) = cursor
							&& let Some(cursor) =
								emoji_picker::complete_shortcode(draft, cursor, remaining, editing_here)
						{
							let mut edit_state = egui::text_edit::TextEditState::load(ctx, composer_id)
								.unwrap_or_default();
							edit_state.cursor.set_char_range(Some(egui::text::CCursorRange::one(
								egui::text::CCursor::new(cursor),
							)));
							edit_state.store(ctx, composer_id);
							mention_changed = true;
						}
                        if keyboard_enabled
                            && !self.ime_active
                            && !ime_this_frame
                            && ctx.memory(|m| m.has_focus(composer_id))
							&& let Some(style) = formatting::Style::consume(ctx, &self.keybinds)
                        {
                            let mut edit_state =
                                egui::text_edit::TextEditState::load(ctx, composer_id).unwrap_or_default();
                            let range = edit_state.cursor.char_range();
                            if let Some(range) = formatting::apply(draft, style, range, remaining, editing_here) {
                                edit_state.cursor.set_char_range(Some(range));
                                edit_state.store(ctx, composer_id);
                                mention_changed = true;
                            } else {
                                state.status = "Formatting will not fit. Shorten this message or free draft space.";
                            }
                        }
                        let rich_layout = &mut self.composer_layout;
                        if !self.ime_active
                            && !ime_this_frame
                            && ctx.input(|i| {
                                i.key_pressed(egui::Key::Backspace) || i.key_pressed(egui::Key::Delete)
                            })
                        {
                            rich_layout.galley(
                                ui,
                                draft,
                                ui.available_width(),
                                &mention_users,
                                mentions::known_roles(state, channel),
                                &state.channels,
                                mass_mentions,
                                &mut self.avatars,
                                demo,
                            );
                            rich_layout.select_deleted_inline(ctx, composer_id);
                        }
                        let mut output = egui::ScrollArea::vertical()
                            .id_salt((composer_id, channel, editing_key))
                            .max_height(ui.ctx().viewport_rect().height() * 0.5)
                            .min_scrolled_height(ui.ctx().viewport_rect().height() * 0.5)
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                let mut layouter = |ui: &egui::Ui, buffer: &dyn egui::TextBuffer, width: f32| {
                                    rich_layout.galley(
                                        ui,
                                        buffer.as_str(),
                                        width,
                                        &mention_users,
                                        mentions::known_roles(state, channel),
                                        &state.channels,
                                        mass_mentions,
                                        &mut self.avatars,
                                        demo,
                                    )
                                };
                                // Multiline edits wrap their hint; a pre-laid galley keeps a
                                // long channel name on one elided line.
                                let hint = if draft.is_empty() {
                                    let mut job = egui::text::LayoutJob::simple_singleline(
                                        placeholder.clone(),
                                        egui::TextStyle::Body.resolve(ui.style()),
                                        ui.visuals().weak_text_color(),
                                    );
                                    job.wrap = egui::text::TextWrapping::truncate_at_width(ui.available_width());
                                    egui::WidgetText::from(ui.painter().layout_job(job))
                                } else {
                                    egui::WidgetText::default()
                                };
                                let output = TextEdit::multiline(draft)
                                    .interactive(keyboard_enabled)
                                    .layouter(&mut layouter)
                                    .id(composer_id)
                                    .event_filter(egui::EventFilter {
                                        horizontal_arrows: true, vertical_arrows: true, escape: editing_here,
                                        ..Default::default()
                                    })
                                    .char_limit(max_content + if editing_here { 0 } else { model::message_options::PREFIX_ALLOWANCE })
                                    .desired_rows(1)
                                    .desired_width(f32::INFINITY)
                                    // Horizontal layouts reserve the interaction height, including around icons.
                                    .min_size(egui::vec2(0.0, ui.spacing().interact_size.y))
                                    .align(egui::Align2::LEFT_CENTER)
                                    .frame(egui::Frame::NONE)
                                    .hint_text(hint)
                                    .show(ui);
                                rich_layout.paint(ui, &output);
                                output
                            }).inner;
                        if !self.ime_active && !ime_this_frame {
                            rich_layout.snap_cursor(&mut output, ctx);
                        }
                        if mention_changed || (mention_enabled && suggestion_pointer) {
                            output.response.request_focus();
                        }
                        let mention_cursor = output
                            .cursor_range
                            .filter(|r| r.is_empty())
                            .map(|r| r.primary.index.0)
                            .or(cursor.filter(|_| suggestion_pointer))
                            .filter(|_| mention_enabled);
                        self.mention_menu
                            .refresh(state, channel, draft, mention_cursor, &mention_users);
                        if let Some(pick) = self.mention_menu.show(ui, composer_anchor, &mut self.avatars, demo)
                            && let Some(cursor) = mentions::insert(draft, pick, editing_here)
                        {
                            output
                                .state
                                .cursor
                                .set_char_range(Some(egui::text::CCursorRange::one(
                                    egui::text::CCursor::new(cursor),
                                )));
                            output.state.clone().store(ctx, composer_id);
                            output.response.request_focus();
                            mention_changed = true;
                        }
                        #[cfg(not(feature = "demo"))]
                        let slash_preview = false;
                        #[cfg(feature = "demo")]
                        let slash_preview = state.demo && self.preview_slash_commands;
                        self.slash_commands.refresh(state, channel, draft,
                            !editing_here && keyboard_enabled && !self.ime_active && !ime_this_frame
                                && (output.response.has_focus() || suggestion_pointer || self.slash_commands.active.is_some() || slash_preview));
                        if let Some(pick) = self.slash_commands.show(ui, composer_anchor, state, channel, &mut self.avatars)
                            && let Some(cursor) = self.slash_commands.accept(pick, draft, remaining) {
                            output.state.cursor.set_char_range(Some(egui::text::CCursorRange::one(egui::text::CCursor::new(cursor))));
                            output.state.clone().store(ctx, composer_id);
                            output.response.request_focus();
                            mention_changed = true;
                        }
                        let edit = output.response;
                        let cleared = draft.is_empty();
                        if edit.changed() || mention_changed {
                            if editing_here && let Some((_, _, modified)) = &mut self.edit_modified {
                                *modified = true;
                            }
                            if editing_here {
                                self.edit_sent = None;
                            } else if cleared {
                                self.clear_draft(state, channel);
                            } else {
                                self.draft_changes.push(channel);
                            }
                        }
                        self.mention_lookup.text = self.mention_menu.member_query().to_owned();
                        self.mention_lookup.sync(ctx, state, channel, 0, commands);
                        if !editing_here && (!new_draft.is_empty() || restore_empty_draft) {
                            state.drafts.insert(channel, new_draft);
                        }
                        edit.response
                            }).inner
                        }).inner;
                        // Stack once three buttons fit beside the draft; unstack only at one line,
                        // so the width gained by stacking cannot flip the layout back and forth.
                        // The text edit reports its full content height; the scroll area shows at most half the viewport.
                        let height = edit.rect.height().min(ctx.viewport_rect().height() * 0.5);
                        let stacked = if height >= 3.0 * 28.0 + 8.0 {
                            true
                        } else if height <= ui.spacing().interact_size.y + 1.0 {
                            false
                        } else {
                            stacked
                        };
                        ctx.data_mut(|d| d.insert_temp(stack_id, (stacked, height)));
                        if std::mem::take(&mut self.slash_commands.retry)
                            && let Some(command) = state.request_application_commands(channel, true) {
                            commands.push(command);
                        }
                        let slash_run = std::mem::take(&mut self.slash_commands.run)
                            && keyboard_enabled && !self.ime_active && !ime_this_frame
                            && self.slash_commands.can_submit(state, channel);
                        if (send || slash_run) && !cancel_edit {
                            if let Some((edit_channel, message, content)) = &editing {
                                if state.freshness == Freshness::Fresh
                                    && let Some(command) = state.prepare_edit(*edit_channel, *message,
                                        if self.convert_emoticons { emoticons::convert(content) } else { content.clone() })
                                {
                                    // messageLogger keeps what the message said before this edit,
                                    // which is the only trace left once the edit replaces it.
                                    self.timeline.log_message_edit(*message, content.as_str());
                                    if let Command::Edit { content: submitted, .. } = &command {
                                        self.edit_sent = Some(SubmittedEdit {
                                            channel: *edit_channel,
                                            message: *message,
                                            draft: content.clone(),
                                            content: submitted.clone(),
                                        });
                                    }
                                    commands.push(command);
                                } else {
                                    state.status = "Edit kept. Wait for your current message and connection, and enter nonempty text.";
                                }
                            } else if self.send_application_command(state, channel, commands)
                                || self.handle_builtin_slash(state, channel, ctx, commands) {
                            } else if oversized {
                                self.toasts.push(design::Level::Error, oversized_text(upload_limit));
                            } else if !self.upload_busy && !(state.demo && self.attachment.is_some()) {
                                self.submit_composer(state, ctx, commands);
                            }
                            if !application_command { edit.request_focus(); }
                            if application_command && self.slash_commands.active.is_none() {
                                ctx.memory_mut(|memory| memory.request_focus(composer_id));
                            }
                        }
                    });
                });
                if let Some((edit_channel, message)) = editing_key {
                    if state.freshness != Freshness::Fresh || !state.can_edit(edit_channel, message) { ui.weak(crate::i18n::translate("lib-ime-updates-text-editing-this-message-is-unavailable-your-text-is-kept-until")); }
                } else if !state.can_send(channel) && !application_command {
                    ui.weak(crate::i18n::translate("lib-ime-updates-text-sending-messages-is-unavailable-in-this-conversation-your-draft-is"));
                } else if self.attachment.is_some() && !state.can_attach(channel) {
                    ui.weak(crate::i18n::translate("lib-ime-updates-text-attaching-files-is-unavailable-here-remove-the-attachment-to-send"));
                }
            });
		if editing_here {
			self.editing = if cancel_edit { None } else { editing };
			if cancel_edit {
				self.edit_sent = None;
			}
		}
		if self.edit_sent.as_ref().is_some_and(|submitted| {
			self.editing
				.as_ref()
				.is_some_and(|(channel, message, draft)| {
					*channel == submitted.channel
						&& *message == submitted.message
						&& *draft == submitted.draft
				}) && !state
				.message_actions
				.edit_pending(submitted.channel, submitted.message)
				&& state
					.timeline
					.get(submitted.message)
					.is_some_and(|message| {
						message.channel == submitted.channel && message.content == submitted.content
					})
		}) {
			self.editing = None;
			self.edit_sent = None;
		}
	}
	/// Selected-file cards above the composer input, in the style of Discord's upload tray.
	fn attachment_tray(&mut self, ui: &mut egui::Ui, can_host: bool, upload_limit: u64) {
		let colors = design::palette(ui);
		let textures = self.attachment_textures(ui.ctx());
		ui.add_space(4.0);
		let files = self.selected_files();
		// Public hosting is only offered for files Discord would refuse.
		if files.iter().any(|(_, bytes)| *bytes > upload_limit) {
			design::notice(ui, design::Level::Error, &oversized_text(upload_limit));
			ui.add_space(6.0);
		}
		egui::ScrollArea::horizontal()
			.id_salt("pending-attachments")
			.show(ui, |ui| {
				ui.horizontal(|ui| {
					ui.spacing_mut().item_spacing.x = 12.0;
					for (index, (filename, bytes)) in files.iter().enumerate() {
						ui.push_id(index, |ui| {
							ui.vertical(|ui| {
								if ui
									.scope(|ui| {
										attachments::pending_card(
											ui,
											filename,
											*bytes,
											textures.get(index).and_then(Option::as_ref),
											!self.upload_busy,
										)
									})
									.inner
								{
									self.remove_attachment_index = Some(index);
								}
								if *bytes > upload_limit
									&& ui
										.add_enabled_ui(!self.upload_busy && can_host, |ui| {
											design::button(
												ui,
												"public-upload-host-file",
												design::ButtonKind::Neutral,
											)
										})
										.inner
										.clicked()
								{
									self.host_attachment_requested = Some(index);
								}
							});
						});
					}
					for index in 0..self.attachment_loading.min(10) {
						ui.push_id(("loading", index), attachments::loading_card);
					}
				});
			});
		ui.add_space(8.0);
		let line = ui.max_rect().x_range();
		let y = ui.cursor().top();
		ui.painter()
			.hline(line, y, egui::Stroke::new(1.0, colors.border));
		ui.add_space(6.0);
	}
	fn shows_title_bar(&self) -> bool {
		!cfg!(target_os = "linux") && !self.hide_title_bar
	}
	fn apply_pending_mention(
		&mut self,
		ctx: &egui::Context,
		composer_id: egui::Id,
		draft: &mut String,
		remaining: usize,
		editing: bool,
	) -> Option<MentionWrite> {
		let user_id = self.pending_mention.take()?;
		if user_id == Id(0) {
			return None;
		}
		let loaded = egui::text_edit::TextEditState::load(ctx, composer_id);
		let had_editor = loaded.is_some();
		let mut edit_state = loaded.unwrap_or_default();
		let range = edit_state
			.cursor
			.char_range()
			.filter(|_| had_editor)
			.or_else(|| {
				Some(egui::text::CCursorRange::one(egui::text::CCursor::new(
					draft.chars().count(),
				)))
			});
		let start = range.map_or(draft.chars().count(), |range| {
			range
				.as_sorted_char_range()
				.start
				.0
				.min(draft.chars().count())
		});
		let glue = start > 0
			&& draft
				.chars()
				.nth(start - 1)
				.is_some_and(|c| !c.is_whitespace());
		let token = mentions::user_mention_token(user_id);
		let token = if glue { format!(" {token}") } else { token };
		let Some(cursor) = emoji_picker::insert(draft, &token, range, remaining, editing) else {
			return Some(MentionWrite::DidNotFit);
		};
		edit_state
			.cursor
			.set_char_range(Some(egui::text::CCursorRange::one(
				egui::text::CCursor::new(cursor),
			)));
		edit_state.store(ctx, composer_id);
		Some(MentionWrite::Inserted)
	}
	fn drain_profile(&mut self, state: &mut State, commands: &mut Vec<Command>) -> bool {
		let mut cleared = false;
		for effect in self.profile.drain_effects() {
			match effect {
				profiles::ProfileEffect::ClearCore => {
					commands.push(state.clear_profile());
					self.profile_link = None;
					cleared = true;
				}
			}
		}
		cleared
	}

	fn sync_profile(
		&mut self,
		state: &mut State,
		commands: &mut Vec<Command>,
		user: &model::User,
		profile_guild: Option<model::Id>,
	) {
		if user.webhook {
			if state.profile.is_some() {
				commands.push(state.clear_profile());
			}
			return;
		}
		if state
			.profile
			.as_ref()
			.is_some_and(|view| view.user == user.id && view.guild == profile_guild)
		{
			return;
		}
		self.profile_link = None;
		#[cfg(any(test, feature = "demo"))]
		if state.demo {
			state.profile = Some(client_core::profile::ProfileView {
				user: user.id,
				guild: profile_guild,
				request: 0,
				loading: false,
				error: None,
				data: Some(
					state
						.own_profile
						.data
						.as_ref()
						.filter(|data| data.user.id == user.id)
						.cloned()
						.unwrap_or_else(|| profiles::synthetic(user, profile_guild)),
				),
			});
		}
		if !state.demo
			&& let Some(command) = state.request_profile(user.id, profile_guild)
		{
			commands.push(command);
		}
	}

	/// Whether an enabled plugin switched `tweak` on.
	pub fn interface_tweak_on(&self, tweak: extensions::InterfaceTweak) -> bool {
		self.interface_tweaks.contains(&tweak)
	}

	/// Replaces the interface tweaks that enabled plugins switched on.
	pub fn set_interface_tweaks(
		&mut self,
		tweaks: std::collections::BTreeSet<extensions::InterfaceTweak>,
	) {
		if *self.interface_tweaks != tweaks {
			self.interface_tweaks = std::sync::Arc::new(tweaks);
		}
	}

	pub fn show(&mut self, ui: &mut egui::Ui, state: &mut State) -> Vec<Command> {
		interface_tweaks::publish(ui.ctx(), &self.interface_tweaks);
		typing::set_animate(!self.no_typing_animation);
		typing::set_tweaks(self.typing_tweaks);
		markdown::set_shiki_codeblocks(self.shiki_codeblocks);
		self.profile.no_profile_themes = self.no_profile_themes;
		self.profile.fake_profile_themes = self.fake_profile_themes;
		self.profile.permissions_viewer = self.permissions_viewer;
		self.profile.view_icons = self.view_icons;
		self.profile.better_role_context = self.better_role_context;
		self.profile.review_db = self.review_db;
		self.profile.mutual_group_dms = self.mutual_group_dms;
		self.profile.usrbg = self.usrbg;
		for picker in [&mut self.emoji_picker, &mut self.reaction_picker] {
			picker.fav_emoji_first = self.fav_emoji_first;
			picker.expression_cloner = self.expression_cloner;
			picker.better_gif_picker = self.better_gif_picker;
			picker.better_gif_alt_text = self.better_gif_alt_text;
			picker.gif_provider_switcher = self.gif_provider_switcher;
			picker.greet_sticker_picker = self.greet_sticker_picker;
		}
		self.search.replace_google_search = self.replace_google_search;
		self.search.full_search_context = self.full_search_context;
		self.search.view_raw = self.view_raw;
		self.server_menu.server_info = self.server_info;
		self.server_menu.show_hidden_things = self.show_hidden_things;
		self.server_menu.view_icons = self.view_icons;
		self.forum.override_forum_defaults = self.override_forum_defaults;
		self.join_server.new_guild_settings = self.new_guild_settings;
		self.server_settings.invites.pause_invites_forever = self.pause_invites_forever;
		self.channel_menu.permission_free_will = self.permission_free_will;
		self.timeline.download.gif_favorites = state
			.gifs
			.favorites
			.iter()
			.map(|gif| gif.url.clone())
			.collect();
		crate::scroll::apply_preferences(ui.ctx(), self.reading_preferences);
		let diagnostics_chord = self
			.keybinds
			.chord(model::KeybindAction::CopyIssueDiagnostics);
		let diagnostics_function_key = diagnostics_chord
			.key
			.strip_prefix('F')
			.and_then(|number| number.parse::<u8>().ok())
			.is_some_and(|number| (1..=35).contains(&number));
		let diagnostics_allowed_in_context = diagnostics_function_key
			|| diagnostics_chord.modifiers
				& (model::keybinds::PRIMARY | model::keybinds::CTRL | model::keybinds::ALT)
				!= 0 || (!ui.ctx().egui_wants_keyboard_input()
			&& !ui.input(|input| {
				input
					.events
					.iter()
					.any(|event| matches!(event, egui::Event::Text(_) | egui::Event::Paste(_)))
			}));
		if self.keybind_capture.is_none()
			&& !self.ime_active
			&& diagnostics_allowed_in_context
			&& ui.input(|input| {
				input.focused
					&& !input
						.events
						.iter()
						.any(|event| matches!(event, egui::Event::Ime(_)))
			}) && ui.input_mut(|input| {
			crate::keybinds::pressed_exact(
				input,
				self.keybinds
					.chord(model::KeybindAction::CopyIssueDiagnostics),
			)
		}) {
			self.copy_diagnostic_info(ui.ctx());
		}
		crate::i18n::set_current(self.language);
		let language = self.language;
		if let Some(status) = state.take_user_action_status() {
			self.toasts.push(design::Level::Error, status);
		}
		let mention_waiting = self.pending_mention.is_some();
		let composer_open = self.editing.is_some()
			|| state.selected.is_some_and(|id| {
				state
					.channel(id)
					.is_some_and(|channel| channel.supports_text())
			});
		if mention_waiting && !composer_open {
			self.pending_mention = None;
			state.status = "This view has no message box, so the mention was not added.";
		}
		if self.editing.is_none()
			&& let Some(index) = state
				.message_actions
				.failed_edits
				.iter()
				.position(|(channel, _, _)| Some(*channel) == state.selected)
		{
			let (channel, message, content) = state.message_actions.failed_edits.remove(index);
			self.editing = Some((channel, message, content));
			self.edit_modified = Some((channel, message, true));
			self.edit_sent = None;
		}

		if self
			.pending_upload
			.as_ref()
			.is_some_and(|upload| !state.pending.iter().any(|p| p.nonce == upload.nonce))
		{
			self.pending_upload = None;
		}
		self.timeline.audio.seen = false;
		self.timeline.video.seen = false;
		let side = self.drain_side_press();
		let mut commands = Vec::new();
		// A server joined from an invite opens as soon as the Gateway delivers it.
		commands.extend(state.navigate_after_join());
		if let Some(action) = self.poll_creator.show(ui.ctx(), state, &mut self.avatars)
			&& let Some(command) = state.prepare_poll(None, action)
		{
			commands.push(command);
		}
		// Bound side buttons run their binding instead of history navigation.
		let back = side.back && !self.button_claimed(egui::PointerButton::Extra1);
		let forward = side.forward && !self.button_claimed(egui::PointerButton::Extra2);
		if back || forward {
			self.navigate_history(state, &mut commands, back);
		}
		// Fullscreen media owns the whole client surface, including during native resizing.
		if self.show_fullscreen_voice(ui.ctx(), state) {
			ui.painter()
				.rect_filled(ui.max_rect(), 0, egui::Color32::BLACK);
			return commands;
		}
		if self.timeline.show_fullscreen_video(ui.ctx(), state) {
			ui.painter()
				.rect_filled(ui.max_rect(), 0, egui::Color32::BLACK);
			return commands;
		}
		self.profile.disarm();
		ui.ctx().data_mut(|data| {
			data.remove::<egui::Rect>(profiles::profile_opener_id());
		});
		let ctx = ui.ctx().clone();
		user_menu::set_voice_available(&ctx, self.voice_available);
		self.extensions.reset_theme_shortcut(&ctx);
		if self.extensions.has_result() {
			self.settings.open = false;
		}
		if let Some(effect) = self.extensions.show_result(
			&ctx,
			state,
			&mut self.draft_changes,
			self.editing.is_some(),
			&mut self.avatars,
			(self.game_activity_status, self.share_game_activity),
		) && let Err(error) = self.apply_extension_effect(&ctx, state, effect, &mut commands)
		{
			self.extensions.report_error(error);
		}
		self.keybinds_shortcut(&ctx);
		self.theme_preview_navigation(ui);
		let settings_open =
			self.settings.open || self.server_settings.is_open() || self.channel_menu.is_open();
		self.extensions.begin_theme_editor_frame();
		if self.settings.open {
			self.show_settings(&ctx, state, &mut commands);
			if self.extensions.previewing_theme() {
				self.settings.open = false;
			}
			ui.disable();
		}
		if self.server_settings.is_open() {
			self.extensions.stop_theme_preview(&ctx);
			if self.profile.open_user().is_some()
				&& ctx
					.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
			{
				self.profile.close();
			}
			self.server_settings.show(
				&ctx,
				state,
				&mut self.avatars,
				&mut self.profile,
				&mut commands,
			);
			if self.profile.open_user().is_some() {
				ctx.set_sublayer(
					egui::LayerId::new(
						egui::Order::Foreground,
						egui::Id::unique("server-settings"),
					),
					egui::LayerId::new(
						egui::Order::Foreground,
						egui::Id::unique("user-profile-popout"),
					),
				);
			}
			if let Some(action) = self.server_settings.admin.user_action.take() {
				self.user_action = Some(action);
			}
			if let Some(channel) = self.server_settings.admin.message.take()
				&& self.server_settings.navigate_away(state)
				&& let Some(command) = state.select(channel)
			{
				commands.push(command);
			}
			ui.disable();
		}
		// Foreground confirmation handles Escape before background search/archive shortcuts.
		self.confirm_friend_removal(&ctx, state, &mut commands);
		if let Some(link) = self
			.timeline
			.opening
			.as_deref()
			.and_then(markdown::discord_chat_link)
		{
			self.timeline.opening = None;
			match state.open_chat_link(link.guild, link.channel, link.message) {
				Ok(Some(command)) => commands.push(command),
				Ok(None) => {}
				Err(message) => state.status = message,
			}
		}
		let confirm_external_links = self.external_link_confirmation_required();
		markdown::confirm_external_link_with_native(
			&ctx,
			&mut self.timeline.browser_opening,
			confirm_external_links,
			self.open_in_app,
		);
		markdown::confirm_external_link_with_native(
			&ctx,
			&mut self.timeline.opening,
			confirm_external_links,
			self.open_in_app,
		);
		let colors = crate::design::palette(ui);
		let background = crate::design::window_palette(ui);
		if !settings_open
			&& !self.switcher.is_open()
			&& !self.ime_active
			&& ctx.input(|input| {
				input.focused
					&& !input
						.events
						.iter()
						.any(|event| matches!(event, egui::Event::Ime(_)))
			}) && ctx.input_mut(|input| {
			crate::keybinds::pressed(
				input,
				self.keybinds
					.chord(model::KeybindAction::SwitchConversation),
			)
		}) {
			self.switcher.open(&ctx);
		}
		self.switcher_frame = self.switcher.is_open();
		let direct_origin = (state.selected, state.request);
		if let Some(command) = state.select_opened_dm() {
			commands.push(command);
		}
		if self.restore_last_channel(state, &mut commands) {
			self.focus_switched_composer = false;
		}
		self.finish_user_direct(state, direct_origin, &mut commands);
		self.finish_slash_direct(state);
		if let Some(target) = self.switcher.show(&ctx, state, &mut self.avatars) {
			match target {
				switcher::Target::Channel(channel) => {
					if state.selected != Some(channel)
						&& let Some(command) = state.select(channel)
					{
						commands.push(command);
					}
					self.focus_switched_composer = state.selected == Some(channel)
						&& state
							.channel(channel)
							.is_some_and(|known| known.supports_text());
				}
				switcher::Target::Friend(user) => {
					if let Some(command) = state.open_friend_dm(user) {
						commands.push(command);
					}
				}
			}
		}
		if self.navigation_channel != state.selected {
			self.focus_switched_composer = state.selected.is_some();
			self.navigation_channel = state.selected;
			self.guild = state
				.selected
				.and_then(|id| state.channel(id))
				.and_then(|channel| channel.guild);
		}
		let title = self
			.guild
			.and_then(|id| state.guild(id))
			.map_or_else(|| language.text("direct-messages"), |g| g.name.clone());
		if self.shows_title_bar() {
			self.title_bar(ui, state, &mut commands, &title);
		}
		// Server rail and channel list share one resizable column so the account card can
		// span both, like Discord's bottom-left user pill.
		let rail = notifications::RAIL_WIDTH;
		let sidebar_max = self.prepare_reading_sidebar(ui, "navigation", rail);
		// See-through chrome paints each section once; a shared column coat would stack under
		// the rail and account strip and make them denser than the title bar.
		let layered = design::layered_sections(ui);
		let navigation = egui::Panel::left("navigation")
			.resizable(true)
			.show_separator_line(!design::has_window_background(ui))
			.default_size(rail + f32::from(self.reading_preferences.sidebar_width).min(sidebar_max))
			.size_range(rail + 190.0..=rail + sidebar_max)
			.frame(
				egui::Frame::new()
					.fill(if layered {
						egui::Color32::TRANSPARENT
					} else {
						background.base
					})
					.inner_margin(0),
			)
			.show(ui, |ui| {
				egui::Panel::bottom("account-footer")
					.show_separator_line(false)
					.frame(
						egui::Frame::new()
							// Over a window image the card's strip continues the channel list;
							// over desktop transparency it is the rail's material, like the title bar.
							.fill(if design::has_window_background(ui) {
								design::section_surface(
									ui,
									background.sidebar,
									design::ImageSection::ChannelList,
								)
							} else if layered {
								design::section_surface(
									ui,
									background.base,
									design::ImageSection::ServerList,
								)
							} else {
								egui::Color32::TRANSPARENT
							})
							.inner_margin(egui::Margin {
								left: 8,
								right: 8,
								top: 8,
								bottom: 8,
							}),
					)
					.show(ui, |ui| self.account_card(ui, state, &mut commands));
				self.notification_rail(ui, state, &mut commands);
				// The lists sit on their own rounded surface beside the rail, above the card.
				let lists = ui.available_rect_before_wrap();
				// A window image continues the lists into the card strip, so only it stays square.
				let rounded = !design::has_window_background(ui);
				ui.painter().rect_filled(
					lists,
					if rounded {
						egui::CornerRadius {
							nw: 8,
							sw: 8,
							..Default::default()
						}
					} else {
						egui::CornerRadius::ZERO
					},
					design::section_surface(
						ui,
						background.sidebar,
						design::ImageSection::ChannelList,
					),
				);
				if rounded && layered {
					// No column coat sits under the corners, so the rail's material fills the
					// notches and the curve still reads from the title bar into the account strip.
					let notch = design::section_surface(
						ui,
						background.base,
						design::ImageSection::ServerList,
					);
					for (corner, inward) in [
						(lists.left_top(), egui::vec2(1.0, 1.0)),
						(lists.left_bottom(), egui::vec2(1.0, -1.0)),
					] {
						design::paint_corner_notch(ui.painter(), corner, inward, 8.0, notch);
					}
				}
				self.sidebar(ui, state, &title, &mut commands);
			});
		self.record_reading_sidebar(navigation.response.rect.width() - rail);
		if self.channel_preferences_changed {
			self.channel_cache.invalidate();
		}
		// After the sidebar check: remembering a visit does not change the channel list.
		self.sync_last_channels(state);
		self.channel_menu
			.show(&ctx, state, self.guild, &mut self.avatars, &mut commands);
		if let Some((guild, channel)) = self.channel_menu.invite_requested.take() {
			self.server_menu.open_invite(state, guild, channel);
		}
		self.server_menu
			.show(&ctx, state, self.guild, &mut commands, &mut self.avatars);
		if let Some(guild) = self.server_menu.settings_requested.take()
			&& let Some(command) = self.preview_server_settings(state, guild)
		{
			commands.push(command);
		}
		if let Some(guild) = self.server_menu.mark_read_requested.take()
			&& let Some(command) = state.prepare_mark_guild_read(guild)
		{
			commands.push(command);
		}
		let selected_voice = state
			.selected
			.and_then(|id| state.channel(id))
			.is_some_and(|c| c.kind == 2);
		let selected_forum = state.selected.is_some_and(|id| state.is_forum(id));
		if let Some(id) = state.posting.created.take()
			&& let Some(command) = state.select(id)
		{
			commands.push(command);
		}
		let wide_members = ui.available_width() >= 720.0;
		if !settings_open
			&& !self.switcher_frame
			&& !self.ime_active
			&& state.can_search()
			&& ctx.memory(|memory| memory.top_modal_layer().is_none())
			&& !egui::Popup::is_any_open(&ctx)
			&& ctx.input(|input| {
				input.focused
					&& !input.events.iter().any(|event| match event {
						egui::Event::Ime(
							egui::ImeEvent::Preedit { text, .. } | egui::ImeEvent::Commit(text),
						) => !text.is_empty(),
						egui::Event::Ime(egui::ImeEvent::DeleteSurrounding { .. }) => true,
						_ => false,
					})
			}) && ctx.input_mut(|input| {
			crate::keybinds::pressed_exact(
				input,
				self.keybinds
					.chord(model::KeybindAction::SearchConversation),
			)
		}) && let Some(channel) = state.selected
		{
			self.search.focus_conversation(channel, state);
		}
		self.search.sync(&ctx, state, &mut commands);
		let search_open =
			self.search.results_visible(state) && state.selected.is_some() && !selected_voice;
		let show_members = !selected_voice
			&& !search_open
			&& state.selected.is_some()
			&& if wide_members {
				*self.members_preference(state)
			} else {
				self.members_narrow_open
			};
		if search_open {
			self.channel_header(
				ui,
				state,
				selected_voice,
				show_members,
				wide_members,
				true,
				&mut commands,
			);
			let width = if wide_members {
				search::PANE_WIDTH.min(ui.available_width() * 0.45)
			} else {
				(ui.available_width() * 0.6).max(240.0)
			};
			egui::Panel::right("search-pane")
				.resizable(false)
				.show_separator_line(!design::has_window_background(ui))
				.exact_size(width)
				.frame(
					egui::Frame::new()
						.fill(design::section_surface(
							ui,
							background.sidebar,
							design::ImageSection::MemberList,
						))
						.inner_margin(egui::Margin::same(12)),
				)
				.show(ui, |ui| {
					self.search.pane(
						ui,
						state,
						&mut commands,
						&mut self.avatars,
						search::MediaUi {
							download: &mut self.timeline.download,
							audio: &mut self.timeline.audio,
							video: &mut self.timeline.video,
						},
						&mut self.profile,
					);
				});
		}
		if show_members {
			if state
				.members
				.as_ref()
				.is_none_or(|list| Some(list.channel) != state.selected)
				&& let Some(command) = state.request_members()
			{
				commands.push(command);
			}
			if wide_members {
				egui::Panel::right("people-pane")
					.resizable(false)
					.show_separator_line(!design::has_window_background(ui))
					.exact_size(240.0)
					.frame(
						egui::Frame::new()
							.fill(design::section_surface(
								ui,
								background.sidebar,
								design::ImageSection::MemberList,
							))
							.inner_margin(egui::Margin {
								left: 8,
								right: 8,
								top: 8,
								bottom: 8,
							}),
					)
					.show(ui, |ui| {
						self.member_rows(ui, state, &mut commands);
					});
			} else {
				let response = dialog::Dialog::new("members-narrow", language.text("members"))
					.subtitle(language.text("members-description"))
					.width(360.0)
					.show(&ctx, |d| {
						let max = (d.available_height() - 180.0).clamp(120.0, 620.0);
						d.content(|ui| {
							ui.set_max_height(max);
							self.member_rows(ui, state, &mut commands);
						});
					});
				if response.close {
					self.members_narrow_open = false;
				}
			}
		} else if state.members.is_some() {
			commands.push(state.close_members());
		}
		self.reaction_picker.sync(state, state.selected);
		egui::CentralPanel::default()
			.frame(
				egui::Frame::new()
					.fill(if design::has_section_background(ui) {
						egui::Color32::TRANSPARENT
					} else {
						background.chat
					})
					.inner_margin(0),
			)
			.show(ui, |ui| {
				let message_surface =
					design::section_surface(ui, background.chat, design::ImageSection::MessageList);
				if design::has_section_background(ui)
					&& (state.selected.is_none() || selected_voice || selected_forum)
				{
					ui.painter().rect_filled(ui.max_rect(), 0, message_surface);
				}
				let warnings = state.startup_warnings;
				if !warnings.presence {
					self.friends.presence_warning_dismissed = None;
				}
				let unavailable: Vec<_> = [
					(warnings.read_state, "read status"),
					(warnings.notifications, "notification settings"),
					(warnings.sessions, "session status"),
					(warnings.emojis, "some server emoji"),
					(warnings.stickers, "some server stickers"),
					(warnings.entries, "some malformed channels, DMs or contacts"),
				]
				.into_iter()
				.filter_map(|(unavailable, label)| unavailable.then_some(label))
				.collect();
				if !unavailable.is_empty() {
					egui::Frame::new()
						.inner_margin(egui::Margin::symmetric(16, 6))
						.show(ui, |ui| {
							ui.colored_label(
								colors.warning,
								format!(
									"Connected with some data unavailable: {}. Reconnect to retry.",
									unavailable.join(", ")
								),
							);
						});
				}
				if state.selected.is_none() && self.guild.is_none() {
					self.call_bar(ui, state, &mut commands, None);
					self.timeline.download.show_status(ui);
					self.friends_page(ui, state, &mut commands);
					return;
				}
				// In a DM call the header moves onto the call stage, shown while hovered.
				let header_in_call = !search_open && self.dm_call_stage(state).is_some();
				if !search_open && !header_in_call {
					self.channel_header(
						ui,
						state,
						selected_voice,
						show_members,
						wide_members,
						false,
						&mut commands,
					);
				}
				let message_fill = (design::has_section_background(ui)
					&& state.selected.is_some()
					&& !selected_voice
					&& !selected_forum)
					.then(|| {
						(
							ui.painter().add(egui::Shape::Noop),
							ui.available_rect_before_wrap().top(),
						)
					});
				self.call_bar(
					ui,
					state,
					&mut commands,
					header_in_call.then_some((selected_voice, show_members, wide_members)),
				);
				self.timeline.download.show_status(ui);
				let Some(channel) = state.selected else {
					ui.add_space((ui.available_height() * 0.32).max(24.0));
					ui.vertical_centered(|ui| {
						ui.label(
							design::semibold(ui, language.text("no-conversation-selected"), 20.0)
								.color(colors.text_strong),
						);
						ui.add_space(8.0);
						ui.label(
							RichText::new(language.text("select-conversation")).color(colors.muted),
						);
					});
					return;
				};
				if selected_voice {
					if !self.voice_chat_open {
						self.voice_channel(ui, state, channel, &mut commands);
						return;
					}
					// Keep the existing conversation renderer beside the stage. On narrow
					// windows chat takes the body; Hide chat returns to the full stage.
					if ui.available_width() >= 720.0 {
						let chat_width = (ui.available_width() * 0.4).clamp(320.0, 440.0);
						egui::Panel::left("voice-stage")
							.exact_size(ui.available_width() - chat_width)
							.resizable(false)
							.frame(egui::Frame::NONE)
							.show(ui, |ui| {
								self.voice_channel(ui, state, channel, &mut commands);
							});
					}
				}
				if selected_forum {
					// A post's first message uses the same upload tray as the composer.
					let textures = self.attachment_textures(ui.ctx());
					let files = self.selected_files();
					let view = shortcuts::ShortcutView::new(
						&self.channel_preferences,
						self.shortcuts_available(state),
					);
					let mut staged = forum::Staged {
						files: &files,
						textures: &textures,
						choose: &mut self.attach_requested,
						remove: &mut self.remove_attachment_index,
						clear: &mut self.remove_attachment_requested,
						busy: self.upload_busy,
					};
					self.forum.show(
						ui,
						state,
						channel,
						&mut commands,
						(&mut self.scroll, &mut staged, &mut self.avatars),
						(&mut self.channel_menu, view),
					);
					return;
				}
				egui::Panel::bottom("composer")
					.show_separator_line(false)
					.frame(
						egui::Frame::new()
							// The central panel already paints the chat surface; a second
							// coat would band a darker strip under a see-through timeline.
							.fill(if design::has_section_background(ui) {
								design::section_surface(
									ui,
									background.chat,
									design::ImageSection::Composer,
								)
							} else {
								egui::Color32::TRANSPARENT
							})
							// The bottom inset matches the account card's, so the input and the
							// account pill sit on one line across the window.
							.inner_margin(egui::Margin {
								left: 16,
								right: 16,
								top: 2,
								bottom: 8,
							}),
					)
					.show(ui, |ui| {
						if state.message_request(channel) {
							self.message_request_bar(ui, state, channel);
						}
						self.composer(ui, state, channel, &ctx, &mut commands);
					});
				if let Some((shape, top)) = message_fill {
					let remaining = ui.available_rect_before_wrap();
					ui.painter().set(
						shape,
						egui::Shape::rect_filled(
							egui::Rect::from_min_max(
								egui::pos2(remaining.left(), top),
								remaining.right_bottom(),
							),
							0.0,
							message_surface,
						),
					);
				}
				let notices: Vec<String> = [
					match state.freshness {
						Freshness::Fresh | Freshness::Loading => None,
						Freshness::Stale => Some("Cached history · awaiting sync"),
						Freshness::Unavailable => Some("Conversation unavailable"),
					}
					.map(str::to_owned),
					state.read_state.status(channel).map(str::to_owned),
					(state.archived_thread.is_some() && state.archived_thread == state.selected)
						.then(|| "Opened from archive".to_owned()),
				]
				.into_iter()
				.flatten()
				.collect();
				if !notices.is_empty() {
					egui::Frame::new()
						.inner_margin(egui::Margin::symmetric(16, 4))
						.show(ui, |ui| {
							ui.label(
								RichText::new(notices.join(" · "))
									.size(11.0)
									.color(colors.muted),
							);
						});
				}
				egui::Frame::new()
					.inner_margin(egui::Margin {
						left: 0,
						right: 0,
						top: 4,
						bottom: 0,
					})
					.show(ui, |ui| {
						design::paint_chat_background(ui, ui.available_rect_before_wrap());
						self.timeline.hide_media_links = self.reading_preferences.hide_media_links;
						self.timeline.compact_messages = self.reading_preferences.compact_messages;
						self.timeline.double_click_reaction = self
							.reading_preferences
							.double_click_reaction_enabled
							.then_some(self.reading_preferences.double_click_emoji());
						self.timeline.message_click_actions = self.message_click_actions;
						self.timeline.show_all_message_buttons = self.show_all_message_buttons;
						self.timeline.irc_colors = self.irc_colors;
						self.timeline.better_role_dot = self.better_role_dot;
						self.timeline.force_owner_crown = self.force_owner_crown;
						self.timeline.show_me_your_name = self.show_me_your_name;
						self.timeline.user_messages_pronouns = self.user_messages_pronouns;
						self.timeline.message_latency = self.message_latency;
						self.timeline.no_blocked_messages = self.no_blocked_messages;
						self.timeline.no_unblock_to_jump = self.no_unblock_to_jump;
						self.timeline.quick_mention = self.quick_mention;
						self.timeline.quick_reply = self.quick_reply;
						self.timeline.mention_avatars = self.mention_avatars;
						self.timeline.unsuppress_embeds = self.unsuppress_embeds;
						self.timeline.view_raw = self.view_raw;
						self.timeline.message_link_embeds = self.message_link_embeds;
						self.timeline.message_logger = self.message_logger;
						self.timeline.valid_reply = self.valid_reply;
						self.timeline.valid_user = self.valid_user;
						self.timeline.super_reaction_tweaks = self.super_reaction_tweaks;
						self.timeline.theme_attributes = self.theme_attributes;
						self.timeline.image_zoom = self.image_zoom;
						self.timeline.unlocked_avatar_zoom = self.unlocked_avatar_zoom;
						self.timeline.color_sighted = self.color_sighted;
						self.timeline.show_timeout_duration = self.show_timeout_duration;
						self.timeline.silent_typing = self.silent_typing;
						self.timeline.i_love_spam = self.i_love_spam;
						self.timeline.add_attachments = self.add_attachments;
						self.timeline.full_user_in_chatbox = self.full_user_in_chatbox;
						self.timeline.voice_messages = self.voice_messages;
						self.timeline.download.hide_attachments = self.hide_attachments;
						self.timeline.download.no_mosaic = self.no_mosaic;
						self.timeline.download.blur_nsfw = self.blur_nsfw;
						self.timeline.download.nsfw_channel = state
							.channel(channel)
							.is_some_and(|c| c.name.to_ascii_lowercase().contains("nsfw"));
						self.timeline.download.image_link = self.image_link;
						self.timeline.download.reverse_image_search = self.reverse_image_search;
						self.timeline.download.copy_file_contents = self.copy_file_contents;
						self.timeline.download.voice_download = self.voice_download;
						self.timeline.download.dearrow = self.dearrow;
						self.timeline.download.fix_youtube_embeds = self.fix_youtube_embeds;
						self.timeline.download.youtube_adblock = self.youtube_adblock;
						self.timeline.download.fix_spotify_embeds = self.fix_spotify_embeds;
						self.timeline.instant_scrolling =
							!self.reading_preferences.smooth_scrolling;
						self.timeline.extension_actions = self.extensions.message_actions();
						let quick_reaction_limit =
							vencord_mods::quick_reaction_limit(0, self.more_quick_reactions.into());
						self.timeline.quick_reactions =
							Some(self.reaction_picker.quick_reactions(quick_reaction_limit));
						let mut seen = std::collections::BTreeSet::new();
						let author_lookup: Vec<_> = state
							.timeline
							.iter()
							.rev()
							.filter(|message| !message.author.webhook)
							.map(|message| message.author.id)
							.filter(|id| seen.insert(*id))
							.take(client_core::member_search::LIMIT)
							.collect();
						if let Some(command) = state.request_author_members(&author_lookup) {
							commands.push(command);
						}
						self.timeline.show_with_scroll(
							ui,
							state,
							&mut self.editing,
							&mut self.deleting,
							(&mut self.avatars, &mut self.profile),
							self.pending_upload.as_ref(),
							&mut self.scroll,
						);
						if let Some((id, action)) = self.timeline.poll_action.take()
							&& let Some(command) = state.prepare_poll(Some(id), action)
						{
							commands.push(command);
						}
						if let Some(id) = self.timeline.sticker_request.take() {
							if let Some(command) = state.request_sticker(id) {
								commands.push(command);
							}
							if let Some(command) = state.request_sticker_packs() {
								commands.push(command);
							}
						}
						if let Some(sticker) = self.timeline.browse_sticker.take() {
							self.emoji_picker.open_stickers(Some(&sticker));
						}
						if let Some(command) =
							state.request_author_members(&self.timeline.visible_authors)
						{
							commands.push(command);
						}
						if let Some((action, text)) = self.timeline.extension_request.take() {
							self.extensions
								.invoke_message(action, text, state, ui.ctx());
						}
						if let Some((message, anchor, trigger)) =
							self.timeline.reaction_picker.take()
						{
							self.emoji_picker.dismiss(state, &mut commands);
							self.reaction_picker
								.open_reaction(state, message, anchor, trigger);
						}
						self.reaction_picker.hide_nitro_emojis = self.hide_nitro_emojis;
						self.reaction_picker.show_reaction(
							ui,
							state,
							&mut self.avatars,
							&mut commands,
						);
						if let Some((message, emoji, open)) = self.timeline.reaction_users.take()
							&& let Some(command) =
								state.request_reaction_users(message, emoji, open)
						{
							commands.push(command);
						}
						crate::reactions::show_users(
							ui.ctx(),
							state,
							&mut self.avatars,
							&mut commands,
						);
						if let Some((channel, message)) = self.timeline.quick_delete.take()
							&& let Some(command) = state.prepare_delete(channel, message)
						{
							commands.push(command);
							// messageLogger keeps the message text before the delete, because
							// the server has no copy to read afterwards.
							if let Some(text) = state
								.timeline
								.get(message)
								.map(|m| m.display_text().into_owned())
							{
								self.timeline.log_message_delete(message, &text);
							}
						}
						if let Some(id) = self.timeline.remove_preserved.take() {
							state.discard_preserved_deleted(id);
						}
						if let Some(nonce) = self.timeline.restore_pending.take() {
							if state
								.pending
								.iter()
								.any(|p| p.nonce == nonce && p.sticker.is_some())
							{
								state.discard_pending_sticker(&nonce);
							} else {
								self.restore_pending(state, channel, &nonce);
							}
						}
						self.cancel_upload_requested |=
							std::mem::take(&mut self.timeline.cancel_upload);
						if let Some(gif) = self.timeline.gif_favorite.take() {
							state.toggle_gif_favorite(&gif);
						}
						match self.timeline.invite_action.take() {
							Some(invites::Action::OpenGuild(guild))
								if state.guild(guild).is_some() =>
							{
								self.guild = Some(guild);
								if let Some(command) = state.select_guild(guild) {
									commands.push(command);
								}
							}
							Some(invites::Action::Join(code)) => {
								if state.invite_join.code == code
									&& state.invite_challenge().is_some()
								{
									self.verification.active = false;
								} else if let Some(command) = state.join_invite(code) {
									commands.push(command);
								}
							}
							_ => {}
						}
						for code in std::mem::take(&mut self.timeline.invite_requests) {
							if let Some(command) = state.request_invite(code) {
								commands.push(command);
							}
						}
						if std::mem::take(&mut self.timeline.edit_started) {
							self.edit_modified = None;
							self.edit_undo_cleared = false;
							self.composer_edit = None;
							self.edit_sent = None;
						}
						if std::mem::take(&mut self.timeline.reply_started) {
							self.focus_switched_composer = true;
							ctx.request_repaint();
						}
						if let Some(mention) = self.timeline.quick_mention_insert.take()
							&& let Some(channel) = state.selected
						{
							state.drafts.entry(channel).or_default().push_str(&mention);
							self.draft_changes.push(channel);
							self.focus_switched_composer = true;
							ctx.request_repaint();
						}
						if let Some(_unsuppress) = self.timeline.unsuppress_embed_request.take() {
							state.status = "Embeds unsuppressed for this message view.";
						}
						if let Some(target) = self.timeline.reply_target.take() {
							if let Some(command) = state.open_reply_target(target) {
								commands.push(command);
							}
							ctx.request_repaint();
						} else if std::mem::take(&mut self.timeline.unread_jump) {
							if let Some(command) = state.open_unread() {
								commands.push(command);
							}
							ctx.request_repaint();
						} else if std::mem::take(&mut self.timeline.load_newer) {
							if let Some(command) = state.newer_history() {
								commands.push(command);
							}
							ctx.request_repaint();
						} else if std::mem::take(&mut self.timeline.latest) {
							commands.push(state.history(None));
						} else if std::mem::take(&mut self.timeline.load_older)
							&& let Some(command) = state.older_history()
						{
							commands.push(command);
						}
					});
			});
		if state
			.archives
			.as_ref()
			.is_some_and(|view| self.guild != Some(view.guild))
		{
			commands.push(state.clear_archives());
		}
		if let Some((channel, message, pinned)) = self.timeline.pin_request.take()
			&& let Some(command) = state.prepare_pin(channel, message, pinned)
		{
			commands.push(command);
		}
		if let Some(channel) = state.pins_changed.take()
			&& self.search.open
			&& self.search.pins()
			&& state.selected == Some(channel)
			&& let Some(command) = state.request_pins()
		{
			commands.push(command);
		}
		self.external_upload
			.show(&ctx, state, &mut self.draft_changes);
		self.search
			.overlays(&ctx, state, &mut self.avatars, &mut commands);
		if state.invite_challenge().is_none() {
			self.join_server
				.show(&ctx, state, &mut self.avatars, &mut commands);
		}
		if let Some(anchor) = self.pins_anchor {
			let dm = state
				.channels
				.iter()
				.any(|c| Some(c.id) == state.selected && c.guild.is_none());
			self.search.pins_popout(
				ui,
				state,
				anchor,
				dm,
				&mut commands,
				&mut self.avatars,
				search::MediaUi {
					download: &mut self.timeline.download,
					audio: &mut self.timeline.audio,
					video: &mut self.timeline.video,
				},
				&mut self.profile,
			);
			if !(self.search.open && self.search.pins()) {
				self.pins_anchor = None;
			}
		}
		if let Some(link) = self.search.opening.take() {
			self.timeline.opening = Some(link);
		}
		if let Some(channel) = self.search.channel_reference.take() {
			self.timeline.channel_reference = Some(channel);
		}
		if let Some(channel) = self.search.channel_reference_load.take() {
			self.timeline.channel_reference_load = Some(channel);
		}
		// A forum pane lists its own archived posts inline instead of the floating window.
		if !(selected_forum
			&& state
				.archives
				.as_ref()
				.is_some_and(|view| Some(view.parent) == state.selected))
		{
			self.archives
				.show(&ctx, state, &mut commands, &mut self.avatars);
		}
		if let Some(parent) = self.timeline.threads_request.take() {
			self.archive_parent = Some(parent);
		}
		if let Some((channel, message)) = self.timeline.thread_request.take() {
			state.clear_channel_action_result(channel);
			// Discord seeds the name from the starter's first line; the user can still edit it.
			let name = state
				.timeline
				.get(message)
				.map(|m| thread_create::suggested_name(&m.display_text()))
				.unwrap_or_default();
			self.thread_create.open(channel, Some(message), name);
		}
		// A thread shows the message it hangs off; read it lazily like other per-channel data.
		if let Some(command) = state.request_thread_starter() {
			commands.push(command);
		}
		if let Some(channel) = self.archives.create_requested.take() {
			// The editor replaces the Threads dialog instead of stacking on it.
			commands.push(state.clear_archives());
			state.clear_channel_action_result(channel);
			self.thread_create.open(channel, None, String::new());
		}
		self.thread_create.show(&ctx, state, &mut commands);
		self.screen.show(&ctx, state);
		if let Some(id) = self.timeline.channel_reference_load.take()
			&& state.channel(id).is_none()
			&& state.channel_reference_name(id).is_none()
			&& let Some(guild) = state
				.selected
				.and_then(|selected| state.channel(selected))
				.and_then(|source| source.guild)
			&& let Some(command) = state.request_channel_reference(guild, id)
		{
			commands.push(command);
		}
		if let Some(id) = self.timeline.channel_reference.take() {
			state.clear_channel_action_result(id);
			self.timeline.pending_channel_reference = Some(id);
		}
		if let Some(id) = self.timeline.pending_channel_reference {
			if let Some(target) = state
				.channel(id)
				.filter(|c| c.guild.is_some() && (c.supports_text() || matches!(c.kind, 15 | 16)))
			{
				self.timeline.pending_channel_reference = None;
				self.guild = target.guild;
				if let Some(command) = state.select(id) {
					commands.push(command);
				}
			} else if state.channel_action_status(id).is_some() {
				self.timeline.pending_channel_reference = None;
			} else if let Some(guild) = state
				.selected
				.and_then(|selected| state.channel(selected))
				.and_then(|source| source.guild)
			{
				if let Some(command) = state.request_channel_reference(guild, id) {
					commands.push(command);
				}
			} else {
				self.timeline.pending_channel_reference = None;
			}
		}
		if let Some((channel, message)) = self.timeline.leave_read.take()
			&& let Some(command) = state.prepare_mark_left_channel_read(channel, message)
		{
			commands.push(command);
		}
		if let Some(channel) = self.timeline.mark_channel_read.take() {
			self.timeline.mark_read = None;
			if let Some(command) = state.prepare_mark_channel_read(channel) {
				commands.push(command);
			}
		}
		if let Some(message) = self.timeline.mark_unread.take() {
			self.timeline.mark_read = None;
			if !settings_open && let Some(command) = state.prepare_mark_unread(message) {
				self.timeline.browse_away();
				self.timeline.reset_unread_divider();
				commands.push(command);
			}
		} else if let Some(message) = self.timeline.mark_read.take() {
			if !settings_open
				&& state.search_target.is_none()
				&& let Some(command) = state.prepare_mark_read(message)
			{
				commands.push(command);
			} else if self.timeline.auto_read_attempt == Some(message) {
				// A suppressed action never reached the worker; allow it after the overlay closes.
				self.timeline.auto_read_attempt = None;
			}
		}

		if let Some(message) = self.timeline.forward_request.take() {
			self.forwarding.open(state, message);
		}
		self.forwarding
			.show(&ctx, state, &mut self.avatars, &mut commands);

		if let Some((message, custom_id, values)) = self.timeline.component_action.take()
			&& let Some(command) = state.prepare_component(message, &custom_id, values)
		{
			commands.push(command);
		}
		if let Some(channel) = state.selected {
			if state.interactions.modal.is_none()
				&& self.timeline.components.remote_search
				&& !self.timeline.components.search.text.is_empty()
			{
				self.timeline
					.components
					.search
					.sync(&ctx, state, channel, 0, &mut commands);
			}
			if self.interaction_components.remote_search
				&& !self.interaction_components.search.text.is_empty()
			{
				self.interaction_components
					.search
					.sync(&ctx, state, channel, 0, &mut commands);
			}
		}
		self.interaction_components.dialogs(
			&ctx,
			state,
			&mut commands,
			&mut self.avatars,
			&mut self.timeline.opening,
		);
		self.interaction_file_request = self.interaction_components.file_request.take();
		if let Some(id) = self.timeline.dismiss_ephemeral.take() {
			state.dismiss_ephemeral(id);
			self.timeline.components.forget_message(id);
		}
		if let Some(text) = self.timeline.quick_reaction_used.take() {
			self.reaction_picker.record(text);
		}
		if let Some((message, emoji)) = self.timeline.reaction.take() {
			if let Some(emoji) = emoji {
				if let Some(command) = state.prepare_reaction(message, emoji) {
					commands.push(command);
				}
			} else {
				state.refresh_reactions(message);
			}
		}
		self.group_menu
			.show(&ctx, state, &mut self.avatars, &mut commands);
		for intent in self
			.channel_menu
			.shortcut_requested
			.take()
			.into_iter()
			.chain(self.group_menu.pin_requested.take())
		{
			self.apply_shortcut(state, intent);
		}
		if let Some(action) = self.user_action.take().or(self.timeline.user_action.take()) {
			let command = match action {
				user_menu::Action::Message(user) => {
					self.open_user_direct(state, user, user_direct::Intent::Message, &mut commands);
					None
				}
				user_menu::Action::StartCall(user) => {
					self.open_user_direct(state, user, user_direct::Intent::Call, &mut commands);
					None
				}
				user_menu::Action::Note(user) => {
					self.profile.hide();
					self.contact_editor.open(user, false, state)
				}
				user_menu::Action::Nickname(user) => {
					self.profile.hide();
					self.contact_editor.open(user, true, state)
				}
				user_menu::Action::Shortcut(intent) => {
					self.apply_shortcut(state, intent);
					None
				}
				user_menu::Action::Mention(user) => {
					if user.id != Id(0) {
						self.pending_mention = Some(user.id);
						ctx.request_repaint();
					}
					None
				}
				action => user_menu::prepare(action, state),
			};
			if let Some(command) = command {
				commands.push(command);
			}
		}
		self.contact_editor.show(&ctx, state, &mut commands);
		self.drain_profile(state, &mut commands);
		// While the card's DM waits on a captcha, step aside for the dialog but keep its draft.
		let direct_verifying = self.user_direct.is_some()
			&& matches!(
				state.verification(),
				Some((client_core::captcha::Verification::Direct { .. }, _))
			);
		if let Some(user) = self.profile.open_user().cloned()
			&& !direct_verifying
		{
			let profile_guild = self.server_settings.guild().or_else(|| {
				state
					.channels
					.iter()
					.find(|channel| Some(channel.id) == state.selected)
					.and_then(|channel| channel.guild)
			});
			self.sync_profile(state, &mut commands, &user, profile_guild);
			// The private note uses an independent read and never locks message actions.
			if !user.webhook
				&& state.user.as_ref().is_some_and(|own| own.id != user.id)
				&& state.user_note(user.id).is_none()
				&& (state.demo
					|| (state.gateway_connected
						&& state.auth == client_core::auth::AuthState::Authenticated))
				&& self.profile.note_wanted(state.generation, user.id)
				&& let Some(command) = state.load_user_note(user.id)
			{
				commands.push(command);
			}
			let anchor = self.profile.anchor_or_place(&ctx, user.id);
			self.profile.ingest_opener_rect(&ctx);
			match profiles::show_with_session(
				ui,
				&user,
				state.profile.as_ref(),
				state,
				&mut self.avatars,
				&mut self.profile_link,
				&mut self.profile_formatted,
				confirm_external_links,
				self.open_in_app,
				anchor,
				&mut self.profile,
			) {
				Some(profiles::Action::Avatar(media)) => {
					let ext = media
						.url
						.as_deref()
						.and_then(|u| u.split('?').next()?.rsplit_once('.').map(|(_, ext)| ext))
						.unwrap_or("png");
					self.profile_image = Some((
						state.generation,
						model::Attachment {
							id: Id(0),
							filename: format!("avatar.{ext}"),
							description: Some(format!("{}’s profile picture", user.name)),
							content_type: Some(format!("image/{ext}")),
							size: 0,
							media,
							spoiler: false,
							duration_ms: None,
							waveform: Vec::new(),
						},
					));
					self.profile.close();
				}
				Some(profiles::Action::Banner(media)) => {
					let ext = media
						.url
						.as_deref()
						.and_then(|u| u.split('?').next()?.rsplit_once('.').map(|(_, ext)| ext))
						.unwrap_or("png");
					self.profile_image = Some((
						state.generation,
						model::Attachment {
							id: Id(0),
							filename: format!("banner.{ext}"),
							description: Some(format!("{}’s banner", user.name)),
							content_type: Some(format!("image/{ext}")),
							size: 0,
							media,
							spoiler: false,
							duration_ms: None,
							waveform: Vec::new(),
						},
					));
					self.profile.close();
				}
				Some(profiles::Action::AddFriend(id)) => {
					if let Some(command) = state.add_profile_friend(id) {
						commands.push(command);
					}
				}
				Some(profiles::Action::AcceptFriend(id)) => {
					if let Some(command) = state.resolve_friend_request(id, true) {
						commands.push(command);
					}
				}
				Some(profiles::Action::RemoveFriend) => {
					self.friend_removal = Some((state.generation, user.clone()));
				}
				Some(profiles::Action::Menu(action)) => {
					// Dispatched with the other user menus on the next frame.
					self.user_action = Some(action);
				}
				Some(profiles::Action::Edit) => {
					self.profile.close();
					self.preview_settings("profile");
				}
				Some(profiles::Action::Profile(next)) => {
					self.profile.navigate(next);
				}
				Some(profiles::Action::Server(guild)) => {
					self.profile.close();
					if state.guild(guild).is_some() && self.server_settings.navigate_away(state) {
						self.guild = Some(guild);
						if let Some(command) = state.select_guild(guild) {
							commands.push(command);
						}
					}
				}
				Some(profiles::Action::Close) => {
					self.profile.close_unless_armed(&ctx);
				}
				Some(profiles::Action::Retry) => {
					if let Some(command) = state.request_profile(user.id, profile_guild) {
						commands.push(command);
					}
				}
				Some(profiles::Action::SendMessage { user, content }) => {
					self.open_user_direct(
						state,
						user,
						user_direct::Intent::Send(content),
						&mut commands,
					);
				}
				None => {}
			}
			if self.drain_profile(state, &mut commands)
				&& let Some(user) = self.profile.open_user().cloned()
			{
				self.sync_profile(state, &mut commands, &user, profile_guild);
			}
		} else {
			self.profile_link = None;
		}

		if let Some((generation, image)) = &self.profile_image
			&& (*generation != state.generation
				|| attachments::viewer(
					ui,
					std::slice::from_ref(image),
					image.id,
					&mut self.avatars,
					&mut self.timeline.download,
					&mut self.timeline.opening,
					state.demo,
				)
				.is_none())
		{
			self.profile_image = None;
		}

		self.reconcile_edit(state);
		if self.deleting.is_some_and(|(channel, message)| {
			state.selected != Some(channel) || state.timeline.get(message).is_none()
		}) {
			self.deleting = None;
		}
		if let Some((channel, message)) = self.deleting {
			let allowed = state.can_delete(channel, message);
			let conversation = state
				.channel(channel)
				.map_or("this conversation", |c| c.name.as_str());
			let mut confirm = dialog::Confirm::new(
				"delete-message",
				"Delete message?",
				format!(
					"This permanently removes the selected message from {conversation} for everyone."
				),
			)
			.danger()
			.confirm_label("Delete")
			.cancel_label("Keep Message")
			.enabled(allowed);
			if !allowed {
				confirm = confirm.note(
					dialog::Level::Warning,
					"Deleting this message is unavailable.",
				);
			}
			match confirm.show(&ctx) {
				Some(dialog::Choice::Confirmed) => {
					if let Some(command) = state.prepare_delete(channel, message) {
						// messageLogger keeps the message text before the delete, because
						// the server has no copy to read afterwards.
						if let Some(text) = state
							.timeline
							.get(message)
							.map(|m| m.display_text().into_owned())
						{
							self.timeline.log_message_delete(message, &text);
						}
						commands.push(command);
					}
					self.deleting = None;
				}
				Some(dialog::Choice::Cancelled) => self.deleting = None,
				None => {}
			}
		}
		self.show_call_switch(&ctx, state, &mut commands);
		self.apply_ring_request(state, &mut commands);
		self.verification.show(&ctx, state);
		self.onboarding.show(&ctx, state, &mut commands);
		self.scroll.clear_if_unbound(&ctx);
		self.scroll.paint(&ctx);
		// Clear the title bar and channel header so a notice never sits on the chrome.
		self.toasts
			.show(&ctx, if self.shows_title_bar() { 96.0 } else { 60.0 });
		if !commands.is_empty() {
			ctx.request_repaint();
		}
		if let Some(gif) = self.timeline.download.gif_favorite_request.take() {
			state.toggle_gif_favorite(&gif);
		}
		commands
	}
}

#[cfg(test)]
mod composer_tests;
#[cfg(debug_assertions)]
mod debug_checks;
#[cfg(debug_assertions)]
pub use debug_checks::*;

#[cfg(all(debug_assertions, feature = "demo"))]
pub use timeline::debug_copy_feedback_check;
