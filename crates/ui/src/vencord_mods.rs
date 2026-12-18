//! Native Rust implementations of ported Vencord plugins.
//!
//! Each mod replicates the upstream plugin's client-side behaviour in idiomatic Rust without
//! relying on a browser DOM or CSS injection. Every toggleable mod accepts [`ModState`] (or a
//! typed config/state struct) and is unit-tested in both enabled and disabled states.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

/// Whether an opt-in mod is active.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ModState {
	/// Mod is turned off; native/default client behaviour applies.
	#[default]
	Disabled,
	/// Mod is turned on; mod behaviour applies.
	Enabled,
}

impl ModState {
	/// Returns `true` when the mod is enabled.
	#[must_use]
	pub const fn is_enabled(self) -> bool {
		matches!(self, Self::Enabled)
	}
}

impl From<bool> for ModState {
	fn from(enabled: bool) -> Self {
		if enabled {
			Self::Enabled
		} else {
			Self::Disabled
		}
	}
}

// ============================================================================
// 1. Links, URLs & Search
// ============================================================================

/// `clearURLs`: strips tracking query parameters from outgoing message links.
#[must_use]
pub fn clear_urls(text: &str, state: ModState) -> Option<String> {
	if !state.is_enabled() {
		return None;
	}
	crate::clean_links::clean(text)
}

/// Supported reverse image search engines for `reverseImageSearch`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReverseImageEngine {
	GoogleLens,
	TinEye,
	SauceNao,
	Yandex,
	Iqdb,
}

impl ReverseImageEngine {
	/// All built-in engines in menu order.
	pub const ALL: &'static [Self] = &[
		Self::GoogleLens,
		Self::TinEye,
		Self::SauceNao,
		Self::Yandex,
		Self::Iqdb,
	];

	/// Display label for the context menu.
	#[must_use]
	pub const fn label(self) -> &'static str {
		match self {
			Self::GoogleLens => "Google Lens",
			Self::TinEye => "TinEye",
			Self::SauceNao => "SauceNAO",
			Self::Yandex => "Yandex",
			Self::Iqdb => "IQDB",
		}
	}
}

/// `reverseImageSearch`: builds reverse image search URLs for an image URL when enabled.
#[must_use]
pub fn reverse_image_search_urls(
	image_url: &str,
	state: ModState,
) -> Vec<(ReverseImageEngine, String)> {
	if !state.is_enabled() || image_url.trim().is_empty() {
		return Vec::new();
	}
	let encoded = percent_encode_component(image_url.trim());
	ReverseImageEngine::ALL
		.iter()
		.map(|&engine| {
			let url = match engine {
				ReverseImageEngine::GoogleLens => {
					format!("https://lens.google.com/uploadbyurl?url={encoded}")
				}
				ReverseImageEngine::TinEye => format!("https://tineye.com/search?url={encoded}"),
				ReverseImageEngine::SauceNao => {
					format!("https://saucenao.com/search.php?url={encoded}")
				}
				ReverseImageEngine::Yandex => {
					format!("https://yandex.com/images/search?rpt=imageview&url={encoded}")
				}
				ReverseImageEngine::Iqdb => format!("https://iqdb.org/?url={encoded}"),
			};
			(engine, url)
		})
		.collect()
}

/// Search engines supported by `replaceGoogleSearch`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SearchEngine {
	#[default]
	DuckDuckGo,
	Startpage,
	Kagi,
	Brave,
	Bing,
	Ecosia,
}

impl SearchEngine {
	/// Base search URL prefix ending at the query value.
	#[must_use]
	pub const fn query_prefix(self) -> &'static str {
		match self {
			Self::DuckDuckGo => "https://duckduckgo.com/?q=",
			Self::Startpage => "https://www.startpage.com/sp/search?query=",
			Self::Kagi => "https://kagi.com/search?q=",
			Self::Brave => "https://search.brave.com/search?q=",
			Self::Bing => "https://www.bing.com/search?q=",
			Self::Ecosia => "https://www.ecosia.org/search?q=",
		}
	}
}

/// `replaceGoogleSearch`: builds a web search URL using `engine` when enabled, or Google otherwise.
#[must_use]
pub fn search_url(query: &str, engine: SearchEngine, state: ModState) -> String {
	let encoded = percent_encode_component(query.trim());
	if !state.is_enabled() {
		return format!("https://www.google.com/search?q={encoded}");
	}
	format!("{}{}", engine.query_prefix(), encoded)
}

/// `noMaskedUrlPaste`: returns plain URL text instead of `[selection](url)` markdown when enabled.
#[must_use]
pub fn paste_url_with_selection(selected: &str, url: &str, state: ModState) -> String {
	let trimmed_url = url.trim();
	if state.is_enabled() || selected.trim().is_empty() {
		return trimmed_url.to_owned();
	}
	format!("[{selected}]({trimmed_url})")
}

/// `alwaysTrust`: returns whether link/file trust prompts should be skipped.
#[must_use]
pub const fn should_bypass_trust_prompt(state: ModState) -> bool {
	state.is_enabled()
}

/// `openInApp`: rewrites supported web URLs to their native URI schemes when enabled.
#[must_use]
pub fn rewrite_open_in_app(url: &str, state: ModState) -> Option<String> {
	if !state.is_enabled() {
		return None;
	}
	let trimmed = url.trim();
	if let Some(rest) = trimmed.strip_prefix("https://open.spotify.com/") {
		let path = rest.split('?').next().unwrap_or(rest).trim_matches('/');
		let parts: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
		if parts.len() >= 2 {
			return Some(format!("spotify:{}:{}", parts[0], parts[1]));
		}
	}
	if trimmed.starts_with("https://store.steampowered.com/")
		|| trimmed.starts_with("https://steamcommunity.com/")
	{
		return Some(format!("steam://openurl/{trimmed}"));
	}
	for host in [
		"https://discord.com/",
		"https://ptb.discord.com/",
		"https://canary.discord.com/",
	] {
		if let Some(rest) = trimmed.strip_prefix(host) {
			return Some(format!("discord://-/{rest}"));
		}
	}
	None
}

// ============================================================================
// 2. Composer, Text & Commands
// ============================================================================

/// A single replacement rule for `textReplace`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextReplaceRule {
	pub find: String,
	pub replace: String,
	pub only_whole_words: bool,
	pub case_sensitive: bool,
}

/// `textReplace`: applies ordered replacement rules to outgoing text when enabled.
#[must_use]
pub fn apply_text_replace(text: &str, rules: &[TextReplaceRule], state: ModState) -> String {
	if !state.is_enabled() || rules.is_empty() {
		return text.to_owned();
	}
	let mut current = text.to_owned();
	for rule in rules {
		if rule.find.is_empty() {
			continue;
		}
		current = replace_with_rule(&current, rule);
	}
	current
}

fn replace_with_rule(text: &str, rule: &TextReplaceRule) -> String {
	if rule.case_sensitive && !rule.only_whole_words {
		return text.replace(&rule.find, &rule.replace);
	}
	let haystack_cmp = if rule.case_sensitive {
		text.to_owned()
	} else {
		text.to_lowercase()
	};
	let needle_cmp = if rule.case_sensitive {
		rule.find.clone()
	} else {
		rule.find.to_lowercase()
	};
	if needle_cmp.is_empty() {
		return text.to_owned();
	}

	let mut out = String::with_capacity(text.len());
	let mut cursor = 0;
	while let Some(rel) = haystack_cmp[cursor..].find(&needle_cmp) {
		let start = cursor + rel;
		let end = start + needle_cmp.len();
		if end > text.len() || !text.is_char_boundary(start) || !text.is_char_boundary(end) {
			break;
		}
		let whole_ok = !rule.only_whole_words || is_word_boundary(text, start, end);
		if whole_ok {
			out.push_str(&text[cursor..start]);
			out.push_str(&rule.replace);
			cursor = end;
		} else {
			let next = text[start..]
				.chars()
				.next()
				.map_or(start + 1, |c| start + c.len_utf8());
			out.push_str(&text[cursor..next]);
			cursor = next;
		}
	}
	out.push_str(&text[cursor..]);
	out
}

fn is_word_boundary(text: &str, start: usize, end: usize) -> bool {
	let before_ok = text[..start]
		.chars()
		.next_back()
		.is_none_or(|c| !c.is_alphanumeric() && c != '_');
	let after_ok = text[end..]
		.chars()
		.next()
		.is_none_or(|c| !c.is_alphanumeric() && c != '_');
	before_ok && after_ok
}

/// Discord timestamp display styles for `sendTimestamps`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TimestampStyle {
	ShortTime,
	LongTime,
	ShortDate,
	LongDate,
	#[default]
	ShortDateTime,
	LongDateTime,
	Relative,
}

impl TimestampStyle {
	/// Single-letter Discord format code.
	#[must_use]
	pub const fn code(self) -> char {
		match self {
			Self::ShortTime => 't',
			Self::LongTime => 'T',
			Self::ShortDate => 'd',
			Self::LongDate => 'D',
			Self::ShortDateTime => 'f',
			Self::LongDateTime => 'F',
			Self::Relative => 'R',
		}
	}
}

/// `sendTimestamps`: formats a Unix timestamp (seconds) into `<t:unix:style>` when enabled.
#[must_use]
pub fn format_discord_timestamp(
	unix_seconds: i64,
	style: TimestampStyle,
	state: ModState,
) -> Option<String> {
	if !state.is_enabled() {
		return None;
	}
	Some(format!("<t:{unix_seconds}:{}>", style.code()))
}

/// `sendTimestamps`: parses a relative offset like `+5m`, `+2h`, `-1d` against `now_unix_seconds`.
#[must_use]
pub fn parse_relative_timestamp(
	spec: &str,
	now_unix_seconds: i64,
	style: TimestampStyle,
	state: ModState,
) -> Option<String> {
	if !state.is_enabled() {
		return None;
	}
	let trimmed = spec.trim();
	if trimmed.len() < 2 {
		return None;
	}
	let (sign, rest) = match trimmed.as_bytes()[0] {
		b'+' => (1_i64, &trimmed[1..]),
		b'-' => (-1_i64, &trimmed[1..]),
		_ => return None,
	};
	let (num_str, multiplier) = match rest.chars().last()? {
		's' => (&rest[..rest.len() - 1], 1_i64),
		'm' => (&rest[..rest.len() - 1], 60_i64),
		'h' => (&rest[..rest.len() - 1], 3_600_i64),
		'd' => (&rest[..rest.len() - 1], 86_400_i64),
		_ => return None,
	};
	let amount: i64 = num_str.parse().ok()?;
	let target =
		now_unix_seconds.checked_add(sign.checked_mul(amount)?.checked_mul(multiplier)?)?;
	format_discord_timestamp(target, style, state)
}

/// A user-defined text command for `customCommands`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustomCommand {
	pub name: String,
	pub template: String,
}

/// `customCommands`: expands `/name args` against registered commands when enabled.
#[must_use]
pub fn expand_custom_command(
	input: &str,
	commands: &[CustomCommand],
	user_name: &str,
	channel_name: &str,
	state: ModState,
) -> Option<String> {
	if !state.is_enabled() {
		return None;
	}
	let trimmed = input.trim();
	let rest = trimmed.strip_prefix('/')?;
	let (cmd_name, args) = match rest.split_once(char::is_whitespace) {
		Some((name, tail)) => (name, tail.trim()),
		None => (rest, ""),
	};
	let cmd = commands
		.iter()
		.find(|c| c.name.eq_ignore_ascii_case(cmd_name))?;
	Some(
		cmd.template
			.replace("{args}", args)
			.replace("{user}", user_name)
			.replace("{channel}", channel_name),
	)
}

/// `previewMessage`: returns whether the live message preview pane should be shown.
#[must_use]
pub fn should_show_message_preview(draft: &str, state: ModState) -> bool {
	state.is_enabled() && !draft.trim().is_empty()
}

/// `quickMention`: formats a user mention token to insert into the composer.
#[must_use]
pub fn format_quick_mention(user_id: u64, state: ModState) -> Option<String> {
	if !state.is_enabled() {
		return None;
	}
	Some(format!("<@{user_id}> "))
}

/// `gifPaste`: returns `true` when picking a GIF should insert its URL into the composer instead of sending.
#[must_use]
pub const fn should_paste_gif_link(state: ModState) -> bool {
	state.is_enabled()
}

/// `stickerPaste`: returns `true` when picking a sticker should insert its link into the composer instead of sending.
#[must_use]
pub const fn should_paste_sticker_link(state: ModState) -> bool {
	state.is_enabled()
}

// ============================================================================
// 3. Attachments, Media & Embeds
// ============================================================================

