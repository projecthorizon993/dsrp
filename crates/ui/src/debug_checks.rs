use super::*;

/// Offline guild/private-call member-row check; no service or audio access.
#[cfg(debug_assertions)]
pub fn debug_member_voice_status_check(mut state: State, mut private: State) {
	let entry = state.voice.roster[1].clone();
	state.voice.roster = vec![entry.clone()];
	state.voice.active = None;
	let text_channel = state
		.channels
		.iter()
		.find(|channel| channel.guild == Some(entry.guild) && channel.kind == 0)
		.unwrap()
		.id;
	let mut member = entry.member.clone().unwrap();
	member.custom_status = Some("Synthetic status".into());
	state.selected = Some(text_channel);
	state.gateway_connected = true;
	state.members = Some(model::MemberList {
		guild: Some(entry.guild),
		channel: text_channel,
		request: 0,
		start: 0,
		slots: vec![Some(model::MemberSlot::Person(member))],
		total: 1,
		lazy: false,
		freshness: model::Freshness::Fresh,
		groups: vec![],
		ranges: vec![],
	});
	let mut view = MessagingUi {
		language: i18n::Language::English,
		..Default::default()
	};
	let ctx = egui::Context::default();
	let render = |view: &mut MessagingUi, state: &mut State| {
		let output = ctx.run_ui(
			egui::RawInput {
				screen_rect: Some(egui::Rect::from_min_size(
					egui::Pos2::ZERO,
					egui::vec2(240.0, 100.0),
				)),
				..Default::default()
			},
			|ui| view.member_rows(ui, state, &mut vec![]),
		);
		let labels = output
			.shapes
			.iter()
			.filter_map(|shape| match &shape.shape {
				egui::Shape::Text(text) => Some(text.galley.text().to_owned()),
				_ => None,
			})
			.collect::<Vec<_>>();
		output.drop_without_applying_deltas();
		labels
	};
	for _ in 0..2 {
		let labels = render(&mut view, &mut state);
		assert!(labels.iter().any(|text| text == "In voice"));
		assert!(labels.iter().any(|text| text == "Synthetic status"));
	}
	state.gateway_connected = false;
	assert!(
		!render(&mut view, &mut state)
			.iter()
			.any(|text| text == "In voice")
	);
	state.gateway_connected = true;
	state.voice.roster[0].guild = Id(999);
	assert!(
		!render(&mut view, &mut state)
			.iter()
			.any(|text| text == "In voice")
	);
	state.voice.roster[0].guild = entry.guild;
	state.voice.roster.clear();
	assert!(
		!render(&mut view, &mut state)
			.iter()
			.any(|text| text == "In voice")
	);
	state.voice.roster.push(entry.clone());
	state.channels.retain(|channel| channel.id != entry.channel);
	assert!(
		!render(&mut view, &mut state)
			.iter()
			.any(|text| text == "In voice")
	);

	let channel = private.selected.unwrap();
	let user = private.channel(channel).unwrap().recipients[0].clone();
	private.gateway_connected = true;
	private.members = Some(model::MemberList {
		guild: None,
		channel,
		request: 0,
		start: 0,
		slots: vec![Some(model::MemberSlot::Person(model::Member {
			user: user.clone(),
			roles: vec![],
			nick: None,
			status: Some("online".into()),
			custom_status: Some("Synthetic status".into()),
			activities: vec![],
			clients: Default::default(),
		}))],
		total: 1,
		lazy: false,
		freshness: Freshness::Fresh,
		groups: vec![],
		ranges: vec![],
	});
	// The peer is in a shared server, while the viewer is looking at their DM.
	let mut server_entry = entry.clone();
	server_entry.participant.user = user.id;
	private.voice.roster = vec![server_entry];
	assert!(
		render(&mut view, &mut private)
			.iter()
			.any(|text| text == "In voice")
	);
	private.apply(client_core::Envelope {
		generation: private.generation,
		event: client_core::Event::UserAction(client_core::user_actions::Event::Friends(Some(
			vec![(user.clone(), "synthetic".into())],
		))),
	});
	private.direct_presences.push(model::MemberPresence {
		user: user.id,
		status: Some("online".into()),
		custom_status: Some("Synthetic status".into()),
		activities: vec![],
		clients: Default::default(),
	});
	let check_cards = |view: &mut MessagingUi, state: &mut State, header: bool| {
		let check_dm_alignment = |output: &egui::FullOutput| {
			let text_rect = |label: &str| {
				output
					.shapes
					.iter()
					.find_map(|shape| match &shape.shape {
						egui::Shape::Text(text) if text.galley.text() == label => {
							Some(egui::Rect::from_min_size(text.pos, text.galley.size()))
						}
						_ => None,
					})
					.unwrap()
			};
			let name = text_rect(&user.name);
			let status = text_rect("Synthetic status");
			let avatar = text_rect("RS"); // The synthetic peer's avatar initials.
			assert!(status.top() >= name.bottom(), "DM status overlaps its name");
			assert!(
				(name.union(status).center().y - avatar.center().y).abs() < 1.0,
				"DM name/status block is not centered beside its avatar"
			);
		};
		for surface in ["friends", "profile", "dm-list", "dm-header"]
			.into_iter()
			.filter(|surface| header || *surface != "dm-header")
		{
			for frame in 0..2 {
				let output = ctx.run_ui(
					egui::RawInput {
						screen_rect: Some(egui::Rect::from_min_size(
							egui::Pos2::ZERO,
							egui::vec2(800.0, 700.0),
						)),
						..Default::default()
					},
					|ui| match surface {
						"friends" => view.friends_page(ui, state, &mut vec![]),
						"profile" => {
							profiles::show_with_session(
								ui,
								&user,
								None,
								state,
								&mut view.avatars,
								&mut None,
								&mut markdown::FormatCache::default(),
								true,
								false,
								egui::pos2(50.0, 50.0),
								&mut profiles::ProfileSession::default(),
							);
						}
						"dm-list" => {
							view.channel_list(ui, state);
						}
						_ => view.channel_header_row(ui, state, false, false, false, &mut vec![]),
					},
				);
				let found = output.shapes.iter().any(|shape| {
					matches!(&shape.shape,
				egui::Shape::Text(text) if text.galley.text() == "In voice")
				});
				if surface == "dm-list" && frame == 1 {
					check_dm_alignment(&output);
					let voice = std::mem::take(&mut state.voice);
					let status_only = ctx.run_ui(egui::RawInput::default(), |ui| {
						view.channel_list(ui, state);
					});
					check_dm_alignment(&status_only);
					status_only.drop_without_applying_deltas();
					state.voice = voice;
				}
				output.drop_without_applying_deltas();
				if frame == 1 {
					assert!(found, "shared-server voice badge missing from {surface}");
				}
			}
		}
	};
	check_cards(&mut view, &mut private, true);
	private.gateway_connected = false;
	assert!(!profiles::voice_users(&private).contains(&user.id));
	assert!(!profiles::user_in_voice(&private, user.id));
	private.gateway_connected = true;
	let guild = private
		.guilds
		.iter()
		.find(|guild| guild.id == entry.guild)
		.unwrap()
		.clone();
	private.guilds.retain(|guild| guild.id != entry.guild);
	assert!(!profiles::voice_users(&private).contains(&user.id));
	assert!(!profiles::user_in_voice(&private, user.id));
	private.guilds.push(guild);
	private.voice.roster.clear();
	assert!(
		!render(&mut view, &mut private)
			.iter()
			.any(|text| text == "In voice")
	);
	private.demo = false;
	private.apply_voice(client_core::voice::Event::Call {
		channel,
		ringing: Some(vec![]),
		unavailable: false,
		participants: Some(vec![client_core::voice::Participant {
			user: user.id,
			muted: false,
			deafened: false,
			server_muted: false,
			server_deafened: false,
			video: false,
			streaming: false,
		}]),
	});
	private.demo = true;
	for _ in 0..2 {
		assert!(
			render(&mut view, &mut private)
				.iter()
				.any(|text| text == "In voice")
		);
	}
	private.selected = Some(entry.channel);
	assert!(profiles::voice_users(&private).contains(&user.id));
	assert!(profiles::user_in_voice(&private, user.id));
	check_cards(&mut view, &mut private, false);
	private.selected = Some(channel);
	private.demo = false;
	private.apply_voice(client_core::voice::Event::Call {
		channel,
		ringing: None,
		participants: Some(vec![]),
		unavailable: false,
	});
	private.demo = true;
	assert!(
		!render(&mut view, &mut private)
			.iter()
			.any(|text| text == "In voice")
	);

	println!(
		"Member voice status debug check passed: shared-server voice across member rows, friends, profile, DM list and header; private calls, disconnect and departure. Synthetic egui rendering only."
	);
}

