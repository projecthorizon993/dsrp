use super::*;

#[test]
fn bidi_runs_keep_each_script_logical_and_follow_paragraph_direction() {
	let style = Style::default();
	let (rtl, right) = bidi_spans(&[("مرحبا English!".into(), style)]).unwrap();
	assert!(right);
	assert_eq!(
		rtl.iter()
			.map(|(text, _)| text.as_str())
			.collect::<String>(),
		"!Englishمرحبا "
	);

	let (ltr, right) = bidi_spans(&[("English مرحبا!".into(), style)]).unwrap();
	assert!(!right);
	assert_eq!(
		ltr.iter()
			.map(|(text, _)| text.as_str())
			.collect::<String>(),
		"English مرحبا!"
	);
	assert!(bidi_spans(&[("English only".into(), style)]).is_none());
	assert!(bidi_spans(&[]).is_none());
	let ascii: String = (0..=127).map(char::from).collect();
	assert!(bidi_spans(&[(ascii, style), ("second span".into(), style)]).is_none());
	for text in ["\u{202e}English\u{202c}", "English \u{2067}مرحبا\u{2069}"] {
		assert!(bidi_spans(&[(text.into(), style)]).is_some());
	}
}

#[test]
fn only_spaced_markers_start_discord_quotes() {
	// (source, text quoted, text not quoted)
	let cases: [(&str, &[&str], &[&str]); 12] = [
		(">text", &[], &[">text"]),
		("> text", &["text"], &[]),
		(">>> text", &["text"], &[]),
		(">>>text", &[], &[">>>text"]),
		(">> text", &[], &[">> text"]),
		(">", &[], &[">"]),
		("  > text", &["text"], &[]),
		("  >text", &[], &[">text"]),
		("> a\n>b", &["a"], &[">b"]),
		(">>> a\n>b", &["a", ">b"], &[]),
		("```\n>code\n```", &[], &[">code"]),
		("a >b", &[], &["a >b"]),
	];
	for (source, quoted, plain) in cases {
		let parsed = Formatted::parse(source);
		let text = |want: bool| {
			parsed
				.spans
				.iter()
				.filter(|(_, style)| style.quote == want)
				.map(|(text, _)| text.as_str())
				.collect::<String>()
		};
		let (inside, outside) = (text(true), text(false));
		for part in quoted {
			assert!(
				inside.contains(part),
				"{source:?}: {inside:?} lacks {part:?}"
			);
		}
		for part in plain {
			assert!(
				outside.contains(part),
				"{source:?}: {outside:?} lacks {part:?}"
			);
			assert!(!inside.contains(part), "{source:?}: {part:?} quoted");
		}
		assert!(
			!inside.contains('\\') && !outside.contains('\\'),
			"{source:?}"
		);
	}
}

#[test]
#[ignore = "release-only BiDi microbenchmark; run with --ignored --nocapture"]
fn bidi_ascii_benchmark() {
	use std::{hint::black_box, time::Instant};
	const ITERATIONS: usize = 100_000;
	for (name, spans) in [
		(
			"ascii",
			vec![(
				"A typical message with plain English text and a link https://example.com."
					.repeat(4),
				Style::default(),
			)],
		),
		(
			"ascii_styled",
			vec![
				("A styled message ".repeat(8), Style::default()),
				(
					"with a bold section ".repeat(8),
					Style {
						strong: true,
						..Default::default()
					},
				),
			],
		),
		(
			"mixed_rtl",
			vec![("English مرحبا! ".repeat(8), Style::default())],
		),
	] {
		let mut samples = Vec::with_capacity(5);
		for run in 0..6 {
			let start = Instant::now();
			for _ in 0..ITERATIONS {
				black_box(bidi_spans(black_box(&spans)));
			}
			if run > 0 {
				samples.push(start.elapsed());
			}
		}
		samples.sort_unstable();
		println!(
			"{name}: {ITERATIONS} calls, median {:?}, samples {samples:?}",
			samples[2]
		);
	}
}

#[test]
fn discord_chat_links_validate_origin_route_and_ids() {
	for host in [
		"discord.com",
		"www.discord.com",
		"ptb.discord.com",
		"canary.discord.com",
		"discordapp.com",
		"www.discordapp.com",
		"ptb.discordapp.com",
		"canary.discordapp.com",
	] {
		assert_eq!(
			discord_chat_link(&format!("https://{host}/channels/1/2/3?jump=true#message")),
			Some(ChatLink {
				guild: Some(Id(1)),
				channel: Id(2),
				message: Some(Id(3))
			})
		);
	}
	assert_eq!(
		discord_chat_link("https://discord.com/channels/@me/2/"),
		Some(ChatLink {
			guild: None,
			channel: Id(2),
			message: None
		})
	);
	assert_eq!(
		discord_chat_link("HTTPS://DISCORD.COM:443/channels/1/2"),
		Some(ChatLink {
			guild: Some(Id(1)),
			channel: Id(2),
			message: None
		})
	);
	assert_eq!(
		discord_chat_link("https://discord.com/channels/10/20/30?jump=1#message"),
		Some(ChatLink {
			guild: Some(Id(10)),
			channel: Id(20),
			message: Some(Id(30)),
		})
	);
	assert_eq!(
		discord_chat_link("https://discord.com/channels/10/20/30?topic=café#メッセージ"),
		Some(ChatLink {
			guild: Some(Id(10)),
			channel: Id(20),
			message: Some(Id(30)),
		})
	);
	assert_eq!(
		discord_chat_link("https://discord.com/channels/@me/20/30/?q=%2F%23#message"),
		Some(ChatLink {
			guild: None,
			channel: Id(20),
			message: Some(Id(30)),
		})
	);
	assert_eq!(
		discord_chat_link("https://discord.com/channels/1/2/18446744073709551615"),
		Some(ChatLink {
			guild: Some(Id(1)),
			channel: Id(2),
			message: Some(Id(u64::MAX)),
		})
	);
	for target in [
		"http://discord.com/channels/1/2",
		"https://discord.com.evil.example/channels/1/2",
		"https://evil.discord.com/channels/1/2",
		"https://discord.gg/channels/1/2",
		"https://discord.com@evil.example/channels/1/2",
		"https://user@discord.com/channels/1/2",
		"https://discord.com:444/channels/1/2",
		"https://discord.com/invite/example",
		"https://discord.com/channels/1",
		"https://discord.com/channels/1/2/3/4",
		"https://discord.com/channels/0/2",
		"https://discord.com/channels/1/0",
		"https://discord.com/channels/1/2/0",
		"https://discord.com/channels/1/+2",
		"https://discord.com/channels/1/18446744073709551616",
		"https://discord.com/channels/1/%32",
		"https://discord.com/channels/1/2\n",
		"https://discord.com\\channels/1/2",
		"https://discord.com./channels/1/2/3",
		"https://discord.com:0443/channels/1/2/3",
		"https://discord.com:443:443/channels/1/2/3",
		"https://discord.com/CHANNELS/1/2/3",
		"https://discord.com/channels/@ME/2/3",
		"https://discord.com/channels/01/2/3",
		"https://discord.com/channels/1/02/3",
		"https://discord.com/channels/1/2/03",
		"https://discord.com/channels/1/2//",
		"https://discord.com/channels/1//2/3",
		"https://discord.com//channels/1/2/3",
		"https://discord.com/channels/1/2/3/extra?jump=1",
		"https://discord.com/not/../channels/10/20/30?x",
		"https://discord.com/./channels/1/2/3",
		"https://discord.com/channels/1/4/../2/3",
		"https://discord.com/channels/1/%2e/2/3",
		"https://discord.com/not/%2e%2e/channels/1/2/3#message",
		"https://discord.com/channels/1/2/3/%2E%2E",
		"https://discord.com/channels/1/%2F2/3",
		"https://discord%2Ecom/channels/1/2/3",
		"https://discord.com/channels/1/２/3",
		"https://discord.com/channels/1/2/3?q=%",
		"https://discord.com/channels/1/2/3#%zz",
	] {
		assert!(discord_chat_link(target).is_none(), "{target}");
	}
	assert!(
		discord_chat_link(&format!(
			"https://discord.com/channels/1/2?{}",
			"x".repeat(2048)
		))
		.is_none()
	);

	{
		let mut channel = model::Channel {
			id: Id(10),
			guild: Some(Id(20)),
			kind: 0,
			name: "https://malicious.invalid/secret".into(),
			parent_id: None,
			position: 0,
			recipients: vec![],
			member_list_id: None,
			tags: None,
			message_count: None,
			icon: None,
			last_message: None,
		};
		assert_eq!(
			discord_url(&channel, None).as_deref(),
			Some("https://discord.com/channels/20/10")
		);
		for kind in [10, 11, 12, 13, 14, 15, 16, 255] {
			channel.kind = kind;
			assert_eq!(
				discord_url(&channel, Some(Id(30))).as_deref(),
				Some("https://discord.com/channels/20/10/30")
			);
		}
		for kind in [1, 3] {
			channel.kind = kind;
			assert!(
				discord_url(&channel, None).is_none(),
				"DMs cannot have a guild route"
			);
			channel.guild = None;
			assert_eq!(
				discord_url(&channel, Some(Id(30))).as_deref(),
				Some("https://discord.com/channels/@me/10/30")
			);
			channel.guild = Some(Id(20));
		}
		channel.kind = 0;
		channel.guild = None;
		assert!(discord_url(&channel, None).is_none());
		channel.guild = Some(Id(0));
		assert!(discord_url(&channel, None).is_none());
		channel.guild = Some(Id(u64::MAX));
		channel.id = Id(u64::MAX);
		assert_eq!(
			discord_url(&channel, Some(Id(u64::MAX))).unwrap(),
			format!("https://discord.com/channels/{0}/{0}/{0}", u64::MAX)
		);
		assert!(discord_url(&channel, Some(Id(0))).is_none());
		channel.id = Id(0);
		assert!(discord_url(&channel, None).is_none());
	}

	{
		for (target, confirm_links, opens) in [
			("https://discord.com/channels/@me/1", true, true),
			("https://discord.gg/example", true, true),
			("https://cdn.discordapp.com/attachments/example", true, true),
			("https://discord.com.evil.example/", true, false),
			("https://evildiscord.com/", true, false),
			("https://discord.com@evil.example/", false, false),
			("javascript:alert(1)", false, false),
			("https://example.com/", true, false),
			("https://example.com/", false, true),
		] {
			let ctx = egui::Context::default();
			let mut opening = Some(target.to_owned());
			let output = ctx.run_ui(Default::default(), |_| {
				confirm_external_link(&ctx, &mut opening, confirm_links);
			});
			assert_eq!(
				!output.platform_output.commands.is_empty(),
				opens,
				"{target}"
			);
			if opens {
				assert!(opening.is_none());
			}
			output.drop_without_applying_deltas();
		}
	}
}

#[test]
fn message_link_raw_destinations_survive_normalization_without_laundering_paths() {
	for target in [
		"https://discord.com/not/../channels/10/20/30?x",
		"https://discord.com/./channels/10/20/30",
		"https://discord.com/not/%2e%2e/channels/10/20/30#message",
		"https://discord.com/channels/10/40/../20/30",
		"https://discord%2Ecom/channels/10/20/30",
	] {
		assert!(
			discord_chat_link(&external_url(target).unwrap()).is_some(),
			"test must exercise a normalizable attack: {target}"
		);
		for source in [
			target.to_owned(),
			format!("<{target}>"),
			format!("[Jump]({target})"),
		] {
			let parsed = Formatted::parse(&source);
			assert_eq!(parsed.links, [target], "{source}");
			assert!(discord_chat_link(&parsed.links[0]).is_none(), "{source}");
		}
	}
}

#[test]
fn message_link_chips_use_autolink_syntax_not_normalized_label_equality() {
	for target in [
		"https://discord.com/channels/10/20/30",
		"HTTPS://DISCORD.COM:443/channels/10/20/30",
		"https://discord.com/channels/10/20/30?jump=1#message",
		"https://discord.com/channels/10/20/30?topic=café#メッセージ",
	] {
		for source in [target.to_owned(), format!("<{target}>")] {
			let parsed = Formatted::parse(&source);
			assert_eq!(parsed.links, [target], "{source}");
			assert!(
				parsed.spans.iter().any(|(_, style)| {
					style.link == Some(0) && style.message_link && !style.code
				}),
				"{source}"
			);
		}
		for source in [
			format!("[Read **original**]({target})"),
			format!("[{target}]({target})"),
		] {
			let parsed = Formatted::parse(&source);
			assert_eq!(parsed.links, [target], "{source}");
			assert!(
				parsed
					.spans
					.iter()
					.filter(|(_, style)| style.link.is_some())
					.all(|(_, style)| !style.message_link),
				"{source}"
			);
		}
		for source in [format!("`{target}`"), format!("```\n{target}\n```")] {
			let parsed = Formatted::parse(&source);
			assert!(parsed.links.is_empty(), "{source}");
			assert!(parsed.spans.iter().all(|(_, style)| style.link.is_none()));
		}
		let spoiler = Formatted::parse(&format!("||<{target}>||"));
		assert!(spoiler.spans.iter().any(|(_, style)| {
			style.link == Some(0) && style.message_link && style.spoiler.is_some()
		}));
	}
	let bounded = Formatted::parse(
		&(0..MAX_LINKS + 8)
			.map(|id| format!("https://discord.com/channels/10/20/{} ", id + 1))
			.collect::<String>(),
	);
	assert_eq!(bounded.links.len(), MAX_LINKS);
}

