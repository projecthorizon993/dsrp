use local_store::AppPreferences;

pub const MIN_WINDOW_SIZE: [u32; 2] = [760, 520];

#[derive(Default)]
pub struct Settings {
	pub current: AppPreferences,
	pub loaded: bool,
	pub state: crate::toggle_setting::Settings,
}

impl Settings {
	pub fn from_preferences(value: Result<AppPreferences, local_store::StoreError>) -> Self {
		let mut settings = Self {
			loaded: value.is_ok(),
			current: value.unwrap_or_default(),
			..Self::default()
		};
		settings.state.failed = !settings.loaded;
		settings
	}
	pub fn save(&mut self, cache: Option<&crate::cache::Cache>, generation: u64) -> bool {
		// Never replace an unread preference row with startup defaults after a read failure.
		if !self.loaded {
			self.state.failed = true;
			return false;
		}
		if !self.state.dirty || self.state.saving {
			return false;
		}
		let accepted = cache.is_some_and(|cache| {
			cache.queue(
				generation,
				model::Id(0),
				crate::cache::Operation::SaveAppPreferences(Box::new(self.current.clone())),
			)
		});
		// A full cache queue must not turn a device preference into a session-only change.
		self.state.dirty = !accepted;
		self.state.saving = accepted;
		self.state.failed = !accepted;
		accepted
	}
	/// Marks changed, valid device preferences for asynchronous persistence.
	pub fn observe(&mut self, ui: &ui::MessagingUi) {
		let value = AppPreferences {
			window_geometry: self.current.window_geometry,
			language: ui.language.preference().map(str::to_owned),
			notifications_enabled: ui.notifications_enabled,
			auto_update: ui.updates.auto_update,
			update_nightly: ui.updates.nightly,
			notification_options: ui.notification_options,
			show_hidden_channels: ui.show_hidden_channels,
			hide_nitro_emojis: ui.hide_nitro_emojis,
			local_nitro: ui.local_nitro,
			no_typing_animation: ui.no_typing_animation,
			exact_timestamps: ui.exact_timestamps,
			unindent: ui.unindent,
			fix_codeblock_gap: ui.fix_codeblock_gap,
			reply_timestamp: ui.reply_timestamp,
			plain_folder_icon: ui.plain_folder_icon,
			no_server_emojis: ui.no_server_emojis,
			copy_emoji_markdown: ui.copy_emoji_markdown,
			clear_urls: ui.clear_urls,
			anonymise_file_names: ui.anonymise_file_names,
			reverse_image_search: ui.reverse_image_search,
			view_raw: ui.view_raw,
			text_replace: ui.text_replace,
			replace_google_search: ui.replace_google_search,
			better_folders: ui.better_folders,
			better_gif_picker: ui.better_gif_picker,
			better_upload_button: ui.better_upload_button,
			bigger_stream_preview: ui.bigger_stream_preview,
			message_click_actions: ui.message_click_actions,
			no_blocked_messages: ui.no_blocked_messages,
			no_pending_count: ui.no_pending_count,
			no_profile_themes: ui.no_profile_themes,
			one_ping_per_dm: ui.one_ping_per_dm,
			override_forum_defaults: ui.override_forum_defaults,
			silent_typing: ui.silent_typing,
			typing_tweaks: ui.typing_tweaks,
			send_timestamps: ui.send_timestamps,
			custom_commands: ui.custom_commands,
			no_masked_url_paste: ui.no_masked_url_paste,
			always_trust: ui.always_trust,
			i_love_spam: ui.i_love_spam,
			irc_colors: ui.irc_colors,
			color_sighted: ui.color_sighted,
			show_timeout_duration: ui.show_timeout_duration,
			member_count: ui.member_count,
			permissions_viewer: ui.permissions_viewer,
			view_icons: ui.view_icons,
			hide_attachments: ui.hide_attachments,
			blur_nsfw: ui.blur_nsfw,
			no_mosaic: ui.no_mosaic,
			message_latency: ui.message_latency,
			quick_mention: ui.quick_mention,
			show_all_message_buttons: ui.show_all_message_buttons,
			more_quick_reactions: ui.more_quick_reactions,
			mention_avatars: ui.mention_avatars,
			user_messages_pronouns: ui.user_messages_pronouns,
			force_owner_crown: ui.force_owner_crown,
			better_role_dot: ui.better_role_dot,
			show_me_your_name: ui.show_me_your_name,
			sort_friend_requests: ui.sort_friend_requests,
			preview_message: ui.preview_message,
			gif_paste: ui.gif_paste,
			sticker_paste: ui.sticker_paste,
			better_gif_alt_text: ui.better_gif_alt_text,
			image_link: ui.image_link,
			unsuppress_embeds: ui.unsuppress_embeds,
			no_unblock_to_jump: ui.no_unblock_to_jump,
			open_in_app: ui.open_in_app,
			fake_profile_themes: ui.fake_profile_themes,
			fav_emoji_first: ui.fav_emoji_first,
			disable_call_idle: ui.disable_call_idle,
			custom_idle: ui.custom_idle,
			streamer_mode_on_stream: ui.streamer_mode_on_stream,
			vc_double_click: ui.vc_double_click,
			no_onboarding_delay: ui.no_onboarding_delay,
			no_f_one: ui.no_f_one,
			account_panel_server_profile: ui.account_panel_server_profile,
			add_attachments: ui.add_attachments,
			ar_rpc: ui.ar_rpc,
			auto_dnd_while_playing: ui.auto_dnd_while_playing,
			better_role_context: ui.better_role_context,
			better_sessions: ui.better_sessions,
			better_settings: ui.better_settings,
			client_theme: ui.client_theme,
			console_janitor: ui.console_janitor,
			copy_file_contents: ui.copy_file_contents,
			dearrow: ui.dearrow,
			experiments: ui.experiments,
			expression_cloner: ui.expression_cloner,
			fix_spotify_embeds: ui.fix_spotify_embeds,
			fix_youtube_embeds: ui.fix_youtube_embeds,
			friend_invites: ui.friend_invites,
			full_search_context: ui.full_search_context,
			full_user_in_chatbox: ui.full_user_in_chatbox,
			game_activity_toggle: ui.game_activity_toggle,
			gif_provider_switcher: ui.gif_provider_switcher,
			greet_sticker_picker: ui.greet_sticker_picker,
			ignore_activities: ui.ignore_activities,
			image_zoom: ui.image_zoom,
			implicit_relationships: ui.implicit_relationships,
			keep_current_channel: ui.keep_current_channel,
			loading_quotes: ui.loading_quotes,
			message_link_embeds: ui.message_link_embeds,
			message_logger: ui.message_logger,
			music_rich_presence: ui.music_rich_presence,
			mutual_group_dms: ui.mutual_group_dms,
			new_guild_settings: ui.new_guild_settings,
			no_system_badge: ui.no_system_badge,
			oneko: ui.oneko,
			pause_invites_forever: ui.pause_invites_forever,
			permission_free_will: ui.permission_free_will,
			petpet: ui.petpet,
			picture_in_picture: ui.picture_in_picture,
			pin_dms: ui.pin_dms,
			quick_reply: ui.quick_reply,
			relationship_notifier: ui.relationship_notifier,
			review_db: ui.review_db,
			secret_ring_tone: ui.secret_ring_tone,
			secret_ring_tone_only_snow: ui.secret_ring_tone_only_snow,
			server_info: ui.server_info,
			server_list_indicators: ui.server_list_indicators,
			shiki_codeblocks: ui.shiki_codeblocks,
			show_hidden_things: ui.show_hidden_things,
			spotify_controls: ui.spotify_controls,
			spotify_crack: ui.spotify_crack,
			spotify_share_commands: ui.spotify_share_commands,
			startup_timings: ui.startup_timings,
			super_reaction_tweaks: ui.super_reaction_tweaks,
			theme_attributes: ui.theme_attributes,
			translate: ui.translate,
			unlocked_avatar_zoom: ui.unlocked_avatar_zoom,
			usrbg: ui.usrbg,
			valid_reply: ui.valid_reply,
			valid_user: ui.valid_user,
			vc_narrator: ui.vc_narrator,
			voice_download: ui.voice_download,
			voice_messages: ui.voice_messages,
			xs_overlay: ui.xs_overlay,
			youtube_adblock: ui.youtube_adblock,
			convert_emoticons: ui.convert_emoticons,
			hide_title_bar: ui.hide_title_bar,
			hide_window_decorations: ui.hide_window_decorations,
			gpu_preference: ui.gpu_preference,
			primary_color: ui.primary_color,
			transparency_blur: ui.transparency_blur,
			transparency: ui.transparency,
			blur: ui.blur,
			voice_noise_suppression: ui.voice_processing.effective().suppression
				!= model::voice_settings::NoiseSuppression::Off,
			voice_processing: Some(ui.voice_processing),
			voice_push_to_talk: ui.voice_push_to_talk,
			voice_muted: ui.voice_muted,
			voice_deafened: ui.voice_deafened,
			voice_input: ui.voice_input.clone(),
			voice_output: ui.voice_output.clone(),
			input_percent: ui.voice_gain.input_percent,
			output_percent: ui.voice_gain.output_percent,
			keybinds: ui.keybinds.clone(),
			expanded_folders: ui.expanded_folders.clone(),
			user_volumes: ui.voice_user_volume_overrides(),
			muted_users: ui.voice_user_mutes().to_vec(),
		};
		if value != self.current {
			self.state.touched = true;
			self.state.failed = !value.is_valid();
			if value.is_valid() {
				self.current = value;
				self.state.dirty = true;
			}
		}
	}
	/// Restores saved device preferences, including the opt-in composer conversion.
	pub fn apply(&self, ui: &mut ui::MessagingUi) {
		let value = &self.current;
		ui.language = ui::i18n::Language::from_preference(value.language.as_deref());
		ui::i18n::set_current(ui.language);
		ui.notifications_enabled = value.notifications_enabled;
		ui.updates.auto_update = value.auto_update;
		ui.updates.nightly = value.update_nightly;
		ui.notification_options = value.notification_options;
		ui.show_hidden_channels = value.show_hidden_channels;
		ui.hide_nitro_emojis = value.hide_nitro_emojis;
		ui.local_nitro = value.local_nitro;
		ui.no_typing_animation = value.no_typing_animation;
		ui.exact_timestamps = value.exact_timestamps;
		ui.unindent = value.unindent;
		ui.fix_codeblock_gap = value.fix_codeblock_gap;
		ui.reply_timestamp = value.reply_timestamp;
		ui.plain_folder_icon = value.plain_folder_icon;
		ui.no_server_emojis = value.no_server_emojis;
		ui.copy_emoji_markdown = value.copy_emoji_markdown;
		ui.clear_urls = value.clear_urls;
		ui.anonymise_file_names = value.anonymise_file_names;
		ui.reverse_image_search = value.reverse_image_search;
		ui.view_raw = value.view_raw;
		ui.text_replace = value.text_replace;
		ui.replace_google_search = value.replace_google_search;
		ui.better_folders = value.better_folders;
		ui.better_gif_picker = value.better_gif_picker;
		ui.better_upload_button = value.better_upload_button;
		ui.bigger_stream_preview = value.bigger_stream_preview;
		ui.message_click_actions = value.message_click_actions;
		ui.no_blocked_messages = value.no_blocked_messages;
		ui.no_pending_count = value.no_pending_count;
		ui.no_profile_themes = value.no_profile_themes;
		ui.one_ping_per_dm = value.one_ping_per_dm;
		ui.override_forum_defaults = value.override_forum_defaults;
		ui.silent_typing = value.silent_typing;
		ui.typing_tweaks = value.typing_tweaks;
		ui.send_timestamps = value.send_timestamps;
		ui.custom_commands = value.custom_commands;
		ui.no_masked_url_paste = value.no_masked_url_paste;
		ui.always_trust = value.always_trust;
		ui.i_love_spam = value.i_love_spam;
		ui.irc_colors = value.irc_colors;
		ui.color_sighted = value.color_sighted;
		ui.show_timeout_duration = value.show_timeout_duration;
		ui.member_count = value.member_count;
		ui.permissions_viewer = value.permissions_viewer;
		ui.view_icons = value.view_icons;
		ui.hide_attachments = value.hide_attachments;
		ui.blur_nsfw = value.blur_nsfw;
		ui.no_mosaic = value.no_mosaic;
		ui.message_latency = value.message_latency;
		ui.quick_mention = value.quick_mention;
		ui.show_all_message_buttons = value.show_all_message_buttons;
		ui.more_quick_reactions = value.more_quick_reactions;
		ui.mention_avatars = value.mention_avatars;
		ui.user_messages_pronouns = value.user_messages_pronouns;
		ui.force_owner_crown = value.force_owner_crown;
		ui.better_role_dot = value.better_role_dot;
		ui.show_me_your_name = value.show_me_your_name;
		ui.sort_friend_requests = value.sort_friend_requests;
		ui.preview_message = value.preview_message;
		ui.gif_paste = value.gif_paste;
		ui.sticker_paste = value.sticker_paste;
		ui.better_gif_alt_text = value.better_gif_alt_text;
		ui.image_link = value.image_link;
		ui.unsuppress_embeds = value.unsuppress_embeds;
		ui.no_unblock_to_jump = value.no_unblock_to_jump;
		ui.open_in_app = value.open_in_app;
		ui.fake_profile_themes = value.fake_profile_themes;
		ui.fav_emoji_first = value.fav_emoji_first;
		ui.disable_call_idle = value.disable_call_idle;
		ui.custom_idle = value.custom_idle;
		ui.streamer_mode_on_stream = value.streamer_mode_on_stream;
		ui.vc_double_click = value.vc_double_click;
		ui.no_onboarding_delay = value.no_onboarding_delay;
		ui.no_f_one = value.no_f_one;
		ui.account_panel_server_profile = value.account_panel_server_profile;
		ui.add_attachments = value.add_attachments;
		ui.ar_rpc = value.ar_rpc;
		ui.auto_dnd_while_playing = value.auto_dnd_while_playing;
		ui.better_role_context = value.better_role_context;
		ui.better_sessions = value.better_sessions;
		ui.better_settings = value.better_settings;
		ui.client_theme = value.client_theme;
		ui.console_janitor = value.console_janitor;
		ui.copy_file_contents = value.copy_file_contents;
		ui.dearrow = value.dearrow;
		ui.experiments = value.experiments;
		ui.expression_cloner = value.expression_cloner;
		ui.fix_spotify_embeds = value.fix_spotify_embeds;
		ui.fix_youtube_embeds = value.fix_youtube_embeds;
		ui.friend_invites = value.friend_invites;
		ui.full_search_context = value.full_search_context;
		ui.full_user_in_chatbox = value.full_user_in_chatbox;
		ui.game_activity_toggle = value.game_activity_toggle;
		ui.gif_provider_switcher = value.gif_provider_switcher;
		ui.greet_sticker_picker = value.greet_sticker_picker;
		ui.ignore_activities = value.ignore_activities;
		ui.image_zoom = value.image_zoom;
		ui.implicit_relationships = value.implicit_relationships;
		ui.keep_current_channel = value.keep_current_channel;
		ui.loading_quotes = value.loading_quotes;
		ui.message_link_embeds = value.message_link_embeds;
		ui.message_logger = value.message_logger;
		ui.music_rich_presence = value.music_rich_presence;
		ui.mutual_group_dms = value.mutual_group_dms;
		ui.new_guild_settings = value.new_guild_settings;
		ui.no_system_badge = value.no_system_badge;
		ui.oneko = value.oneko;
		ui.pause_invites_forever = value.pause_invites_forever;
		ui.permission_free_will = value.permission_free_will;
		ui.petpet = value.petpet;
		ui.picture_in_picture = value.picture_in_picture;
		ui.pin_dms = value.pin_dms;
		ui.quick_reply = value.quick_reply;
		ui.relationship_notifier = value.relationship_notifier;
		ui.review_db = value.review_db;
		ui.secret_ring_tone = value.secret_ring_tone;
		ui.secret_ring_tone_only_snow = value.secret_ring_tone_only_snow;
		ui.server_info = value.server_info;
		ui.server_list_indicators = value.server_list_indicators;
		ui.shiki_codeblocks = value.shiki_codeblocks;
		ui.show_hidden_things = value.show_hidden_things;
		ui.spotify_controls = value.spotify_controls;
		ui.spotify_crack = value.spotify_crack;
		ui.spotify_share_commands = value.spotify_share_commands;
		ui.startup_timings = value.startup_timings;
		ui.super_reaction_tweaks = value.super_reaction_tweaks;
		ui.theme_attributes = value.theme_attributes;
		ui.translate = value.translate;
		ui.unlocked_avatar_zoom = value.unlocked_avatar_zoom;
		ui.usrbg = value.usrbg;
		ui.valid_reply = value.valid_reply;
		ui.valid_user = value.valid_user;
		ui.vc_narrator = value.vc_narrator;
		ui.voice_download = value.voice_download;
		ui.voice_messages = value.voice_messages;
		ui.xs_overlay = value.xs_overlay;
		ui.youtube_adblock = value.youtube_adblock;
		ui.convert_emoticons = value.convert_emoticons;
		ui.hide_title_bar = value.hide_title_bar;
		ui.hide_window_decorations = value.hide_window_decorations;
		ui.gpu_preference = value.gpu_preference;
		ui.primary_color = value.primary_color;
		ui.transparency_blur = value.transparency_blur;
		ui.transparency = value.transparency;
		ui.blur = value.blur;
		ui.voice_processing = value.voice_processing.unwrap_or_else(|| {
			model::voice_settings::VoiceProcessing::from_legacy(value.voice_noise_suppression)
		});
		ui.voice_push_to_talk = value.voice_push_to_talk;
		ui.voice_muted = value.voice_muted;
		ui.voice_deafened = value.voice_deafened;
		ui.voice_input.clone_from(&value.voice_input);
		ui.voice_output.clone_from(&value.voice_output);
		ui.voice_gain.input_percent = value.input_percent;
		ui.voice_gain.output_percent = value.output_percent;
		ui.keybinds = value.keybinds.clone();
		ui.expanded_folders.clone_from(&value.expanded_folders);
		ui.set_voice_user_volume_overrides(&value.user_volumes);
		ui.set_voice_user_mutes(&value.muted_users);
	}
}