#[cfg(debug_assertions)]
pub fn debug_member_search_check(state: &State, channel: Id) {
	mentions::debug_member_search_check(state, channel);
}

#[cfg(debug_assertions)]
pub fn debug_suggestion_pointer_check(state: &mut State, channel: Id) {
	mentions::debug_pointer_check(state, channel);
}

#[cfg(debug_assertions)]
pub fn debug_role_mentions_check(state: &mut State) {
	mentions::debug_role_mentions_check(state);
}

#[cfg(debug_assertions)]
pub fn debug_forward_check(state: &mut State) {
	let source = state
		.timeline
		.row_ids()
		.find(|id| state.can_forward(*id))
		.expect("forwardable fixture");
	let target = state.selected.unwrap();
	let draft = state.drafts.get(&target).cloned();
	let mut dialog = forwarding::ForwardDialog::default();
	dialog.open(state, source);
	let ctx = egui::Context::default();
	let mut avatars = avatars::Avatars::default();
	for _ in 0..2 {
		ctx.run_ui(egui::RawInput::default(), |ui| {
			dialog.show(ui.ctx(), state, &mut avatars, &mut Vec::new())
		})
		.drop_without_applying_deltas();
	}
	// Exercise the shared row through its text area, not just the checkbox.
	let row_ctx = egui::Context::default();
	let mut selected = false;
	let mut row = egui::Rect::NOTHING;
	let mut draw = |events| {
		row_ctx
			.run_ui(
				egui::RawInput {
					events,
					..Default::default()
				},
				|ui| {
					ui.set_width(320.0);
					let response =
						design::selection_row(ui, selected, "Destination", "Server", |_, _| {});
					row = response.rect;
					assert_eq!(row.height(), 56.0);
					if response.clicked() {
						selected = !selected;
					}
					icons::button(
						ui,
						icons::Icon::Forward,
						28.0,
						&crate::i18n::translate("lib-debug-forward-check-forward-message"),
					);
				},
			)
			.drop_without_applying_deltas();
	};
	draw(Vec::new());
	draw(Vec::new());
	let point = egui::pos2(90.0, 22.0);
	for pressed in [true, false] {
		draw(vec![
			egui::Event::PointerMoved(point),
			egui::Event::PointerButton {
				pos: point,
				button: egui::PointerButton::Primary,
				pressed,
				modifiers: egui::Modifiers::NONE,
			},
		]);
	}
	assert!(selected, "Clicking the row label selects the destination");
	assert!(state.prepare_forward(source, &[target; 6], "").is_empty());
	assert!(
		state
			.prepare_forward(source, &[target, target], "")
			.is_empty()
	);
	let commands = state.prepare_forward(source, &[target], "Optional note");
	assert_eq!(commands.len(), 2);
	assert!(
		matches!(&commands[0], Command::Forward { message, channel, .. } if *message == source && *channel == target)
	);
	assert!(
		matches!(&commands[1], Command::Send { content, reply: None, .. } if content == "Optional note")
	);
	assert_eq!(state.drafts.get(&target).cloned(), draft);
	for command in commands {
		state.command_rejected(command);
	}
	assert!(
		state
			.pending
			.iter()
			.all(|p| p.delivery != model::Delivery::Sending)
	);
}