/// `anonymiseFileNames`: rewrites an upload filename to an anonymous name preserving its extension.
#[must_use]
pub fn anonymise_file_name(original: &str, salt: u64, state: ModState) -> String {
	if !state.is_enabled() {
		return original.to_owned();
	}
	let hash = fnv1a_64(original.as_bytes()) ^ salt;
	let stem = format!("{hash:012x}");
	match original.rsplit_once('.') {
		Some((_, ext)) if !ext.is_empty() && ext.len() <= 16 && !ext.contains(['/', '\\']) => {
			format!("{stem}.{ext}")
		}
		_ => stem,
	}
}

/// Upload button click behaviour for `betterUploadButton`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UploadButtonAction {
	OpenFilePicker,
	OpenMenu,
}

/// `betterUploadButton`: maps primary vs secondary click to picker or menu.
#[must_use]
pub const fn upload_button_action(is_secondary_click: bool, state: ModState) -> UploadButtonAction {
	if !state.is_enabled() {
		return UploadButtonAction::OpenMenu;
	}
	if is_secondary_click {
		UploadButtonAction::OpenMenu
	} else {
		UploadButtonAction::OpenFilePicker
	}
}

/// `biggerStreamPreview`: doubles stream preview dimensions, clamped to source size, when enabled.
#[must_use]
pub fn stream_preview_size(base: [u32; 2], source: Option<[u32; 2]>, state: ModState) -> [u32; 2] {
	if !state.is_enabled() {
		return base;
	}
	let doubled = [base[0].saturating_mul(2), base[1].saturating_mul(2)];
	match source {
		Some([max_w, max_h]) => [doubled[0].min(max_w), doubled[1].min(max_h)],
		None => doubled,
	}
}

/// `betterGifPicker`: default tab opened when the GIF picker launches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GifPickerTab {
	Trending,
	Favorites,
}

/// `betterGifPicker`: opens Favorites first when enabled, Trending when disabled.
#[must_use]
pub const fn default_gif_picker_tab(state: ModState) -> GifPickerTab {
	if state.is_enabled() {
		GifPickerTab::Favorites
	} else {
		GifPickerTab::Trending
	}
}

/// `betterGifAltText`: derives descriptive alt text from a GIF URL or filename when enabled.
#[must_use]
pub fn gif_alt_text(existing_alt: Option<&str>, url: &str, state: ModState) -> String {
	if !state.is_enabled() {
		return existing_alt.unwrap_or("GIF").to_owned();
	}
	if let Some(alt) = existing_alt
		.map(str::trim)
		.filter(|s| !s.is_empty() && *s != "GIF")
	{
		return alt.to_owned();
	}
	let path = url.split('?').next().unwrap_or(url);
	let segment = path.rsplit('/').next().unwrap_or("");
	let stem = segment.rsplit_once('.').map_or(segment, |(s, _)| s);
	let cleaned = stem.replace(['-', '_'], " ").trim().to_owned();
	if cleaned.is_empty() {
		"GIF".to_owned()
	} else {
		format!("GIF: {cleaned}")
	}
}

/// `blurNsfw`: returns whether an attachment in an NSFW channel should render blurred.
#[must_use]
pub const fn should_blur_nsfw(is_nsfw_channel: bool, is_hovered: bool, state: ModState) -> bool {
	state.is_enabled() && is_nsfw_channel && !is_hovered
}

/// `noMosaic`: returns `true` when image attachments should render stacked instead of a mosaic grid.
#[must_use]
pub const fn should_disable_mosaic(state: ModState) -> bool {
	state.is_enabled()
}

/// `imageLink`: returns `true` when bare image URLs should stay visible above their embeds.
#[must_use]
pub const fn should_keep_image_links(state: ModState) -> bool {
	state.is_enabled()
}

/// `unsuppressEmbeds`: returns `true` when the message context menu should offer unsuppressing embeds.
#[must_use]
pub const fn can_unsuppress_embeds(has_suppressed_embeds: bool, state: ModState) -> bool {
	state.is_enabled() && has_suppressed_embeds
}

/// Per-session tracker for `hideAttachments`.
#[derive(Debug, Default)]
pub struct HiddenAttachments {
	hidden_messages: BTreeSet<u64>,
}

impl HiddenAttachments {
	/// Creates an empty tracker.
	#[must_use]
	pub fn new() -> Self {
		Self::default()
	}

	/// Toggles attachment visibility for `message_id` when enabled.
	pub fn toggle(&mut self, message_id: u64, state: ModState) {
		if !state.is_enabled() {
			return;
		}
		if !self.hidden_messages.insert(message_id) {
			self.hidden_messages.remove(&message_id);
		}
	}

	/// Whether attachments/embeds on `message_id` are hidden.
	#[must_use]
	pub fn is_hidden(&self, message_id: u64, state: ModState) -> bool {
		state.is_enabled() && self.hidden_messages.contains(&message_id)
	}
}

/// `viewIcons`: builds full-resolution Discord CDN URLs for avatars, banners, and guild icons.
#[must_use]
pub fn cdn_user_avatar_url(user_id: u64, avatar_hash: &str, state: ModState) -> Option<String> {
	if !state.is_enabled() || avatar_hash.is_empty() {
		return None;
	}
	let ext = if avatar_hash.starts_with("a_") {
		"gif"
	} else {
		"png"
	};
	Some(format!(
		"https://cdn.discordapp.com/avatars/{user_id}/{avatar_hash}.{ext}?size=4096"
	))
}

/// `viewIcons`: builds full-resolution Discord CDN URL for a guild icon.
#[must_use]
pub fn cdn_guild_icon_url(guild_id: u64, icon_hash: &str, state: ModState) -> Option<String> {
	if !state.is_enabled() || icon_hash.is_empty() {
		return None;
	}
	let ext = if icon_hash.starts_with("a_") {
		"gif"
	} else {
		"png"
	};
	Some(format!(
		"https://cdn.discordapp.com/icons/{guild_id}/{icon_hash}.{ext}?size=4096"
	))
}

// ============================================================================
// 4. Messages, Timeline & Reactions
// ============================================================================

/// Lightweight message view for `viewRaw`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawMessageInput<'a> {
	pub message_id: u64,
	pub channel_id: u64,
	pub author_id: u64,
	pub content: &'a str,
	pub attachment_urls: &'a [&'a str],
}

/// `viewRaw`: formats a structured raw inspection summary for a message when enabled.
#[must_use]
pub fn format_raw_message(msg: &RawMessageInput<'_>, state: ModState) -> Option<String> {
	if !state.is_enabled() {
		return None;
	}
	let mut out = String::new();
	let _ = writeln!(out, "message_id: {}", msg.message_id);
	let _ = writeln!(out, "channel_id: {}", msg.channel_id);
	let _ = writeln!(out, "author_id: {}", msg.author_id);
	let _ = writeln!(out, "content:\n{}", msg.content);
	if !msg.attachment_urls.is_empty() {
		let _ = writeln!(out, "attachments:");
		for url in msg.attachment_urls {
			let _ = writeln!(out, "  - {url}");
		}
	}
	Some(out)
}

/// Double-click action resolved by `messageClickActions`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MessageDoubleClickAction {
	None,
	EditOwn,
	ReplyOther,
}

/// `messageClickActions`: double-clicking blank message space edits own or replies to others.
#[must_use]
pub const fn message_double_click_action(
	is_own_message: bool,
	state: ModState,
) -> MessageDoubleClickAction {
	if !state.is_enabled() {
		return MessageDoubleClickAction::None;
	}
	if is_own_message {
		MessageDoubleClickAction::EditOwn
	} else {
		MessageDoubleClickAction::ReplyOther
	}
}

/// `noBlockedMessages`: filters out messages authored by blocked users when enabled.
#[must_use]
pub fn should_hide_blocked_message(is_author_blocked: bool, state: ModState) -> bool {
	state.is_enabled() && is_author_blocked
}

/// `noUnblockToJump`: allows jumping to a blocked message without prompting to unblock.
#[must_use]
pub const fn should_allow_jump_without_unblock(state: ModState) -> bool {
	state.is_enabled()
}

/// `showAllMessageButtons`: always shows all message toolbar buttons without holding Shift.
#[must_use]
pub const fn should_show_all_message_buttons(shift_held: bool, state: ModState) -> bool {
	state.is_enabled() || shift_held
}

pub(crate) const MAX_QUICK_REACTIONS: usize = 20;

/// Serializes every test that mutates a process-wide preference flag.
///
/// The flags are globals (`markdown::set_fix_codeblock_gap`, `timeline::set_valid_user`,
/// `typing::set_animate`, ...) because the code that reads them sits far below the code that
/// owns the preference. Cargo runs a crate's tests on parallel threads, so two tests that
/// each set a flag to its own value observe each other's unless they take turns. Serially
/// running the mutators keeps every assertion about what a flag was.
#[cfg(test)]
pub(crate) static FLAG_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// `moreQuickReactions`: returns the maximum number of quick reaction buttons on a message.
#[must_use]
pub const fn quick_reaction_limit(custom_limit: usize, state: ModState) -> usize {
	if !state.is_enabled() {
		return 3;
	}
	if custom_limit == 0 {
		6
	} else if custom_limit > MAX_QUICK_REACTIONS {
		MAX_QUICK_REACTIONS
	} else {
		custom_limit
	}
}

/// Discord epoch in milliseconds (2015-01-01T00:00:00Z).
const DISCORD_EPOCH_MS: u64 = 1_420_070_400_000;

/// Latency classification for `messageLatency`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LatencyTier {
	Normal,
	Elevated,
	High,
}

/// `messageLatency`: computes send-to-receive delta in ms from a Discord snowflake ID.
#[must_use]
pub fn message_latency_ms(
	message_id: u64,
	received_unix_ms: u64,
	state: ModState,
) -> Option<(u64, LatencyTier)> {
	if !state.is_enabled() {
		return None;
	}
	let sent_ms = (message_id >> 22).saturating_add(DISCORD_EPOCH_MS);
	let delta = received_unix_ms.saturating_sub(sent_ms);
	let tier = if delta >= 2_000 {
		LatencyTier::High
	} else if delta >= 500 {
		LatencyTier::Elevated
	} else {
		LatencyTier::Normal
	};
	Some((delta, tier))
}

/// `mentionAvatars`: returns whether inline avatars should render beside `@user` mentions.
#[must_use]
pub const fn should_show_mention_avatars(state: ModState) -> bool {
	state.is_enabled()
}

// ============================================================================
// 5. Users, Profiles, Roles & Relationships
// ============================================================================

/// `noProfileThemes`: strips custom profile theme colors when enabled.
#[must_use]
pub const fn effective_profile_theme(
	custom_colors: Option<[u32; 2]>,
	state: ModState,
) -> Option<[u32; 2]> {
	if state.is_enabled() {
		None
	} else {
		custom_colors
	}
}

/// `ircColors`: deterministic RGB color derived from a user ID (like IRC clients).
#[must_use]
pub fn irc_user_color(user_id: u64, state: ModState) -> Option<[u8; 3]> {
	if !state.is_enabled() {
		return None;
	}
	let hash = fnv1a_64(&user_id.to_le_bytes());
	let hue = (hash % 360) as f32;
	Some(hsl_to_rgb(hue, 0.65, 0.62))
}

/// Presence dot shape for `colorSighted`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PresenceShape {
	Circle,
	CrescentMoon,
	DoNotDisturbBar,
	HollowRing,
}

/// User status kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PresenceKind {
	Online,
	Idle,
	Dnd,
	Offline,
}

/// `colorSighted`: replaces colorblind-distinct status icons with plain circles when enabled.
#[must_use]
pub const fn presence_shape(kind: PresenceKind, state: ModState) -> PresenceShape {
	if state.is_enabled() {
		return PresenceShape::Circle;
	}
	match kind {
		PresenceKind::Online => PresenceShape::Circle,
		PresenceKind::Idle => PresenceShape::CrescentMoon,
		PresenceKind::Dnd => PresenceShape::DoNotDisturbBar,
		PresenceKind::Offline => PresenceShape::HollowRing,
	}
}

/// `showTimeoutDuration`: formats remaining communication timeout duration when enabled.
#[must_use]
pub fn format_timeout_remaining(remaining_seconds: i64, state: ModState) -> Option<String> {
	if !state.is_enabled() || remaining_seconds <= 0 {
		return None;
	}
	let secs = remaining_seconds as u64;
	let days = secs / 86_400;
	let hours = (secs % 86_400) / 3_600;
	let mins = (secs % 3_600) / 60;
	let rem_secs = secs % 60;
	let text = if days > 0 {
		format!("{days}d {hours}h")
	} else if hours > 0 {
		format!("{hours}h {mins}m")
	} else if mins > 0 {
		format!("{mins}m {rem_secs}s")
	} else {
		format!("{rem_secs}s")
	};
	Some(text)
}

