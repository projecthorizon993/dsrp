use super::*;

#[test]
fn bright_profile_gradient_is_softened_without_flattening_the_body() {
	let palette = design::colors(true, Default::default());
	let raw = [0xffb02e, 0xf16e38];
	let theme = Theme::new(&palette, Some(raw));
	let (top, bottom) = theme.gradient.unwrap();
	let composite = |background: Color32, alpha: u8| {
		background.lerp_to_gamma(Color32::WHITE, f32::from(alpha) / 255.0)
	};
	let contrast = |foreground: Color32, background: Color32| {
		let a = design::luminance(foreground) + 0.05;
		let b = design::luminance(background) + 0.05;
		a.max(b) / a.min(b)
	};
	assert_ne!(top, bottom, "retain the profile's two-color gradient");
	for (raw, softened) in raw.into_iter().map(rgb).zip([top, bottom]) {
		let body = composite(softened, theme.panel.a());
		let before = composite(raw, 170);
		assert!((luma(body) - luma(softened)).abs() < (luma(before) - luma(raw)).abs());
		for foreground in [theme.text, theme.muted, theme.link] {
			assert!(
				contrast(foreground, body) >= 4.5,
				"profile text needs readable contrast"
			);
		}
	}
	let dark = Theme::new(&palette, Some([0x1f3a4d, 0x3b2a5e]));
	assert_eq!(dark.gradient, Some((rgb(0x1f3a4d), rgb(0x3b2a5e))));
	assert_eq!(dark.panel, Color32::from_black_alpha(130));
	assert!(Theme::new(&palette, None).gradient.is_none());
}

fn enter(repeat: bool) -> egui::Event {
	egui::Event::Key {
		key: egui::Key::Enter,
		physical_key: None,
		pressed: true,
		repeat,
		modifiers: egui::Modifiers::NONE,
	}
}

#[test]
fn profile_message_input_submits_nonfriend_once_and_preserves_rejected_text() {
	let state = test_support::demo_state();
	let mut user = test_support::message(1, Id(22)).author;
	user.id = Id(991);
	assert!(state.can_open_user_dm(&user));
	assert!(!state.friends().any(|friend| friend.id == user.id));
	assert!(
		!state
			.channels
			.iter()
			.any(|channel| channel.recipients.iter().any(|u| u.id == user.id))
	);
	let mut session = ProfileSession::default();
	session.reconcile_card_input(state.generation, user.id);
	let ctx = egui::Context::default();
	let id = egui::Id::unique(("profile-message-input", state.generation, user.id));
	let frame = |session: &mut ProfileSession, mut events: Vec<egui::Event>| {
		let mut release = enter(false);
		if let egui::Event::Key { pressed, .. } = &mut release {
			*pressed = false;
		}
		events.insert(0, release);
		ctx.memory_mut(|memory| memory.request_focus(id));
		let mut action = None;
		ctx.run_ui(input(vec2(400.0, 200.0), events), |ui| {
			let theme = Theme::new(&design::palette(ui), None);
			action = message_input(ui, &user, &state, session, &theme);
		})
		.drop_without_applying_deltas();
		action
	};
	assert!(frame(&mut session, vec![egui::Event::Text("hello".into())]).is_none());
	assert_eq!(session.message_draft, "hello");
	assert!(
		matches!(frame(&mut session, vec![enter(false)]), Some(Action::SendMessage { user: target, content }) if target.id == user.id && content == "hello")
	);
	assert!(session.message_pending);
	assert!(frame(&mut session, vec![enter(false)]).is_none());
	session.finish_message(user.id, false);
	assert_eq!(session.message_draft, "hello");
	assert!(matches!(
		frame(&mut session, vec![enter(false)]),
		Some(Action::SendMessage { .. })
	));
	session.finish_message(user.id, true);
	assert!(session.message_draft.is_empty());
	assert!(!session.message_pending);
	assert!(
		frame(
			&mut session,
			vec![egui::Event::Text("   ".into()), enter(false)]
		)
		.is_none()
	);
}