/// Offline message-body harness: assertions include the renderer's outgoing actions,
/// not just the parser flags or a standalone chip response.
struct MessageLinkTestUi {
	ctx: egui::Context,
	state: client_core::State,
	parsed: Formatted,
	images: crate::avatars::Avatars,
	revealed: u32,
	clock: f64,
}

impl MessageLinkTestUi {
	fn new(source: &str) -> Self {
		Self {
			ctx: egui::Context::default(),
			state: test_support::demo_state(),
			parsed: Formatted::parse(source),
			images: crate::avatars::Avatars::default(),
			revealed: 0,
			clock: 0.0,
		}
	}

	fn frame(
		&mut self,
		width: f32,
		events: Vec<egui::Event>,
	) -> (egui::FullOutput, Option<String>) {
		self.clock += 1.0;
		let mut opening = None;
		let mut profile = crate::profiles::ProfileSession::default();
		let mut channel = None;
		let output = self.ctx.run_ui(
			egui::RawInput {
				screen_rect: Some(egui::Rect::from_min_size(
					egui::Pos2::ZERO,
					egui::vec2(width, 400.0),
				)),
				time: Some(self.clock),
				events,
				..Default::default()
			},
			|ui| {
				let mut surface = crate::select::Surface::new(ui, "message-link-body");
				self.parsed.show_references(
					ui,
					&mut opening,
					&[],
					Some(&crate::mentions::MentionSource {
						state: &self.state,
						channel: Id(20),
					}),
					&mut profile,
					(&self.state.channels, &mut channel, &self.state.guilds, &[]),
					(&mut self.images, false, &mut self.revealed),
					&mut surface,
					crate::design::MessageCardSurface::Opaque,
				);
				surface.finish(ui);
			},
		);
		assert!(
			!output
				.platform_output
				.commands
				.iter()
				.any(|command| matches!(command, egui::OutputCommand::OpenUrl(_)))
		);
		assert!(
			self.images.take_requests().is_empty(),
			"Rendering must not request previews"
		);
		assert!(channel.is_none() && profile.open_user().is_none());
		(output, opening)
	}
}

fn message_link_text<'a>(
	output: &'a egui::FullOutput,
	target: &str,
) -> Option<&'a egui::epaint::TextShape> {
	fn find<'a>(shape: &'a egui::Shape, target: &str) -> Option<&'a egui::epaint::TextShape> {
		match shape {
			egui::Shape::Text(text) if text.galley.text().trim() == target => Some(text),
			egui::Shape::Vec(shapes) => shapes.iter().find_map(|shape| find(shape, target)),
			_ => None,
		}
	}
	output
		.shapes
		.iter()
		.find_map(|shape| find(&shape.shape, target))
}

fn message_link_key(key: egui::Key, pressed: bool) -> egui::Event {
	egui::Event::Key {
		key,
		physical_key: None,
		pressed,
		repeat: false,
		modifiers: egui::Modifiers::NONE,
	}
}

#[test]
fn message_chips_and_masked_labels_activate_with_enter_and_space() {
	for target in [
		"https://discord.com/channels/10/20/100",
		"HTTPS://DISCORD.COM:443/channels/10/20/100?jump=1#message",
		"https://discord.com/channels/10/20/100?topic=café#メッセージ",
	] {
		for (source, native, label) in [
			(target.to_owned(), true, "getting-started"),
			(format!("<{target}>"), true, "getting-started"),
			(format!("[Read original]({target})"), false, "Read original"),
			(format!("[{target}]({target})"), false, target),
		] {
			for key in [egui::Key::Enter, egui::Key::Space] {
				let mut ui = MessageLinkTestUi::new(&source);
				ui.frame(220.0, vec![]).0.drop_without_applying_deltas();
				let (output, opening) = ui.frame(220.0, vec![]);
				assert!(opening.is_none());
				assert!(message_link_text(&output, label).is_some(), "{source}");
				if !native {
					assert!(message_link_text(&output, "getting-started").is_none());
				}
				output.drop_without_applying_deltas();
				let (output, opening) =
					ui.frame(220.0, vec![message_link_key(egui::Key::Tab, true)]);
				assert!(opening.is_none());
				let info = output
					.platform_output
					.events
					.iter()
					.find_map(|event| match event {
						egui::output::OutputEvent::FocusGained(info)
							if info.role == egui::Role::Link =>
						{
							Some(info)
						}
						_ => None,
					})
					.expect("keyboard focus on the link");
				if native {
					assert_eq!(info.label.as_deref(), Some("#getting-started > message"));
				} else {
					assert_eq!(info.label.as_deref(), Some(label));
				}
				output.drop_without_applying_deltas();
				let (output, opening) = ui.frame(220.0, vec![message_link_key(key, true)]);
				assert_eq!(opening.as_deref(), Some(target), "{source} via {key:?}");
				output.drop_without_applying_deltas();
			}
		}
	}
}

#[test]
fn message_chips_stay_hidden_and_inert_until_spoilers_reveal_and_code_stays_literal() {
	let target = "https://discord.com/channels/10/20/100?jump=1#message";
	for source in [format!("`{target}`"), format!("```\n{target}\n```")] {
		let mut ui = MessageLinkTestUi::new(&source);
		for events in [
			vec![],
			vec![message_link_key(egui::Key::Tab, true)],
			vec![message_link_key(egui::Key::Enter, true)],
		] {
			let (output, opening) = ui.frame(220.0, events);
			assert!(opening.is_none());
			assert!(message_link_text(&output, "getting-started").is_none());
			assert!(
				!output
					.platform_output
					.events
					.iter()
					.any(|event| event.widget_info().role == egui::Role::Link)
			);
			output.drop_without_applying_deltas();
		}
	}
	let mut ui = MessageLinkTestUi::new(&format!("||<{target}>||"));
	for events in [vec![], vec![message_link_key(egui::Key::Tab, true)]] {
		let (output, opening) = ui.frame(220.0, events);
		assert!(opening.is_none());
		// The concealed region is a rounded block without text.
		assert!(output.shapes.iter().any(|shape| matches!(
			&shape.shape,
			egui::Shape::Rect(rect)
				if rect.corner_radius == crate::channel_pill::RADIUS.into()
		)));
		assert!(message_link_text(&output, target).is_none());
		assert!(message_link_text(&output, "getting-started").is_none());
		assert!(
			!output
				.platform_output
				.events
				.iter()
				.any(|event| event.widget_info().role == egui::Role::Link)
		);
		output.drop_without_applying_deltas();
	}
	let (output, opening) = ui.frame(220.0, vec![message_link_key(egui::Key::Enter, true)]);
	assert!(
		opening.is_none(),
		"Revealing a spoiler must not activate its link"
	);
	assert_eq!(ui.revealed, 1);
	output.drop_without_applying_deltas();
	let (output, opening) = ui.frame(220.0, vec![message_link_key(egui::Key::Enter, false)]);
	assert!(opening.is_none());
	assert!(message_link_text(&output, "getting-started").is_some());
	assert!(message_link_text(&output, target).is_some());
	output.drop_without_applying_deltas();
}

#[test]
fn dragging_message_chips_copies_the_complete_original_url_without_activation() {
	let target = "HTTPS://DISCORD.COM:443/channels/10/20/100?jump=1&q=%2F#message";
	for width in [160.0, 800.0] {
		for source in [
			format!("Before {target} after"),
			format!("Before <{target}> after"),
		] {
			let mut ui = MessageLinkTestUi::new(&source);
			ui.frame(width, vec![]).0.drop_without_applying_deltas();
			// Both a multi-run drag and a drag started inside the chip copy the URL,
			// rather than its resolved channel name; wrapped chips remain atomic.
			for gesture in ["whole message", "inside chip"] {
				// Refresh geometry after the preceding selection instead of reusing
				// coordinates from a frame before that gesture.
				let (output, opening) = ui.frame(width, vec![]);
				assert!(opening.is_none());
				let first = message_link_text(&output, "Before").unwrap();
				let last = message_link_text(&output, "after").unwrap();
				let prefix = first
					.galley
					.rows
					.iter()
					.find(|row| !row.glyphs.is_empty())
					.unwrap()
					.rect_without_leading_space()
					.translate(first.pos.to_vec2());
				let suffix = last
					.galley
					.rows
					.iter()
					.rfind(|row| !row.glyphs.is_empty())
					.unwrap()
					.rect_without_leading_space()
					.translate(last.pos.to_vec2());
				let suffix_rows: Vec<_> = last
					.galley
					.rows
					.iter()
					.map(|row| row.rect().translate(last.pos.to_vec2()))
					.collect();
				let slot = message_link_text(&output, target).expect("URL selection slot");
				let chip = egui::Rect::from_min_size(slot.pos, slot.galley.size());
				let left = egui::pos2(chip.left() + chip.width() * 0.25, chip.center().y);
				let right = egui::pos2(chip.left() + chip.width() * 0.75, chip.center().y);
				let (start, end, expected) = if gesture == "whole message" {
					(
						egui::pos2(prefix.left(), prefix.center().y),
						egui::pos2(suffix.right(), suffix.center().y),
						format!("Before {target} after"),
					)
				} else {
					(left, right, target.to_owned())
				};
				let geometry = format!(
					"{gesture}, width={width}, source={source:?}, start={start:?}, end={end:?}, \
						 chip={chip:?}, prefix={prefix:?}, suffix={suffix:?}, suffix rows={suffix_rows:?}"
				);
				assert!(
					chip.width() <= width && slot.galley.rows.len() == 1,
					"{geometry}"
				);
				assert_eq!(
					slot.galley.cursor_from_pos(left - slot.pos).index.0,
					0,
					"{geometry}"
				);
				assert_eq!(
					slot.galley.cursor_from_pos(right - slot.pos).index.0,
					target.chars().count(),
					"{geometry}"
				);
				assert!(
					suffix_rows
						.iter()
						.all(|row| !row.contains(left) && !row.contains(right)),
					"Following text must not claim the chip's selection hit band: {geometry}"
				);
				output.drop_without_applying_deltas();
				for events in [
					vec![
						egui::Event::PointerMoved(start),
						egui::Event::PointerButton {
							pos: start,
							button: egui::PointerButton::Primary,
							pressed: true,
							modifiers: egui::Modifiers::NONE,
						},
					],
					vec![egui::Event::PointerMoved(end)],
					vec![egui::Event::PointerButton {
						pos: end,
						button: egui::PointerButton::Primary,
						pressed: false,
						modifiers: egui::Modifiers::NONE,
					}],
				] {
					let (output, opening) = ui.frame(width, events);
					assert!(
						opening.is_none(),
						"Selection drags must not navigate: {geometry}"
					);
					let current =
						message_link_text(&output, target).expect("URL selection slot during drag");
					assert_eq!(
						egui::Rect::from_min_size(current.pos, current.galley.size()),
						chip,
						"Selection must not change the chip's layout: {geometry}"
					);
					output.drop_without_applying_deltas();
				}
				let (output, opening) = ui.frame(width, vec![egui::Event::Copy]);
				assert!(opening.is_none(), "{geometry}");
				let copied = output
					.platform_output
					.commands
					.iter()
					.find_map(|command| match command {
						egui::OutputCommand::CopyText(text) => Some(text),
						_ => None,
					})
					.unwrap_or_else(|| panic!("Selected message body must copy text: {geometry}"));
				assert_eq!(
					copied.split_whitespace().collect::<Vec<_>>().join(" "),
					expected,
					"{geometry}"
				);
				output.drop_without_applying_deltas();
			}
		}
	}
}

fn link_occurrences(parsed: &Formatted) -> Vec<u32> {
	parsed
		.spans
		.iter()
		.filter(|(_, style)| style.link.is_some())
		.map(|(_, style)| style.link_occurrence)
		.collect()
}

#[test]
fn adjacent_identical_links_keep_separate_occurrences() {
	let target = "https://discord.com/channels/10/20/30";
	let adjacent = Formatted::parse(&format!("<{target}><{target}>"));
	assert_eq!(adjacent.links, [target]);
	let occurrences = link_occurrences(&adjacent);
	assert_eq!(occurrences.len(), 2);
	assert_ne!(occurrences[0], 0);
	assert_ne!(occurrences[0], occurrences[1]);

	let labeled = Formatted::parse(&format!("[**one** two]({target})"));
	let shared = link_occurrences(&labeled);
	assert!(
		shared.len() >= 2,
		"emphasis inside one link stays one range"
	);
	assert!(shared.iter().all(|id| *id == shared[0] && *id != 0));

	let neighbors = Formatted::parse(&format!("[left]({target})[right]({target})"));
	let neighbor_ids = link_occurrences(&neighbors);
	assert_eq!(neighbor_ids.len(), 2);
	assert_ne!(neighbor_ids[0], neighbor_ids[1]);
}