/// `userMessagesPronouns`: extracts common pronoun tokens from a user bio or custom field.
#[must_use]
pub fn extract_pronouns(bio: &str, state: ModState) -> Option<String> {
	if !state.is_enabled() {
		return None;
	}
	const KNOWN: &[&str] = &[
		"she/her",
		"he/him",
		"they/them",
		"she/they",
		"he/they",
		"they/she",
		"they/he",
		"any/all",
		"it/its",
	];
	let lower = bio.to_lowercase();
	for pattern in KNOWN {
		if lower.contains(pattern) {
			return Some((*pattern).to_owned());
		}
	}
	None
}

/// `forceOwnerCrown`: always shows the owner crown regardless of member count or hoisted roles.
#[must_use]
pub const fn should_show_owner_crown(
	is_owner: bool,
	default_visible: bool,
	state: ModState,
) -> bool {
	if !is_owner {
		return false;
	}
	state.is_enabled() || default_visible
}

/// `betterRoleDot`: allows showing both the colored role dot and colored username, and formats hex copy.
#[must_use]
pub fn role_dot_hex(rgb: u32, state: ModState) -> Option<String> {
	if !state.is_enabled() {
		return None;
	}
	Some(format!("#{:06x}", rgb & 0x00FF_FFFF))
}

/// `showMeYourName`: formats display name alongside username (`Nick (@handle)`).
#[must_use]
pub fn format_display_with_username(display_name: &str, username: &str, state: ModState) -> String {
	if !state.is_enabled() || display_name.eq_ignore_ascii_case(username) {
		return display_name.to_owned();
	}
	format!("{display_name} (@{username})")
}

/// A pending friend request entry for `sortFriendRequests`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FriendRequestEntry {
	pub user_id: u64,
	pub username: String,
	pub received_unix_ms: u64,
}

/// `sortFriendRequests`: sorts incoming friend requests newest-first when enabled.
pub fn sort_friend_requests(entries: &mut [FriendRequestEntry], state: ModState) {
	if !state.is_enabled() {
		return;
	}
	entries.sort_by(|a, b| {
		b.received_unix_ms
			.cmp(&a.received_unix_ms)
			.then_with(|| a.user_id.cmp(&b.user_id))
	});
}

/// `fakeProfileThemes`: encodes `[#RRGGBB,#RRGGBB]` into invisible Unicode Tag characters (`U+E0000..U+E007F`).
#[must_use]
pub fn encode_3y3_theme(primary_rgb: u32, accent_rgb: u32, state: ModState) -> Option<String> {
	if !state.is_enabled() {
		return None;
	}
	let raw = format!(
		"[#{:06x},#{:06x}]",
		primary_rgb & 0x00FF_FFFF,
		accent_rgb & 0x00FF_FFFF
	);
	let mut encoded = String::with_capacity(raw.len() * 4);
	for b in raw.bytes() {
		if let Some(ch) = char::from_u32(0xE0000 + u32::from(b)) {
			encoded.push(ch);
		}
	}
	Some(encoded)
}

/// `fakeProfileThemes`: decodes `[#RRGGBB,#RRGGBB]` from 3y3 invisible Unicode Tag characters in a bio.
#[must_use]
pub fn decode_3y3_theme(bio: &str, state: ModState) -> Option<[u32; 2]> {
	if !state.is_enabled() {
		return None;
	}
	let ascii: String = bio
		.chars()
		.filter_map(|c| {
			let cp = c as u32;
			if (0xE0020..=0xE007E).contains(&cp) {
				Some((cp - 0xE0000) as u8 as char)
			} else {
				None
			}
		})
		.collect();
	let inner = ascii.strip_prefix('[')?.strip_suffix(']')?;
	let (left, right) = inner.split_once(',')?;
	let p = u32::from_str_radix(left.strip_prefix('#')?, 16).ok()?;
	let a = u32::from_str_radix(right.strip_prefix('#')?, 16).ok()?;
	Some([p, a])
}

// ============================================================================
// 6. Servers, Folders, Forums & Permissions
// ============================================================================

/// `betterFolders`: collapses other expanded folders when one is opened.
pub fn toggle_folder_with_single_open(expanded: &mut Vec<u64>, folder_id: u64, state: ModState) {
	if let Some(pos) = expanded.iter().position(|&id| id == folder_id) {
		expanded.remove(pos);
		return;
	}
	if state.is_enabled() {
		expanded.clear();
	}
	expanded.push(folder_id);
}

/// Forum layout mode for `overrideForumDefaults`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ForumLayout {
	List,
	Gallery,
}

/// Forum sort order for `overrideForumDefaults`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ForumSortOrder {
	LatestActivity,
	CreationDate,
}

/// `overrideForumDefaults`: overrides server forum layout/sort when enabled.
#[must_use]
pub const fn effective_forum_defaults(
	server_layout: ForumLayout,
	server_sort: ForumSortOrder,
	override_layout: ForumLayout,
	override_sort: ForumSortOrder,
	state: ModState,
) -> (ForumLayout, ForumSortOrder) {
	if state.is_enabled() {
		(override_layout, override_sort)
	} else {
		(server_layout, server_sort)
	}
}

/// `memberCount`: formats compact member counts (`1.2k`, `42`) when enabled.
#[must_use]
pub fn format_member_count(online: u32, total: u32, state: ModState) -> Option<String> {
	if !state.is_enabled() {
		return None;
	}
	Some(format!(
		"{} online / {} members",
		compact_count(online),
		compact_count(total)
	))
}

fn compact_count(n: u32) -> String {
	if n >= 1_000_000 {
		format!("{:.1}M", f64::from(n) / 1_000_000.0)
	} else if n >= 1_000 {
		format!("{:.1}k", f64::from(n) / 1_000.0)
	} else {
		n.to_string()
	}
}

/// Discord permission bitflags decoded by `permissionsViewer`.
const PERMISSION_FLAGS: &[(u64, &str)] = &[
	(1 << 0, "CREATE_INSTANT_INVITE"),
	(1 << 1, "KICK_MEMBERS"),
	(1 << 2, "BAN_MEMBERS"),
	(1 << 3, "ADMINISTRATOR"),
	(1 << 4, "MANAGE_CHANNELS"),
	(1 << 5, "MANAGE_GUILD"),
	(1 << 6, "ADD_REACTIONS"),
	(1 << 7, "VIEW_AUDIT_LOG"),
	(1 << 10, "VIEW_CHANNEL"),
	(1 << 11, "SEND_MESSAGES"),
	(1 << 13, "MANAGE_MESSAGES"),
	(1 << 14, "EMBED_LINKS"),
	(1 << 15, "ATTACH_FILES"),
	(1 << 16, "READ_MESSAGE_HISTORY"),
	(1 << 17, "MENTION_EVERYONE"),
	(1 << 20, "CONNECT"),
	(1 << 21, "SPEAK"),
	(1 << 22, "MUTE_MEMBERS"),
	(1 << 23, "DEAFEN_MEMBERS"),
	(1 << 24, "MOVE_MEMBERS"),
	(1 << 26, "CHANGE_NICKNAME"),
	(1 << 27, "MANAGE_NICKNAMES"),
	(1 << 28, "MANAGE_ROLES"),
	(1 << 29, "MANAGE_WEBHOOKS"),
	(1 << 40, "MODERATE_MEMBERS"),
];

/// `permissionsViewer`: decodes a Discord 64-bit permission bitfield into flag names.
#[must_use]
pub fn decode_permissions(bitfield: u64, state: ModState) -> Vec<&'static str> {
	if !state.is_enabled() {
		return Vec::new();
	}
	PERMISSION_FLAGS
		.iter()
		.filter_map(|&(bit, name)| ((bitfield & bit) == bit).then_some(name))
		.collect()
}

/// `favEmojiFirst`: sorts favorite emoji before non-favorites while preserving relative order.
pub fn sort_favorite_emojis_first<T, F>(items: &mut [T], is_favorite: F, state: ModState)
where
	F: Fn(&T) -> bool,
{
	if !state.is_enabled() {
		return;
	}
	items.sort_by_key(|item| !is_favorite(item));
}

// ============================================================================
// 7. Notifications, Typing, Presence & Voice
// ============================================================================

/// `noPendingCount`: suppresses pending friend/request badge count to 0 when enabled.
#[must_use]
pub const fn effective_pending_count(actual_count: usize, state: ModState) -> usize {
	if state.is_enabled() { 0 } else { actual_count }
}

/// Per-channel DM alert limiter for `onePingPerDM`.
#[derive(Debug, Default)]
pub struct OnePingPerDmTracker {
	alerted_channels: BTreeSet<u64>,
}

impl OnePingPerDmTracker {
	/// Creates a new tracker.
	#[must_use]
	pub fn new() -> Self {
		Self::default()
	}

	/// Returns `true` if a sound/notification should fire for `channel_id`.
	pub fn should_alert(&mut self, channel_id: u64, state: ModState) -> bool {
		if !state.is_enabled() {
			return true;
		}
		self.alerted_channels.insert(channel_id)
	}

	/// Resets the alert gate when the user reads `channel_id`.
	pub fn mark_read(&mut self, channel_id: u64) {
		self.alerted_channels.remove(&channel_id);
	}
}

/// `silentTyping`: returns `true` when outbound typing indicators should be suppressed.
#[must_use]
pub const fn should_suppress_typing_broadcast(state: ModState) -> bool {
	state.is_enabled()
}

/// `typingTweaks`: returns whether role colors and avatars should appear in the typing indicator.
#[must_use]
pub const fn should_style_typing_users(state: ModState) -> bool {
	state.is_enabled()
}

/// `disableCallIdle`: returns `true` when 3-minute DM call idle kick should be prevented.
#[must_use]
pub const fn should_prevent_call_idle_kick(state: ModState) -> bool {
	state.is_enabled()
}

/// `customIdle`: computes whether the client should enter idle state given `idle_ms`.
#[must_use]
pub const fn is_user_idle(idle_ms: u64, custom_threshold_ms: Option<u64>, state: ModState) -> bool {
	const DEFAULT_IDLE_MS: u64 = 600_000;
	if !state.is_enabled() {
		return idle_ms >= DEFAULT_IDLE_MS;
	}
	match custom_threshold_ms {
		Some(limit) => idle_ms >= limit,
		None => false,
	}
}

/// `streamerModeOnStream`: returns whether streamer mode should automatically activate.
#[must_use]
pub const fn should_enable_streamer_mode(is_streaming: bool, state: ModState) -> bool {
	state.is_enabled() && is_streaming
}

/// `vcDoubleClick`: returns whether joining a voice channel requires a double-click.
#[must_use]
pub const fn should_join_vc(is_double_click: bool, state: ModState) -> bool {
	if state.is_enabled() {
		is_double_click
	} else {
		true
	}
}

// ============================================================================
// 8. Client Tweaks & UX
// ============================================================================

/// `noOnboardingDelay`: returns `0` ms delay when enabled, or the default prompt delay when disabled.
#[must_use]
pub const fn onboarding_prompt_delay_ms(default_ms: u64, state: ModState) -> u64 {
	if state.is_enabled() { 0 } else { default_ms }
}

/// `noF1`: returns `true` when the F1 help shortcut should be ignored.
#[must_use]
pub const fn should_ignore_f1_help(state: ModState) -> bool {
	state.is_enabled()
}

// ============================================================================
// 9. Batch 3: Remaining Portable Vencord Mods
// ============================================================================

/// `accountPanelServerProfile`: resolves guild ID for server-profile inspection on right-click.
#[must_use]
pub const fn account_panel_profile_guild(
	current_guild_id: Option<u64>,
	state: ModState,
) -> Option<u64> {
	if state.is_enabled() {
		current_guild_id
	} else {
		None
	}
}

/// `addAttachments`: returns whether new attachments can be added while editing a message.
#[must_use]
pub const fn can_add_attachments_on_edit(state: ModState) -> bool {
	state.is_enabled()
}

/// `arRPC.web`: parses a local Rich Presence JSON snippet `(name, details)` when enabled.
#[must_use]
pub fn parse_arrpc_activity(json_line: &str, state: ModState) -> Option<(String, String)> {
	if !state.is_enabled() {
		return None;
	}
	let name = extract_json_string_field(json_line, "name")?;
	let details = extract_json_string_field(json_line, "details").unwrap_or_default();
	Some((name, details))
}

fn extract_json_string_field(json: &str, key: &str) -> Option<String> {
	let needle = format!("\"{key}\"");
	let idx = json.find(&needle)?;
	let after_key = &json[idx + needle.len()..];
	let colon = after_key.find(':')?;
	let rest = after_key[colon + 1..].trim_start();
	let inner = rest.strip_prefix('"')?;
	let end = inner.find('"')?;
	Some(inner[..end].to_owned())
}