#[test]
fn profile_message_input_bounds_unicode_and_ignores_ime_enter() {
	let state = test_support::demo_state();
	let mut user = test_support::message(1, Id(22)).author;
	user.id = Id(991);
	let mut session = ProfileSession::default();
	session.reconcile_card_input(state.generation, user.id);
	let ctx = egui::Context::default();
	let id = egui::Id::unique(("profile-message-input", state.generation, user.id));
	let frame = |session: &mut ProfileSession, mut events: Vec<egui::Event>| {
		let mut release = enter(false);
		if let egui::Event::Key { pressed, .. } = &mut release {
			*pressed = false;
		}
		events.insert(0, release);
		ctx.memory_mut(|memory| memory.request_focus(id));
		let mut action = None;
		ctx.run_ui(input(vec2(400.0, 200.0), events), |ui| {
			let theme = Theme::new(&design::palette(ui), None);
			action = message_input(ui, &user, &state, session, &theme);
		})
		.drop_without_applying_deltas();
		action
	};
	assert!(
		frame(
			&mut session,
			vec![egui::Event::Text(
				"🦀".repeat(client_core::MAX_CONTENT + 20)
			)]
		)
		.is_none()
	);
	assert_eq!(
		session.message_draft.chars().count(),
		client_core::MAX_CONTENT
	);
	assert!(session.message_draft.capacity() <= client_core::MAX_CONTENT * 4);
	session.message_draft = "hello".into();
	assert!(
		frame(
			&mut session,
			vec![
				egui::Event::Ime(egui::ImeEvent::Preedit {
					text: "ni".into(),
					active_range_chars: None
				}),
				enter(false)
			]
		)
		.is_none()
	);
	assert!(session.message_ime);
	assert!(frame(&mut session, vec![enter(false)]).is_none());
	assert!(
		frame(
			&mut session,
			vec![
				egui::Event::Ime(egui::ImeEvent::Commit("你".into())),
				enter(false)
			]
		)
		.is_none()
	);
	assert!(!session.message_ime);
	assert!(matches!(
		frame(&mut session, vec![enter(false)]),
		Some(Action::SendMessage { .. })
	));
}

#[test]
fn profile_footer_draft_resets_on_target_generation_and_hide() {
	let mut session = ProfileSession::default();
	session.reconcile_card_input(1, Id(2));
	session.message_draft = "first person".into();
	session.reconcile_card_input(1, Id(2));
	assert_eq!(session.message_draft, "first person");
	session.reconcile_card_input(1, Id(3));
	assert!(session.message_draft.is_empty());
	session.message_draft = "second account".into();
	session.reconcile_card_input(2, Id(3));
	assert!(session.message_draft.is_empty());
	session.message_draft = "temporary".into();
	session.message_pending = true;
	session.hide();
	assert!(session.message_draft.is_empty());
	assert!(!session.message_pending);
}

#[test]
fn biography_message_pill_uses_known_server_and_keeps_original_destination() {
	let state = test_support::demo_state();
	let ctx = egui::Context::default();
	crate::icons::install(&ctx);
	let mut avatars = Avatars::default();
	let mut session = ProfileSession::default();
	let mut formatted = FormatCache::default();
	let url = "https://discord.com/channels/10/20/100";
	let mut frame = |events| {
		let mut opening = None;
		let output = ctx.run_ui(input(vec2(500.0, 850.0), events), |ui| {
			biography(
				ui,
				Id(1),
				url,
				&state,
				&mut avatars,
				&mut opening,
				&mut formatted,
				&mut session,
			);
		});
		let mut painted = String::new();
		for shape in &output.shapes {
			text(&shape.shape, &mut painted);
		}
		assert!(painted.contains(&state.guilds[0].name));
		assert!(!painted.contains("unknown-channel"));
		assert!(
			output
				.platform_output
				.commands
				.iter()
				.all(|command| !matches!(command, egui::OutputCommand::OpenUrl(_)))
		);
		output.drop_without_applying_deltas();
		opening
	};
	assert_eq!(frame(vec![]), None);
	for key in [egui::Key::Tab, egui::Key::Enter] {
		let opening = frame(vec![egui::Event::Key {
			key,
			physical_key: None,
			pressed: true,
			repeat: false,
			modifiers: egui::Modifiers::NONE,
		}]);
		assert_eq!(opening, (key == egui::Key::Enter).then(|| url.to_owned()));
	}
}