fn message_link_slots<'a>(
	output: &'a egui::FullOutput,
	target: &str,
) -> Vec<&'a egui::epaint::TextShape> {
	fn walk<'a>(
		shape: &'a egui::Shape,
		target: &str,
		found: &mut Vec<&'a egui::epaint::TextShape>,
	) {
		match shape {
			egui::Shape::Text(text) if text.galley.text().trim() == target => found.push(text),
			egui::Shape::Vec(shapes) => {
				for shape in shapes {
					walk(shape, target, found);
				}
			}
			_ => {}
		}
	}
	let mut found = Vec::new();
	for shape in &output.shapes {
		walk(&shape.shape, target, &mut found);
	}
	found.sort_by(|left, right| left.pos.x.total_cmp(&right.pos.x));
	found
}

#[test]
fn dragging_adjacent_identical_message_chips_copies_both_urls() {
	let target = "https://discord.com/channels/10/20/30";
	let mut ui = MessageLinkTestUi::new(&format!("<{target}><{target}>"));
	ui.frame(800.0, vec![]).0.drop_without_applying_deltas();
	let (output, opening) = ui.frame(800.0, vec![]);
	assert!(opening.is_none());
	let slots = message_link_slots(&output, target);
	assert_eq!(slots.len(), 2, "each autolink needs its own selection slot");
	let first = egui::Rect::from_min_size(slots[0].pos, slots[0].galley.size());
	let second = egui::Rect::from_min_size(slots[1].pos, slots[1].galley.size());
	assert!(
		second.left() + 1.0 >= first.right(),
		"chips must stay separate: first={first:?} second={second:?}"
	);
	let start = egui::pos2(first.left() + first.width() * 0.25, first.center().y);
	let end = egui::pos2(second.left() + second.width() * 0.75, second.center().y);
	output.drop_without_applying_deltas();
	for events in [
		vec![
			egui::Event::PointerMoved(start),
			egui::Event::PointerButton {
				pos: start,
				button: egui::PointerButton::Primary,
				pressed: true,
				modifiers: egui::Modifiers::NONE,
			},
		],
		vec![egui::Event::PointerMoved(end)],
		vec![egui::Event::PointerButton {
			pos: end,
			button: egui::PointerButton::Primary,
			pressed: false,
			modifiers: egui::Modifiers::NONE,
		}],
	] {
		let (output, opening) = ui.frame(800.0, events);
		assert!(opening.is_none(), "Selection drags must not navigate");
		output.drop_without_applying_deltas();
	}
	let (output, opening) = ui.frame(800.0, vec![egui::Event::Copy]);
	assert!(opening.is_none());
	let copied = output
		.platform_output
		.commands
		.iter()
		.find_map(|command| match command {
			egui::OutputCommand::CopyText(text) => Some(text.as_str()),
			_ => None,
		})
		.expect("dragging both chips must copy text");
	assert_eq!(
		copied.matches(target).count(),
		2,
		"copied text lost an occurrence: {copied:?}"
	);
	output.drop_without_applying_deltas();
}

#[test]
fn quote_rails_span_every_wrapped_line_of_their_block() {
	fn shapes(
		shape: &egui::Shape,
		rails: &mut Vec<egui::Rect>,
		texts: &mut Vec<(String, egui::Rect, usize)>,
	) {
		match shape {
			egui::Shape::Rect(rect) if rect.rect.width() == f32::from(QUOTE_RAIL) => {
				rails.push(rect.rect);
			}
			egui::Shape::Text(text) => texts.push((
				text.galley.job.text.clone(),
				text.galley.rect.translate(text.pos.to_vec2()),
				text.galley.rows.len(),
			)),
			egui::Shape::Vec(children) => {
				for shape in children {
					shapes(shape, rails, texts);
				}
			}
			_ => {}
		}
	}
	let parsed = Formatted::parse(
		"> quoted words that have to wrap over several lines inside a narrow message body\n\nafter",
	);
	assert!(
		!parsed
			.spans
			.iter()
			.any(|(text, _)| text.contains('\u{2502}'))
	);
	let ctx = egui::Context::default();
	crate::design::apply(&ctx);
	let output = ctx.run_ui(
		egui::RawInput {
			screen_rect: Some(egui::Rect::from_min_size(
				egui::Pos2::ZERO,
				egui::vec2(220.0, 300.0),
			)),
			..Default::default()
		},
		|ui| parsed.show(ui, &mut None),
	);
	let (mut rails, mut texts) = (vec![], vec![]);
	for shape in &output.shapes {
		shapes(&shape.shape, &mut rails, &mut texts);
	}
	output.drop_without_applying_deltas();
	let (_, quote, rows) = texts
		.iter()
		.find(|(text, _, _)| text.starts_with("quoted words"))
		.unwrap_or_else(|| panic!("Missing quote: {texts:?}"));
	assert!(
		*rows >= 3,
		"The quote must wrap for this test to mean anything"
	);
	assert_eq!(rails.len(), 1, "One rail for one quoted block: {rails:?}");
	let rail = rails[0];
	assert!(
		rail.top() <= quote.top() && rail.bottom() >= quote.bottom(),
		"The rail must cover every wrapped line: {rail:?} against {quote:?}"
	);
	assert!(
		rail.right() <= quote.left(),
		"The rail sits left of the quoted text: {rail:?} against {quote:?}"
	);
}

#[test]
fn emoji_quotes_reserve_their_full_height_between_paragraphs() {
	fn shapes(
		shape: &egui::Shape,
		rails: &mut Vec<egui::Rect>,
		texts: &mut Vec<(String, egui::Rect)>,
	) {
		match shape {
			egui::Shape::Rect(rect) if rect.rect.width() == f32::from(QUOTE_RAIL) => {
				rails.push(rect.rect);
			}
			egui::Shape::Text(text) => texts.push((
				text.galley.job.text.clone(),
				text.galley
					.rows
					.iter()
					.filter(|row| row.glyphs.iter().any(|glyph| !glyph.chr.is_whitespace()))
					.fold(egui::Rect::NOTHING, |rect, row| rect.union(row.rect()))
					.translate(text.pos.to_vec2()),
			)),
			egui::Shape::Vec(children) => {
				for shape in children {
					shapes(shape, rails, texts);
				}
			}
			_ => {}
		}
	}
	let sources = [
		(
			include_str!("../../tests/fixtures/prune-announcement.txt"),
			"Guild Feature",
			"Server owners",
		),
		(
			"before\n> ⚠️ **A warning** with enough words to wrap onto several lines in a narrow message.\nafter",
			"before",
			"after",
		),
		(
			"before\n> A plain quote with enough words to wrap onto several lines in a narrow message.\n\nafter ✍️",
			"before",
			"after",
		),
	];
	for (source, before, after) in sources {
		let parsed = Formatted::parse(source);
		assert!(parsed.artwork);
		for width in [220.0, 560.0, 1260.0] {
			for (light, scale) in [(false, 1.0), (true, 1.0), (false, 2.0), (true, 2.0)] {
				let ctx = egui::Context::default();
				ctx.set_pixels_per_point(scale);
				crate::design::apply(&ctx);
				if light {
					ctx.set_visuals(egui::Visuals::light());
				}
				let output = ctx.run_ui(
					egui::RawInput {
						screen_rect: Some(egui::Rect::from_min_size(
							egui::Pos2::ZERO,
							egui::vec2(width, 1600.0),
						)),
						..Default::default()
					},
					|ui| parsed.show(ui, &mut None),
				);
				let (mut rails, mut texts) = (vec![], vec![]);
				for shape in &output.shapes {
					shapes(&shape.shape, &mut rails, &mut texts);
				}
				output.drop_without_applying_deltas();
				assert_eq!(rails.len(), 1);
				let rail = rails[0];
				let before = texts
					.iter()
					.find(|(text, _)| text.contains(before))
					.unwrap()
					.1;
				let after = texts
					.iter()
					.find(|(text, _)| text.contains(after))
					.unwrap()
					.1;
				assert!(
					before.bottom() <= rail.top(),
					"Preceding text overlaps quote at width {width}: {before:?}, {rail:?}"
				);
				assert!(
					after.top() >= rail.bottom(),
					"Following text overlaps quote at width {width}: {after:?}, {rail:?}"
				);
			}
		}
	}
}

#[test]
fn external_confirmation_requires_explicit_action_and_displays_emitted_target() {
	fn text_position(shape: &egui::Shape, label: &str) -> Option<egui::Pos2> {
		match shape {
			egui::Shape::Text(text) if text.galley.job.text == label => {
				Some(text.pos + text.galley.size() / 2.0)
			}
			egui::Shape::Vec(shapes) => shapes.iter().find_map(|shape| text_position(shape, label)),
			_ => None,
		}
	}
	for action in ["Cancel", "Escape", "Open in Browser"] {
		let ctx = egui::Context::default();
		let normalized = "https://example.com/b%20c";
		let mut opening = Some("HTTPS://EXAMPLE.COM:443/a/../b c".into());
		let frame = |opening: &mut Option<String>, events| {
			ctx.run_ui(
				egui::RawInput {
					screen_rect: Some(egui::Rect::from_min_size(
						egui::Pos2::ZERO,
						egui::vec2(340.0, 420.0),
					)),
					events,
					..Default::default()
				},
				|_| confirm_external_link(&ctx, opening, true),
			)
		};
		let mut position = None;
		for pass in 0..3 {
			let mut output = frame(&mut opening, vec![]);
			output.textures_delta.clear();
			assert!(output.platform_output.commands.is_empty());
			assert!(opening.is_some());
			assert!(
				pass == 0
					|| output
						.shapes
						.iter()
						.any(|shape| text_position(&shape.shape, normalized).is_some())
			);
			position = output
				.shapes
				.iter()
				.find_map(|shape| text_position(&shape.shape, action));
			output.drop_without_applying_deltas();
		}
		let events = if action == "Escape" {
			vec![egui::Event::Key {
				key: egui::Key::Escape,
				physical_key: None,
				pressed: true,
				repeat: false,
				modifiers: egui::Modifiers::NONE,
			}]
		} else {
			let pos = position.expect("Visible confirmation control");
			vec![
				egui::Event::PointerMoved(pos),
				egui::Event::PointerButton {
					pos,
					button: egui::PointerButton::Primary,
					pressed: true,
					modifiers: egui::Modifiers::NONE,
				},
				egui::Event::PointerButton {
					pos,
					button: egui::PointerButton::Primary,
					pressed: false,
					modifiers: egui::Modifiers::NONE,
				},
			]
		};
		let output = frame(&mut opening, events);
		let opened: Vec<_> = output
			.platform_output
			.commands
			.iter()
			.filter_map(|command| match command {
				egui::OutputCommand::OpenUrl(url) => Some(url.url.as_str()),
				_ => None,
			})
			.collect();
		assert_eq!(
			opened,
			if action == "Open in Browser" {
				vec![normalized]
			} else {
				vec![]
			}
		);
		assert!(opening.is_none());
		output.drop_without_applying_deltas();
		let output = frame(&mut opening, vec![]);
		assert!(output.platform_output.commands.is_empty());
		output.drop_without_applying_deltas();
	}
	let ctx = egui::Context::default();
	let mut invalid = Some("javascript:alert(1)".into());
	let output = ctx.run_ui(Default::default(), |_| {
		confirm_external_link(&ctx, &mut invalid, true)
	});
	assert!(invalid.is_none());
	assert!(output.platform_output.commands.is_empty());
	output.drop_without_applying_deltas();
}

#[test]
fn inline_spoilers_preserve_crossing_styles_and_ignore_nonliteral_delimiters() {
	let parsed = Formatted::parse(
		"**Visible ||secret** still hidden|| end ||<@42> <#43> [link](https://hidden.example) 👩🏽‍💻||.",
	);
	assert!(parsed.spoilers && !parsed.limited);
	assert!(
		parsed
			.spans
			.iter()
			.any(|(text, style)| text == "secret" && style.strong && style.spoiler == Some(0))
	);
	assert!(
		parsed
			.spans
			.iter()
			.any(|(text, style)| text.contains("still hidden")
				&& !style.strong
				&& style.spoiler == Some(0))
	);
	assert!(
		parsed
			.spans
			.iter()
			.any(|(_, style)| style.mention == Some(Id(42)) && style.spoiler == Some(1))
	);
	assert!(
		parsed
			.spans
			.iter()
			.any(|(_, style)| style.channel == Some(Id(43)) && style.spoiler == Some(1))
	);
	let visible: String = parsed
		.spans
		.iter()
		.filter(|(_, style)| style.spoiler.is_none())
		.map(|(text, _)| text.as_str())
		.collect();
	assert_eq!(visible.trim_end(), "Visible  end .");
	let crossing = Formatted::parse("||hidden **also hidden|| visible**");
	assert!(
		crossing
			.spans
			.iter()
			.any(|(text, style)| text == " visible" && style.strong && style.spoiler.is_none())
	);
	for source in [
		"`||code||`",
		"```\n||code||\n```",
		r"\|\|escaped\|\|",
		"&#124;&#124;entity&#124;&#124;",
		"||unmatched",
		"unmatched||",
	] {
		let parsed = Formatted::parse(source);
		assert!(!parsed.spoilers, "not a spoiler: {source}");
		assert!(
			parsed
				.spans
				.iter()
				.all(|(_, style)| style.spoiler.is_none())
		);
	}
	let mixed = Formatted::parse(r"\|\|literal\|\| then ||hidden `||code||`||");
	assert!(mixed.spoilers);
	assert!(
		mixed
			.spans
			.iter()
			.any(|(text, style)| style.code && text == "||code||" && style.spoiler == Some(0))
	);
	let unmatched = Formatted::parse("plain ||unmatched **bold**");
	assert_eq!(
		unmatched
			.spans
			.iter()
			.map(|(text, _)| text.as_str())
			.collect::<String>()
			.trim_end(),
		"plain ||unmatched bold"
	);
}