/// `autoDndWhilePlaying.discordDesktop`: computes effective status when a game is running.
#[must_use]
pub const fn auto_status_while_playing(
	previous_status: PresenceKind,
	is_playing_game: bool,
	target_status: PresenceKind,
	state: ModState,
) -> PresenceKind {
	if state.is_enabled() && is_playing_game {
		target_status
	} else {
		previous_status
	}
}

/// `betterRoleContext`: builds role context actions (hex color and CDN role icon URL).
#[must_use]
pub fn role_context_info(
	role_id: u64,
	color_rgb: u32,
	icon_hash: Option<&str>,
	state: ModState,
) -> Option<(String, Option<String>)> {
	if !state.is_enabled() {
		return None;
	}
	let hex = format!("#{:06x}", color_rgb & 0x00FF_FFFF);
	let icon_url = icon_hash
		.filter(|h| !h.is_empty())
		.map(|h| format!("https://cdn.discordapp.com/role-icons/{role_id}/{h}.png?size=256"));
	Some((hex, icon_url))
}

/// `betterSessions`: tracks custom session labels and detects new session IDs.
#[derive(Debug, Default)]
pub struct SessionTracker {
	known_ids: BTreeSet<u64>,
	labels: BTreeMap<u64, String>,
}

impl SessionTracker {
	/// Creates an empty session tracker.
	#[must_use]
	pub fn new() -> Self {
		Self::default()
	}

	/// Assigns a custom name to `session_id` when enabled.
	pub fn set_label(&mut self, session_id: u64, label: &str, state: ModState) {
		if state.is_enabled() {
			self.labels.insert(session_id, label.to_owned());
		}
	}

	/// Returns the custom label if enabled and set.
	#[must_use]
	pub fn label(&self, session_id: u64, state: ModState) -> Option<&str> {
		if state.is_enabled() {
			self.labels.get(&session_id).map(String::as_str)
		} else {
			None
		}
	}

	/// Records `session_id` and returns `true` if it is newly seen while enabled.
	pub fn register_session(&mut self, session_id: u64, state: ModState) -> bool {
		if !state.is_enabled() {
			return false;
		}
		self.known_ids.insert(session_id)
	}
}

/// `betterSettings`: disables settings open/close fade animation and enables quick search.
#[must_use]
pub const fn settings_animation_ms(default_ms: u64, state: ModState) -> u64 {
	if state.is_enabled() { 0 } else { default_ms }
}

/// `clientTheme`: computes `(surface_rgb, accent_rgb)` from a base RGB color when enabled.
#[must_use]
pub const fn client_theme_palette(
	base_rgb: [u8; 3],
	state: ModState,
) -> Option<([u8; 3], [u8; 3])> {
	if !state.is_enabled() {
		return None;
	}
	let surface = [base_rgb[0] / 6, base_rgb[1] / 6, base_rgb[2] / 6];
	Some((surface, base_rgb))
}

/// `consoleJanitor`: filters noisy diagnostic log lines when enabled.
#[must_use]
pub fn should_suppress_log_line(line: &str, state: ModState) -> bool {
	state.is_enabled() && client_core::runlog::is_noise_line(line)
}

/// `copyFileContents`: checks if a filename is a text file and returns bounded copyable text.
#[must_use]
pub fn extract_copyable_text_file<'a>(
	filename: &str,
	bytes: &'a [u8],
	state: ModState,
) -> Option<&'a str> {
	if !state.is_enabled() || bytes.len() > 256 * 1024 {
		return None;
	}
	let ext = filename.rsplit('.').next()?.to_ascii_lowercase();
	let is_text = matches!(
		ext.as_str(),
		"txt" | "md" | "rs" | "json" | "toml" | "yaml" | "yml" | "log" | "py" | "js" | "ts"
	);
	if !is_text {
		return None;
	}
	std::str::from_utf8(bytes).ok()
}

/// `dearrow`: normalizes sensationalist YouTube titles when enabled.
#[must_use]
pub fn dearrow_title(title: &str, state: ModState) -> String {
	if !state.is_enabled() {
		return title.to_owned();
	}
	let trimmed = title.trim().trim_end_matches(['!', '?']);
	let mut out = String::with_capacity(trimmed.len());
	let mut first = true;
	for ch in trimmed.chars() {
		if first {
			for up in ch.to_uppercase() {
				out.push(up);
			}
			first = false;
		} else {
			for low in ch.to_lowercase() {
				out.push(low);
			}
		}
	}
	out
}

/// `experiments`: local experiment bucket overrides.
#[derive(Debug, Default)]
pub struct ExperimentOverrides {
	buckets: BTreeMap<String, i32>,
}

impl ExperimentOverrides {
	/// Creates an empty override map.
	#[must_use]
	pub fn new() -> Self {
		Self::default()
	}

	/// Sets a local experiment bucket override.
	pub fn set(&mut self, id: &str, bucket: i32) {
		self.buckets.insert(id.to_owned(), bucket);
	}

	/// Reads the effective bucket when enabled, or `None` when disabled.
	#[must_use]
	pub fn get(&self, id: &str, state: ModState) -> Option<i32> {
		if state.is_enabled() {
			self.buckets.get(id).copied()
		} else {
			None
		}
	}
}

/// `expressionCloner`: builds CDN source URL for cloning an emoji or sticker.
#[must_use]
pub fn expression_clone_url(
	id: u64,
	is_sticker: bool,
	animated: bool,
	state: ModState,
) -> Option<String> {
	if !state.is_enabled() {
		return None;
	}
	let ext = if animated { "gif" } else { "png" };
	let kind = if is_sticker { "stickers" } else { "emojis" };
	Some(format!(
		"https://cdn.discordapp.com/{kind}/{id}.{ext}?size=512"
	))
}

/// `fixSpotifyEmbeds.desktop`: scales Spotify embed volume when enabled.
#[must_use]
pub const fn spotify_embed_volume_percent(custom_percent: u8, state: ModState) -> u8 {
	if !state.is_enabled() {
		return 100;
	}
	if custom_percent > 100 {
		100
	} else {
		custom_percent
	}
}

/// `fixYoutubeEmbeds.desktop`: rewrites YouTube watch URLs to `youtube-nocookie.com/embed/<id>`.
#[must_use]
pub fn youtube_nocookie_embed_url(url: &str, state: ModState) -> Option<String> {
	if !state.is_enabled() {
		return None;
	}
	let id = url
		.split("v=")
		.nth(1)
		.map(|s| s.split('&').next().unwrap_or(s))
		.or_else(|| {
			url.strip_prefix("https://youtu.be/")
				.map(|s| s.split('?').next().unwrap_or(s))
		})?;
	if id.is_empty() {
		return None;
	}
	Some(format!("https://www.youtube-nocookie.com/embed/{id}"))
}

/// Action parsed by `friendInvites`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FriendInviteCommand {
	Create,
	View,
	Revoke,
}

/// `friendInvites`: parses `/create friend invite`, `/view friend invites`, `/revoke friend invites`.
#[must_use]
pub fn parse_friend_invite_command(input: &str, state: ModState) -> Option<FriendInviteCommand> {
	if !state.is_enabled() {
		return None;
	}
	match input.trim().to_ascii_lowercase().as_str() {
		"/create friend invite" => Some(FriendInviteCommand::Create),
		"/view friend invites" => Some(FriendInviteCommand::View),
		"/revoke friend invites" => Some(FriendInviteCommand::Revoke),
		_ => None,
	}
}

/// `fullSearchContext`: returns whether full message context actions appear in search results.
#[must_use]
pub const fn should_show_full_search_context(state: ModState) -> bool {
	state.is_enabled()
}

/// `fullUserInChatbox`: returns whether composer `@user` pills support click/context actions.
#[must_use]
pub const fn should_enable_chatbox_user_actions(state: ModState) -> bool {
	state.is_enabled()
}

/// `gameActivityToggle`: toggles game activity (primary) or Spotify activity (secondary).
pub fn toggle_activity_sharing(
	game_sharing: &mut bool,
	spotify_sharing: &mut bool,
	is_secondary_click: bool,
	state: ModState,
) {
	if !state.is_enabled() {
		return;
	}
	if is_secondary_click {
		*spotify_sharing = !*spotify_sharing;
	} else {
		*game_sharing = !*game_sharing;
	}
}

/// GIF provider choice for `gifProviderSwitcher`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GifProvider {
	#[default]
	Klipy,
	Tenor,
	Giphy,
}

/// `gifProviderSwitcher`: builds search URL for the selected GIF provider when enabled.
#[must_use]
pub fn gif_search_url(query: &str, provider: GifProvider, state: ModState) -> String {
	let effective = if state.is_enabled() {
		provider
	} else {
		GifProvider::Klipy
	};
	let q = percent_encode_component(query.trim());
	match effective {
		GifProvider::Klipy => format!("https://api.klipy.com/v2/search?q={q}"),
		GifProvider::Tenor => format!("https://tenor.googleapis.com/v2/search?q={q}"),
		GifProvider::Giphy => format!("https://api.giphy.com/v1/gifs/search?q={q}"),
	}
}

/// `greetStickerPicker`: returns whether secondary-clicking Wave opens the sticker picker.
#[must_use]
pub const fn should_open_greet_sticker_picker(is_secondary_click: bool, state: ModState) -> bool {
	state.is_enabled() && is_secondary_click
}

/// `ignoreActivities`: filters ignored activity names out of Rich Presence when enabled.
#[must_use]
pub fn should_publish_activity(
	activity_name: &str,
	ignored_names: &[&str],
	state: ModState,
) -> bool {
	if !state.is_enabled() {
		return true;
	}
	!ignored_names
		.iter()
		.any(|ignored| ignored.eq_ignore_ascii_case(activity_name))
}

/// `imageZoom`: updates zoom factor (`1.0..=10.0`) and lens radius (`50.0..=400.0`).
pub fn apply_image_zoom_scroll(
	zoom: &mut f32,
	lens_radius: &mut f32,
	scroll_delta: f32,
	shift_held: bool,
	state: ModState,
) {
	if !state.is_enabled() {
		return;
	}
	if shift_held {
		*lens_radius = (*lens_radius + scroll_delta * 10.0).clamp(50.0, 400.0);
	} else {
		*zoom = (*zoom + scroll_delta * 0.25).clamp(1.0, 10.0);
	}
}

/// `implicitRelationships`: computes users who share guilds/DMs without being formal friends.
#[must_use]
pub fn implicit_friend_ids(
	shared_users: &[u64],
	formal_friends: &BTreeSet<u64>,
	state: ModState,
) -> Vec<u64> {
	if !state.is_enabled() {
		return Vec::new();
	}
	shared_users
		.iter()
		.copied()
		.filter(|id| !formal_friends.contains(id))
		.collect()
}

/// `keepCurrentChannel`: remembers and restores the last active `(guild_id, channel_id)`.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct LastChannelMemory {
	last: Option<(Option<u64>, u64)>,
}

impl LastChannelMemory {
	/// Records the active channel when enabled.
	pub fn record(&mut self, guild_id: Option<u64>, channel_id: u64, state: ModState) {
		if state.is_enabled() {
			self.last = Some((guild_id, channel_id));
		}
	}

	/// Returns the remembered channel when enabled.
	#[must_use]
	pub const fn restore(&self, state: ModState) -> Option<(Option<u64>, u64)> {
		if state.is_enabled() { self.last } else { None }
	}
}

/// `loadingQuotes`: selects a custom loading quote when enabled.
#[must_use]
pub fn select_loading_quote<'a>(
	quotes: &'a [&'a str],
	index: usize,
	default_quote: &'a str,
	state: ModState,
) -> &'a str {
	if !state.is_enabled() || quotes.is_empty() {
		return default_quote;
	}
	quotes[index % quotes.len()]
}

/// `messageLinkEmbeds`: parses `discord.com/channels/<guild>/<channel>/<msg>` links.
#[must_use]
pub fn parse_message_link(url: &str, state: ModState) -> Option<(Option<u64>, u64, u64)> {
	if !state.is_enabled() {
		return None;
	}
	let after = url.split("/channels/").nth(1)?.split(['?', '#']).next()?;
	let mut parts = after.split('/');
	let guild_str = parts.next()?;
	let channel_id: u64 = parts.next()?.parse().ok()?;
	let message_id: u64 = parts.next()?.parse().ok()?;
	let guild_id = if guild_str == "@me" {
		None
	} else {
		Some(guild_str.parse().ok()?)
	};
	Some((guild_id, channel_id, message_id))
}

/// `messageLogger`: bounded in-memory log of edited and deleted messages.
#[derive(Debug, Default)]
pub struct MessageLogger {
	edits: BTreeMap<u64, Vec<String>>,
	deleted: BTreeMap<u64, String>,
}

