//! Bounded native text formatting. No HTML renderer, image loader, or automatic URL access.
use egui::{FontId, Stroke, TextFormat, text::LayoutJob};
use model::Id;
use pulldown_cmark::{CodeBlockKind, Event, LinkType, Options, Parser, Tag, TagEnd};
use std::collections::HashMap;
use unicode_segmentation::UnicodeSegmentation;

/// Maximum rendered source bytes; metadata fingerprints use the same boundary.
pub(crate) const MAX_INPUT: usize = 8192;
const MAX_EVENTS: usize = 512;
const MAX_DEPTH: usize = 16;
const MAX_LINKS: usize = 16;
const MAX_SPOILERS: u8 = 32;
const MAX_BLOCKS: usize = 32;
const PREVIEW_EMOJI_SIZE: f32 = 16.0;
/// Space on each side of a channel icon inside a reply preview pill.
const PREVIEW_ICON_GAP: f32 = 2.0;
const PREVIEW_TEXT_SIZE: f32 = 13.0;

/// Whether the gap between a code block and the following text is removed.
///
/// A process-wide flag for the same reason as `local_time`: the code block is laid out deep
/// inside the message renderer, and threading the preference through every call site is
/// not worth the churn. Set once per frame alongside the other preference syncs.
static FIX_CODEBLOCK_GAP: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static SHIKI_CODEBLOCKS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Whether the gap below a code block is removed.
pub fn fix_codeblock_gap() -> bool {
	FIX_CODEBLOCK_GAP.load(std::sync::atomic::Ordering::Relaxed)
}

/// Whether `shikiCodeblocks` language label normalization is enabled.
pub fn shiki_codeblocks() -> bool {
	SHIKI_CODEBLOCKS.load(std::sync::atomic::Ordering::Relaxed)
}

/// Applies [`shiki_codeblocks`]. Called once per frame alongside the other preference syncs.
pub fn set_shiki_codeblocks(enabled: bool) {
	SHIKI_CODEBLOCKS.store(enabled, std::sync::atomic::Ordering::Relaxed);
}

/// Applies [`fix_codeblock_gap`]. Called once per frame alongside the other preference syncs.
pub fn set_fix_codeblock_gap(fix: bool) {
	FIX_CODEBLOCK_GAP.store(fix, std::sync::atomic::Ordering::Relaxed);
}

/// Whether leading whitespace common to all lines of a code block is stripped.
///
/// A process-wide flag for the same reason as `local_time`: the code block is laid out deep
/// inside the message renderer, and threading the preference through every call site is
/// not worth the churn. Set once per frame alongside the other preference syncs.
static UNINDENT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Whether common leading whitespace is stripped from code blocks.
pub fn unindent() -> bool {
	UNINDENT.load(std::sync::atomic::Ordering::Relaxed)
}

/// Applies [`unindent`]. Called once per frame alongside the other preference syncs.
pub fn set_unindent(enabled: bool) {
	UNINDENT.store(enabled, std::sync::atomic::Ordering::Relaxed);
}

pub(crate) struct PreviewEmoji {
	at: usize,
	/// Bytes of placeholder text standing in for `text`.
	len: usize,
	text: String,
	image: PreviewImage,
}

enum PreviewImage {
	Emoji(usize),
	Channel(crate::icons::Icon),
}