#[test]
fn empty_spoilers_merge_even_at_the_region_cap() {
	let ordinary: String = (0..31).map(|index| format!("||s{index}|| ")).collect();
	let parsed = Formatted::parse(&format!("{ordinary}{} visible", "||\u{200b}||".repeat(80)));
	assert!(
		!parsed.limited,
		"empty spoilers must not exhaust the regions"
	);
	assert!(
		parsed
			.spans
			.iter()
			.any(|(text, style)| text.contains("visible") && style.spoiler.is_none())
	);
	// 31 ordinary regions and one merged empty region.
	let regions: std::collections::BTreeSet<_> = parsed
		.spans
		.iter()
		.filter_map(|(_, style)| style.spoiler)
		.collect();
	assert!(regions.iter().all(|region| *region < MAX_SPOILERS));
	assert_eq!(regions.len(), 32);
}

#[test]
fn spoiler_limits_never_fall_back_to_visible_secret_text() {
	let exact = Formatted::parse(&"||x|| ".repeat(32));
	assert!(exact.spoilers && !exact.limited);
	assert!(
		exact
			.spans
			.iter()
			.any(|(_, style)| style.spoiler == Some(31))
	);
	for source in [
		"||x|| ".repeat(33),
		format!("visible ||{}", "s".repeat(MAX_INPUT)),
		format!("visible ||{}", "secret\n".repeat(130)),
		format!("||secret|| {}", "*a* ".repeat(MAX_EVENTS)),
		format!("{}||secret||", "> ".repeat(MAX_DEPTH + 2)),
	] {
		let parsed = Formatted::parse(&source);
		assert!(parsed.limited && parsed.spoilers);
		assert!(parsed.links.is_empty());
		assert!(
			parsed
				.spans
				.iter()
				.all(|(_, style)| style.spoiler == Some(0))
		);
		assert!(parsed.bytes() < 16 * 1024);
	}
}

#[test]
fn concealed_regions_skip_actions_images_and_text_until_keyboard_or_pointer_reveal() {
	// Painted text, plus each concealed block recorded as "Reveal spoiler".
	fn collect(shape: &egui::Shape, block: egui::Color32, texts: &mut Vec<(String, egui::Rect)>) {
		match shape {
			egui::Shape::Text(text) => texts.push((
				text.galley.text().into(),
				egui::Rect::from_min_size(text.pos, text.galley.size()),
			)),
			egui::Shape::Rect(rect)
				if rect.fill == block
					&& rect.corner_radius == crate::channel_pill::RADIUS.into() =>
			{
				texts.push(("Reveal spoiler".into(), rect.rect));
			}
			egui::Shape::Vec(shapes) => {
				shapes.iter().for_each(|shape| collect(shape, block, texts))
			}
			_ => {}
		}
	}
	let key = |key| egui::Event::Key {
		key,
		physical_key: None,
		pressed: true,
		repeat: false,
		modifiers: egui::Modifiers::NONE,
	};
	for (width, dark) in [(220.0, false), (700.0, true)] {
		let parsed = Formatted::parse(
			"Visible ||secret <@42> <#43> [hidden link](https://hidden.example) <:wave:9001>|| end",
		);
		let ctx = egui::Context::default();
		ctx.set_visuals(if dark {
			egui::Visuals::dark()
		} else {
			egui::Visuals::light()
		});
		let mut images = crate::avatars::Avatars::default();
		let mut opening = None;
		let mut profile = crate::profiles::ProfileSession::default();
		let mut channel = None;
		let mut mask = 0;
		let mut render = |mask: &mut u32, events| {
			let mut block = egui::Color32::TRANSPARENT;
			let mut output = ctx.run_ui(
				egui::RawInput {
					screen_rect: Some(egui::Rect::from_min_size(
						egui::Pos2::ZERO,
						egui::vec2(width, 500.0),
					)),
					events,
					..Default::default()
				},
				|ui| {
					block = crate::design::palette(ui).muted.gamma_multiply(0.55);
					let mut surface = crate::select::Surface::new(ui, "body");
					parsed.show_references(
						ui,
						&mut opening,
						&[],
						None,
						&mut profile,
						(&[], &mut channel, &[], &[]),
						(&mut images, false, mask),
						&mut surface,
						crate::design::MessageCardSurface::Opaque,
					);
					surface.finish(ui);
				},
			);
			assert!(output.platform_output.commands.is_empty());
			assert!(opening.is_none() && profile.open_user().is_none() && channel.is_none());
			let requests = images.take_requests();
			if *mask == 0 {
				assert!(requests.is_empty());
			}
			let mut texts = Vec::new();
			for shape in &output.shapes {
				collect(&shape.shape, block, &mut texts);
			}
			output.textures_delta.clear();
			output.drop_without_applying_deltas();
			texts
		};
		render(&mut mask, vec![]);
		let texts = render(&mut mask, vec![]);
		assert_eq!(
			texts
				.iter()
				.filter(|(text, _)| text == "Reveal spoiler")
				.count(),
			1
		);
		assert!(texts.iter().any(|(text, _)| text.contains("Visible")));
		assert!(!texts.iter().any(|(text, _)| text.contains("secret")
			|| text.contains("hidden")
			|| text.contains("9001")
			|| text.contains("42")));
		render(&mut mask, vec![key(egui::Key::Tab)]);
		render(&mut mask, vec![key(egui::Key::Enter)]);
		assert_eq!(mask, 1);
		let texts = render(&mut mask, vec![]);
		assert!(texts.iter().any(|(text, _)| text.contains("secret")));
		mask = 0;
		let texts = render(&mut mask, vec![]);
		assert!(!texts.iter().any(|(text, _)| text.contains("secret")));
		let pos = texts
			.iter()
			.find(|(text, _)| text == "Reveal spoiler")
			.unwrap()
			.1
			.center();
		render(
			&mut mask,
			vec![
				egui::Event::PointerMoved(pos),
				egui::Event::PointerButton {
					pos,
					button: egui::PointerButton::Primary,
					pressed: true,
					modifiers: egui::Modifiers::NONE,
				},
			],
		);
		render(
			&mut mask,
			vec![egui::Event::PointerButton {
				pos,
				button: egui::PointerButton::Primary,
				pressed: false,
				modifiers: egui::Modifiers::NONE,
			}],
		);
		assert_eq!(mask, 1);
	}
}

#[test]
fn selecting_across_a_concealed_region_cannot_copy_its_text() {
	let ctx = egui::Context::default();
	let parsed = Formatted::parse("A ||private spoiler|| Z");
	let mut images = crate::avatars::Avatars::default();
	let mut mask = 0;
	let mut clock = 0.0;
	let mut run = |events| {
		clock += 1.0;
		ctx.run_ui(
			egui::RawInput {
				screen_rect: Some(egui::Rect::from_min_size(
					egui::Pos2::ZERO,
					egui::vec2(700.0, 200.0),
				)),
				events,
				time: Some(clock),
				..Default::default()
			},
			|ui| {
				let mut surface = crate::select::Surface::new(ui, "body");
				let mut profile = crate::profiles::ProfileSession::default();
				parsed.show_references(
					ui,
					&mut None,
					&[],
					None,
					&mut profile,
					(&[], &mut None, &[], &[]),
					(&mut images, false, &mut mask),
					&mut surface,
					crate::design::MessageCardSurface::Opaque,
				);
				surface.finish(ui);
			},
		)
	};
	run(vec![]).drop_without_applying_deltas();
	let output = run(vec![]);
	let text_rect = |prefix: &str| {
		output
			.shapes
			.iter()
			.find_map(|shape| {
				if let egui::Shape::Text(text) = &shape.shape
					&& text.galley.text().starts_with(prefix)
				{
					Some(egui::Rect::from_min_size(text.pos, text.galley.size()))
				} else {
					None
				}
			})
			.expect("visible selectable text")
	};
	let start = text_rect("A ").left_top() + egui::vec2(0.0, 5.0);
	let end = text_rect(" Z").right_top() + egui::vec2(0.0, 5.0);
	output.drop_without_applying_deltas();
	for events in [
		vec![
			egui::Event::PointerMoved(start),
			egui::Event::PointerButton {
				pos: start,
				button: egui::PointerButton::Primary,
				pressed: true,
				modifiers: egui::Modifiers::NONE,
			},
		],
		vec![egui::Event::PointerMoved(end)],
		vec![egui::Event::PointerButton {
			pos: end,
			button: egui::PointerButton::Primary,
			pressed: false,
			modifiers: egui::Modifiers::NONE,
		}],
	] {
		run(events).drop_without_applying_deltas();
	}
	let output = run(vec![egui::Event::Copy]);
	let copied = output
		.platform_output
		.commands
		.iter()
		.find_map(|command| match command {
			egui::OutputCommand::CopyText(text) => Some(text.as_str()),
			_ => None,
		})
		.expect("selected visible text");
	assert!(copied.contains('A') && copied.contains('Z') && !copied.contains("private spoiler"));
	output.drop_without_applying_deltas();
	assert_eq!(mask, 0);
}

#[test]
fn channel_references_keep_literals_bounded_and_offer_missing_channels() {
	let parsed = Formatted::parse(
		"**<#42>** `<#43>` \\<#44> &lt;#45&gt; [<#46>](https://example.com) <#0>\n\n```\n<#47>\n```",
	);
	assert_eq!(
		parsed
			.spans
			.iter()
			.filter_map(|(_, style)| style.channel)
			.collect::<Vec<_>>(),
		vec![Id(42)]
	);
	assert!(
		parsed
			.spans
			.iter()
			.any(|(_, style)| style.channel == Some(Id(42)) && style.strong)
	);
	for source in ["&lt;#42&gt; <#42>", "&#60;#42&#62; <#42>", "\\<#42> <#42>"] {
		let parsed = Formatted::parse(source);
		assert_eq!(
			parsed
				.spans
				.iter()
				.take_while(|(_, style)| style.channel.is_none())
				.map(|(text, _)| text.as_str())
				.collect::<String>(),
			"<#42> "
		);
		assert_eq!(
			parsed
				.spans
				.iter()
				.filter_map(|(_, style)| style.channel)
				.collect::<Vec<_>>(),
			vec![Id(42)]
		);
	}
	let bounded = Formatted::parse(&"<#42> <@43> ".repeat(60));
	assert_eq!(bounded.mention_count, model::MAX_MENTIONS);
	assert!(bounded.limited);
	assert_eq!(
		bounded
			.spans
			.iter()
			.filter(|(_, style)| style.mention.is_some() || style.channel.is_some())
			.count(),
		model::MAX_MENTIONS
	);
	let channels: Vec<_> = [
		(1, 2, Some(Id(9))),
		(2, 4, Some(Id(9))),
		(3, 1, None),
		(4, 0, Some(Id(9))),
	]
	.into_iter()
	.map(|(id, kind, guild)| model::Channel {
		id: Id(id),
		kind,
		guild,
		name: "synthetic-text".into(),
		last_message: None,
		parent_id: None,
		position: 0,
		recipients: vec![],
		member_list_id: None,
		tags: None,
		message_count: None,
		icon: None,
	})
	.collect();
	for id in [1, 2, 3, 4, 5] {
		let parsed = Formatted::parse(&format!("<#{}>", id));
		let ctx = egui::Context::default();
		let mut opening = None;
		let mut profile = crate::profiles::ProfileSession::default();
		let mut channel = None;
		let mut revealed = u32::MAX;
		for key in [egui::Key::Tab, egui::Key::Enter] {
			let mut output = ctx.run_ui(
				egui::RawInput {
					events: vec![egui::Event::Key {
						key,
						physical_key: None,
						pressed: true,
						repeat: false,
						modifiers: egui::Modifiers::NONE,
					}],
					..Default::default()
				},
				|ui| {
					let mut surface = crate::select::Surface::new(ui, "body");
					parsed.show_references(
						ui,
						&mut opening,
						&[],
						None,
						&mut profile,
						(&channels, &mut channel, &[], &[]),
						(&mut crate::avatars::Avatars::default(), true, &mut revealed),
						&mut surface,
						crate::design::MessageCardSurface::Opaque,
					);
					surface.finish(ui);
				},
			);
			assert!(output.platform_output.commands.is_empty());
			output.textures_delta.clear();
		}
		assert_eq!(channel, matches!(id, 4 | 5).then_some(Id(id)));
		assert!(opening.is_none() && profile.open_user().is_none());
	}
}