#[test]
fn biography_keeps_spoilers_hidden() {
	let state = test_support::demo_state();
	let user = test_support::message(1, Id(22)).author;
	let ctx = egui::Context::default();
	let mut avatars = Avatars::default();
	let mut session = ProfileSession::default();
	let mut formatted = FormatCache::default();
	let mut painted = String::new();
	let output = ctx.run_ui(input(vec2(500.0, 850.0), vec![]), |ui| {
		biography(
			ui,
			user.id,
			"before ||private text that must stay hidden even across several wrapped lines|| after",
			&state,
			&mut avatars,
			&mut None,
			&mut formatted,
			&mut session,
		);
	});
	for shape in &output.shapes {
		text(&shape.shape, &mut painted);
	}
	output.drop_without_applying_deltas();
	assert!(!painted.contains("private text"));
	assert_eq!(session.bio_revealed, 0);
}

#[test]
fn profile_friend_button_requires_confirmation_and_tracks_relationships() {
	use client_core::user_actions::{Action as UserAction, Event};
	let mut person = test_support::message(1, Id(22)).author;
	person.id = Id(2);
	let mut owner = person.clone();
	owner.id = Id(1);
	let mut state = State {
		user: Some(owner),
		demo: true,
		..Default::default()
	};
	for event in [
		Event::Friends(Some(vec![(person.clone(), "synthetic".into())])),
		Event::Requests(Some(vec![])),
	] {
		state.apply(client_core::Envelope {
			generation: state.generation,
			event: client_core::Event::UserAction(event),
		});
	}
	let ctx = egui::Context::default();
	let size = vec2(500.0, 600.0);
	let mut view = crate::MessagingUi::default();
	let mut commands = Vec::new();
	let mut chosen = None;
	let render_button = |events, chosen: &mut Option<Action>| {
		ctx.run_ui(input(size, events), |ui| {
			if let Some(action) = friend_button(ui, &state, &person, true) {
				*chosen = Some(action);
			}
		})
	};
	let output = render_button(vec![], &mut chosen);
	let position = output
		.shapes
		.iter()
		.find_map(|s| match &s.shape {
			egui::Shape::Circle(c) if (c.radius - CIRCLE * 0.5).abs() < 0.5 => Some(c.center),
			_ => None,
		})
		.expect("friend circle");
	output.drop_without_applying_deltas();
	let pointer = |position, pressed| {
		vec![
			egui::Event::PointerMoved(position),
			egui::Event::PointerButton {
				pos: position,
				button: egui::PointerButton::Primary,
				pressed,
				modifiers: egui::Modifiers::NONE,
			},
		]
	};
	render_button(pointer(position, true), &mut chosen).drop_without_applying_deltas();
	render_button(pointer(position, false), &mut chosen).drop_without_applying_deltas();
	assert!(matches!(chosen, Some(Action::RemoveFriend)));
	assert!(!state.user_action_pending());
	view.friend_removal = Some((state.generation, person.clone()));
	for _ in 0..3 {
		ctx.run_ui(input(size, vec![]), |_| {
			view.confirm_friend_removal(&ctx, &mut state, &mut commands)
		})
		.drop_without_applying_deltas();
	}
	let escape = egui::Event::Key {
		key: egui::Key::Escape,
		physical_key: None,
		pressed: true,
		repeat: false,
		modifiers: egui::Modifiers::NONE,
	};
	ctx.run_ui(input(size, vec![escape]), |_| {
		view.confirm_friend_removal(&ctx, &mut state, &mut commands)
	})
	.drop_without_applying_deltas();
	assert!(view.friend_removal.is_none());
	assert!(commands.is_empty());
	assert_eq!(state.friends().count(), 1);
	view.friend_removal = Some((state.generation, person.clone()));
	let mut confirm_position = None;
	for _ in 0..3 {
		let output = ctx.run_ui(input(size, vec![]), |_| {
			view.confirm_friend_removal(&ctx, &mut state, &mut commands)
		});
		confirm_position = output
			.shapes
			.iter()
			.find_map(|s| match &s.shape {
				egui::Shape::Text(t) if t.galley.job.text == "Remove Friend" => {
					Some(t.pos + t.galley.size() * 0.5)
				}
				_ => None,
			})
			.or(confirm_position);
		output.drop_without_applying_deltas();
	}
	for pressed in [true, false] {
		ctx.run_ui(
			input(size, pointer(confirm_position.unwrap(), pressed)),
			|_| view.confirm_friend_removal(&ctx, &mut state, &mut commands),
		)
		.drop_without_applying_deltas();
	}
	assert!(matches!(
		commands.as_slice(),
		[client_core::Command::UserAction {
			action: UserAction::ProfileFriend {
				user: Id(2),
				friend: false
			},
			..
		}]
	));
	assert!(view.friend_removal.is_none());
	view.friend_removal = Some((state.generation - 1, person));
	view.confirm_friend_removal(&ctx, &mut state, &mut commands);
	assert!(
		view.friend_removal.is_none(),
		"stale account confirmation must be discarded"
	);
}
fn text(shape: &egui::Shape, output: &mut String) {
	match shape {
		egui::Shape::Text(s) => output.push_str(&s.galley.job.text),
		egui::Shape::Vec(items) => {
			for shape in items {
				text(shape, output);
			}
		}
		_ => {}
	}
}
fn input(size: egui::Vec2, events: Vec<egui::Event>) -> egui::RawInput {
	egui::RawInput {
		screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
		events,
		..Default::default()
	}
}
#[test]
fn partial_profile_warning_preserves_identity_and_webhook_behavior() {
	for webhook in [false, true] {
		for dark in [false, true] {
			for (error, limited) in [
				(Some("Unsupported service response"), false),
				(None, true),
				(None, false),
			] {
				let mut user = test_support::message(1, Id(22)).author;
				user.webhook = webhook;
				let view = ProfileView {
					user: user.id,
					guild: None,
					request: 1,
					loading: false,
					error,
					data: error.is_none().then(|| {
						let mut data = synthetic(&user, None);
						data.limited = limited;
						data
					}),
				};
				let state = State {
					demo: true,
					..Default::default()
				};
				let ctx = egui::Context::default();
				ctx.set_visuals(if dark {
					egui::Visuals::dark()
				} else {
					egui::Visuals::light()
				});
				let mut images = Avatars::default();
				let mut opening = None;
				let mut painted = String::new();
				for _ in 0..3 {
					let output = ctx.run_ui(input(vec2(400.0, 700.0), vec![]), |ui| {
						show(
							ui,
							&user,
							Some(&view),
							&state,
							&mut images,
							&mut opening,
							&mut FormatCache::default(),
							true,
							pos2(20.0, 70.0),
						);
					});
					for shape in &output.shapes {
						text(&shape.shape, &mut painted);
					}
					output.drop_without_applying_deltas();
				}
				assert_eq!(painted.contains("Webhook"), webhook);
				assert_eq!(painted.contains("Copy webhook ID"), webhook);
				assert!(!painted.contains("Copy user ID"));
				// No open DM in this fixture, so non-webhook profiles have no footer action.
				assert!(!painted.contains("Message"));
				assert!(!painted.contains("Unsupported service response"));
				assert_eq!(
					painted.contains("Unable to load parts of profile"),
					!webhook && (error.is_some() || limited)
				);
				assert_eq!(
					painted.contains("Retry profile"),
					!webhook && error.is_some()
				);
				assert!(!painted.contains("Loading profile"));
				assert!(painted.contains(&user.name));
				assert!(images.take_requests().is_empty());
			}
		}
	}
}
#[test]
fn busy_gradient_profile_never_grows_past_the_viewport() {
	// Many badges/connections/mutual servers plus a long bio must still fit the window, or
	// the card's rounded bottom corner renders past the edge and looks clipped square.
	let user = test_support::message(1, Id(22)).author;
	let mut data = synthetic(&user, Some(Id(9)));
	data.bio =
		"Line one of a long synthetic biography.\nLine two.\nLine three.\nLine four.".repeat(3);
	data.badges = (0..8)
		.map(|i| model::ProfileBadge {
			id: format!("badge-{i}"),
			description: format!("Synthetic badge {i}"),
			icon: Some("c".repeat(32)),
		})
		.collect();
	data.connections = (0..6)
		.map(|i| model::ProfileConnection {
			kind: "github".into(),
			id: i.to_string(),
			name: format!("synthetic-profile-{i}"),
			verified: true,
		})
		.collect();
	data.mutual_guilds = (0..6)
		.map(|i| model::ProfileGuild {
			id: Id(100 + i),
			nick: None,
		})
		.collect();
	let view = ProfileView {
		user: user.id,
		guild: None,
		request: 1,
		loading: false,
		error: None,
		data: Some(data),
	};
	let state = State {
		demo: true,
		..Default::default()
	};
	let ctx = egui::Context::default();
	let mut images = Avatars::default();
	let mut opening = None;
	let size = vec2(400.0, 500.0);
	let mut rect = None;
	for _ in 0..3 {
		let output = ctx.run_ui(input(size, vec![]), |ui| {
			show(
				ui,
				&user,
				Some(&view),
				&state,
				&mut images,
				&mut opening,
				&mut FormatCache::default(),
				true,
				pos2(20.0, 40.0),
			);
		});
		rect = Some(
			ctx.memory(|m| m.area_rect(egui::Id::unique("user-profile-popout")))
				.expect("popout area"),
		);
		output.drop_without_applying_deltas();
	}
	let rect = rect.expect("rendered at least once");
	let bounds = Rect::from_min_size(Pos2::ZERO, size).shrink(8.0);
	assert!(
		rect.bottom() <= bounds.bottom() + 1.0,
		"card bottom {} exceeds viewport bottom {}; its rounded corner would render off-window",
		rect.bottom(),
		bounds.bottom()
	);
}

