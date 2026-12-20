use super::*;

#[test]
fn resizing_call_stage_keeps_latest_message_at_the_composer() {
	let ctx = egui::Context::default();
	crate::design::apply(&ctx);
	let mut state = loading_unread_channel(false);
	state.freshness = model::Freshness::Fresh;
	state.history_pending = false;
	state.older_exhausted = true;
	state.channels[0].last_message = Some(Id(49));
	for id in 20..=49 {
		let mut message = text_message(id);
		message.content = format!("Synthetic resize message {id}");
		state.timeline.insert(message, false, false).unwrap();
	}
	let mut view = TimelineView::default();
	let frame = |view: &mut TimelineView, state: &mut State, stage_height| {
		let output = ctx.run_ui(
			egui::RawInput {
				screen_rect: Some(egui::Rect::from_min_size(
					egui::Pos2::ZERO,
					egui::vec2(900.0, 760.0),
				)),
				..Default::default()
			},
			|ui| {
				egui::Panel::top("synthetic-call-stage")
					.exact_size(stage_height)
					.show(ui, |_| {});
				view.show(
					ui,
					state,
					&mut None,
					&mut None,
					(
						&mut crate::avatars::Avatars::default(),
						&mut crate::profiles::ProfileSession::default(),
					),
					None,
				);
			},
		);
		let y = output.shapes.iter().find_map(|shape| match &shape.shape {
			egui::Shape::Text(text) if text.galley.job.text == "Synthetic resize message 49" => {
				Some(text.pos.y)
			}
			_ => None,
		});
		output.drop_without_applying_deltas();
		y
	};
	for _ in 0..12 {
		frame(&mut view, &mut state, 240.0);
	}
	let baseline = frame(&mut view, &mut state, 240.0).unwrap();
	for height in [280.0, 320.0, 360.0, 320.0, 280.0, 240.0] {
		let y = frame(&mut view, &mut state, height).unwrap();
		assert!(view.following);
		assert!(
			(y - baseline).abs() <= 1.0,
			"latest message moved during resize: stage={height}, {baseline} -> {y}"
		);
	}
}

#[test]
fn short_history_loads_older_only_after_explicit_upward_input() {
	let mut state = loading_unread_channel(false);
	state.freshness = model::Freshness::Fresh;
	state.history_pending = false;
	let current_id = ((1_788_998_580_000u64 - 1_420_070_400_000) << 22) | 1;
	let mut current = text_message(current_id);
	current.content = "Existing synthetic message".into();
	state.channels[0].last_message = Some(Id(current_id));
	let older_id = current_id - (86_400_000u64 << 22);
	state
		.apply_read_state(client_core::read_state::Event::Snapshot {
			entries: Some(vec![(Id(20), Some(Id(older_id)), 0)]),
			version: Some(2),
			partial: false,
		})
		.unwrap();
	state.timeline.insert(current, false, false).unwrap();
	assert!(state.can_load_older());
	let ctx = egui::Context::default();
	let mut view = TimelineView::default();
	for _ in 0..5 {
		banner_frame(&ctx, &mut view, &mut state, vec![], false);
		assert!(
			!view.load_older,
			"idle short history must not drain older pages"
		);
	}
	let initial = banner_frame(&ctx, &mut view, &mut state, vec![], false);
	let initial_y = initial
		.iter()
		.find(|(text, _)| text == "Existing synthetic message")
		.unwrap()
		.1
		.top();
	let wheel = |delta| {
		vec![
			egui::Event::PointerMoved(egui::pos2(400.0, 300.0)),
			egui::Event::MouseWheel {
				unit: egui::MouseWheelUnit::Point,
				phase: egui::TouchPhase::Move,
				source: egui::MouseWheelSource::Unknown,
				delta: egui::vec2(0.0, delta),
				modifiers: egui::Modifiers::NONE,
			},
		]
	};
	banner_frame(&ctx, &mut view, &mut state, wheel(-60.0), false);
	assert!(!view.load_older);
	banner_frame(&ctx, &mut view, &mut state, wheel(120.0), false);
	assert!(
		view.load_older,
		"upward scroll must reach history even when rows fit in one view"
	);
	assert!(!view.following);
	assert!(state.older_history().is_some());
	for _ in 0..3 {
		banner_frame(&ctx, &mut view, &mut state, vec![], false);
		assert!(
			!view.following && view.target_browsing,
			"waiting for a page preserves browsing intent"
		);
	}
	banner_frame(&ctx, &mut view, &mut state, wheel(120.0), false);
	assert!(
		!view.load_older,
		"pending history must suppress duplicate requests"
	);
	// End the gesture before the response so buffered wheel motion is not
	// mistaken for history restoration. The unread boundary also stays on
	// the existing message, rather than changing its row's chrome.
	banner_frame(
		&ctx,
		&mut view,
		&mut state,
		vec![egui::Event::MouseWheel {
			unit: egui::MouseWheelUnit::Point,
			phase: egui::TouchPhase::End,
			source: egui::MouseWheelSource::Unknown,
			delta: egui::Vec2::ZERO,
			modifiers: egui::Modifiers::NONE,
		}],
		false,
	);
	assert!(!view.following && view.target_browsing);
	let mut older = text_message(older_id);
	older.content = "Synthetic older text\n\n".repeat(40);
	state.apply(client_core::Envelope {
		generation: state.generation,
		event: client_core::Event::History {
			channel: Id(20),
			request: state.request,
			older: true,
			messages: vec![older],
		},
	});
	assert!(!state.history_pending);
	for _ in 0..4 {
		banner_frame(&ctx, &mut view, &mut state, vec![], false);
		assert!(
			!view.following && view.target_browsing,
			"an arriving older page must not jump to the live edge"
		);
	}
	let restored = banner_frame(&ctx, &mut view, &mut state, vec![], false);
	let restored_y = restored
		.iter()
		.find(|(text, _)| text == "Existing synthetic message")
		.unwrap()
		.1
		.top();
	assert!(
		(initial_y - restored_y).abs() <= 2.0,
		"older history preserves the message position: {initial_y} -> {restored_y}"
	);
	view.follow_latest(&state);
	assert!(
		view.following && !view.target_browsing,
		"explicit latest navigation still resumes following"
	);
}

#[cfg(target_os = "macos")]
#[test]
fn macos_control_click_opens_the_existing_message_menu() {
	let ctx = egui::Context::default();
	crate::design::apply(&ctx);
	let mut state = loading_unread_channel(false);
	state.freshness = model::Freshness::Fresh;
	state.history_pending = false;
	state
		.timeline
		.insert(text_message(20), false, false)
		.unwrap();
	let mut view = TimelineView::default();
	let mut labels = Vec::new();
	for _ in 0..5 {
		labels = banner_frame(&ctx, &mut view, &mut state, vec![], false);
	}
	let pos = labels
		.iter()
		.find(|(label, _)| label.contains("Synthetic text"))
		.expect("visible message")
		.1
		.center();
	for pressed in [true, false] {
		labels = banner_frame(
			&ctx,
			&mut view,
			&mut state,
			vec![
				egui::Event::PointerMoved(pos),
				egui::Event::PointerButton {
					pos,
					button: egui::PointerButton::Primary,
					pressed,
					modifiers: egui::Modifiers {
						ctrl: pressed,
						..Default::default()
					},
				},
			],
			false,
		);
	}
	for _ in 0..3 {
		labels = banner_frame(&ctx, &mut view, &mut state, vec![], false);
	}
	assert!(
		labels
			.iter()
			.any(|(label, _)| label == &crate::i18n::translate("message-menu-copy")),
		"Control-click must open the message menu: {labels:?}"
	);
	assert!(!view.reply_started && state.reply.is_none());
}

// Synthetic regressions: no transport or acknowledgement worker is running.
fn banner_frame(
	ctx: &egui::Context,
	view: &mut TimelineView,
	state: &mut State,
	events: Vec<egui::Event>,
	shift_widget_order: bool,
) -> Vec<(String, egui::Rect)> {
	banner_frame_bounds(ctx, view, state, events, shift_widget_order, false)
}

fn banner_frame_bounds(
	ctx: &egui::Context,
	view: &mut TimelineView,
	state: &mut State,
	events: Vec<egui::Event>,
	shift_widget_order: bool,
	actual_glyphs: bool,
) -> Vec<(String, egui::Rect)> {
	banner_frame_bounds_width(
		ctx,
		view,
		state,
		events,
		shift_widget_order,
		actual_glyphs,
		900.0,
	)
}

fn banner_frame_bounds_width(
	ctx: &egui::Context,
	view: &mut TimelineView,
	state: &mut State,
	events: Vec<egui::Event>,
	shift_widget_order: bool,
	actual_glyphs: bool,
	width: f32,
) -> Vec<(String, egui::Rect)> {
	fn collect(shape: &egui::Shape, labels: &mut Vec<(String, egui::Rect)>, actual_glyphs: bool) {
		match shape {
			egui::Shape::Text(text) => {
				let mut rect = text.galley.rect.translate(text.pos.to_vec2());
				if actual_glyphs {
					// Wrapped labels include the occupied author space in their galley
					// rectangle; inspect actual first-row glyphs for painted text positions.
					if let Some(row) = text.galley.rows.first()
						&& let Some(glyph) = row.glyphs.first()
					{
						rect.min.x = text.pos.x + row.pos.x + glyph.pos.x;
					}
				}
				labels.push((text.galley.job.text.clone(), rect));
			}
			egui::Shape::Vec(shapes) => {
				for shape in shapes {
					collect(shape, labels, actual_glyphs);
				}
			}
			_ => {}
		}
	}
	let output = ctx.run_ui(
		egui::RawInput {
			focused: true,
			events,
			screen_rect: Some(egui::Rect::from_min_size(
				egui::Pos2::ZERO,
				egui::vec2(width, 600.0),
			)),
			..Default::default()
		},
		|ui| {
			// A conditional sibling changes auto IDs without moving the bar.
			if shift_widget_order {
				ui.skip_ahead_auto_ids(1);
			}
			view.show(
				ui,
				state,
				&mut None,
				&mut None,
				(
					&mut crate::avatars::Avatars::default(),
					&mut crate::profiles::ProfileSession::default(),
				),
				None,
			);
		},
	);
	assert!(
		output
			.platform_output
			.commands
			.iter()
			.all(|command| matches!(command, egui::OutputCommand::TextSelectionSettled(_))),
		"{:?}",
		output.platform_output.commands
	);
	let mut labels = vec![];
	for shape in &output.shapes {
		collect(&shape.shape, &mut labels, actual_glyphs);
	}
	output.drop_without_applying_deltas();
	labels
}

fn loading_unread_channel(cached_reply: bool) -> State {
	let mut state = State {
		auth: client_core::auth::AuthState::Authenticated,
		gateway_connected: true,
		freshness: model::Freshness::Loading,
		history_pending: true,
		history_targeted: false,
		history_before: None,
		history_after: None,
		older_exhausted: false,
		selected: Some(Id(20)),
		channels: vec![model::Channel {
			id: Id(20),
			guild: None,
			parent_id: None,
			position: 0,
			name: "Synthetic unread conversation".into(),
			kind: 1,
			recipients: vec![],
			member_list_id: None,
			tags: None,
			message_count: None,
			icon: None,
			last_message: Some(Id(20)),
		}],
		..Default::default()
	};
	state
		.apply_read_state(client_core::read_state::Event::Snapshot {
			entries: Some(vec![(Id(20), Some(Id(10)), 0)]),
			version: Some(1),
			partial: false,
		})
		.unwrap();
	if cached_reply {
		let mut message = text_message(20);
		message.reply_to = Some(Id(9));
		message.reactions = Some(vec![model::Reaction {
			emoji: model::ReactionEmoji {
				id: None,
				name: Some("wave".into()),
			},
			count: 1,
			me: false,
			me_burst: false,
		}]);
		state.timeline.insert(message, false, false).unwrap();
	}
	state
}

#[test]
fn embed_lightbox_reuses_viewer_and_closes_when_source_is_hidden_or_changed() {
	for reason in [0, 1, 2] {
		let mut state = loading_unread_channel(false);
		state.freshness = model::Freshness::Fresh;
		state.history_pending = false;
		let mut message = text_message(20);
		let media = model::EmbedMedia {
			url: Some("https://cdn.discordapp.com/attachments/1/2/synthetic.png".into()),
			width: 100,
			height: 100,
			..Default::default()
		};
		message.embeds.push(model::Embed {
			kind: "image".into(),
			image: Some(media.clone()),
			description: (reason == 2).then(|| "||Synthetic spoiler||".into()),
			..Default::default()
		});
		message.attachments.push(model::Attachment {
			id: Id(10),
			filename: "Synthetic image.png".into(),
			description: None,
			content_type: Some("image/png".into()),
			size: 64,
			media: media.clone(),
			spoiler: false,
			duration_ms: None,
			waveform: vec![],
		});
		state
			.timeline
			.insert(message.clone(), false, false)
			.unwrap();
		let ctx = egui::Context::default();
		let mut view = TimelineView::default();
		for _ in 0..4 {
			banner_frame(&ctx, &mut view, &mut state, vec![], false);
		}
		if reason == 2 {
			view.download.view_embed(message.id, &media);
			banner_frame(&ctx, &mut view, &mut state, vec![], false);
			assert!(view.embed_viewing.is_none(), "unrevealed media never opens");
			view.revealed
				.insert(message.id, Revealed::new(&message, 0, true));
		}
		view.download.view_embed(message.id, &media);
		banner_frame(&ctx, &mut view, &mut state, vec![], false);
		assert!(view.embed_viewing.is_some());
		assert!(view.opening.is_none() && view.download.request.is_none());
		view.pending_viewer = Some((message.id, Id(10)));
		banner_frame(&ctx, &mut view, &mut state, vec![], false);
		assert!(
			view.embed_viewing.is_none() && view.viewing == Some((message.id, Id(10))),
			"an ordinary attachment replaces the embed viewer"
		);
		view.download.view_embed(message.id, &media);
		banner_frame(&ctx, &mut view, &mut state, vec![], false);
		assert!(
			view.embed_viewing.is_some() && view.viewing.is_none(),
			"an embed replaces the ordinary attachment viewer"
		);
		if reason == 1 {
			message.embeds_suppressed = true;
		} else {
			message.content.push_str(" edited");
		}
		state.timeline.insert(message.clone(), true, false).unwrap();
		banner_frame(&ctx, &mut view, &mut state, vec![], false);
		assert!(view.embed_viewing.is_none());
		if reason == 2 {
			view.download.view_embed(message.id, &media);
			banner_frame(&ctx, &mut view, &mut state, vec![], false);
			assert!(
				view.embed_viewing.is_none(),
				"editing invalidates previous spoiler permission"
			);
		} else if reason == 0 {
			view.download.view_embed(message.id, &media);
			banner_frame(&ctx, &mut view, &mut state, vec![], false);
			assert!(view.embed_viewing.is_some());
			let mut channel = state.channels[0].clone();
			channel.id = Id(21);
			state.channels.push(channel);
			state.selected = Some(Id(21));
			banner_frame(&ctx, &mut view, &mut state, vec![], false);
			assert!(
				view.embed_viewing.is_none(),
				"channel navigation resets the embed viewer"
			);
		}
	}
}

#[test]
fn compact_message_text_baselines_align() {
	fn collect(shape: &egui::Shape, labels: &mut Vec<(String, egui::Pos2)>) {
		match shape {
			egui::Shape::Text(text) => {
				if let Some(row) = text.galley.rows.first()
					&& let Some(glyph) = row.glyphs.first()
				{
					labels.push((
						text.galley.job.text.clone(),
						text.pos + row.pos.to_vec2() + glyph.pos.to_vec2(),
					));
				}
			}
			egui::Shape::Vec(shapes) => shapes.iter().for_each(|shape| collect(shape, labels)),
			_ => {}
		}
	}
	for size in [10.0, 15.0, 20.0] {
		for width in [440.0, 900.0] {
			let ctx = egui::Context::default();
			crate::fonts::install(&ctx);
			crate::design::apply(&ctx);
			ctx.all_styles_mut(|style| {
				style
					.text_styles
					.get_mut(&egui::TextStyle::Body)
					.unwrap()
					.size = size
			});
			let mut state = loading_unread_channel(false);
			state.freshness = model::Freshness::Fresh;
			state.history_pending = false;
			let mut message = text_message(20);
			message.author.name = "Received author".into();
			message.author.kind = model::AccountKind::VerifiedBot;
			message.content =
				"Received body with enough words to wrap in the narrow viewport".into();
			state.user = Some(model::User {
				name: "Pending author".into(),
				..message.author.clone()
			});
			state.timeline.insert(message, false, false).unwrap();
			let mut second = text_message(21);
			second.author.name = "Second author".into();
			second.content = "Second body".into();
			state.timeline.insert(second, false, false).unwrap();
			state.pending.push(client_core::Pending {
				channel: Id(20),
				nonce: "compact-baseline".into(),
				content: "Pending body".into(),
				attachments: vec![],
				sticker: None,
				delivery: model::Delivery::Sending,
				confirmed: None,
			});
			let mut view = TimelineView {
				compact_messages: true,
				..Default::default()
			};
			let mut labels = vec![];
			for _ in 0..6 {
				let output = ctx.run_ui(
					egui::RawInput {
						screen_rect: Some(egui::Rect::from_min_size(
							egui::Pos2::ZERO,
							egui::vec2(width, 600.0),
						)),
						..Default::default()
					},
					|ui| {
						view.show(
							ui,
							&mut state,
							&mut None,
							&mut None,
							(
								&mut crate::avatars::Avatars::default(),
								&mut crate::profiles::ProfileSession::default(),
							),
							None,
						);
					},
				);
				labels.clear();
				for shape in &output.shapes {
					collect(&shape.shape, &mut labels);
				}
				output.drop_without_applying_deltas();
			}
			for (author, body) in [
				("Received author", "Received body"),
				("Second author", "Second body"),
				("Pending author", "Pending body"),
			] {
				let author = labels.iter().find(|(text, _)| text == author).unwrap().1;
				let body = labels
					.iter()
					.find(|(text, _)| text.starts_with(body))
					.unwrap()
					.1;
				assert!(
					(author.y - body.y).abs() <= 1.0 && author.x < body.x,
					"author {author:?}, body {body:?}; font {size}, width {width}"
				);
			}
			let first = labels
				.iter()
				.find(|(text, _)| text == "Received author")
				.unwrap()
				.1;
			let second = labels
				.iter()
				.find(|(text, _)| text == "Second author")
				.unwrap()
				.1;
			let height = ctx.fonts_mut(|fonts| {
				fonts.row_height(&egui::FontId::new(15.5, crate::design::medium_family(&ctx)))
			});
			assert!(
				second.y - first.y >= height,
				"consecutive authors must not overlap: {first:?}, {second:?}"
			);
			let time = labels
				.iter()
				.find(|(text, _)| text.len() == 5 && text.as_bytes()[2] == b':')
				.unwrap()
				.1;
			let body = labels
				.iter()
				.find(|(text, _)| text.starts_with("Received body"))
				.unwrap()
				.1;
			assert!(
				(time.y - body.y).abs() <= 1.0,
				"time {time:?}, body {body:?}; font {size}"
			);
		}
	}
}

#[test]
fn compact_messages_place_authors_beside_every_body_and_reduce_row_height() {
	let mut heights = Vec::new();
	for compact in [false, true] {
		let ctx = egui::Context::default();
		crate::design::apply(&ctx);
		let mut state = loading_unread_channel(false);
		state.freshness = model::Freshness::Fresh;
		state.history_pending = false;
		for id in [20, 21] {
			let mut message = text_message(id);
			message.author.name = "Synthetic compact speaker".into();
			message.content = format!("Compact body {id}");
			state.timeline.insert(message, false, false).unwrap();
		}
		let mut view = TimelineView {
			compact_messages: compact,
			..Default::default()
		};
		for _ in 0..5 {
			banner_frame(&ctx, &mut view, &mut state, vec![], false);
		}
		let labels = banner_frame_bounds(&ctx, &mut view, &mut state, vec![], false, true);
		assert_eq!(
			view.compact_messages, compact,
			"channel initialization preserves density"
		);
		if compact {
			let names: Vec<_> = labels
				.iter()
				.filter(|(text, _)| text == "Synthetic compact speaker")
				.map(|(_, rect)| rect)
				.collect();
			assert_eq!(names.len(), 2, "every compact row retains its author");
			for id in [20, 21] {
				let (_, body) = labels
					.iter()
					.find(|(text, _)| text == &format!("Compact body {id}"))
					.unwrap();
				assert!(
					names
						.iter()
						.any(|name| (name.top() - body.top()).abs() < 4.0
							&& name.right() < body.left()),
					"authors {names:?}, body {body:?}"
				);
			}
		}
		heights.push(view.rows.iter().map(|(_, height)| height).sum::<f32>());
	}
	assert!(
		heights[1] < heights[0],
		"compact {heights:?} should use less vertical space"
	);
}

#[test]
fn compact_authors_remain_beside_leading_quote_and_code_blocks() {
	for (content, body, first_row) in [
		(
			"> Quoted compact body\n> Continued quote\n\nAfter quote",
			"Quoted compact body",
			"Quoted compact body",
		),
		(
			"```rust\nleading_code_body();\n```\nAfter code",
			"leading_code_body();",
			"Rust",
		),
		(
			"> ```rust\n> nested_code_body();\n> ```",
			"nested_code_body();",
			"Rust",
		),
	] {
		for width in [900.0, 440.0] {
			let ctx = egui::Context::default();
			crate::design::apply(&ctx);
			let mut state = loading_unread_channel(false);
			state.freshness = model::Freshness::Fresh;
			state.history_pending = false;
			let mut message = text_message(20);
			message.author.name = "LongSyntheticAuthorDisplayName".into();
			message.content = content.into();
			state.timeline.insert(message, false, false).unwrap();
			let mut view = TimelineView {
				compact_messages: true,
				..Default::default()
			};
			for _ in 0..5 {
				banner_frame_bounds_width(&ctx, &mut view, &mut state, vec![], false, true, width);
			}
			let labels =
				banner_frame_bounds_width(&ctx, &mut view, &mut state, vec![], false, true, width);
			let author = labels
				.iter()
				.find(|(text, _)| text == "LongSyntheticAuthorDisplayName")
				.unwrap()
				.1;
			let block = labels
				.iter()
				.find(|(text, _)| text.contains(body))
				.unwrap()
				.1;
			assert!(
				author.right() < block.left(),
				"author {author:?} must stay beside {block:?}: {content}"
			);
			assert!(author.width() <= 161.0, "bounded author: {author:?}");
			assert!(
				block.right() <= width + 1.0,
				"block fits narrow row: {block:?}, width {width}"
			);
			let first_row = labels
				.iter()
				.find(|(text, _)| text.contains(first_row))
				.unwrap()
				.1;
			assert!(
				(author.top() - first_row.top()).abs() < 32.0,
				"author {author:?} remains beside the first block row {first_row:?}: {content}"
			);
		}
	}
}