/// Offline issue #559 check; no transport, image worker or audio device is attached.
#[cfg(feature = "demo")]
pub fn debug_gif_favorites_check(mut message: model::Message) -> Vec<model::Gif> {
	let proxy = "https://images-ext-1.discordapp.net/external/synthetic/https/example.org/wave.gif";
	let cases = [
		(
			"https://cdn.discordapp.com/attachments/1/2/wave.gif?ex=abc&is=def&hm=123",
			None,
			false,
		),
		("https://example.org/wave.gif", Some(proxy), false),
		("https://media.tenor.com/synthetic/wave.mp4", None, true),
	];
	let mut gifs = Vec::new();
	for (url, proxy_url, animated) in cases {
		let media = model::EmbedMedia {
			url: Some(url.into()),
			proxy_url: proxy_url.map(str::to_owned),
			width: 320,
			height: 200,
			..Default::default()
		};
		let gif = embeds::gif_for_media(&media, None, animated).expect("GIF can be starred");
		assert_eq!(gif.url, url);
		assert_eq!(gif.preview, proxy_url.unwrap_or(url));
		gifs.push(gif);
	}
	assert!(
		embeds::gif_for_media(
			&model::EmbedMedia {
				url: Some("https://example.org/still.png".into()),
				proxy_url: Some(proxy.into()),
				..Default::default()
			},
			None,
			false
		)
		.is_some()
	); // Proxy itself identifies an animated image.
	assert!(
		embeds::gif_for_media(
			&model::EmbedMedia {
				url: Some("https://example.org/wave.gif".into()),
				..Default::default()
			},
			None,
			false
		)
		.is_none(),
		"foreign originals do not authorize a fetch"
	);
	for bad in [
		"https://user@example.org/x.gif",
		"http://example.org/x.gif",
		"https://example.org/x.gif\n",
	] {
		assert!(!model::valid_gif_favorite_url(bad));
	}
	let ctx = egui::Context::default();
	let mut state = client_core::State::default();
	let mut images = avatars::Avatars::default();
	let mut download = DownloadUi::default();
	message.attachments.clear();
	message.attachments.push(model::Attachment {
		id: model::Id(2),
		filename: "wave.gif".into(),
		description: None,
		content_type: Some("image/gif".into()),
		size: 100,
		spoiler: false,
		duration_ms: None,
		waveform: vec![],
		media: model::EmbedMedia {
			url: Some(gifs[0].url.clone()),
			width: 320,
			height: 200,
			..Default::default()
		},
	});
	let mut star = None;
	for click in [false, true] {
		let events = star
			.filter(|_| click)
			.map(|pos| {
				vec![
					egui::Event::PointerMoved(pos),
					egui::Event::PointerButton {
						pos,
						button: egui::PointerButton::Primary,
						pressed: true,
						modifiers: Default::default(),
					},
					egui::Event::PointerButton {
						pos,
						button: egui::PointerButton::Primary,
						pressed: false,
						modifiers: Default::default(),
					},
				]
			})
			.unwrap_or_default();
		let output = ctx.run_ui(
			egui::RawInput {
				screen_rect: Some(egui::Rect::from_min_size(
					egui::Pos2::ZERO,
					egui::vec2(640.0, 480.0),
				)),
				events,
				..Default::default()
			},
			|ui| {
				attachments::show(
					ui,
					&message,
					&mut images,
					&mut None,
					&mut None,
					&mut download,
					&mut audio::AudioUi::default(),
					&mut video::VideoUi::default(),
					true,
					&mut select::Surface::new(ui, "gif-check"),
					design::MessageCardSurface::Opaque,
				);
			},
		);
		star = output.shapes.iter().find_map(|shape| match &shape.shape {
			egui::Shape::Rect(rect) if rect.rect.size() == egui::Vec2::splat(30.0) => {
				Some(rect.rect.center())
			}
			_ => None,
		});
		output.drop_without_applying_deltas();
	}
	let clicked = download
		.gif_favorite_request
		.take()
		.expect("attachment star click");
	assert!(state.toggle_gif_favorite(&clicked));
	assert!(state.is_gif_favorite(&clicked));
	assert!(state.toggle_gif_favorite(&clicked));
	assert!(!state.is_gif_favorite(&clicked));
	gifs
}