/// True when the raw source escapes the token at `at` with an odd run of backslashes.
fn escaped(source: &str, at: usize) -> bool {
	source[..at]
		.bytes()
		.rev()
		.take_while(|b| *b == b'\\')
		.count()
		% 2 == 1
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
struct Style {
	strong: bool,
	italic: bool,
	underline: bool,
	code: bool,
	strike: bool,
	quote: bool,
	/// Discord heading level 1–3; zero for body text.
	heading: u8,
	/// Discord `-# ` subtext: smaller, quieter body text.
	small: bool,
	link: Option<usize>,
	/// Separate ranges that store the same URL. Zero means this span is not a link.
	link_occurrence: u32,
	/// Only bare URLs and angle autolinks get native message chips; masked labels stay text.
	message_link: bool,
	mention: Option<Id>,
	role: Option<Id>,
	role_color: Option<u32>,
	mass_mention: bool,
	channel: Option<Id>,
	/// Discord `<t:seconds[:style]>` reference: rendered fresh each frame, never at parse time.
	timestamp: Option<(i64, u8)>,
	no_autolink: bool,
	spoiler: Option<u8>,
	/// Fenced code block index; the block widget replaces these spans when shown.
	block: Option<u8>,
}

/// Split styled text into Unicode BiDi runs in visual order. The text inside each run stays in
/// logical order so egui's shaper can still join Arabic-family scripts correctly.
fn bidi_spans(spans: &[(String, Style)]) -> Option<(Vec<(String, Style)>, bool)> {
	if spans.iter().all(|(text, _)| text.is_ascii()) {
		return None;
	}
	let text: String = spans.iter().map(|(text, _)| text.as_str()).collect();
	let bidi = unicode_bidi::BidiInfo::new(&text, None);
	if !bidi.has_rtl() {
		return None;
	}
	let right_aligned = bidi
		.paragraphs
		.iter()
		.find(|paragraph| {
			text[paragraph.range.clone()]
				.chars()
				.any(|c| !c.is_whitespace())
		})
		.is_some_and(|paragraph| paragraph.level.is_rtl());
	let mut styled = Vec::with_capacity(spans.len());
	let mut start = 0;
	for (value, style) in spans {
		let end = start + value.len();
		styled.push((start..end, *style));
		start = end;
	}
	let mut visual: Vec<(String, Style)> = Vec::with_capacity(spans.len());
	for paragraph in &bidi.paragraphs {
		let (levels, runs) = bidi.visual_runs(paragraph, paragraph.range.clone());
		for run in runs {
			let rtl = levels.get(run.start).is_some_and(|level| level.is_rtl());
			let mut parts: Vec<_> = styled
				.iter()
				.filter_map(|(range, style)| {
					let start = range.start.max(run.start);
					let end = range.end.min(run.end);
					(start < end).then_some((start..end, *style))
				})
				.collect();
			if rtl {
				parts.reverse();
			}
			for (range, style) in parts {
				let value = text[range].to_owned();
				if let Some((last, last_style)) = visual.last_mut()
					&& *last_style == style
				{
					last.push_str(&value);
				} else {
					visual.push((value, style));
				}
			}
		}
	}
	Some((visual, right_aligned))
}
/// Emoji artwork is taller than the body font, so any line carrying it grows. Knowing this at
/// parse time lets every widget on a line reserve that height before the first one is placed.
fn has_artwork(spans: &[(String, Style)]) -> bool {
	spans.iter().any(|(text, style)| {
		if style.code {
			return false;
		}
		let mut offset = 0;
		while offset < text.len() {
			if crate::emoji::custom_prefix(&text[offset..]).is_some() {
				return true;
			}
			let len = text[offset..]
				.graphemes(true)
				.next()
				.expect("remaining text")
				.len();
			if crate::emoji::lookup(&text[offset..offset + len]).is_some() {
				return true;
			}
			offset += len;
		}
		false
	})
}
/// Discord draws a message that carries nothing but emoji at roughly three times the body
/// size. More than a couple of dozen of them stay inline, as they do in the official client.
const MAX_JUMBO: usize = 27;
fn only_emoji(spans: &[(String, Style)], blocks: &[CodeBlock], mentions: usize) -> bool {
	if !blocks.is_empty() || mentions > 0 {
		return false;
	}
	let mut count = 0;
	for (text, style) in spans {
		if style.code
			|| style.block.is_some()
			|| style.link.is_some()
			|| style.timestamp.is_some()
			|| style.channel.is_some()
			|| style.mention.is_some()
			|| style.role.is_some()
			|| style.mass_mention
			|| style.heading > 0
			|| style.small
			|| style.quote
		{
			return false;
		}
		let mut offset = 0;
		while offset < text.len() {
			if let Some((_, len)) = crate::emoji::custom_prefix(&text[offset..]) {
				count += 1;
				offset += len;
				continue;
			}
			let cluster = text[offset..]
				.graphemes(true)
				.next()
				.expect("remaining text");
			if crate::emoji::lookup(cluster).is_some() {
				count += 1;
			} else if !cluster.chars().all(char::is_whitespace) {
				return false;
			}
			offset += cluster.len();
		}
	}
	(1..=MAX_JUMBO).contains(&count)
}
/// One fenced block: its display text plus highlighting computed once at parse time.
pub struct CodeBlock {
	/// Sanitised fence info word, shown when no known language matches it.
	tag: String,
	language: Option<crate::highlight::Language>,
	/// Exact text for copying.
	code: String,
	/// Tab-expanded text when it differs from `code`; egui has no tab stops.
	display: Option<String>,
	/// Highlighting of the displayed text, computed once at parse time.
	segments: Vec<crate::highlight::Segment>,
}
pub struct Formatted {
	spans: Vec<(String, Style)>,
	blocks: Vec<CodeBlock>,
	mention_count: usize,
	/// Set when any span renders artwork, whose line is taller than the body font.
	artwork: bool,
	/// Set when the whole message is emoji, which Discord draws at a larger size.
	jumbo: bool,
	pub links: Vec<String>,
	pub limited: bool,
	pub spoilers: bool,
	/// Last id handed out by `next_link_occurrence`. Not message content.
	link_occurrence: u32,
}

#[derive(Default)]
pub struct FormatCache {
	entries: HashMap<(Id, u16), (String, Formatted, u64)>,
	bytes: usize,
	clock: u64,
}
impl FormatCache {
	pub fn retain(&mut self, mut keep: impl FnMut(Id) -> bool) {
		self.entries.retain(|(id, _), (source, parsed, _)| {
			if keep(*id) {
				true
			} else {
				self.bytes -= source.capacity() + parsed.bytes();
				false
			}
		});
	}
	pub fn get(&mut self, id: Id, source: &str) -> &Formatted {
		self.get_part(id, 0, source)
	}
	pub fn get_part(&mut self, message: Id, part: u16, source: &str) -> &Formatted {
		let id = (message, part);
		self.clock += 1;
		if self
			.entries
			.get(&id)
			.is_some_and(|(cached, _, _)| cached == source)
		{
			let entry = self.entries.get_mut(&id).expect("cached message");
			entry.2 = self.clock;
		} else {
			if let Some((source, parsed, _)) = self.entries.remove(&id) {
				self.bytes -= source.capacity() + parsed.bytes();
			}
			let mut end = source.len().min(64 * 1024);
			while !source.is_char_boundary(end) {
				end -= 1;
			}
			let parsed = Formatted::parse(source);
			let source = source[..end].to_owned();
			self.bytes += source.capacity() + parsed.bytes();
			self.entries.insert(id, (source, parsed, self.clock));
			while self.entries.len() > 512 || self.bytes > 1024 * 1024 {
				let oldest = *self
					.entries
					.iter()
					.min_by_key(|(_, entry)| entry.2)
					.expect("cache over budget")
					.0;
				let (source, parsed, _) = self.entries.remove(&oldest).expect("oldest entry");
				self.bytes -= source.capacity() + parsed.bytes();
			}
		}
		&self.entries.get(&id).expect("one bounded message fits").1
	}
}

/// The URL passed to the OS is exactly the normalized target displayed for confirmation.
pub fn external_url(input: &str) -> Option<String> {
	if input.len() > 2048 || input.chars().any(|c| c.is_control() || c == '\\') {
		return None;
	}
	let url = url::Url::parse(input).ok()?;
	(matches!(url.scheme(), "https" | "http")
		&& url.host_str().is_some()
		&& url.username().is_empty()
		&& url.password().is_none())
	.then(|| url.to_string())
}

pub(super) fn discord_url(channel: &model::Channel, message: Option<Id>) -> Option<String> {
	if channel.id.0 == 0 || message.is_some_and(|id| id.0 == 0) {
		return None;
	}
	let scope = match channel.guild {
		Some(guild) if guild.0 != 0 && !matches!(channel.kind, 1 | 3) => guild.to_string(),
		None if matches!(channel.kind, 1 | 3) => "@me".into(),
		_ => return None,
	};
	let mut url = format!("https://discord.com/channels/{scope}/{}", channel.id);
	if let Some(message) = message {
		url.push('/');
		url.push_str(&message.to_string());
	}
	Some(url)
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct ChatLink {
	pub guild: Option<Id>,
	pub channel: Id,
	pub message: Option<Id>,
}

/// Recognize the raw route, before URL parsing can remove dot segments or escaped dots.
/// Query/fragment text is preserved on the link but never changes the navigation identity.
pub(super) fn discord_chat_link(input: &str) -> Option<ChatLink> {
	if input.len() > 2048
		|| input
			.chars()
			.any(|chr| chr.is_control() || chr.is_whitespace() || chr == '\\')
	{
		return None;
	}
	let (scheme, rest) = input.split_once("://")?;
	if !scheme.eq_ignore_ascii_case("https") {
		return None;
	}
	let (authority, route) = rest.split_once('/')?;
	let host = authority.strip_suffix(":443").unwrap_or(authority);
	if ![
		"discord.com",
		"www.discord.com",
		"ptb.discord.com",
		"canary.discord.com",
		"discordapp.com",
		"www.discordapp.com",
		"ptb.discordapp.com",
		"canary.discordapp.com",
	]
	.iter()
	.any(|allowed| host.eq_ignore_ascii_case(allowed))
	{
		return None;
	}
	let path_end = route.find(['?', '#']).unwrap_or(route.len());
	let suffix = &route[path_end..];
	// Reject malformed escapes without decoding anything. Escaped bytes are allowed only
	// in the non-routing suffix, never in the authority or path.
	let mut escapes = suffix.bytes();
	while let Some(byte) = escapes.next() {
		if byte == b'%'
			&& !(escapes.next()?.is_ascii_hexdigit() && escapes.next()?.is_ascii_hexdigit())
		{
			return None;
		}
	}
	let route = &route[..path_end];
	let id = |value: &str| {
		if value.is_empty()
			|| value.len() > 20
			|| value.starts_with('0')
			|| !value.bytes().all(|byte| byte.is_ascii_digit())
		{
			return None;
		}
		value.parse::<u64>().ok().filter(|id| *id != 0).map(Id)
	};
	// Accept at most one trailing slash, not arbitrary extra empty path components.
	let mut path = route.strip_suffix('/').unwrap_or(route).split('/');
	if path.next()? != "channels" {
		return None;
	}
	let guild = match path.next()? {
		"@me" => None,
		value => Some(id(value)?),
	};
	let channel = id(path.next()?)?;
	let message = match path.next() {
		Some(value) => Some(id(value)?),
		None => None,
	};
	path.next().is_none().then_some(ChatLink {
		guild,
		channel,
		message,
	})
}

pub(super) fn confirm_external_link_with_native(
	ctx: &egui::Context,
	opening: &mut Option<String>,
	confirm_links: bool,
	open_in_app: bool,
) {
	if open_in_app {
		let target = opening.as_deref().and_then(|url| {
			crate::vencord_mods::rewrite_open_in_app(url, crate::vencord_mods::ModState::Enabled)
		});
		if let Some(target) = target {
			ctx.open_url(egui::OpenUrl::new_tab(target));
			*opening = None;
			return;
		}
	}
	confirm_external_link(ctx, opening, confirm_links);
}

pub(super) fn confirm_external_link(
	ctx: &egui::Context,
	opening: &mut Option<String>,
	confirm_links: bool,
) {
	let Some(target) = opening.as_deref().and_then(external_url) else {
		*opening = None;
		return;
	};
	let discord = url::Url::parse(&target).is_ok_and(|url| {
		url.scheme() == "https"
			&& url.port().is_none()
			&& url.host_str().is_some_and(|host| {
				[
					"discord.com",
					"discord.gg",
					"discordapp.com",
					"discordapp.net",
				]
				.iter()
				.any(|domain| {
					host == *domain
						|| host
							.strip_suffix(domain)
							.is_some_and(|prefix| prefix.ends_with('.'))
				})
			})
	});
	if !confirm_links || discord {
		ctx.open_url(egui::OpenUrl::new_tab(target));
		*opening = None;
		return;
	}
	let mut confirm = false;
	let mut cancel = false;
	let response = crate::dialog::Dialog::new(
		"confirm-external-link",
		crate::i18n::translate("markdown-confirm-external-link-open-external-link"),
	)
	.subtitle(crate::i18n::translate(
		"markdown-confirm-external-link-this-destination-opens-in-your-default-browser",
	))
	.width(460.0)
	.show(ctx, |d| {
		d.content(|ui| {
			let colors = crate::design::palette(ui);
			egui::Frame::new()
				.fill(colors.base)
				.stroke(egui::Stroke::new(1.0, colors.border))
				.corner_radius(8)
				.inner_margin(egui::Margin::symmetric(12, 10))
				.show(ui, |ui| {
					ui.set_width(ui.available_width());
					ui.add(
						egui::Label::new(egui::RichText::new(&target).monospace().size(13.0))
							.wrap()
							.selectable(true),
					);
				});
		});
		d.footer(|ui| {
			confirm = crate::dialog::action(
				ui,
				"markdown-confirm-external-link-open-in-browser",
				crate::dialog::Action::Primary,
			)
			.clicked();
			cancel = crate::dialog::action(
				ui,
				"markdown-confirm-external-link-cancel",
				crate::dialog::Action::Neutral,
			)
			.clicked();
		});
	});
	cancel |= response.close;
	if confirm && !cancel {
		// Revalidate the exact normalized destination shown above before emitting an OS action.
		if let Some(url) = external_url(&target) {
			ctx.open_url(egui::OpenUrl::new_tab(url));
		}
	}
	if confirm || cancel {
		*opening = None;
	}
}

/// Insert a newline before a closing ``` that ends a line of fenced content and after one that
/// is followed by more text, so CommonMark sees the fence Discord would. A fence whose opening
/// line already holds the closing run (` ```one line``` `) is left for the code-span path.
fn normalize_fences(input: &str) -> std::borrow::Cow<'_, str> {
	let bytes = input.as_bytes();
	let mut out: Option<String> = None;
	let mut open = false;
	let mut i = 0;
	let mut copied = 0;
	while let Some(offset) = input[i..].find("```") {
		let at = i + offset;
		let mut run_end = at;
		while run_end < bytes.len() && bytes[run_end] == b'`' {
			run_end += 1;
		}
		let line_end = input[run_end..]
			.find('\n')
			.map_or(input.len(), |n| run_end + n);
		if !open {
			if input[run_end..line_end].contains("```") {
				// Single-line fence pair: skip past the closing run on this line.
				let close = run_end + input[run_end..line_end].find("```").unwrap_or(0);
				let mut close_end = close;
				while close_end < bytes.len() && bytes[close_end] == b'`' {
					close_end += 1;
				}
				i = close_end;
				continue;
			}
			open = true;
			i = line_end;
			continue;
		}
		let line_start = input[..at].rfind('\n').map_or(0, |n| n + 1);
		let own_line = input[line_start..at].trim().is_empty();
		let trailing = input[run_end..line_end].trim().is_empty();
		if !own_line || !trailing {
			let out = out.get_or_insert_with(|| String::with_capacity(input.len() + 8));
			if !own_line {
				out.push_str(&input[copied..at]);
				out.push('\n');
				copied = at;
			}
			if !trailing {
				out.push_str(&input[copied..run_end]);
				out.push('\n');
				copied = run_end;
			}
		}
		open = false;
		i = run_end;
	}
	match out {
		Some(mut out) => {
			out.push_str(&input[copied..]);
			std::borrow::Cow::Owned(out)
		}
		None => std::borrow::Cow::Borrowed(input),
	}
}

/// Discord quotes a line only for `> ` or `>>> ` (a space after the marker); CommonMark also
/// quotes `>text`. Escape such bare markers at line starts outside code so they stay
/// literal text. Only inserted backslashes differ from the input.
fn escape_bare_quotes(input: &str) -> std::borrow::Cow<'_, str> {
	if !input.contains('>') {
		return std::borrow::Cow::Borrowed(input);
	}
	let mut out: Option<String> = None;
	let mut copied = 0;
	let mut code = Parser::new_ext(input, Options::ENABLE_STRIKETHROUGH)
		.into_offset_iter()
		.filter_map(|(event, range)| {
			matches!(event, Event::Start(Tag::CodeBlock(_)) | Event::Code(_)).then_some(range)
		})
		.peekable();
	let mut start = 0;
	while start < input.len() {
		let end = input[start..].find('\n').map_or(input.len(), |n| start + n);
		let line = &input[start..end];
		let indent = line.len() - line.trim_start_matches(' ').len();
		let body = &line[indent..];
		if indent <= 3
			&& body.starts_with('>')
			&& !body.starts_with("> ")
			&& !body.starts_with(">>> ")
		{
			let at = start + indent;
			while code.peek().is_some_and(|range| range.end <= at) {
				code.next();
			}
			if !code.peek().is_some_and(|range| range.contains(&at)) {
				let out = out.get_or_insert_with(|| String::with_capacity(input.len() + 8));
				out.push_str(&input[copied..at]);
				out.push('\\');
				copied = at;
			}
		}
		start = end + 1;
	}
	match out {
		Some(mut out) => {
			out.push_str(&input[copied..]);
			std::borrow::Cow::Owned(out)
		}
		None => std::borrow::Cow::Borrowed(input),
	}
}

/// Everything one message body needs while its spans are laid out, so a quote can lay out its
/// own nested run without repeating the argument list.
struct Render<'a> {
	opening: &'a mut Option<String>,
	users: &'a [model::User],
	source: Option<&'a crate::mentions::MentionSource<'a>>,
	profile: &'a mut crate::profiles::ProfileSession,
	channels: &'a [model::Channel],
	channel: &'a mut Option<Id>,
	guilds: &'a [model::Guild],
	roles: &'a [model::permissions::Role],
	images: &'a mut crate::avatars::Avatars,
	demo: bool,
	revealed: &'a mut u32,
	surface: &'a mut crate::select::Surface,
	query: &'a str,
	/// Row height reserved for artwork, so emoji and text share one baseline.
	line: Option<f32>,
	card_surface: crate::design::MessageCardSurface,
}