#[test]
fn dm_presence_does_not_use_a_visible_guild_snapshot() {
	let mut state = test_support::demo_state();
	let user = test_support::message(1, Id(22)).author;
	state.members = Some(model::MemberList {
		guild: Some(Id(10)),
		channel: Id(20),
		request: 1,
		total: 1,
		lazy: false,
		groups: vec![],
		ranges: vec![],
		freshness: model::Freshness::Fresh,
		start: 0,
		slots: vec![Some(model::MemberSlot::Person(model::Member {
			roles: vec![],
			user: user.clone(),
			nick: None,
			status: Some("idle".into()),
			custom_status: Some("Server status".into()),
			activities: vec![],
			clients: model::ClientPlatforms::default(),
		}))],
	});
	state.direct_presences.push(model::MemberPresence {
		user: user.id,
		status: Some("online".into()),
		custom_status: Some("Direct status".into()),
		activities: vec![],
		clients: model::ClientPlatforms::default(),
	});
	assert_eq!(
		presence(&state, user.id, Some(Id(10))).1,
		Some("Server status")
	);
	assert_eq!(presence(&state, user.id, None).1, Some("Direct status"));
	state.gateway_connected = false;
	state.demo = false;
	assert_eq!(
		presence(&state, user.id, None),
		(None, None, [].as_slice(), model::ClientPlatforms::default())
	);
	// Known guild presence survives a reconnect; losing the list clears it.
	assert_eq!(
		presence(&state, user.id, Some(Id(10))).1,
		Some("Server status")
	);
	state.members.as_mut().unwrap().freshness = model::Freshness::Unavailable;
	assert_eq!(
		presence(&state, user.id, Some(Id(10))),
		(None, None, [].as_slice(), model::ClientPlatforms::default())
	);
}