#[test]
fn unread_banner_is_visible_as_soon_as_an_unread_channel_is_joined() {
	let ctx = egui::Context::default();
	for cached_reply in [true, false] {
		let mut state = loading_unread_channel(cached_reply);
		let mut view = TimelineView::default();
		let labels = banner_frame(&ctx, &mut view, &mut state, vec![], false);
		assert!(
			labels.iter().any(|(text, _)| text == "Mark as read"),
			"cached reply {cached_reply} while history is still loading showed {labels:?}"
		);
		assert!(
			view.mark_read.is_none(),
			"the loading frame must not acknowledge the channel"
		);
	}
}

#[test]
fn complete_short_channels_never_flash_banners_but_tall_unread_content_is_preserved() {
	for (count, tall, latest) in [
		(0, false, 20),
		(1, false, 20),
		(1, false, 21),
		(1, true, 20),
	] {
		let mut state = test_support::demo_state();
		state.timeline.clear();
		state.selected = Some(Id(20));
		state.auth = client_core::auth::AuthState::Authenticated;
		state.gateway_connected = true;
		state.freshness = model::Freshness::Fresh;
		state.history_pending = false;
		state.history_targeted = false;
		state.history_before = None;
		state.history_after = None;
		state.older_exhausted = true;
		state.channels = vec![model::Channel {
			id: Id(20),
			guild: None,
			parent_id: None,
			position: 0,
			name: "Synthetic complete channel".into(),
			kind: 1,
			recipients: vec![],
			member_list_id: None,
			tags: None,
			message_count: None,
			icon: None,
			// Empty/short history can retain stale service latest metadata.
			last_message: Some(Id(latest)),
		}];
		state
			.apply_read_state(client_core::read_state::Event::Snapshot {
				entries: Some(vec![(Id(20), None, 0)]),
				version: None,
				partial: false,
			})
			.unwrap();
		if count == 1 {
			let mut message = text_message(20);
			if tall {
				message.content = "Synthetic tall unread row\n\n".repeat(250);
			}
			state.timeline.insert(message, false, false).unwrap();
		}
		let ctx = egui::Context::default();
		let mut view = TimelineView::default();
		for _ in 0..5 {
			let labels = banner_frame(&ctx, &mut view, &mut state, vec![], false);
			if tall {
				assert!(view.following && view.hold_read_ack && view.mark_read.is_none());
				assert!(
					view.scroll_offset > 400.0,
					"unread join opened at offset {}",
					view.scroll_offset
				);
				assert!(
					labels.iter().any(|(text, _)| text == "Mark as read"),
					"unread join at the bottom hid the banner: {labels:?}"
				);
				continue;
			}
			if count == 0 {
				for forbidden in [
					"Mark as read",
					"Viewing older messages",
					"Jump to unread",
					"New messages below",
					"Jump to present",
				] {
					assert!(
						!labels.iter().any(|(text, _)| text == forbidden),
						"{count} messages unexpectedly showed {forbidden}"
					);
				}
				assert!(!view.hold_read_ack && view.following);
			} else {
				assert!(
					labels.iter().any(|(text, _)| text == "Mark as read"),
					"unacked short join hid the banner: {labels:?}"
				);
				assert!(view.following && view.hold_read_ack && view.mark_read.is_none());
			}
		}
		assert_eq!(view.mark_read, (count == 0).then_some(Id(latest)));
		if tall {
			// Scrolling to the live edge of tall unread content acknowledges it and resolves
			// both banners, even when the service latest ID names a deleted message.
			state.channels[0].last_message = Some(Id(21));
			view.mark_read = None;
			view.anchor = Some((Id(20), f32::MAX));
			view.revision = u64::MAX;
			banner_frame(&ctx, &mut view, &mut state, vec![], false);
			let labels = banner_frame(
				&ctx,
				&mut view,
				&mut state,
				vec![
					egui::Event::PointerMoved(egui::pos2(450.0, 300.0)),
					egui::Event::MouseWheel {
						unit: egui::MouseWheelUnit::Point,
						delta: egui::vec2(0.0, -600.0),
						modifiers: egui::Modifiers::NONE,
						phase: egui::TouchPhase::Move,
						source: egui::MouseWheelSource::Unknown,
					},
				],
				false,
			);
			assert!(view.following && !view.target_browsing);
			assert_eq!(view.mark_read.take(), Some(Id(21)));
			for forbidden in [
				"Mark as read",
				"Next messages",
				"New messages below",
				"Jump to present",
			] {
				assert!(
					!labels.iter().any(|(text, _)| text == forbidden),
					"tall stale channel still showed {forbidden}"
				);
			}
		}
		if count == 1 && !tall {
			// A short channel never scrolls, so the banner offers to acknowledge it directly.
			let labels = banner_frame(&ctx, &mut view, &mut state, vec![], false);
			let pos = labels
				.iter()
				.find(|(text, _)| text == "Mark as read")
				.map(|(_, rect)| rect.center())
				.expect("the unread banner offers Mark as read");
			for pressed in [true, false] {
				banner_frame(
					&ctx,
					&mut view,
					&mut state,
					vec![
						egui::Event::PointerMoved(pos),
						egui::Event::PointerButton {
							pos,
							button: egui::PointerButton::Primary,
							pressed,
							modifiers: egui::Modifiers::NONE,
						},
					],
					false,
				);
			}
			assert_eq!(view.mark_channel_read.take(), Some(Id(20)));
			let labels = banner_frame(&ctx, &mut view, &mut state, vec![], false);
			assert!(
				!labels.iter().any(|(text, _)| text == "Mark as read"),
				"Mark as read left the banner up: {labels:?}"
			);
		}
		if count == 1 && !tall && latest == 20 {
			// A read snapshot arriving after a local reply jump must not resume reading.
			state.read_state.reset();
			let mut view = TimelineView::default();
			state.search_target = Some(Id(20));
			banner_frame(&ctx, &mut view, &mut state, vec![], false);
			state
				.apply_read_state(client_core::read_state::Event::Snapshot {
					entries: Some(vec![(Id(20), None, 0)]),
					version: None,
					partial: false,
				})
				.unwrap();
			banner_frame(&ctx, &mut view, &mut state, vec![], false);
			assert!(view.target_browsing && view.mark_read.is_none());
		}
	}
}

#[test]
fn downward_wheel_at_pinned_target_loads_next_page() {
	let mut state = test_support::demo_state();
	state.timeline.clear();
	state.selected = Some(Id(20));
	state.freshness = model::Freshness::Fresh;
	state.history_pending = false;
	state.history_targeted = true;
	state.history_before = Some(Id(51));
	state
		.channels
		.iter_mut()
		.find(|channel| channel.id == Id(20))
		.unwrap()
		.last_message = Some(Id(100));
	for id in 1..=50 {
		state
			.timeline
			.insert(text_message(id), false, false)
			.unwrap();
	}
	state.search_target = Some(Id(50));
	state.revision += 1;
	assert!(state.can_load_newer());

	let ctx = egui::Context::default();
	crate::design::apply(&ctx);
	let mut view = TimelineView::default();
	for _ in 0..80 {
		banner_frame(&ctx, &mut view, &mut state, vec![], false);
		if view.reveal_scroll.is_none() && view.highlighted.is_some() {
			break;
		}
	}
	assert!(!view.at_current_latest);

	banner_frame(
		&ctx,
		&mut view,
		&mut state,
		vec![
			egui::Event::PointerMoved(egui::pos2(450.0, 300.0)),
			egui::Event::MouseWheel {
				unit: egui::MouseWheelUnit::Point,
				delta: egui::vec2(0.0, -600.0),
				modifiers: egui::Modifiers::NONE,
				phase: egui::TouchPhase::Move,
				source: egui::MouseWheelSource::Unknown,
			},
		],
		false,
	);

	assert!(view.load_newer);
	assert!(view.target_browsing);
}

#[test]
fn browsing_banner_waits_several_screens_and_click_survives_widget_order_changes() {
	let ctx = egui::Context::default();
	let mut state = test_support::demo_state();
	state.read_state.reset();
	state.timeline.clear();
	state.selected = Some(Id(20));
	state.history_targeted = false;
	state.history_before = None;
	state.history_after = None;
	for id in 1..=200 {
		state
			.timeline
			.insert(text_message(id), false, false)
			.unwrap();
	}
	state.revision += 1;
	let mut view = TimelineView::default();
	for _ in 0..5 {
		banner_frame(&ctx, &mut view, &mut state, vec![], false);
	}
	// Several screens of scrollback pass before the control appears at all.
	for (distance, expected) in [(1_200.0, false), (3_000.0, false), (4_200.0, true)] {
		for _ in 0..5 {
			let offset = view.rows.iter().map(|(_, height)| height).sum::<f32>() - 600.0 - distance;
			let (index, _, top) = visible_range(&view.rows, offset, offset);
			view.following = false;
			view.jump = false;
			view.anchor = Some((view.rows[index].0, offset - top));
			view.revision = u64::MAX;
			banner_frame(&ctx, &mut view, &mut state, vec![], false);
		}
		assert_eq!(view.present_control.is_some(), expected);
	}
	banner_frame(&ctx, &mut view, &mut state, vec![], false);
	let pos = view.present_control.unwrap().center();
	for pressed in [true, false] {
		banner_frame(
			&ctx,
			&mut view,
			&mut state,
			vec![
				egui::Event::PointerMoved(pos),
				egui::Event::PointerButton {
					pos,
					button: egui::PointerButton::Primary,
					pressed,
					modifiers: egui::Modifiers::NONE,
				},
			],
			!pressed,
		);
	}
	assert!(
		view.present_scroll.is_some(),
		"Jump to present lost its click when sibling widget IDs changed"
	);
	// The glide back to the live edge resumes following without a teleport.
	for _ in 0..30 {
		banner_frame(&ctx, &mut view, &mut state, vec![], false);
	}
	assert!(view.present_scroll.is_none() && view.following);
}
#[test]
fn pending_rows_share_scroll_and_only_measure_near_viewport() {
	let ctx = egui::Context::default();
	let mut state = State {
		demo: true,
		selected: Some(Id(20)),
		..Default::default()
	};
	state.pending = (0..64)
		.map(|i| client_core::Pending {
			sticker: None,
			channel: Id(20),
			nonce: i.to_string(),
			content: format!("Pending message {i}"),
			attachments: vec![],
			delivery: model::Delivery::Sending,
			confirmed: None,
		})
		.collect();
	let mut view = TimelineView {
		channel: state.selected,
		..Default::default()
	};
	let render = |view: &mut TimelineView, state: &mut State| {
		ctx.run_ui(
			egui::RawInput {
				screen_rect: Some(egui::Rect::from_min_size(
					egui::Pos2::ZERO,
					egui::vec2(400.0, 300.0),
				)),
				..Default::default()
			},
			|ui| {
				view.show(
					ui,
					state,
					&mut None,
					&mut None,
					(
						&mut crate::avatars::Avatars::default(),
						&mut crate::profiles::ProfileSession::default(),
					),
					None,
				);
			},
		)
		.drop_without_applying_deltas();
	};
	for _ in 0..3 {
		render(&mut view, &mut state);
	}
	assert_ne!(view.pending_heights["0"], 100.0);
	let measured_at_top: Vec<_> = view
		.pending_heights
		.iter()
		.filter(|(_, height)| **height != 100.0)
		.map(|(nonce, _)| nonce.parse::<usize>().unwrap())
		.collect();
	let mut top = 0.0;
	for index in 0..64 {
		if measured_at_top.contains(&index) {
			assert!(
				top <= 300.0 + 100.0,
				"only rows near the viewport should be measured"
			);
		}
		top += view.pending_heights[&index.to_string()];
	}
	assert_eq!(view.pending_heights["63"], 100.0);
	view.follow_latest(&state);
	for _ in 0..5 {
		render(&mut view, &mut state);
	}
	assert_ne!(view.pending_heights["63"], 100.0);
	assert!(view.following);
	let mut bottom = 0.0;
	for index in (0..64).rev() {
		let height = view.pending_heights[&index.to_string()];
		if height != 100.0 && !measured_at_top.contains(&index) {
			assert!(
				bottom <= 300.0 + 100.0,
				"jumping should only measure rows near the bottom viewport"
			);
		}
		bottom += height;
	}
	assert_eq!(view.pending_heights["32"], 100.0);
	state.pending.clear();
	render(&mut view, &mut state);
	assert!(view.pending_heights.is_empty());
}

fn text_message(id: u64) -> Message {
	Message {
		poll: None,
		sticker_items: vec![],
		id: Id(id),
		channel: Id(20),
		author: model::User {
			id: Id(2),
			name: "Robin".into(),
			avatar: None,
			webhook: false,
			kind: Default::default(),
			discriminator: 0,
			primary_guild: None,
		},
		content: "Synthetic text with enough words to wrap in a narrow viewport.".into(),
		edited: false,
		edited_at: None,
		revision: 0,
		nonce: None,
		reply_to: None,
		kind: 0,
		reply_deleted: false,
		interaction: None,
		forwarded: false,
		unsupported: false,
		extra_content: Default::default(),
		components: vec![],
		application_id: None,
		ephemeral: false,
		flags: 0,
		embeds: vec![],
		attachments: vec![],
		author_nick: None,
		author_roles: vec![],
		mention_roles: vec![],
		mention_everyone: false,
		suppress_notifications: false,
		mentions: vec![],
		reactions: Some(vec![]),
		embeds_suppressed: false,
	}
}

#[test]
fn forwarded_audio_keeps_sender_label_and_player_in_narrow_and_wide_rows() {
	fn text(shape: &egui::Shape, out: &mut Vec<String>) {
		match shape {
			egui::Shape::Text(t) => out.push(t.galley.job.text.clone()),
			egui::Shape::Vec(shapes) => {
				for shape in shapes {
					text(shape, out);
				}
			}
			_ => {}
		}
	}
	for width in [320.0, 960.0] {
		let ctx = egui::Context::default();
		let mut state = State {
			selected: Some(Id(20)),
			demo: true,
			..Default::default()
		};
		let mut message = text_message(1);
		let key = layout_key(&message);
		message.forwarded = true;
		assert_ne!(key, layout_key(&message));
		message.content = "Forwarded caption".into();
		message.attachments = vec![model::Attachment {
			id: Id(3),
			filename: "Synthetic.mp3".into(),
			size: 4_000_000,
			description: None,
			content_type: Some("audio/mpeg".into()),
			spoiler: false,
			duration_ms: Some(168_000),
			waveform: vec![],
			media: model::EmbedMedia {
				url: Some("https://cdn.discordapp.com/attachments/20/3/synthetic.mp3".into()),
				..Default::default()
			},
		}];
		state.timeline.insert(message, false, false).unwrap();
		let mut view = TimelineView::default();
		let mut avatars = crate::avatars::Avatars::default();
		let mut painted = vec![];
		for _ in 0..4 {
			painted.clear();
			let output = ctx.run_ui(
				egui::RawInput {
					screen_rect: Some(egui::Rect::from_min_size(
						egui::Pos2::ZERO,
						egui::vec2(width, 700.0),
					)),
					..Default::default()
				},
				|ui| {
					view.show(
						ui,
						&mut state,
						&mut None,
						&mut None,
						(
							&mut avatars,
							&mut crate::profiles::ProfileSession::default(),
						),
						None,
					);
					assert!(
						ui.min_rect().width() <= width,
						"row width {} exceeds {width}",
						ui.min_rect().width()
					);
				},
			);
			for shape in &output.shapes {
				text(&shape.shape, &mut painted);
			}
			output.drop_without_applying_deltas();
		}
		for label in [
			"Robin",
			"\u{21aa} Forwarded",
			"Forwarded caption",
			"Synthetic.mp3",
		] {
			assert!(
				painted.iter().any(|text| text == label),
				"missing {label}: {painted:?}"
			);
		}
		assert!(
			!painted
				.iter()
				.any(|text| text.contains("Unsupported message"))
		);
	}
}
#[test]
fn message_menu_allows_authorized_delete_without_exposing_other_authors_edit() {
	fn collect(shape: &egui::Shape, labels: &mut Vec<(String, egui::Rect)>) {
		match shape {
			egui::Shape::Text(text) => {
				labels.push((text.galley.job.text.clone(), text.visual_bounding_rect()))
			}
			egui::Shape::Vec(shapes) => {
				for shape in shapes {
					collect(shape, labels);
				}
			}
			_ => {}
		}
	}
	for (own, can_delete) in [(false, true), (false, false), (true, false)] {
		let ctx = egui::Context::default();
		let message = text_message(1);
		let mut thread_request = None;
		let mut editing = None;
		let mut edit_started = false;
		let mut deleting = None;
		let mut reply = None;
		let mut frame = |events: Vec<egui::Event>| {
			let output = ctx.run_ui(
				egui::RawInput {
					focused: true,
					events,
					screen_rect: Some(egui::Rect::from_min_size(
						egui::Pos2::ZERO,
						egui::vec2(320.0, 400.0),
					)),
					..Default::default()
				},
				|ui| {
					let menu = action_button(ui, crate::icons::Icon::More, "More");
					message_actions_with(
						egui::Popup::menu(&menu),
						(&message, None, &[], &mut None),
						(own, true, true, can_delete),
						(None, None, &mut reply),
						(&mut editing, &mut edit_started),
						&mut deleting,
						(false, false, &mut None),
						(own, &mut thread_request),
						(false, &mut None),
						None,
						(false, &mut None),
						false,
						None,
					)
				},
			);
			assert!(
				output
					.platform_output
					.commands
					.iter()
					.all(|command| matches!(command, egui::OutputCommand::TextSelectionSettled(_)))
			);
			let mut labels = vec![];
			for shape in &output.shapes {
				collect(&shape.shape, &mut labels);
			}
			output.drop_without_applying_deltas();
			labels
		};
		for _ in 0..2 {
			frame(vec![]);
		}
		// The real More button is keyboard reachable and opens the native egui menu.
		for key in [egui::Key::Tab, egui::Key::Enter] {
			frame(vec![egui::Event::Key {
				key,
				physical_key: None,
				pressed: true,
				repeat: false,
				modifiers: egui::Modifiers::NONE,
			}]);
		}
		frame(vec![]);
		// One more settle frame: the menu paints on the frame after the click registers.
		let _settled = frame(vec![]);
		let labels = frame(vec![]);
		assert!(
			labels.iter().any(|(label, _)| label == "Copy message"),
			"message menu labels: {labels:?}"
		);
		assert_eq!(
			labels
				.iter()
				.any(|(label, _)| label.starts_with("Create Thread")),
			own,
			"Create Thread appears only where a thread may be started"
		);
		assert_eq!(labels.iter().any(|(label, _)| label == "Edit message"), own);
		let delete = labels
			.iter()
			.find(|(label, _)| label.starts_with("Delete message"));
		assert_eq!(delete.is_some(), own || can_delete);
		let action = if own {
			labels.iter().find(|(label, _)| label == "Edit message")
		} else {
			delete
		};
		if let Some((_, rect)) = action {
			let pos = rect.center();
			for pressed in [true, false] {
				frame(vec![
					egui::Event::PointerMoved(pos),
					egui::Event::PointerButton {
						pos,
						button: egui::PointerButton::Primary,
						pressed,
						modifiers: egui::Modifiers::NONE,
					},
				]);
			}
		}
		assert!(reply.is_none());
		assert_eq!(
			deleting,
			(!own && can_delete).then_some((message.channel, message.id))
		);
		if own {
			assert_eq!(
				editing,
				Some((message.channel, message.id, message.content.clone()))
			);
			assert!(edit_started);
		} else {
			assert!(editing.is_none() && !edit_started);
		}
	}
}