fn reference_text_shapes<'a>(shape: &'a egui::Shape, texts: &mut Vec<&'a egui::epaint::TextShape>) {
	match shape {
		egui::Shape::Text(text) => texts.push(text),
		egui::Shape::Vec(shapes) => {
			for shape in shapes {
				reference_text_shapes(shape, texts);
			}
		}
		_ => {}
	}
}

#[test]
fn reference_pills_wrap_and_activate_one_destination_with_keyboard_or_pointer() {
	let mut state = test_support::demo_state();
	let mut other = state.guilds[0].clone();
	other.id = Id(99);
	other.name = "Other synthetic server".into();
	state.guilds.push(other);
	let source = crate::mentions::MentionSource {
		state: &state,
		channel: Id(20),
	};
	for (raw, label, painted, selected) in [
		("<#20>", "#getting-started", "getting-started", Some(Id(20))),
		(
			"<#28>",
			"Thread: Introductions thread",
			"Introductions thread",
			Some(Id(28)),
		),
		("<#26>", "Forum: ideas", "ideas", Some(Id(26))),
		(
			"<#42>",
			"Post: Different model weights for differently powerful phones",
			"Different model weights for differently powerful phones",
			Some(Id(42)),
		),
		(
			"https://discord.com/channels/10/20/100",
			"#getting-started > message",
			"getting-started",
			None,
		),
		(
			"https://discord.com/channels/10/28/100",
			"Thread: Introductions thread > message",
			"Introductions thread",
			None,
		),
		(
			"https://discord.com/channels/10/26/100",
			"Forum: ideas > message",
			"ideas",
			None,
		),
		(
			"https://discord.com/channels/10/42/100",
			"Forum: ideas > Different model weights for differently powerful phones",
			"Different model weights for differently powerful phones",
			None,
		),
		(
			"https://discord.com/channels/99/777/100",
			"Other synthetic server > message",
			"Other synthetic server",
			None,
		),
		(
			"https://discord.com/channels/10/777/100",
			"#unknown-channel > message",
			"unknown-channel",
			None,
		),
		(
			"[a custom link label](https://discord.com/channels/10/20/100)",
			"a custom link label",
			"a custom link label",
			None,
		),
	] {
		for (width, dark) in [(120.0, false), (480.0, true)] {
			let ctx = egui::Context::default();
			crate::icons::install(&ctx);
			ctx.enable_accesskit();
			ctx.set_visuals(if dark {
				egui::Visuals::dark()
			} else {
				egui::Visuals::light()
			});
			let parsed = Formatted::parse(&format!("{raw} [next](https://example.com/next)"));
			let target = selected.is_none().then(|| parsed.links[0].clone());
			let mut images = crate::avatars::Avatars::default();
			let mut opening = None;
			let mut channel = None;
			let mut profile = crate::profiles::ProfileSession::default();
			let mut revealed = u32::MAX;
			let mut frame = |events| {
				let output = ctx.run_ui(
					egui::RawInput {
						screen_rect: Some(egui::Rect::from_min_size(
							egui::Pos2::ZERO,
							egui::vec2(width, 500.0),
						)),
						events,
						..Default::default()
					},
					|ui| {
						let mut surface = crate::select::Surface::new(ui, "reference-navigation");
						parsed.show_references(
							ui,
							&mut opening,
							&[],
							Some(&source),
							&mut profile,
							(&state.channels, &mut channel, &state.guilds, &[]),
							(&mut images, true, &mut revealed),
							&mut surface,
							crate::design::MessageCardSurface::Opaque,
						);
						surface.finish(ui);
					},
				);
				assert!(
					output
						.platform_output
						.commands
						.iter()
						.all(|command| matches!(
							command,
							egui::OutputCommand::TextSelectionSettled(_)
						)),
					"{raw}: navigation stays in the application: {:?}",
					output.platform_output.commands
				);
				(output, opening.take(), channel.take())
			};
			frame(vec![]).0.drop_without_applying_deltas();
			let (output, opening, channel) = frame(vec![]);
			assert!(opening.is_none() && channel.is_none());
			assert_eq!(
				output
					.platform_output
					.accesskit_update
					.as_ref()
					.unwrap()
					.nodes
					.iter()
					.filter(|(_, node)| node.label() == Some(label))
					.count(),
				1,
				"{raw}"
			);
			let mut texts = Vec::new();
			for shape in &output.shapes {
				reference_text_shapes(&shape.shape, &mut texts);
			}
			let text = texts
				.iter()
				.find(|text| text.galley.text().contains(painted))
				.expect(painted);
			if width == 120.0 && painted.len() > 30 {
				assert!(text.galley.rows.len() > 1, "long destination must wrap");
			}
			for text in &texts {
				let rect = text.galley.rect.translate(text.pos.to_vec2());
				assert!(
					rect.left() >= -0.5 && rect.right() <= width + 0.5,
					"{raw}: {rect:?}"
				);
			}
			// The URL may only back an invisible selection slot, never painted glyphs.
			assert!(
				!texts.iter().any(|text| {
					text.galley.text().contains("https://discord.com")
						&& text
							.galley
							.rows
							.iter()
							.any(|row| !row.visuals.mesh.is_empty())
				}),
				"{raw}"
			);
			let points: Vec<_> = text
				.galley
				.rows
				.iter()
				.map(|row| {
					row.rect_without_leading_space()
						.translate(text.pos.to_vec2())
						.center()
				})
				.collect();
			output.drop_without_applying_deltas();
			let key = |key| {
				vec![egui::Event::Key {
					key,
					physical_key: None,
					pressed: true,
					repeat: false,
					modifiers: egui::Modifiers::NONE,
				}]
			};
			let mut activate = |events| {
				let (output, opening, channel) = frame(events);
				output.drop_without_applying_deltas();
				(opening, channel)
			};
			assert_eq!(activate(key(egui::Key::Tab)), (None, None));
			assert_eq!(
				activate(key(egui::Key::Enter)),
				(target.clone(), selected),
				"{raw}"
			);
			assert_eq!(activate(vec![]), (None, None));
			// A wrapped pill, including its icon and message suffix, is one tab stop.
			assert_eq!(activate(key(egui::Key::Tab)), (None, None));
			assert_eq!(
				activate(key(egui::Key::Enter)),
				(Some("https://example.com/next".into()), None)
			);
			for point in points {
				for pressed in [true, false] {
					assert_eq!(
						activate(vec![
							egui::Event::PointerMoved(point),
							egui::Event::PointerButton {
								pos: point,
								button: egui::PointerButton::Primary,
								pressed,
								modifiers: egui::Modifiers::NONE,
							}
						]),
						if pressed {
							(None, None)
						} else {
							(target.clone(), selected)
						},
						"{raw}"
					);
				}
			}
		}
	}
}

#[test]
fn concealed_reference_pills_hide_destination_labels_and_guild_artwork_requests() {
	let mut state = test_support::demo_state();
	let mut other = state.guilds[0].clone();
	other.id = Id(99);
	other.name = "Hidden synthetic server".into();
	state.guilds.push(other);
	let source = crate::mentions::MentionSource {
		state: &state,
		channel: Id(20),
	};
	let parsed = Formatted::parse("before ||<#27> https://discord.com/channels/99/777/100|| after");
	let ctx = egui::Context::default();
	crate::icons::install(&ctx);
	ctx.enable_accesskit();
	let mut images = crate::avatars::Avatars::default();
	for revealed in [false, true] {
		let mut opening = None;
		let mut channel = None;
		let output = ctx.run_ui(Default::default(), |ui| {
			let mut surface = crate::select::Surface::new(ui, "concealed-references");
			parsed.show_references(
				ui,
				&mut opening,
				&[],
				Some(&source),
				&mut crate::profiles::ProfileSession::default(),
				(&state.channels, &mut channel, &state.guilds, &[]),
				(&mut images, false, &mut u32::from(revealed)),
				&mut surface,
				crate::design::MessageCardSurface::Opaque,
			);
			surface.finish(ui);
		});
		assert!(
			opening.is_none() && channel.is_none() && output.platform_output.commands.is_empty()
		);
		let mut texts = Vec::new();
		for shape in &output.shapes {
			reference_text_shapes(&shape.shape, &mut texts);
		}
		let labels: Vec<_> = output
			.platform_output
			.accesskit_update
			.as_ref()
			.unwrap()
			.nodes
			.iter()
			.filter_map(|(_, node)| node.label().or_else(|| node.value()))
			.collect();
		for name in ["A synthetic forum post", "Hidden synthetic server"] {
			assert_eq!(
				texts.iter().any(|text| text.galley.text().contains(name)),
				revealed,
				"{name}"
			);
			assert_eq!(
				labels.iter().any(|label| label.contains(name)),
				revealed,
				"{name}"
			);
		}
		assert_eq!(images.take_requests().len(), usize::from(revealed));
		output.drop_without_applying_deltas();
	}
}

#[test]
fn pill_metadata_fingerprints_cover_every_rendered_source_byte() {
	let tail = "<#28> https://discord.com/channels/10/27/501";
	for (prefix, rendered) in [
		("x".repeat(MAX_INPUT - tail.len()), true),
		("x".repeat(MAX_INPUT), false),
		(format!("{}é", "x".repeat(MAX_INPUT - 1)), false),
	] {
		let state = test_support::demo_state();
		let mut message = test_support::message(600, Id(20));
		message.content = format!("{prefix}{tail}");
		let parsed = Formatted::parse(&message.content);
		assert_eq!(
			parsed
				.spans
				.iter()
				.any(|(_, style)| style.channel == Some(Id(28))),
			rendered
		);
		assert_eq!(!parsed.links.is_empty(), rendered);
		let before = crate::mentions::presentation_fingerprint(&state, &message);
		state.invalidate_navigation();
		assert_eq!(
			crate::mentions::presentation_fingerprint(&state, &message) != before,
			rendered
		);
	}
}