#[test]
fn popout_shows_selected_data_beside_anchor_and_closes_with_escape() {
	let user = User {
		id: Id(2),
		name: "Synthetic person".into(),
		avatar: None,
		webhook: false,
		kind: Default::default(),
		discriminator: 0,
		primary_guild: None,
	};
	let profile = ProfileView {
		user: user.id,
		guild: None,
		request: 1,
		loading: false,
		error: None,
		data: Some(synthetic(&user, Some(Id(9)))),
	};
	let state = State {
		user: Some(user.clone()),
		demo: true,
		..Default::default()
	};
	let ctx = egui::Context::default();
	let mut images = Avatars::default();
	let mut opening = None;
	let mut painted = String::new();
	let anchor = pos2(120.0, 300.0);
	for _ in 0..3 {
		let output = ctx.run_ui(input(vec2(1000.0, 900.0), vec![]), |ui| {
			assert!(
				show(
					ui,
					&user,
					Some(&profile),
					&state,
					&mut images,
					&mut opening,
					&mut FormatCache::default(),
					true,
					anchor
				)
				.is_none()
			);
		});
		for shape in &output.shapes {
			text(&shape.shape, &mut painted);
		}
		assert!(output.platform_output.commands.is_empty());
		output.drop_without_applying_deltas();
	}
	assert!(
		painted.contains("Synthetic person")
			&& painted.contains("ABOUT ME")
			&& painted.contains("they / them")
			&& painted.contains("SRN")
	);
	assert!(!painted.contains("Mutual Server"));
	assert!(!painted.contains("Mutual Friend"));
	assert!(images.take_requests().is_empty());
	let rect = ctx.memory(|m| m.area_rect(egui::Id::unique("user-profile-popout")));
	let rect = rect.expect("popout area");
	assert!((rect.left() - (anchor.x + 12.0)).abs() < 1.0);
	assert!((rect.width() - WIDTH).abs() <= 2.0);
	assert!(rect.top() <= anchor.y && rect.bottom() >= anchor.y);

	// Near the right edge the card flips to the left of the anchor and stays in view.
	let right_anchor = pos2(950.0, 100.0);
	let output = ctx.run_ui(input(vec2(1000.0, 900.0), vec![]), |ui| {
		show(
			ui,
			&user,
			Some(&profile),
			&state,
			&mut images,
			&mut opening,
			&mut FormatCache::default(),
			true,
			right_anchor,
		);
	});
	output.drop_without_applying_deltas();
	let rect = ctx
		.memory(|m| m.area_rect(egui::Id::unique("user-profile-popout")))
		.unwrap();
	assert!(rect.right() <= right_anchor.x - 12.0 + 1.0);

	let output = ctx.run_ui(
		input(
			vec2(1000.0, 900.0),
			vec![egui::Event::Key {
				key: egui::Key::Escape,
				physical_key: None,
				pressed: true,
				repeat: false,
				modifiers: egui::Modifiers::NONE,
			}],
		),
		|ui| {
			assert!(matches!(
				show(
					ui,
					&user,
					Some(&profile),
					&state,
					&mut images,
					&mut opening,
					&mut FormatCache::default(),
					true,
					anchor
				),
				Some(Action::Close)
			));
		},
	);
	output.drop_without_applying_deltas();
}