/// Offline exercise of the same picker, composer, Markdown and optimistic row paths.
#[cfg(all(debug_assertions, feature = "demo"))]
pub fn debug_image_sharing(state: &mut State) -> (Vec<model::ImageShare>, String) {
	let ctx = egui::Context::default();
	let channel = state.selected.unwrap();
	let mut view = MessagingUi::default();
	let mut commands = Vec::new();
	let picked = mentions::debug_image_completion(state);
	assert_eq!(picked, emoji_picker::debug_fallback_choice(state));
	let sticker = model::ImageShare::Sticker {
		id: Id(9201),
		format_type: 1,
	}
	.markdown("Wave [hello]")
	.unwrap();
	let mixed = format!("Hello {picked} {sticker}!");
	assert!(model::ImageShare::markdown_only(&mixed).is_none());
	assert!(model::ImageShare::markdown_only("[evil](https://example.com/image.png)").is_none());
	assert!(
		model::ImageShare::from_url("https://cdn.discordapp.com/emojis/9002.gif?size=64&extra=1")
			.is_none()
	);
	assert!(
		model::ImageShare::from_url("https://cdn.discordapp.com/emojis/09002.gif?size=64")
			.is_none()
	);
	state.drafts.insert(channel, mixed.clone());
	for dark in [true, false] {
		ctx.set_visuals(if dark {
			egui::Visuals::dark()
		} else {
			egui::Visuals::light()
		});
		for _ in 0..2 {
			let output = ctx.run_ui(Default::default(), |ui| {
				view.composer(ui, state, channel, &ctx, &mut commands);
				markdown::Formatted::parse(&mixed).show_with_images(
					ui,
					&mut None,
					&[],
					None,
					&mut profiles::ProfileSession::default(),
					(&mut view.avatars, true, &[]),
					design::MessageCardSurface::Conversation,
				);
			});
			assert!(
				output.shapes.iter().any(
					|shape| matches!(&shape.shape, egui::Shape::Rect(rect) if rect.brush.is_some())
				),
				"native inline artwork renders"
			);
			output.drop_without_applying_deltas();
		}
	}
	assert!(
		commands.is_empty() && view.image_share_requested.is_none(),
		"picking and rendering never sends"
	);
	view.submit_composer(state, &ctx, &mut commands);
	assert!(matches!(commands.as_slice(), [Command::Send { content, .. }] if content == &mixed));
	assert!(state.pending.last().unwrap().attachments.is_empty());
	state.pending.clear();
	commands.clear();
	view.preview_attachment(
		"emoji-9002.gif",
		12,
		Some(egui::ColorImage::filled([4, 4], egui::Color32::WHITE)),
	);
	let command = state.prepare_image_send(&["emoji-9002.gif"]).unwrap();
	view.stage_pending_upload(&ctx, &command);
	let output = ctx.run_ui(Default::default(), |ui| {
		pending::show(
			ui,
			state.pending.last().unwrap(),
			(false, 10, false),
			state,
			(
				&mut view.avatars,
				&mut None,
				&mut view.profile,
				&mut None,
				&mut markdown::FormatCache::default(),
			),
			view.pending_upload.as_ref(),
			(&mut None, &mut false),
		);
	});
	assert!(!output.shapes.iter().any(|shape| matches!(&shape.shape, egui::Shape::Text(text) if text.galley.job.text == "Restore to composer")), "sending artwork has no restore button");
	output.drop_without_applying_deltas();
	state.pending.clear();
	view = MessagingUi::default();
	let alone = format!("{picked} {sticker}");
	state.drafts.insert(channel, alone.clone());
	view.submit_composer(state, &ctx, &mut commands);
	view.submit_composer(state, &ctx, &mut commands);
	assert!(commands.is_empty() && state.pending.is_empty());
	let (generation, queued_channel, assets, draft) = view.image_share_requested.take().unwrap();
	assert_eq!((generation, queued_channel), (state.generation, channel));
	assert_eq!(assets.len(), 2);
	assert_eq!(
		state.drafts[&channel], alone,
		"preparation retains the draft until success"
	);
	(assets, draft)
}