#[test]
fn selecting_across_images_copies_unicode_and_custom_markup() {
	let ctx = egui::Context::default();
	crate::emoji::install(&ctx).unwrap();
	let source = "A 👩🏽‍💻 ❤️ <:serein_wave:9001> Z";
	let parsed = Formatted::parse(source);
	let mut avatars = crate::avatars::Avatars::default();
	let mut clock = 0.0;
	let mut run = |events| {
		clock += 1.0;
		ctx.run_ui(
			egui::RawInput {
				screen_rect: Some(egui::Rect::from_min_size(
					egui::Pos2::ZERO,
					egui::vec2(800.0, 200.0),
				)),
				events,
				time: Some(clock),
				..Default::default()
			},
			|ui| {
				let mut profile = crate::profiles::ProfileSession::default();
				parsed.show_with_images(
					ui,
					&mut None,
					&[],
					None,
					&mut profile,
					(&mut avatars, true, &[]),
					crate::design::MessageCardSurface::Opaque,
				)
			},
		)
	};
	let mut output = run(vec![]);
	let mut start = egui::Pos2::ZERO;
	let mut end = egui::Pos2::ZERO;
	let mut custom_rect = egui::Rect::NOTHING;
	for shape in &output.shapes {
		// Text and artwork share one galley so rows with emoji grow before text is placed.
		if let egui::Shape::Text(text) = &shape.shape
			&& text.galley.text() == source
		{
			let row = &text.galley.rows[0];
			start = text.pos + egui::vec2(0.0, 5.0);
			end = text.pos + egui::vec2(row.size.x, 5.0);
			let markup = row
				.glyphs
				.iter()
				.find(|glyph| glyph.chr == '<')
				.expect("custom emoji glyph");
			custom_rect = egui::Rect::from_min_size(
				text.pos + egui::vec2(markup.pos.x, 0.0),
				egui::vec2(markup.advance_width, row.size.y),
			);
		}
	}
	output.textures_delta.clear();
	assert!(end.x > start.x && custom_rect.width() > 0.0);
	for events in [
		vec![
			egui::Event::PointerMoved(start),
			egui::Event::PointerButton {
				pos: start,
				button: egui::PointerButton::Primary,
				pressed: true,
				modifiers: egui::Modifiers::NONE,
			},
		],
		vec![egui::Event::PointerMoved(end)],
		vec![egui::Event::PointerButton {
			pos: end,
			button: egui::PointerButton::Primary,
			pressed: false,
			modifiers: egui::Modifiers::NONE,
		}],
	] {
		run(events).drop_without_applying_deltas();
	}
	let mut output = run(vec![egui::Event::Copy]);
	output.textures_delta.clear();
	let copied = output
		.platform_output
		.commands
		.iter()
		.find_map(|command| match command {
			egui::OutputCommand::CopyText(text) => Some(text.as_str()),
			_ => None,
		});
	assert_eq!(copied.map(str::trim_end), Some(source));
	for fraction in [0.25, 0.75] {
		let start = custom_rect.left_top() + egui::vec2(custom_rect.width() * fraction, 5.0);
		for events in [
			vec![
				egui::Event::PointerMoved(start),
				egui::Event::PointerButton {
					pos: start,
					button: egui::PointerButton::Primary,
					pressed: true,
					modifiers: egui::Modifiers::NONE,
				},
			],
			vec![egui::Event::PointerMoved(end)],
			vec![egui::Event::PointerButton {
				pos: end,
				button: egui::PointerButton::Primary,
				pressed: false,
				modifiers: egui::Modifiers::NONE,
			}],
		] {
			run(events).drop_without_applying_deltas();
		}
		let mut output = run(vec![egui::Event::Copy]);
		output.textures_delta.clear();
		let copied = output
			.platform_output
			.commands
			.iter()
			.find_map(|command| match command {
				egui::OutputCommand::CopyText(text) => Some(text.as_str()),
				_ => None,
			});
		assert!(
			matches!(
				copied.map(str::trim_end),
				Some("<:serein_wave:9001> Z" | " Z")
			),
			"partial emoji copied: {copied:?}"
		);
	}
}
#[test]
fn emoji_click_shows_default_known_or_unknown_source_and_escape_closes() {
	fn text_shapes<'a>(shape: &'a egui::Shape, texts: &mut Vec<&'a egui::epaint::TextShape>) {
		match shape {
			egui::Shape::Text(text) => texts.push(text),
			egui::Shape::Vec(shapes) => {
				for shape in shapes {
					text_shapes(shape, texts);
				}
			}
			_ => {}
		}
	}
	for light in [false, true] {
		for (source, title, description) in [
			(
				"\u{1f9c2}",
				":salt:",
				"A default emoji. You can use this emoji everywhere on Discord.",
			),
			(
				"<:old_name:9001>",
				":serein_wave:",
				"From Emoji source server",
			),
			(
				"<:unknown:999999>",
				":unknown:",
				"Source server unavailable in this session.",
			),
		] {
			let ctx = egui::Context::default();
			if light {
				ctx.set_visuals(egui::Visuals::light());
			}
			crate::emoji::install(&ctx).unwrap();
			let mut state = test_support::demo_state();
			for guild in &mut state.guilds {
				guild.name = "Emoji source server".into();
			}
			let parsed = Formatted::parse(source);
			let mut images = crate::avatars::Avatars::default();
			let mut clock = 0.0;
			let mut frame = |events| {
				clock += 0.02;
				ctx.run_ui(
					egui::RawInput {
						screen_rect: Some(egui::Rect::from_min_size(
							egui::Pos2::ZERO,
							egui::vec2(360.0, 300.0),
						)),
						events,
						time: Some(clock),
						..Default::default()
					},
					|ui| {
						let mut profile = crate::profiles::ProfileSession::default();
						parsed.show_with_images(
							ui,
							&mut None,
							&[],
							None,
							&mut profile,
							(&mut images, true, &state.guilds),
							crate::design::MessageCardSurface::Opaque,
						)
					},
				)
			};
			let mut output = frame(vec![]);
			let mut texts = vec![];
			for shape in &output.shapes {
				text_shapes(&shape.shape, &mut texts);
			}
			let text = texts
				.iter()
				.find(|text| text.galley.text() == source)
				.unwrap();
			let row = &text.galley.rows[0];
			let glyph = &row.glyphs[0];
			let point =
				text.pos + egui::vec2(glyph.pos.x + glyph.advance_width / 2.0, row.size.y / 2.0);
			output.textures_delta.clear();
			frame(vec![egui::Event::PointerMoved(point)]).drop_without_applying_deltas();
			for pressed in [true, false] {
				frame(vec![egui::Event::PointerButton {
					pos: point,
					button: egui::PointerButton::Primary,
					pressed,
					modifiers: egui::Modifiers::NONE,
				}])
				.drop_without_applying_deltas();
			}
			frame(vec![]).drop_without_applying_deltas();
			let output = frame(vec![]);
			let mut texts = vec![];
			for shape in &output.shapes {
				text_shapes(&shape.shape, &mut texts);
			}
			assert!(
				texts.iter().any(|text| text.galley.text() == title),
				"missing title {title}"
			);
			assert!(
				texts.iter().any(|text| text.galley.text() == description),
				"missing description {description}"
			);
			for text in texts {
				let rect = text.galley.rect.translate(text.pos.to_vec2());
				assert!(
					rect.right() <= 360.5 && rect.bottom() <= 300.5,
					"clipped emoji details: {rect:?}"
				);
			}
			output.drop_without_applying_deltas();
			assert!(egui::Popup::is_any_open(&ctx));
			frame(vec![egui::Event::Key {
				key: egui::Key::Escape,
				physical_key: None,
				pressed: true,
				repeat: false,
				modifiers: egui::Modifiers::NONE,
			}])
			.drop_without_applying_deltas();
			assert!(!egui::Popup::is_any_open(&ctx));
		}
	}
}

#[test]
fn high_dpi_inline_emoji_keep_the_atlas_while_jumbo_requests_vectors() {
	for (source, expected_vector) in [("Inline 🙂", false), ("🙂", true)] {
		let ctx = egui::Context::default();
		crate::design::apply(&ctx);
		let parsed = Formatted::parse(source);
		let mut images = crate::avatars::Avatars::default();
		let mut raw = egui::RawInput::default();
		raw.viewports
			.get_mut(&egui::ViewportId::ROOT)
			.unwrap()
			.native_pixels_per_point = Some(2.0);
		ctx.run_ui(raw, |ui| {
			if parsed.jumbo() {
				crate::design::jumbo_emoji(ui);
			}
			let mut surface = crate::select::Surface::new(ui, "vector-presentation-test");
			parsed.show_search(
				ui,
				&mut None,
				&[],
				None,
				&mut crate::profiles::ProfileSession::default(),
				(&[], &mut None, &[], &[]),
				(&mut images, true, &mut 0),
				&mut surface,
				"",
				crate::design::MessageCardSurface::Conversation,
			);
		})
		.drop_without_applying_deltas();
		assert_eq!(ctx.pixels_per_point(), 2.0);
		let requests = images.take_requests();
		assert_eq!(
			requests.iter().any(|key| key.starts_with("emoji-unicode-")),
			expected_vector
		);
	}
}