#[test]
fn server_profile_shows_assigned_known_roles() {
	let mut state = test_support::demo_state();
	for (id, name, color, position) in [
		(Id(101), "Maintainer", 0x5865f2, 2),
		(Id(102), "Contributor", 0, 1),
	] {
		state.apply(client_core::Envelope {
			generation: state.generation,
			event: client_core::Event::Permissions(client_core::permissions::Event::Role {
				guild: Id(10),
				role: model::permissions::Role {
					id,
					bits: 0,
					name: name.into(),
					color,
					secondary_color: None,
					tertiary_color: None,
					position,
					hoist: false,
				},
			}),
		});
	}
	let user = test_support::message(1, Id(20)).author;
	let mut data = synthetic(&user, Some(Id(10)));
	data.guild.as_mut().unwrap().roles = vec![Id(101), Id(102), Id(999)];
	let profile = ProfileView {
		user: user.id,
		guild: Some(Id(10)),
		request: 1,
		loading: false,
		error: None,
		data: Some(data),
	};
	let ctx = egui::Context::default();
	let mut images = Avatars::default();
	let mut opening = None;
	let mut painted = String::new();
	for _ in 0..3 {
		let output = ctx.run_ui(input(vec2(700.0, 800.0), vec![]), |ui| {
			show(
				ui,
				&user,
				Some(&profile),
				&state,
				&mut images,
				&mut opening,
				&mut FormatCache::default(),
				true,
				pos2(20.0, 70.0),
			);
		});
		for shape in &output.shapes {
			text(&shape.shape, &mut painted);
		}
		output.drop_without_applying_deltas();
	}
	assert!(painted.contains("ROLES"), "{painted}");
	assert!(painted.contains("Maintainer"), "{painted}");
	assert!(painted.contains("Contributor"), "{painted}");
	assert!(!painted.contains("Role 999"), "{painted}");
}