/// Whitespace, controls and zero-width characters: content with no visible text.
fn invisible(chr: char) -> bool {
	chr.is_whitespace()
		|| chr.is_control()
		|| matches!(chr, '\u{200b}'..='\u{200f}' | '\u{2060}'..='\u{2064}' | '\u{feff}')
}

/// Text and background of a role or mass mention: the role's own color, like Discord,
/// with the text adjusted for contrast. Uncolored roles use the mention palette.
fn mention_colors(ui: &egui::Ui, role_color: Option<u32>) -> (egui::Color32, egui::Color32) {
	let colors = crate::design::palette(ui);
	match role_color.filter(|rgb| *rgb != 0) {
		Some(rgb) => {
			let [r, g, b] = [(rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8];
			let background = egui::Color32::from_rgba_unmultiplied(r, g, b, 38);
			let behind = ui.visuals().panel_fill;
			(
				crate::design::role_name_color(rgb, behind, colors.mention_text),
				background,
			)
		}
		None => (colors.mention_text, colors.mention_bg),
	}
}

fn channel_reference_name<'a>(
	id: Id,
	channels: &'a [model::Channel],
	source: Option<&'a crate::mentions::MentionSource<'a>>,
) -> Option<&'a str> {
	source
		.and_then(|source| source.state.channel_reference_name(id))
		.or_else(|| {
			channels
				.iter()
				.find(|channel| {
					channel.id == id
						&& channel.guild.is_some()
						&& matches!(channel.kind, 0 | 5 | 10..=12 | 15 | 16)
				})
				.map(|channel| channel.name.as_str())
		})
}

/// Discord's quote rail and the gap between it and the quoted text.
const QUOTE_RAIL: i8 = 4;
const QUOTE_GAP: i8 = 8;

impl Formatted {
	/// Offline debug assertions for quote escaping and bounded literal fallbacks.
	#[cfg(all(debug_assertions, feature = "demo"))]
	pub fn debug_quote_regressions() {
		for source in [
			"~~~\n>text\n~~~",
			"```\n>text\n```",
			"~~~~\n~~~\n>text\n~~~~",
		] {
			assert_eq!(escape_bare_quotes(source), source);
			let parsed = Self::parse(source);
			assert_eq!(parsed.blocks.len(), 1);
			assert!(parsed.blocks[0].code.contains(">text"));
			assert!(!parsed.blocks[0].code.contains("\\>"));
		}
		let source = "```example```\n>text";
		assert_eq!(escape_bare_quotes(source), "```example```\n\\>text");
		let parsed = Self::parse(source);
		assert_eq!(parsed.blocks[0].code, "example");
		assert!(parsed.spans.iter().all(|(_, style)| !style.quote));
		assert!(
			parsed
				.spans
				.iter()
				.map(|(text, _)| text.as_str())
				.collect::<String>()
				.contains(">text")
		);
		for source in [
			format!(">raw\n{}", "*x* ".repeat(MAX_EVENTS)),
			format!(">raw\n{}", "||x|| ".repeat(33)),
			format!(">raw\n||{}", "x".repeat(MAX_INPUT)),
		] {
			let parsed = Self::parse(&source);
			assert!(parsed.limited);
			assert_eq!(parsed.spans[0].0, source[..source.len().min(MAX_INPUT)]);
			assert_eq!(parsed.spoilers, source.contains("||"));
		}
	}