impl MessageLogger {
	/// Creates an empty session logger.
	#[must_use]
	pub fn new() -> Self {
		Self::default()
	}

	/// Records a previous message version before edit.
	pub fn log_edit(&mut self, message_id: u64, previous_content: &str, state: ModState) {
		if state.is_enabled() {
			self.edits
				.entry(message_id)
				.or_default()
				.push(previous_content.to_owned());
		}
	}

	/// Records a deleted message's content.
	pub fn log_delete(&mut self, message_id: u64, content: &str, state: ModState) {
		if state.is_enabled() {
			self.deleted.insert(message_id, content.to_owned());
		}
	}

	/// Returns logged prior edits for `message_id`.
	#[must_use]
	pub fn edit_history(&self, message_id: u64, state: ModState) -> &[String] {
		if state.is_enabled() {
			self.edits.get(&message_id).map_or(&[], Vec::as_slice)
		} else {
			&[]
		}
	}

	/// Returns logged deleted content for `message_id`.
	#[must_use]
	pub fn deleted_content(&self, message_id: u64, state: ModState) -> Option<&str> {
		if state.is_enabled() {
			self.deleted.get(&message_id).map(String::as_str)
		} else {
			None
		}
	}
}

/// `musicRichPresence`: formats Last.fm / ListenBrainz track metadata into presence text.
#[must_use]
pub fn format_music_presence(artist: &str, track: &str, state: ModState) -> Option<String> {
	if !state.is_enabled() || artist.trim().is_empty() || track.trim().is_empty() {
		return None;
	}
	Some(format!("Listening to {track} by {artist}"))
}

/// `mutualGroupDMs`: filters group DM channels containing `target_user_id`.
#[must_use]
pub fn mutual_group_dm_ids(
	group_dms: &[(u64, &[u64])],
	target_user_id: u64,
	state: ModState,
) -> Vec<u64> {
	if !state.is_enabled() {
		return Vec::new();
	}
	group_dms
		.iter()
		.filter_map(|&(channel_id, members)| {
			members.contains(&target_user_id).then_some(channel_id)
		})
		.collect()
}

/// Default guild notification settings applied by `newGuildSettings`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GuildJoinDefaults {
	pub muted: bool,
	pub suppress_everyone: bool,
	pub suppress_roles: bool,
}

/// `newGuildSettings`: returns join defaults when enabled, or unmuted defaults when disabled.
#[must_use]
pub const fn effective_new_guild_defaults(
	configured: GuildJoinDefaults,
	state: ModState,
) -> GuildJoinDefaults {
	if state.is_enabled() {
		configured
	} else {
		GuildJoinDefaults {
			muted: false,
			suppress_everyone: false,
			suppress_roles: false,
		}
	}
}

/// `noSystemBadge.discordDesktop`: suppresses taskbar/tray unread badge count to 0.
#[must_use]
pub const fn effective_system_badge_count(unread_mentions: usize, state: ModState) -> usize {
	if state.is_enabled() {
		0
	} else {
		unread_mentions
	}
}

/// `oneko`: steps companion cat coordinates toward cursor target when enabled.
#[must_use]
pub fn step_oneko(
	pos: [f32; 2],
	target: [f32; 2],
	speed: f32,
	state: ModState,
) -> Option<[f32; 2]> {
	if !state.is_enabled() {
		return None;
	}
	let dx = target[0] - pos[0];
	let dy = target[1] - pos[1];
	let dist = (dx * dx + dy * dy).sqrt();
	if dist <= speed || dist == 0.0 {
		Some(target)
	} else {
		Some([pos[0] + dx / dist * speed, pos[1] + dy / dist * speed])
	}
}

/// `pauseInvitesForever`: returns whether indefinite invite pause is offered.
#[must_use]
pub const fn supports_indefinite_invite_pause(state: ModState) -> bool {
	state.is_enabled()
}

/// `permissionFreeWill`: bypasses client-side channel permission lockout guards.
#[must_use]
pub const fn should_bypass_permission_lockout(state: ModState) -> bool {
	state.is_enabled()
}

/// `petpet`: computes vertical squish scale `(x_scale, y_scale)` for frame `0..5`.
#[must_use]
pub fn petpet_frame_scale(frame: usize, state: ModState) -> Option<[f32; 2]> {
	if !state.is_enabled() {
		return None;
	}
	const SCALES: [[f32; 2]; 5] = [
		[1.00, 1.00],
		[1.08, 0.88],
		[1.14, 0.80],
		[1.06, 0.90],
		[1.00, 1.00],
	];
	Some(SCALES[frame % SCALES.len()])
}

/// `pictureInPicture`: returns whether PiP button is shown on video attachments.
#[must_use]
pub const fn should_show_pip_button(is_video: bool, state: ModState) -> bool {
	state.is_enabled() && is_video
}

/// `pinDms`: manages ordered pinned DM channel IDs.
#[derive(Debug, Default)]
pub struct PinnedDms {
	order: Vec<u64>,
}

impl PinnedDms {
	/// Pins or unpins `channel_id` when enabled.
	pub fn toggle_pin(&mut self, channel_id: u64, state: ModState) {
		if !state.is_enabled() {
			return;
		}
		if let Some(pos) = self.order.iter().position(|&id| id == channel_id) {
			self.order.remove(pos);
		} else {
			self.order.push(channel_id);
		}
	}

	/// Returns pinned DM IDs when enabled, or empty slice when disabled.
	#[must_use]
	pub fn list(&self, state: ModState) -> &[u64] {
		if state.is_enabled() { &self.order } else { &[] }
	}
}

/// `quickReply`: steps selection index over recent messages via `Ctrl+Up/Down`.
#[must_use]
pub fn step_quick_reply_index(
	current: Option<usize>,
	message_count: usize,
	move_up: bool,
	state: ModState,
) -> Option<usize> {
	if !state.is_enabled() || message_count == 0 {
		return None;
	}
	match (current, move_up) {
		(None, true) => Some(message_count - 1),
		(None, false) => None,
		(Some(0), true) => Some(0),
		(Some(i), true) => Some(i - 1),
		(Some(i), false) if i + 1 < message_count => Some(i + 1),
		(Some(_), false) => None,
	}
}

/// `relationshipNotifier`: detects removed friend/group/guild IDs between snapshots.
#[must_use]
pub fn detect_removed_ids(
	previous: &BTreeSet<u64>,
	current: &BTreeSet<u64>,
	state: ModState,
) -> Vec<u64> {
	if !state.is_enabled() {
		return Vec::new();
	}
	previous.difference(current).copied().collect()
}

/// `reviewDB`: validates and formats a user profile review entry.
#[must_use]
pub fn format_user_review(author: &str, comment: &str, state: ModState) -> Option<String> {
	if !state.is_enabled() {
		return None;
	}
	let c = comment.trim();
	if author.trim().is_empty() || c.is_empty() || c.len() > 1000 {
		return None;
	}
	Some(format!("{author}: {c}"))
}

/// `secretRingTone`: selects secret ringtone outside special events when enabled.
#[must_use]
pub const fn should_use_secret_ringtone(is_special_event: bool, state: ModState) -> bool {
	state.is_enabled() && !is_special_event
}

/// `serverInfo`: formats a concise server summary including creation timestamp from snowflake.
#[must_use]
pub fn format_server_info(
	guild_id: u64,
	name: &str,
	member_count: u32,
	role_count: usize,
	state: ModState,
) -> Option<String> {
	if !state.is_enabled() {
		return None;
	}
	let created_unix_s = ((guild_id >> 22) + DISCORD_EPOCH_MS) / 1000;
	// Membership counts are not retained by the native core, so the summary reports only data
	// this client actually holds.
	let _ = member_count;
	Some(format!(
		"{name} (id {guild_id}) — {role_count} roles, created <t:{created_unix_s}:D>"
	))
}

/// `serverListIndicators`: formats online friends & joined server counts for the guild rail.
#[must_use]
pub fn format_server_list_indicators(
	online_friends: usize,
	server_count: usize,
	state: ModState,
) -> Option<String> {
	if !state.is_enabled() {
		return None;
	}
	Some(format!("{online_friends} Online • {server_count} Servers"))
}

/// `shikiCodeblocks.desktop`: normalizes language tags for syntax-highlighted codeblocks.
#[must_use]
pub fn normalize_codeblock_lang(lang: &str, state: ModState) -> Option<&'static str> {
	if !state.is_enabled() {
		return None;
	}
	match lang.trim().to_ascii_lowercase().as_str() {
		"rs" | "rust" => Some("rust"),
		"ts" | "typescript" => Some("typescript"),
		"js" | "javascript" => Some("javascript"),
		"py" | "python" => Some("python"),
		"sh" | "bash" | "zsh" => Some("bash"),
		"json" => Some("json"),
		"toml" => Some("toml"),
		_ => Some("plain"),
	}
}

/// `showHiddenThings`: returns whether moderator/hidden UI items should be shown.
#[must_use]
pub const fn should_show_hidden_things(state: ModState) -> bool {
	state.is_enabled()
}

/// `spotifyControls`: formats Spotify mini-player progress string `mm:ss / mm:ss`.
#[must_use]
pub fn format_spotify_controls(
	track: &str,
	position_s: u32,
	duration_s: u32,
	state: ModState,
) -> Option<String> {
	if !state.is_enabled() || track.trim().is_empty() {
		return None;
	}
	Some(format!(
		"{track} ({:02}:{:02} / {:02}:{:02})",
		position_s / 60,
		position_s % 60,
		duration_s / 60,
		duration_s % 60
	))
}

/// `spotifyCrack`: disables Nitro gate for listen-along and 30s voice-idle pause.
#[must_use]
pub const fn can_listen_along_without_pause(state: ModState) -> bool {
	state.is_enabled()
}

/// `spotifyShareCommands`: formats `/track`, `/album`, `/artist` share messages.
#[must_use]
pub fn format_spotify_share(kind: &str, url: &str, state: ModState) -> Option<String> {
	if !state.is_enabled() || url.trim().is_empty() {
		return None;
	}
	match kind {
		"track" | "album" | "artist" => Some(format!("Currently listening ({kind}): {url}")),
		_ => None,
	}
}

/// `startupTimings`: records named boot phases and formats total startup time.
#[must_use]
pub fn summarize_startup_timings(phases: &[(&str, u64)], state: ModState) -> Option<String> {
	if !state.is_enabled() {
		return None;
	}
	let total: u64 = phases.iter().map(|&(_, ms)| ms).sum();
	Some(format!(
		"Startup total: {total} ms ({} phases)",
		phases.len()
	))
}

/// `superReactionTweaks`: limits simultaneous super-reaction animations and default mode.
#[must_use]
pub const fn max_super_reaction_animations(limit: usize, state: ModState) -> usize {
	if !state.is_enabled() {
		return usize::MAX;
	}
	limit
}

/// `themeAttributes`: attaches semantic theme attributes for styling hooks.
#[must_use]
pub fn message_theme_attributes(
	author_id: u64,
	is_self: bool,
	state: ModState,
) -> Vec<(&'static str, String)> {
	if !state.is_enabled() {
		return Vec::new();
	}
	vec![
		("data-author-id", author_id.to_string()),
		("data-is-self", is_self.to_string()),
	]
}

/// Translation provider for `translate`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TranslateProvider {
	#[default]
	Google,
	DeepL,
	Kagi,
}

/// `translate`: builds a translation URL for `text` into `target_lang` when enabled.
#[must_use]
pub fn translate_url(
	text: &str,
	target_lang: &str,
	provider: TranslateProvider,
	state: ModState,
) -> Option<String> {
	if !state.is_enabled() || text.trim().is_empty() {
		return None;
	}
	let encoded = percent_encode_component(text.trim());
	let url = match provider {
		TranslateProvider::Google => {
			format!("https://translate.google.com/?sl=auto&tl={target_lang}&text={encoded}")
		}
		TranslateProvider::DeepL => {
			format!("https://www.deepl.com/translator#auto/{target_lang}/{encoded}")
		}
		TranslateProvider::Kagi => {
			format!("https://translate.kagi.com/?from=auto&to={target_lang}&text={encoded}")
		}
	};
	Some(url)
}

/// `unlockedAvatarZoom`: raises maximum avatar crop zoom from `2.0x` to `5.0x`.
#[must_use]
pub const fn max_avatar_crop_zoom(state: ModState) -> f32 {
	if state.is_enabled() { 5.0 } else { 2.0 }
}

/// `usrbg`: resolves a fallback custom banner URL from a local USRBG map when Nitro banner is absent.
#[must_use]
pub fn resolve_usrbg_banner<'a>(
	user_id: u64,
	nitro_banner_url: Option<&'a str>,
	usrbg_map: &'a BTreeMap<u64, String>,
	state: ModState,
) -> Option<&'a str> {
	if let Some(url) = nitro_banner_url {
		return Some(url);
	}
	if state.is_enabled() {
		usrbg_map.get(&user_id).map(String::as_str)
	} else {
		None
	}
}