#[test]
fn inline_reveals_are_independent_of_media_and_reset_on_edit_and_navigation() {
	// Painted text, plus each concealed text spoiler block recorded as "Reveal spoiler".
	fn collect(shape: &egui::Shape, block: egui::Color32, labels: &mut Vec<(String, egui::Rect)>) {
		match shape {
			egui::Shape::Text(text) => {
				labels.push((text.galley.job.text.clone(), text.visual_bounding_rect()))
			}
			egui::Shape::Rect(rect)
				if rect.fill == block
					&& rect.corner_radius == crate::channel_pill::RADIUS.into() =>
			{
				labels.push(("Reveal spoiler".into(), rect.rect));
			}
			egui::Shape::Vec(shapes) => {
				for shape in shapes {
					collect(shape, block, labels);
				}
			}
			_ => {}
		}
	}
	for width in [260.0, 800.0] {
		let ctx = egui::Context::default();
		ctx.set_visuals(if width < 300.0 {
			egui::Visuals::light()
		} else {
			egui::Visuals::dark()
		});
		let mut message = text_message(1);
		message.content =
			"Public before ||secret one|| middle ||secret two|| after `||code literal||`".into();
		message.embeds = vec![model::Embed {
			title: Some("Visible card".into()),
			..Default::default()
		}];
		let mut state = State {
			demo: true,
			selected: Some(message.channel),
			..Default::default()
		};
		state
			.timeline
			.insert(message.clone(), false, false)
			.unwrap();
		let mut view = TimelineView::default();
		let mut images = crate::avatars::Avatars::default();
		let mut render = |view: &mut TimelineView, state: &mut State, events| {
			let mut block = egui::Color32::TRANSPARENT;
			let output = ctx.run_ui(
				egui::RawInput {
					focused: true,
					events,
					screen_rect: Some(egui::Rect::from_min_size(
						egui::Pos2::ZERO,
						egui::vec2(width, 700.0),
					)),
					..Default::default()
				},
				|ui| {
					block = crate::design::palette(ui).muted.gamma_multiply(0.55);
					view.show(
						ui,
						state,
						&mut None,
						&mut None,
						(&mut images, &mut crate::profiles::ProfileSession::default()),
						None,
					)
				},
			);
			assert!(
				output
					.platform_output
					.commands
					.iter()
					.all(|command| matches!(command, egui::OutputCommand::TextSelectionSettled(_)))
			);
			let mut labels = vec![];
			for shape in &output.shapes {
				collect(&shape.shape, block, &mut labels);
			}
			output.drop_without_applying_deltas();
			assert!(view.opening.is_none() && view.channel_reference.is_none());
			labels
		};
		for _ in 0..3 {
			render(&mut view, &mut state, vec![]);
		}
		let labels = render(&mut view, &mut state, vec![]);
		let visible: String = labels.iter().map(|(text, _)| text.as_str()).collect();
		assert!(visible.contains("Public before") && visible.contains("Visible card"));
		assert!(visible.contains("||code literal||"));
		assert!(!visible.contains("secret one") && !visible.contains("secret two"));
		assert_eq!(
			labels
				.iter()
				.filter(|(text, _)| text == "Reveal spoiler")
				.count(),
			2
		);
		let click = |label: &str, labels: &[(String, egui::Rect)]| {
			let pos = labels
				.iter()
				.find(|(text, _)| text == label)
				.unwrap()
				.1
				.center();
			[true, false].map(|pressed| {
				vec![
					egui::Event::PointerMoved(pos),
					egui::Event::PointerButton {
						pos,
						button: egui::PointerButton::Primary,
						pressed,
						modifiers: egui::Modifiers::NONE,
					},
				]
			})
		};
		for events in click("Reveal spoiler", &labels) {
			render(&mut view, &mut state, events);
		}
		let labels = render(&mut view, &mut state, vec![]);
		let visible: String = labels.iter().map(|(text, _)| text.as_str()).collect();
		assert!(visible.contains("secret one") && !visible.contains("secret two"));
		assert_eq!(view.revealed[&message.id].text, 1);
		assert!(!view.revealed[&message.id].media);
		// Like Discord, there is no re-hide control; start the next case concealed.
		view.revealed.clear();
		render(&mut view, &mut state, vec![]);

		// A text reveal cannot grant access to a separately concealed card.
		message.embeds[0].title = Some("||hidden card||".into());
		state.timeline.insert(message.clone(), true, false).unwrap();
		state.revision += 1;
		let labels = render(&mut view, &mut state, vec![]);
		for events in click("Reveal spoiler", &labels) {
			render(&mut view, &mut state, events);
		}
		let labels = render(&mut view, &mut state, vec![]);
		assert!(
			labels
				.iter()
				.any(|(text, _)| text == "Reveal spoiler media")
		);
		assert!(!labels.iter().any(|(text, _)| text.contains("hidden card")));
		for events in click("Reveal spoiler media", &labels) {
			render(&mut view, &mut state, events);
		}
		let labels = render(&mut view, &mut state, vec![]);
		assert!(labels.iter().any(|(text, _)| text.contains("hidden card")));
		assert!(view.revealed[&message.id].media);

		message.content = "Public changed ||new secret||".into();
		state.timeline.insert(message.clone(), true, false).unwrap();
		state.revision += 1;
		let labels = render(&mut view, &mut state, vec![]);
		assert!(
			!labels
				.iter()
				.any(|(text, _)| text.contains("new secret") || text.contains("hidden card"))
		);
		assert!(view.revealed.is_empty());
		let current = labels
			.iter()
			.rfind(|(text, _)| text == "Reveal spoiler")
			.unwrap()
			.1
			.center();
		for pressed in [true, false] {
			render(
				&mut view,
				&mut state,
				vec![
					egui::Event::PointerMoved(current),
					egui::Event::PointerButton {
						pos: current,
						button: egui::PointerButton::Primary,
						pressed,
						modifiers: egui::Modifiers::NONE,
					},
				],
			);
		}
		let labels = render(&mut view, &mut state, vec![]);
		let visible: String = labels.iter().map(|(text, _)| text.as_str()).collect();
		assert!(visible.contains("new secret"));
		assert_eq!(view.revealed[&message.id].text, 1);
		state.selected = Some(Id(30));
		render(&mut view, &mut state, vec![]);
		assert!(view.revealed.is_empty());
	}
}
#[test]
fn thread_starter_renders_above_replies_once_history_is_exhausted() {
	fn text(shape: &egui::Shape, out: &mut Vec<String>) {
		match shape {
			egui::Shape::Text(t) => out.push(t.galley.job.text.clone()),
			egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| text(s, out)),
			_ => {}
		}
	}
	let ctx = egui::Context::default();
	crate::design::apply(&ctx);
	let mut state = test_support::chat_demo_state();
	state
		.permissions
		.replace(test_support::permission_snapshot(&state))
		.unwrap();
	let (thread, parent) = state
		.channels
		.iter()
		.find(|c| {
			matches!(c.kind, 10..=12)
				&& c.parent_id
					.and_then(|id| state.channel(id))
					.is_some_and(|p| matches!(p.kind, 0 | 5))
		})
		.map(|c| (c.id, c.parent_id.unwrap()))
		.expect("fixture thread under a text channel");
	state.select(thread);
	for id in [thread.0 + 10, thread.0 + 20] {
		state
			.timeline
			.insert(test_support::message(id, thread), false, false)
			.unwrap();
	}
	state.history_pending = false;
	state.freshness = model::Freshness::Fresh;
	state.older_exhausted = true;
	let Some(client_core::Command::ThreadStarter { request, .. }) = state.request_thread_starter()
	else {
		panic!("thread requests its starter");
	};
	let mut starter = test_support::message(thread.0, parent);
	starter.content = "The message that started it all".into();
	state.apply(client_core::Envelope {
		generation: state.generation,
		event: client_core::Event::ThreadStarter {
			thread,
			request,
			result: Ok(starter),
		},
	});
	let mut view = TimelineView::default();
	let mut avatars = crate::avatars::Avatars::default();
	let mut painted = vec![];
	for _ in 0..4 {
		painted.clear();
		let output = ctx.run_ui(
			egui::RawInput {
				screen_rect: Some(egui::Rect::from_min_size(
					egui::Pos2::ZERO,
					egui::vec2(900.0, 1400.0),
				)),
				..Default::default()
			},
			|ui| {
				view.show(
					ui,
					&mut state,
					&mut None,
					&mut None,
					(
						&mut avatars,
						&mut crate::profiles::ProfileSession::default(),
					),
					None,
				);
			},
		);
		for shape in &output.shapes {
			text(&shape.shape, &mut painted);
		}
		output.drop_without_applying_deltas();
	}
	assert_eq!(view.rows.first().map(|(id, _)| *id), Some(thread));
	for label in [
		"The message that started it all",
		"Thread started from this message",
	] {
		assert!(
			painted.iter().any(|t| t == label),
			"missing {label}: {painted:?}"
		);
	}
}
#[test]
fn system_events_render_wrap_and_keep_unknown_fallbacks() {
	fn text(shape: &egui::Shape, out: &mut Vec<String>) {
		match shape {
			egui::Shape::Text(t) => out.push(t.galley.job.text.clone()),
			egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| text(s, out)),
			_ => {}
		}
	}
	for (width, dark) in [(900.0, true), (280.0, false)] {
		let ctx = egui::Context::default();
		crate::design::apply(&ctx);
		ctx.set_visuals(if dark {
			egui::Visuals::dark()
		} else {
			egui::Visuals::light()
		});
		let mut state = State {
			selected: Some(Id(20)),
			demo: true,
			..Default::default()
		};
		for (id, kind, content) in [
			(1, 7, ""),
			(2, 4, "new channel name"),
			(3, 222, ""),
			(4, 67, ""),
			(5, 59, ""),
			(6, 65, ""),
			(7, 30, ""),
			(8, 55, ""),
			(9, 58, ""),
			(10, 60, ""),
			(11, 61, ""),
			(12, 62, ""),
		] {
			let mut message = text_message(id);
			let old_key = layout_key(&message);
			message.kind = kind;
			assert_ne!(old_key, layout_key(&message));
			message.unsupported = true;
			message.content = content.into();
			assert!(!grouped(Some(&message), &message, None));
			state.timeline.insert(message, false, false).unwrap();
		}
		let mut view = TimelineView::default();
		let mut avatars = crate::avatars::Avatars::default();
		let mut painted = vec![];
		for _ in 0..5 {
			painted.clear();
			let output = ctx.run_ui(
				egui::RawInput {
					screen_rect: Some(egui::Rect::from_min_size(
						egui::Pos2::ZERO,
						egui::vec2(width, 2000.0),
					)),
					..Default::default()
				},
				|ui| {
					view.show(
						ui,
						&mut state,
						&mut None,
						&mut None,
						(
							&mut avatars,
							&mut crate::profiles::ProfileSession::default(),
						),
						None,
					);
					assert!(ui.min_rect().width() <= width, "system rows overflow");
					let colors = crate::design::palette(ui);
					assert_eq!(
						system_icon(67, &colors),
						(crate::icons::Icon::Check, colors.positive)
					);
				},
			);
			for shape in &output.shapes {
				text(&shape.shape, &mut painted);
			}
			output.drop_without_applying_deltas();
		}
		// System rows paint the sentence as styled runs with the member name strong.
		assert!(painted.iter().any(|s| s == "Welcome, "));
		assert!(painted.iter().any(|s| s == "! Joined the server."));
		assert!(painted.iter().any(|s| s == " changed the channel name"));
		assert!(painted.iter().any(|s| s == "new channel name"));
		for description in [
			" accepted your friend request.",
			" timed out ",
			" started a voice hangout.",
			" requested to speak.",
			" upgraded the stream to HD.",
			" deleted a reported message.",
			" kicked ",
			" banned ",
			" resolved a report.",
		] {
			assert!(
				painted.iter().any(|s| s == description),
				"missing {description}"
			);
		}
		// One name per system row; only the unknown type paints an author header.
		assert_eq!(painted.iter().filter(|s| *s == "Robin").count(), 12);
		assert_eq!(
			painted
				.iter()
				.filter(|s| s.contains("Preview unavailable"))
				.count(),
			1
		);
		assert!(
			painted
				.iter()
				.any(|s| s.contains("Unsupported message type 222"))
		);
	}
}
#[test]
fn grouping_respects_dates_replies_unread_and_five_minute_gaps() {
	let mut first = text_message(1);
	let mut next = text_message((60_000 << 22) | 1);
	assert_eq!(timestamp(first.id).date().to_string(), "2015-01-01");
	assert!(grouped(Some(&first), &next, None));
	let original_key = layout_key(&next);
	next.author.kind = model::AccountKind::Bot;
	assert!(!grouped(Some(&first), &next, None));
	assert_ne!(original_key, layout_key(&next));
	next.author.kind = model::AccountKind::Human;
	next.edited = true;
	assert!(grouped(Some(&first), &next, None));
	next.edited = false;
	assert!(!grouped(Some(&first), &next, Some(next.id)));
	let idle = State::default();
	assert_ne!(
		row_key(&next, Some(&first), None, &idle),
		row_key(&next, None, None, &idle)
	);
	next.reply_to = Some(first.id);
	assert!(!grouped(Some(&first), &next, None));
	next.reply_to = None;
	next.id = Id(300_000 << 22);
	assert!(!grouped(Some(&first), &next, None));
	first.id = Id(86_340_000 << 22);
	next.id = Id(86_400_000 << 22);
	assert!(!grouped(Some(&first), &next, None));
	assert_eq!(timestamp(Id(u64::MAX)).year(), 2154);
}
#[test]
fn account_badges_render_in_chat_without_grouping_different_author_kinds() {
	let ctx = egui::Context::default();
	crate::design::apply(&ctx);
	let mut state = State {
		demo: true,
		selected: Some(Id(20)),
		..Default::default()
	};
	for (index, kind, webhook) in [
		(1, model::AccountKind::Bot, false),
		(2, model::AccountKind::App, true),
		(3, model::AccountKind::Human, true),
	] {
		let mut message = text_message(index);
		message.author.kind = kind;
		message.author.webhook = webhook;
		state.timeline.insert(message, false, false).unwrap();
	}
	let mut view = TimelineView::default();
	let mut avatars = crate::avatars::Avatars::default();
	for _ in 0..4 {
		ctx.run_ui(Default::default(), |ui| {
			view.show(
				ui,
				&mut state,
				&mut None,
				&mut None,
				(
					&mut avatars,
					&mut crate::profiles::ProfileSession::default(),
				),
				None,
			);
		})
		.drop_without_applying_deltas();
	}
	let output = ctx.run_ui(Default::default(), |ui| {
		view.show(
			ui,
			&mut state,
			&mut None,
			&mut None,
			(
				&mut avatars,
				&mut crate::profiles::ProfileSession::default(),
			),
			None,
		);
	});
	for expected in ["BOT", "APP", "WEBHOOK"] {
		assert!(
			output
				.shapes
				.iter()
				.any(|s| matches!(&s.shape, egui::Shape::Text(t) if t.galley.job.text == expected)),
			"Missing {expected}"
		);
	}
	output.drop_without_applying_deltas();
}
#[test]
fn short_continuations_use_one_line_and_keep_internal_breaks() {
	for (width, dark) in [(900.0, true), (360.0, false)] {
		let ctx = egui::Context::default();
		crate::design::apply(&ctx);
		ctx.set_theme(if dark {
			egui::Theme::Dark
		} else {
			egui::Theme::Light
		});
		let mut state = test_support::demo_state();
		state.timeline.clear();
		state.read_state.reset();
		for (id, content) in [(1, "First"), (2, "Next"), (3, "One\nTwo")] {
			let mut message = text_message(id);
			message.content = content.into();
			state.timeline.insert(message, false, false).unwrap();
		}
		let mut view = TimelineView::default();
		let mut images = crate::avatars::Avatars::default();
		for _ in 0..5 {
			ctx.run_ui(
				egui::RawInput {
					screen_rect: Some(egui::Rect::from_min_size(
						egui::Pos2::ZERO,
						egui::vec2(width, 600.0),
					)),
					..Default::default()
				},
				|ui| {
					view.show(
						ui,
						&mut state,
						&mut None,
						&mut None,
						(&mut images, &mut crate::profiles::ProfileSession::default()),
						None,
					)
				},
			)
			.drop_without_applying_deltas();
		}
		let short = view.heights[&Id(2)].1;
		assert!(short <= 26.0, "single-line continuation is {short} pt tall");
		assert!(
			view.heights[&Id(3)].1 > short + 8.0,
			"internal newline must remain visible"
		);
	}
}
#[test]
fn unsupported_message_fallback_only_requests_confirmation() {
	fn button(shape: &egui::Shape) -> Option<egui::Rect> {
		match shape {
			egui::Shape::Text(t) if t.galley.job.text == "Open in Discord" => {
				Some(t.galley.rect.translate(t.pos.to_vec2()))
			}
			egui::Shape::Vec(shapes) => shapes.iter().find_map(button),
			_ => None,
		}
	}
	let mut state = test_support::demo_state();
	let channel = state
		.channels
		.iter()
		.find(|c| Some(c.id) == state.selected)
		.unwrap()
		.clone();
	let mut message = text_message(42);
	message.channel = channel.id;
	message.unsupported = true;
	state.timeline.clear();
	state.timeline.insert(message, false, false).unwrap();
	for allowed in [true, false] {
		if !allowed {
			state.channels.clear();
		}
		let ctx = egui::Context::default();
		let mut view = TimelineView::default();
		let mut avatars = crate::avatars::Avatars::default();
		let mut render = |view: &mut TimelineView, events| {
			let output = ctx.run_ui(
				egui::RawInput {
					screen_rect: Some(egui::Rect::from_min_size(
						egui::Pos2::ZERO,
						egui::vec2(360.0, 600.0),
					)),
					events,
					..Default::default()
				},
				|ui| {
					view.show(
						ui,
						&mut state,
						&mut None,
						&mut None,
						(
							&mut avatars,
							&mut crate::profiles::ProfileSession::default(),
						),
						None,
					)
				},
			);
			assert!(
				output
					.platform_output
					.commands
					.iter()
					.all(|command| matches!(command, egui::OutputCommand::TextSelectionSettled(_)))
			);
			let rect = output.shapes.iter().find_map(|s| button(&s.shape));
			output.drop_without_applying_deltas();
			rect
		};
		for _ in 0..3 {
			render(&mut view, vec![]);
		}
		let point = render(&mut view, vec![])
			.expect("Unsupported message has a fallback")
			.center();
		assert!(view.opening.is_none());
		for pressed in [true, false] {
			render(
				&mut view,
				vec![
					egui::Event::PointerMoved(point),
					egui::Event::PointerButton {
						pos: point,
						button: egui::PointerButton::Primary,
						pressed,
						modifiers: egui::Modifiers::NONE,
					},
				],
			);
		}
		assert_eq!(
			view.browser_opening,
			if allowed {
				discord_url(&channel, Some(Id(42)))
			} else {
				None
			}
		);
	}
}

#[test]
fn extra_content_markers_update_layout_and_keep_supported_text() {
	fn collect(shape: &egui::Shape, texts: &mut Vec<(String, egui::Rect)>) {
		match shape {
			egui::Shape::Text(t) => texts.push((
				t.galley.job.text.clone(),
				t.galley.rect.translate(t.pos.to_vec2()),
			)),
			egui::Shape::Vec(shapes) => {
				for shape in shapes {
					collect(shape, texts);
				}
			}
			_ => {}
		}
	}
	let mut state = test_support::demo_state();
	state.read_state.reset();
	let channel = state
		.channels
		.iter()
		.find(|c| Some(c.id) == state.selected)
		.unwrap()
		.clone();
	let mut message = text_message(42);
	message.channel = channel.id;
	message.content = "Supported text remains".into();
	let plain_key = layout_key(&message);
	let ctx = egui::Context::default();
	let mut view = TimelineView::default();
	let mut avatars = crate::avatars::Avatars::default();
	let mut render = |view: &mut TimelineView, state: &mut State, events| {
		let output = ctx.run_ui(
			egui::RawInput {
				screen_rect: Some(egui::Rect::from_min_size(
					egui::Pos2::ZERO,
					egui::vec2(380.0, 650.0),
				)),
				events,
				..Default::default()
			},
			|ui| {
				view.show(
					ui,
					state,
					&mut None,
					&mut None,
					(
						&mut avatars,
						&mut crate::profiles::ProfileSession::default(),
					),
					None,
				)
			},
		);
		assert!(
			output.platform_output.commands.is_empty(),
			"Markers only offer explicit external confirmation"
		);
		let mut texts = vec![];
		for shape in &output.shapes {
			collect(&shape.shape, &mut texts);
		}
		output.drop_without_applying_deltas();
		texts
	};
	let all = model::ExtraContent {
		poll: true,
		sticker_items: true,
		stickers: true,
		components: true,
		components_v2: true,
	};
	let mut full_height = None;
	for extra in [
		all,
		model::ExtraContent {
			sticker_items: true,
			..Default::default()
		},
		model::ExtraContent {
			stickers: true,
			..Default::default()
		},
		model::ExtraContent {
			components_v2: true,
			..Default::default()
		},
		model::ExtraContent::default(),
	] {
		message.extra_content = extra;
		assert_eq!(layout_key(&message) == plain_key, !extra.any());
		let mut previous = message.clone();
		previous.id = Id(41);
		assert_eq!(grouped(Some(&previous), &message, None), !extra.any());
		state.timeline.clear();
		state
			.timeline
			.insert(message.clone(), false, false)
			.unwrap();
		state.revision += 1;
		for _ in 0..3 {
			render(&mut view, &mut state, vec![]);
		}
		let texts = render(&mut view, &mut state, vec![]);
		assert!(
			texts
				.iter()
				.any(|(text, _)| text.trim_end() == "Supported text remains")
		);
		for (label, present) in [
			("Poll · Preview unavailable", extra.poll),
			(
				"Sticker · Preview unavailable",
				extra.sticker_items || extra.stickers,
			),
			(
				"Components · Preview unavailable",
				extra.components || extra.components_v2,
			),
			("Open in Discord", extra.any()),
		] {
			assert_eq!(
				texts.iter().filter(|(text, _)| text == label).count(),
				usize::from(present),
				"{label}"
			);
		}
		assert!(
			!texts
				.iter()
				.any(|(text, _)| text == "System content · Preview unavailable")
		);
		assert!(view.opening.is_none());
		if extra == all {
			full_height = Some(view.heights[&message.id].1);
			let point = texts
				.iter()
				.find(|(text, _)| text == "Open in Discord")
				.unwrap()
				.1
				.center();
			for pressed in [true, false] {
				render(
					&mut view,
					&mut state,
					vec![
						egui::Event::PointerMoved(point),
						egui::Event::PointerButton {
							pos: point,
							button: egui::PointerButton::Primary,
							pressed,
							modifiers: egui::Modifiers::NONE,
						},
					],
				);
			}
			assert_eq!(
				view.browser_opening,
				discord_url(&channel, Some(message.id))
			);
			view.browser_opening = None;
		}
		if !extra.any() {
			assert!(
				view.heights[&message.id].1 < full_height.unwrap(),
				"Removing marker-only metadata must shrink the row"
			);
		}
	}
}