	pub fn parse(source: &str) -> Self {
		let mut end = source.len().min(MAX_INPUT);
		while !source.is_char_boundary(end) {
			end -= 1;
		}
		if let Some((line_end, _)) = source[..end].match_indices('\n').nth(127) {
			end = line_end;
		}
		// Discord closes a fence at the end of any line (` ```js\ncode``` `); CommonMark needs
		// the closing fence on its own line. Only inserted newlines differ from the source.
		let normalized = normalize_fences(&source[..end]);
		let normalized = escape_bare_quotes(&normalized);
		let input: &str = &normalized;
		let mut output = Self {
			spans: Vec::new(),
			blocks: Vec::new(),
			mention_count: 0,
			links: Vec::new(),
			limited: end < source.len(),
			spoilers: false,
			artwork: false,
			jumbo: false,
			link_occurrence: 0,
		};
		let mut stack = Vec::new();
		let mut style = Style::default();
		// Spoiler scope is independent of Markdown's style stack: emphasis and
		// link boundaries may start or end inside a concealed region.
		let mut open_spoiler: Option<(usize, u8)> = None;
		let mut regions = 0;
		// Discord semantics that CommonMark lacks: `>>> ` quotes the rest of the message,
		// `> ` quotes exactly one line, `-# ` marks one line as subtext, and blank lines
		// between blocks are kept instead of collapsed.
		let mut quote_all = false;
		let mut quote_lazy = false;
		let mut subtext = false;
		let mut block_end = 0;
		let mut lists: Vec<Option<u64>> = Vec::new();
		let line_prefix = |at: usize| -> &str {
			let line_start = input[..at].rfind('\n').map_or(0, |i| i + 1);
			&input[line_start..at]
		};
		let literal = |text: &str, range: &std::ops::Range<usize>| {
			text == &input[range.clone()]
				&& input[..range.start]
					.bytes()
					.rev()
					.take_while(|b| *b == b'\\')
					.count() % 2 == 0
		};
		let mut events = Parser::new_ext(input, Options::ENABLE_STRIKETHROUGH)
			.into_offset_iter()
			.peekable();
		// Merge only unchanged source text. Entity/escape expansions stay separate and inert,
		// even when followed by an identical literal reference.
		let events = std::iter::from_fn(|| {
			let (event, mut range) = events.next()?;
			let event = match event {
				Event::Text(text) if literal(&text, &range) => {
					let mut joined = text.into_string();
					while let Some((Event::Text(next), next_range)) = events.peek() {
						if range.end != next_range.start || !literal(next, next_range) {
							break;
						}
						joined.push_str(next);
						range.end = next_range.end;
						events.next();
					}
					Event::Text(joined.into())
				}
				event => event,
			};
			Some((event, range))
		});
		for (count, (event, range)) in events.enumerate() {
			if count >= MAX_EVENTS || stack.len() > MAX_DEPTH {
				return Self::limited_literal(&source[..end], source.contains("||"));
			}
			style.spoiler = open_spoiler.map(|(_, region)| region);
			if quote_all {
				style.quote = true;
			} else if quote_lazy {
				style.quote = false;
			}
			style.small = subtext;
			if matches!(
				event,
				Event::Start(
					Tag::Paragraph
						| Tag::Heading { .. }
						| Tag::CodeBlock(_)
						| Tag::BlockQuote(_)
						| Tag::List(_) | Tag::Item
				) | Event::Rule
			) {
				// Source blank lines between blocks are kept. A block whose range excludes its
				// own line terminator (fenced code) contributes one newline that is not blank.
				if range.start > block_end && !output.spans.is_empty() {
					let mut blank = input[block_end..range.start].matches('\n').count();
					if blank > 0 && !input[..block_end].ends_with('\n') {
						blank -= 1;
					}
					// A blank line inside a `>>>` quote belongs to its rail, not to the text around it.
					for _ in 0..blank {
						output.push(
							"\n",
							Style {
								quote: style.quote,
								..Style::default()
							},
						);
					}
				}
				block_end = block_end.max(range.start);
			}
			match event {
				Event::Start(tag) => {
					stack.push(style);
					match tag {
						Tag::Strong if input[range.start..].starts_with("__") => {
							style.underline = true;
						}
						Tag::Strong => style.strong = true,
						Tag::Heading { level, .. } => {
							let level = level as u8;
							if level <= 3 {
								style.strong = true;
								style.heading = level;
							} else {
								// Discord has three heading levels; deeper markers stay literal.
								output.push(&"#".repeat(usize::from(level)), style);
								output.push(" ", style);
							}
						}
						Tag::Emphasis => style.italic = true,
						Tag::Strikethrough => style.strike = true,
						Tag::CodeBlock(CodeBlockKind::Fenced(info)) => {
							style.code = true;
							style.block = output.open_block(&info);
						}
						// Discord has no indented code blocks: four leading spaces stay prose.
						Tag::CodeBlock(CodeBlockKind::Indented) | Tag::Paragraph => {}
						Tag::BlockQuote(_) => {
							style.quote = true;
							if input[range.start..].starts_with(">>>") {
								quote_all = true;
							}
						}
						Tag::List(start) => lists.push(start),
						Tag::Item => {
							output.push(&"  ".repeat(lists.len().saturating_sub(1)), style);
							match lists.last_mut() {
								Some(Some(number)) => {
									output.push(&format!("{number}. "), style);
									*number = number.saturating_add(1);
								}
								_ => output.push("• ", style),
							}
						}
						Tag::Link {
							dest_url,
							link_type,
							..
						} => {
							style.no_autolink = true;
							style.link = output.add_link(&dest_url);
							style.message_link = link_type == LinkType::Autolink;
							style.link_occurrence = if style.link.is_some() {
								output.next_link_occurrence()
							} else {
								0
							};
						}
						Tag::Image { .. } => {
							style.no_autolink = true;
							output.push("[image: ", style);
						}
						_ => {}
					}
				}
				Event::End(tag) => {
					match tag {
						TagEnd::Paragraph
						| TagEnd::Heading(_)
						| TagEnd::CodeBlock
						| TagEnd::BlockQuote(_)
						| TagEnd::Item => {
							// Fenced code text carries its own terminator and a quote's inner
							// blocks end their lines; neither may add a blank line.
							if !(matches!(tag, TagEnd::CodeBlock | TagEnd::BlockQuote(_))
								&& output.line_start())
							{
								output.push("\n", style);
							}
							if let Some(block) = style.block {
								output.close_block(block);
							}
							subtext = false;
							block_end = block_end.max(range.end);
						}
						TagEnd::List(_) => {
							lists.pop();
							block_end = block_end.max(range.end);
						}
						TagEnd::Image => output.push("]", style),
						_ => {}
					}
					if matches!(tag, TagEnd::BlockQuote(_)) {
						quote_lazy = false;
					}
					style = stack.pop().unwrap_or_default();
				}
				Event::Text(text) => {
					let mut range = range;
					let mut text: &str = &text;
					if !style.code
						&& text.starts_with("-# ")
						&& literal(text, &range)
						&& line_prefix(range.start)
							.chars()
							.all(|c| c == '>' || c == ' ')
					{
						subtext = true;
						style.small = true;
						text = &text[3..];
						range.start += 3;
					}
					if style.code || text != &input[range.clone()] {
						output.push(text, style);
						if let Some(block) = style.block {
							output.blocks[usize::from(block)].code.push_str(text);
						}
					} else {
						// A raw-equal Text event can begin with one escaped character
						// followed by ordinary source text. Keep that first character
						// inert without suppressing later literal spoiler delimiters.
						let escaped = if literal(text, &range) {
							0
						} else {
							text.chars().next().map_or(0, char::len_utf8)
						};
						output.push(&text[..escaped], style);
						if !output.push_spoiler_literal(
							&text[escaped..],
							style,
							&mut open_spoiler,
							&mut regions,
						) {
							return Self::limited_literal(&source[..end], true);
						}
					}
				}
				Event::Html(text) | Event::InlineHtml(text) => {
					let inert = Style {
						no_autolink: true,
						..style
					};
					if literal(&text, &range) {
						if !output.push_spoiler_literal(
							&text,
							inert,
							&mut open_spoiler,
							&mut regions,
						) {
							return Self::limited_literal(&source[..end], true);
						}
					} else {
						output.push(&text, inert);
					}
				}
				// ` ```code``` ` on one line is a fence to Discord but a code span to CommonMark.
				Event::Code(text) if input[range.clone()].starts_with("```") => {
					let block = output.open_block("");
					let style = Style {
						code: true,
						block,
						..style
					};
					output.push(&text, style);
					if let Some(block) = block {
						output.blocks[usize::from(block)].code.push_str(&text);
						output.close_block(block);
					}
				}
				Event::Code(text) => output.push(
					&text,
					Style {
						code: true,
						..style
					},
				),
				Event::SoftBreak | Event::HardBreak => {
					subtext = false;
					if style.quote && !quote_all && !quote_lazy {
						// A `> ` quote covers one line; CommonMark's lazy continuation does not.
						quote_lazy = !input[range.end..].trim_start_matches(' ').starts_with('>');
					}
					output.push("\n", style);
				}
				Event::Rule => output.push("────────\n", style),
				_ => {}
			}
		}
		if let Some((opening, region)) = open_spoiler {
			if end < source.len() {
				// A closing delimiter may be outside our byte/line window.
				return Self::limited_literal(&source[..end], true);
			}
			// An unmatched opening delimiter is literal, including its contents.
			for (_, style) in &mut output.spans[opening..] {
				if style.spoiler == Some(region) {
					style.spoiler = None;
				}
			}
		}
		// Block endings separate content, but the final one must not add an empty chat line.
		for (text, _) in output.spans.iter_mut().rev() {
			text.truncate(text.trim_end_matches('\n').len());
			if !text.is_empty() {
				break;
			}
		}
		output.artwork = has_artwork(&output.spans)
			|| output
				.links
				.iter()
				.any(|url| model::ImageShare::from_url(url).is_some());
		output.jumbo = only_emoji(&output.spans, &output.blocks, output.mention_count);
		output
	}
	pub fn missing_channel_reference(
		&self,
		state: &client_core::State,
		revealed: u32,
	) -> Option<Id> {
		self.spans.iter().find_map(|(_, style)| {
			style
				.channel
				.filter(|_| {
					style
						.spoiler
						.is_none_or(|region| revealed & 1 << region != 0)
				})
				.filter(|id| {
					state.channel(*id).is_none() && state.channel_reference_name(*id).is_none()
				})
		})
	}
	fn limited_literal(input: &str, concealed: bool) -> Self {
		let mut formatted = Self {
			spans: vec![(
				input.to_owned(),
				Style {
					spoiler: concealed.then_some(0),
					..Default::default()
				},
			)],
			blocks: Vec::new(),
			mention_count: 0,
			links: Vec::new(),
			limited: true,
			spoilers: concealed,
			artwork: false,
			jumbo: false,
			link_occurrence: 0,
		};
		formatted.artwork = has_artwork(&formatted.spans);
		formatted.jumbo = only_emoji(&formatted.spans, &formatted.blocks, formatted.mention_count);
		formatted
	}
	fn push_spoiler_literal(
		&mut self,
		text: &str,
		mut style: Style,
		open: &mut Option<(usize, u8)>,
		regions: &mut u8,
	) -> bool {
		let mut consumed = 0;
		let mut search = 0;
		while let Some(offset) = text[search..].find("||") {
			let start = search + offset;
			search = start + 1;
			if text[..start]
				.bytes()
				.rev()
				.take_while(|byte| *byte == b'\\')
				.count() % 2 != 0
			{
				continue;
			}
			self.push_literal(&text[consumed..start], style);
			if let Some((opening, region)) = open.take() {
				// Spoilers hiding nothing visible (Discord's ping-hiding trick repeats
				// hundreds) merge with an adjacent empty one, so they use one region.
				let empty = self.spans[opening + 1..]
					.iter()
					.all(|(text, _)| text.chars().all(invisible));
				let merged = empty
					&& opening > 0 && self.spans[opening - 1].0.is_empty()
					&& self.spans[opening - 1].1.spoiler.is_some();
				if merged {
					self.spans.truncate(opening);
				} else {
					if empty {
						self.spans.truncate(opening + 1);
					}
					// Retain an empty marker so an empty paired region still has a reveal control.
					self.spans[opening].0.clear();
					self.spans[opening].1.spoiler = Some(region);
					// A region reused at the cap already counts.
					if region == *regions {
						*regions += 1;
					}
				}
				self.spoilers = true;
				style.spoiler = None;
			} else {
				// At the cap, a spoiler directly after an empty one may still merge into it,
				// so it provisionally shares that region instead of concealing everything.
				let region = if *regions < MAX_SPOILERS {
					*regions
				} else if let Some(previous) = self
					.spans
					.last()
					.and_then(|(text, previous)| previous.spoiler.filter(|_| text.is_empty()))
				{
					previous
				} else {
					return false;
				};
				let opening = self.spans.len();
				self.push("||", style);
				*open = Some((opening, region));
				style.spoiler = Some(region);
			}
			consumed = start + 2;
			search = consumed;
		}
		self.push_literal(&text[consumed..], style);
		true
	}
	fn push_literal(&mut self, text: &str, style: Style) {
		if style.no_autolink {
			self.push(text, style);
		} else {
			self.push_mentions(text, style, text);
		}
	}
	fn add_link(&mut self, target: &str) -> Option<usize> {
		let normalized = external_url(target)?;
		// Keep the original spelling whenever normalization could yield a chat route.
		// Otherwise a raw /../ or /%2e%2e/ attack becomes an internal link at click time.
		let url = if discord_chat_link(&normalized).is_some() {
			target.to_owned()
		} else {
			normalized
		};
		if let Some(index) = self.links.iter().position(|existing| *existing == url) {
			return Some(index);
		}
		if self.links.len() >= MAX_LINKS {
			return None;
		}
		self.links.push(url);
		Some(self.links.len() - 1)
	}
	fn next_link_occurrence(&mut self) -> u32 {
		self.link_occurrence = self.link_occurrence.saturating_add(1);
		self.link_occurrence
	}
	fn push_autolinks(&mut self, text: &str, style: Style) {
		let mut consumed = 0;
		let mut scanned = 0;
		for word in text.split_whitespace() {
			let start = scanned + text[scanned..].find(word).expect("word from source");
			scanned = start + word.len();
			let candidate = word.trim_start_matches(['(', '[', '{']);
			let mut target = candidate.trim_end_matches(['.', ',', ';', '!', '?', ']', '}']);
			while target.ends_with(')') && target.matches(')').count() > target.matches('(').count()
			{
				target = &target[..target.len() - 1];
			}
			if (target
				.get(..8)
				.is_some_and(|scheme| scheme.eq_ignore_ascii_case("https://"))
				|| target
					.get(..7)
					.is_some_and(|scheme| scheme.eq_ignore_ascii_case("http://")))
				&& let Some(link) = self.add_link(target)
			{
				let link_start = start + word.len() - candidate.len();
				self.push(&text[consumed..link_start], style);
				let link_occurrence = self.next_link_occurrence();
				self.push(
					target,
					Style {
						link: Some(link),
						link_occurrence,
						message_link: true,
						..style
					},
				);
				consumed = link_start + target.len();
			}
		}
		self.push(&text[consumed..], style);
	}
	fn push_mentions(&mut self, text: &str, style: Style, source: &str) {
		let mut consumed = 0;
		let mut raw_cursor = 0;
		for (start, _) in text.match_indices(['<', '@']) {
			if start < consumed {
				continue;
			}
			let reference = &text[start..];
			if let Some((seconds, kind, len)) = model::timestamp_prefix(reference) {
				let token = &text[start..start + len];
				let Some(raw_start) = source[raw_cursor..].find(token).map(|i| i + raw_cursor)
				else {
					continue;
				};
				raw_cursor = raw_start + len;
				if escaped(source, raw_start) {
					continue;
				}
				self.push_autolinks(&text[consumed..start], style);
				self.push(
					token,
					Style {
						timestamp: Some((seconds, kind)),
						..style
					},
				);
				consumed = start + len;
				continue;
			}
			let is_role = reference.starts_with("<@&");
			let (id, len, is_channel, mass_mention) =
				if let Some(len) = model::mass_mention_prefix(reference) {
					(None, len, false, true)
				} else {
					let is_channel = reference.starts_with("<#");
					let Some((id, len)) = (if is_channel {
						model::channel_mention_prefix(reference)
					} else if is_role {
						model::role_mention_prefix(reference)
					} else {
						model::user_mention_prefix(reference)
					}) else {
						continue;
					};
					(Some(id), len, is_channel, false)
				};
			if self.mention_count >= model::MAX_MENTIONS {
				self.limited = true;
				break;
			}
			let token = &text[start..start + len];
			let Some(raw_start) = source[raw_cursor..].find(token).map(|i| i + raw_cursor) else {
				continue;
			};
			raw_cursor = raw_start + len;
			if escaped(source, raw_start) {
				continue;
			}
			self.push_autolinks(&text[consumed..start], style);
			self.push(
				token,
				Style {
					mention: id.filter(|_| !is_channel && !is_role),
					role: id.filter(|_| is_role),
					mass_mention,
					channel: id.filter(|_| is_channel),
					..style
				},
			);
			self.mention_count += 1;
			consumed = start + len;
		}
		self.push_autolinks(&text[consumed..], style);
	}
	/// True when the message is only emoji, so the caller can draw it at the larger size.
	pub fn jumbo(&self) -> bool {
		self.jumbo
	}
	#[cfg(test)]
	pub fn show(&self, ui: &mut egui::Ui, opening: &mut Option<String>) {
		let mut profile = crate::profiles::ProfileSession::default();
		self.show_mentions(ui, opening, &[], &mut profile);
	}
	#[cfg(test)]
	pub fn show_mentions(
		&self,
		ui: &mut egui::Ui,
		opening: &mut Option<String>,
		users: &[model::User],
		profile: &mut crate::profiles::ProfileSession,
	) {
		self.show_with_images(
			ui,
			opening,
			users,
			None,
			profile,
			(&mut crate::avatars::Avatars::default(), true, &[]),
			crate::design::MessageCardSurface::Opaque,
		);
	}
	#[allow(clippy::too_many_arguments)]
	pub fn show_with_images(
		&self,
		ui: &mut egui::Ui,
		opening: &mut Option<String>,
		users: &[model::User],
		source: Option<&crate::mentions::MentionSource<'_>>,
		profile: &mut crate::profiles::ProfileSession,
		media: (&mut crate::avatars::Avatars, bool, &[model::Guild]),
		card_surface: crate::design::MessageCardSurface,
	) {
		let (images, demo, guilds) = media;
		let mut revealed = u32::MAX;
		let mut surface = crate::select::Surface::new(ui, "body");
		self.show_references(
			ui,
			opening,
			users,
			source,
			profile,
			(&[], &mut None, guilds, &[]),
			(images, demo, &mut revealed),
			&mut surface,
			card_surface,
		);
		surface.finish(ui);
	}
	#[allow(clippy::too_many_arguments)]
	pub fn show_references(
		&self,
		ui: &mut egui::Ui,
		opening: &mut Option<String>,
		users: &[model::User],
		source: Option<&crate::mentions::MentionSource<'_>>,
		profile: &mut crate::profiles::ProfileSession,
		references: (
			&[model::Channel],
			&mut Option<Id>,
			&[model::Guild],
			&[model::permissions::Role],
		),
		media: (&mut crate::avatars::Avatars, bool, &mut u32),
		surface: &mut crate::select::Surface,
		card_surface: crate::design::MessageCardSurface,
	) {
		self.show_search(
			ui,
			opening,
			users,
			source,
			profile,
			references,
			media,
			surface,
			"",
			card_surface,
		);
	}
	#[allow(clippy::too_many_arguments)]
	pub fn show_search(
		&self,
		ui: &mut egui::Ui,
		opening: &mut Option<String>,
		users: &[model::User],
		source: Option<&crate::mentions::MentionSource<'_>>,
		profile: &mut crate::profiles::ProfileSession,
		references: (
			&[model::Channel],
			&mut Option<Id>,
			&[model::Guild],
			&[model::permissions::Role],
		),
		media: (&mut crate::avatars::Avatars, bool, &mut u32),
		surface: &mut crate::select::Surface,
		query: &str,
		card_surface: crate::design::MessageCardSurface,
	) {
		let (channels, channel, guilds, roles) = references;
		let (images, demo, revealed) = media;
		// Relative timestamps age without input; a coarse tick keeps them honest without a timer.
		if self
			.spans
			.iter()
			.any(|(_, style)| matches!(style.timestamp, Some((_, b'R'))))
		{
			ui.ctx()
				.request_repaint_after(std::time::Duration::from_secs(20));
		}
		// Wrapping rows only grow around widgets placed after the tallest one, so a
		// mention before an emoji would keep the body line height and ride above the
		// picture. A zero-width reservation gives every widget on the line the artwork
		// height first; text is then centred in the same row everywhere.
		let line = self.artwork.then(|| crate::emoji::inline_size(ui));
		let mut render = Render {
			opening,
			users,
			source,
			profile,
			channels,
			channel,
			guilds,
			roles,
			images,
			demo,
			revealed,
			surface,
			query,
			line,
			card_surface,
		};
		self.show_run(ui, &self.spans, &mut render, false);
	}
	/// One wrapped paragraph flow. `quoted` marks the nested run inside a quote rail, where
	/// another rail would repeat the indent instead of ending it.
	fn show_run(
		&self,
		ui: &mut egui::Ui,
		spans: &[(String, Style)],
		render: &mut Render<'_>,
		quoted: bool,
	) {
		let line = render.line;
		ui.allocate_ui_with_layout(
			egui::vec2(ui.available_width(), 0.0),
			egui::Layout::left_to_right(egui::Align::Min).with_main_wrap(true),
			|ui| {
				ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
				ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
				let reserve = |ui: &mut egui::Ui| {
					if let Some(height) = line {
						ui.allocate_space(egui::vec2(0.0, height));
					}
				};
				let mut start = 0;
				while start < spans.len() {
					// Discord's quote rail spans the whole block: a nested run keeps every
					// wrapped line inside the indent, and the rail is painted around it.
					if !quoted && spans[start].1.quote {
						let count = spans[start..]
							.iter()
							.take_while(|(_, style)| style.quote)
							.count();
						let mut quoted_spans = &spans[start..start + count];
						while quoted_spans
							.last()
							.is_some_and(|(text, _)| text.trim_matches('\n').is_empty())
						{
							quoted_spans = &quoted_spans[..quoted_spans.len() - 1];
						}
						if !quoted_spans.is_empty() {
							// Keep the full block height before an emoji's zero-width reservation
							// or a wrapped label can reset this horizontal flow's current row.
							ui.end_row();
							let colors = crate::design::palette(ui);
							let width = ui.max_rect().width();
							ui.allocate_ui_with_layout(
								egui::vec2(width, 0.0),
								egui::Layout::top_down(egui::Align::Min),
								|ui| {
									ui.set_width(width);
									let block = egui::Frame::new()
										.inner_margin(egui::Margin {
											left: QUOTE_RAIL + QUOTE_GAP,
											right: 0,
											top: 2,
											bottom: 2,
										})
										.show(ui, |ui| {
											self.show_run(ui, quoted_spans, render, true);
										});
									let rect = block.response.rect;
									ui.painter().rect_filled(
										egui::Rect::from_min_size(
											rect.left_top(),
											egui::vec2(f32::from(QUOTE_RAIL), rect.height()),
										),
										2.0,
										colors.selected,
									);
								},
							);
							ui.end_row();
						}
						start += count;
						continue;
					}
					let spoiler = spans[start].1.spoiler;
					if let Some(region) = spoiler
						&& *render.revealed & (1_u32 << region) == 0
					{
						// Hidden text never reaches labels, selection, tooltips, links,
						// mention actions, accessibility values or emoji image requests.
						let count = spans[start..]
							.iter()
							.take_while(|(_, style)| style.spoiler == spoiler)
							.count();
						// Like Discord, a concealed spoiler is a block the size of its text. The
						// text is only measured, never painted or exposed.
						// Ignore delimiters and invisible characters, which have no visible width.
						let hidden: String = spans[start..start + count]
							.iter()
							.flat_map(|(text, _)| text.chars())
							.filter(|chr| *chr != '|' && !invisible(*chr))
							.collect();
						let font = egui::TextStyle::Body.resolve(ui.style());
						let row = ui.fonts_mut(|fonts| fonts.row_height(&font));
						let measured = ui
							.fonts_mut(|fonts| {
								fonts.layout_no_wrap(hidden, font, egui::Color32::TRANSPARENT)
							})
							.size();
						let size = egui::vec2(
							measured
								.x
								.clamp(row * 0.5, ui.max_rect().width().max(row * 0.5)),
							measured.y.max(row),
						);
						// Occupy the message's row height; the block itself is text height.
						let (slot, response) = ui.allocate_exact_size(
							egui::vec2(size.x, size.y.max(render.line.unwrap_or(0.0))),
							egui::Sense::click(),
						);
						let rect = egui::Rect::from_center_size(slot.center(), size);
						let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
						response.widget_info(|| {
							egui::WidgetInfo::labeled(
								egui::Role::Button,
								ui.is_enabled(),
								crate::i18n::translate("markdown-show-run-reveal-spoiler"),
							)
						});
						if ui.is_rect_visible(rect) {
							let muted = crate::design::palette(ui).muted;
							let fill =
								muted.gamma_multiply(if response.hovered() { 0.7 } else { 0.55 });
							ui.painter()
								.rect_filled(rect, crate::channel_pill::RADIUS, fill);
						}
						render.surface.keep(&response);
						if response.clicked() {
							*render.revealed |= 1_u32 << region;
						}
						start += count;
						continue;
					}
					if spans[start].0.is_empty() {
						start += 1;
						continue;
					}
					if let Some(id) = spans[start].1.channel {
						reserve(ui);
						if let Some(pill) =
							crate::channel_pill::Pill::channel(id, render.channels, render.source)
						{
							let known = channel_reference_name(id, render.channels, render.source)
								.is_some();
							// Like Discord, selecting a channel reference copies `#name`.
							let copied = format!("#{}", pill.name);
							let response = pill
								.show(
									ui,
									render.images,
									render.demo,
									render.line,
									Some((&mut *render.surface, &copied)),
								)
								.on_hover_text(crate::i18n::translate(if known {
									"markdown-show-run-open-channel"
								} else {
									"markdown-show-run-load-channel"
								}));
							if response.clicked() {
								*render.channel = Some(id);
							}
						} else {
							// Like fenced code, this label brings its own galley: let the
							// block register it in reading order.
							let (galley_pos, galley, response) = egui::Label::new(&spans[start].0)
								.selectable(true)
								.layout_in_ui(ui);
							let response = response.on_hover_text(crate::i18n::translate(
								"markdown-show-run-channel-unavailable-or-unsupported-in-this-session",
							));
							render.surface.keep(&response);
							render.surface.embed(&response, galley_pos, galley);
						}
						start += 1;
						continue;
					}
					if let Some(id) = spans[start].1.mention {
						reserve(ui);
						let colors = crate::design::palette(ui);
						let user = crate::mentions::find_user(id, render.users, render.source);
						let label = if user.is_none() && crate::timeline::valid_user() {
							// `validUser` resolves an unknown mention from the friend cache. With
							// nothing cached there is no name to show, and the id the message
							// actually carries is the honest label, so keep it.
							let cached = render
								.source
								.and_then(|s| s.state.friend(id).map(|u| u.name.as_str()));
							crate::vencord_mods::resolve_unknown_mention(
								id.0,
								cached,
								crate::vencord_mods::ModState::Enabled,
							)
						} else {
							// Known or unknown, this is the label this client paints: the name
							// when it knows one, the raw id when it does not.
							crate::mentions::mention_label(id, render.users, render.source)
						};
						if crate::vencord_mods::should_show_mention_avatars(
							crate::timeline::mention_avatars().into(),
						) && let Some(u) = user
						{
							let avatar = render.images.show(ui, u, 14.0, render.demo);
							render.surface.keep(&avatar);
						}
						let response = crate::channel_pill::mention(
							ui,
							&label,
							colors.mention_text,
							colors.mention_bg,
							egui::Sense::click(),
							render.line,
							Some(&mut *render.surface),
						)
						.on_hover_text(crate::i18n::translate(
							"markdown-show-run-open-user-profile",
						));
						response.widget_info(|| {
							egui::WidgetInfo::labeled(
								egui::Role::Link,
								ui.is_enabled(),
								format!("{label}, user profile"),
							)
						});
						if response.clicked() || response.contains_pointer() {
							let opened = user.cloned().unwrap_or(model::User {
								id,
								name: format!("User {id}"),
								avatar: None,
								webhook: false,
								kind: Default::default(),
								discriminator: 0,
								primary_guild: None,
							});
							render.profile.person_click(ui, &response, None, &opened);
						}
						start += 1;
						continue;
					}
					if spans[start].1.role.is_some() || spans[start].1.mass_mention {
						reserve(ui);
						let style = spans[start].1;
						let role = style
							.role
							.and_then(|id| render.roles.iter().find(|role| role.id == id));
						let label = match style.role {
							Some(id) => format!(
								"@{}",
								role.map_or_else(
									|| format!("unknown-role ({id})"),
									|role| role.name.clone()
								)
							),
							None => spans[start].0.clone(),
						};
						let (color, background) =
							mention_colors(ui, role.map(|role| role.color).or(style.role_color));
						let response = crate::channel_pill::mention(
							ui,
							&label,
							color,
							background,
							egui::Sense::hover(),
							render.line,
							Some(&mut *render.surface),
						);
						response.widget_info(|| {
							egui::WidgetInfo::labeled(egui::Role::Label, ui.is_enabled(), &label)
						});
						start += 1;
						continue;
					}
					if let Some(block) = spans[start].1.block {
						let count = spans[start..]
							.iter()
							.take_while(|(_, style)| style.block == Some(block))
							.count();
						// Fenced code is a block element inside this wrapping horizontal flow.
						// Explicit row boundaries make egui reserve its full painted height,
						// rather than placing the following paragraph back on the same row.
						ui.end_row();
						let code_rect = Self::show_code_block(
							ui,
							&self.blocks[usize::from(block)],
							block,
							render.surface,
							render.card_surface,
						);
						ui.end_row();
						render.surface.exclude(code_rect);
						start += count;
						continue;
					}
					let target = spans[start].1.link;
					let link_occurrence = spans[start].1.link_occurrence;
					let native_message_link = spans[start].1.message_link;
					let count = spans[start..]
						.iter()
						.take_while(|(_, style)| {
							style.link == target
								&& style.link_occurrence == link_occurrence
								&& style.message_link == native_message_link
								&& style.spoiler == spoiler
								&& style.mention.is_none()
								&& style.role.is_none() && !style.mass_mention
								&& style.channel.is_none()
								&& style.block.is_none() && (quoted || !style.quote)
						})
						.count();
					// Block widgets (fenced code, a quote rail) already break the line: a
					// paragraph's trailing newline before one would otherwise add an empty row.
					let trimmed;
					let spans = if spans
						.get(start + count)
						.is_some_and(|(_, s)| s.block.is_some() || (!quoted && s.quote))
						&& spans[start + count - 1].0.ends_with('\n')
					{
						let mut copy = spans[start..start + count].to_vec();
						let last = &mut copy[count - 1].0;
						last.truncate(last.len() - 1);
						trimmed = copy;
						&trimmed[..]
					} else {
						&spans[start..start + count]
					};
					let resolved;
					let spans = if spans.iter().any(|(_, style)| style.timestamp.is_some()) {
						resolved = spans
							.iter()
							.map(|(text, style)| {
								if let Some((seconds, kind)) = style.timestamp {
									(
										crate::local_time::discord_timestamp(seconds, kind)
											.unwrap_or_else(|| text.clone()),
										*style,
									)
								} else {
									(text.clone(), *style)
								}
							})
							.collect::<Vec<_>>();
						&resolved[..]
					} else {
						spans
					};
					reserve(ui);
					if let Some(index) = target {
						let url = &self.links[index];
						let label: String = spans.iter().map(|(text, _)| text.as_str()).collect();
						let message_link = native_message_link
							.then(|| discord_chat_link(url))
							.flatten();
						let pill = message_link.as_ref().map(|link| {
							crate::channel_pill::Pill::message(
								link,
								render.channels,
								render.guilds,
								render.source,
							)
						});
						let response = if let Some(asset) =
							model::ImageShare::from_url(url).filter(|_| label != *url)
						{
							Self::show_emoji(
								&[(label.clone(), Style::default())],
								ui,
								true,
								false,
								render.images,
								render.demo,
								render.guilds,
								render.surface,
								render.query,
								render.line,
								Some(asset),
							)
							.on_hover_text(url)
						} else if let Some(pill) = &pill {
							pill.show(
								ui,
								render.images,
								render.demo,
								render.line,
								Some((&mut *render.surface, url)),
							)
							.on_hover_text(url)
						} else {
							Self::show_emoji(
								spans,
								ui,
								true,
								self.jumbo,
								render.images,
								render.demo,
								render.guilds,
								render.surface,
								render.query,
								render.line,
								None,
							)
							.on_hover_text(url)
						};
						response.widget_info(|| {
							egui::WidgetInfo::labeled(
								egui::Role::Link,
								ui.is_enabled(),
								pill.as_ref()
									.map_or_else(|| label.clone(), |pill| pill.label()),
							)
						});
						if response.clicked() {
							*render.opening = Some(url.clone());
						}
					} else {
						Self::show_emoji(
							spans,
							ui,
							false,
							self.jumbo,
							render.images,
							render.demo,
							render.guilds,
							render.surface,
							render.query,
							render.line,
							None,
						);
					}
					start += count;
				}
			},
		);
	}
	fn show_code_block(
		ui: &mut egui::Ui,
		block: &CodeBlock,
		index: u8,
		surface: &mut crate::select::Surface,
		card_surface: crate::design::MessageCardSurface,
	) -> egui::Rect {
		let colors = crate::design::palette(ui);
		let code_colors = crate::design::code_colors(ui);
		let width = ui.max_rect().width();
		let body = egui::TextStyle::Body.resolve(ui.style());
		let mono = FontId::monospace((body.size * 0.9).round().max(11.0));
		let raw_label = block
			.language
			.map(crate::highlight::Language::name)
			.filter(|_| !block.tag.is_empty())
			.map_or_else(|| block.tag.clone(), str::to_owned);
		let label = if shiki_codeblocks() && !raw_label.is_empty() {
			crate::vencord_mods::normalize_codeblock_lang(
				&raw_label,
				crate::vencord_mods::ModState::Enabled,
			)
			.unwrap_or(&raw_label)
			.to_owned()
		} else {
			raw_label
		};
		let display = block.display.as_deref().unwrap_or(&block.code);
		let display = if unindent() {
			let lines: Vec<&str> = display.lines().collect();
			if lines.len() > 1 {
				let min_indent = lines
					.iter()
					.filter(|l| !l.trim().is_empty())
					.map(|l| l.chars().take_while(|c| c.is_whitespace()).count())
					.min()
					.unwrap_or(0);
				if min_indent > 0 {
					lines
						.iter()
						.map(|l| {
							if l.len() >= min_indent {
								&l[min_indent..]
							} else {
								l
							}
						})
						.collect::<Vec<_>>()
						.join("\n")
				} else {
					display.to_owned()
				}
			} else {
				display.to_owned()
			}
		} else {
			display.to_owned()
		};
		let plain = [(0, display.len() as u32, crate::highlight::Token::Plain)];
		let segments: &[crate::highlight::Segment] = if block.segments.is_empty() {
			&plain
		} else {
			&block.segments
		};
		let id = ui.scope_id().with(("code-block", index));
		ui.allocate_ui_with_layout(
			egui::vec2(width, 0.0),
			egui::Layout::top_down(egui::Align::Min),
			|ui| {
				ui.set_width(width);
				ui.add_space(4.0);
				let frame = egui::Frame::new()
					.fill(card_surface.fill(ui, ui.visuals().code_bg_color))
					.stroke(Stroke::new(1.0, colors.border))
					.corner_radius(6)
					.inner_margin(if fix_codeblock_gap() {
						egui::Margin::symmetric(10, 0)
					} else {
						egui::Margin::symmetric(10, 8)
					});
				let response = frame.show(ui, |ui| {
					ui.set_width(ui.available_width());
					ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
					if !label.is_empty() {
						ui.horizontal(|ui| {
							ui.label(
								egui::RichText::new(&label)
									.small()
									.color(colors.muted)
									.family(crate::design::semibold_family(ui.ctx())),
							);
							ui.with_layout(
								egui::Layout::right_to_left(egui::Align::Center),
								|ui| {
									surface.keep(&Self::copy_button(ui, id, &block.code));
								},
							);
						});
						let separator = ui.available_rect_before_wrap();
						ui.painter().hline(
							separator.x_range(),
							separator.top(),
							Stroke::new(1.0, colors.border),
						);
						ui.add_space(2.0);
					}
					let mut job = LayoutJob::default();
					job.wrap.max_width = ui.available_width();
					for (start, end, token) in segments {
						job.append(
							&display[*start as usize..*end as usize],
							0.0,
							TextFormat {
								font_id: mono.clone(),
								color: code_colors.color(*token, colors.text),
								italics: *token == crate::highlight::Token::Comment,
								..Default::default()
							},
						);
					}
					if display.is_empty() {
						job.append(" ", 0.0, TextFormat::simple(mono.clone(), colors.muted));
					}
					// Selection is registered by the surrounding block in `Surface::finish`,
					// so a drag through the code selects only what the pointer crossed.
					let (galley_pos, galley, response) = egui::Label::new(job)
						.wrap()
						.selectable(true)
						.layout_in_ui(ui);
					surface.embed(&response, galley_pos, galley);
					response.widget_info(|| {
						egui::WidgetInfo::labeled(
							egui::Role::Label,
							ui.is_enabled(),
							format!(
								"Code block{}: {}",
								if label.is_empty() {
									String::new()
								} else {
									format!(" ({label})")
								},
								block.code
							),
						)
					});
				});
				if label.is_empty() {
					// No header to hold the control: float it over the corner while hovered.
					let rect = response.response.rect;
					let size = 24.0;
					let target = egui::Rect::from_min_size(
						rect.right_top() + egui::vec2(-size - 5.0, 5.0),
						egui::Vec2::splat(size),
					);
					let copied = Self::copied_recently(ui, id);
					if ui.rect_contains_pointer(rect) || copied {
						// The code text is painted later, with the block's selection, so the
						// floating control needs a layer of its own to stay on top of it.
						let mut child = ui.new_child(
							egui::UiBuilder::new()
								.max_rect(target)
								.layer_id(egui::LayerId::new(
									egui::Order::Middle,
									id.with("copy-layer"),
								))
								.layout(egui::Layout::left_to_right(egui::Align::Center)),
						);
						child.painter().rect_filled(target, 6, colors.raised);
						surface.keep(&Self::copy_button(&mut child, id, &block.code));
					}
				}
				ui.add_space(4.0);
			},
		)
		.response
		.rect
	}
	fn copied_recently(ui: &egui::Ui, id: egui::Id) -> bool {
		let now = ui.input(|input| input.time);
		ui.data(|data| data.get_temp::<f64>(id))
			.is_some_and(|at| now - at < 1.5)
	}
	fn copy_button(ui: &mut egui::Ui, id: egui::Id, code: &str) -> egui::Response {
		let copied = Self::copied_recently(ui, id);
		let (icon, label) = if copied {
			(crate::icons::Icon::Check, "Copied")
		} else {
			(crate::icons::Icon::Copy, "Copy code")
		};
		let response = crate::icons::button(ui, icon, 24.0, label);
		if response.clicked() {
			ui.ctx().copy_text(code.to_owned());
			let now = ui.input(|input| input.time);
			ui.data_mut(|data| data.insert_temp(id, now));
		}
		if copied {
			ui.ctx()
				.request_repaint_after(std::time::Duration::from_millis(200));
		}
		response
	}
	/// One galley per run: emoji occupy fixed-width slots inside the text layout, so rows
	/// holding artwork grow before any text on them is positioned. Separate widgets would
	/// leave text placed earlier on the row misaligned with text placed after the emoji.
	#[allow(clippy::too_many_arguments)]
	fn show_emoji(
		spans: &[(String, Style)],
		ui: &mut egui::Ui,
		link: bool,
		jumbo: bool,
		images: &mut crate::avatars::Avatars,
		demo: bool,
		guilds: &[model::Guild],
		surface: &mut crate::select::Surface,
		query: &str,
		line: Option<f32>,
		shared: Option<model::ImageShare>,
	) -> egui::Response {
		struct Inline {
			text: String,
			custom: Option<model::Id>,
			image: Option<egui::Image<'static>>,
		}
		let size = crate::emoji::inline_size(ui);
		let mut atlas = None;
		let body = egui::TextStyle::Body.resolve(ui.style());
		let mut job = LayoutJob::default();
		let source: String = spans.iter().map(|(text, _)| text.as_str()).collect();
		let bidi = if shared.is_none() {
			bidi_spans(spans)
		} else {
			None
		};
		let (spans, right_aligned) = bidi
			.as_ref()
			.map_or((spans, false), |(spans, right)| (spans.as_slice(), *right));
		job.halign = if right_aligned {
			egui::Align::RIGHT
		} else {
			egui::Align::LEFT
		};
		let mut inlines: Vec<Inline> = Vec::new();
		// Label overwrites the first section's leading space with the wrap indentation.
		job.append("", 0.0, Self::format(ui, &Style::default()));
		for (text, style) in spans {
			let format = Self::format(ui, style);
			let mut start = 0;
			let mut offset = 0;
			while offset < text.len() {
				let custom = (!style.code && shared.is_none())
					.then(|| crate::emoji::custom_prefix(&text[offset..]))
					.flatten();
				let len = shared.map_or_else(
					|| {
						custom.map_or_else(
							|| {
								text[offset..]
									.graphemes(true)
									.next()
									.expect("remaining text")
									.len()
							},
							|(_, len)| len,
						)
					},
					|_| text.len() - offset,
				);
				let cluster = &text[offset..offset + len];
				let cell = if custom.is_none() && !style.code && shared.is_none() {
					crate::emoji::lookup(cluster)
				} else {
					None
				};
				if cell.is_none() && custom.is_none() && shared.is_none() {
					offset += len;
					continue;
				}
				if offset > start {
					job.append(&text[start..offset], 0.0, format.clone());
				}
				// One blank glyph forms an unbroken inline slot; its
				// character is expanded to the wire text below so selection copies the original.
				job.append(" ", 0.0, crate::emoji::inline_format(ui, size, size));
				inlines.push(Inline {
					text: cluster.to_owned(),
					custom: custom.map(|(id, _)| id),
					image: shared
						.and_then(|asset| images.share_image(ui.ctx(), asset, size, demo))
						.or_else(|| {
							cell.and_then(|cell| {
								if jumbo
									&& let Some(image) = images.unicode_image(ui.ctx(), cell, size)
								{
									return Some(image.alt_text(cluster));
								}
								atlas
									.get_or_insert_with(|| crate::emoji::atlas(ui.ctx()))
									.map(|atlas| {
										crate::emoji::image_cell(atlas, cluster, cell, size)
									})
							})
						}),
				});
				offset += len;
				start = offset;
			}
			if start < text.len() {
				job.append(&text[start..], 0.0, format);
			}
		}
		if !query.is_empty() {
			let mut sections = Vec::new();
			for section in &job.sections {
				let mut start = section.byte_range.start;
				for (offset, matched) in job.text
					[section.byte_range.start.0..section.byte_range.end.0]
					.match_indices(query)
				{
					let from = section.byte_range.start + offset;
					let mut normal = section.clone();
					normal.byte_range = start..from;
					sections.push(normal);
					let mut highlighted = section.clone();
					highlighted.byte_range = from..from + matched.len();
					highlighted.format.background =
						egui::Color32::from_rgba_unmultiplied(200, 160, 30, 85);
					sections.push(highlighted);
					start = from + matched.len();
				}
				let mut tail = section.clone();
				tail.byte_range = start..section.byte_range.end;
				sections.push(tail);
			}
			job.sections = sections;
		}
		// In a message with inline artwork every row has the artwork's height, so text
		// centred in it lines up across separately laid out runs and pills. Underlines
		// and backgrounds follow a glyph's line height: those sections keep the text's
		// own height and are centred by the taller row instead.
		if let Some(line) = line {
			for section in &mut job.sections {
				let format = &mut section.format;
				if format.line_height.is_none()
					&& format.underline == Stroke::NONE
					&& format.background == egui::Color32::TRANSPARENT
					&& ui.fonts_mut(|fonts| fonts.row_height(&format.font_id)) < line
				{
					format.line_height = Some(line);
				}
			}
		}
		let label = egui::Label::new(job)
			.wrap()
			.halign(if right_aligned {
				egui::Align::RIGHT
			} else {
				egui::Align::LEFT
			})
			.selectable(false);
		let (pos, mut galley, mut response) = label.layout_in_ui(ui);
		let first_row_leading = galley.job.sections.first().map_or(0.0, |s| s.leading_space);
		response
			.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, ui.is_enabled(), &source));
		let mut slots: Vec<(usize, egui::Rect)> = Vec::new();
		if !inlines.is_empty() {
			let wrap = galley.job.wrap.max_width;
			// Placeholders use a scaled font squeezed into the artwork line height. Text
			// may share that line height, but only ever to grow, never to shrink.
			let is_slot = |glyph: &egui::epaint::text::Glyph| {
				glyph.chr == ' ' && glyph.line_height < glyph.font_height
			};
			let galley_mut = std::sync::Arc::make_mut(&mut galley);
			let mut next = 0;
			for placed in &mut galley_mut.rows {
				if next >= inlines.len() || !placed.glyphs.iter().any(is_slot) {
					continue;
				}
				let row = std::sync::Arc::make_mut(&mut placed.row);
				let mut glyphs = Vec::with_capacity(row.glyphs.len());
				for glyph in &row.glyphs {
					if next >= inlines.len() || !is_slot(glyph) {
						glyphs.push(*glyph);
						continue;
					}
					let index = next;
					next += 1;
					let left = glyph.pos.x;
					slots.push((
						index,
						egui::Rect::from_min_size(
							pos + placed.pos.to_vec2() + egui::vec2(left, 0.0),
							egui::vec2(size, row.size.y),
						),
					));
					// One hit target: selection endpoints never split a sequence or markup.
					for chr in inlines[index].text.chars() {
						let mut slot = *glyph;
						slot.chr = chr;
						slot.pos.x = left;
						slot.advance_width = size;
						glyphs.push(slot);
					}
				}
				row.glyphs = glyphs;
			}
			// Selection and copy read the galley's text: expose exactly the original characters.
			galley_mut.job = std::sync::Arc::new(LayoutJob::simple(
				source,
				body,
				ui.visuals().text_color(),
				wrap,
			));
		}
		let artwork = slots
			.iter()
			.map(|(index, rect)| {
				let inline = &inlines[*index];
				crate::select::Artwork {
					rect: *rect,
					image: match inline.custom {
						Some(id) => images.custom_image(ui.ctx(), id, size, demo),
						None => inline.image.clone(),
					},
				}
			})
			.collect();
		// Labels in wrapping layouts encode preceding widgets as leading space in their first
		// row. Surface's per-row selection bands must not cover that space (and steal
		// a drag from a message chip). Rebase the row without moving any painted glyphs
		// or cursor positions. An empty wrap row still starts after the previous widget.
		if let Some(first) = galley.rows.first() {
			let leading = first.glyphs.first().map_or_else(
				|| (first_row_leading - first.pos.x).max(0.0),
				|glyph| glyph.pos.x,
			);
			if leading > 0.0 {
				let galley = std::sync::Arc::make_mut(&mut galley);
				let first = &mut galley.rows[0];
				first.pos.x += leading;
				let row = std::sync::Arc::make_mut(&mut first.row);
				if !row.glyphs.is_empty() {
					row.size.x -= leading;
					for glyph in &mut row.glyphs {
						glyph.pos.x -= leading;
					}
					let offset = egui::vec2(-leading, 0.0);
					row.visuals.mesh.translate(offset);
					row.visuals.mesh_bounds = row.visuals.mesh_bounds.translate(offset);
				}
				galley.rect |= first.rect();
			}
		}
		if link {
			let id = response.id.with("link");
			// Wrapping leaves space for adjacent pills; a bounding rectangle would
			// steal their clicks. Only the first row participates in tab navigation.
			let mut hits: Option<egui::Response> = None;
			for (index, row) in galley.rows.iter().enumerate() {
				let rect = row.rect_without_leading_space().translate(pos.to_vec2());
				let sense = if index == 0 {
					egui::Sense::click()
				} else {
					egui::Sense::click() - egui::Sense::FOCUSABLE
				};
				let hit = ui.interact(rect, id.with(index), sense);
				surface.through(&hit);
				hits = Some(match hits {
					Some(response) => response.union(hit),
					None => hit,
				});
			}
			if let Some(hit) = hits {
				response = hit;
			}
		}
		surface.run(ui, &response, pos, galley, artwork);
		if ui.is_rect_visible(response.rect) {
			for (index, rect) in &slots {
				if !ui.is_rect_visible(*rect) {
					continue;
				}
				let inline = &inlines[*index];
				let image = match inline.custom {
					Some(id) => images.custom_image(ui.ctx(), id, size, demo),
					None => inline.image.clone(),
				};
				if !link {
					let hit = ui
						.interact(
							*rect,
							response.id.with(("emoji", *index, &inline.text)),
							egui::Sense::click(),
						)
						.on_hover_cursor(egui::CursorIcon::PointingHand)
						.on_hover_text(&inline.text);
					hit.widget_info(|| {
						egui::WidgetInfo::labeled(
							egui::Role::Button,
							ui.is_enabled(),
							format!("Show emoji details: {}", inline.text),
						)
					});
					crate::emoji_details::show(ui, &hit, &inline.text, image, guilds);
					surface.through(&hit);
				}
			}
			if link && response.hovered() {
				ui.set_cursor_icon(egui::CursorIcon::PointingHand);
			}
		}
		let slot_at = |point: egui::Pos2| {
			slots
				.iter()
				.find(|(_, rect)| rect.contains(point))
				.map(|(index, _)| *index)
		};
		if let Some(index) = response.hover_pos().and_then(slot_at) {
			response = response.on_hover_text_at_pointer(&inlines[index].text);
		}
		let menu = response.id.with("emoji-menu");
		if response.secondary_clicked() {
			let target = response
				.interact_pointer_pos()
				.and_then(slot_at)
				.map(|index| inlines[index].text.clone());
			ui.data_mut(|data| data.insert_temp(menu, target));
		}
		if let Some(text) = ui.data(|data| data.get_temp::<Option<String>>(menu).flatten()) {
			egui::Popup::context_menu(&response).id(menu).show(|ui| {
				if ui
					.button(crate::i18n::translate("markdown-show-emoji-copy-emoji"))
					.clicked()
				{
					ui.ctx().copy_text(text);
					ui.close();
				}
			});
		}
		response
	}
	fn push(&mut self, text: &str, style: Style) {
		if !text.is_empty() {
			self.spans.push((text.to_owned(), style));
		}
	}
	/// Register a fenced block for `info`; beyond the block budget the text stays inline code.
	fn open_block(&mut self, info: &str) -> Option<u8> {
		if self.blocks.len() >= MAX_BLOCKS {
			return None;
		}
		let tag: String = info
			.split_whitespace()
			.next()
			.unwrap_or_default()
			.chars()
			.filter(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '#' | '-' | '_' | '.'))
			.take(24)
			.collect();
		self.blocks.push(CodeBlock {
			language: crate::highlight::Language::from_tag(&tag),
			tag,
			code: String::new(),
			display: None,
			segments: Vec::new(),
		});
		Some((self.blocks.len() - 1) as u8)
	}
	fn close_block(&mut self, index: u8) {
		let block = &mut self.blocks[usize::from(index)];
		let trimmed = block.code.trim_end_matches(['\n', '\r']).len();
		block.code.truncate(trimmed);
		block.display = block
			.code
			.contains('\t')
			.then(|| block.code.replace('\t', "    "));
		let display = block.display.as_deref().unwrap_or(&block.code);
		block.segments = block
			.language
			.map(|language| crate::highlight::tokenize(language, display))
			.unwrap_or_default();
	}
	fn line_start(&self) -> bool {
		self.spans
			.iter()
			.rev()
			.find(|(text, _)| !text.is_empty())
			.is_none_or(|(text, _)| text.ends_with('\n'))
	}
	pub(crate) fn append_inline_preview(
		&self,
		job: &mut LayoutJob,
		ui: &egui::Ui,
		users: &[model::User],
		source: Option<&crate::mentions::MentionSource<'_>>,
		roles: &[model::permissions::Role],
		channels: &[model::Channel],
	) -> Vec<PreviewEmoji> {
		let colors = crate::design::palette(ui);
		let muted = TextFormat {
			font_id: FontId::proportional(PREVIEW_TEXT_SIZE),
			color: colors.muted,
			..Default::default()
		};
		let pill = TextFormat {
			font_id: FontId::proportional(PREVIEW_TEXT_SIZE),
			color: colors.mention_text,
			background: colors.mention_bg,
			..Default::default()
		};
		let mut remaining: usize = 120;
		let mut emojis = Vec::new();
		for (text, style) in &self.spans {
			if remaining == 0 {
				break;
			}
			if text.is_empty() {
				continue;
			}
			let destination = style
				.channel
				.and_then(|id| crate::channel_pill::Pill::channel(id, channels, source))
				.or_else(|| {
					style
						.link
						.filter(|_| style.message_link)
						.and_then(|index| self.links.get(index))
						.and_then(|url| discord_chat_link(url))
						.map(|link| {
							crate::channel_pill::Pill::message(
								&link,
								channels,
								source.map_or(&[], |source| &source.state.guilds),
								source,
							)
						})
				});
			let (display, format) = if let Some(id) = style.mention {
				(
					crate::mentions::mention_label(id, users, source),
					pill.clone(),
				)
			} else if let Some(id) = style.role {
				let name = roles
					.iter()
					.find(|role| role.id == id)
					.map_or_else(|| format!("unknown-role ({id})"), |role| role.name.clone());
				let style = Style {
					mass_mention: true,
					role_color: roles
						.iter()
						.find(|role| role.id == id)
						.map(|role| role.color)
						.filter(|color| *color != 0),
					..Default::default()
				};
				let mut format = Self::format(ui, &style);
				format.font_id = pill.font_id.clone();
				(format!("@{name}"), format)
			} else if let Some(channel) = destination {
				let prefix: String = channel.prefix().chars().take(remaining).collect();
				remaining -= prefix.chars().count();
				// The icon sits on plain spaces in the pill's own format, so the icon and
				// name share one background strip at text height.
				let space = ui.fonts_mut(|fonts| fonts.glyph_width(&pill.font_id, ' '));
				let slot = " ".repeat(
					((pill.font_id.size + 2.0 * PREVIEW_ICON_GAP) / space.max(1.0)).ceil() as usize,
				);
				emojis.push(PreviewEmoji {
					at: job.text.len(),
					len: slot.len(),
					text: prefix,
					image: PreviewImage::Channel(channel.icon),
				});
				job.append(&slot, 0.0, pill.clone());
				(channel.text(), pill.clone())
			} else if let Some((seconds, kind)) = style.timestamp {
				(
					crate::local_time::discord_timestamp(seconds, kind)
						.unwrap_or_else(|| text.clone()),
					muted.clone(),
				)
			} else if style.mass_mention {
				(text.clone(), pill.clone())
			} else {
				(
					text.chars()
						.map(|c| if matches!(c, '\n' | '\r') { ' ' } else { c })
						.collect(),
					muted.clone(),
				)
			};
			let take: String = display.chars().take(remaining).collect();
			remaining -= take.chars().count();
			let mut start = 0;
			if !style.code {
				for (offset, cluster) in take.grapheme_indices(true) {
					let Some(cell) = crate::emoji::lookup(cluster) else {
						continue;
					};
					job.append(&take[start..offset], 0.0, format.clone());
					emojis.push(PreviewEmoji {
						at: job.text.len(),
						len: 1,
						text: cluster.into(),
						image: PreviewImage::Emoji(cell),
					});
					job.append(
						" ",
						0.0,
						crate::emoji::inline_format(ui, PREVIEW_EMOJI_SIZE, PREVIEW_EMOJI_SIZE),
					);
					start = offset + cluster.len();
				}
			}
			job.append(&take[start..], 0.0, format);
		}
		emojis
	}
	pub(crate) fn inline_preview_text(job: &LayoutJob, emojis: &[PreviewEmoji]) -> String {
		let mut text = job.text.clone();
		for emoji in emojis.iter().rev() {
			text.replace_range(emoji.at..emoji.at + emoji.len, &emoji.text);
		}
		text
	}
	pub(crate) fn paint_inline_preview_emojis(
		ui: &egui::Ui,
		galley_pos: egui::Pos2,
		galley: &egui::Galley,
		emojis: &[PreviewEmoji],
	) {
		let colors = crate::design::palette(ui);
		// Channel icons sit on ordinary spaces: place them by character offset.
		for emoji in emojis {
			let PreviewImage::Channel(icon) = emoji.image else {
				continue;
			};
			let index = galley
				.job
				.text
				.get(..emoji.at)
				.map_or(0, |text| text.chars().count());
			let cursor = galley
				.pos_from_cursor(egui::text::CCursor::new(index))
				.translate(galley_pos.to_vec2());
			let size = PREVIEW_TEXT_SIZE;
			let rect = egui::Rect::from_min_size(
				egui::pos2(
					cursor.left() + PREVIEW_ICON_GAP,
					cursor.center().y - size / 2.0,
				),
				egui::Vec2::splat(size),
			);
			crate::icons::paint(ui.painter(), icon, rect, colors.mention_text);
		}
		let emojis: Vec<_> = emojis
			.iter()
			.filter(|emoji| matches!(emoji.image, PreviewImage::Emoji(_)))
			.collect();
		let atlas = crate::emoji::atlas(ui.ctx());
		let mut next = 0;
		for placed in &galley.rows {
			for glyph in &placed.glyphs {
				if next >= emojis.len()
					|| glyph.chr != ' '
					|| glyph.line_height != PREVIEW_EMOJI_SIZE
				{
					continue;
				}
				let rect = egui::Rect::from_min_size(
					galley_pos + placed.pos.to_vec2() + egui::vec2(glyph.pos.x, 0.0),
					egui::vec2(PREVIEW_EMOJI_SIZE, placed.row.size.y),
				);
				let emoji = &emojis[next];
				let rect = egui::Rect::from_center_size(
					rect.center(),
					egui::Vec2::splat(PREVIEW_EMOJI_SIZE),
				);
				if let PreviewImage::Emoji(cell) = emoji.image
					&& let Some(atlas) = atlas
				{
					crate::emoji::image_cell(atlas, &emoji.text, cell, PREVIEW_EMOJI_SIZE)
						.paint_at(ui, rect);
				}
				next += 1;
			}
		}
	}
	pub fn bytes(&self) -> usize {
		self.spans.capacity() * size_of::<(String, Style)>()
			+ self.spans.iter().map(|(s, _)| s.capacity()).sum::<usize>()
			+ self.blocks.capacity() * size_of::<CodeBlock>()
			+ self
				.blocks
				.iter()
				.map(|b| {
					b.tag.capacity()
						+ b.code.capacity()
						+ b.display.as_ref().map_or(0, String::capacity)
						+ b.segments.capacity() * size_of::<crate::highlight::Segment>()
				})
				.sum::<usize>()
			+ self.links.capacity() * size_of::<String>()
			+ self.links.iter().map(String::capacity).sum::<usize>()
	}
	fn format(ui: &egui::Ui, style: &Style) -> TextFormat {
		let visuals = ui.visuals();
		let colors = crate::design::palette(ui);
		let body = egui::TextStyle::Body.resolve(ui.style());
		let mention = mention_colors(ui, style.role_color);
		let color = if style.mass_mention {
			mention.0
		} else if style.link.is_some() {
			visuals.hyperlink_color
		} else if style.strong {
			visuals.strong_text_color()
		} else if style.quote || style.small {
			visuals.weak_text_color()
		} else {
			visuals.text_color()
		};
		// Discord proportions: h1 1.5×, h2 1.25×, h3 1× (bold), subtext 0.8× body.
		let size = body.size
			* match style.heading {
				1 => 1.5,
				2 => 1.25,
				_ if style.small => 0.8,
				_ => 1.0,
			};
		TextFormat {
			valign: ui.text_valign(),
			font_id: if style.code {
				FontId::monospace(size)
			} else if style.strong {
				// egui has no synthetic bold: emphasis comes from the bundled heavier face.
				FontId::new(size, crate::design::semibold_family(ui.ctx()))
			} else {
				FontId::new(size, body.family)
			},
			color,
			background: if style.mass_mention {
				mention.1
			} else if style.spoiler.is_some() {
				// Only revealed spoilers reach the formatter.
				colors.muted.gamma_multiply(0.15)
			} else if style.timestamp.is_some() || style.code {
				visuals.code_bg_color
			} else {
				egui::Color32::TRANSPARENT
			},
			italics: style.italic,
			strikethrough: if style.strike {
				Stroke::new(1.0, color)
			} else {
				Stroke::NONE
			},
			underline: if style.link.is_some() || style.underline {
				Stroke::new(1.0, color)
			} else {
				Stroke::NONE
			},
			..Default::default()
		}
	}
}

#[cfg(test)]
mod tests;