#[test]
fn emoji_render_as_whole_images_but_code_and_source_stay_literal() {
	let ctx = egui::Context::default();
	crate::emoji::install(&ctx).unwrap();
	let source = "👩🏽‍💻 `😀` 🇨🇿";
	let parsed = Formatted::parse(source);
	assert!(
		parsed
			.spans
			.iter()
			.any(|(text, style)| style.code && text == "😀")
	);
	let output = ctx.run_ui(Default::default(), |ui| {
		parsed.show(ui, &mut None);
	});
	let images = output
		.shapes
		.iter()
		.filter(|shape| {
			matches!(
				&shape.shape, egui::Shape::Rect(rect) if rect.brush.is_some()
			)
		})
		.count();
	output.drop_without_applying_deltas();
	assert_eq!(images, 2, "one image per complete grapheme, none in code");
}
#[test]
fn fenced_blocks_record_language_and_discord_fence_shapes() {
	let parsed = Formatted::parse("intro\n```js\nconst a = 1;\n```\nafter");
	assert_eq!(parsed.blocks.len(), 1);
	assert_eq!(
		parsed.blocks[0].language,
		Some(crate::highlight::Language::JavaScript)
	);
	assert_eq!(parsed.blocks[0].code, "const a = 1;");
	assert!(!parsed.blocks[0].segments.is_empty());
	let block_spans: Vec<&str> = parsed
		.spans
		.iter()
		.filter(|(_, style)| style.block == Some(0))
		.map(|(text, _)| text.as_str())
		.collect();
	assert_eq!(block_spans.concat(), "const a = 1;\n");
	assert!(
		parsed
			.spans
			.iter()
			.any(|(t, s)| t == "after" && s.block.is_none() && !s.code)
	);

	// Closing fence at the end of the last content line, then text on the fence line.
	let parsed = Formatted::parse("```py\nprint(1)``` trailing");
	assert_eq!(parsed.blocks.len(), 1);
	assert_eq!(parsed.blocks[0].code, "print(1)");
	assert_eq!(
		parsed.blocks[0].language,
		Some(crate::highlight::Language::Python)
	);
	assert!(
		parsed
			.spans
			.iter()
			.any(|(t, s)| t.contains("trailing") && s.block.is_none())
	);

	// One-line triple backticks are a block without a language; unknown tags keep their name.
	let parsed = Formatted::parse("```echo hi``` and `inline`");
	assert_eq!(parsed.blocks.len(), 1);
	assert_eq!(parsed.blocks[0].code, "echo hi");
	assert!(parsed.blocks[0].language.is_none() && parsed.blocks[0].tag.is_empty());
	assert!(
		parsed
			.spans
			.iter()
			.any(|(t, s)| t == "inline" && s.code && s.block.is_none())
	);
	let parsed = Formatted::parse("```elixir\nIO.puts 1\n```");
	assert_eq!(parsed.blocks[0].tag, "elixir");
	assert!(parsed.blocks[0].language.is_none());
	assert_eq!(parsed.blocks[0].segments, Vec::new());

	// Discord has no indented code blocks and bounds the block count.
	let parsed = Formatted::parse("text\n\n    not code");
	assert!(parsed.blocks.is_empty());
	assert!(parsed.spans.iter().all(|(_, style)| !style.code));
	let many = "```\nx\n```\n".repeat(MAX_BLOCKS + 4);
	let parsed = Formatted::parse(&many);
	assert!(parsed.blocks.len() <= MAX_BLOCKS);
}
#[test]
fn fenced_code_uses_its_actual_surface_instead_of_global_chat_transparency() {
	let original = crate::design::default_window_effects();
	let parsed = Formatted::parse("```rust\nfn main() {}\n```");
	for light in [false, true] {
		for transparency in [0, 15, 50, 100] {
			crate::design::set_window_effects(true, transparency, 0);
			let ctx = egui::Context::default();
			ctx.set_visuals(if light {
				egui::Visuals::light()
			} else {
				egui::Visuals::dark()
			});
			for (background, search) in [
				(crate::design::MessageCardSurface::Opaque, false),
				(crate::design::MessageCardSurface::Opaque, true),
				(crate::design::MessageCardSurface::Conversation, false),
			] {
				let mut expected = egui::Color32::TRANSPARENT;
				let output = ctx.run_ui(Default::default(), |ui| {
					expected = background.fill(ui, ui.visuals().code_bg_color);
					let mut profile = crate::profiles::ProfileSession::default();
					let mut images = crate::avatars::Avatars::default();
					if search {
						let mut surface = crate::select::Surface::new(ui, "search-code");
						parsed.show_search(
							ui,
							&mut None,
							&[],
							None,
							&mut profile,
							(&[], &mut None, &[], &[]),
							(&mut images, true, &mut 0),
							&mut surface,
							"main",
							background,
						);
						surface.finish(ui);
					} else {
						parsed.show_with_images(
							ui,
							&mut None,
							&[],
							None,
							&mut profile,
							(&mut images, true, &[]),
							background,
						);
					}
				});
				assert!(
					output.shapes.iter().any(|shape| matches!(
						&shape.shape,
						egui::Shape::Rect(rect) if rect.corner_radius == egui::CornerRadius::same(6)
							&& rect.stroke.width == 1.0 && rect.fill == expected
					)),
					"missing framed code surface at transparency {transparency}"
				);
				match background {
					crate::design::MessageCardSurface::Opaque => {
						assert_eq!(expected, ctx.global_style().visuals.code_bg_color)
					}
					// A faint coat keeps the block visible even on fully see-through chat.
					crate::design::MessageCardSurface::Conversation if transparency > 0 => {
						assert!((1..=24).contains(&expected.a()))
					}
					_ => {}
				}
				output.drop_without_applying_deltas();
			}
		}
	}
	crate::design::set_window_effects(original.0, original.1, original.2);
}
#[test]
fn code_blocks_render_a_framed_widget_with_copy_control() {
	fn walk<'a>(shape: &'a egui::Shape, out: &mut Vec<&'a egui::Shape>) {
		match shape {
			egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| walk(s, out)),
			other => out.push(other),
		}
	}
	let ctx = egui::Context::default();
	crate::icons::install(&ctx);
	let parsed = Formatted::parse("before\n```rust\nfn main() {}\n```\nafter");
	let frame = |events| {
		ctx.run_ui(
			egui::RawInput {
				screen_rect: Some(egui::Rect::from_min_size(
					egui::Pos2::ZERO,
					egui::vec2(420.0, 300.0),
				)),
				events,
				..Default::default()
			},
			|ui| parsed.show(ui, &mut None),
		)
	};
	let mut button = None;
	for _ in 0..2 {
		let output = frame(vec![]);
		let code_bg = ctx.global_style().visuals.code_bg_color;
		let mut shapes = Vec::new();
		output
			.shapes
			.iter()
			.for_each(|s| walk(&s.shape, &mut shapes));
		let texts: Vec<(&str, egui::Pos2, egui::Vec2, egui::FontFamily)> = shapes
			.iter()
			.filter_map(|shape| match shape {
				egui::Shape::Text(text) => Some((
					text.galley.text(),
					text.pos,
					text.galley.size(),
					text.galley.job.sections[0].format.font_id.family.clone(),
				)),
				_ => None,
			})
			.collect();
		let code = texts
			.iter()
			.find(|(text, ..)| *text == "fn main() {}")
			.expect("code text");
		let before = texts
			.iter()
			.find(|(text, ..)| *text == "before")
			.expect("paragraph before code block");
		let after = texts
			.iter()
			.find(|(text, ..)| *text == "after")
			.expect("paragraph after code block");
		assert_eq!(code.3, egui::FontFamily::Monospace);
		assert!(
			texts.iter().any(|(text, ..)| *text == "Rust"),
			"language header"
		);
		assert!(
			texts.iter().any(|(text, ..)| *text == "before"),
			"paragraph newline before the block is dropped: {texts:?}"
		);
		assert!(texts.iter().any(|(text, ..)| *text == "after"));
		let bg = shapes
			.iter()
			.find_map(|shape| match shape {
				egui::Shape::Rect(rect) if rect.fill == code_bg => Some(rect.rect),
				_ => None,
			})
			.expect("framed background");
		assert!(bg.contains_rect(egui::Rect::from_min_size(code.1, code.2)));
		assert!(
			before.1.y + before.2.y <= bg.top(),
			"paragraph before the block overlaps its frame: before={before:?}, block={bg:?}"
		);
		assert!(
			after.1.y >= bg.bottom(),
			"paragraph after the block overlaps its frame: after={after:?}, block={bg:?}"
		);
		let header = texts
			.iter()
			.find(|(text, ..)| *text == "Rust")
			.expect("header");
		button = Some(egui::pos2(
			bg.right() - 10.0 - 12.0,
			header.1.y + header.2.y / 2.0,
		));
		output.drop_without_applying_deltas();
	}
	let pos = button.expect("copy control");
	let output = frame(vec![
		egui::Event::PointerMoved(pos),
		egui::Event::PointerButton {
			pos,
			button: egui::PointerButton::Primary,
			pressed: true,
			modifiers: egui::Modifiers::NONE,
		},
		egui::Event::PointerButton {
			pos,
			button: egui::PointerButton::Primary,
			pressed: false,
			modifiers: egui::Modifiers::NONE,
		},
	]);
	let copied: Vec<String> = output
		.platform_output
		.commands
		.iter()
		.filter_map(|command| match command {
			egui::OutputCommand::CopyText(text) => Some(text.clone()),
			_ => None,
		})
		.collect();
	output.drop_without_applying_deltas();
	assert_eq!(copied, vec!["fn main() {}".to_owned()]);
}
#[test]
fn dragging_out_of_a_code_block_leaves_the_text_above_it_unselected() {
	let ctx = egui::Context::default();
	crate::icons::install(&ctx);
	let parsed = Formatted::parse("before the block\n```\nalpha\nbravo\n```\nafter the block");
	let frame = |events| {
		ctx.run_ui(
			egui::RawInput {
				screen_rect: Some(egui::Rect::from_min_size(
					egui::Pos2::ZERO,
					egui::vec2(420.0, 300.0),
				)),
				events,
				..Default::default()
			},
			|ui| parsed.show(ui, &mut None),
		)
	};
	let press = |pos, pressed| {
		vec![
			egui::Event::PointerMoved(pos),
			egui::Event::PointerButton {
				pos,
				button: egui::PointerButton::Primary,
				pressed,
				modifiers: egui::Modifiers::NONE,
			},
		]
	};
	// Locate the painted galleys, so the drag uses real glyph positions.
	let mut code = None;
	let mut after = None;
	for _ in 0..2 {
		let output = frame(Vec::new());
		let mut shapes = Vec::new();
		fn walk<'a>(shape: &'a egui::Shape, out: &mut Vec<&'a egui::Shape>) {
			match shape {
				egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| walk(s, out)),
				other => out.push(other),
			}
		}
		output
			.shapes
			.iter()
			.for_each(|s| walk(&s.shape, &mut shapes));
		let galley = |wanted: &str| {
			shapes.iter().find_map(|shape| match shape {
				egui::Shape::Text(text) if text.galley.text() == wanted => {
					Some(egui::Rect::from_min_size(text.pos, text.galley.size()))
				}
				_ => None,
			})
		};
		code = galley("alpha\nbravo");
		after = galley("after the block");
		output.drop_without_applying_deltas();
	}
	let code = code.expect("painted code galley");
	let after = after.expect("painted trailing paragraph");
	// Out of the block's last line and into the paragraph under it: the paragraph above
	// the block is registered with the rest of the body, and must stay unselected.
	let from = egui::pos2(code.left() + 1.0, code.bottom() - 2.0);
	let to = egui::pos2(after.right() - 1.0, after.center().y);
	let mut copied = String::new();
	for events in [
		press(from, true),
		vec![egui::Event::PointerMoved(to)],
		press(to, false),
		vec![egui::Event::Copy],
	] {
		let output = frame(events);
		if let Some(text) = output
			.platform_output
			.commands
			.iter()
			.find_map(|command| match command {
				egui::OutputCommand::CopyText(text) => Some(text.clone()),
				_ => None,
			}) {
			copied = text;
		}
		output.drop_without_applying_deltas();
	}
	assert_eq!(copied, "bravo\n\nafter the block");
}
#[test]
fn an_unlabelled_code_block_floats_a_copy_control_above_its_text() {
	let ctx = egui::Context::default();
	crate::icons::install(&ctx);
	let parsed = Formatted::parse("```\nfirst line of code\nsecond line\nthird line\n```");
	let frame = |events| {
		ctx.run_ui(
			egui::RawInput {
				screen_rect: Some(egui::Rect::from_min_size(
					egui::Pos2::ZERO,
					egui::vec2(420.0, 300.0),
				)),
				events,
				..Default::default()
			},
			|ui| parsed.show(ui, &mut None),
		)
	};
	let mut block = None;
	for _ in 0..2 {
		let output = frame(Vec::new());
		let code_bg = ctx.global_style().visuals.code_bg_color;
		block = output.shapes.iter().find_map(|shape| match &shape.shape {
			egui::Shape::Rect(rect) if rect.fill == code_bg => Some(rect.rect),
			_ => None,
		});
		output.drop_without_applying_deltas();
	}
	// No language header, so the control floats in the block's top-right corner and
	// only while the pointer is inside it.
	let block = block.expect("framed background");
	let pos = egui::pos2(block.right() - 17.0, block.top() + 17.0);
	let hover = frame(vec![egui::Event::PointerMoved(pos)]);
	let code = hover
			.shapes
			.iter()
			.position(|shape| matches!(&shape.shape, egui::Shape::Text(text) if text.galley.text().starts_with("first line")))
			.expect("painted code galley");
	let control = hover
		.shapes
		.iter()
		.position(|shape| {
			let bounds = shape.shape.visual_bounding_rect();
			bounds.contains(pos) && bounds.width() < 40.0
		})
		.expect("floating control");
	hover.drop_without_applying_deltas();
	assert!(
		code < control,
		"the block's deferred text must paint under the control, not over it"
	);
	let output = frame(vec![
		egui::Event::PointerMoved(pos),
		egui::Event::PointerButton {
			pos,
			button: egui::PointerButton::Primary,
			pressed: true,
			modifiers: egui::Modifiers::NONE,
		},
		egui::Event::PointerButton {
			pos,
			button: egui::PointerButton::Primary,
			pressed: false,
			modifiers: egui::Modifiers::NONE,
		},
	]);
	let copied: Vec<String> = output
		.platform_output
		.commands
		.iter()
		.filter_map(|command| match command {
			egui::OutputCommand::CopyText(text) => Some(text.clone()),
			_ => None,
		})
		.collect();
	output.drop_without_applying_deltas();
	assert_eq!(
		copied,
		vec!["first line of code\nsecond line\nthird line".to_owned()]
	);
}
#[test]
fn mass_mentions_render_as_pills_only_for_exact_plain_tokens() {
	let parsed = Formatted::parse("@everyone @here `@everyone` @everyone_else \\@here");
	assert_eq!(
		parsed
			.spans
			.iter()
			.filter(|(_, style)| style.mass_mention)
			.map(|(text, _)| text.as_str())
			.collect::<Vec<_>>(),
		["@everyone", "@here"]
	);
	let ctx = egui::Context::default();
	let output = ctx.run_ui(Default::default(), |ui| parsed.show(ui, &mut None));
	let colors = crate::design::palette_for(&ctx);
	let pills = output
		.shapes
		.iter()
		.filter(|shape| match &shape.shape {
			egui::Shape::Text(text) => {
				["@everyone", "@here"].contains(&text.galley.text())
					&& text.fallback_color == colors.mention_text
			}
			_ => false,
		})
		.count();
	let backgrounds = output
		.shapes
		.iter()
		.filter(
			|shape| matches!(&shape.shape, egui::Shape::Rect(rect) if rect.fill == colors.mention_bg),
		)
		.count();
	assert_eq!((pills, backgrounds), (2, 2));
	output.drop_without_applying_deltas();
}
#[test]
fn reply_previews_render_message_destinations_and_preserve_literal_links() {
	let mut state = test_support::demo_state();
	let mut guild = state.guilds[0].clone();
	guild.id = Id(999);
	guild.name = "Other server".into();
	state.guilds.push(guild);
	state
		.channels
		.iter_mut()
		.find(|channel| channel.id == Id(28))
		.unwrap()
		.name = "長い名前".repeat(80);
	let source = crate::mentions::MentionSource {
		state: &state,
		channel: Id(20),
	};
	let ctx = egui::Context::default();
	for dark in [true, false] {
		ctx.set_visuals(if dark {
			egui::Visuals::dark()
		} else {
			egui::Visuals::light()
		});
		for (input, destination) in [
			("https://discord.com/channels/10/20/501", true),
			("https://discord.com/channels/10/27/501", true),
			("https://discord.com/channels/10/28/501", true),
			("https://discord.com/channels/999/900/501", true),
			("https://discord.com/channels/10/998/501", true),
			("https://example.com/channels/10/20/501", false),
			("https://discord.com/channels/10/20", true),
			(
				"[Named link](https://discord.com/channels/10/20/501)",
				false,
			),
			("`https://discord.com/channels/10/20/501`", false),
		] {
			let parsed = Formatted::parse(input);
			let mut job = LayoutJob::default();
			let mut images = Vec::new();
			let output = ctx.run_ui(Default::default(), |ui| {
				images = parsed.append_inline_preview(
					&mut job,
					ui,
					&[],
					Some(&source),
					&[],
					&state.channels,
				);
			});
			output.drop_without_applying_deltas();
			let text = Formatted::inline_preview_text(&job, &images);
			if destination {
				let link = discord_chat_link(input).unwrap();
				let pill = crate::channel_pill::Pill::message(
					&link,
					&state.channels,
					&state.guilds,
					Some(&source),
				);
				assert_eq!(text, pill.label().chars().take(120).collect::<String>());
				assert_eq!(images.len(), 1);
				assert!(
					matches!(images[0].image, PreviewImage::Channel(icon) if icon == pill.icon)
				);
				// The icon slot and the name share one background strip.
				assert!(job.sections.iter().all(|section| {
					section.format.background == crate::design::palette_for(&ctx).mention_bg
				}));
			} else {
				assert!(images.is_empty());
				assert_eq!(
					text,
					if input.starts_with('[') {
						"Named link"
					} else {
						input.trim_matches('`')
					}
				);
			}
		}
	}
}
#[test]
fn timestamps_render_the_formatted_instant_not_the_raw_token() {
	let parsed = Formatted::parse(
		"<t:1700000000:R> <t:1700000000> `<t:1700000000:t>` \\<t:1:t> <t:1:z> <t:abc:t>",
	);
	let stamps: Vec<_> = parsed
		.spans
		.iter()
		.filter_map(|(text, style)| style.timestamp.map(|stamp| (text.as_str(), stamp)))
		.collect();
	assert_eq!(
		stamps,
		vec![
			("<t:1700000000:R>", (1_700_000_000, b'R')),
			("<t:1700000000>", (1_700_000_000, b'f')),
		]
	);
	let ctx = egui::Context::default();
	let mut output = ctx.run_ui(Default::default(), |ui| {
		ui.set_width(400.0);
		parsed.show(ui, &mut None);
	});
	output.textures_delta.clear();
	output.drop_without_applying_deltas();
	let mut job = LayoutJob::default();
	ctx.run_ui(Default::default(), |ui| {
		let _ = parsed.append_inline_preview(&mut job, ui, &[], None, &[], &[]);
	})
	.drop_without_applying_deltas();
	assert!(job.text.contains("ago"), "relative style: {}", job.text);
	assert!(
		job.text.contains("November 14, 2023"),
		"default style: {}",
		job.text
	);
	// Code spans, escapes and unknown styles keep the literal source.
	assert_eq!(job.text.matches("<t:").count(), 4, "{}", job.text);
}
#[test]
fn mention_highlights_include_unknown_users_in_both_themes() {
	let _guard = crate::vencord_mods::FLAG_LOCK.lock().unwrap();
	let ctx = egui::Context::default();
	let users = vec![model::User {
		id: Id(42),
		name: "Synthetic Robin".into(),
		avatar: None,
		webhook: false,
		kind: Default::default(),
		discriminator: 0,
		primary_guild: None,
	}];
	let parsed = Formatted::parse("<@42> <@!43> `<@44>` \\<@45>");
	// `<@!43>` is the legacy username mention, which only resolves to its raw id under
	// `validUser`. The flag is a process global, so this test states its own expectation
	// instead of inheriting whatever a parallel test last left behind.
	crate::timeline::set_valid_user(true);
	for dark in [true, false] {
		ctx.set_visuals(if dark {
			egui::Visuals::dark()
		} else {
			egui::Visuals::light()
		});
		for width in [80.0, 300.0] {
			let mut output = ctx.run_ui(Default::default(), |ui| {
				ui.set_width(width);
				let mut profile = crate::profiles::ProfileSession::default();
				parsed.show_mentions(ui, &mut None, &users, &mut profile);
			});
			output.textures_delta.clear();
			let colors = crate::design::colors(dark, crate::design::variant());
			let highlighted: Vec<_> = output
				.shapes
				.iter()
				.filter_map(|shape| {
					let egui::Shape::Text(text) = &shape.shape else {
						return None;
					};
					(text.fallback_color == colors.mention_text)
						.then_some(text.galley.job.text.as_str())
				})
				.collect();
			assert_eq!(highlighted, ["@Synthetic Robin", "@43"]);
			// Each mention row paints its own rounded background.
			let backgrounds = output
				.shapes
				.iter()
				.filter(
					|shape| matches!(&shape.shape, egui::Shape::Rect(rect) if rect.fill == colors.mention_bg),
				)
				.count();
			assert!(backgrounds >= 2, "{backgrounds}");
			output.drop_without_applying_deltas();
		}
	}
	crate::timeline::set_valid_user(false);
}