#[test]
fn a_reply_preview_carries_the_quoted_time_only_when_asked() {
	fn texts(shape: &egui::Shape, out: &mut Vec<String>) {
		match shape {
			egui::Shape::Text(t) => out.push(t.galley.job.text.clone()),
			egui::Shape::Vec(shapes) => {
				for shape in shapes {
					texts(shape, out);
				}
			}
			_ => {}
		}
	}
	/// `text_message(1)` is the Discord epoch, so its short time is `January 1, 00:00`. Spelled out
	/// rather than a bare clock, because the message rows themselves print `00:00` and a substring
	/// match on that would pass with the switch off.
	const QUOTED: &str = "@Robin  January 1, 00:00";
	let ctx = egui::Context::default();
	crate::design::apply(&ctx);
	ctx.set_visuals(egui::Visuals::dark());
	let render = |reply: bool| -> Vec<String> {
		set_reply_timestamps(reply);
		let mut state = test_support::demo_state();
		state.timeline.clear();
		state.read_state.reset();
		let original = text_message(1);
		state
			.timeline
			.insert(original.clone(), false, false)
			.unwrap();
		let mut quoting = text_message(120_000 << 22);
		quoting.content = "Quoting that".into();
		quoting.reply_to = Some(original.id);
		state.timeline.insert(quoting, false, false).unwrap();
		let mut view = TimelineView::default();
		let mut avatars = crate::avatars::Avatars::default();
		let mut painted = vec![];
		// Several frames, so hover animations settle and the row is laid out rather than empty.
		for _ in 0..4 {
			let mut editing = None;
			let output = ctx.run_ui(
				egui::RawInput {
					screen_rect: Some(egui::Rect::from_min_size(
						egui::Pos2::ZERO,
						egui::vec2(900.0, 600.0),
					)),
					..Default::default()
				},
				|ui| {
					view.show(
						ui,
						&mut state,
						&mut editing,
						&mut None,
						(
							&mut avatars,
							&mut crate::profiles::ProfileSession::default(),
						),
						None,
					)
				},
			);
			painted.clear();
			for shape in &output.shapes {
				texts(&shape.shape, &mut painted);
			}
			output.drop_without_applying_deltas();
		}
		painted
	};

	// Without the preference the preview says who was quoted and nothing more.
	let without = render(false);
	assert!(without.iter().any(|t| t.contains("Quoting that")));
	assert!(
		!without.iter().any(|t| t.contains(QUOTED)),
		"the quoted time must not appear unless it was asked for: {without:?}"
	);
	// With it, the time rides along. Same conversation, same message: only the switch moved.
	let with = render(true);
	assert!(
		with.iter().any(|t| t.contains(QUOTED)),
		"a reply preview must carry the time it quotes: {with:?}"
	);
	set_reply_timestamps(false);
}

#[test]
fn hover_actions_keep_layout_stable_and_support_keyboard_reply() {
	fn texts(shape: &egui::Shape, out: &mut Vec<(String, egui::Rect)>) {
		match shape {
			egui::Shape::Text(t) => out.push((
				t.galley.job.text.clone(),
				t.galley.rect.translate(t.pos.to_vec2()),
			)),
			egui::Shape::Vec(shapes) => {
				for shape in shapes {
					texts(shape, out);
				}
			}
			_ => {}
		}
	}
	for (width, dark) in [(900.0, true), (360.0, false)] {
		let ctx = egui::Context::default();
		crate::design::apply(&ctx);
		ctx.set_visuals(if dark {
			egui::Visuals::dark()
		} else {
			egui::Visuals::light()
		});
		let mut state = test_support::demo_state();
		state.timeline.clear();
		state.read_state.reset();
		let first = text_message(1);
		state.user = Some(first.author.clone());
		state.timeline.insert(first, false, false).unwrap();
		let mut second = text_message(60_000 << 22);
		second.content = "Grouped continuation".into();
		second.edited = true;
		state.timeline.insert(second, false, false).unwrap();
		let mut view = TimelineView::default();
		let mut avatars = crate::avatars::Avatars::default();
		let mut editing = None;
		let mut render = |view: &mut TimelineView, state: &mut State, events: Vec<egui::Event>| {
			let output = ctx.run_ui(
				egui::RawInput {
					screen_rect: Some(egui::Rect::from_min_size(
						egui::Pos2::ZERO,
						egui::vec2(width, 600.0),
					)),
					events,
					..Default::default()
				},
				|ui| {
					view.show(
						ui,
						state,
						&mut editing,
						&mut None,
						(
							&mut avatars,
							&mut crate::profiles::ProfileSession::default(),
						),
						None,
					)
				},
			);
			let mut painted = vec![];
			for shape in &output.shapes {
				texts(&shape.shape, &mut painted);
			}
			output.drop_without_applying_deltas();
			painted
		};
		for _ in 0..5 {
			render(&mut view, &mut state, vec![]);
		}
		let idle = render(&mut view, &mut state, vec![]);
		assert!(
			!idle
				.iter()
				.any(|(t, _)| t == "00:01" || t == "↩" || t == "✎")
		);
		assert!(idle.iter().any(|(t, _)| t == "(edited)"));
		let row = idle
			.iter()
			.find(|(t, _)| t.contains("Grouped continuation"))
			.unwrap()
			.1;
		let heights = view.heights.clone();
		let hovered = render(
			&mut view,
			&mut state,
			vec![egui::Event::PointerMoved(row.center())],
		);
		assert!(hovered.iter().any(|(t, _)| t == "00:01"));
		// Three quick reactions, add reaction, reply, forward, edit and the menu.
		assert_eq!(view.toolbar.unwrap().1.width(), 240.0);
		assert_eq!(view.heights, heights);
		let point = view.toolbar.unwrap().1.left_top() + egui::vec2(134.0, 14.0);
		for pressed in [true, false] {
			render(
				&mut view,
				&mut state,
				vec![
					egui::Event::PointerMoved(point),
					egui::Event::PointerButton {
						pos: point,
						button: egui::PointerButton::Primary,
						pressed,
						modifiers: egui::Modifiers::NONE,
					},
				],
			);
		}
		assert_eq!(
			state.reply.take(),
			Some(client_core::Reply::to(Id(60_000 << 22)))
		);
		// Both entry points share the same menu, including on selectable text,
		// row whitespace, and Shift+right-click (which must not quick-delete).
		let menu_labels = [
			"Copy message",
			"Reply",
			"Mark read through here",
			"Mark Unread",
			"Pin message",
			"Edit message",
			"Delete message\u{2026}",
		];
		for (button, point, modifiers) in [
			(
				egui::PointerButton::Primary,
				view.toolbar.unwrap().1.right_center() - egui::vec2(14.0, 0.0),
				egui::Modifiers::NONE,
			),
			(
				egui::PointerButton::Secondary,
				row.center(),
				egui::Modifiers::NONE,
			),
			(
				egui::PointerButton::Secondary,
				egui::pos2(width - 30.0, row.center().y),
				egui::Modifiers::SHIFT,
			),
		] {
			for pressed in [true, false] {
				render(
					&mut view,
					&mut state,
					vec![
						egui::Event::PointerMoved(point),
						egui::Event::PointerButton {
							pos: point,
							button,
							pressed,
							modifiers,
						},
						egui::Event::ModifiersChanged(modifiers),
					],
				);
			}
			render(&mut view, &mut state, vec![]);
			// One more settle frame: the menu paints on the frame after the click registers.
			let _settled = render(&mut view, &mut state, vec![]);
			let labels = render(&mut view, &mut state, vec![]);
			assert_eq!(
				labels
					.iter()
					.filter_map(|(label, _)| menu_labels
						.contains(&label.as_str())
						.then_some(label.as_str()))
					.collect::<Vec<_>>(),
				menu_labels,
			);
			let reply = labels
				.iter()
				.find(|(label, _)| label == "Reply")
				.unwrap()
				.1
				.center();
			for pressed in [true, false] {
				render(
					&mut view,
					&mut state,
					vec![
						egui::Event::PointerMoved(reply),
						egui::Event::ModifiersChanged(egui::Modifiers::NONE),
						egui::Event::PointerButton {
							pos: reply,
							button: egui::PointerButton::Primary,
							pressed,
							modifiers: egui::Modifiers::NONE,
						},
					],
				);
			}
			assert_eq!(
				state.reply.take(),
				Some(client_core::Reply::to(Id(60_000 << 22)))
			);
			assert!(!egui::Popup::is_any_open(&ctx));
			assert!(view.quick_delete.is_none());
			assert_eq!(view.heights, heights);
		}
		ctx.memory_mut(|m| {
			if let Some(id) = m.focused() {
				m.surrender_focus(id);
			}
		});
		render(&mut view, &mut state, vec![egui::Event::PointerGone]);
		// Tab reaches an avatar, its message row, then reaction and reply actions.
		let key = |key| egui::Event::Key {
			key,
			physical_key: None,
			pressed: true,
			repeat: false,
			modifiers: egui::Modifiers::NONE,
		};
		for _ in 0..12 {
			render(&mut view, &mut state, vec![key(egui::Key::Tab)]);
			let focused = ctx
				.memory(|m| m.focused())
				.and_then(|id| ctx.read_response(id));
			// Reply follows the quick reactions and add reaction in the retained toolbar.
			if focused.is_some_and(|r| {
				view.toolbar.is_some_and(|(_, toolbar)| {
					toolbar.contains_rect(r.rect)
						&& r.rect.width() < 40.0
						&& (r.rect.left() - (toolbar.left() + 120.0)).abs() < 3.0
				})
			}) {
				render(&mut view, &mut state, vec![key(egui::Key::Enter)]);
				break;
			}
		}
		assert!(
			state.reply.is_some(),
			"Keyboard navigation must reach Reply"
		);
	}
}
#[test]
fn quick_reactions_shift_actions_and_double_click_use_existing_paths() {
	fn texts(shape: &egui::Shape, out: &mut Vec<(String, egui::Rect)>) {
		match shape {
			egui::Shape::Text(t) => out.push((
				t.galley.job.text.clone(),
				t.galley.rect.translate(t.pos.to_vec2()),
			)),
			egui::Shape::Vec(shapes) => {
				for shape in shapes {
					texts(shape, out);
				}
			}
			_ => {}
		}
	}
	let ctx = egui::Context::default();
	crate::design::apply(&ctx);
	let mut state = test_support::demo_state();
	state.timeline.clear();
	state.read_state.reset();
	let id = Id(60_000 << 22);
	let mut message = text_message(id.0);
	message.content = "Short".into();
	state.user = Some(message.author.clone());
	state.timeline.insert(message, false, false).unwrap();
	let mut view = TimelineView {
		quick_reactions: Some(vec!["🚀", "👍", "❤️"]),
		double_click_reaction: Some("🎉"),
		..Default::default()
	};
	let mut avatars = crate::avatars::Avatars::default();
	let clock = std::cell::Cell::new(0.0);
	let mut render = |view: &mut TimelineView,
	                  state: &mut State,
	                  mut events: Vec<egui::Event>,
	                  modifiers: egui::Modifiers| {
		events.insert(0, egui::Event::ModifiersChanged(modifiers));
		let output = ctx.run_ui(
			egui::RawInput {
				screen_rect: Some(egui::Rect::from_min_size(
					egui::Pos2::ZERO,
					egui::vec2(900.0, 600.0),
				)),
				time: Some(clock.replace(clock.get() + 1.0 / 60.0)),
				events,
				..Default::default()
			},
			|ui| {
				view.show(
					ui,
					state,
					&mut None,
					&mut None,
					(
						&mut avatars,
						&mut crate::profiles::ProfileSession::default(),
					),
					None,
				)
			},
		);
		let mut painted = vec![];
		for shape in &output.shapes {
			texts(&shape.shape, &mut painted);
		}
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
		(painted, copied)
	};
	let click = |pos: egui::Pos2, modifiers: egui::Modifiers| {
		[true, false].map(|pressed| {
			vec![
				egui::Event::PointerMoved(pos),
				egui::Event::PointerButton {
					pos,
					button: egui::PointerButton::Primary,
					pressed,
					modifiers,
				},
			]
		})
	};
	let none = egui::Modifiers::NONE;
	for _ in 0..5 {
		render(&mut view, &mut state, vec![], none);
	}
	let (idle, _) = render(&mut view, &mut state, vec![], none);
	let text = idle.iter().find(|(t, _)| t == "Short").unwrap().1;
	render(
		&mut view,
		&mut state,
		vec![egui::Event::PointerMoved(text.center())],
		none,
	);
	let toolbar = view.toolbar.unwrap().1;
	assert_eq!(toolbar.width(), 240.0);
	// The first quick reaction toggles through the shared reaction path.
	for events in click(toolbar.left_center() + egui::vec2(14.0, 0.0), none) {
		render(&mut view, &mut state, events, none);
	}
	let rocket = model::ReactionEmoji {
		id: None,
		name: Some("🚀".into()),
	};
	assert_eq!(view.reaction.take(), Some((id, Some(rocket.clone()))));
	assert_eq!(view.quick_reaction_used.take(), Some("🚀"));

	// Shift hides quick reactions, adds direct actions and swaps the menu for quick delete.
	let shift = egui::Modifiers::SHIFT;
	render(
		&mut view,
		&mut state,
		vec![egui::Event::PointerMoved(text.center())],
		shift,
	);
	let toolbar = view.toolbar.unwrap().1;
	assert!(toolbar.width() >= 150.0 + 2.0 * 30.0, "{toolbar:?}");
	let mut copied = vec![];
	for events in click(toolbar.right_center() - egui::vec2(74.0, 0.0), shift) {
		copied.extend(render(&mut view, &mut state, events, shift).1);
	}
	assert_eq!(copied, [id.to_string()]);
	for events in click(toolbar.right_center() - egui::vec2(104.0, 0.0), shift) {
		copied.extend(render(&mut view, &mut state, events, shift).1);
	}
	assert_eq!(copied, [id.to_string(), "Short".into()]);
	for events in click(toolbar.right_center() - egui::vec2(44.0, 0.0), shift) {
		render(&mut view, &mut state, events, shift);
	}
	assert_eq!(view.quick_delete.take(), Some((Id(20), id)));
	render(&mut view, &mut state, vec![egui::Event::PointerGone], none);

	// Double-clicking text selects a word; beside it the independent preset toggles.
	for (pos, reacts) in [
		(text.center(), false),
		(egui::pos2(450.0, text.center().y), true),
	] {
		// Let the multi-click window lapse so this pair counts as a double click.
		clock.set(clock.get() + 2.0);
		for _ in 0..2 {
			for events in click(pos, none) {
				render(&mut view, &mut state, events, none);
			}
		}
		assert_eq!(
			view.reaction.take(),
			reacts.then(|| (
				id,
				Some(model::ReactionEmoji {
					id: None,
					name: Some("🎉".into())
				})
			)),
			"{pos:?}"
		);
		render(&mut view, &mut state, vec![egui::Event::PointerGone], none);
	}
}

#[test]
fn more_quick_reactions_render_real_buttons_without_changing_disabled_layout() {
	for enabled in [false, true] {
		let picker = crate::emoji_picker::Picker::default();
		let limit = crate::vencord_mods::quick_reaction_limit(0, enabled.into());
		let quick = picker.quick_reactions(limit);
		let quick_len = quick.len();
		assert_eq!(quick_len, if enabled { 6 } else { 3 });
		if !enabled {
			assert_eq!(
				quick.as_slice(),
				crate::reactions::QUICK_DEFAULTS.as_slice()
			);
		}
		let bounded = picker.quick_reactions(usize::MAX);
		assert_eq!(bounded.len(), crate::vencord_mods::MAX_QUICK_REACTIONS);
		assert!(bounded.capacity() <= crate::vencord_mods::MAX_QUICK_REACTIONS);
		let expected: Vec<String> = quick
			.iter()
			.map(|emoji| crate::i18n::translate_args("reactions-quick-react", &[("emoji", emoji)]))
			.collect();

		let ctx = egui::Context::default();
		ctx.enable_accesskit();
		crate::design::apply(&ctx);
		let mut state = test_support::demo_state();
		state.timeline.clear();
		state.read_state.reset();
		let id = Id(60_000 << 22);
		let mut message = text_message(id.0);
		message.content = "Short".into();
		state.user = Some(message.author.clone());
		state.timeline.insert(message, false, false).unwrap();
		let mut view = TimelineView {
			quick_reactions: Some(quick),
			..Default::default()
		};
		let mut avatars = crate::avatars::Avatars::default();
		let mut time = 0.0;
		let mut frame = |events: Vec<egui::Event>| {
			time += 1.0 / 60.0;
			let output = ctx.run_ui(
				egui::RawInput {
					screen_rect: Some(egui::Rect::from_min_size(
						egui::Pos2::ZERO,
						egui::vec2(900.0, 600.0),
					)),
					time: Some(time),
					events,
					focused: true,
					..Default::default()
				},
				|ui| {
					view.show(
						ui,
						&mut state,
						&mut None,
						&mut None,
						(
							&mut avatars,
							&mut crate::profiles::ProfileSession::default(),
						),
						None,
					);
				},
			);
			let painted = label_ys(&output);
			let accessible = accesskit_labels(&output);
			output.drop_without_applying_deltas();
			(painted, accessible)
		};
		for _ in 0..5 {
			frame(vec![]);
		}
		let painted = frame(vec![]).0;
		let y = painted.get("Short").expect("message text") + 7.0;
		let (_, accessible) = frame(vec![egui::Event::PointerMoved(egui::pos2(450.0, y))]);
		let toolbar = view.toolbar.expect("hovered message toolbar").1;
		assert_eq!(toolbar.width(), if enabled { 330.0 } else { 240.0 });
		for label in &expected {
			assert!(
				accessible.contains(label),
				"missing real quick-reaction button {label}: {accessible:?}"
			);
		}
		let rendered = expected
			.iter()
			.filter(|label| accessible.contains(label))
			.count();
		assert_eq!(rendered, quick_len, "enabled={enabled}");
		if enabled {
			assert!(rendered > 3, "the mod must add actual action buttons");
		}
	}
}

#[test]
fn show_all_message_buttons_renders_direct_actions_without_hover_or_shift() {
	for enabled in [false, true] {
		let ctx = egui::Context::default();
		ctx.enable_accesskit();
		crate::design::apply(&ctx);
		let mut state = test_support::demo_state();
		state.timeline.clear();
		state.read_state.reset();
		let id = Id(60_000 << 22);
		let mut message = text_message(id.0);
		message.content = "Short".into();
		state.user = Some(message.author.clone());
		state.timeline.insert(message, false, false).unwrap();
		let mut view = TimelineView {
			show_all_message_buttons: enabled,
			..Default::default()
		};
		let mut accessible = vec![];
		for _ in 0..5 {
			let output = ctx.run_ui(
				egui::RawInput {
					screen_rect: Some(egui::Rect::from_min_size(
						egui::Pos2::ZERO,
						egui::vec2(900.0, 600.0),
					)),
					focused: true,
					..Default::default()
				},
				|ui| {
					view.show(
						ui,
						&mut state,
						&mut None,
						&mut None,
						(
							&mut crate::avatars::Avatars::default(),
							&mut crate::profiles::ProfileSession::default(),
						),
						None,
					);
				},
			);
			accessible.extend(accesskit_labels(&output));
			output.drop_without_applying_deltas();
		}
		assert_eq!(view.toolbar.is_some(), enabled, "enabled={enabled}");
		for label in [
			crate::i18n::translate("message-menu-copy"),
			crate::i18n::translate("timeline-message-actions-copy-message-id"),
		] {
			assert_eq!(
				accessible.contains(&label),
				enabled,
				"action {label:?}, enabled={enabled}, nodes={accessible:?}"
			);
		}
	}
}

#[test]
fn message_click_actions_use_edit_reply_paths_after_the_reading_preference() {
	for own in [false, true] {
		for enabled in [false, true] {
			for reading_reaction in [false, true] {
				let ctx = egui::Context::default();
				crate::design::apply(&ctx);
				let mut state = test_support::demo_state();
				state.timeline.clear();
				state.read_state.reset();
				state.reply = None;
				let id = Id(60_000 << 22);
				let mut message = text_message(id.0);
				message.content = "Short".into();
				state.user = Some(model::User {
					id: if own { message.author.id } else { Id(999) },
					..message.author.clone()
				});
				state.timeline.insert(message, false, false).unwrap();
				let mut view = TimelineView {
					message_click_actions: enabled,
					double_click_reaction: reading_reaction.then_some("🎉"),
					..Default::default()
				};
				let mut editing = None;
				let mut avatars = crate::avatars::Avatars::default();
				let mut time = 0.0;
				let mut frame = |events: Vec<egui::Event>| {
					time += 1.0 / 60.0;
					let output = ctx.run_ui(
						egui::RawInput {
							screen_rect: Some(egui::Rect::from_min_size(
								egui::Pos2::ZERO,
								egui::vec2(900.0, 600.0),
							)),
							time: Some(time),
							events,
							focused: true,
							..Default::default()
						},
						|ui| {
							view.show(
								ui,
								&mut state,
								&mut editing,
								&mut None,
								(
									&mut avatars,
									&mut crate::profiles::ProfileSession::default(),
								),
								None,
							);
						},
					);
					let painted = label_ys(&output);
					output.drop_without_applying_deltas();
					painted
				};
				for _ in 0..5 {
					frame(vec![]);
				}
				let painted = frame(vec![]);
				let y = painted.get("Short").expect("message text") + 7.0;
				let pos = egui::pos2(450.0, y);
				for _ in 0..2 {
					for pressed in [true, false] {
						frame(vec![
							egui::Event::PointerMoved(pos),
							egui::Event::PointerButton {
								pos,
								button: egui::PointerButton::Primary,
								pressed,
								modifiers: egui::Modifiers::NONE,
							},
						]);
					}
				}
				let case = format!("own={own}, enabled={enabled}, reading={reading_reaction}");
				let expected_reaction = reading_reaction.then(|| {
					(
						id,
						Some(model::ReactionEmoji {
							id: None,
							name: Some("🎉".into()),
						}),
					)
				});
				assert_eq!(view.reaction.take(), expected_reaction, "{case}");
				let expect_edit = own && enabled && !reading_reaction;
				assert_eq!(
					editing,
					expect_edit.then(|| (Id(20), id, "Short".to_owned())),
					"{case}"
				);
				assert_eq!(view.edit_started, expect_edit, "{case}");
				let expect_reply = !own && enabled && !reading_reaction;
				assert_eq!(
					state.reply.take(),
					expect_reply.then(|| client_core::Reply::to(id)),
					"{case}"
				);
				assert_eq!(view.reply_started, expect_reply, "{case}");
			}
		}
	}
}