/// Offline interaction check for PR 565; never attaches service or image workers.
#[cfg(all(debug_assertions, feature = "demo"))]
pub fn debug_pr565(mut state: State, mut user: model::User) {
	state.debug_profile_note_read_check(&user);
	profiles::debug_activity_panel(&state);
	profiles::debug_board_layout();
	user.avatar = Some("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".into());
	markdown::Formatted::debug_quote_regressions();
	let ctx = egui::Context::default();
	ctx.enable_accesskit();
	design::apply(&ctx);
	let mut view = MessagingUi::default();
	view.preview_profile(user.clone());
	let frame = |view: &mut MessagingUi, state: &mut State, events| {
		let mut output = ctx.run_ui(
			egui::RawInput {
				screen_rect: Some(egui::Rect::from_min_size(
					egui::Pos2::ZERO,
					egui::vec2(1120.0, 900.0),
				)),
				events,
				focused: true,
				..Default::default()
			},
			|ui| {
				view.show(ui, state);
			},
		);
		output.textures_delta.clear();
		output
	};
	let avatar = |output: &egui::FullOutput, label: &str| {
		let bounds = output
			.platform_output
			.accesskit_update
			.as_ref()
			.unwrap()
			.nodes
			.iter()
			.find_map(|(_, node)| {
				(node.label() == Some(label))
					.then(|| node.bounds())
					.flatten()
					.filter(|rect| rect.x1 - rect.x0 > 50.0)
			})
			.expect("profile avatar is accessible");
		egui::pos2(
			((bounds.x0 + bounds.x1) / 2.0) as f32,
			((bounds.y0 + bounds.y1) / 2.0) as f32,
		)
	};
	let click = |view: &mut MessagingUi, state: &mut State, pos| {
		for pressed in [true, false] {
			frame(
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
			);
		}
	};
	for _ in 0..3 {
		frame(&mut view, &mut state, vec![]);
	}
	let compact = frame(&mut view, &mut state, vec![]);
	let connection = state
		.profile
		.as_ref()
		.unwrap()
		.data
		.as_ref()
		.unwrap()
		.connections[0]
		.name
		.clone();
	assert!(!compact.shapes.iter().any(
		|shape| matches!(&shape.shape, egui::Shape::Text(text) if text.galley.text() == connection)
	));
	let own = state.user.clone().unwrap();
	state.own_profile.data = Some(profiles::synthetic(&own, None));
	assert_eq!(
		profiles::known_username(&state, own.id).as_deref(),
		Some("serein.preview")
	);
	click(
		&mut view,
		&mut state,
		avatar(&compact, &i18n::translate("profiles-view-full-profile")),
	);
	for _ in 0..3 {
		frame(&mut view, &mut state, vec![]);
	}
	let full = frame(&mut view, &mut state, vec![]);
	assert!(
		ctx.memory(|memory| memory.area_rect(egui::Id::unique("user-profile-full")))
			.is_some()
	);
	assert!(
		full.shapes.iter().any(
			|shape| matches!(&shape.shape, egui::Shape::Text(text) if text.galley.text() == connection)
		),
		"full profile retains connections"
	);
	click(
		&mut view,
		&mut state,
		avatar(
			&full,
			&i18n::translate("profiles-show-view-profile-picture"),
		),
	);
	let image = &view
		.profile_image
		.as_ref()
		.expect("full avatar opens image")
		.1;
	assert!(image.media.url.as_ref().unwrap().contains("size=2048"));
	view.profile_image = None;
	user.webhook = true;
	view.preview_profile(user);
	for _ in 0..3 {
		frame(&mut view, &mut state, vec![]);
	}
	let webhook = frame(&mut view, &mut state, vec![]);
	click(
		&mut view,
		&mut state,
		avatar(
			&webhook,
			&i18n::translate("profiles-show-view-profile-picture"),
		),
	);
	assert!(
		view.profile_image.is_some(),
		"webhook avatar still opens its image"
	);
	emoji_picker::debug_gif_retry(&mut state);
	println!(
		"Profile avatar navigation, connections, username fallback, GIF retry and Markdown checks passed."
	);
}