pub fn restore_window_geometry(
	window: &winit::window::Window,
	geometry: local_store::WindowGeometry,
) {
	let saved_monitor = geometry.position.and_then(|position| {
		window.available_monitors().find(|monitor| {
			let origin = monitor.position();
			let size = monitor.size();
			i64::from(position[0]) >= i64::from(origin.x)
				&& i64::from(position[1]) >= i64::from(origin.y)
				&& i64::from(position[0]) < i64::from(origin.x) + i64::from(size.width)
				&& i64::from(position[1]) < i64::from(origin.y) + i64::from(size.height)
		})
	});
	let position = saved_monitor.as_ref().and(geometry.position);
	let Some(monitor) = saved_monitor
		.or_else(|| window.current_monitor())
		.or_else(|| window.available_monitors().next())
	else {
		return;
	};
	let origin = monitor.position();
	let available = monitor.size();
	if available.width == 0 || available.height == 0 {
		return;
	}
	// Move onto the saved monitor first so Windows applies its DPI change before fitting.
	let movable = window.outer_position().is_ok();
	if let (Some(position), true) = (position, movable) {
		window.set_outer_position(winit::dpi::PhysicalPosition::new(position[0], position[1]));
	}
	let scale_factor = if position.is_some() {
		monitor.scale_factor()
	} else {
		window.scale_factor()
	};
	let inner = window.inner_size();
	let outer = window.outer_size();
	let frame = [
		outer.width.saturating_sub(inner.width),
		outer.height.saturating_sub(inner.height),
	];
	// Wayland may not have reported its configured size before the first frame.
	let requested = winit::dpi::LogicalSize::new(geometry.size[0], geometry.size[1])
		.to_physical::<u32>(scale_factor);
	let minimum = window_minimum(available, frame, scale_factor);
	let position = position.or_else(|| {
		window
			.outer_position()
			.ok()
			.map(|position| [position.x, position.y])
	});
	let (position, size) = fit_window_geometry(
		position.unwrap_or([origin.x, origin.y]),
		[
			requested.width.saturating_add(frame[0]),
			requested.height.saturating_add(frame[1]),
		],
		[origin.x, origin.y],
		[available.width, available.height],
		[
			minimum.width.saturating_add(frame[0]),
			minimum.height.saturating_add(frame[1]),
		],
	);
	let size = winit::dpi::PhysicalSize::new(
		size[0].saturating_sub(frame[0]).max(1),
		size[1].saturating_sub(frame[1]).max(1),
	);
	// A newly smaller display must also be allowed to shrink below the usual minimum.
	window.set_min_inner_size(Some(minimum));
	let _ = window.request_inner_size(size);
	if movable {
		window.set_outer_position(winit::dpi::PhysicalPosition::new(position[0], position[1]));
	}
}