#[test]
fn right_clicking_a_reaction_opens_its_details_without_the_message_menu() {
	fn texts(shape: &egui::Shape, out: &mut Vec<(String, egui::Rect)>) {
		match shape {
			egui::Shape::Text(text) => out.push((
				text.galley.job.text.clone(),
				text.galley.rect.translate(text.pos.to_vec2()),
			)),
			egui::Shape::Vec(shapes) => {
				for shape in shapes {
					texts(shape, out);
				}
			}
			_ => {}
		}
	}
	let ctx = egui::Context::default();
	crate::design::apply(&ctx);
	let mut state = test_support::demo_state();
	state.timeline.clear();
	state.read_state.reset();
	let mut message = text_message(1);
	message.reactions = Some(vec![model::Reaction {
		emoji: model::ReactionEmoji {
			id: None,
			name: Some("\u{1f44d}".into()),
		},
		count: 3,
		me: false,
		me_burst: false,
	}]);
	state.timeline.insert(message, false, false).unwrap();
	let mut view = TimelineView::default();
	let mut avatars = crate::avatars::Avatars::default();
	let mut editing = None;
	let mut render = |view: &mut TimelineView, state: &mut State, events: Vec<egui::Event>| {
		let output = ctx.run_ui(
			egui::RawInput {
				screen_rect: Some(egui::Rect::from_min_size(
					egui::Pos2::ZERO,
					egui::vec2(900.0, 600.0),
				)),
				events,
				..Default::default()
			},
			|ui| {
				view.show(
					ui,
					state,
					&mut editing,
					&mut None,
					(
						&mut avatars,
						&mut crate::profiles::ProfileSession::default(),
					),
					None,
				)
			},
		);
		let mut painted = vec![];
		for shape in &output.shapes {
			texts(&shape.shape, &mut painted);
		}
		output.drop_without_applying_deltas();
		painted
	};
	for _ in 0..4 {
		render(&mut view, &mut state, vec![]);
	}
	let painted = render(&mut view, &mut state, vec![]);
	let reaction = painted
		.iter()
		.find(|(label, _)| label.starts_with('\u{1f44d}'))
		.unwrap_or_else(|| panic!("Missing reaction: {painted:?}"))
		.1
		.center();
	view.reaction_users = None;
	for pressed in [true, false] {
		render(
			&mut view,
			&mut state,
			vec![
				egui::Event::PointerMoved(reaction),
				egui::Event::PointerButton {
					pos: reaction,
					button: egui::PointerButton::Secondary,
					pressed,
					modifiers: egui::Modifiers::NONE,
				},
			],
		);
	}
	assert!(
		matches!(view.reaction_users, Some((Id(1), _, true))),
		"The right click must open the reaction details"
	);
	render(&mut view, &mut state, vec![]);
	let labels = render(&mut view, &mut state, vec![]);
	for menu in ["Copy message", "Reply", "Pin message"] {
		assert!(
			!labels.iter().any(|(label, _)| label == menu),
			"Reaction right click also opened the message menu: {labels:?}"
		);
	}
	assert!(!egui::Popup::is_any_open(&ctx));
}
#[test]
fn reply_target_browsing_waits_for_success_and_explicit_latest_before_acknowledging() {
	fn collect(shape: &egui::Shape, labels: &mut Vec<(String, egui::Rect)>) {
		match shape {
			egui::Shape::Text(text) => labels.push((
				text.galley.job.text.clone(),
				text.galley.rect.translate(text.pos.to_vec2()),
			)),
			egui::Shape::Vec(shapes) => {
				for shape in shapes {
					collect(shape, labels);
				}
			}
			_ => {}
		}
	}
	for (found, width) in [(true, 900.0), (false, 360.0)] {
		let ctx = egui::Context::default();
		let mut state = State {
			auth: client_core::auth::AuthState::Authenticated,
			gateway_connected: true,
			freshness: model::Freshness::Loading,
			history_pending: true,
			selected: Some(Id(20)),
			search_target: Some(Id(19)),
			channels: vec![model::Channel {
				id: Id(20),
				guild: None,
				parent_id: None,
				position: 0,
				name: "Synthetic reply conversation".into(),
				kind: 1,
				recipients: vec![],
				member_list_id: None,
				tags: None,
				message_count: None,
				icon: None,
				last_message: Some(Id(20)),
			}],
			..Default::default()
		};
		state
			.timeline
			.insert(text_message(20), false, false)
			.unwrap();
		if found {
			state
				.timeline
				.insert(text_message(19), false, false)
				.unwrap();
		}
		let mut view = TimelineView::default();
		let mut avatars = crate::avatars::Avatars::default();
		let mut frame = |view: &mut TimelineView, state: &mut State, events| {
			let output = ctx.run_ui(
				egui::RawInput {
					focused: true,
					screen_rect: Some(egui::Rect::from_min_size(
						egui::Pos2::ZERO,
						egui::vec2(width, 600.0),
					)),
					events,
					..Default::default()
				},
				|ui| {
					view.show(
						ui,
						state,
						&mut None,
						&mut None,
						(
							&mut avatars,
							&mut crate::profiles::ProfileSession::default(),
						),
						None,
					)
				},
			);
			assert!(
				output
					.platform_output
					.commands
					.iter()
					.all(|command| matches!(command, egui::OutputCommand::TextSelectionSettled(_))),
				"{:?}",
				output.platform_output.commands
			);
			let mut labels = vec![];
			for shape in &output.shapes {
				collect(&shape.shape, &mut labels);
			}
			output.drop_without_applying_deltas();
			labels
		};
		for _ in 0..3 {
			frame(&mut view, &mut state, vec![]);
		}
		assert_eq!(state.search_target, Some(Id(19)));
		assert!(view.mark_read.is_none());
		state.freshness = model::Freshness::Stale;
		assert!(view.highlighted.is_none());
		state.history_pending = false;
		state.status = "Synthetic history failure";
		frame(&mut view, &mut state, vec![]);
		assert_eq!(state.status, "Synthetic history failure");
		assert_eq!(state.search_target, Some(Id(19)));
		assert!(view.mark_read.is_none());
		state.freshness = model::Freshness::Fresh;
		state.revision += 1;
		for _ in 0..3 {
			frame(&mut view, &mut state, vec![]);
		}
		assert!(state.search_target.is_none());
		assert_eq!(view.highlighted.map(|(id, _)| id), found.then_some(Id(19)));
		if let Some((_, until)) = &mut view.highlighted {
			*until = -1.0;
		}
		frame(&mut view, &mut state, vec![]);
		assert!(view.highlighted.is_none());
		assert!(view.target_browsing && !view.following);
		assert!(view.mark_read.is_none());
		if !found {
			assert!(state.status.starts_with("Message was not returned"));
		}
		// The whole page fits onscreen, but only an explicit latest action resumes auto-read.
		frame(&mut view, &mut state, vec![]);
		let pos = view
			.present_control
			.expect("jump to present control")
			.center();
		for pressed in [true, false] {
			frame(
				&mut view,
				&mut state,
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
		frame(&mut view, &mut state, vec![]);
		assert!(!view.target_browsing);
		assert_eq!(view.mark_read.take(), Some(Id(20)));
	}
}

fn unread_servers() -> State {
	use model::permissions as p;
	let channels = [(10, 1), (11, 1), (20, 2)]
		.into_iter()
		.map(|(id, guild)| model::Channel {
			id: Id(id),
			guild: Some(Id(guild)),
			parent_id: None,
			position: id as i32,
			name: format!("synthetic-{id}"),
			kind: 0,
			recipients: vec![],
			member_list_id: None,
			tags: None,
			message_count: None,
			icon: None,
			last_message: None,
		})
		.collect::<Vec<_>>();
	let permission_channels = channels
		.iter()
		.filter_map(|channel| {
			channel.guild.map(|guild| p::Channel {
				id: channel.id,
				guild,
				overwrites: Some(vec![]),
			})
		})
		.collect();
	let mut state = State {
		auth: client_core::auth::AuthState::Authenticated,
		gateway_connected: true,
		user: Some(model::User {
			id: Id(999),
			name: "Synthetic".into(),
			avatar: None,
			webhook: false,
			kind: Default::default(),
			discriminator: 0,
			primary_guild: None,
		}),
		guilds: [1, 2]
			.into_iter()
			.map(|id| model::Guild {
				default_message_notifications: None,
				stickers: None,
				emojis: None,
				id: Id(id),
				name: format!("Server {id}"),
				icon: None,
			})
			.collect(),
		channels,
		..State::default()
	};
	state
		.permissions
		.replace(p::Snapshot {
			guilds: (1..=2)
				.map(|id| p::Guild {
					id: Id(id),
					owner: Some(Id(999)),
					member: Some(p::Member {
						roles: vec![],
						timeout_until: None,
					}),
					roles: Some(vec![p::Role {
						id: Id(id),
						name: String::new(),
						color: 0,
						secondary_color: None,
						tertiary_color: None,
						icon: None,
						position: 0,
						hoist: false,
						bits: p::VIEW_CHANNEL | p::READ_MESSAGE_HISTORY,
					}]),
				})
				.collect(),
			channels: permission_channels,
		})
		.unwrap();
	state
		.apply_read_state(client_core::read_state::Event::Snapshot {
			entries: Some(vec![
				(Id(10), Some(Id(1)), 0),
				(Id(11), Some(Id(1)), 0),
				(Id(20), Some(Id(1)), 0),
			]),
			version: Some(1),
			partial: false,
		})
		.unwrap();
	state
}

fn deliver_unread(state: &mut State, channel: Id, latest: u64) {
	assert_eq!(state.selected, Some(channel));
	assert!(state.history_pending);
	let messages = [latest - 1, latest]
		.into_iter()
		.map(|id| {
			let mut message = test_support::message(id, channel);
			message.content = "Synthetic tall unread row\n\n".repeat(40);
			message
		})
		.collect();
	state.apply(client_core::Envelope {
		generation: state.generation,
		event: client_core::Event::History {
			channel,
			request: state.request,
			older: false,
			messages,
		},
	});
	assert_eq!(state.freshness, model::Freshness::Fresh);
	assert_eq!(state.unread(channel), Some(true));
}

fn settle_banner(
	ctx: &egui::Context,
	view: &mut TimelineView,
	state: &mut State,
) -> Vec<(String, egui::Rect)> {
	let mut labels = vec![];
	for _ in 0..4 {
		labels = banner_frame(ctx, view, state, vec![], false);
	}
	labels
}

fn expect_unread_held(view: &TimelineView, labels: &[(String, egui::Rect)], step: &str) {
	assert!(
		view.hold_read_ack && view.mark_read.is_none() && view.following,
		"{step}: hold={} following={} mark_read={:?}",
		view.hold_read_ack,
		view.following,
		view.mark_read
	);
	assert!(
		labels.iter().any(|(text, _)| text == "Mark as read"),
		"{step} removed the unread banner: {labels:?}"
	);
}

#[test]
fn server_switch_keeps_the_unread_banner_until_a_downward_scroll() {
	let ctx = egui::Context::default();
	let mut state = unread_servers();
	let mut view = TimelineView::default();

	assert!(matches!(
		state.select(Id(10)),
		Some(client_core::Command::History { .. })
	));
	deliver_unread(&mut state, Id(10), 101);
	let labels = settle_banner(&ctx, &mut view, &mut state);
	expect_unread_held(&view, &labels, "channel open");

	assert!(matches!(
		state.select(Id(11)),
		Some(client_core::Command::History { .. })
	));
	deliver_unread(&mut state, Id(11), 201);
	let labels = settle_banner(&ctx, &mut view, &mut state);
	expect_unread_held(&view, &labels, "channel switch");

	assert!(matches!(
		state.select(Id(10)),
		Some(client_core::Command::History { .. })
	));
	deliver_unread(&mut state, Id(10), 101);
	let labels = settle_banner(&ctx, &mut view, &mut state);
	expect_unread_held(&view, &labels, "channel return");

	assert!(matches!(
		state.select_guild(Id(2)),
		Some(client_core::Command::History {
			channel: Id(20),
			..
		})
	));
	deliver_unread(&mut state, Id(20), 301);
	let labels = settle_banner(&ctx, &mut view, &mut state);
	expect_unread_held(&view, &labels, "server open");

	assert!(matches!(
		state.select_guild(Id(1)),
		Some(client_core::Command::History {
			channel: Id(10),
			..
		})
	));
	deliver_unread(&mut state, Id(10), 101);
	let labels = settle_banner(&ctx, &mut view, &mut state);
	expect_unread_held(&view, &labels, "server return");

	banner_frame(
		&ctx,
		&mut view,
		&mut state,
		vec![
			egui::Event::PointerMoved(egui::pos2(450.0, 300.0)),
			egui::Event::MouseWheel {
				unit: egui::MouseWheelUnit::Point,
				delta: egui::vec2(0.0, -80.0),
				modifiers: egui::Modifiers::NONE,
				phase: egui::TouchPhase::Move,
				source: egui::MouseWheelSource::Unknown,
			},
		],
		false,
	);
	assert_eq!(view.mark_read, Some(Id(101)));
	assert!(!view.hold_read_ack);
}

#[test]
fn initial_unread_join_waits_for_a_downward_reach() {
	for (marker, width, dark) in [
		(Some(Id(10)), 320.0, false),
		(None, 900.0, true),
		(Some(Id(19)), 900.0, true),
	] {
		let mut state = State {
			auth: client_core::auth::AuthState::Authenticated,
			gateway_connected: true,
			freshness: model::Freshness::Fresh,
			selected: Some(Id(20)),
			channels: vec![model::Channel {
				id: Id(20),
				guild: None,
				parent_id: None,
				position: 0,
				name: "Synthetic unread conversation".into(),
				kind: 1,
				recipients: vec![],
				member_list_id: None,
				tags: None,
				message_count: None,
				icon: None,
				last_message: Some(Id(20)),
			}],
			..Default::default()
		};
		for id in [19, 20] {
			state
				.timeline
				.insert(text_message(id), false, false)
				.unwrap();
		}
		state
			.apply_read_state(client_core::read_state::Event::Snapshot {
				entries: Some(vec![(Id(20), marker, 0)]),
				version: Some(1),
				partial: false,
			})
			.unwrap();
		let ctx = egui::Context::default();
		ctx.set_visuals(if dark {
			egui::Visuals::dark()
		} else {
			egui::Visuals::light()
		});
		let mut view = TimelineView::default();
		let mut avatars = crate::avatars::Avatars::default();
		let mut frame = |view: &mut TimelineView, state: &mut State, events| {
			let output = ctx.run_ui(
				egui::RawInput {
					focused: true,
					events,
					screen_rect: Some(egui::Rect::from_min_size(
						egui::Pos2::ZERO,
						egui::vec2(width, 600.0),
					)),
					..Default::default()
				},
				|ui| {
					view.show(
						ui,
						state,
						&mut None,
						&mut None,
						(
							&mut avatars,
							&mut crate::profiles::ProfileSession::default(),
						),
						None,
					);
					assert!(ui.min_rect().right() <= ui.max_rect().right() + 1.0);
				},
			);
			assert!(
				output
					.platform_output
					.commands
					.iter()
					.all(|command| matches!(command, egui::OutputCommand::TextSelectionSettled(_)))
			);
			output.drop_without_applying_deltas();
		};
		for _ in 0..3 {
			frame(&mut view, &mut state, vec![]);
		}
		assert!(view.following && view.hold_read_ack);
		assert!(
			view.mark_read.is_none(),
			"Opening an unread channel must not acknowledge until the user scrolls toward the bottom"
		);
		frame(
			&mut view,
			&mut state,
			vec![
				egui::Event::PointerMoved(egui::pos2(width / 2.0, 300.0)),
				egui::Event::MouseWheel {
					unit: egui::MouseWheelUnit::Point,
					delta: egui::vec2(0.0, -80.0),
					modifiers: egui::Modifiers::NONE,
					phase: egui::TouchPhase::Move,
					source: egui::MouseWheelSource::Unknown,
				},
			],
		);
		assert!(!view.hold_read_ack && view.following);
		assert_eq!(
			view.mark_read.take(),
			Some(Id(20)),
			"A downward reach at the live edge acknowledges the unread join"
		);
	}
}

#[test]
fn divider_and_dismissed_banner_stay_put_when_messages_arrive_at_the_live_edge() {
	let mut state = State {
		auth: client_core::auth::AuthState::Authenticated,
		gateway_connected: true,
		freshness: model::Freshness::Fresh,
		older_exhausted: true,
		selected: Some(Id(20)),
		channels: vec![model::Channel {
			id: Id(20),
			guild: None,
			parent_id: None,
			position: 0,
			name: "Synthetic unread conversation".into(),
			kind: 1,
			recipients: vec![],
			member_list_id: None,
			tags: None,
			message_count: None,
			icon: None,
			last_message: Some(Id(40)),
		}],
		..Default::default()
	};
	for id in 11..=40 {
		state
			.timeline
			.insert(text_message(id), false, false)
			.unwrap();
	}
	let marker = |state: &mut State, read: u64, version: u64| {
		state
			.apply_read_state(client_core::read_state::Event::Snapshot {
				entries: Some(vec![(Id(20), Some(Id(read)), 0)]),
				version: Some(version),
				partial: false,
			})
			.unwrap();
	};
	marker(&mut state, 32, 1);
	let ctx = egui::Context::default();
	let mut view = TimelineView::default();
	let mut labels = Vec::new();
	for _ in 0..3 {
		labels = banner_frame(&ctx, &mut view, &mut state, vec![], false);
	}
	assert_eq!(view.unread_boundary, Some(Id(33)));
	assert!(
		labels.iter().any(|(text, _)| text
			.replace(['\u{2068}', '\u{2069}'], "")
			.starts_with("8 new messages since")),
		"the banner counts the unread section: {labels:?}"
	);
	// Reading down to the live edge acknowledges the section and dismisses its banner.
	banner_frame(
		&ctx,
		&mut view,
		&mut state,
		vec![
			egui::Event::PointerMoved(egui::pos2(450.0, 300.0)),
			egui::Event::MouseWheel {
				unit: egui::MouseWheelUnit::Point,
				delta: egui::vec2(0.0, -80.0),
				modifiers: egui::Modifiers::NONE,
				phase: egui::TouchPhase::Move,
				source: egui::MouseWheelSource::Unknown,
			},
		],
		false,
	);
	assert_eq!(view.mark_read.take(), Some(Id(40)));
	marker(&mut state, 40, 2);
	// Someone else posts while the reader watches the latest message.
	state
		.timeline
		.insert(text_message(41), false, false)
		.unwrap();
	state.channels[0].last_message = Some(Id(41));
	for _ in 0..3 {
		labels = banner_frame(&ctx, &mut view, &mut state, vec![], false);
	}
	assert_eq!(
		view.unread_boundary,
		Some(Id(33)),
		"the divider stays at the first message that was unread on arrival"
	);
	assert!(
		!labels.iter().any(|(text, _)| text.contains("new message")),
		"a seen arrival must not revive the dismissed banner: {labels:?}"
	);
	assert_eq!(view.mark_read.take(), Some(Id(41)));
}

/// A synthetic DM with messages 11..=40 loaded and a read marker at `read`.
fn live_unread_channel(read: u64) -> State {
	let mut state = State {
		auth: client_core::auth::AuthState::Authenticated,
		gateway_connected: true,
		freshness: model::Freshness::Fresh,
		older_exhausted: true,
		selected: Some(Id(20)),
		channels: vec![model::Channel {
			id: Id(20),
			guild: None,
			parent_id: None,
			position: 0,
			name: "Synthetic live conversation".into(),
			kind: 1,
			recipients: vec![],
			member_list_id: None,
			tags: None,
			message_count: None,
			icon: None,
			last_message: Some(Id(40)),
		}],
		..Default::default()
	};
	for id in 11..=40 {
		state
			.timeline
			.insert(text_message(id), false, false)
			.unwrap();
	}
	set_read_marker(&mut state, read, 1);
	state
}

fn set_read_marker(state: &mut State, read: u64, version: u64) {
	state
		.apply_read_state(client_core::read_state::Event::Snapshot {
			entries: Some(vec![(Id(20), Some(Id(read)), 0)]),
			version: Some(version),
			partial: false,
		})
		.unwrap();
}

fn arrive(state: &mut State, id: u64) {
	if state.timeline.get(Id(id)).is_none() {
		state
			.timeline
			.insert(text_message(id), false, false)
			.unwrap();
	}
	state.channels[0].last_message = Some(Id(id));
	state.revision += 1;
}

fn plain(labels: &[(String, egui::Rect)]) -> Vec<String> {
	labels
		.iter()
		.map(|(text, _)| text.replace(['\u{2068}', '\u{2069}'], ""))
		.collect()
}

fn click_at(ctx: &egui::Context, view: &mut TimelineView, state: &mut State, pos: egui::Pos2) {
	for pressed in [true, false] {
		banner_frame(
			ctx,
			view,
			state,
			vec![
				egui::Event::PointerMoved(pos),
				egui::Event::PointerButton {
					pos,
					button: egui::PointerButton::Primary,
					pressed,
					modifiers: egui::Modifiers::NONE,
				},
			],
			false,
		);
	}
}

#[test]
fn arrivals_at_a_focused_live_edge_are_read_without_a_banner() {
	let ctx = egui::Context::default();
	let mut state = live_unread_channel(40);
	let mut view = TimelineView::default();
	settle_banner(&ctx, &mut view, &mut state);
	assert!(view.following && !view.hold_read_ack);
	for (version, id) in [(2, 41), (3, 42), (4, 43)] {
		if id == 42 {
			// A tall arrival is measured after it lands; the reader still follows it.
			let mut tall = text_message(id);
			tall.content = "Synthetic tall live row\n\n".repeat(30);
			state.timeline.insert(tall, false, false).unwrap();
		}
		arrive(&mut state, id);
		for _ in 0..4 {
			let labels = plain(&banner_frame(&ctx, &mut view, &mut state, vec![], false));
			assert!(
				!labels
					.iter()
					.any(|text| text == "Mark as read" || text.contains("new message")),
				"a watched arrival raised the unread banner: {labels:?}"
			);
			assert!(
				view.following && view.present_control.is_none(),
				"{labels:?}"
			);
		}
		assert_eq!(
			view.mark_read.take(),
			Some(Id(id)),
			"the arrival is acknowledged"
		);
		set_read_marker(&mut state, id, version);
	}
	assert_eq!(
		view.unread_boundary, None,
		"watched arrivals add no divider"
	);
}

#[test]
fn marking_read_resets_the_banner_and_later_arrivals_stay_read_at_the_bottom() {
	let ctx = egui::Context::default();
	let mut state = live_unread_channel(32);
	let mut view = TimelineView::default();
	let labels = settle_banner(&ctx, &mut view, &mut state);
	assert!(
		plain(&labels)
			.iter()
			.any(|text| text.starts_with("8 new messages since")),
		"{labels:?}"
	);
	let pos = labels
		.iter()
		.find(|(text, _)| text == "Mark as read")
		.map(|(_, rect)| rect.center())
		.expect("the unread banner offers Mark as read");
	click_at(&ctx, &mut view, &mut state, pos);
	assert_eq!(view.mark_channel_read.take(), Some(Id(20)));
	// A message arrives before the acknowledgement round trip completes, and another after.
	arrive(&mut state, 41);
	let labels = plain(&settle_banner(&ctx, &mut view, &mut state));
	assert!(
		!labels.iter().any(|text| text == "Mark as read"),
		"an arrival revived the read banner: {labels:?}"
	);
	set_read_marker(&mut state, 41, 2);
	view.mark_read = None;
	for (version, id) in [(3, 42), (4, 43)] {
		arrive(&mut state, id);
		let labels = plain(&settle_banner(&ctx, &mut view, &mut state));
		assert!(
			!labels
				.iter()
				.any(|text| text == "Mark as read" || text.contains("new message")),
			"an arrival at the bottom revived the banner: {labels:?}"
		);
		assert_eq!(view.mark_read.take(), Some(Id(id)));
		set_read_marker(&mut state, id, version);
	}
}

#[test]
fn arrivals_while_scrolled_up_count_only_unseen_messages_and_offer_the_way_down() {
	let ctx = egui::Context::default();
	let mut state = live_unread_channel(32);
	let mut view = TimelineView::default();
	settle_banner(&ctx, &mut view, &mut state);
	// Read down to the live edge: the section is acknowledged and its banner leaves.
	banner_frame(
		&ctx,
		&mut view,
		&mut state,
		vec![
			egui::Event::PointerMoved(egui::pos2(450.0, 300.0)),
			egui::Event::MouseWheel {
				unit: egui::MouseWheelUnit::Point,
				delta: egui::vec2(0.0, -80.0),
				modifiers: egui::Modifiers::NONE,
				phase: egui::TouchPhase::Move,
				source: egui::MouseWheelSource::Unknown,
			},
		],
		false,
	);
	assert_eq!(view.mark_read.take(), Some(Id(40)));
	set_read_marker(&mut state, 40, 2);
	settle_banner(&ctx, &mut view, &mut state);
	// Scroll a screen up, then two messages arrive out of sight.
	let scroll_up = |view: &mut TimelineView, state: &mut State| {
		for _ in 0..4 {
			let total = view.rows.iter().map(|(_, height)| height).sum::<f32>();
			let offset = (total - 600.0 - 400.0).max(0.0);
			let (index, _, top) = visible_range(&view.rows, offset, offset);
			view.following = false;
			view.jump = false;
			view.anchor = Some((view.rows[index].0, offset - top));
			view.revision = u64::MAX;
			banner_frame(&ctx, view, state, vec![], false);
		}
	};
	scroll_up(&mut view, &mut state);
	assert!(!view.following);
	assert!(view.present_control.is_none(), "nothing new below yet");
	arrive(&mut state, 41);
	arrive(&mut state, 42);
	scroll_up(&mut view, &mut state);
	let labels = plain(&banner_frame(&ctx, &mut view, &mut state, vec![], false));
	assert!(
		labels
			.iter()
			.any(|text| text.starts_with("2 new messages since")),
		"the banner counts only the unseen arrivals: {labels:?}"
	);
	assert_eq!(
		view.unread_boundary,
		Some(Id(41)),
		"unseen arrivals start a new section"
	);
	assert!(
		labels.iter().any(|text| text == "2 new messages"),
		"the way down names the unseen arrivals: {labels:?}"
	);
	assert!(view.mark_read.is_none(), "unseen arrivals stay unread");
	let pos = view.present_control.expect("a way back down").center();
	click_at(&ctx, &mut view, &mut state, pos);
	for _ in 0..30 {
		banner_frame(&ctx, &mut view, &mut state, vec![], false);
	}
	assert!(view.following && view.present_control.is_none());
	assert_eq!(
		view.mark_read.take(),
		Some(Id(42)),
		"reaching the bottom reads them"
	);
	set_read_marker(&mut state, 42, 3);
	let labels = plain(&settle_banner(&ctx, &mut view, &mut state));
	assert!(
		!labels
			.iter()
			.any(|text| text == "Mark as read" || text.contains("new message")),
		"reaching the bottom reset the banner: {labels:?}"
	);
}

#[test]
fn auto_read_requires_focused_latest_and_does_not_retry_failed_marker() {
	let mut state = State {
		auth: client_core::auth::AuthState::Authenticated,
		gateway_connected: true,
		freshness: model::Freshness::Fresh,
		selected: Some(Id(20)),
		channels: vec![model::Channel {
			id: Id(20),
			guild: None,
			parent_id: None,
			position: 0,
			name: "Synthetic DM".into(),
			kind: 1,
			recipients: vec![],
			member_list_id: None,
			tags: None,
			message_count: None,
			icon: None,
			last_message: Some(Id(1)),
		}],
		..Default::default()
	};
	state
		.timeline
		.insert(text_message(1), false, false)
		.unwrap();
	let ctx = egui::Context::default();
	let mut view = TimelineView::default();
	let mut avatars = crate::avatars::Avatars::default();
	let mut frame = |view: &mut TimelineView, state: &mut State, focused| {
		ctx.run_ui(
			egui::RawInput {
				focused,
				..Default::default()
			},
			|ui| {
				view.show(
					ui,
					state,
					&mut None,
					&mut None,
					(
						&mut avatars,
						&mut crate::profiles::ProfileSession::default(),
					),
					None,
				);
			},
		)
		.drop_without_applying_deltas();
	};
	frame(&mut view, &mut state, false);
	assert!(view.mark_read.is_none());
	frame(&mut view, &mut state, true);
	assert_eq!(view.mark_read.take(), Some(Id(1)));
	frame(&mut view, &mut state, true);
	assert!(view.mark_read.is_none());
	state.channels[0].last_message = Some(Id(3));
	state
		.timeline
		.insert(text_message(2), false, false)
		.unwrap();
	state.revision += 1;
	state.history_before = Some(Id(2));
	frame(&mut view, &mut state, true);
	assert!(
		view.mark_read.is_none(),
		"Historical window is not the latest message"
	);
	// The latest page is the live edge; latest metadata beyond it outlived a deletion.
	state.history_before = None;
	state.revision += 1;
	frame(&mut view, &mut state, true);
	assert_eq!(view.mark_read.take(), Some(Id(3)));
}
#[test]
fn underestimated_leading_row_does_not_hide_history_or_inflate_scroll_extent() {
	fn contains_final_row(shape: &egui::Shape) -> bool {
		match shape {
			egui::Shape::Text(text) => text.galley.job.text.contains("Visible final row"),
			egui::Shape::Vec(shapes) => shapes.iter().any(contains_final_row),
			_ => false,
		}
	}

	let mut state = State {
		selected: Some(Id(20)),
		revision: 1,
		demo: true,
		..Default::default()
	};
	for id in 1..=4 {
		let mut message = text_message(id);
		message.content = if id == 1 {
			"Tall leading row\n".repeat(80)
		} else if id == 4 {
			"Visible final row".into()
		} else {
			"Visible anchor row".into()
		};
		state.timeline.insert(message, false, false).unwrap();
	}
	let ctx = egui::Context::default();
	crate::design::apply(&ctx);
	let mut view = TimelineView::default();
	let mut avatars = crate::avatars::Avatars::default();
	let mut frame_number = 0;
	let mut frame = |view: &mut TimelineView, state: &mut State| {
		frame_number += 1;
		ctx.run_ui(
			egui::RawInput {
				time: Some(f64::from(frame_number) / 60.0),
				screen_rect: Some(egui::Rect::from_min_size(
					egui::Pos2::ZERO,
					egui::vec2(900.0, 600.0),
				)),
				..Default::default()
			},
			|ui| {
				view.show(
					ui,
					state,
					&mut None,
					&mut None,
					(
						&mut avatars,
						&mut crate::profiles::ProfileSession::default(),
					),
					None,
				)
			},
		)
	};
	for _ in 0..8 {
		frame(&mut view, &mut state).drop_without_applying_deltas();
	}

	// Force a severe underestimate without invalidating the row key, as can
	// happen when content geometry changes independently of its message data.
	let key = row_key(
		state.timeline.get(Id(1)).unwrap(),
		None,
		view.unread_boundary,
		&state,
	);
	view.heights.insert(Id(1), (key, 76.0));
	view.following = false;
	// The extra short row before the anchor also catches premature cutoff while
	// the leading measurement cursor is still below the visible viewport.
	view.anchor = Some((Id(3), 5.0));
	view.revision = u64::MAX;
	let output = frame(&mut view, &mut state);
	let final_visible = output
		.shapes
		.iter()
		.any(|shape| shape.clip_rect.is_positive() && contains_final_row(&shape.shape));
	output.drop_without_applying_deltas();
	assert!(
		view.heights[&Id(1)].1 > 600.0,
		"Fixture must measure a tall leading row"
	);
	assert!(
		final_visible,
		"Leading measurement must not blank the visible rows"
	);
	assert!(
		view.following,
		"The compensated short content must reach its real bottom; hidden leading bounds must not create phantom scroll space"
	);
}

#[test]
fn wheel_scrolling_keeps_visible_messages_stable_during_measurement() {
	fn texts(shape: &egui::Shape, out: &mut BTreeMap<String, f32>) {
		match shape {
			egui::Shape::Text(text) if text.galley.job.text.starts_with("Row ") => {
				out.insert(text.galley.job.text.clone(), text.pos.y);
			}
			egui::Shape::Vec(shapes) => {
				for shape in shapes {
					texts(shape, out);
				}
			}
			_ => {}
		}
	}
	let mut worst_error = 0.0_f32;
	for width in [900.0, 360.0] {
		let mut state = State {
			selected: Some(Id(20)),
			revision: 1,
			demo: true,
			..Default::default()
		};
		for id in 1..=500 {
			let mut message = text_message(id);
			message.content = format!("Row {id}: {}", message.content);
			if id % 7 == 0 {
				message
					.content
					.push_str(&" Long wrapping content.".repeat(24));
			}
			state.timeline.insert(message, false, false).unwrap();
		}
		let ctx = egui::Context::default();
		crate::design::apply(&ctx);
		let mut view = TimelineView {
			instant_scrolling: true,
			..Default::default()
		};
		let mut avatars = crate::avatars::Avatars::default();
		let mut frame_number = 0;
		let mut frame = |view: &mut TimelineView, delta: f32| {
			frame_number += 1;
			let output = ctx.run_ui(
				egui::RawInput {
					time: Some(f64::from(frame_number) / 60.0),
					screen_rect: Some(egui::Rect::from_min_size(
						egui::Pos2::ZERO,
						egui::vec2(width, 600.0),
					)),
					events: vec![
						egui::Event::PointerMoved(egui::pos2(150.0, 200.0)),
						egui::Event::MouseWheel {
							unit: egui::MouseWheelUnit::Point,
							delta: egui::vec2(0.0, delta),
							modifiers: egui::Modifiers::NONE,
							phase: egui::TouchPhase::Move,
							source: egui::MouseWheelSource::Unknown,
						},
					],
					..Default::default()
				},
				|ui| {
					crate::scroll::apply_preferences(
						ui.ctx(),
						model::ReadingPreferences {
							smooth_scrolling: false,
							..Default::default()
						},
					);
					view.show(
						ui,
						&mut state,
						&mut None,
						&mut None,
						(
							&mut avatars,
							&mut crate::profiles::ProfileSession::default(),
						),
						None,
					)
				},
			);
			let mut labels = BTreeMap::new();
			for shape in &output.shapes {
				if shape.clip_rect.is_positive() {
					texts(&shape.shape, &mut labels);
				}
			}
			output.drop_without_applying_deltas();
			labels
		};
		for _ in 0..8 {
			frame(&mut view, 0.0);
		}
		assert!(view.instant_scrolling);
		view.following = false;
		view.anchor = Some((Id(200), 5.0));
		view.revision = u64::MAX;
		for _ in 0..8 {
			frame(&mut view, 0.0);
		}
		let mut max_error = 0.0_f32;
		// Small point deltas bypass wheel smoothing; each presented frame must move
		// the same message by four points, including frames that discover new rows.
		for (delta, frames) in [(4.0, 120), (-4.0, 240), (0.0, 4)] {
			let mut previous = frame(&mut view, delta);
			let mut comparisons = 0;
			for _ in 0..frames {
				let current = frame(&mut view, delta);
				for (text, y) in &current {
					if (50.0..500.0).contains(y)
						&& let Some(before) = previous.get(text)
					{
						max_error = max_error.max((y - before - delta).abs());
						comparisons += 1;
					}
				}
				previous = current;
			}
			assert!(
				comparisons >= frames,
				"Every frame needs visible message evidence"
			);
		}
		println!("width={width}, maximum scroll displacement error={max_error:.3}pt");
		worst_error = worst_error.max(max_error);
	}
	assert!(
		worst_error < 1.0,
		"wheel movement must not bounce during reflow"
	);
}
#[test]
fn native_layout_virtualizes_preserves_anchor_and_jumps_after_scrolling() {
	for (width, dark) in [(900.0, true), (360.0, false)] {
		let mut state = State {
			selected: Some(Id(20)),
			revision: 1,
			demo: true,
			..Default::default()
		};
		for id in 1..=500 {
			state
				.timeline
				.insert(text_message(id), false, false)
				.unwrap();
		}
		let ctx = egui::Context::default();
		crate::design::apply(&ctx);
		ctx.set_visuals(if dark {
			egui::Visuals::dark()
		} else {
			egui::Visuals::light()
		});
		let mut view = TimelineView::default();
		let mut avatars = crate::avatars::Avatars::default();
		let mut render = |view: &mut TimelineView, state: &mut State| {
			ctx.run_ui(
				egui::RawInput {
					screen_rect: Some(egui::Rect::from_min_size(
						egui::Pos2::ZERO,
						egui::vec2(width, 600.0),
					)),
					..Default::default()
				},
				|ui| {
					view.show(
						ui,
						state,
						&mut None,
						&mut None,
						(
							&mut avatars,
							&mut crate::profiles::ProfileSession::default(),
						),
						None,
					);
				},
			)
			.drop_without_applying_deltas();
		};
		for _ in 0..8 {
			render(&mut view, &mut state);
		}
		assert!(view.following);
		assert!(
			view.heights.len() < 60,
			"Only visible rows and overscan are measured, got {}",
			view.heights.len()
		);
		state
			.timeline
			.insert(text_message(501), false, false)
			.unwrap();
		state.revision += 1;
		render(&mut view, &mut state);
		assert!(
			view.following,
			"An arriving message must keep the live edge sticky"
		);
		view.following = false;
		view.anchor = Some((Id(200), 5.0));
		view.revision = u64::MAX;
		for _ in 0..8 {
			render(&mut view, &mut state);
		}
		assert!(!view.following);
		let anchor = view.anchor.unwrap();
		assert_eq!(anchor.0, Id(200));
		// A newly measured leading row while browsing must not opt into the
		// bottom restoration used for a following layout retry.
		let (key, height) = view.heights[&Id(199)];
		assert!(height > 1.0);
		let reflows = view.reflow_frames;
		view.heights.insert(Id(199), (key, 1.0));
		view.revision = u64::MAX;
		render(&mut view, &mut state);
		assert!(view.reflow_frames > reflows);
		assert!(!view.following && !view.jump);
		assert_eq!(view.anchor, Some(anchor));
		crate::MessagingUi::default().apply_reading_preferences(
			&ctx,
			model::ReadingPreferences {
				zoom_percent: 125,
				..Default::default()
			},
		);
		for _ in 0..8 {
			render(&mut view, &mut state);
		}
		assert_eq!(
			view.anchor.unwrap().0,
			anchor.0,
			"Reading zoom preserves the anchored message"
		);
		state.timeline.insert(text_message(0), false, true).unwrap();
		state.revision += 1;
		for _ in 0..4 {
			render(&mut view, &mut state);
		}
		assert_eq!(view.anchor.unwrap().0, anchor.0);
		state.set_preserve_deleted_messages(true);
		state.timeline.delete(anchor.0).unwrap();
		state.revision += 1;
		for _ in 0..4 {
			render(&mut view, &mut state);
		}
		assert_eq!(
			view.anchor.unwrap().0,
			anchor.0,
			"Deleting the anchored row keeps that message visible"
		);
		assert!(view.heights.contains_key(&anchor.0));
		view.jump = true;
		view.following = true;
		for _ in 0..8 {
			render(&mut view, &mut state);
		}
		assert!(
			view.following,
			"Explicit jump must override persisted scroll state"
		);
	}
}
#[test]
fn switching_cached_chats_keeps_message_positions_stable() {
	for (width, count) in [(900.0, 2), (360.0, 50)] {
		let mut state = test_support::demo_state();
		let ctx = egui::Context::default();
		crate::design::apply(&ctx);
		let mut view = TimelineView::default();
		let mut avatars = crate::avatars::Avatars::default();
		let mut render = |state: &mut State, events: Vec<egui::Event>| {
			let output = ctx.run_ui(
				egui::RawInput {
					events,
					screen_rect: Some(egui::Rect::from_min_size(
						egui::Pos2::ZERO,
						egui::vec2(width, 480.0),
					)),
					..Default::default()
				},
				|ui| {
					view.show(
						ui,
						state,
						&mut None,
						&mut None,
						(
							&mut avatars,
							&mut crate::profiles::ProfileSession::default(),
						),
						None,
					)
				},
			);
			let y = output.shapes.iter().find_map(|shape| match &shape.shape {
				egui::Shape::Text(text) if text.galley.text().contains("Switch anchor") => {
					Some(text.pos.y)
				}
				_ => None,
			});
			output.drop_without_applying_deltas();
			(
				y,
				view.scroll_offset,
				view.following,
				view.hold_read_ack,
				view.anchor,
			)
		};
		for channel in [Id(20), Id(21)] {
			state.select(channel);
			state.history(None);
			let messages = (0..count)
				.map(|index| {
					let mut message = text_message(1000 * channel.0 + index);
					message.channel = channel;
					message.content = if index == count - 1 {
						"Switch anchor".into()
					} else {
						"A wrapped synthetic message with different measured and estimated heights. ".repeat(3)
					};
					message
				})
				.collect();
			state.apply(client_core::Envelope {
				generation: state.generation,
				event: client_core::Event::History {
					channel,
					request: state.request,
					older: false,
					messages,
				},
			});
			for _ in 0..6 {
				render(&mut state, vec![]);
			}
		}
		for channel in [Id(20), Id(21), Id(20)] {
			assert!(matches!(
				state.select(channel),
				Some(client_core::Command::History { .. })
			));
			assert!(state.history_pending);
			let first = render(&mut state, vec![])
				.0
				.expect("cached switch must paint last message");
			for _ in 0..4 {
				let next = render(&mut state, vec![])
					.0
					.expect("settled chat must paint last message");
				assert!(
					(first - next).abs() <= 1.0,
					"cached switch moved from {first} to {next} at width {width}"
				);
			}
			let messages = state.timeline.iter().cloned().collect();
			state.apply(client_core::Envelope {
				generation: state.generation,
				event: client_core::Event::History {
					channel,
					request: state.request,
					older: false,
					messages,
				},
			});
			let refreshed = render(&mut state, vec![])
				.0
				.expect("refreshed chat must paint last message");
			assert!(
				(first - refreshed).abs() <= 1.0,
				"refresh moved from {first} to {refreshed} at width {width}"
			);
		}
		if count == 50 {
			let (_, bottom, _, _, _) = render(&mut state, vec![]);
			let up = vec![
				egui::Event::PointerMoved(egui::pos2(width / 2.0, 240.0)),
				egui::Event::MouseWheel {
					unit: egui::MouseWheelUnit::Point,
					delta: egui::vec2(0.0, 4_000.0),
					modifiers: egui::Modifiers::NONE,
					phase: egui::TouchPhase::Move,
					source: egui::MouseWheelSource::Unknown,
				},
			];
			let mut left = bottom;
			let mut pinned = None;
			for _ in 0..6 {
				let frame = render(&mut state, up.clone());
				left = frame.1;
				pinned = frame.4;
			}
			let (pinned_id, _) = pinned.expect("scrolled channel has an anchor");
			assert!(
				left + 200.0 < bottom,
				"scroll left the live edge at {left}, bottom was {bottom}"
			);
			state.select(Id(21));
			render(&mut state, vec![]);
			assert!(
				state.select(Id(20)).is_none(),
				"a parked page scrolls locally"
			);
			let mut back = (None, 0.0, true, false, None);
			for _ in 0..8 {
				back = render(&mut state, vec![]);
			}
			assert_eq!(back.4.map(|(id, _)| id), Some(pinned_id));
			assert!(
				(back.1 - left).abs() <= 1.0,
				"loaded return moved from {left} to {}",
				back.1
			);
			assert!(!back.2 && !back.3);
			state.select(Id(21));
			render(&mut state, vec![]);
			state.clear_cached_history();
			let command = state.select(Id(20));
			let client_core::Command::History {
				before: None,
				after: Some(after),
				..
			} = command.expect("an evicted page requests history")
			else {
				panic!("evicted return did not request the page after the pinned message");
			};
			let saved = state
				.reading(Id(20))
				.expect("evicted channel keeps its cursor");
			let pinned_id = saved.message.expect("evicted cursor names a message");
			assert_eq!(after.0, pinned_id.0 - 1);
			let pinned_inset = saved.inset;
			let messages = (0..40)
					.map(|index| {
						let mut message = text_message(pinned_id.0 + index);
						message.channel = Id(20);
						message.content = "A wrapped synthetic message with different measured and estimated heights. ".repeat(3);
						message
					})
					.collect();
			state.apply(client_core::Envelope {
				generation: state.generation,
				event: client_core::Event::History {
					channel: Id(20),
					request: state.request,
					older: false,
					messages,
				},
			});
			let mut back = (None, 0.0, true, false, None);
			for _ in 0..8 {
				back = render(&mut state, vec![]);
			}
			assert_eq!(back.4.map(|(id, _)| id), Some(pinned_id));
			assert!((back.1 - pinned_inset).abs() <= 1.0);
			assert!(!back.2 && !back.3);
		}
	}
}

#[test]
fn resident_preview_renders_only_selected_rows_while_revalidating() {
	fn collect(shape: &egui::Shape, labels: &mut Vec<String>) {
		match shape {
			egui::Shape::Text(text) => labels.push(text.galley.job.text.clone()),
			egui::Shape::Vec(shapes) => {
				for shape in shapes {
					collect(shape, labels);
				}
			}
			_ => {}
		}
	}
	for (width, dark) in [(900.0, true), (360.0, false)] {
		for deleted_only in [false, true] {
			let mut state = test_support::demo_state();
			state.timeline.clear();
			state.history(None);
			let messages = (500..550)
				.map(|id| {
					let mut message = text_message(id);
					message.content = format!("Resident alpha row {id}");
					message
				})
				.collect();
			state.apply(client_core::Envelope {
				generation: state.generation,
				event: client_core::Event::History {
					channel: Id(20),
					request: state.request,
					older: false,
					messages,
				},
			});
			if deleted_only {
				state.set_preserve_deleted_messages(true);
				state.apply(client_core::Envelope {
					generation: state.generation,
					event: client_core::Event::DeleteBulk {
						channel: Id(20),
						ids: (500..550).map(Id).collect(),
					},
				});
			}
			let expected: Vec<_> = state.timeline.row_ids().collect();
			assert_eq!(expected.len(), 50);
			let ctx = egui::Context::default();
			crate::design::apply(&ctx);
			ctx.set_visuals(if dark {
				egui::Visuals::dark()
			} else {
				egui::Visuals::light()
			});
			let mut view = TimelineView::default();
			let mut avatars = crate::avatars::Avatars::default();
			let mut render = |view: &mut TimelineView, state: &mut State| {
				let output = ctx.run_ui(
					egui::RawInput {
						screen_rect: Some(egui::Rect::from_min_size(
							egui::Pos2::ZERO,
							egui::vec2(width, 480.0),
						)),
						..Default::default()
					},
					|ui| {
						view.show(
							ui,
							state,
							&mut None,
							&mut None,
							(
								&mut avatars,
								&mut crate::profiles::ProfileSession::default(),
							),
							None,
						);
						assert!(ui.min_rect().right() <= ui.max_rect().right() + 1.0);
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
						))
				);
				let mut labels = vec![];
				for shape in &output.shapes {
					collect(&shape.shape, &mut labels);
				}
				output.drop_without_applying_deltas();
				labels
			};
			for _ in 0..6 {
				render(&mut view, &mut state);
			}
			assert!(matches!(
				state.select(Id(21)),
				Some(client_core::Command::History {
					channel: Id(21),
					before: None,
					..
				})
			));
			let labels = render(&mut view, &mut state);
			assert!(view.rows.is_empty());
			assert!(!labels.iter().any(|text| text.contains("Resident alpha")));
			let mut beta = text_message(900);
			beta.channel = Id(21);
			beta.content = "Resident beta content".into();
			state.apply(client_core::Envelope {
				generation: state.generation,
				event: client_core::Event::History {
					channel: Id(21),
					request: state.request,
					older: false,
					messages: vec![beta],
				},
			});
			for _ in 0..3 {
				render(&mut view, &mut state);
			}
			assert_eq!(
				view.rows.iter().map(|(id, _)| *id).collect::<Vec<_>>(),
				vec![Id(900)]
			);
			assert!(matches!(
				state.select(Id(20)),
				Some(client_core::Command::History {
					channel: Id(20),
					before: None,
					..
				})
			));
			assert_eq!(state.freshness, model::Freshness::Loading);
			assert!(state.history_pending);
			assert_eq!(state.timeline.row_ids().collect::<Vec<_>>(), expected);
			for _ in 0..6 {
				render(&mut view, &mut state);
			}
			let labels = render(&mut view, &mut state);
			assert!(!labels.iter().any(|text| text.contains("Resident beta")));
			assert_eq!(
				view.rows.iter().map(|(id, _)| *id).collect::<Vec<_>>(),
				expected
			);
			assert!(
				view.rows
					.iter()
					.all(|(_, height)| height.is_finite() && *height > 0.0)
			);
			assert!(
				view.following,
				"Resident navigation starts at the latest loaded row"
			);
			assert!(
				view.mark_read.is_none(),
				"Unrevalidated resident rows must not acknowledge read state"
			);
			assert!(labels.iter().any(|text| text.contains("Resident alpha")));
			if deleted_only {
				assert!(state.timeline.is_empty());
				assert!(!labels.iter().any(|text| text == "Message deleted"));
			}
		}
	}
}

#[test]
fn mixed_height_virtualization_visits_only_viewport() {
	let rows: Vec<_> = (1..=500)
		.map(|id| (Id(id), if id % 2 == 0 { 100.0 } else { 40.0 }))
		.collect();
	let (start, end, top) = visible_range(&rows, 1000.0, 1500.0);
	assert!(start > 0);
	assert!(end - start < 12);
	assert!(top <= 1000.0);
	assert_eq!(visible_range(&[], 0.0, 100.0), (0, 0, 0.0));
	let neighbors = [(Id(1), 40.0), (Id(3), 100.0), (Id(4), 60.0)];
	assert_eq!(visible_range(&neighbors, 40.0, 100.0), (1, 2, 40.0));
	assert_eq!(anchor_offset(&neighbors, Id(2), 25.0), 40.0);
	assert_eq!(anchor_offset(&neighbors, Id(5), 25.0), 140.0);
	assert_eq!(anchor_offset(&neighbors, Id(3), 25.0), 65.0);
	assert_eq!(anchor_offset(&neighbors, Id(3), -25.0), 15.0);
	assert_eq!(anchor_offset(&neighbors, Id(3), -100.0), 0.0);
	assert_eq!(anchor_offset(&neighbors, Id(3), 200.0), 140.0);
	assert_eq!(anchor_offset(&[], Id(2), 25.0), 0.0);
}

fn overscan_frame(
	ctx: &egui::Context,
	view: &mut TimelineView,
	state: &mut State,
	avatars: &mut crate::avatars::Avatars,
	width: f32,
	events: Vec<egui::Event>,
) {
	ctx.run_ui(
		egui::RawInput {
			focused: true,
			events,
			screen_rect: Some(egui::Rect::from_min_size(
				egui::Pos2::ZERO,
				egui::vec2(width, 600.0),
			)),
			..Default::default()
		},
		|ui| {
			view.show(
				ui,
				state,
				&mut None,
				&mut None,
				(avatars, &mut crate::profiles::ProfileSession::default()),
				None,
			)
		},
	)
	.drop_without_applying_deltas();
}

fn overscan_state() -> State {
	let mut state = State {
		selected: Some(Id(20)),
		revision: 1,
		demo: true,
		..Default::default()
	};
	for id in 1..=500 {
		state
			.timeline
			.insert(text_message(id), false, false)
			.unwrap();
	}
	state
}

#[test]
#[ignore = "release performance workload"]
fn leading_overscan_benchmark() {
	for width in [900.0, 360.0] {
		let ctx = egui::Context::default();
		crate::design::apply(&ctx);
		let mut state = overscan_state();
		let mut view = TimelineView::default();
		let mut avatars = crate::avatars::Avatars::default();
		for _ in 0..10 {
			overscan_frame(&ctx, &mut view, &mut state, &mut avatars, width, vec![]);
		}
		view.following = false;
		view.anchor = Some((Id(250), 5.0));
		view.revision = u64::MAX;
		for _ in 0..10 {
			overscan_frame(&ctx, &mut view, &mut state, &mut avatars, width, vec![]);
		}
		for sample in 0..6 {
			let started = std::time::Instant::now();
			let mut rendered = 0;
			for _ in 0..1000 {
				overscan_frame(&ctx, &mut view, &mut state, &mut avatars, width, vec![]);
				rendered += view.leading_rendered;
			}
			println!(
				"width={width} sample={sample} elapsed_ms={} leading_rendered={rendered}",
				started.elapsed().as_secs_f64() * 1000.0
			);
		}
	}
}

#[test]
fn leading_overscan_reuses_only_current_uninteracted_text_measurements() {
	let ctx = egui::Context::default();
	crate::design::apply(&ctx);
	let mut state = overscan_state();
	let mut view = TimelineView::default();
	let mut avatars = crate::avatars::Avatars::default();
	for _ in 0..10 {
		overscan_frame(&ctx, &mut view, &mut state, &mut avatars, 900.0, vec![]);
	}
	view.following = false;
	view.anchor = Some((Id(250), 5.0));
	view.revision = u64::MAX;
	for width in [900.0, 360.0] {
		overscan_frame(&ctx, &mut view, &mut state, &mut avatars, width, vec![]);
		assert!(
			view.leading_rendered > 0,
			"New dimensions require measurement"
		);
		for _ in 0..10 {
			overscan_frame(&ctx, &mut view, &mut state, &mut avatars, width, vec![]);
		}
		assert_eq!(
			view.leading_rendered, 0,
			"Settled hidden text needs no layout"
		);
	}
	// Pointer selection must retain the complete label registration path.
	for pressed in [true, false] {
		overscan_frame(
			&ctx,
			&mut view,
			&mut state,
			&mut avatars,
			360.0,
			vec![egui::Event::PointerButton {
				pos: egui::pos2(10.0, 10.0),
				button: egui::PointerButton::Primary,
				pressed,
				modifiers: egui::Modifiers::NONE,
			}],
		);
		assert!(view.leading_rendered > 0);
	}
	overscan_frame(&ctx, &mut view, &mut state, &mut avatars, 360.0, vec![]);
	assert!(
		view.leading_rendered > 0,
		"Retained selection or focus still needs registration"
	);
	ctx.plugin::<egui::text_selection::LabelSelectionState>()
		.lock()
		.clear_selection();
	ctx.memory_mut(|memory| {
		if let Some(id) = memory.focused() {
			memory.surrender_focus(id);
		}
	});
	let (anchor, _, _) = visible_range(&view.rows, view.scroll_offset, view.scroll_offset + 600.0);
	let id = view.rows[anchor - 1].0;
	let mut message = state.timeline.get(id).unwrap().clone();
	message.content = "A relative timestamp: <t:0:R>".into();
	state.timeline.insert(message, false, false).unwrap();
	state.revision += 1;
	overscan_frame(&ctx, &mut view, &mut state, &mut avatars, 360.0, vec![]);
	assert!(
		view.leading_rendered > 0,
		"State changes invalidate settled heights"
	);
	for _ in 0..10 {
		overscan_frame(&ctx, &mut view, &mut state, &mut avatars, 360.0, vec![]);
	}
	assert_eq!(
		view.leading_rendered, 1,
		"Only the dynamic leading row needs layout"
	);
	let (anchor, _, _) = visible_range(&view.rows, view.scroll_offset, view.scroll_offset + 600.0);
	for (id, height) in &view.rows[anchor..] {
		if view.measured_rows.contains(id) {
			assert_eq!(
				*height, view.heights[id].1,
				"Mixed reuse must preserve row alignment"
			);
		}
	}
}

#[test]
fn deleted_only_timeline_keeps_content_without_service_actions() {
	fn texts(shape: &egui::Shape, out: &mut Vec<String>) {
		match shape {
			egui::Shape::Text(text) => out.push(text.galley.job.text.clone()),
			egui::Shape::Vec(shapes) => {
				for shape in shapes {
					texts(shape, out);
				}
			}
			_ => {}
		}
	}
	for (width, dark) in [(240.0, false), (600.0, true)] {
		let mut state = test_support::demo_state();
		state.read_state.reset();
		state.timeline.clear();
		let mut message = text_message(42);
		message.channel = state.selected.unwrap();
		message.author.name = "Deleted synthetic author".into();
		message.content = "||Deleted synthetic body||".into();
		state
			.timeline
			.insert(message.clone(), false, false)
			.unwrap();
		let ctx = egui::Context::default();
		ctx.set_visuals(if dark {
			egui::Visuals::dark()
		} else {
			egui::Visuals::light()
		});
		let mut view = TimelineView::default();
		let mut avatars = crate::avatars::Avatars::default();
		let mut render = |view: &mut TimelineView, state: &mut State| {
			let output = ctx.run_ui(
				egui::RawInput {
					screen_rect: Some(egui::Rect::from_min_size(
						egui::Pos2::ZERO,
						egui::vec2(width, 480.0),
					)),
					..Default::default()
				},
				|ui| {
					view.show(
						ui,
						state,
						&mut None,
						&mut None,
						(
							&mut avatars,
							&mut crate::profiles::ProfileSession::default(),
						),
						None,
					);
					assert!(ui.min_rect().right() <= ui.max_rect().right() + 1.0);
				},
			);
			assert!(
				output
					.platform_output
					.commands
					.iter()
					.all(|command| matches!(command, egui::OutputCommand::TextSelectionSettled(_)))
			);
			let mut labels = vec![];
			for shape in &output.shapes {
				texts(&shape.shape, &mut labels);
			}
			output.drop_without_applying_deltas();
			labels
		};
		for _ in 0..3 {
			render(&mut view, &mut state);
		}
		view.revealed
			.insert(message.id, Revealed::new(&message, u32::MAX, true));
		view.viewing = Some((message.id, Id(9)));
		view.toolbar = Some((message.id, egui::Rect::EVERYTHING));
		state.set_preserve_deleted_messages(true);
		state.timeline.delete(message.id).unwrap();
		state.revision += 1;
		for _ in 0..3 {
			render(&mut view, &mut state);
		}
		let labels = render(&mut view, &mut state);
		assert!(state.timeline.is_empty());
		assert_eq!(state.timeline.row_count(), 1);
		assert!(state.timeline.get_display(message.id).is_some());
		assert!(!view.rows.is_empty());
		assert!(
			labels
				.iter()
				.any(|label| label.contains("Deleted synthetic author"))
		);
		assert!(
			labels
				.iter()
				.any(|label| label.contains("Deleted synthetic body"))
		);
		for text in ["Reply", "Open in Discord"] {
			assert!(
				!labels.iter().any(|label| label.contains(text)),
				"Deleted row exposed service action {text}"
			);
		}
		assert!(view.reaction.is_none());
		let selected = state.channel(state.selected.unwrap()).unwrap();
		assert_ne!(selected.last_message, Some(message.id));
		assert_eq!(view.mark_read, selected.last_message);
	}
}
#[test]
fn channel_rename_invalidates_offscreen_reference_heights() {
	check_channel_rename_heights();
}

fn check_channel_rename_heights() {
	let message = Message {
		poll: None,
		sticker_items: vec![],
		id: Id(1),
		channel: Id(2),
		author: model::User {
			id: Id(3),
			name: "Synthetic".into(),
			avatar: None,
			webhook: false,
			kind: Default::default(),
			discriminator: 0,
			primary_guild: None,
		},
		content: "<#4> ".repeat(12),
		author_nick: None,
		author_roles: vec![],
		mention_roles: vec![],
		mention_everyone: false,
		suppress_notifications: false,
		mentions: vec![],
		reactions: Some(vec![]),
		edited: false,
		edited_at: None,
		revision: 0,
		nonce: None,
		reply_to: None,
		kind: 0,
		reply_deleted: false,
		interaction: None,
		forwarded: false,
		unsupported: false,
		extra_content: Default::default(),
		components: vec![],
		application_id: None,
		ephemeral: false,
		flags: 0,
		embeds: vec![],
		embeds_suppressed: false,
		attachments: vec![],
	};
	let message_key = layout_key(&message);
	let mut tail = message.clone();
	tail.id = Id(2);
	tail.content = "ordinary text ".repeat(350);
	let mut state = State {
		demo: true,
		selected: Some(Id(2)),
		revision: 1,
		..Default::default()
	};
	state.channels.push(model::Channel {
		id: Id(4),
		guild: Some(Id(5)),
		name: "a".into(),
		kind: 0,
		parent_id: None,
		position: 0,
		recipients: vec![],
		member_list_id: None,
		tags: None,
		message_count: None,
		icon: None,
		last_message: None,
	});
	// Channel names are shown only with view and read permission.
	state.user = Some(model::User {
		id: Id(9),
		name: "Synthetic viewer".into(),
		avatar: None,
		webhook: false,
		kind: Default::default(),
		discriminator: 0,
		primary_guild: None,
	});
	state.guilds.push(model::Guild {
		id: Id(5),
		name: "Synthetic".into(),
		icon: None,
		emojis: None,
		stickers: None,
		default_message_notifications: None,
	});
	state
		.permissions
		.replace(test_support::permission_snapshot(&state))
		.unwrap();
	state.timeline.insert(message, false, false).unwrap();
	state.timeline.insert(tail, false, false).unwrap();
	let mut view = TimelineView {
		channel: state.selected,
		anchor: Some((Id(1), 0.0)),
		..Default::default()
	};
	let mut images = crate::avatars::Avatars::default();
	let context = egui::Context::default();
	let render =
		|view: &mut TimelineView, state: &mut State, images: &mut crate::avatars::Avatars| {
			context
				.run_ui(
					egui::RawInput {
						screen_rect: Some(egui::Rect::from_min_size(
							egui::Pos2::ZERO,
							egui::vec2(360.0, 300.0),
						)),
						..Default::default()
					},
					|ui| {
						view.show(
							ui,
							state,
							&mut None,
							&mut None,
							(images, &mut crate::profiles::ProfileSession::default()),
							None,
						)
					},
				)
				.drop_without_applying_deltas();
		};
	for _ in 0..3 {
		render(&mut view, &mut state, &mut images);
	}
	let short_height = view.heights[&Id(1)].1;
	state.apply(client_core::Envelope {
		generation: state.generation,
		event: client_core::Event::Message(test_support::message(1_000_000, Id(4))),
	});
	render(&mut view, &mut state, &mut images);
	assert_eq!(view.heights[&Id(1)].1, short_height);
	view.following = false;
	view.anchor = Some((Id(2), 400.0));
	view.revision = u64::MAX;
	for _ in 0..3 {
		render(&mut view, &mut state, &mut images);
	}
	assert_eq!(view.heights[&Id(1)].1, short_height);
	assert_eq!(view.anchor.unwrap().0, Id(2));
	state.apply(client_core::Envelope {
		generation: state.generation,
		event: client_core::Event::ChannelChanged(model::ChannelPatch {
			id: Id(4),
			name: model::Patch::Value("a-much-longer-channel-reference".into()),
			last_message: model::Patch::Absent,
			parent_id: model::Patch::Absent,
			position: model::Patch::Absent,
			kind: model::Patch::Absent,
			message_count: model::Patch::Absent,
			tags: model::Patch::Absent,
			icon: model::Patch::Absent,
		}),
	});
	assert_eq!(layout_key(state.timeline.get(Id(1)).unwrap()), message_key);
	render(&mut view, &mut state, &mut images);
	assert!(
		!view.heights.contains_key(&Id(1)),
		"An offscreen row must lose its old label-dependent height even though its message did not change"
	);
	view.following = false;
	view.anchor = Some((Id(1), 0.0));
	view.revision = u64::MAX;
	for _ in 0..3 {
		render(&mut view, &mut state, &mut images);
	}
	assert!(
		view.heights[&Id(1)].1 > short_height + 20.0,
		"The renamed references must be measured with their new wrapped labels"
	);
	assert!(images.take_requests().is_empty());
}

#[test]
fn same_id_revision_reset_does_not_reuse_reveal_or_height() {
	let mut message = Message {
		poll: None,
		sticker_items: vec![],
		reactions: Some(vec![]),
		id: Id(1),
		channel: Id(2),
		author: model::User {
			id: Id(3),
			name: "Synthetic".into(),
			avatar: None,
			webhook: false,
			kind: Default::default(),
			discriminator: 0,
			primary_guild: None,
		},
		content: "||old revealed content||".into(),
		edited: false,
		edited_at: None,
		revision: 0,
		nonce: None,
		reply_to: None,
		kind: 0,
		reply_deleted: false,
		interaction: None,
		forwarded: false,
		unsupported: false,
		extra_content: Default::default(),
		components: vec![],
		application_id: None,
		ephemeral: false,
		flags: 0,
		embeds: vec![],
		attachments: vec![],
		author_nick: None,
		author_roles: vec![],
		mention_roles: vec![],
		mention_everyone: false,
		suppress_notifications: false,
		mentions: Vec::new(),
		embeds_suppressed: false,
	};
	let mut view = TimelineView {
		channel: Some(Id(2)),
		..Default::default()
	};
	view.revealed
		.insert(message.id, Revealed::new(&message, u32::MAX, true));
	view.heights
		.insert(message.id, (layout_key(&message), 4000.0));
	message.content = "||new concealed content||".into();
	let current_key = layout_key(&message);
	assert_ne!(view.heights[&message.id].0, current_key);
	let mut state = State {
		selected: Some(Id(2)),
		revision: 1,
		..Default::default()
	};
	state.timeline.insert(message, false, false).unwrap();
	let context = egui::Context::default();
	// Match dimensions so this specifically exercises content invalidation, not resize.
	let output = context.run_ui(Default::default(), |ui| {
		view.width = ui.available_width();
		view.text_size = egui::TextStyle::Body.resolve(ui.style()).size;
		view.scale = ui.ctx().pixels_per_point();
		view.show(
			ui,
			&mut state,
			&mut None,
			&mut None,
			(
				&mut crate::avatars::Avatars::default(),
				&mut crate::profiles::ProfileSession::default(),
			),
			None,
		);
	});
	output.drop_without_applying_deltas();
	assert!(view.revealed.is_empty());
	assert_eq!(
		view.heights[&Id(1)].0,
		row_key(state.timeline.get(Id(1)).unwrap(), None, None, &state)
	);
	assert!(
		view.heights[&Id(1)].1 < 210.0,
		"A short concealed message must keep a compact row even in an unbounded scroll layout: {}",
		view.heights[&Id(1)].1
	);
}
#[test]
fn embed_cards_conceal_spoilers_and_invalidate_reveals_on_embed_only_edits() {
	fn painted_text(shape: &egui::Shape, text: &mut String) {
		match shape {
			egui::Shape::Text(value) => text.push_str(&value.galley.job.text),
			egui::Shape::Vec(shapes) => {
				for shape in shapes {
					painted_text(shape, text);
				}
			}
			_ => {}
		}
	}
	let mut message = Message {
		poll: None,
		sticker_items: vec![],
		reactions: Some(vec![]),
		id: Id(1),
		channel: Id(2),
		author: model::User {
			id: Id(3),
			name: "Synthetic".into(),
			avatar: None,
			webhook: false,
			kind: Default::default(),
			discriminator: 0,
			primary_guild: None,
		},
		content: "Ordinary text".into(),
		edited: false,
		edited_at: None,
		revision: 0,
		nonce: None,
		reply_to: None,
		kind: 0,
		reply_deleted: false,
		interaction: None,
		forwarded: false,
		unsupported: false,
		extra_content: Default::default(),
		components: vec![],
		application_id: None,
		ephemeral: false,
		flags: 0,
		attachments: vec![],
		author_nick: None,
		author_roles: vec![],
		mention_roles: vec![],
		mention_everyone: false,
		suppress_notifications: false,
		mentions: Vec::new(),
		embeds_suppressed: false,
		embeds: vec![model::Embed {
			kind: "rich".into(),
			title: Some("||Hidden title||".into()),
			description: Some("Embed description".into()),
			image: Some(model::EmbedMedia {
				url: Some("https://example.com/image.png".into()),
				width: 320,
				height: 120,
				..Default::default()
			}),
			..Default::default()
		}],
	};
	// A card near the viewport bottom retains its natural height.
	let ctx = egui::Context::default();
	let mut output = ctx.run_ui(
		egui::RawInput {
			screen_rect: Some(egui::Rect::from_min_size(
				egui::Pos2::ZERO,
				egui::vec2(480.0, 80.0),
			)),
			..Default::default()
		},
		|ui| {
			let mut profile = crate::profiles::ProfileSession::default();
			let _ = super::super::embeds::show(
				ui,
				&message,
				&mut FormatCache::default(),
				&mut crate::avatars::Avatars::default(),
				&mut None,
				&mut crate::attachments::DownloadUi::default(),
				&mut profile,
				&State {
					demo: true,
					..Default::default()
				},
				crate::design::MessageCardSurface::Conversation,
			);
			assert!(
				ui.min_rect().height() > 120.0,
				"card must fit its full image plus text even in an 80 pt viewport"
			);
		},
	);
	output.textures_delta.clear();
	let mut state = State {
		demo: true,
		selected: Some(Id(2)),
		..Default::default()
	};
	state
		.timeline
		.insert(message.clone(), false, false)
		.unwrap();
	let mut view = TimelineView {
		channel: state.selected,
		..Default::default()
	};
	let mut images = crate::avatars::Avatars::default();
	let ctx = egui::Context::default();
	let render =
		|view: &mut TimelineView, state: &mut State, images: &mut crate::avatars::Avatars| {
			let output = ctx.run_ui(
				egui::RawInput {
					screen_rect: Some(egui::Rect::from_min_size(
						egui::Pos2::ZERO,
						egui::vec2(900.0, 900.0),
					)),
					..Default::default()
				},
				|ui| {
					view.show(
						ui,
						state,
						&mut None,
						&mut None,
						(images, &mut crate::profiles::ProfileSession::default()),
						None,
					)
				},
			);
			assert!(
				output.platform_output.commands.is_empty(),
				"Rendering must not open external links"
			);
			let mut text = String::new();
			for shape in &output.shapes {
				painted_text(&shape.shape, &mut text);
			}
			output.drop_without_applying_deltas();
			text
		};
	render(&mut view, &mut state, &mut images);
	let concealed = render(&mut view, &mut state, &mut images);
	assert!(concealed.contains("Reveal spoiler"));
	assert!(!concealed.contains("Hidden title"));
	assert!(!concealed.contains("Embed description"));
	view.revealed
		.insert(message.id, Revealed::new(&message, u32::MAX, true));
	let revealed = render(&mut view, &mut state, &mut images);
	assert!(revealed.contains("Hidden title"));
	assert!(revealed.contains("Embed description"));
	assert!(
		images.take_requests().is_empty(),
		"Demo images never enqueue network requests"
	);
	let previous_key = layout_key(&message);
	message.embeds[0].title = Some("||Changed secret||".into());
	assert_ne!(previous_key, layout_key(&message));
	state.timeline.insert(message.clone(), true, false).unwrap();
	state.revision += 1;
	let changed = render(&mut view, &mut state, &mut images);
	assert!(view.revealed.is_empty());
	assert!(!changed.contains("Changed secret"));
	message.embeds[0].title = Some("Visible title".into());
	message.embeds_suppressed = true;
	state.timeline.insert(message.clone(), true, false).unwrap();
	state.revision += 1;
	let suppressed = render(&mut view, &mut state, &mut images);
	assert!(!suppressed.contains("Visible title"));
	assert!(!suppressed.contains("Embed description"));
	// Attachments are independent of SUPPRESS_EMBEDS, but never of spoiler consent.
	message.embeds.clear();
	message.content.clear();
	message.attachments = vec![model::Attachment {
		duration_ms: None,
		waveform: Vec::new(),
		id: Id(7),
		filename: "SPOILER_hidden.png".into(),
		description: None,
		content_type: Some("image/png".into()),
		size: 100,
		spoiler: true,
		media: model::EmbedMedia {
			url: Some("https://cdn.discordapp.com/attachments/2/7/hidden.png".into()),
			width: 320,
			height: 120,
			..Default::default()
		},
	}];
	assert!(message.attachments[0].is_image());
	state.demo = false; // Only collects image request keys; there is no network worker in this test.
	state.timeline.insert(message.clone(), true, false).unwrap();
	state.revision += 1;
	view.viewing = Some((message.id, Id(7)));
	let hidden = render(&mut view, &mut state, &mut images);
	assert!(!hidden.contains("SPOILER_hidden.png"));
	assert!(view.viewing.is_none());
	assert!(
		images
			.take_requests()
			.iter()
			.all(|key| !key.starts_with("media:")),
		"Hidden attachments must not request media; the visible author avatar is independent"
	);
	view.revealed
		.insert(message.id, Revealed::new(&message, u32::MAX, true));
	view.viewing = Some((message.id, Id(7)));
	render(&mut view, &mut state, &mut images); // Modal sizing pass precedes visible paint.
	let shown = render(&mut view, &mut state, &mut images);
	assert!(shown.contains("SPOILER_hidden.png"));
	assert!(shown.contains("Open in browser"));
	let requests = images.take_requests();
	assert!(!requests.is_empty() && requests.iter().all(|key| key.starts_with("media:")));
	assert!(requests.iter().any(|key| key.contains(":320x120:")));
	let previous_key = layout_key(&message);
	message.attachments[0].description = Some("Changed attachment".into());
	assert_ne!(previous_key, layout_key(&message));
	state.timeline.insert(message, true, false).unwrap();
	state.revision += 1;
	let hidden_again = render(&mut view, &mut state, &mut images);
	assert!(view.viewing.is_none() && view.revealed.is_empty());
	assert!(!hidden_again.contains("SPOILER_hidden.png"));
	assert!(images.take_requests().is_empty());
}

fn accesskit_labels(output: &egui::FullOutput) -> Vec<String> {
	output
		.platform_output
		.accesskit_update
		.as_ref()
		.into_iter()
		.flat_map(|update| update.nodes.iter())
		.filter_map(|(_, node)| node.label().or_else(|| node.value()))
		.map(str::to_owned)
		.collect()
}

fn label_ys(output: &egui::FullOutput) -> BTreeMap<String, f32> {
	fn walk(shape: &egui::Shape, out: &mut BTreeMap<String, f32>) {
		match shape {
			egui::Shape::Text(text) => {
				out.insert(text.galley.job.text.clone(), text.pos.y);
			}
			egui::Shape::Vec(shapes) => {
				for shape in shapes {
					walk(shape, out);
				}
			}
			_ => {}
		}
	}
	let mut labels = BTreeMap::new();
	for shape in &output.shapes {
		if shape.clip_rect.is_positive() {
			walk(&shape.shape, &mut labels);
		}
	}
	labels
}

#[test]
fn successive_deletes_keep_the_floor() {
	let ctx = egui::Context::default();
	crate::design::apply(&ctx);
	let mut state = channel_messages(20, 36);
	let boundary = 86_400_000_u64 << 22;
	let first = boundary - 24;
	state.timeline.clear();
	for (offset, id) in (first..first + 36).enumerate() {
		let mut message = text_message(id);
		message.channel = Id(20);
		message.content = format!("Row {}", offset + 1);
		state.timeline.insert(message, false, false).unwrap();
	}
	state.channels[0].last_message = Some(Id(first + 35));
	state.set_preserve_deleted_messages(true);
	let mut view = TimelineView::default();
	let mut frame = 0u32;
	let mut paint = |view: &mut TimelineView, state: &mut State| {
		frame += 1;
		paint_timeline(&ctx, view, state, frame)
	};
	let mut labels = BTreeMap::new();
	for _ in 0..6 {
		labels = paint(&mut view, &mut state);
	}
	let before: f32 = view.rows.iter().map(|(_, height)| height).sum();
	let before_y = labels["Row 36"];
	for id in first..first + 24 {
		state.timeline.delete(Id(id)).unwrap();
		state.revision += 1;
		labels = paint(&mut view, &mut state);
	}
	for _ in 0..4 {
		labels = paint(&mut view, &mut state);
	}
	let after: f32 = view.rows.iter().map(|(_, height)| height).sum();
	let end_y = labels["Row 36"];
	assert!(
		view.following && (after - before).abs() < 48.0 && (end_y - before_y).abs() < 24.0,
		"successive deletes moved the floor: y={before_y:.1}->{end_y:.1} content={before:.1}->{after:.1} offset={:.1}",
		view.scroll_offset
	);
	let previous = state.timeline.get_display(Id(boundary - 1)).unwrap();
	let successor = state.timeline.get_display(Id(boundary)).unwrap();
	assert!(!grouped(Some(previous), successor, None));
	view.following = false;
	view.jump = false;
	view.anchor = Some((Id(first), 0.0));
	view.revision = u64::MAX;
	for _ in 0..4 {
		labels = paint(&mut view, &mut state);
	}
	let first_day = labels
		.keys()
		.filter(|text| text.contains("January 1,"))
		.count();
	assert_eq!(first_day, 1, "successive deletes opened extra day headers");
	view.anchor = Some((Id(boundary), 0.0));
	view.revision = u64::MAX;
	for _ in 0..4 {
		labels = paint(&mut view, &mut state);
	}
	let next_day = labels
		.keys()
		.filter(|text| text.contains("January 2,"))
		.count();
	assert_eq!(next_day, 1, "successive deletes lost the day boundary");
}

/// Idle frames at the live edge. A moving label is a bounce the reader can see.
#[test]
fn idle_bottom_message_positions_stay_put() {
	for (label, count) in [("long", 80_u64), ("short", 4)] {
		let mut state = State {
			selected: Some(Id(20)),
			revision: 1,
			demo: true,
			older_exhausted: true,
			freshness: model::Freshness::Fresh,
			..Default::default()
		};
		for id in 1..=count {
			let mut message = text_message(id);
			message.content = format!(
				"Row {id}: https://example.com/{id} synthetic idle bottom {}",
				"extra wrapping text ".repeat(if id % 3 == 0 { 10 } else { 0 })
			);
			state.timeline.insert(message, false, false).unwrap();
		}
		let ctx = egui::Context::default();
		crate::design::apply(&ctx);
		let mut view = TimelineView::default();
		let mut avatars = crate::avatars::Avatars::default();
		let mut prev: Option<BTreeMap<String, f32>> = None;
		let mut moves = Vec::new();
		for frame in 0..24 {
			if frame == 16 {
				state.revision += 1;
			}
			let pointer = if frame >= 20 {
				vec![egui::Event::PointerMoved(egui::pos2(180.0, 520.0))]
			} else {
				vec![]
			};
			let output = ctx.run_ui(
				egui::RawInput {
					screen_rect: Some(egui::Rect::from_min_size(
						egui::Pos2::ZERO,
						egui::vec2(900.0, 600.0),
					)),
					time: Some(f64::from(frame) / 60.0),
					focused: true,
					events: pointer,
					..Default::default()
				},
				|ui| {
					view.show(
						ui,
						&mut state,
						&mut None,
						&mut None,
						(
							&mut avatars,
							&mut crate::profiles::ProfileSession::default(),
						),
						None,
					);
				},
			);
			let labels = label_ys(&output);
			let delay = output
				.viewport_output
				.values()
				.next()
				.map(|viewport| viewport.repaint_delay.as_secs_f32());
			if let Some(prev) = &prev {
				let mut worst = 0.0_f32;
				let mut sample = String::new();
				for (text, y) in &labels {
					if !text.starts_with("Row ") || !(80.0..560.0).contains(y) {
						continue;
					}
					if let Some(before) = prev.get(text) {
						let delta = (y - before).abs();
						if delta > worst {
							worst = delta;
							sample = format!("{text} {before:.2}->{y:.2}");
						}
					}
				}
				if worst > 0.5 {
					moves.push(format!(
							"f{frame} {worst:.2}px {sample} off={:.2} follow={} jump={} reflow={} consec={} repaint={delay:?}",
							view.scroll_offset,
							view.following,
							view.jump,
							view.reflow_frames,
							view.consecutive_reflows,
						));
				}
			}
			prev = Some(labels);
			output.drop_without_applying_deltas();
		}
		println!("{label} moves={}", moves.len());
		for line in &moves {
			println!("  {line}");
		}
		let late: Vec<_> = moves
			.iter()
			.filter(|line| {
				let frame: i32 = line
					.trim_start_matches('f')
					.split_whitespace()
					.next()
					.unwrap_or("0")
					.parse()
					.unwrap_or(0);
				frame >= 1
			})
			.cloned()
			.collect();
		assert!(late.is_empty(), "{label} moved after settle: {late:?}");
	}
}

fn channel_messages(channel: u64, count: u64) -> State {
	let mut state = State {
		selected: Some(Id(channel)),
		revision: 1,
		demo: true,
		older_exhausted: true,
		freshness: model::Freshness::Fresh,
		channels: vec![model::Channel {
			id: Id(channel),
			guild: None,
			parent_id: None,
			position: 0,
			name: "general".into(),
			kind: 1,
			recipients: vec![],
			member_list_id: None,
			tags: None,
			message_count: None,
			icon: None,
			last_message: (count > 0).then_some(Id(count)),
		}],
		..Default::default()
	};
	for id in 1..=count {
		let mut message = text_message(id);
		message.channel = Id(channel);
		message.content = format!("Row {id}");
		state.timeline.insert(message, false, false).unwrap();
	}
	state
}

fn paint_timeline(
	ctx: &egui::Context,
	view: &mut TimelineView,
	state: &mut State,
	frame: u32,
) -> BTreeMap<String, f32> {
	let mut avatars = crate::avatars::Avatars::default();
	let output = ctx.run_ui(
		egui::RawInput {
			screen_rect: Some(egui::Rect::from_min_size(
				egui::Pos2::ZERO,
				egui::vec2(900.0, 600.0),
			)),
			time: Some(f64::from(frame) / 60.0),
			focused: true,
			..Default::default()
		},
		|ui| {
			view.show(
				ui,
				state,
				&mut None,
				&mut None,
				(
					&mut avatars,
					&mut crate::profiles::ProfileSession::default(),
				),
				None,
			);
		},
	);
	let labels = label_ys(&output);
	output.drop_without_applying_deltas();
	labels
}

fn newest_y(labels: &BTreeMap<String, f32>, count: u64) -> Option<f32> {
	labels.get(&format!("Row {count}")).copied()
}

#[test]
fn owner_crown_paints_only_for_the_guild_owner_and_only_when_enabled() {
	let mut state = channel_messages(20, 0);
	// The only message is authored by the guild owner, and the second by someone who is not.
	let owner = Id(42);
	let mut message = text_message(1);
	message.channel = Id(20);
	message.author.id = owner;
	message.content = "Owner row".into();
	state.timeline.insert(message, false, false).unwrap();
	let mut other = text_message(2);
	other.channel = Id(20);
	other.author.id = Id(43);
	other.content = "Member row".into();
	state.timeline.insert(other, false, false).unwrap();
	// Move the channel into a guild and give the snapshot an owner, so the crown has a
	// real guild owner to match rather than "the channel has a guild".
	state.channels[0].guild = Some(Id(10));
	state.permissions.guilds.insert(
		Id(10),
		model::permissions::Guild {
			id: Id(10),
			owner: Some(owner),
			roles: None,
			member: None,
		},
	);
	let ctx = egui::Context::default();
	crate::design::apply(&ctx);
	// `painted` takes the state so each call borrows it only for that paint: the test changes the
	// guild owner between rounds, and a closure holding `&mut state` would conflict with that.
	let painted = |view: &mut TimelineView, state: &mut State| {
		let labels = paint_timeline(&ctx, view, state, 0);
		labels.keys().any(|label| label.contains('♛'))
	};
	let mut view = TimelineView::default();
	for _ in 0..3 {
		painted(&mut view, &mut state);
	}
	assert!(
		!painted(&mut view, &mut state),
		"disabled must not crown anyone"
	);
	view.force_owner_crown = true;
	for _ in 0..3 {
		painted(&mut view, &mut state);
	}
	assert!(
		painted(&mut view, &mut state),
		"the owner's row carries the crown"
	);
	// The crown marks the owner, not every message in a guild.
	state.permissions.guilds.get_mut(&Id(10)).unwrap().owner = Some(Id(43));
	for _ in 0..3 {
		painted(&mut view, &mut state);
	}
	assert!(
		painted(&mut view, &mut state),
		"the new owner's row carries the crown"
	);
	state.permissions.guilds.get_mut(&Id(10)).unwrap().owner = None;
	for _ in 0..3 {
		painted(&mut view, &mut state);
	}
	assert!(
		!painted(&mut view, &mut state),
		"a guild with no known owner has no owner to crown"
	);
}

#[test]
fn arriving_messages_keep_the_live_edge_in_view() {
	let ctx = egui::Context::default();
	crate::design::apply(&ctx);
	let mut state = channel_messages(21, 48);
	let mut view = TimelineView::default();
	let mut settled = None;
	for frame in 0..8 {
		settled = newest_y(&paint_timeline(&ctx, &mut view, &mut state, frame), 48);
	}
	let settled = settled.expect("settled tail");
	assert!(view.following, "settled view follows the live edge");
	let arrival = |id: u64| {
		let mut message = text_message(id);
		message.channel = Id(21);
		message.author.id = Id(id);
		message.content = format!("Row {id}\nsecond line\nthird line");
		message
	};
	// Ordinary message: appended to the shared timeline.
	state.timeline.insert(arrival(49), false, false).unwrap();
	state.channels[0].last_message = Some(Id(49));
	state.revision += 1;
	let row_y = |labels: &BTreeMap<String, f32>, id: u64| {
		let prefix = format!("Row {id}\n");
		labels
			.iter()
			.find(|(text, _)| text.starts_with(&prefix))
			.map(|(_, y)| *y)
	};
	let mut seen = Vec::new();
	for frame in 0..8 {
		seen.push(row_y(
			&paint_timeline(&ctx, &mut view, &mut state, 20 + frame),
			49,
		));
	}
	// Three lines of text end where the single settled line ended.
	assert!(
		seen.last()
			.is_some_and(|y| y.is_some_and(|y| y <= settled + 1.0 && y > settled - 80.0)),
		"appended message did not take the live edge: {seen:?} settled={settled} offset={} following={}",
		view.scroll_offset,
		view.following
	);
	// Private command response: merged from the interaction list, with its own footer.
	let mut private = arrival(50);
	private.ephemeral = true;
	private.flags = 64;
	private.interaction = Some(Box::new(model::Interaction {
		user: private.author.clone(),
		command: "ping".into(),
	}));
	state.interactions.ephemeral.push(private);
	state.revision += 1;
	let mut seen = Vec::new();
	for frame in 0..8 {
		seen.push(row_y(
			&paint_timeline(&ctx, &mut view, &mut state, 40 + frame),
			50,
		));
	}
	assert!(
		seen.last()
			.is_some_and(|y| y.is_some_and(|y| y < settled && y > settled - 120.0)),
		"private response did not take the live edge: {seen:?} settled={settled} offset={} following={}",
		view.scroll_offset,
		view.following
	);
	assert!(
		paint_timeline(&ctx, &mut view, &mut state, 60)
			.keys()
			.any(|text| text.starts_with("Only you can see this")),
		"private footer missing"
	);

	{
		let ctx = egui::Context::default();
		crate::design::apply(&ctx);
		let mut state = channel_messages(21, 48);
		let mut view = TimelineView::default();
		let mut settled = None;
		for frame in 0..6 {
			settled = newest_y(&paint_timeline(&ctx, &mut view, &mut state, frame), 48);
		}
		let settled = settled.expect("settled tail");

		view.heights.retain(|id, _| id.0 <= 12);
		view.following = false;
		view.target_browsing = true;
		view.jump = false;
		view.anchor = Some((Id(1), 0.0));
		view.revision = u64::MAX;
		paint_timeline(&ctx, &mut view, &mut state, 20);
		view.follow_latest(&state);
		let mut ack = Vec::new();
		for frame in 0..6 {
			ack.push(newest_y(
				&paint_timeline(&ctx, &mut view, &mut state, 30 + frame),
				48,
			));
		}
		assert!(
			ack.iter()
				.all(|y| y.is_some_and(|y| (y - settled).abs() < 1.0)),
			"ack to the bottom walked the tail {ack:?}, settled at {settled}"
		);

		let mut loading = channel_messages(22, 48);
		loading.timeline.clear();
		loading.freshness = model::Freshness::Loading;
		loading.history_pending = true;
		loading.older_exhausted = false;
		loading.channels[0].last_message = None;
		let mut opened = TimelineView::default();
		paint_timeline(&ctx, &mut opened, &mut loading, 60);
		for id in 1..=48 {
			let mut message = text_message(id);
			message.channel = Id(22);
			message.content = format!("Row {id}");
			loading.timeline.insert(message, false, false).unwrap();
		}
		loading.freshness = model::Freshness::Fresh;
		loading.history_pending = false;
		loading.older_exhausted = true;
		loading.channels[0].last_message = Some(Id(48));
		loading.revision += 1;
		let mut arrived = Vec::new();
		for frame in 0..6 {
			arrived.push(newest_y(
				&paint_timeline(&ctx, &mut opened, &mut loading, 70 + frame),
				48,
			));
		}
		assert!(
			arrived
				.iter()
				.all(|y| y.is_some_and(|y| (y - settled).abs() < 1.0)),
			"opening onto loaded history walked the tail {arrived:?}, settled at {settled}"
		);
	}
}