#[test]
fn clicking_outside_closes_but_clicking_inside_keeps_the_popout() {
	let user = User {
		id: Id(2),
		name: "Synthetic person".into(),
		avatar: None,
		webhook: false,
		kind: Default::default(),
		discriminator: 0,
		primary_guild: None,
	};
	let state = State::default();
	let ctx = egui::Context::default();
	let mut images = Avatars::default();
	let mut opening = None;
	let anchor = pos2(100.0, 100.0);
	let output = ctx.run_ui(input(vec2(800.0, 600.0), vec![]), |ui| {
		show(
			ui,
			&user,
			None,
			&state,
			&mut images,
			&mut opening,
			&mut FormatCache::default(),
			true,
			anchor,
		);
	});
	output.drop_without_applying_deltas();
	let rect = ctx
		.memory(|m| m.area_rect(egui::Id::unique("user-profile-popout")))
		.unwrap();
	for (pos, closes) in [(rect.center(), false), (pos2(700.0, 550.0), true)] {
		let output = ctx.run_ui(
			input(
				vec2(800.0, 600.0),
				vec![
					egui::Event::PointerMoved(pos),
					egui::Event::PointerButton {
						pos,
						button: egui::PointerButton::Primary,
						pressed: true,
						modifiers: egui::Modifiers::NONE,
					},
				],
			),
			|ui| {
				let action = show(
					ui,
					&user,
					None,
					&state,
					&mut images,
					&mut opening,
					&mut FormatCache::default(),
					true,
					anchor,
				);
				assert_eq!(matches!(action, Some(Action::Close)), closes);
			},
		);
		output.drop_without_applying_deltas();
	}
}

#[test]
fn countdown_takes_precedence_and_stops_at_zero() {
	assert_eq!(
		activity_timer(None, Some(131_000), 1_000).as_deref(),
		Some("2:10 remaining")
	);
	assert_eq!(
		activity_timer(Some(0), Some(131_000), 1_000).as_deref(),
		Some("2:10 remaining")
	);
	assert_eq!(
		activity_timer(None, Some(131_000), 132_000).as_deref(),
		Some("0:00 remaining")
	);
	assert_eq!(
		activity_timer(Some(1_000), None, 131_000).as_deref(),
		Some("2:10")
	);
}