pub fn update_window_minimum(
	window: &winit::window::Window,
	monitor: &winit::monitor::MonitorHandle,
) {
	let available = monitor.size();
	if available.width == 0 || available.height == 0 {
		return;
	}
	let inner = window.inner_size();
	let outer = window.outer_size();
	window.set_min_inner_size(Some(window_minimum(
		available,
		[
			outer.width.saturating_sub(inner.width),
			outer.height.saturating_sub(inner.height),
		],
		monitor.scale_factor(),
	)));
}

fn window_minimum(
	available: winit::dpi::PhysicalSize<u32>,
	frame: [u32; 2],
	scale_factor: f64,
) -> winit::dpi::PhysicalSize<u32> {
	let minimum = winit::dpi::LogicalSize::new(MIN_WINDOW_SIZE[0], MIN_WINDOW_SIZE[1])
		.to_physical::<u32>(scale_factor);
	winit::dpi::PhysicalSize::new(
		minimum
			.width
			.min(available.width.saturating_sub(frame[0]).max(1)),
		minimum
			.height
			.min(available.height.saturating_sub(frame[1]).max(1)),
	)
}

/// Fit the complete physical outer rectangle, not just its top-left corner.
fn fit_window_geometry(
	mut position: [i32; 2],
	mut size: [u32; 2],
	origin: [i32; 2],
	available: [u32; 2],
	minimum: [u32; 2],
) -> ([i32; 2], [u32; 2]) {
	for axis in 0..2 {
		size[axis] = size[axis].max(minimum[axis]).min(available[axis].max(1));
		let minimum = i64::from(origin[axis]);
		let maximum = (minimum + i64::from(available[axis].max(1)) - i64::from(size[axis]))
			.min(i64::from(i32::MAX));
		position[axis] = i64::from(position[axis]).clamp(minimum, maximum) as i32;
	}
	(position, size)
}