/// `validReply`: resolves a replied-message snippet from local cache when missing from gateway payload.
#[must_use]
pub fn resolve_reply_preview<'a>(
	embedded_preview: Option<&'a str>,
	cached_preview: Option<&'a str>,
	state: ModState,
) -> Option<&'a str> {
	if embedded_preview.is_some() {
		return embedded_preview;
	}
	if state.is_enabled() {
		cached_preview
	} else {
		None
	}
}

/// `validUser`: resolves `<@user_id>` display name from cache instead of the raw id.
#[must_use]
pub fn resolve_unknown_mention(user_id: u64, cached_name: Option<&str>, state: ModState) -> String {
	if state.is_enabled()
		&& let Some(name) = cached_name
	{
		return format!("@{name}");
	}
	format!("@{user_id}")
}

/// `vcNarrator`: formats voice channel join/leave announcements for speech synthesis.
#[must_use]
pub fn format_vc_narration(
	user_name: &str,
	channel_name: &str,
	joined: bool,
	state: ModState,
) -> Option<String> {
	if !state.is_enabled() {
		return None;
	}
	let verb = if joined { "joined" } else { "left" };
	Some(format!("{user_name} {verb} {channel_name}"))
}

/// `voiceDownload`: builds download filename for a voice message attachment.
#[must_use]
pub fn voice_message_download_name(message_id: u64, state: ModState) -> Option<String> {
	if !state.is_enabled() {
		return None;
	}
	Some(format!("voice-message-{message_id}.ogg"))
}

/// `voiceMessages`: quantizes audio peaks into Discord's 0..=255 waveform byte format.
#[must_use]
pub fn encode_voice_waveform(peaks: &[f32], state: ModState) -> Option<Vec<u8>> {
	if !state.is_enabled() {
		return None;
	}
	Some(
		peaks
			.iter()
			.map(|&p| (p.clamp(0.0, 1.0) * 255.0).round() as u8)
			.collect(),
	)
}

/// `xsOverlay`: formats a VR notification payload for XSOverlay UDP forwarding.
#[must_use]
pub fn format_xsoverlay_payload(title: &str, content: &str, state: ModState) -> Option<String> {
	if !state.is_enabled() {
		return None;
	}
	Some(format!(
		"{{\"messageType\":1,\"title\":\"{}\",\"content\":\"{}\",\"sourceApp\":\"Serein\"}}",
		title.replace('"', "'"),
		content.replace('"', "'")
	))
}

/// `youtubeAdblock.desktop`: strips ad query keys and rewrites to nocookie embed URL.
#[must_use]
pub fn clean_youtube_embed_url(url: &str, state: ModState) -> Option<String> {
	youtube_nocookie_embed_url(url, state)
}

/// Combined snapshot of mod toggles for passing to UI helpers.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ModToggles {
	pub states: BTreeMap<&'static str, bool>,
}

impl ModToggles {
	/// Reads a mod's [`ModState`] by id, defaulting to [`ModState::Disabled`].
	#[must_use]
	pub fn get(&self, id: &str) -> ModState {
		ModState::from(self.states.get(id).copied().unwrap_or(false))
	}
}

// ============================================================================
// Internal Helpers
// ============================================================================

fn fnv1a_64(bytes: &[u8]) -> u64 {
	let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
	for &b in bytes {
		hash ^= u64::from(b);
		hash = hash.wrapping_mul(0x0100_0000_01b3);
	}
	hash
}

fn percent_encode_component(input: &str) -> String {
	let mut out = String::with_capacity(input.len());
	for b in input.bytes() {
		if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
			out.push(b as char);
		} else {
			let _ = write!(out, "%{b:02X}");
		}
	}
	out
}

fn hsl_to_rgb(hue: f32, sat: f32, light: f32) -> [u8; 3] {
	let c = (1.0 - (2.0 * light - 1.0).abs()) * sat;
	let x = c * (1.0 - ((hue / 60.0) % 2.0 - 1.0).abs());
	let m = light - c / 2.0;
	let (r, g, b) = match (hue as u32) / 60 {
		0 => (c, x, 0.0),
		1 => (x, c, 0.0),
		2 => (0.0, c, x),
		3 => (0.0, x, c),
		4 => (x, 0.0, c),
		_ => (c, 0.0, x),
	};
	[
		((r + m) * 255.0).round() as u8,
		((g + m) * 255.0).round() as u8,
		((b + m) * 255.0).round() as u8,
	]
}