#[test]
fn user_mentions_preserve_literals_and_open_native_profiles() {
	let parsed = Formatted::parse(
		"Hello **<@42>** <@!42> `<@43>` \\<@44> &lt;@45&gt; [<@46>](https://example.com) <@&47>",
	);
	assert_eq!(
		parsed
			.spans
			.iter()
			.filter_map(|(_, style)| style.mention)
			.collect::<Vec<_>>(),
		vec![Id(42), Id(42)]
	);
	assert!(
		parsed
			.spans
			.iter()
			.any(|(_, style)| style.mention == Some(Id(42)) && style.strong)
	);
	let parsed = Formatted::parse("<@42>");
	let ctx = egui::Context::default();
	let mut profile = crate::profiles::ProfileSession::default();
	let mut opening = None;
	let users = vec![model::User {
		id: Id(42),
		name: "Synthetic Robin".into(),
		avatar: None,
		webhook: false,
		kind: Default::default(),
		discriminator: 0,
		primary_guild: None,
	}];
	for key in [egui::Key::Tab, egui::Key::Enter] {
		let mut output = ctx.run_ui(
			egui::RawInput {
				events: vec![egui::Event::Key {
					key,
					physical_key: None,
					pressed: true,
					repeat: false,
					modifiers: egui::Modifiers::NONE,
				}],
				..Default::default()
			},
			|ui| parsed.show_mentions(ui, &mut opening, &users, &mut profile),
		);
		assert!(output.platform_output.commands.is_empty());
		output.textures_delta.clear();
	}
	assert_eq!(profile.open_user().unwrap().name, "Synthetic Robin");
	assert!(opening.is_none());
}
#[test]
fn inline_links_preserve_markdown_and_activate_their_own_destinations() {
	let source = "Before [**Markdown** *label*](https://example.com/masked) then (https://example.org/a_(b)). `https://code.test` [https://label.test](javascript:bad)";
	let parsed = Formatted::parse(source);
	assert_eq!(
		parsed.links,
		["https://example.com/masked", "https://example.org/a_(b)"]
	);
	assert!(
		parsed
			.spans
			.iter()
			.any(|(s, f)| s == "Markdown" && f.strong && f.link == Some(0))
	);
	assert!(
		parsed
			.spans
			.iter()
			.any(|(s, f)| s == "label" && f.italic && f.link == Some(0))
	);
	assert!(
		parsed
			.spans
			.iter()
			.any(|(s, f)| s == "https://example.org/a_(b)" && f.link == Some(1))
	);
	let repeated = Formatted::parse("nothttps://example.org https://example.org");
	assert_eq!(repeated.spans[0].0, "nothttps://example.org ");
	assert!(repeated.spans[0].1.link.is_none());

	let ctx = egui::Context::default();
	let mut opening = None;
	let mut render = |events| {
		let mut output = ctx.run_ui(
			egui::RawInput {
				screen_rect: Some(egui::Rect::from_min_size(
					egui::Pos2::ZERO,
					egui::vec2(220.0, 500.0),
				)),
				events,
				..Default::default()
			},
			|ui| parsed.show(ui, &mut opening),
		);
		assert!(
			output.platform_output.commands.is_empty(),
			"Links must use confirmation, never open while rendering or on first activation"
		);
		output.textures_delta.clear();
		opening.take()
	};
	assert!(render(vec![]).is_none());
	// Native links participate in keyboard focus; each targets its own normalized URL.
	for target in &parsed.links {
		assert!(
			render(vec![egui::Event::Key {
				key: egui::Key::Tab,
				physical_key: None,
				pressed: true,
				repeat: false,
				modifiers: egui::Modifiers::NONE,
			}])
			.is_none()
		);
		assert_eq!(
			render(vec![egui::Event::Key {
				key: egui::Key::Enter,
				physical_key: None,
				pressed: true,
				repeat: false,
				modifiers: egui::Modifiers::NONE,
			}]),
			Some(target.clone())
		);
		render(vec![egui::Event::Key {
			key: egui::Key::Enter,
			physical_key: None,
			pressed: false,
			repeat: false,
			modifiers: egui::Modifiers::NONE,
		}]);
	}
}
#[test]
fn bounded_formatting_and_inert_external_content() {
	let parsed = Formatted::parse(
		"**strong** *em* ~~gone~~ `code`\n> quote\n\n[site](https://example.com/a) ![alt](https://example.com/image) <script>inert</script>",
	);
	assert!(parsed.spans.iter().any(|(s, f)| s == "strong" && f.strong));
	assert!(parsed.spans.iter().any(|(s, f)| s == "em" && f.italic));
	assert!(parsed.spans.iter().any(|(s, f)| s == "gone" && f.strike));
	assert!(parsed.spans.iter().any(|(s, f)| s == "code" && f.code));
	assert_eq!(parsed.links, ["https://example.com/a"]);
	assert!(parsed.spans.iter().any(|(s, _)| s.contains("<script>")));
	for unsafe_url in [
		"javascript:alert(1)",
		"file:///tmp/test",
		"data:text/html,x",
		"https://owner:secret@example.com",
		"https://example.com\n",
		"https:\\example.com",
	] {
		assert!(external_url(unsafe_url).is_none());
	}
	assert_eq!(
		external_url("https://例え.jp"),
		Some("https://xn--r8jz45g.jp/".into())
	);
	let deep = Formatted::parse(&format!("{}text", "> ".repeat(100)));
	assert!(deep.limited && deep.links.is_empty());
	let huge = Formatted::parse(&"日本語".repeat(10_000));
	assert!(huge.limited && huge.bytes() < 16 * 1024);
	assert!(Formatted::parse("||**concealed**||").spoilers);
	assert_eq!(
		Formatted::parse("https://example.com/a, `https://example.com/private`").links,
		["https://example.com/a"]
	);
	let mut cache = FormatCache::default();
	for id in 0..500 {
		cache.get(Id(id), &format!("{id} {}", "日本語".repeat(2000)));
	}
	assert!(cache.entries.len() <= 512 && cache.bytes <= 1024 * 1024);
	assert!(cache.get(Id(499), "||changed||").spoilers);
	cache.retain(|_| false);
	assert!(cache.entries.is_empty() && cache.bytes == 0);
	for id in 0..500 {
		cache.get(Id(id), "short message");
	}
	assert_eq!(cache.entries.len(), 500);
	assert!(cache.bytes <= 1024 * 1024);
}

#[test]
fn a_code_block_is_unindented_only_when_asked() {
	let indented = "    fn main() {\n        println!(\"hello\");\n    }";
	let unindented = "fn main() {\n    println!(\"hello\");\n}";
	let block = CodeBlock {
		language: Some(crate::highlight::Language::Rust),
		tag: "rs".into(),
		code: indented.into(),
		display: None,
		segments: Vec::new(),
	};
	set_unindent(false);
	let with_off = extract_display(&block);
	assert_eq!(with_off, indented);
	set_unindent(true);
	let with_on = extract_display(&block);
	assert_eq!(with_on, unindented);
	set_unindent(false);
}

fn extract_display(block: &CodeBlock) -> String {
	let display = block.display.as_deref().unwrap_or(&block.code);
	if unindent() {
		let lines: Vec<&str> = display.lines().collect();
		if lines.len() > 1 {
			let min_indent = lines
				.iter()
				.filter(|l| !l.trim().is_empty())
				.map(|l| l.chars().take_while(|c| c.is_whitespace()).count())
				.min()
				.unwrap_or(0);
			if min_indent > 0 {
				return lines
					.iter()
					.map(|l| {
						if l.len() >= min_indent {
							&l[min_indent..]
						} else {
							l
						}
					})
					.collect::<Vec<_>>()
					.join("\n");
			}
		}
		display.to_owned()
	} else {
		display.to_owned()
	}
}

#[test]
fn mention_avatars_and_valid_user_respect_enabled_and_disabled_states() {
	let _guard = crate::vencord_mods::FLAG_LOCK.lock().unwrap();
	crate::timeline::set_mention_avatars(false);
	assert!(!crate::vencord_mods::should_show_mention_avatars(
		crate::timeline::mention_avatars().into(),
	));
	crate::timeline::set_mention_avatars(true);
	assert!(crate::vencord_mods::should_show_mention_avatars(
		crate::timeline::mention_avatars().into(),
	));
	crate::timeline::set_mention_avatars(false);

	crate::timeline::set_valid_user(false);
	assert_eq!(
		crate::vencord_mods::resolve_unknown_mention(
			42,
			Some("alice"),
			crate::timeline::valid_user().into(),
		),
		// Disabled keeps the label this client painted before the mod: the raw id.
		"@42"
	);
	crate::timeline::set_valid_user(true);
	assert_eq!(
		crate::vencord_mods::resolve_unknown_mention(
			42,
			Some("alice"),
			crate::timeline::valid_user().into(),
		),
		"@alice"
	);
	crate::timeline::set_valid_user(false);
}

#[test]
fn codeblock_language_and_gap_follow_the_preference() {
	let _guard = crate::vencord_mods::FLAG_LOCK.lock().unwrap();
	let block = CodeBlock {
		language: Some(crate::highlight::Language::Rust),
		tag: "rs".into(),
		code: "fn main() {}".into(),
		display: None,
		segments: Vec::new(),
	};

	// `shikiCodeblocks` normalizes the language label; disabled keeps the raw tag.
	set_shiki_codeblocks(false);
	assert!(!shiki_codeblocks());
	set_shiki_codeblocks(true);
	assert!(shiki_codeblocks());
	assert_eq!(
		crate::vencord_mods::normalize_codeblock_lang("rs", crate::vencord_mods::ModState::Enabled),
		Some("rust")
	);
	set_shiki_codeblocks(false);

	// `fixCodeblockGap` changes the frame margin, so the same code block paints a different
	// height when it is on. One context is reused for both readings: a second
	// `Context::default()` on the same thread re-enters the texture manager.
	let ctx = egui::Context::default();
	let rect = |fix: bool| {
		set_fix_codeblock_gap(fix);
		let mut painted = egui::Rect::NOTHING;
		// The measurements never reach a screen, so the texture deltas are dropped the way
		// egui asks: cleared first. Dropping them unapplied panics inside epaint.
		let mut output = ctx.run_ui(
			egui::RawInput {
				screen_rect: Some(egui::Rect::from_min_size(
					egui::Pos2::ZERO,
					egui::vec2(420.0, 240.0),
				)),
				..Default::default()
			},
			|ui| {
				let mut surface = crate::select::Surface::new(ui, "codeblock-gap-check");
				painted = Formatted::show_code_block(
					ui,
					&block,
					0,
					&mut surface,
					crate::design::MessageCardSurface::Opaque,
				);
			},
		);
		output.textures_delta.clear();
		painted.height()
	};
	let default_gap = rect(false);
	let fixed_gap = rect(true);
	assert!(default_gap > 0.0 && fixed_gap > 0.0);
	assert!(
		(default_gap - fixed_gap).abs() > 1.0,
		"the code block frame must change height when the gap preference changes"
	);
	set_fix_codeblock_gap(false);
}