#[cfg(any(test, all(debug_assertions, feature = "demo")))]
#[cfg_attr(test, test)]
pub fn debug_window_geometry_check() {
	use local_store::{LocalStore, WindowGeometry};
	assert_eq!(
		fit_window_geometry([1850, 1000], [3000, 2000], [0, 0], [1920, 1080], [1, 1]),
		([0, 0], [1920, 1080])
	);
	assert_eq!(
		fit_window_geometry([-100, 900], [1200, 800], [-1920, 0], [1920, 1080], [1, 1]),
		([-1200, 280], [1200, 800])
	);
	assert_eq!(
		fit_window_geometry([-1800, 80], [1000, 700], [-1920, 0], [1920, 1080], [1, 1]),
		([-1800, 80], [1000, 700])
	);
	assert_eq!(
		fit_window_geometry([0, 0], [229, 70], [0, 0], [1920, 1080], MIN_WINDOW_SIZE),
		([0, 0], MIN_WINDOW_SIZE)
	);
	assert_eq!(
		fit_window_geometry([0, 0], [229, 70], [0, 0], [640, 480], MIN_WINDOW_SIZE),
		([0, 0], [640, 480])
	);
	let mut random = [0_u8; 16];
	getrandom::fill(&mut random).unwrap();
	let directory = std::env::temp_dir().join(format!("dsrp-window-geometry-{random:02x?}"));
	std::fs::create_dir(&directory).unwrap();
	let path = directory.join("preferences.sqlite3");
	let store = LocalStore::open(&path).unwrap();
	assert!(store.app_preferences().unwrap().window_geometry.is_none());
	for position in [None, Some([-1920, 80])] {
		let size = winit::dpi::PhysicalSize::new(1800, 1200).to_logical::<u32>(1.5);
		let geometry = WindowGeometry {
			size: [size.width, size.height],
			position,
		};
		let mut settings = Settings::default();
		settings.current.window_geometry = Some(geometry);
		let mut ui = ui::MessagingUi::default();
		settings.apply(&mut ui);
		ui.notifications_enabled = false;
		settings.observe(&ui);
		assert_eq!(settings.current.window_geometry, Some(geometry));
		store.save_app_preferences(&settings.current).unwrap();
		let reopened = LocalStore::open(&path).unwrap();
		assert_eq!(
			reopened.app_preferences().unwrap().window_geometry,
			Some(geometry)
		);
		for invalid in [
			WindowGeometry {
				size: [0, 800],
				position,
			},
			WindowGeometry {
				size: [16385, 800],
				position,
			},
			WindowGeometry {
				size: [1200, 800],
				position: Some([i32::MAX, 0]),
			},
		] {
			settings.current.window_geometry = Some(invalid);
			assert!(store.save_app_preferences(&settings.current).is_err());
		}
		assert_eq!(
			reopened.app_preferences().unwrap().window_geometry,
			Some(geometry)
		);
	}
	let small = WindowGeometry {
		size: [640, 480],
		position: None,
	};
	let preferences = AppPreferences {
		window_geometry: Some(small),
		..AppPreferences::default()
	};
	store.save_app_preferences(&preferences).unwrap();
	assert_eq!(
		LocalStore::open(&path)
			.unwrap()
			.app_preferences()
			.unwrap()
			.window_geometry,
		Some(small)
	);
	drop(store);
	std::fs::remove_file(path).unwrap();
	std::fs::remove_dir(directory).unwrap();
	println!(
		"Offline window geometry check passed: minimum size, small display, X11 coordinates, native scale, preference preservation, SQLite reopen and bounds."
	);
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn minimum_tracks_monitor_size_scale_and_decorations() {
		for (available, frame, scale, expected) in [
			([640, 480], [16, 39], 1.0, [624, 441]),
			([1920, 1080], [16, 39], 1.0, MIN_WINDOW_SIZE),
			([1920, 1080], [24, 59], 1.5, [1140, 780]),
			([960, 720], [24, 59], 1.5, [936, 661]),
			([8, 12], [16, 39], 1.0, [1, 1]),
		] {
			assert_eq!(
				window_minimum(available.into(), frame, scale),
				winit::dpi::PhysicalSize::from(expected)
			);
		}
	}

	#[test]
	fn startup_defaults_do_not_overwrite_pending_saved_preferences() {
		let mut settings = Settings::default();
		let defaults = AppPreferences::default();
		let mut ui = ui::MessagingUi::default();
		ui.notifications_enabled = defaults.notifications_enabled;
		ui.transparency = defaults.transparency;
		ui.blur = defaults.blur;
		settings.observe(&ui);
		assert!(
			!settings.state.touched,
			"startup defaults must not count as a user edit"
		);
		assert!(!settings.state.dirty);

		settings.current.language = Some("cs".into());
		settings.current.notification_options.current_channel = true;
		settings.loaded = true;
		settings.apply(&mut ui);
		settings.observe(&ui);
		assert_eq!(ui.language, ui::i18n::Language::Czech);
		assert!(ui.notification_options.current_channel);
		assert!(!settings.state.touched);
		assert!(!settings.state.dirty);
	}

	#[test]
	fn legacy_preferences_without_voice_settings_keep_suppression_disabled() {
		let current: AppPreferences = serde_json::from_str("{}").unwrap();
		assert!(!current.voice_noise_suppression);
		assert!(current.voice_processing.is_none());
		let settings = Settings {
			current,
			..Default::default()
		};
		let mut ui = ui::MessagingUi::default();
		settings.apply(&mut ui);
		assert_eq!(
			ui.voice_processing.effective().suppression,
			model::voice_settings::NoiseSuppression::Off
		);
	}
}