// ============================================================================
// Tests (every mod tested in BOTH Enabled and Disabled states)
// ============================================================================

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn clear_urls_enabled_vs_disabled() {
		let dirty = "https://youtu.be/abc?si=tracker123";
		assert_eq!(clear_urls(dirty, ModState::Disabled), None);
		assert_eq!(
			clear_urls(dirty, ModState::Enabled).as_deref(),
			Some("https://youtu.be/abc")
		);
	}

	#[test]
	fn reverse_image_search_enabled_vs_disabled() {
		let img = "https://cdn.discordapp.com/attachments/1/2/pic.png";
		assert!(reverse_image_search_urls(img, ModState::Disabled).is_empty());
		let urls = reverse_image_search_urls(img, ModState::Enabled);
		assert_eq!(urls.len(), ReverseImageEngine::ALL.len());
		assert!(
			urls[0]
				.1
				.starts_with("https://lens.google.com/uploadbyurl?url=")
		);
	}

	#[test]
	fn replace_google_search_enabled_vs_disabled() {
		let google = search_url("rust lang", SearchEngine::DuckDuckGo, ModState::Disabled);
		assert_eq!(google, "https://www.google.com/search?q=rust%20lang");
		let ddg = search_url("rust lang", SearchEngine::DuckDuckGo, ModState::Enabled);
		assert_eq!(ddg, "https://duckduckgo.com/?q=rust%20lang");
	}

	#[test]
	fn no_masked_url_paste_enabled_vs_disabled() {
		assert_eq!(
			paste_url_with_selection("click", "https://example.com", ModState::Disabled),
			"[click](https://example.com)"
		);
		assert_eq!(
			paste_url_with_selection("click", "https://example.com", ModState::Enabled),
			"https://example.com"
		);
	}

	#[test]
	fn always_trust_enabled_vs_disabled() {
		assert!(!should_bypass_trust_prompt(ModState::Disabled));
		assert!(should_bypass_trust_prompt(ModState::Enabled));
	}

	#[test]
	fn open_in_app_enabled_vs_disabled() {
		let spotify = "https://open.spotify.com/track/4uLU6hMCjMI75M1A2tKUQC?si=123";
		assert_eq!(rewrite_open_in_app(spotify, ModState::Disabled), None);
		assert_eq!(
			rewrite_open_in_app(spotify, ModState::Enabled).as_deref(),
			Some("spotify:track:4uLU6hMCjMI75M1A2tKUQC")
		);
	}

	#[test]
	fn text_replace_enabled_vs_disabled() {
		let rules = vec![TextReplaceRule {
			find: "teh".to_owned(),
			replace: "the".to_owned(),
			only_whole_words: true,
			case_sensitive: false,
		}];
		assert_eq!(
			apply_text_replace("Teh tehnician", &rules, ModState::Disabled),
			"Teh tehnician"
		);
		assert_eq!(
			apply_text_replace("Teh tehnician", &rules, ModState::Enabled),
			"the tehnician"
		);
	}

	#[test]
	fn send_timestamps_enabled_vs_disabled() {
		assert_eq!(
			parse_relative_timestamp("+5m", 1_000, TimestampStyle::Relative, ModState::Disabled),
			None
		);
		assert_eq!(
			parse_relative_timestamp("+5m", 1_000, TimestampStyle::Relative, ModState::Enabled)
				.as_deref(),
			Some("<t:1300:R>")
		);
	}

	#[test]
	fn custom_commands_enabled_vs_disabled() {
		let cmds = vec![CustomCommand {
			name: "shrug".to_owned(),
			template: "{args} ¯\\_(ツ)_/¯ ({user} in #{channel})".to_owned(),
		}];
		assert_eq!(
			expand_custom_command("/shrug hi", &cmds, "alice", "general", ModState::Disabled),
			None
		);
		assert_eq!(
			expand_custom_command("/shrug hi", &cmds, "alice", "general", ModState::Enabled)
				.as_deref(),
			Some("hi ¯\\_(ツ)_/¯ (alice in #general)")
		);
	}

	#[test]
	fn preview_and_quick_mention_enabled_vs_disabled() {
		assert!(!should_show_message_preview("hello", ModState::Disabled));
		assert!(should_show_message_preview("hello", ModState::Enabled));
		assert_eq!(format_quick_mention(42, ModState::Disabled), None);
		assert_eq!(
			format_quick_mention(42, ModState::Enabled).as_deref(),
			Some("<@42> ")
		);
	}

	#[test]
	fn gif_and_sticker_paste_enabled_vs_disabled() {
		assert!(!should_paste_gif_link(ModState::Disabled));
		assert!(should_paste_gif_link(ModState::Enabled));
		assert!(!should_paste_sticker_link(ModState::Disabled));
		assert!(should_paste_sticker_link(ModState::Enabled));
	}

	#[test]
	fn anonymise_file_names_enabled_vs_disabled() {
		assert_eq!(
			anonymise_file_name("secret_doc.png", 99, ModState::Disabled),
			"secret_doc.png"
		);
		let anon = anonymise_file_name("secret_doc.png", 99, ModState::Enabled);
		assert_ne!(anon, "secret_doc.png");
		assert!(anon.ends_with(".png"));
	}

	#[test]
	fn better_upload_button_enabled_vs_disabled() {
		assert_eq!(
			upload_button_action(false, ModState::Disabled),
			UploadButtonAction::OpenMenu
		);
		assert_eq!(
			upload_button_action(false, ModState::Enabled),
			UploadButtonAction::OpenFilePicker
		);
		assert_eq!(
			upload_button_action(true, ModState::Enabled),
			UploadButtonAction::OpenMenu
		);
	}

	#[test]
	fn bigger_stream_preview_enabled_vs_disabled() {
		assert_eq!(
			stream_preview_size([160, 90], Some([240, 180]), ModState::Disabled),
			[160, 90]
		);
		assert_eq!(
			stream_preview_size([160, 90], Some([240, 180]), ModState::Enabled),
			[240, 180]
		);
	}

	#[test]
	fn better_gif_picker_and_alt_text_enabled_vs_disabled() {
		assert_eq!(
			default_gif_picker_tab(ModState::Disabled),
			GifPickerTab::Trending
		);
		assert_eq!(
			default_gif_picker_tab(ModState::Enabled),
			GifPickerTab::Favorites
		);
		assert_eq!(
			gif_alt_text(
				None,
				"https://cdn.example.com/happy_cat.gif",
				ModState::Disabled
			),
			"GIF"
		);
		assert_eq!(
			gif_alt_text(
				None,
				"https://cdn.example.com/happy_cat.gif",
				ModState::Enabled
			),
			"GIF: happy cat"
		);
	}

	#[test]
	fn blur_nsfw_no_mosaic_image_link_unsuppress_enabled_vs_disabled() {
		assert!(!should_blur_nsfw(true, false, ModState::Disabled));
		assert!(should_blur_nsfw(true, false, ModState::Enabled));
		assert!(!should_blur_nsfw(true, true, ModState::Enabled));

		assert!(!should_disable_mosaic(ModState::Disabled));
		assert!(should_disable_mosaic(ModState::Enabled));

		assert!(!should_keep_image_links(ModState::Disabled));
		assert!(should_keep_image_links(ModState::Enabled));

		assert!(!can_unsuppress_embeds(true, ModState::Disabled));
		assert!(can_unsuppress_embeds(true, ModState::Enabled));
	}

	#[test]
	fn hide_attachments_and_view_icons_enabled_vs_disabled() {
		let mut tracker = HiddenAttachments::new();
		tracker.toggle(100, ModState::Disabled);
		assert!(!tracker.is_hidden(100, ModState::Disabled));
		tracker.toggle(100, ModState::Enabled);
		assert!(tracker.is_hidden(100, ModState::Enabled));
		assert!(!tracker.is_hidden(100, ModState::Disabled));

		assert_eq!(cdn_user_avatar_url(1, "a_hash", ModState::Disabled), None);
		assert_eq!(
			cdn_user_avatar_url(1, "a_hash", ModState::Enabled).as_deref(),
			Some("https://cdn.discordapp.com/avatars/1/a_hash.gif?size=4096")
		);
		assert_eq!(
			cdn_guild_icon_url(2, "icon", ModState::Enabled).as_deref(),
			Some("https://cdn.discordapp.com/icons/2/icon.png?size=4096")
		);
	}

	#[test]
	fn view_raw_enabled_vs_disabled() {
		let input = RawMessageInput {
			message_id: 1,
			channel_id: 2,
			author_id: 3,
			content: "hello **world**",
			attachment_urls: &["https://cdn.example.com/a.png"],
		};
		assert_eq!(format_raw_message(&input, ModState::Disabled), None);
		let raw = format_raw_message(&input, ModState::Enabled).expect("raw output");
		assert!(raw.contains("message_id: 1"));
		assert!(raw.contains("hello **world**"));
	}

	#[test]
	fn message_click_actions_and_blocking_enabled_vs_disabled() {
		assert_eq!(
			message_double_click_action(true, ModState::Disabled),
			MessageDoubleClickAction::None
		);
		assert_eq!(
			message_double_click_action(true, ModState::Enabled),
			MessageDoubleClickAction::EditOwn
		);
		assert_eq!(
			message_double_click_action(false, ModState::Enabled),
			MessageDoubleClickAction::ReplyOther
		);

		assert!(!should_hide_blocked_message(true, ModState::Disabled));
		assert!(should_hide_blocked_message(true, ModState::Enabled));
		assert!(!should_allow_jump_without_unblock(ModState::Disabled));
		assert!(should_allow_jump_without_unblock(ModState::Enabled));
	}

	#[test]
	fn message_buttons_reactions_latency_mentions_enabled_vs_disabled() {
		assert!(!should_show_all_message_buttons(false, ModState::Disabled));
		assert!(should_show_all_message_buttons(false, ModState::Enabled));

		assert_eq!(quick_reaction_limit(8, ModState::Disabled), 3);
		assert_eq!(quick_reaction_limit(8, ModState::Enabled), 8);

		assert_eq!(
			message_latency_ms(0, DISCORD_EPOCH_MS + 650, ModState::Disabled),
			None
		);
		assert_eq!(
			message_latency_ms(0, DISCORD_EPOCH_MS + 650, ModState::Enabled),
			Some((650, LatencyTier::Elevated))
		);

		assert!(!should_show_mention_avatars(ModState::Disabled));
		assert!(should_show_mention_avatars(ModState::Enabled));
	}

	#[test]
	fn profile_themes_irc_colors_color_sighted_timeout_enabled_vs_disabled() {
		assert_eq!(
			effective_profile_theme(Some([0x112233, 0x445566]), ModState::Disabled),
			Some([0x112233, 0x445566])
		);
		assert_eq!(
			effective_profile_theme(Some([0x112233, 0x445566]), ModState::Enabled),
			None
		);

		assert_eq!(irc_user_color(42, ModState::Disabled), None);
		assert!(irc_user_color(42, ModState::Enabled).is_some());

		assert_eq!(
			presence_shape(PresenceKind::Idle, ModState::Disabled),
			PresenceShape::CrescentMoon
		);
		assert_eq!(
			presence_shape(PresenceKind::Idle, ModState::Enabled),
			PresenceShape::Circle
		);

		assert_eq!(format_timeout_remaining(90, ModState::Disabled), None);
		assert_eq!(
			format_timeout_remaining(90, ModState::Enabled).as_deref(),
			Some("1m 30s")
		);
	}

	#[test]
	fn pronouns_crown_roledot_names_friends_3y3_enabled_vs_disabled() {
		assert_eq!(
			extract_pronouns("dev | they/them", ModState::Disabled),
			None
		);
		assert_eq!(
			extract_pronouns("dev | they/them", ModState::Enabled).as_deref(),
			Some("they/them")
		);

		assert!(!should_show_owner_crown(true, false, ModState::Disabled));
		assert!(should_show_owner_crown(true, false, ModState::Enabled));

		assert_eq!(role_dot_hex(0xFF00AA, ModState::Disabled), None);
		assert_eq!(
			role_dot_hex(0xFF00AA, ModState::Enabled).as_deref(),
			Some("#ff00aa")
		);

		assert_eq!(
			format_display_with_username("Alice", "alice_dev", ModState::Disabled),
			"Alice"
		);
		assert_eq!(
			format_display_with_username("Alice", "alice_dev", ModState::Enabled),
			"Alice (@alice_dev)"
		);

		let mut reqs = vec![
			FriendRequestEntry {
				user_id: 1,
				username: "old".to_owned(),
				received_unix_ms: 100,
			},
			FriendRequestEntry {
				user_id: 2,
				username: "new".to_owned(),
				received_unix_ms: 500,
			},
		];
		sort_friend_requests(&mut reqs, ModState::Disabled);
		assert_eq!(reqs[0].user_id, 1);
		sort_friend_requests(&mut reqs, ModState::Enabled);
		assert_eq!(reqs[0].user_id, 2);

		let encoded = encode_3y3_theme(0x123456, 0xABCDEF, ModState::Enabled).expect("encoded");
		assert_eq!(decode_3y3_theme(&encoded, ModState::Disabled), None);
		assert_eq!(
			decode_3y3_theme(&encoded, ModState::Enabled),
			Some([0x123456, 0xABCDEF])
		);
	}

	#[test]
	fn folders_forums_members_permissions_fav_emoji_enabled_vs_disabled() {
		let mut expanded = vec![10, 20];
		toggle_folder_with_single_open(&mut expanded, 30, ModState::Disabled);
		assert_eq!(expanded, vec![10, 20, 30]);
		toggle_folder_with_single_open(&mut expanded, 40, ModState::Enabled);
		assert_eq!(expanded, vec![40]);

		assert_eq!(
			effective_forum_defaults(
				ForumLayout::Gallery,
				ForumSortOrder::CreationDate,
				ForumLayout::List,
				ForumSortOrder::LatestActivity,
				ModState::Disabled
			),
			(ForumLayout::Gallery, ForumSortOrder::CreationDate)
		);
		assert_eq!(
			effective_forum_defaults(
				ForumLayout::Gallery,
				ForumSortOrder::CreationDate,
				ForumLayout::List,
				ForumSortOrder::LatestActivity,
				ModState::Enabled
			),
			(ForumLayout::List, ForumSortOrder::LatestActivity)
		);

		assert_eq!(format_member_count(42, 1500, ModState::Disabled), None);
		assert_eq!(
			format_member_count(42, 1500, ModState::Enabled).as_deref(),
			Some("42 online / 1.5k members")
		);

		assert!(decode_permissions(1 << 3, ModState::Disabled).is_empty());
		assert_eq!(
			decode_permissions((1 << 3) | (1 << 11), ModState::Enabled),
			vec!["ADMINISTRATOR", "SEND_MESSAGES"]
		);

		let mut emojis = vec![("a", false), ("b", true), ("c", false)];
		sort_favorite_emojis_first(&mut emojis, |e| e.1, ModState::Disabled);
		assert_eq!(emojis[0].0, "a");
		sort_favorite_emojis_first(&mut emojis, |e| e.1, ModState::Enabled);
		assert_eq!(emojis[0].0, "b");
	}

	#[test]
	fn notifications_typing_voice_and_client_enabled_vs_disabled() {
		assert_eq!(effective_pending_count(5, ModState::Disabled), 5);
		assert_eq!(effective_pending_count(5, ModState::Enabled), 0);

		let mut dm_pings = OnePingPerDmTracker::new();
		assert!(dm_pings.should_alert(77, ModState::Disabled));
		assert!(dm_pings.should_alert(77, ModState::Disabled));
		assert!(dm_pings.should_alert(77, ModState::Enabled));
		assert!(!dm_pings.should_alert(77, ModState::Enabled));
		dm_pings.mark_read(77);
		assert!(dm_pings.should_alert(77, ModState::Enabled));

		assert!(!should_suppress_typing_broadcast(ModState::Disabled));
		assert!(should_suppress_typing_broadcast(ModState::Enabled));
		assert!(!should_style_typing_users(ModState::Disabled));
		assert!(should_style_typing_users(ModState::Enabled));
		assert!(!should_prevent_call_idle_kick(ModState::Disabled));
		assert!(should_prevent_call_idle_kick(ModState::Enabled));

		assert!(is_user_idle(600_000, None, ModState::Disabled));
		assert!(!is_user_idle(600_000, None, ModState::Enabled));
		assert!(is_user_idle(30_000, Some(30_000), ModState::Enabled));

		assert!(!should_enable_streamer_mode(true, ModState::Disabled));
		assert!(should_enable_streamer_mode(true, ModState::Enabled));

		assert!(should_join_vc(false, ModState::Disabled));
		assert!(!should_join_vc(false, ModState::Enabled));
		assert!(should_join_vc(true, ModState::Enabled));

		assert_eq!(onboarding_prompt_delay_ms(1500, ModState::Disabled), 1500);
		assert_eq!(onboarding_prompt_delay_ms(1500, ModState::Enabled), 0);

		assert!(!should_ignore_f1_help(ModState::Disabled));
		assert!(should_ignore_f1_help(ModState::Enabled));
	}

	#[test]
	fn batch3_account_sessions_theme_and_media_enabled_vs_disabled() {
		assert_eq!(
			account_panel_profile_guild(Some(10), ModState::Disabled),
			None
		);
		assert_eq!(
			account_panel_profile_guild(Some(10), ModState::Enabled),
			Some(10)
		);
		assert!(!can_add_attachments_on_edit(ModState::Disabled));
		assert!(can_add_attachments_on_edit(ModState::Enabled));
		assert_eq!(
			parse_arrpc_activity(
				"{\"name\":\"VSC\",\"details\":\"Editing\"}",
				ModState::Disabled
			),
			None
		);
		assert_eq!(
			parse_arrpc_activity(
				"{\"name\":\"VSC\",\"details\":\"Editing\"}",
				ModState::Enabled
			),
			Some(("VSC".to_owned(), "Editing".to_owned()))
		);
		assert_eq!(
			auto_status_while_playing(
				PresenceKind::Online,
				true,
				PresenceKind::Dnd,
				ModState::Disabled
			),
			PresenceKind::Online
		);
		assert_eq!(
			auto_status_while_playing(
				PresenceKind::Online,
				true,
				PresenceKind::Dnd,
				ModState::Enabled
			),
			PresenceKind::Dnd
		);
		assert!(role_context_info(1, 0xFF0000, Some("abc"), ModState::Disabled).is_none());
		assert!(role_context_info(1, 0xFF0000, Some("abc"), ModState::Enabled).is_some());

		let mut sessions = SessionTracker::new();
		sessions.set_label(5, "Work PC", ModState::Disabled);
		assert_eq!(sessions.label(5, ModState::Disabled), None);
		sessions.set_label(5, "Work PC", ModState::Enabled);
		assert_eq!(sessions.label(5, ModState::Enabled), Some("Work PC"));
		assert!(!sessions.register_session(5, ModState::Disabled));
		assert!(sessions.register_session(5, ModState::Enabled));

		assert_eq!(settings_animation_ms(200, ModState::Disabled), 200);
		assert_eq!(settings_animation_ms(200, ModState::Enabled), 0);
		assert_eq!(
			client_theme_palette([60, 120, 180], ModState::Disabled),
			None
		);
		assert_eq!(
			client_theme_palette([60, 120, 180], ModState::Enabled),
			Some(([10, 20, 30], [60, 120, 180]))
		);
		assert!(!should_suppress_log_line(
			"[GatewaySocket] hi",
			ModState::Disabled
		));
		assert!(should_suppress_log_line(
			"[GatewaySocket] hi",
			ModState::Enabled
		));
		assert_eq!(
			extract_copyable_text_file("note.txt", b"hello", ModState::Disabled),
			None
		);
		assert_eq!(
			extract_copyable_text_file("note.txt", b"hello", ModState::Enabled),
			Some("hello")
		);
		assert_eq!(
			dearrow_title("WOW AMAZING!!!", ModState::Disabled),
			"WOW AMAZING!!!"
		);
		assert_eq!(
			dearrow_title("WOW AMAZING!!!", ModState::Enabled),
			"Wow amazing"
		);
	}

	#[test]
	fn batch3_experiments_embeds_commands_and_logger_enabled_vs_disabled() {
		let mut exps = ExperimentOverrides::new();
		exps.set("exp_1", 2);
		assert_eq!(exps.get("exp_1", ModState::Disabled), None);
		assert_eq!(exps.get("exp_1", ModState::Enabled), Some(2));

		assert_eq!(
			expression_clone_url(9, false, false, ModState::Disabled),
			None
		);
		assert_eq!(
			expression_clone_url(9, false, false, ModState::Enabled).as_deref(),
			Some("https://cdn.discordapp.com/emojis/9.png?size=512")
		);
		assert_eq!(spotify_embed_volume_percent(15, ModState::Disabled), 100);
		assert_eq!(spotify_embed_volume_percent(15, ModState::Enabled), 15);
		assert_eq!(
			youtube_nocookie_embed_url(
				"https://www.youtube.com/watch?v=dQw4w9WgXcQ",
				ModState::Disabled
			),
			None
		);
		assert_eq!(
			youtube_nocookie_embed_url(
				"https://www.youtube.com/watch?v=dQw4w9WgXcQ",
				ModState::Enabled
			)
			.as_deref(),
			Some("https://www.youtube-nocookie.com/embed/dQw4w9WgXcQ")
		);
		assert_eq!(
			parse_friend_invite_command("/create friend invite", ModState::Disabled),
			None
		);
		assert_eq!(
			parse_friend_invite_command("/create friend invite", ModState::Enabled),
			Some(FriendInviteCommand::Create)
		);
		assert!(!should_show_full_search_context(ModState::Disabled));
		assert!(should_show_full_search_context(ModState::Enabled));
		assert!(!should_enable_chatbox_user_actions(ModState::Disabled));
		assert!(should_enable_chatbox_user_actions(ModState::Enabled));

		let (mut game, mut spotify) = (true, true);
		toggle_activity_sharing(&mut game, &mut spotify, false, ModState::Disabled);
		assert!(game);
		toggle_activity_sharing(&mut game, &mut spotify, false, ModState::Enabled);
		assert!(!game);

		assert!(gif_search_url("cat", GifProvider::Tenor, ModState::Disabled).contains("klipy"));
		assert!(gif_search_url("cat", GifProvider::Tenor, ModState::Enabled).contains("tenor"));
		assert!(!should_open_greet_sticker_picker(true, ModState::Disabled));
		assert!(should_open_greet_sticker_picker(true, ModState::Enabled));
		assert!(should_publish_activity(
			"League",
			&["league"],
			ModState::Disabled
		));
		assert!(!should_publish_activity(
			"League",
			&["league"],
			ModState::Enabled
		));

		let (mut zoom, mut radius) = (1.0, 100.0);
		apply_image_zoom_scroll(&mut zoom, &mut radius, 2.0, false, ModState::Disabled);
		assert_eq!(zoom, 1.0);
		apply_image_zoom_scroll(&mut zoom, &mut radius, 2.0, false, ModState::Enabled);
		assert_eq!(zoom, 1.5);

		let friends = BTreeSet::from([1]);
		assert!(implicit_friend_ids(&[1, 2], &friends, ModState::Disabled).is_empty());
		assert_eq!(
			implicit_friend_ids(&[1, 2], &friends, ModState::Enabled),
			vec![2]
		);

		let mut mem = LastChannelMemory::default();
		mem.record(Some(1), 2, ModState::Enabled);
		assert_eq!(mem.restore(ModState::Disabled), None);
		assert_eq!(mem.restore(ModState::Enabled), Some((Some(1), 2)));

		assert_eq!(
			select_loading_quote(&["q1"], 0, "def", ModState::Disabled),
			"def"
		);
		assert_eq!(
			select_loading_quote(&["q1"], 0, "def", ModState::Enabled),
			"q1"
		);
		assert_eq!(
			parse_message_link("https://discord.com/channels/1/2/3", ModState::Disabled),
			None
		);
		assert_eq!(
			parse_message_link("https://discord.com/channels/1/2/3", ModState::Enabled),
			Some((Some(1), 2, 3))
		);

		let mut logger = MessageLogger::new();
		logger.log_edit(10, "before", ModState::Enabled);
		logger.log_delete(11, "gone", ModState::Enabled);
		assert!(logger.edit_history(10, ModState::Disabled).is_empty());
		assert_eq!(logger.edit_history(10, ModState::Enabled), &["before"]);
		assert_eq!(logger.deleted_content(11, ModState::Disabled), None);
		assert_eq!(logger.deleted_content(11, ModState::Enabled), Some("gone"));
	}

	#[test]
	fn batch3_remaining_mods_enabled_vs_disabled() {
		assert_eq!(
			format_music_presence("Artist", "Song", ModState::Disabled),
			None
		);
		assert_eq!(
			format_music_presence("Artist", "Song", ModState::Enabled).as_deref(),
			Some("Listening to Song by Artist")
		);
		assert!(mutual_group_dm_ids(&[(10, &[1, 2])], 2, ModState::Disabled).is_empty());
		assert_eq!(
			mutual_group_dm_ids(&[(10, &[1, 2])], 2, ModState::Enabled),
			vec![10]
		);

		let cfg = GuildJoinDefaults {
			muted: true,
			suppress_everyone: true,
			suppress_roles: false,
		};
		assert!(!effective_new_guild_defaults(cfg, ModState::Disabled).muted);
		assert!(effective_new_guild_defaults(cfg, ModState::Enabled).muted);
		assert_eq!(effective_system_badge_count(7, ModState::Disabled), 7);
		assert_eq!(effective_system_badge_count(7, ModState::Enabled), 0);

		assert_eq!(
			step_oneko([0.0, 0.0], [10.0, 0.0], 5.0, ModState::Disabled),
			None
		);
		assert_eq!(
			step_oneko([0.0, 0.0], [10.0, 0.0], 5.0, ModState::Enabled),
			Some([5.0, 0.0])
		);
		assert!(!supports_indefinite_invite_pause(ModState::Disabled));
		assert!(supports_indefinite_invite_pause(ModState::Enabled));
		assert!(!should_bypass_permission_lockout(ModState::Disabled));
		assert!(should_bypass_permission_lockout(ModState::Enabled));
		assert_eq!(petpet_frame_scale(1, ModState::Disabled), None);
		assert!(petpet_frame_scale(1, ModState::Enabled).is_some());
		assert!(!should_show_pip_button(true, ModState::Disabled));
		assert!(should_show_pip_button(true, ModState::Enabled));

		let mut pins = PinnedDms::default();
		pins.toggle_pin(99, ModState::Enabled);
		assert!(pins.list(ModState::Disabled).is_empty());
		assert_eq!(pins.list(ModState::Enabled), &[99]);

		assert_eq!(
			step_quick_reply_index(None, 3, true, ModState::Disabled),
			None
		);
		assert_eq!(
			step_quick_reply_index(None, 3, true, ModState::Enabled),
			Some(2)
		);
		assert!(
			detect_removed_ids(
				&BTreeSet::from([1, 2]),
				&BTreeSet::from([2]),
				ModState::Disabled
			)
			.is_empty()
		);
		assert_eq!(
			detect_removed_ids(
				&BTreeSet::from([1, 2]),
				&BTreeSet::from([2]),
				ModState::Enabled
			),
			vec![1]
		);
		assert_eq!(format_user_review("bob", "nice", ModState::Disabled), None);
		assert_eq!(
			format_user_review("bob", "nice", ModState::Enabled).as_deref(),
			Some("bob: nice")
		);
		assert!(!should_use_secret_ringtone(false, ModState::Disabled));
		assert!(should_use_secret_ringtone(false, ModState::Enabled));
		assert!(format_server_info(1, "S", 10, 2, ModState::Disabled).is_none());
		assert!(format_server_info(1, "S", 10, 2, ModState::Enabled).is_some());
		assert!(format_server_list_indicators(3, 5, ModState::Disabled).is_none());
		assert_eq!(
			format_server_list_indicators(3, 5, ModState::Enabled).as_deref(),
			Some("3 Online • 5 Servers")
		);
		assert_eq!(normalize_codeblock_lang("rs", ModState::Disabled), None);
		assert_eq!(
			normalize_codeblock_lang("rs", ModState::Enabled),
			Some("rust")
		);
		assert!(!should_show_hidden_things(ModState::Disabled));
		assert!(should_show_hidden_things(ModState::Enabled));
		assert_eq!(
			format_spotify_controls("Track", 65, 180, ModState::Disabled),
			None
		);
		assert_eq!(
			format_spotify_controls("Track", 65, 180, ModState::Enabled).as_deref(),
			Some("Track (01:05 / 03:00)")
		);
		assert!(!can_listen_along_without_pause(ModState::Disabled));
		assert!(can_listen_along_without_pause(ModState::Enabled));
		assert_eq!(
			format_spotify_share(
				"track",
				"https://open.spotify.com/track/1",
				ModState::Disabled
			),
			None
		);
		assert!(
			format_spotify_share(
				"track",
				"https://open.spotify.com/track/1",
				ModState::Enabled
			)
			.is_some()
		);
		assert_eq!(
			summarize_startup_timings(&[("init", 50)], ModState::Disabled),
			None
		);
		assert_eq!(
			summarize_startup_timings(&[("init", 50)], ModState::Enabled).as_deref(),
			Some("Startup total: 50 ms (1 phases)")
		);
		assert_eq!(
			max_super_reaction_animations(2, ModState::Disabled),
			usize::MAX
		);
		assert_eq!(max_super_reaction_animations(2, ModState::Enabled), 2);
		assert!(message_theme_attributes(1, true, ModState::Disabled).is_empty());
		assert_eq!(
			message_theme_attributes(1, true, ModState::Enabled).len(),
			2
		);
		assert_eq!(
			translate_url("hello", "es", TranslateProvider::Google, ModState::Disabled),
			None
		);
		assert!(
			translate_url("hello", "es", TranslateProvider::Google, ModState::Enabled).is_some()
		);
		assert_eq!(max_avatar_crop_zoom(ModState::Disabled), 2.0);
		assert_eq!(max_avatar_crop_zoom(ModState::Enabled), 5.0);

		let usrbg = BTreeMap::from([(7, "https://usrbg.example/7.png".to_owned())]);
		assert_eq!(
			resolve_usrbg_banner(7, None, &usrbg, ModState::Disabled),
			None
		);
		assert_eq!(
			resolve_usrbg_banner(7, None, &usrbg, ModState::Enabled),
			Some("https://usrbg.example/7.png")
		);
		assert_eq!(
			resolve_reply_preview(None, Some("hi"), ModState::Disabled),
			None
		);
		assert_eq!(
			resolve_reply_preview(None, Some("hi"), ModState::Enabled),
			Some("hi")
		);
		assert_eq!(
			resolve_unknown_mention(1, Some("alice"), ModState::Disabled),
			"@1"
		);
		assert_eq!(
			resolve_unknown_mention(1, Some("alice"), ModState::Enabled),
			"@alice"
		);
		// Nothing cached means no name to resolve, so the id is the honest label in both
		// states rather than a made-up handle.
		assert_eq!(resolve_unknown_mention(1, None, ModState::Enabled), "@1");
		assert_eq!(
			format_vc_narration("Alice", "General", true, ModState::Disabled),
			None
		);
		assert_eq!(
			format_vc_narration("Alice", "General", true, ModState::Enabled).as_deref(),
			Some("Alice joined General")
		);
		assert_eq!(voice_message_download_name(55, ModState::Disabled), None);
		assert_eq!(
			voice_message_download_name(55, ModState::Enabled).as_deref(),
			Some("voice-message-55.ogg")
		);
		assert_eq!(encode_voice_waveform(&[0.5], ModState::Disabled), None);
		assert_eq!(
			encode_voice_waveform(&[0.5], ModState::Enabled),
			Some(vec![128])
		);
		assert_eq!(
			format_xsoverlay_payload("Hi", "Msg", ModState::Disabled),
			None
		);
		assert!(format_xsoverlay_payload("Hi", "Msg", ModState::Enabled).is_some());
		assert_eq!(
			clean_youtube_embed_url("https://youtu.be/abc?gclid=1", ModState::Disabled),
			None
		);
		assert_eq!(
			clean_youtube_embed_url("https://youtu.be/abc?gclid=1", ModState::Enabled).as_deref(),
			Some("https://www.youtube-nocookie.com/embed/abc")
		);
	}

	#[test]
	fn text_files_and_voice_waveforms_enabled_vs_disabled() {
		let notes = b"line one\nline two";
		assert_eq!(
			extract_copyable_text_file("a.txt", notes, ModState::Disabled),
			None
		);
		assert_eq!(
			extract_copyable_text_file("a.txt", notes, ModState::Enabled),
			Some("line one\nline two")
		);
		// A binary payload and an unknown extension both stay unread.
		assert_eq!(
			extract_copyable_text_file("a.bin", &[0, 159, 146, 150], ModState::Enabled),
			None
		);
		assert_eq!(
			extract_copyable_text_file("image.png", notes, ModState::Enabled),
			None
		);
		// The bound is enforced, so an oversized file is never copied wholesale.
		let huge = vec![b'a'; 256 * 1024 + 1];
		assert_eq!(
			extract_copyable_text_file("a.txt", &huge, ModState::Enabled),
			None
		);

		assert_eq!(voice_message_download_name(55, ModState::Disabled), None);
		assert_eq!(
			voice_message_download_name(55, ModState::Enabled).as_deref(),
			Some("voice-message-55.ogg")
		);
	}
}
