use super::*;
use client_core::MAX_CONTENT;

#[test]
fn paste_into_an_idle_conversation_focuses_composer_without_sending() {
	let ctx = egui::Context::default();
	let mut state = edit_state();
	let mut view = MessagingUi::default();
	let frame = |view: &mut MessagingUi, state: &mut State, events| {
		let mut commands = Vec::new();
		let output = ctx.run_ui(
			egui::RawInput {
				screen_rect: Some(egui::Rect::from_min_size(
					egui::Pos2::ZERO,
					egui::vec2(1000.0, 700.0),
				)),
				events,
				focused: true,
				..Default::default()
			},
			|ui| {
				commands = view.show(ui, state);
			},
		);
		output.drop_without_applying_deltas();
		commands
	};
	for _ in 0..3 {
		frame(&mut view, &mut state, vec![]);
	}
	ctx.memory_mut(|memory| {
		if let Some(id) = memory.focused() {
			memory.surrender_focus(id);
		}
	});
	let channel = state.selected.unwrap();
	state.drafts.remove(&channel);
	let commands = frame(
		&mut view,
		&mut state,
		vec![egui::Event::Paste("Pasted offline text".into())],
	);
	let request = view
		.attachment_paste_requested
		.take()
		.expect("idle paste is admitted to the existing bounded clipboard worker");
	assert!(ctx.memory(|memory| memory.has_focus(request.target)));
	assert!(request.image.is_none());
	let text = request.text.unwrap();
	assert_eq!(text, "Pasted offline text");
	view.upload_busy = false;
	view.pasted_text = Some((channel, request.target, text));
	let completion_commands = frame(&mut view, &mut state, vec![]);
	assert_eq!(
		state.drafts.get(&channel).map(String::as_str),
		Some("Pasted offline text")
	);
	assert!(
		completion_commands
			.iter()
			.all(|command| !matches!(command, Command::Send { .. } | Command::Edit { .. }))
	);
	assert!(
		!commands
			.iter()
			.any(|command| matches!(command, Command::Send { .. } | Command::Edit { .. }))
	);
}

#[test]
fn diagnostics_shortcut_copies_existing_report_and_respects_key_capture() {
	let ctx = egui::Context::default();
	let mut state = test_support::demo_state();
	let mut view = MessagingUi::default();
	let event = || egui::Event::Key {
		key: egui::Key::F12,
		physical_key: None,
		pressed: true,
		repeat: false,
		modifiers: egui::Modifiers::NONE,
	};
	for (assigned, capturing, composing, copies) in [
		(false, false, false, false),
		(true, false, false, true),
		(true, true, false, false),
		(true, false, true, false),
	] {
		view.keybinds.copy_issue_diagnostics =
			model::KeyChord::new(if assigned { "F12" } else { "" }, 0);
		view.keybind_capture = capturing.then_some(model::KeybindAction::ToggleMute);
		view.ime_active = composing;
		let expected = view.diagnostic_info(&ctx);
		let output =
			ctx.run_ui(
				egui::RawInput {
					focused: true,
					events: vec![
						egui::Event::Key {
							key: egui::Key::F12,
							physical_key: None,
							pressed: false,
							repeat: false,
							modifiers: egui::Modifiers::NONE,
						},
						event(),
					],
					..Default::default()
				},
				|ui| {
					assert!(!view.show(ui, &mut state).iter().any(|command| matches!(
						command,
						Command::Send { .. } | Command::Edit { .. }
					)));
				},
			);
		assert_eq!(
			output.platform_output.commands.iter().any(
				|command| matches!(command, egui::OutputCommand::CopyText(text) if text == &expected)
			),
			copies
		);
		output.drop_without_applying_deltas();
	}
}

#[test]
fn a_bound_mouse_button_holds_push_to_mute_instead_of_navigating() {
	let mut view = MessagingUi::default();
	assert!(!view.wants_mouse_buttons());
	assert!(!view.button_claimed(egui::PointerButton::Middle));
	view.keybinds.push_to_mute = model::KeyChord::new("MouseExtra1", 0);
	assert!(view.wants_mouse_buttons());
	assert!(view.button_claimed(egui::PointerButton::Extra1));
	assert!(!view.button_claimed(egui::PointerButton::Extra2));
	let ctx = egui::Context::default();
	for focused in [true, false] {
		ctx.run_ui(
			egui::RawInput {
				focused,
				events: vec![egui::Event::PointerButton {
					pos: egui::pos2(10.0, 10.0),
					button: egui::PointerButton::Extra1,
					pressed: true,
					modifiers: egui::Modifiers::NONE,
				}],
				..Default::default()
			},
			|ui| {
				assert_eq!(view.push_to_mute_down(ui.ctx()), focused);
				assert!(!view.push_to_talk_down(ui.ctx()));
			},
		)
		.drop_without_applying_deltas();
	}
}

#[test]
fn an_unmodified_diagnostics_key_does_not_replace_the_clipboard_while_typing() {
	let ctx = egui::Context::default();
	let mut state = edit_state();
	state.demo = true;
	let mut view = MessagingUi::default();
	view.keybinds.copy_issue_diagnostics = model::KeyChord::new("C", 0);
	for events in [
		vec![],
		vec![egui::Event::Text("seed".into())],
		vec![
			egui::Event::Key {
				key: egui::Key::C,
				physical_key: None,
				pressed: true,
				repeat: false,
				modifiers: egui::Modifiers::NONE,
			},
			egui::Event::Text("c".into()),
		],
	] {
		let output = ctx.run_ui(
			egui::RawInput {
				focused: true,
				events,
				screen_rect: Some(egui::Rect::from_min_size(
					egui::Pos2::ZERO,
					egui::vec2(900.0, 600.0),
				)),
				..Default::default()
			},
			|ui| {
				view.show(ui, &mut state);
			},
		);
		assert!(
			!output
				.platform_output
				.commands
				.iter()
				.any(|command| matches!(command, egui::OutputCommand::CopyText(_)))
		);
		output.drop_without_applying_deltas();
	}
	assert!(
		state
			.selected
			.and_then(|channel| state.drafts.get(&channel))
			.is_some_and(|draft| draft.ends_with('c')),
		"the diagnostic shortcut leaves normal typing intact"
	);
}

#[test]
fn public_host_button_stays_below_attachment_card() {
	let ctx = egui::Context::default();
	let mut view = MessagingUi::default();
	view.preview_attachment("synthetic.pdf", 100, None);
	for _ in 0..2 {
		let output = ctx.run_ui(Default::default(), |ui| view.attachment_tray(ui, true, 0));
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
		assert!(text_rect("Share link instead…").top() > text_rect("synthetic.pdf").bottom());
		output.drop_without_applying_deltas();
	}
}

#[test]
fn download_cancel_remains_visible_without_a_text_composer() {
	for selection in [None, Some(Id(10))] {
		let mut state = edit_state();
		state.demo = true;
		state.selected = selection;
		state.channels[0].kind = 2;
		let mut messaging = MessagingUi::default();
		messaging.downloads().active = true;
		messaging.downloads().status = "Saving synthetic attachment".into();
		let ctx = egui::Context::default();
		let output = ctx.run_ui(egui::RawInput::default(), |ui| {
			messaging.show(ui, &mut state);
		});
		assert!(output.shapes.iter().any(|shape| {
			matches!(&shape.shape, egui::Shape::Text(text) if text.galley.job.text == "Cancel download")
		}));
		output.drop_without_applying_deltas();
	}
}

#[test]
fn emoticon_conversion_composer_on_off_and_rejected_sends_keep_raw_drafts() {
	for enabled in [false, true] {
		for rejection in [None, Some("budget"), Some("oversized")] {
			let mut state = edit_state();
			if rejection == Some("budget") {
				for _ in 0..64 {
					state.drafts.insert(Id(10), "Queued".into());
					assert!(state.prepare_send().is_some());
				}
			}
			state.drafts.insert(Id(10), "Hello :)".into());
			let mut view = MessagingUi {
				convert_emoticons: enabled,
				focus_switched_composer: true,
				attachment: (rejection == Some("oversized"))
					.then(|| ("large.txt".into(), 500 * 1024 * 1024 + 1)),
				..Default::default()
			};
			let ctx = egui::Context::default();
			for _ in 0..2 {
				edit_frame(&ctx, &mut view, &mut state, vec![]);
			}
			let commands = edit_frame(
				&ctx,
				&mut view,
				&mut state,
				vec![edit_key(egui::Key::Enter)],
			);
			if rejection.is_some() {
				assert!(
					!commands
						.iter()
						.any(|command| matches!(command, Command::Send { .. }))
				);
				assert_eq!(state.drafts[&Id(10)], "Hello :)");
			} else {
				let expected = if enabled { "Hello 🙂" } else { "Hello :)" };
				assert!(commands.iter().any(
					|command| matches!(command, Command::Send { content, .. } if content == expected)
				));
			}
		}
	}
}

#[test]
fn clear_urls_changes_the_final_send_command_only_when_enabled() {
	let dirty = "See https://youtu.be/abc?si=tracker123&t=42";
	let cleaned = "See https://youtu.be/abc?t=42";
	for (enabled, expected) in [(false, dirty), (true, cleaned)] {
		let mut state = edit_state();
		let channel = state.selected.unwrap();
		state.drafts.insert(channel, dirty.into());
		let mut view = MessagingUi {
			clear_urls: enabled,
			..Default::default()
		};
		let mut commands = vec![];
		view.submit_composer(&mut state, &egui::Context::default(), &mut commands);
		assert!(
			matches!(commands.as_slice(), [Command::Send { content, .. }] if content == expected),
			"clear_urls={enabled}"
		);
	}
}

#[test]
fn better_upload_button_drives_real_attach_request_and_menu_sinks() {
	#[derive(Clone, Copy, Debug)]
	enum Activation {
		Pointer(egui::PointerButton),
		Key(egui::Key, egui::Modifiers),
	}
	use Activation::{Key, Pointer};
	for (enabled, can_attach, activation, expect_attach, expect_menu) in [
		(
			false,
			true,
			Pointer(egui::PointerButton::Primary),
			false,
			true,
		),
		(
			true,
			true,
			Pointer(egui::PointerButton::Primary),
			true,
			false,
		),
		(
			true,
			true,
			Pointer(egui::PointerButton::Secondary),
			false,
			true,
		),
		(
			true,
			true,
			Key(egui::Key::Space, egui::Modifiers::NONE),
			true,
			false,
		),
		(
			true,
			true,
			Key(egui::Key::Enter, egui::Modifiers::NONE),
			true,
			false,
		),
		(
			true,
			true,
			Key(egui::Key::F10, egui::Modifiers::SHIFT),
			false,
			true,
		),
		(
			true,
			false,
			Pointer(egui::PointerButton::Primary),
			false,
			true,
		),
		(
			true,
			false,
			Key(egui::Key::Enter, egui::Modifiers::NONE),
			false,
			true,
		),
	] {
		let ctx = egui::Context::default();
		let state = edit_state();
		let channel = state.selected.unwrap();
		let mut view = MessagingUi {
			better_upload_button: enabled,
			..Default::default()
		};
		let mut frame = |events| {
			let mut attach = None;
			let mut menu_id = None;
			let output = ctx.run_ui(
				egui::RawInput {
					screen_rect: Some(egui::Rect::from_min_size(
						egui::Pos2::ZERO,
						egui::vec2(400.0, 300.0),
					)),
					events,
					focused: true,
					..Default::default()
				},
				|ui| {
					let response = icons::button(
						ui,
						icons::Icon::Attach,
						28.0,
						&crate::i18n::translate("lib-ime-updates-text-attach-files"),
					);
					menu_id = Some(
						response
							.id
							.with(("composer-add", state.generation, channel)),
					);
					view.attachment_control(&response, &state, channel, can_attach, true);
					attach = Some(response);
				},
			);
			output.drop_without_applying_deltas();
			(
				attach.expect("attachment control"),
				menu_id.expect("attachment menu"),
			)
		};
		frame(vec![]);
		let (attach, menu_id) = frame(vec![]);
		match activation {
			Pointer(button) => {
				let point = attach.rect.center();
				for pressed in [true, false] {
					frame(vec![
						egui::Event::PointerMoved(point),
						egui::Event::PointerButton {
							pos: point,
							button,
							pressed,
							modifiers: egui::Modifiers::NONE,
						},
					]);
				}
			}
			Key(key, modifiers) => {
				attach.request_focus();
				frame(vec![egui::Event::Key {
					key,
					physical_key: None,
					pressed: true,
					repeat: false,
					modifiers,
				}]);
			}
		}
		frame(vec![]);
		assert_eq!(
			view.attach_requested, expect_attach,
			"enabled={enabled}, can_attach={can_attach}, activation={activation:?}"
		);
		assert_eq!(
			egui::Popup::is_id_open(&ctx, menu_id),
			expect_menu,
			"enabled={enabled}, can_attach={can_attach}, activation={activation:?}"
		);
	}
}

#[test]
fn emoticon_conversion_edits_wait_for_confirmation_and_keep_raw_text_on_failure() {
	for success in [false, true] {
		let mut state = edit_state();
		let mut view = MessagingUi {
			convert_emoticons: true,
			editing: Some((Id(10), Id(20), "Hello :)".into())),
			..Default::default()
		};
		let ctx = egui::Context::default();
		edit_frame(&ctx, &mut view, &mut state, vec![]);
		let commands = edit_frame(
			&ctx,
			&mut view,
			&mut state,
			vec![edit_key(egui::Key::Enter)],
		);
		let [
			Command::Edit {
				content, request, ..
			},
		] = commands.as_slice()
		else {
			panic!("One converted edit")
		};
		assert_eq!(content, "Hello 🙂");
		assert_eq!(view.editing.as_ref().unwrap().2, "Hello :)");
		assert_eq!(state.timeline.get(Id(20)).unwrap().content, "Hello 🙂");
		// An optimistic update and an unrelated result must not close the editor.
		let confirmed = state.timeline.get(Id(20)).unwrap().clone();
		state.apply_edit_result(Id(10), Id(20), request + 1, Ok(confirmed.clone()));
		edit_frame(&ctx, &mut view, &mut state, vec![]);
		assert!(view.has_edit());
		// Navigation must retain the submitted value and the raw draft.
		state.selected = Some(Id(11));
		edit_frame(&ctx, &mut view, &mut state, vec![]);
		state.selected = Some(Id(10));
		let result = if success {
			Ok(confirmed)
		} else {
			Err(client_core::auth::Failure::Network)
		};
		state.apply_edit_result(Id(10), Id(20), *request, result);
		edit_frame(&ctx, &mut view, &mut state, vec![]);
		assert_eq!(state.drafts[&Id(10)], "Unsent draft 👋");
		assert!(view.edit_sent.is_none());
		if success {
			assert!(!view.has_edit());
		} else {
			assert_eq!(view.editing.as_ref().unwrap().2, "Hello :)");
			assert!(state.message_actions.failed_edits.is_empty());
			let retry = edit_frame(
				&ctx,
				&mut view,
				&mut state,
				vec![edit_key(egui::Key::Enter)],
			);
			assert!(
				matches!(retry.as_slice(), [Command::Edit { content, .. }] if content == "Hello 🙂")
			);
		}
	}
}

#[test]
fn emoticon_conversion_failed_noop_edit_and_success_with_newer_input_stay_open() {
	for success in [false, true] {
		let ctx = egui::Context::default();
		let mut state = edit_state();
		let mut original = state.timeline.get(Id(20)).unwrap().clone();
		original.content = "Hello 🙂".into();
		state.timeline.insert(original, true, false).unwrap();
		let mut view = MessagingUi {
			convert_emoticons: true,
			editing: Some((Id(10), Id(20), "Hello :)".into())),
			..Default::default()
		};
		edit_frame(&ctx, &mut view, &mut state, vec![]);
		let commands = edit_frame(
			&ctx,
			&mut view,
			&mut state,
			vec![edit_key(egui::Key::Enter)],
		);
		let [Command::Edit { request, .. }] = commands.as_slice() else {
			panic!()
		};
		if success {
			edit_frame(
				&ctx,
				&mut view,
				&mut state,
				vec![egui::Event::Text(" newer".into())],
			);
		}
		let kept = view.editing.as_ref().unwrap().2.clone();
		let result = if success {
			Ok(state.timeline.get(Id(20)).unwrap().clone())
		} else {
			Err(client_core::auth::Failure::Network)
		};
		state.apply_edit_result(Id(10), Id(20), *request, result);
		edit_frame(&ctx, &mut view, &mut state, vec![]);
		assert_eq!(view.editing.as_ref().unwrap().2, kept);
		assert!(view.edit_sent.is_none());
	}
}

fn edit_state() -> State {
	let user = model::User {
		id: Id(1),
		name: "Alex".into(),
		avatar: None,
		webhook: false,
		kind: Default::default(),
		discriminator: 0,
		primary_guild: None,
	};
	let mut state = State {
		selected: Some(Id(10)),
		channels: vec![model::Channel {
			id: Id(10),
			guild: None,
			parent_id: None,
			kind: 1,
			name: "Synthetic edit conversation".into(),
			position: 0,
			recipients: vec![],
			last_message: None,
			member_list_id: None,
			tags: None,
			message_count: None,
			icon: None,
		}],
		user: Some(user.clone()),
		demo: true,
		freshness: Freshness::Fresh,
		auth: client_core::auth::AuthState::Authenticated,
		gateway_connected: true,
		..Default::default()
	};
	state
		.timeline
		.insert(
			model::Message {
				poll: None,
				sticker_items: vec![],
				id: Id(20),
				channel: Id(10),
				author: user,
				content: "Original".into(),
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
				reactions: None,
				embeds_suppressed: false,
			},
			false,
			false,
		)
		.unwrap();
	state.drafts.insert(Id(10), "Unsent draft 👋".into());
	state
}

fn edit_frame(
	ctx: &egui::Context,
	view: &mut MessagingUi,
	state: &mut State,
	events: Vec<egui::Event>,
) -> Vec<Command> {
	let mut commands = vec![];
	let output = ctx.run_ui(
		egui::RawInput {
			events,
			..Default::default()
		},
		|ui| {
			view.composer(ui, state, state.selected.unwrap(), ctx, &mut commands);
		},
	);
	output.drop_without_applying_deltas();
	// This helper simulates key taps; raw-input tests explicitly model held keys.
	ctx.input_mut(|i| i.keys_down.clear());
	commands
}

fn edit_key(key: egui::Key) -> egui::Event {
	egui::Event::Key {
		key,
		physical_key: None,
		pressed: true,
		repeat: false,
		modifiers: egui::Modifiers::NONE,
	}
}

#[test]
fn quiet_composer_paste_allows_full_payload_and_marker_only_enter_preserves_draft() {
	let ctx = egui::Context::default();
	let mut view = MessagingUi {
		focus_switched_composer: true,
		..Default::default()
	};
	let mut state = edit_state();
	let channel = state.selected.unwrap();
	state.drafts.insert(channel, "@silent".into());
	for _ in 0..2 {
		edit_frame(&ctx, &mut view, &mut state, vec![]);
	}
	let command = edit_frame(
		&ctx,
		&mut view,
		&mut state,
		vec![edit_key(egui::Key::Enter)],
	);
	assert!(!command.iter().any(|c| matches!(c, Command::Send { .. })));
	assert_eq!(state.drafts[&channel], "@silent");
	assert!(state.pending.is_empty());
	state.drafts.insert(channel, String::new());
	let full = format!("@silent {}", "x".repeat(MAX_CONTENT));
	edit_frame(
		&ctx,
		&mut view,
		&mut state,
		vec![egui::Event::Paste(full.clone())],
	);
	let clipboard = view.attachment_paste_requested.take().unwrap();
	view.pasted_text = Some((channel, clipboard.target, clipboard.text.unwrap()));
	view.upload_busy = false;
	edit_frame(&ctx, &mut view, &mut state, vec![]);
	assert_eq!(state.drafts[&channel], full);
	let command = edit_frame(
		&ctx,
		&mut view,
		&mut state,
		vec![edit_key(egui::Key::Enter)],
	);
	assert!(
		command
			.iter()
			.any(|c| matches!(c, Command::Send { content, .. } if content == &full))
	);
}

#[test]
fn composer_enter_ignores_idle_linux_ime_updates() {
	for editing in [false, true] {
		for shift in [false, true] {
			for ime in [
				egui::ImeEvent::Preedit {
					text: String::new(),
					active_range_chars: None,
				},
				egui::ImeEvent::Preedit {
					text: String::new(),
					active_range_chars: Some(0..0),
				},
				egui::ImeEvent::Commit(String::new()),
			] {
				let ctx = egui::Context::default();
				ctx.set_os(egui::os::OperatingSystem::Nix);
				let mut state = edit_state();
				state.drafts.insert(Id(10), "Message".into());
				let mut view = MessagingUi::default();
				if editing {
					view.editing = Some((Id(10), Id(20), "Changed".into()));
				}
				ctx.run_ui(Default::default(), |ui| {
					view.composer(ui, &mut state, Id(10), &ctx, &mut vec![]);
					ctx.memory_mut(|m| {
						m.request_focus(ui.make_persistent_id(if editing {
							"message-edit"
						} else {
							"message-input"
						}))
					});
				})
				.drop_without_applying_deltas();
				let mut enter = edit_key(egui::Key::Enter);
				if let egui::Event::Key { modifiers, .. } = &mut enter {
					modifiers.shift = shift;
				}
				let commands = edit_frame(
					&ctx,
					&mut view,
					&mut state,
					vec![egui::Event::Ime(ime), enter],
				);
				if shift {
					assert!(commands.is_empty());
					let text = if editing {
						&view.editing.as_ref().unwrap().2
					} else {
						&state.drafts[&Id(10)]
					};
					assert!(text.contains('\n'));
				} else if editing {
					assert!(
						matches!(commands.as_slice(), [Command::Edit { content, .. }] if content == "Changed")
					);
				} else {
					assert!(
						matches!(commands.as_slice(), [Command::Send { content, .. }] if content == "Message")
					);
				}
			}
		}
	}
}

#[test]
fn composer_enter_dismissing_composition_does_not_send() {
	for finish in [
		egui::ImeEvent::Preedit {
			text: String::new(),
			active_range_chars: None,
		},
		egui::ImeEvent::Commit(String::new()),
		egui::ImeEvent::Commit("composed".into()),
	] {
		let ctx = egui::Context::default();
		ctx.set_os(egui::os::OperatingSystem::Nix);
		let mut state = edit_state();
		let mut view = MessagingUi::default();
		ctx.run_ui(Default::default(), |ui| {
			view.composer(ui, &mut state, Id(10), &ctx, &mut vec![]);
			ctx.memory_mut(|m| m.request_focus(ui.make_persistent_id("message-input")));
		})
		.drop_without_applying_deltas();
		assert!(
			edit_frame(
				&ctx,
				&mut view,
				&mut state,
				vec![egui::Event::Ime(egui::ImeEvent::Preedit {
					text: "composition".into(),
					active_range_chars: None,
				})]
			)
			.is_empty()
		);
		assert!(view.ime_active);
		assert!(
			edit_frame(
				&ctx,
				&mut view,
				&mut state,
				vec![egui::Event::Ime(finish), edit_key(egui::Key::Enter)]
			)
			.is_empty()
		);
		assert!(!view.ime_active);
		assert!(matches!(
			edit_frame(
				&ctx,
				&mut view,
				&mut state,
				vec![
					egui::Event::Ime(egui::ImeEvent::Preedit {
						text: String::new(),
						active_range_chars: None,
					}),
					edit_key(egui::Key::Enter)
				]
			)
			.as_slice(),
			[Command::Send { .. }]
		));
	}
}

#[test]
fn joined_invite_cards_open_servers_without_joining_and_preserve_drafts() {
	fn button_rect(shape: &egui::Shape, label: &str) -> Option<egui::Rect> {
		match shape {
			egui::Shape::Text(text) if text.galley.job.text == label => {
				Some(text.galley.rect.translate(text.pos.to_vec2()))
			}
			egui::Shape::Vec(shapes) => shapes.iter().find_map(|shape| button_rect(shape, label)),
			_ => None,
		}
	}
	let ctx = egui::Context::default();
	design::apply(&ctx);
	let mut state = edit_state();
	state.demo = false;
	state.guilds.push(model::Guild {
		default_message_notifications: None,
		stickers: None,
		id: Id(100),
		name: "Synthetic invited server".into(),
		icon: None,
		emojis: None,
	});
	let mut channel = state.channels[0].clone();
	channel.id = Id(12);
	channel.guild = Some(Id(100));
	channel.kind = 0;
	state.channels.push(channel);
	state.last_viewed_channels.push((Id(100), Id(12)));
	state
		.permissions
		.replace(test_support::permission_snapshot(&state))
		.unwrap();
	let mut message = state.timeline.get(Id(20)).unwrap().clone();
	message.content = "https://discord.gg/synthetic".into();
	state.timeline.insert(message, true, false).unwrap();
	state.invites.insert(
		"synthetic".into(),
		(
			std::time::Instant::now(),
			Some(Ok(model::InvitePreview {
				guild: Id(100),
				embed: model::Embed {
					title: Some("Synthetic invited server".into()),
					..Default::default()
				},
			})),
		),
	);
	let mut view = MessagingUi::default();
	view.reading_preferences.show_members = false;
	let drafts = state.drafts.clone();
	let frame = |view: &mut MessagingUi, state: &mut State, events| {
		let mut commands = vec![];
		let output = ctx.run_ui(
			egui::RawInput {
				screen_rect: Some(egui::Rect::from_min_size(
					egui::Pos2::ZERO,
					egui::vec2(760.0, 700.0),
				)),
				events,
				..Default::default()
			},
			|ui| commands = view.show(ui, state),
		);
		let rect = output
			.shapes
			.iter()
			.find_map(|shape| button_rect(&shape.shape, "Go To Server"));
		output.drop_without_applying_deltas();
		(rect, commands)
	};
	for _ in 0..3 {
		frame(&mut view, &mut state, vec![]);
	}
	let point = frame(&mut view, &mut state, vec![])
		.0
		.expect("Go To Server")
		.center();
	let mut commands = vec![];
	for pressed in [true, false] {
		commands.extend(
			frame(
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
			)
			.1,
		);
	}
	commands.extend(frame(&mut view, &mut state, vec![]).1);
	assert_eq!((view.guild, state.selected), (Some(Id(100)), Some(Id(12))));
	assert_eq!(state.drafts, drafts);
	assert!(
		!commands
			.iter()
			.any(|command| matches!(command, Command::JoinInvite { .. }))
	);
	assert_eq!(
		commands
			.iter()
			.filter(|command| matches!(
				command,
				Command::History {
					channel: Id(12),
					..
				}
			))
			.count(),
		1
	);
}

#[test]
fn discord_chat_links_navigate_from_message_text_without_opening_a_browser() {
	fn link_rect(shape: &egui::Shape, label: &str) -> Option<egui::Rect> {
		match shape {
			egui::Shape::Text(text) if text.galley.job.text.trim() == label => {
				Some(text.galley.rect.translate(text.pos.to_vec2()))
			}
			egui::Shape::Vec(shapes) => shapes.iter().find_map(|shape| link_rect(shape, label)),
			_ => None,
		}
	}
	for (source, label, target_message) in [
		(
			"https://discord.com/channels/100/11",
			"https://discord.com/channels/100/11",
			None,
		),
		(
			"https://discord.com/channels/100/11/25",
			"Linked server",
			Some(Id(25)),
		),
		(
			"<HTTPS://DISCORD.COM:443/channels/100/11/25?jump=1#message>",
			"Linked server",
			Some(Id(25)),
		),
		(
			"[Other chat](https://discord.com/channels/100/11/25)",
			"Other chat",
			Some(Id(25)),
		),
	] {
		let ctx = egui::Context::default();
		let mut view = MessagingUi::default();
		let mut state = edit_state();
		let mut target = state.channels[0].clone();
		target.id = Id(11);
		target.guild = Some(Id(100));
		target.kind = 0;
		state.channels.push(target);
		state.guilds.push(model::Guild {
			default_message_notifications: None,
			stickers: None,
			id: Id(100),
			name: "Linked server".into(),
			icon: None,
			emojis: None,
		});
		state
			.permissions
			.replace(test_support::permission_snapshot(&state))
			.unwrap();
		let mut message = state.timeline.get(Id(20)).unwrap().clone();
		message.content = source.into();
		state.timeline.insert(message, true, false).unwrap();
		let drafts = state.drafts.clone();
		let frame = |view: &mut MessagingUi, state: &mut State, events| {
			let mut commands = vec![];
			let output = ctx.run_ui(
				egui::RawInput {
					screen_rect: Some(egui::Rect::from_min_size(
						egui::Pos2::ZERO,
						egui::vec2(1000.0, 700.0),
					)),
					events,
					..Default::default()
				},
				|ui| commands = view.show(ui, state),
			);
			assert!(
				!output
					.platform_output
					.commands
					.iter()
					.any(|command| matches!(command, egui::OutputCommand::OpenUrl(_)))
			);
			let rect = output
				.shapes
				.iter()
				.find_map(|shape| link_rect(&shape.shape, label));
			output.drop_without_applying_deltas();
			(rect, commands)
		};
		for _ in 0..3 {
			frame(&mut view, &mut state, vec![]);
		}
		// The chip's atomic URL selection slot identifies its exact hit geometry.
		// The resolved name also appears in the channel list/header, so it cannot
		// reliably identify the message-body link here.
		let point = frame(&mut view, &mut state, vec![])
			.0
			.expect("rendered chat link")
			.center();
		let mut commands = vec![];
		for pressed in [true, false] {
			commands.extend(
				frame(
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
				)
				.1,
			);
		}
		commands.extend(frame(&mut view, &mut state, vec![]).1);
		assert_eq!(state.selected, Some(Id(11)), "source: {source}");
		assert_eq!(view.guild, Some(Id(100)));
		assert_eq!(state.search_target, target_message);
		assert_eq!(state.drafts, drafts);
		assert_eq!(commands.iter().filter(|command| matches!(command, Command::History { channel: Id(11), before, .. } if *before == target_message.map(|id| Id(id.0 + 1)))).count(), 1);
		assert!(!commands.iter().any(|command| matches!(
			command,
			Command::Send { .. } | Command::Edit { .. } | Command::Delete { .. }
		)));
	}
}

#[test]
fn malformed_discord_origins_dispatch_externally_without_native_routes_or_metadata() {
	fn text_rect(shape: &egui::Shape, label: &str) -> Option<egui::Rect> {
		match shape {
			egui::Shape::Text(text) if text.galley.text().trim() == label => {
				Some(text.galley.rect.translate(text.pos.to_vec2()))
			}
			egui::Shape::Vec(shapes) => shapes.iter().find_map(|shape| text_rect(shape, label)),
			_ => None,
		}
	}
	for (raw, external, confirms) in [
		(
			"https://discord.com/not/../channels/100/11/25?jump=1#message",
			"https://discord.com/channels/100/11/25?jump=1#message",
			false,
		),
		(
			"https://discord.com/not/%2e%2e/channels/100/11/25?jump=1#message",
			"https://discord.com/channels/100/11/25?jump=1#message",
			false,
		),
		(
			"https://discord%2Ecom/channels/100/11/25",
			"https://discord.com/channels/100/11/25",
			false,
		),
		(
			"HTTPS://DISCORD.COM.EVIL.EXAMPLE:443/not/../channels/100/11/25?jump=1#message",
			"https://discord.com.evil.example/channels/100/11/25?jump=1#message",
			true,
		),
	] {
		assert!(markdown::discord_chat_link(raw).is_none());
		assert_eq!(markdown::external_url(raw).as_deref(), Some(external));
		for source in [raw.to_owned(), format!("<{raw}>")] {
			let ctx = egui::Context::default();
			let mut view = MessagingUi::default();
			view.reading_preferences.confirm_external_links = true;
			let mut state = edit_state();
			let mut target = state.channels[0].clone();
			target.id = Id(11);
			target.guild = Some(Id(100));
			target.kind = 0;
			target.name = "Malformed-origin cached target".into();
			state.channels.push(target);
			state.guilds.push(model::Guild {
				id: Id(100),
				name: "Malformed-origin cached server".into(),
				icon: None,
				emojis: None,
				stickers: None,
				default_message_notifications: None,
			});
			state
				.permissions
				.replace(test_support::permission_snapshot(&state))
				.unwrap();
			let mut message = state.timeline.get(Id(20)).unwrap().clone();
			message.content = source;
			state.timeline.insert(message, true, false).unwrap();
			let drafts = state.drafts.clone();
			let frame = |view: &mut MessagingUi, state: &mut State, events| {
				let mut commands = vec![];
				let output = ctx.run_ui(
					egui::RawInput {
						screen_rect: Some(egui::Rect::from_min_size(
							egui::Pos2::ZERO,
							egui::vec2(1000.0, 700.0),
						)),
						events,
						..Default::default()
					},
					|ui| commands = view.show(ui, state),
				);
				assert_eq!(state.selected, Some(Id(10)), "{raw}");
				assert!(
					state.search_target.is_none() && view.guild.is_none(),
					"{raw}"
				);
				assert_eq!(state.drafts, drafts);
				assert!(!commands.iter().any(|command| matches!(
					command,
					Command::History {
						channel: Id(11),
						..
					} | Command::Send { .. }
						| Command::Edit { .. }
						| Command::Delete { .. }
						| Command::Voice(_)
				)));
				for label in [
					"Malformed-origin cached target",
					"Malformed-origin cached server",
					"Unknown channel",
				] {
					assert!(
						output
							.shapes
							.iter()
							.all(|shape| text_rect(&shape.shape, label).is_none()),
						"No native destination chip for {raw}"
					);
				}
				assert!(output.platform_output.events.iter().all(|event| {
					let info = event.widget_info();
					info.role != egui::Role::Link
						|| info.label.as_deref().is_none_or(|label| {
							!label.contains("Jump to message")
								&& !label.contains("Malformed-origin cached")
						})
				}));
				let find = |label| {
					output
						.shapes
						.iter()
						.find_map(|shape| text_rect(&shape.shape, label))
				};
				let link = find(raw);
				let confirm = find("Open in Browser");
				let destination = find(external).is_some();
				let opened: Vec<_> = output
					.platform_output
					.commands
					.iter()
					.filter_map(|command| match command {
						egui::OutputCommand::OpenUrl(url) => Some(url.url.clone()),
						_ => None,
					})
					.collect();
				output.drop_without_applying_deltas();
				(link, confirm, destination, opened)
			};
			for _ in 0..3 {
				assert!(frame(&mut view, &mut state, vec![]).3.is_empty());
			}
			let point = frame(&mut view, &mut state, vec![])
				.0
				.expect("raw link label")
				.center();
			let click = |point, pressed| {
				vec![
					egui::Event::PointerMoved(point),
					egui::Event::PointerButton {
						pos: point,
						button: egui::PointerButton::Primary,
						pressed,
						modifiers: egui::Modifiers::NONE,
					},
				]
			};
			let mut opened = vec![];
			for pressed in [true, false] {
				opened.extend(frame(&mut view, &mut state, click(point, pressed)).3);
			}
			opened.extend(frame(&mut view, &mut state, vec![]).3);
			if confirms {
				assert!(opened.is_empty(), "Spoof hosts require confirmation");
				assert!(view.timeline.opening.is_some());
				let mut confirm = None;
				for _ in 0..3 {
					let (_, button, displayed, emitted) = frame(&mut view, &mut state, vec![]);
					assert!(emitted.is_empty());
					assert!(displayed, "Confirmation must show the actual destination");
					confirm = button;
				}
				let point = confirm.expect("external confirmation action").center();
				for pressed in [true, false] {
					opened.extend(frame(&mut view, &mut state, click(point, pressed)).3);
				}
			}
			// Genuine Discord origins retain the existing external-open exemption, but
			// neither raw path attacks nor encoded authorities become native navigation.
			assert_eq!(opened, [external.to_owned()], "{raw}");
			assert!(view.timeline.opening.is_none());
			assert!(frame(&mut view, &mut state, vec![]).3.is_empty());
		}
	}
}

#[test]
fn link_confirmation_escape_preserves_background_search_and_works_without_selection() {
	let ctx = egui::Context::default();
	let mut state = edit_state();
	let mut view = MessagingUi::default();
	view.reading_preferences.confirm_external_links = true;
	let frame = |view: &mut MessagingUi, state: &mut State, events| {
		let output = ctx.run_ui(
			egui::RawInput {
				screen_rect: Some(egui::Rect::from_min_size(
					egui::Pos2::ZERO,
					egui::vec2(1000.0, 700.0),
				)),
				events,
				..Default::default()
			},
			|ui| {
				view.show(ui, state);
			},
		);
		let emitted = output.platform_output.commands.len();
		output.drop_without_applying_deltas();
		assert_eq!(
			emitted, 0,
			"Showing or canceling a link never opens a browser"
		);
	};
	frame(&mut view, &mut state, vec![]);
	view.search.open = true;
	view.timeline.opening = Some("https://example.com/message".into());
	for _ in 0..3 {
		frame(&mut view, &mut state, vec![]);
	}
	frame(&mut view, &mut state, vec![edit_key(egui::Key::Escape)]);
	assert!(view.timeline.opening.is_none());
	assert!(
		view.search.open,
		"Escape belongs to the foreground confirmation"
	);
	state.selected = None;
	view.timeline.opening = Some("https://example.com/conversation".into());
	for _ in 0..3 {
		frame(&mut view, &mut state, vec![]);
	}
	assert!(view.timeline.opening.is_some());
	frame(&mut view, &mut state, vec![edit_key(egui::Key::Escape)]);
	assert!(view.timeline.opening.is_none());
}

#[test]
fn conversation_shortcut_preserves_edits_and_drafts_and_never_sends() {
	fn frame(
		ctx: &egui::Context,
		view: &mut MessagingUi,
		state: &mut State,
		events: Vec<egui::Event>,
	) -> Vec<Command> {
		let mut commands = Vec::new();
		let output = ctx.run_ui(
			egui::RawInput {
				screen_rect: Some(egui::Rect::from_min_size(
					egui::Pos2::ZERO,
					egui::vec2(1200.0, 800.0),
				)),
				focused: true,
				events,
				..Default::default()
			},
			|ui| commands.extend(view.show(ui, state)),
		);
		output.drop_without_applying_deltas();
		assert!(!commands.iter().any(|command| matches!(
			command,
			Command::Send { .. } | Command::Edit { .. } | Command::Voice(_)
		)));
		commands
	}
	let shortcut = || egui::Event::Key {
		key: egui::Key::K,
		physical_key: None,
		pressed: true,
		repeat: false,
		modifiers: egui::Modifiers::COMMAND,
	};
	let ctx = egui::Context::default();
	let mut state = edit_state();
	let mut other = state.channels[0].clone();
	other.id = Id(11);
	other.name = "Other conversation".into();
	state.channels.push(other);
	state.drafts.insert(Id(11), "Another unsent draft".into());
	let drafts = state.drafts.clone();
	let mut view = MessagingUi {
		editing: Some((Id(10), Id(20), "Keep this unfinished edit".into())),
		..Default::default()
	};
	frame(&ctx, &mut view, &mut state, vec![]);
	view.ime_active = true;
	frame(&ctx, &mut view, &mut state, vec![shortcut()]);
	assert!(
		!view.switcher.is_open(),
		"Do not interrupt an active composition"
	);
	view.ime_active = false;
	frame(&ctx, &mut view, &mut state, vec![shortcut()]);
	assert!(view.switcher.is_open());
	frame(&ctx, &mut view, &mut state, vec![]);
	frame(
		&ctx,
		&mut view,
		&mut state,
		vec![edit_key(egui::Key::Escape)],
	);
	assert!(!view.switcher.is_open());
	assert_eq!(state.selected, Some(Id(10)));
	assert_eq!(
		view.editing.as_ref().unwrap().2,
		"Keep this unfinished edit"
	);
	frame(&ctx, &mut view, &mut state, vec![shortcut()]);
	frame(&ctx, &mut view, &mut state, vec![]);
	frame(
		&ctx,
		&mut view,
		&mut state,
		vec![edit_key(egui::Key::ArrowDown)],
	);
	let commands = frame(
		&ctx,
		&mut view,
		&mut state,
		vec![edit_key(egui::Key::Enter)],
	);
	assert_eq!(state.selected, Some(Id(11)));
	assert!(commands.iter().any(|command| matches!(
		command,
		Command::History {
			channel: Id(11),
			..
		}
	)));
	assert!(!view.switcher.is_open());
	assert_eq!(state.drafts, drafts);
	assert_eq!(
		view.editing.as_ref().unwrap().2,
		"Keep this unfinished edit"
	);
	for _ in 0..3 {
		frame(&ctx, &mut view, &mut state, vec![]);
	}
	assert!(!view.focus_switched_composer);
	frame(
		&ctx,
		&mut view,
		&mut state,
		vec![egui::Event::Text(" typed".into())],
	);
	assert_eq!(state.drafts[&Id(11)], "Another unsent draft typed");
	assert_eq!(state.drafts[&Id(10)], drafts[&Id(10)]);
	assert_eq!(
		view.editing.as_ref().unwrap().2,
		"Keep this unfinished edit"
	);
}

#[test]
fn switcher_pointer_close_during_ime_cannot_commit_into_the_composer() {
	let ctx = egui::Context::default();
	let mut state = edit_state();
	let drafts = state.drafts.clone();
	let mut view = MessagingUi {
		editing: Some((Id(10), Id(20), "Keep this edit".into())),
		..Default::default()
	};
	let frame = |view: &mut MessagingUi, state: &mut State, events| {
		let mut commands = Vec::new();
		let output = ctx.run_ui(
			egui::RawInput {
				screen_rect: Some(egui::Rect::from_min_size(
					egui::Pos2::ZERO,
					egui::vec2(1200.0, 800.0),
				)),
				focused: true,
				events,
				..Default::default()
			},
			|ui| commands.extend(view.show(ui, state)),
		);
		assert!(
			!commands
				.iter()
				.any(|command| matches!(command, Command::Send { .. } | Command::Edit { .. }))
		);
		output
	};
	frame(&mut view, &mut state, vec![]).drop_without_applying_deltas();
	view.switcher.open(&ctx);
	frame(&mut view, &mut state, vec![]).drop_without_applying_deltas();
	let output = frame(&mut view, &mut state, vec![]);
	let close = output
		.shapes
		.iter()
		.find_map(|shape| match &shape.shape {
			egui::Shape::Text(text) if text.galley.job.text == "Close" => {
				Some(text.pos + text.galley.size() / 2.0)
			}
			_ => None,
		})
		.expect("Rendered picker Close control");
	output.drop_without_applying_deltas();
	frame(
		&mut view,
		&mut state,
		vec![egui::Event::Ime(egui::ImeEvent::Preedit {
			text: "Query composition".into(),
			active_range_chars: None,
		})],
	)
	.drop_without_applying_deltas();
	for pressed in [true, false] {
		frame(
			&mut view,
			&mut state,
			vec![
				egui::Event::PointerMoved(close),
				egui::Event::PointerButton {
					pos: close,
					button: egui::PointerButton::Primary,
					pressed,
					modifiers: egui::Modifiers::NONE,
				},
			],
		)
		.drop_without_applying_deltas();
	}
	assert!(
		view.switcher.is_open(),
		"Pointer close must wait for the query composition"
	);
	frame(
		&mut view,
		&mut state,
		vec![egui::Event::Ime(egui::ImeEvent::Commit(
			"Query composition".into(),
		))],
	)
	.drop_without_applying_deltas();
	frame(&mut view, &mut state, vec![edit_key(egui::Key::Escape)]).drop_without_applying_deltas();
	frame(&mut view, &mut state, vec![]).drop_without_applying_deltas();
	assert!(!view.switcher.is_open());
	assert!(
		!view.ime_active,
		"Query IME state must not leak into the composer"
	);
	assert_eq!(state.selected, Some(Id(10)));
	assert_eq!(state.drafts, drafts);
	assert_eq!(view.editing.as_ref().unwrap().2, "Keep this edit");
}

#[test]
fn inline_edit_uses_mentions_ime_and_preserves_draft_with_optimistic_updates() {
	// Restoring failed edits needs the full shell; keep editor IDs stable across frames.
	let edit_frame = |ctx: &egui::Context, view: &mut MessagingUi, state: &mut State, events| {
		let mut commands = Vec::new();
		let output = ctx.run_ui(
			egui::RawInput {
				screen_rect: Some(egui::Rect::from_min_size(
					egui::Pos2::ZERO,
					egui::vec2(1000.0, 700.0),
				)),
				events,
				..Default::default()
			},
			|ui| commands.extend(view.show(ui, state)),
		);
		output.drop_without_applying_deltas();
		ctx.input_mut(|input| input.keys_down.clear());
		commands
	};
	let ctx = egui::Context::default();
	let mut state = edit_state();
	let mut view = MessagingUi {
		editing: Some((Id(10), Id(20), "Original".into())),
		..Default::default()
	};
	view.reading_preferences.show_members = false;
	assert!(edit_frame(&ctx, &mut view, &mut state, vec![]).is_empty());
	assert!(
		edit_frame(
			&ctx,
			&mut view,
			&mut state,
			vec![egui::Event::Text(" @Al".into())]
		)
		.is_empty()
	);
	assert!(
		edit_frame(
			&ctx,
			&mut view,
			&mut state,
			vec![edit_key(egui::Key::Enter)]
		)
		.is_empty()
	);
	assert_eq!(view.editing.as_ref().unwrap().2, "Original <@1> ");
	assert!(
		edit_frame(
			&ctx,
			&mut view,
			&mut state,
			vec![
				egui::Event::Ime(egui::ImeEvent::Commit("語".into())),
				edit_key(egui::Key::Enter)
			]
		)
		.is_empty()
	);
	let commands = edit_frame(
		&ctx,
		&mut view,
		&mut state,
		vec![edit_key(egui::Key::Enter)],
	);
	assert!(
		matches!(commands.as_slice(), [Command::Edit { channel: Id(10), message: Id(20), content, .. }] if content.trim_end() == "Original <@1> 語")
	);
	assert!(view.has_edit(), "optimistic edits await confirmation");
	assert_eq!(
		state.timeline.get(Id(20)).unwrap().content,
		"Original <@1> 語\n"
	);
	let [Command::Edit { request, .. }] = commands.as_slice() else {
		panic!("Saving the edit emits one edit command");
	};
	state.apply_edit_result(
		Id(10),
		Id(20),
		*request,
		Err(client_core::auth::Failure::Network),
	);
	assert_eq!(state.timeline.get(Id(20)).unwrap().content, "Original");
	assert_eq!(
		state.message_actions.failed_edits[0].2,
		"Original <@1> 語\n"
	);
	assert_eq!(state.drafts[&Id(10)], "Unsent draft 👋");
	assert!(
		view.draft_changes.is_empty(),
		"edits must not overwrite unsent drafts"
	);
	assert!(edit_frame(&ctx, &mut view, &mut state, vec![]).is_empty());
	assert_eq!(view.editing.as_ref().unwrap().2, "Original <@1> 語\n");
	assert!(state.message_actions.failed_edits.is_empty());
	let commands = edit_frame(
		&ctx,
		&mut view,
		&mut state,
		vec![edit_key(egui::Key::Enter)],
	);
	let [Command::Edit { request, .. }] = commands.as_slice() else {
		panic!()
	};
	assert!(view.has_edit());
	let confirmed = state.timeline.get(Id(20)).unwrap().clone();
	view.editing = Some((Id(10), Id(20), "Newer input".into()));
	state.apply_edit_result(Id(10), Id(20), *request, Ok(confirmed));
	edit_frame(&ctx, &mut view, &mut state, vec![]);
	assert_eq!(view.editing.as_ref().unwrap().2, "Newer input");
	assert_eq!(state.drafts[&Id(10)], "Unsent draft 👋");
}

#[test]
fn inline_edit_survives_navigation_blocks_invalid_saves_and_cancels_without_sending() {
	let ctx = egui::Context::default();
	let mut state = edit_state();
	let mut view = MessagingUi {
		editing: Some((Id(10), Id(20), "Replacement".into())),
		..Default::default()
	};
	edit_frame(&ctx, &mut view, &mut state, vec![]);
	state.selected = Some(Id(11));
	edit_frame(&ctx, &mut view, &mut state, vec![]);
	assert_eq!(view.editing.as_ref().unwrap().2, "Replacement");
	assert!(!state.drafts.contains_key(&Id(11)));
	state.selected = Some(Id(10));
	edit_frame(&ctx, &mut view, &mut state, vec![]);
	state.freshness = Freshness::Stale;
	assert!(
		edit_frame(
			&ctx,
			&mut view,
			&mut state,
			vec![edit_key(egui::Key::Enter)]
		)
		.is_empty()
	);
	assert!(view.has_edit());
	state.freshness = Freshness::Fresh;
	let channels = std::mem::take(&mut state.channels);
	assert!(
		edit_frame(
			&ctx,
			&mut view,
			&mut state,
			vec![edit_key(egui::Key::Enter)]
		)
		.is_empty()
	);
	assert!(
		view.has_edit(),
		"Losing channel access keeps the unsaved edit"
	);
	state.channels = channels;
	state.user.as_mut().unwrap().id = Id(99);
	assert!(
		edit_frame(
			&ctx,
			&mut view,
			&mut state,
			vec![edit_key(egui::Key::Enter)]
		)
		.is_empty()
	);
	assert!(view.has_edit());
	assert!(
		edit_frame(
			&ctx,
			&mut view,
			&mut state,
			vec![edit_key(egui::Key::Escape)]
		)
		.is_empty()
	);
	assert!(!view.has_edit());
	assert_eq!(state.drafts[&Id(10)], "Unsent draft 👋");
	assert!(view.draft_changes.is_empty());
}

#[test]
fn unread_pages_and_return_to_present_preserve_drafts_without_automatic_ack() {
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
	for (marker, width, dark) in [(None, 760.0, false), (Some(Id(10)), 1100.0, true)] {
		let ctx = egui::Context::default();
		ctx.set_visuals(if dark {
			egui::Visuals::dark()
		} else {
			egui::Visuals::light()
		});
		let mut view = MessagingUi::default();
		let mut state = edit_state();
		state.channels[0].last_message = Some(Id(20));
		state
			.apply_read_state(client_core::read_state::Event::Snapshot {
				entries: Some(vec![(Id(10), marker, 0)]),
				version: Some(1),
				partial: false,
			})
			.unwrap();
		let mut message = state.timeline.get(Id(20)).unwrap().clone();
		message.content = "Synthetic tall unread row\n\n".repeat(80);
		state.timeline.clear();
		state
			.timeline
			.insert(message.clone(), false, false)
			.unwrap();
		state.revision += 1;
		let drafts = state.drafts.clone();
		let frame = |view: &mut MessagingUi, state: &mut State, events| {
			let mut commands = vec![];
			let output = ctx.run_ui(
				egui::RawInput {
					focused: true,
					events,
					screen_rect: Some(egui::Rect::from_min_size(
						egui::Pos2::ZERO,
						egui::vec2(width, 720.0),
					)),
					..Default::default()
				},
				|ui| commands = view.show(ui, state),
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
			assert!(
				!commands.iter().any(|command| matches!(
					command,
					Command::Send { .. }
						| Command::Edit { .. }
						| Command::MarkRead { .. }
						| Command::MarkGuildRead { .. }
				)),
				"Browsing unread pages must not send or acknowledge"
			);
			let mut labels = vec![];
			for shape in &output.shapes {
				collect(&shape.shape, &mut labels);
			}
			output.drop_without_applying_deltas();
			(labels, commands)
		};
		let click = |view: &mut MessagingUi, state: &mut State, label: &str| {
			let (labels, _) = frame(view, state, vec![]);
			// The return to the live edge is an icon-only control with no painted text.
			let pos = if label == "Jump to present" {
				view.timeline
					.present_control
					.expect("navigation control")
					.center()
			} else {
				labels
					.iter()
					.find(|(text, _)| text == label)
					.expect("navigation control")
					.1
					.center()
			};
			let mut commands = vec![];
			for pressed in [true, false] {
				commands.extend(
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
					)
					.1,
				);
			}
			commands
		};
		for _ in 0..3 {
			frame(&mut view, &mut state, vec![]);
		}
		assert_eq!(state.read_marker(Id(10)), Some(marker));
		let commands = click(&mut view, &mut state, "Jump to unread");
		assert!(commands.iter().any(|command| matches!(command,
                Command::History { channel: Id(10), before: None, after: Some(after), .. } if *after == marker.unwrap_or(Id(0))
            )));
		let (labels, _) = frame(&mut view, &mut state, vec![]);
		assert!(!labels.iter().any(|(text, _)| text == "Next messages"));
		for (first, last) in [(11, 15), (16, 20)] {
			let messages = (first..=last)
				.map(|id| {
					let mut message = message.clone();
					message.id = Id(id);
					message
				})
				.collect();
			state.apply(client_core::Envelope {
				generation: state.generation,
				event: client_core::Event::History {
					channel: Id(10),
					request: state.request,
					older: false,
					messages,
				},
			});
			for _ in 0..3 {
				frame(&mut view, &mut state, vec![]);
			}
			if last == 15 {
				// Older history has no bar of its own; this is the request its end sends.
				view.timeline.load_newer = true;
				let (_, commands) = frame(&mut view, &mut state, vec![]);
				assert!(commands.iter().any(|command| matches!(
					command,
					Command::History {
						before: None,
						after: Some(Id(15)),
						..
					}
				)));
			}
		}
		let (labels, _) = frame(&mut view, &mut state, vec![]);
		assert!(!labels.iter().any(|(text, _)| text == "Next messages"));
		assert_eq!(state.read_marker(Id(10)), Some(marker));
		let commands = click(&mut view, &mut state, "Jump to present");
		assert!(commands.iter().any(|command| matches!(
			command,
			Command::History {
				before: None,
				after: None,
				..
			}
		)));
		assert_eq!(state.drafts, drafts);
	}
}

#[test]
fn reply_controls_are_inert_when_deleted_loading_stale_or_unavailable() {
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
	for blocked in 0..5 {
		let ctx = egui::Context::default();
		let mut view = MessagingUi::default();
		let mut state = edit_state();
		let mut source = state.timeline.get(Id(20)).unwrap().clone();
		source.reply_to = Some(Id(19));
		source.reply_deleted = blocked == 0;
		source.kind = 19;
		state.timeline.insert(source.clone(), true, false).unwrap();
		state.reply = Some(client_core::Reply::to(Id(19)));
		match blocked {
			0 => {}
			1 => {
				state.timeline.delete(Id(19)).unwrap();
			}
			2 => {
				state.freshness = Freshness::Loading;
				state.history_pending = true;
			}
			3 => {
				state.freshness = Freshness::Stale;
			}
			4 => {
				state.channels.clear();
				state.freshness = Freshness::Unavailable;
			}
			_ => unreachable!(),
		}
		let draft = state.drafts.clone();
		let request = state.request;
		let frame = |view: &mut MessagingUi, state: &mut State, events| {
			let mut commands = vec![];
			let output = ctx.run_ui(
				egui::RawInput {
					screen_rect: Some(egui::Rect::from_min_size(
						egui::Pos2::ZERO,
						egui::vec2(760.0, 650.0),
					)),
					events,
					..Default::default()
				},
				|ui| commands = view.show(ui, state),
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
			assert!(!commands.iter().any(|command| matches!(
				command,
				Command::History { .. }
					| Command::Send { .. }
					| Command::Edit { .. }
					| Command::Delete { .. }
					| Command::MarkRead { .. }
					| Command::MarkGuildRead { .. }
			)));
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
		let labels = frame(&mut view, &mut state, vec![]);
		if blocked < 2 {
			assert!(labels.iter().any(|(text, _)| text == "Message deleted"));
		}
		// Activate the visible disabled controls (and the inert deleted label) with real input.
		for (_, rect) in labels.iter().filter(|(text, _)| {
			text == "View original"
				|| text == "Message deleted"
				|| text.starts_with("@Alex  ")
				|| text.starts_with("Earlier message")
		}) {
			let pos = rect.center();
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
		}
		assert_eq!(state.request, request);
		assert!(state.search_target.is_none());
		assert_eq!(state.drafts, draft);
		assert_eq!(state.reply_target(), Some(Id(19)));
	}
}

#[test]
fn reply_original_buttons_navigate_locally_or_request_one_page_without_sending() {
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
	for (loaded, composer, keyboard, width) in [
		(true, false, false, 900.0),
		(false, false, true, 760.0),
		(true, true, true, 900.0),
		(false, true, false, 760.0),
	] {
		let ctx = egui::Context::default();
		let mut view = MessagingUi::default();
		let mut state = edit_state();
		let mut source = state.timeline.get(Id(20)).unwrap().clone();
		source.content = "Reply source".into();
		source.reply_to = Some(Id(19));
		state.timeline.insert(source.clone(), true, false).unwrap();
		if loaded {
			source.id = Id(19);
			source.reply_to = None;
			source.content = "||Hidden original||".into();
			state.timeline.insert(source, false, false).unwrap();
		}
		state.reply = Some(client_core::Reply::to(Id(19)));
		let draft = state.drafts.clone();
		let frame = |view: &mut MessagingUi, state: &mut State, events| {
			let mut commands = vec![];
			let output = ctx.run_ui(
				egui::RawInput {
					screen_rect: Some(egui::Rect::from_min_size(
						egui::Pos2::ZERO,
						egui::vec2(width, 650.0),
					)),
					events,
					..Default::default()
				},
				|ui| commands = view.show(ui, state),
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
			assert!(!commands.iter().any(|command| matches!(
				command,
				Command::Send { .. }
					| Command::Edit { .. }
					| Command::Delete { .. }
					| Command::MarkRead { .. }
					| Command::MarkGuildRead { .. }
			)));
			let mut labels = vec![];
			for shape in &output.shapes {
				collect(&shape.shape, &mut labels);
			}
			for event in &output.platform_output.events {
				if let egui::output::OutputEvent::FocusGained(info) = event
					&& let Some(label) = &info.label
					&& let Some(response) = ctx
						.memory(|m| m.focused())
						.and_then(|id| ctx.read_response(id))
				{
					labels.push((label.clone(), response.rect));
				}
			}
			output.drop_without_applying_deltas();
			(labels, commands)
		};
		for _ in 0..3 {
			frame(&mut view, &mut state, vec![]);
		}
		let label_matches = |text: &str| {
			if composer {
				text == "View original"
			} else if loaded {
				text == "@Alex  Spoiler"
			} else {
				text == "Earlier message \u{b7} View original"
			}
		};
		let (labels, _) = frame(&mut view, &mut state, vec![]);
		assert!(
			!labels
				.iter()
				.any(|(text, _)| text.contains("Hidden original"))
		);
		let request = state.request;
		let commands = if keyboard {
			ctx.memory_mut(|memory| {
				if let Some(id) = memory.focused() {
					memory.surrender_focus(id);
				}
			});
			frame(&mut view, &mut state, vec![egui::Event::PointerGone]);
			let key = |key| egui::Event::Key {
				key,
				physical_key: None,
				pressed: true,
				repeat: false,
				modifiers: egui::Modifiers::NONE,
			};
			let mut activated = None;
			for _ in 0..60 {
				let (labels, _) = frame(&mut view, &mut state, vec![key(egui::Key::Tab)]);
				if ctx
					.memory(|memory| memory.focused())
					.and_then(|id| ctx.read_response(id))
					.is_some_and(|response| {
						response.rect.height() < 36.0
							&& labels.iter().any(|(text, rect)| {
								label_matches(text) && response.rect.contains(rect.center())
							})
					}) {
					activated = Some(frame(&mut view, &mut state, vec![key(egui::Key::Enter)]).1);
					break;
				}
			}
			activated.expect("Tab must reach the original-message button")
		} else {
			let point = labels
				.iter()
				.find(|(text, _)| label_matches(text))
				.unwrap()
				.1
				.center();
			let mut activated = vec![];
			for pressed in [true, false] {
				activated.extend(
					frame(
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
					)
					.1,
				);
			}
			activated
		};
		assert_eq!(state.reply_target(), Some(Id(19)));
		assert_eq!(state.drafts, draft);
		assert!(view.draft_changes.is_empty());
		assert_eq!(state.search_target, Some(Id(19)));
		if loaded {
			assert_eq!(state.request, request);
			assert!(
				!commands
					.iter()
					.any(|command| matches!(command, Command::History { .. }))
			);
			for _ in 0..3 {
				frame(&mut view, &mut state, vec![]);
			}
			assert!(state.search_target.is_none());
		} else {
			assert_eq!(
				commands
					.iter()
					.filter(|command| matches!(
						command,
						Command::History {
							channel: Id(10),
							before: Some(Id(20)),
							..
						}
					))
					.count(),
				1
			);
			assert!(state.history_pending);
			assert_eq!(state.freshness, Freshness::Loading);
			for _ in 0..3 {
				let (_, commands) = frame(&mut view, &mut state, vec![]);
				assert!(
					!commands
						.iter()
						.any(|command| matches!(command, Command::History { .. }))
				);
			}
			state.apply(client_core::Envelope {
				generation: state.generation,
				event: client_core::Event::HistoryFailed {
					channel: Id(10),
					request: state.request,
					failure: client_core::auth::Failure::Network,
				},
			});
			let failure = state.status;
			let (_, commands) = frame(&mut view, &mut state, vec![]);
			assert_eq!(
				state.status, failure,
				"Rendering must preserve the actual request error"
			);
			assert!(
				!commands
					.iter()
					.any(|command| matches!(command, Command::History { .. }))
			);
			assert_eq!(state.drafts, draft);
			ctx.memory_mut(|memory| {
				if let Some(id) = memory.focused() {
					memory.surrender_focus(id);
				}
			});
			let mut reload = None;
			for _ in 0..80 {
				let (labels, _) = frame(&mut view, &mut state, vec![edit_key(egui::Key::Tab)]);
				if let Some((_, rect)) = labels.iter().find(|(text, _)| text == "Reload history") {
					reload = Some(rect.center());
					break;
				}
			}
			let pos = reload.expect("Tab must reach Reload history");
			let mut reloads = 0;
			for pressed in [true, false] {
				let (_, commands) = frame(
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
				reloads += commands
					.iter()
					.filter(|command| {
						matches!(
							command,
							Command::History {
								channel: Id(10),
								before: None,
								..
							}
						)
					})
					.count();
			}
			assert_eq!(reloads, 1, "Explicit Reload returns to recent history");
		}
	}
}

#[test]
fn deleted_edit_target_keeps_user_changes_but_releases_untouched_original() {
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
	let shortcut = |key| egui::Event::Key {
		key,
		physical_key: None,
		pressed: true,
		repeat: false,
		modifiers: egui::Modifiers::COMMAND,
	};
	for (modified, reopen) in [(false, false), (true, false), (true, true)] {
		let ctx = egui::Context::default();
		let mut state = edit_state();
		let mut view = MessagingUi {
			editing: Some((Id(10), Id(20), "Original".into())),
			..Default::default()
		};
		let frame = |view: &mut MessagingUi, state: &mut State, events| {
			let mut commands = vec![];
			let output = ctx.run_ui(
				egui::RawInput {
					screen_rect: Some(egui::Rect::from_min_size(
						egui::Pos2::ZERO,
						egui::vec2(900.0, 650.0),
					)),
					events,
					..Default::default()
				},
				|ui| commands = view.show(ui, state),
			);
			assert!(!commands.iter().any(|command| matches!(
				command,
				Command::Send { .. } | Command::Edit { .. } | Command::Delete { .. }
			)));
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
			for event in &output.platform_output.events {
				if let egui::output::OutputEvent::FocusGained(info) = event
					&& let Some(label) = &info.label
					&& let Some(response) = ctx
						.memory(|m| m.focused())
						.and_then(|id| ctx.read_response(id))
				{
					labels.push((label.clone(), response.rect));
				}
			}
			output.drop_without_applying_deltas();
			labels
		};
		for _ in 0..3 {
			frame(&mut view, &mut state, vec![]);
		}
		if modified {
			frame(
				&mut view,
				&mut state,
				vec![
					shortcut(egui::Key::A),
					egui::Event::Text("Only my unsent text".into()),
				],
			);
			assert_eq!(view.editing.as_ref().unwrap().2, "Only my unsent text");
		}
		if reopen {
			let labels = frame(&mut view, &mut state, vec![]);
			let message = labels
				.iter()
				.find(|(text, _)| text.trim_end() == "Original")
				.expect("Loaded message remains visible")
				.1
				.center();
			frame(
				&mut view,
				&mut state,
				vec![egui::Event::PointerMoved(message)],
			);
			ctx.memory_mut(|memory| {
				if let Some(id) = memory.focused() {
					memory.surrender_focus(id);
				}
			});
			let mut activated = false;
			for _ in 0..80 {
				let labels = frame(&mut view, &mut state, vec![edit_key(egui::Key::Tab)]);
				if labels.iter().any(|(text, _)| text == "Edit message") {
					frame(&mut view, &mut state, vec![edit_key(egui::Key::Enter)]);
					activated = true;
					break;
				}
			}
			assert!(activated, "Tab must reach the own-message edit action");
			assert_eq!(view.editing.as_ref().unwrap().2, "Original");
		}
		let retained = view.editing.as_ref().unwrap().2.clone();
		let keep_edit = modified && !reopen;
		assert_eq!(retained != "Original", keep_edit);
		view.deleting = Some((Id(10), Id(20)));
		state.timeline.delete(Id(20)).unwrap();
		state.revision += 1;
		view.messages_deleted(&ctx, Id(10), &[Id(20)]);
		frame(&mut view, &mut state, vec![edit_key(egui::Key::Enter)]);
		assert!(view.deleting.is_none());
		assert_eq!(view.has_edit(), keep_edit);
		if keep_edit {
			frame(&mut view, &mut state, vec![shortcut(egui::Key::Z)]);
			assert_eq!(
				view.editing.as_ref().unwrap().2,
				retained,
				"Undo cannot restore the deleted original"
			);
			let labels = frame(&mut view, &mut state, vec![]);
			assert_eq!(view.editing.as_ref().unwrap().2, retained);
			assert!(labels.iter().any(|(label, _)| label == "Copy edit text"));
			assert!(
				labels
					.iter()
					.any(|(label, _)| label.contains("Message unavailable"))
			);
			frame(&mut view, &mut state, vec![edit_key(egui::Key::Escape)]);
			assert!(!view.has_edit());
		}
		assert_eq!(state.drafts[&Id(10)], "Unsent draft 👋");
		assert!(view.draft_changes.is_empty());
	}
}

#[test]
fn off_channel_deletion_releases_original_and_undo_without_touching_other_input() {
	for modified in [false, true] {
		let ctx = egui::Context::default();
		let mut state = edit_state();
		let mut view = MessagingUi {
			editing: Some((Id(10), Id(20), "Original".into())),
			..Default::default()
		};
		for _ in 0..3 {
			edit_frame(&ctx, &mut view, &mut state, vec![]);
		}
		if modified {
			let select_all = egui::Event::Key {
				key: egui::Key::A,
				physical_key: None,
				pressed: true,
				repeat: false,
				modifiers: egui::Modifiers::COMMAND,
			};
			edit_frame(
				&ctx,
				&mut view,
				&mut state,
				vec![select_all, egui::Event::Text("User replacement".into())],
			);
		}
		let text = view.editing.as_ref().unwrap().2.clone();
		let widget = view.edit_widget_id.unwrap();
		let cursor = egui::text_edit::TextEditState::load(&ctx, widget)
			.unwrap()
			.cursor
			.char_range()
			.unwrap();
		state.selected = Some(Id(11));
		state.channels.push(model::Channel {
			id: Id(11),
			guild: None,
			kind: 1,
			name: "Other conversation".into(),
			last_message: None,
			parent_id: None,
			position: 0,
			recipients: vec![],
			member_list_id: None,
			tags: None,
			message_count: None,
			icon: None,
		});
		edit_frame(&ctx, &mut view, &mut state, vec![]);
		view.deleting = Some((Id(10), Id(20)));
		for (channel, ids) in [
			(Id(11), vec![Id(20)]),
			(Id(10), vec![Id(21)]),
			(Id(10), vec![Id(20); 101]),
		] {
			view.messages_deleted(&ctx, channel, &ids);
			assert_eq!(view.editing.as_ref().unwrap().2, text);
			assert!(view.deleting.is_some());
		}
		view.messages_deleted(&ctx, Id(10), &[Id(20)]);
		assert!(view.deleting.is_none());
		assert_eq!(view.has_edit(), modified);
		let editor = egui::text_edit::TextEditState::load(&ctx, widget).unwrap();
		assert!(
			editor.undoer().undo(&(cursor, text.clone())).is_none(),
			"Original undo snapshots must be gone before revisiting the conversation"
		);
		if modified {
			assert_eq!(view.editing.as_ref().unwrap().2, "User replacement");
			assert_eq!(editor.cursor.char_range(), Some(cursor));
		}
		// The close notification is scoped to A; B must still accept this frame's input.
		let output = ctx.run_ui(
			egui::RawInput {
				events: vec![egui::Event::Text("B input".into())],
				..Default::default()
			},
			|ui| {
				ctx.memory_mut(|memory| {
					memory.request_focus(ui.make_persistent_id("message-input"))
				});
				view.composer(ui, &mut state, Id(11), &ctx, &mut vec![]);
			},
		);
		output.drop_without_applying_deltas();
		assert_eq!(state.drafts[&Id(11)], "B input");
		assert_eq!(state.drafts[&Id(10)], "Unsent draft 👋");
	}
}

#[test]
fn member_pane_virtualizes_and_preview_never_requests_network() {
	fn collect_text(shape: &egui::Shape, text: &mut Vec<String>) {
		match shape {
			egui::Shape::Text(shape) => text.push(shape.galley.job.text.clone()),
			egui::Shape::Vec(shapes) => {
				for shape in shapes {
					collect_text(shape, text);
				}
			}
			_ => {}
		}
	}

	let mut state = State {
		demo: true,
		selected: Some(Id(1)),
		channels: vec![model::Channel {
			last_message: None,
			id: Id(1),
			guild: Some(Id(2)),
			parent_id: None,
			position: 0,
			name: "Synthetic".into(),
			kind: 0,
			recipients: Vec::new(),
			member_list_id: Some("everyone".into()),
			tags: None,
			message_count: None,
			icon: None,
		}],
		members: Some(model::MemberList {
			channel: Id(1),
			guild: Some(Id(2)),
			request: 1,
			total: 100,
			lazy: false,
			groups: vec![
				("8".into(), 2),
				("online".into(), 1),
				("offline".into(), 97),
			],
			ranges: vec![],
			freshness: Freshness::Fresh,
			start: 0,
			slots: (1..=100)
				.map(|id| {
					Some(model::MemberSlot::Person(model::Member {
						user: model::User {
							id: Id(id),
							name: format!("Synthetic {id}"),
							avatar: None,
							webhook: false,
							kind: Default::default(),
							discriminator: 0,
							primary_guild: None,
						},
						nick: None,
						roles: vec![],
						status: match id {
							1 => Some("online"),
							2 => Some("idle"),
							3 => Some("dnd"),
							4 => Some("offline"),
							5 => Some("unknown"),
							_ => None,
						}
						.map(str::to_owned),
						custom_status: None,
						activities: vec![],
						clients: model::ClientPlatforms::default(),
					}))
				})
				.collect(),
		}),
		..Default::default()
	};
	state.permissions.guilds.insert(
		Id(2),
		model::permissions::Guild {
			id: Id(2),
			owner: None,
			member: None,
			roles: Some(vec![model::permissions::Role {
				id: Id(8),
				bits: 0,
				name: "Founders".into(),
				color: 0xe78284,
				secondary_color: None,
				tertiary_color: None,
				icon: None,
				position: 1,
				hoist: true,
			}]),
		},
	);
	for member in state
		.members
		.as_mut()
		.unwrap()
		.slots
		.iter_mut()
		.flatten()
		.filter_map(|slot| match slot {
			model::MemberSlot::Person(m) => Some(m),
			_ => None,
		})
		.take(2)
	{
		member.roles.push(Id(8));
	}
	let slots = &mut state.members.as_mut().unwrap().slots;
	if let Some(model::MemberSlot::Person(m)) = slots[0].as_mut() {
		m.user.kind = model::AccountKind::Bot;
	}
	if let Some(model::MemberSlot::Person(m)) = slots[1].as_mut() {
		m.user.kind = model::AccountKind::App;
	}
	if let Some(model::MemberSlot::Person(m)) = slots[2].as_mut() {
		m.user.webhook = true;
	}
	slots.insert(0, Some(model::MemberSlot::Group("offline".into())));
	slots.insert(0, Some(model::MemberSlot::Group("online".into())));
	slots.insert(0, Some(model::MemberSlot::Group("8".into())));
	let mut messaging = MessagingUi::default();
	let context = egui::Context::default();
	let output = context.run_ui(
		egui::RawInput {
			screen_rect: Some(egui::Rect::from_min_size(
				egui::Pos2::ZERO,
				egui::vec2(1120.0, 760.0),
			)),
			..Default::default()
		},
		|ui| {
			assert!(messaging.show(ui, &mut state).is_empty());
		},
	);
	assert!(messaging.take_avatar_requests().is_empty());
	let mut text = Vec::new();
	for shape in &output.shapes {
		collect_text(&shape.shape, &mut text);
	}
	for heading in [
		"BOT",
		"APP",
		"WEBHOOK",
		"Founders - 2",
		"Online - 1",
		"Offline - 97",
	] {
		assert!(
			text.iter().any(|label| label == heading),
			"Missing {heading}"
		);
	}
	for id in 1..=6 {
		assert!(text.iter().any(|label| label == &format!("Synthetic {id}")));
	}
	for status in [
		"Online",
		"Away",
		"Do not disturb",
		"Offline",
		"Presence unavailable",
	] {
		assert!(
			!text.iter().any(|label| label == status),
			"Members without activity or custom status must have no subtitle: {status}"
		);
	}
	assert!(
		!output.textures_delta.set.is_empty(),
		"Preview must exercise actual image uploads"
	);
	assert!(
		output.textures_delta.set.len() < 30,
		"Offscreen members must not upload textures"
	);
	output.drop_without_applying_deltas();
}

#[test]
fn group_dm_member_count_tracks_participants_and_unavailable_states() {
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
	let mut state = test_support::demo_state();
	let channel = Id(29);
	state.selected = Some(channel);
	let _ = state.request_members();
	let ctx = egui::Context::default();
	let mut view = MessagingUi::default();
	let render = |view: &mut MessagingUi, state: &mut State, width| {
		let output = ctx.run_ui(
			egui::RawInput {
				screen_rect: Some(egui::Rect::from_min_size(
					egui::Pos2::ZERO,
					egui::vec2(width, 400.0),
				)),
				..Default::default()
			},
			|ui| view.member_rows(ui, state, &mut vec![]),
		);
		let mut labels = vec![];
		for shape in &output.shapes {
			collect(&shape.shape, &mut labels);
		}
		output.drop_without_applying_deltas();
		labels
	};
	assert_eq!(state.channel(channel).unwrap().recipients.len(), 2);
	assert!(render(&mut view, &mut state, 240.0).contains(&"Members — 3".into()));
	view.language = i18n::Language::Czech;
	assert!(render(&mut view, &mut state, 240.0).contains(&"Členové — 3".into()));
	view.language = i18n::Language::English;
	let mut user = test_support::message(9, channel).author;
	user.id = Id(90001);
	state.apply(client_core::Envelope {
		generation: state.generation,
		event: client_core::Event::RecipientAdded {
			channel,
			user: user.clone(),
		},
	});
	assert!(render(&mut view, &mut state, 340.0).contains(&"Members — 4".into()));
	state.apply(client_core::Envelope {
		generation: state.generation,
		event: client_core::Event::RecipientRemoved {
			channel,
			user: user.id,
		},
	});
	assert!(render(&mut view, &mut state, 240.0).contains(&"Members — 3".into()));
	// A recipient snapshot containing the current account must not count it twice.
	state.apply(client_core::Envelope {
		generation: state.generation,
		event: client_core::Event::RecipientAdded {
			channel,
			user: state.user.clone().unwrap(),
		},
	});
	assert!(render(&mut view, &mut state, 240.0).contains(&"Members — 3".into()));
	for freshness in [Freshness::Loading, Freshness::Unavailable, Freshness::Fresh] {
		let list = state.members.as_mut().unwrap();
		list.slots.clear();
		list.total = 0;
		list.freshness = freshness;
		let labels = render(&mut view, &mut state, 240.0);
		assert_eq!(
			labels.contains(&"Members — 0".into()),
			freshness == Freshness::Fresh
		);
	}
	state.selected = Some(Id(22)); // A one-to-one DM keeps its existing presentation.
	let _ = state.request_members();
	assert!(
		!render(&mut view, &mut state, 240.0)
			.iter()
			.any(|label| label.starts_with("Members —"))
	);
}

#[test]
fn incoming_custom_status_updates_people_and_open_profile_without_refetch() {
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
	let mut state = test_support::demo_state();
	state.demo = false; // Exercise normal command admission using synthetic loaded data.
	state.guild_folders = Some(Default::default()); // Folder fetch is outside this presence-only scenario.
	// Forum sidebar loading is outside this presence-only scenario.
	state
		.channels
		.retain(|entry| !matches!(entry.kind, 15 | 16));
	let channel = state.selected.unwrap();
	let guild = state
		.channels
		.iter()
		.find(|entry| entry.id == channel)
		.unwrap()
		.guild
		.unwrap();
	let user = test_support::message(499, channel).author;
	// No read acknowledgement is part of this presence-only scenario: clear the page and
	// the latest-message metadata that an empty live edge would otherwise acknowledge.
	state.timeline.clear();
	if let Some(channel) = state.channels.iter_mut().find(|c| c.id == channel) {
		channel.last_message = None;
	}
	state.members = Some(model::MemberList {
		channel,
		guild: Some(guild),
		request: 7,
		total: 1,
		lazy: false,
		groups: vec![],
		ranges: vec![],
		freshness: Freshness::Fresh,
		start: 0,
		slots: vec![Some(model::MemberSlot::Person(model::Member {
			user: user.clone(),
			nick: None,
			roles: vec![],
			status: Some("online".into()),
			custom_status: Some("Initial synthetic status".into()),
			activities: vec![],
			clients: model::ClientPlatforms::default(),
		}))],
	});
	state.profile = Some(client_core::profile::ProfileView {
		user: user.id,
		guild: Some(guild),
		request: 314,
		loading: false,
		error: None,
		data: Some(profiles::synthetic(&user, Some(guild))),
	});
	// The card's one private-note read is outside this presence-only scenario.
	let Some(Command::UserAction { request, .. }) = state.load_user_note(user.id) else {
		panic!("The synthetic profile note loads");
	};
	state.apply(client_core::Envelope {
		generation: state.generation,
		event: client_core::Event::UserAction(client_core::user_actions::Event::NoteLoaded {
			user: user.id,
			request,
			result: Ok(String::new()),
		}),
	});
	assert_eq!(state.user_note(user.id), Some(""));
	state
		.drafts
		.insert(channel, "Keep this unsent draft".into());
	let mut messaging = MessagingUi {
		navigation_channel: Some(channel),
		guild: Some(guild),
		profile: {
			let mut profile = profiles::ProfileSession::default();
			profile.command_open(user.clone());
			profile
		},
		..Default::default()
	};
	let ctx = egui::Context::default();
	design::apply(&ctx);
	let frame = |messaging: &mut MessagingUi, state: &mut State| {
		let mut commands = vec![];
		let output = ctx.run_ui(
			egui::RawInput {
				screen_rect: Some(egui::Rect::from_min_size(
					egui::Pos2::ZERO,
					egui::vec2(1280.0, 900.0),
				)),
				..Default::default()
			},
			|ui| commands = messaging.show(ui, state),
		);
		let platform_commands_empty = output.platform_output.commands.is_empty();
		let mut labels = vec![];
		for shape in &output.shapes {
			collect(&shape.shape, &mut labels);
		}
		output.drop_without_applying_deltas();
		assert!(
			commands.is_empty(),
			"Presence rendering must not fetch a profile or emit other commands"
		);
		assert!(platform_commands_empty);
		labels
	};
	for _ in 0..3 {
		frame(&mut messaging, &mut state);
	}
	let labels = frame(&mut messaging, &mut state);
	assert_eq!(
		labels
			.iter()
			.filter(|text| text.as_str() == "Initial synthetic status")
			.count(),
		2,
		"People and the already-open profile both show the loaded status"
	);
	for custom_status in [Some("Updated synthetic status"), None] {
		state.apply(client_core::Envelope {
			generation: state.generation,
			event: client_core::Event::MemberPresence {
				guild,
				channel,
				request: 7,
				updates: vec![model::MemberPresence {
					user: user.id,
					status: Some("online".into()),
					custom_status: custom_status.map(str::to_owned),
					activities: vec![],
					clients: model::ClientPlatforms::default(),
				}],
			},
		});
		for _ in 0..2 {
			frame(&mut messaging, &mut state);
		}
		let labels = frame(&mut messaging, &mut state);
		assert!(!labels.iter().any(|text| text == "Initial synthetic status"));
		assert_eq!(
			labels
				.iter()
				.filter(|text| text.as_str() == "Updated synthetic status")
				.count(),
			if custom_status.is_some() { 2 } else { 0 }
		);
		assert_eq!(state.profile.as_ref().unwrap().request, 314);
		assert_eq!(messaging.profile.open_user().unwrap().id, user.id);
		assert_eq!(state.drafts[&channel], "Keep this unsent draft");
		assert!(messaging.draft_changes.is_empty());
	}
}

#[test]
fn rich_presence_reaches_lists_dm_header_and_profile_then_clears() {
	fn collect(shape: &egui::Shape, output: &mut String) {
		match shape {
			egui::Shape::Text(text) => {
				output.push_str(&text.galley.job.text);
				output.push('\n');
			}
			egui::Shape::Vec(shapes) => {
				for shape in shapes {
					collect(shape, output);
				}
			}
			_ => {}
		}
	}
	for dm in [false, true] {
		let mut state = test_support::demo_state();
		let user = test_support::message(1, Id(22)).author;
		let channel = if dm { Id(22) } else { state.selected.unwrap() };
		let _ = state.select(channel);
		state.timeline.clear();
		state.history_pending = false;
		let guild = state
			.channels
			.iter()
			.find(|c| c.id == channel)
			.unwrap()
			.guild;
		let _ = state.request_members();
		state.members = Some(model::MemberList {
			guild,
			channel,
			request: 7,
			total: 1,
			lazy: false,
			groups: vec![],
			ranges: vec![],
			freshness: Freshness::Fresh,
			start: 0,
			slots: vec![Some(model::MemberSlot::Person(model::Member {
				roles: vec![],
				user: user.clone(),
				nick: None,
				status: Some("online".into()),
				custom_status: None,
				activities: vec![],
				clients: model::ClientPlatforms::default(),
			}))],
		});
		let mut messaging = MessagingUi {
			navigation_channel: Some(channel),
			guild,
			profile: {
				let mut profile = profiles::ProfileSession::default();
				profile.command_open(user.clone());
				profile
			},
			..Default::default()
		};
		let ctx = egui::Context::default();
		design::apply(&ctx);
		for clear in [false, true] {
			let activities = if clear {
				vec![]
			} else {
				vec![model::RichActivity {
					kind: 0,
					name: "Stardew Valley".into(),
					details: Some("Tending the farm".into()),
					state: Some("Spring Day 12".into()),
					image: Some(model::ActivityImage::Asset {
						application: Id(9001),
						asset: Id(9002),
					}),
					small_image: None,
					ends_at: None,
					started_at: None,
				}]
			};
			let event = if let Some(guild) = guild {
				client_core::Event::MemberPresence {
					guild,
					channel,
					request: 7,
					updates: vec![model::MemberPresence {
						user: user.id,
						status: Some("online".into()),
						custom_status: None,
						activities,
						clients: model::ClientPlatforms::default(),
					}],
				}
			} else {
				client_core::Event::DirectPresence(vec![client_core::presence::Update {
					user: user.id,
					status: model::Patch::Value("online".into()),
					activities: model::Patch::Value(activities),
					custom_status: model::Patch::Absent,
					clients: model::Patch::Absent,
				}])
			};
			state.apply(client_core::Envelope {
				generation: state.generation,
				event,
			});
			let mut painted = String::new();
			let mut artwork = Vec::new();
			for _ in 0..3 {
				painted.clear();
				artwork.clear();
				let output = ctx.run_ui(
					egui::RawInput {
						screen_rect: Some(egui::Rect::from_min_size(
							egui::Pos2::ZERO,
							egui::vec2(1280.0, 900.0),
						)),
						..Default::default()
					},
					|ui| {
						messaging.show(ui, &mut state);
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
				for shape in &output.shapes {
					collect(&shape.shape, &mut painted);
				}
				// Match this activity's actual texture, not unrelated same-sized UI meshes.
				let activity_texture = messaging.avatars.texture_id(
					&model::ActivityImage::Asset {
						application: Id(9001),
						asset: Id(9002),
					}
					.key(),
				);
				artwork = ctx
					.tessellate(output.shapes.clone(), output.pixels_per_point)
					.iter()
					.filter_map(|shape| match &shape.primitive {
						egui::epaint::Primitive::Mesh(mesh)
							if Some(mesh.texture_id) == activity_texture
								&& shape.clip_rect.intersect(mesh.calc_bounds()).is_positive() =>
						{
							Some(mesh.calc_bounds())
						}
						_ => None,
					})
					.collect();
				output.drop_without_applying_deltas();
			}
			assert_eq!(
				painted.matches("Playing Stardew Valley").count(),
				if clear {
					0
				} else if dm {
					3
				} else {
					1
				},
				"{painted}"
			);
			assert_eq!(painted.contains("Tending the farm"), !clear);
			assert_eq!(painted.contains("Spring Day 12"), !clear);
			assert_eq!(
				artwork.len(),
				usize::from(!clear),
				"Activity image appears and clears with its presence"
			);
		}
	}
}

#[test]
fn startup_warning_is_visible_then_clears_on_ready_and_logout() {
	fn contains_warning(shape: &egui::Shape) -> bool {
		match shape {
			egui::Shape::Text(text) => text.galley.job.text.contains(
				"Connected with some data unavailable: read status, notification settings",
			),
			egui::Shape::Vec(shapes) => shapes.iter().any(contains_warning),
			_ => false,
		}
	}
	let ctx = egui::Context::default();
	design::apply(&ctx);
	let mut state = test_support::demo_state();
	let mut messaging = MessagingUi::default();
	let visible = |messaging: &mut MessagingUi, state: &mut State| {
		let output = ctx.run_ui(
			egui::RawInput {
				screen_rect: Some(egui::Rect::from_min_size(
					egui::Pos2::ZERO,
					egui::vec2(1120.0, 900.0),
				)),
				..Default::default()
			},
			|ui| {
				messaging.show(ui, state);
			},
		);
		let visible = output
			.shapes
			.iter()
			.any(|shape| contains_warning(&shape.shape));
		output.drop_without_applying_deltas();
		visible
	};
	for logout in [false, true] {
		state.apply(client_core::Envelope {
			generation: state.generation,
			event: client_core::Event::StartupWarnings(model::account::Warnings {
				read_state: true,
				notifications: true,
				..Default::default()
			}),
		});
		visible(&mut messaging, &mut state);
		assert!(visible(&mut messaging, &mut state));
		if logout {
			state.logout();
		} else {
			state.apply(client_core::Envelope {
				generation: state.generation,
				event: client_core::Event::Ready {
					user: state.user.clone().unwrap(),
					guilds: state.guilds.clone(),
					channels: state.channels.clone(),
					permissions: Default::default(),
				},
			});
		}
		assert!(!visible(&mut messaging, &mut state));
	}
}

#[test]
fn webhook_profile_does_not_request_a_user_profile() {
	for webhook in [false, true] {
		let mut user = test_support::message(1, Id(22)).author;
		user.webhook = webhook;
		let mut state = State {
			auth: client_core::auth::AuthState::Authenticated,
			gateway_connected: true,
			..Default::default()
		};
		let mut messaging = MessagingUi {
			profile: {
				let mut profile = profiles::ProfileSession::default();
				profile.command_open(user);
				profile
			},
			..Default::default()
		};
		let mut commands = vec![];
		let output = egui::Context::default().run_ui(
			egui::RawInput {
				screen_rect: Some(egui::Rect::from_min_size(
					egui::Pos2::ZERO,
					egui::vec2(1120.0, 900.0),
				)),
				..Default::default()
			},
			|ui| commands = messaging.show(ui, &mut state),
		);
		output.drop_without_applying_deltas();
		assert_eq!(
			commands
				.iter()
				.any(|command| matches!(command, Command::Profile { .. })),
			!webhook
		);
		assert_eq!(state.profile.is_some(), !webhook);
	}
}

#[test]
fn text_author_click_toggles_profile_like_voice() {
	fn labels(shape: &egui::Shape, out: &mut Vec<(String, egui::Rect)>) {
		match shape {
			egui::Shape::Text(text) => out.push((
				text.galley.job.text.clone(),
				text.galley.rect.translate(text.pos.to_vec2()),
			)),
			egui::Shape::Vec(shapes) => shapes.iter().for_each(|shape| labels(shape, out)),
			_ => {}
		}
	}
	let ctx = egui::Context::default();
	let mut state = test_support::demo_state();
	let channel = state.selected.unwrap();
	state.apply(client_core::Envelope {
		generation: state.generation,
		event: client_core::Event::Message(test_support::message(501, channel)),
	});
	let mut messaging = MessagingUi::default();
	let frame = |messaging: &mut MessagingUi, state: &mut State, events: Vec<egui::Event>| {
		let mut output = ctx.run_ui(
			egui::RawInput {
				screen_rect: Some(egui::Rect::from_min_size(
					egui::Pos2::ZERO,
					egui::vec2(1120.0, 900.0),
				)),
				events,
				..Default::default()
			},
			|ui| {
				messaging.show(ui, state);
			},
		);
		output.textures_delta.clear();
		let mut text = vec![];
		for shape in output.shapes {
			labels(&shape.shape, &mut text);
		}
		text
	};
	let click = |messaging: &mut MessagingUi, state: &mut State, pos: egui::Pos2| {
		for pressed in [true, false] {
			frame(
				messaging,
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
	let text = frame(&mut messaging, &mut state, vec![]);
	let (_, author) = text
		.iter()
		.filter(|(label, _)| label == "Robin (synthetic)")
		.min_by(|(_, left), (_, right)| left.min.x.total_cmp(&right.min.x))
		.expect("message author");
	let pos = author.center();
	click(&mut messaging, &mut state, pos);
	assert_eq!(
		messaging.profile.open_user().map(|user| user.id),
		Some(Id(2))
	);
	click(&mut messaging, &mut state, pos);
	assert!(messaging.profile.open_user().is_none());
	assert!(
		state
			.profile
			.as_ref()
			.is_some_and(|view| view.data.is_some())
	);
}

#[test]
fn profile_uses_open_conversation_not_browsed_sidebar_server() {
	for guild in [None, Some(Id(10))] {
		let user = model::User {
			id: Id(2),
			name: "Synthetic".into(),
			avatar: None,
			webhook: false,
			kind: Default::default(),
			discriminator: 0,
			primary_guild: None,
		};
		let mut state = State {
			demo: true,
			selected: Some(Id(1)),
			channels: vec![model::Channel {
				last_message: None,
				id: Id(1),
				guild,
				parent_id: None,
				position: 0,
				name: "Open conversation".into(),
				kind: if guild.is_some() { 0 } else { 1 },
				recipients: vec![user.clone()],
				member_list_id: None,
				tags: None,
				message_count: None,
				icon: None,
			}],
			..Default::default()
		};
		let mut messaging = MessagingUi {
			navigation_channel: state.selected,
			guild: Some(Id(99)),
			profile: {
				let mut profile = profiles::ProfileSession::default();
				profile.command_open(user);
				profile
			},
			..Default::default()
		};
		let output = egui::Context::default().run_ui(
			egui::RawInput {
				screen_rect: Some(egui::Rect::from_min_size(
					egui::Pos2::ZERO,
					egui::vec2(1120.0, 900.0),
				)),
				..Default::default()
			},
			|ui| {
				messaging.show(ui, &mut state);
			},
		);
		assert_eq!(state.profile.as_ref().unwrap().guild, guild);
		output.drop_without_applying_deltas();
	}
}

#[test]
fn inline_edit_keeps_the_pending_draft_attachment_separate() {
	let ctx = egui::Context::default();
	let mut state = edit_state();
	let mut view = MessagingUi {
		editing: Some((Id(10), Id(20), "Replacement".into())),
		attachment: Some(("draft.txt".into(), 32)),
		upload_busy: true,
		..Default::default()
	};
	edit_frame(&ctx, &mut view, &mut state, vec![]);
	let commands = edit_frame(
		&ctx,
		&mut view,
		&mut state,
		vec![edit_key(egui::Key::Enter)],
	);
	assert!(
		matches!(commands.as_slice(), [Command::Edit { content, .. }] if content == "Replacement")
	);
	assert_eq!(state.drafts[&Id(10)], "Unsent draft 👋");
	assert_eq!(view.attachment, Some(("draft.txt".into(), 32)));
	assert!(
		!view.attach_requested
			&& !view.remove_attachment_requested
			&& !view.cancel_upload_requested
	);
}

#[test]
fn pending_preview_waits_for_confirmation_and_restore_preserves_new_drafts() {
	let ctx = egui::Context::default();
	let mut state = test_support::demo_state();
	let channel = state.selected.unwrap();
	let mut view = MessagingUi::default();
	view.preview_attachment(
		"synthetic.png",
		100,
		Some(egui::ColorImage::filled([2, 2], egui::Color32::WHITE)),
	);
	view.preview_sending(&ctx, &mut state);
	let nonce = state.pending.last().unwrap().nonce.clone();
	assert!(
		view.pending_upload.as_ref().unwrap().files[0]
			.preview
			.is_some()
	);
	assert!(view.attachment.is_none());
	view.update_upload_progress(None, true);
	assert_eq!(
		view.pending_upload.as_ref().unwrap().progress,
		Some((100, 100))
	);
	assert_eq!(
		state.pending.last().unwrap().delivery,
		model::Delivery::Sending
	);
	state.pending.last_mut().unwrap().delivery = model::Delivery::Ambiguous;
	state.drafts.insert(channel, "New draft".into());
	view.restore_pending(&mut state, channel, &nonce);
	assert_eq!(state.drafts[&channel], "New draft");
	assert!(state.pending.iter().any(|p| p.nonce == nonce));
	state.drafts.remove(&channel);
	view.restore_pending(&mut state, channel, &nonce);
	assert!(state.drafts[&channel].contains("sending it now"));
	assert!(!state.pending.iter().any(|p| p.nonce == nonce));
	ctx.run_ui(Default::default(), |ui| {
		view.show(ui, &mut state);
	})
	.drop_without_applying_deltas();
	assert!(view.pending_upload.is_none());

	view.preview_attachment("synthetic.png", 100, None);
	view.preview_sending(&ctx, &mut state);
	let nonce = state.pending.last().unwrap().nonce.clone();
	let mut confirmed = test_support::message(999_999, channel);
	confirmed.author = state.user.clone().unwrap();
	confirmed.nonce = Some(nonce.clone());
	state.apply(client_core::Envelope {
		generation: state.generation,
		event: client_core::Event::SendResult {
			nonce,
			result: Ok(confirmed),
		},
	});
	ctx.run_ui(Default::default(), |ui| {
		view.show(ui, &mut state);
	})
	.drop_without_applying_deltas();
	assert!(view.pending_upload.is_none());
	assert!(state.timeline.get(Id(999_999)).is_some());
}

#[test]
fn attachment_only_enter_sends_once_and_busy_upload_blocks_resending() {
	for (busy, allowed, modifiers, repeat) in [
		(true, true, egui::Modifiers::NONE, false),
		(false, true, egui::Modifiers::NONE, false),
		(false, false, egui::Modifiers::NONE, false),
		(false, true, egui::Modifiers::SHIFT, false),
		(false, true, egui::Modifiers::ALT, false),
		(false, true, egui::Modifiers::NONE, true),
	] {
		let ctx = egui::Context::default();
		let mut state = test_support::demo_state();
		state.demo = false;
		let channel = state.selected.unwrap();
		state.drafts.remove(&channel);
		if !allowed {
			state.channels.clear();
		}
		let mut messaging = MessagingUi {
			attachment: Some(("synthetic.txt".into(), 32)),
			upload_busy: busy,
			..Default::default()
		};
		let mut commands = Vec::new();
		let mut editor = egui::Id::NULL;
		ctx.run_ui(Default::default(), |ui| {
			editor = ui.make_persistent_id("message-input");
			messaging.composer(ui, &mut state, channel, &ctx, &mut commands);
		})
		.drop_without_applying_deltas();
		assert!(commands.is_empty(), "Selecting a file must not send it");
		ctx.memory_mut(|m| m.request_focus(editor));
		if repeat {
			// egui derives repeat from held keys, overriding the raw event flag.
			ctx.input_mut(|i| i.keys_down.insert(egui::Key::Enter));
		}
		ctx.run_ui(
			egui::RawInput {
				events: vec![egui::Event::Key {
					key: egui::Key::Enter,
					physical_key: None,
					pressed: true,
					repeat,
					modifiers,
				}],
				..Default::default()
			},
			|ui| messaging.composer(ui, &mut state, channel, &ctx, &mut commands),
		)
		.drop_without_applying_deltas();
		let sends = !busy && allowed && modifiers == egui::Modifiers::NONE && !repeat;
		assert_eq!(commands.len(), usize::from(sends));
		if modifiers == egui::Modifiers::SHIFT {
			assert_eq!(state.drafts[&channel], "\n");
		}
		if sends {
			assert!(matches!(&commands[0], Command::Send { content, .. } if content.is_empty()));
			assert_eq!(state.pending[0].attachments, ["synthetic.txt"]);
			assert!(messaging.attachment.is_none());
			assert!(messaging.upload_busy);
			let mut release = edit_key(egui::Key::Enter);
			if let egui::Event::Key { pressed, .. } = &mut release {
				*pressed = false;
			}
			assert!(
				edit_frame(
					&ctx,
					&mut messaging,
					&mut state,
					vec![release, edit_key(egui::Key::Enter)],
				)
				.is_empty(),
				"Another Send before desktop dispatch must not enqueue the attachment again"
			);
		} else {
			assert!(
				messaging.attachment.is_some(),
				"Unavailable sends retain selected metadata"
			);
		}
	}
}

#[test]
fn rendering_does_not_hide_saved_drafts_and_clears_survive_hydration() {
	let mut state = State {
		selected: Some(Id(1)),
		channels: vec![model::Channel {
			last_message: None,
			id: Id(1),
			guild: None,
			parent_id: None,
			position: 0,
			name: "Synthetic".into(),
			kind: 1,
			recipients: Vec::new(),
			member_list_id: None,
			tags: None,
			message_count: None,
			icon: None,
		}],
		..Default::default()
	};
	let mut messaging = MessagingUi {
		draft_restore_pending: true,
		..Default::default()
	};
	let mut output = egui::Context::default().run_ui(Default::default(), |ui| {
		messaging.show(ui, &mut state);
	});
	output.textures_delta.clear();
	assert!(
		state.drafts.is_empty(),
		"merely viewing must not suppress asynchronous hydration"
	);
	state
		.drafts
		.entry(Id(1))
		.or_insert("saved synthetic draft".into());
	assert_eq!(state.drafts[&Id(1)], "saved synthetic draft");
	messaging.clear_draft(&mut state, Id(1));
	for _ in 0..3 {
		egui::Context::default()
			.run_ui(Default::default(), |ui| {
				messaging.show(ui, &mut state);
			})
			.drop_without_applying_deltas();
	}
	assert!(
		state.drafts.contains_key(&Id(1)),
		"unchanged renders must retain the explicit clear until hydration completes"
	);
	state
		.drafts
		.entry(Id(1))
		.or_insert("old disk snapshot".into());
	assert!(state.drafts[&Id(1)].is_empty());

	messaging.draft_restore_pending = false;
	state.drafts.retain(|_, text| !text.is_empty());
	for channel in 1..=64 {
		state.drafts.insert(Id(channel), "synthetic".into());
	}
	messaging.clear_draft(&mut state, Id(1));
	assert_eq!(
		state.drafts.len(),
		63,
		"clearing at the slot limit must free capacity"
	);
	assert_eq!(messaging.draft_changes, [Id(1), Id(1)]);
}

#[test]
fn always_trust_changes_the_confirmation_gate_without_overwriting_reading_preferences() {
	let mut view = MessagingUi::default();
	view.reading_preferences.confirm_external_links = true;
	assert!(view.external_link_confirmation_required());
	view.always_trust = true;
	assert!(!view.external_link_confirmation_required());
	assert!(view.reading_preferences.confirm_external_links);
	view.reading_preferences.confirm_external_links = false;
	assert!(!view.external_link_confirmation_required());
	view.always_trust = false;
	assert!(!view.external_link_confirmation_required());
}

fn emitted_url(ctx: &egui::Context) -> Option<String> {
	ctx.output_mut(|output| {
		output.commands.iter().find_map(|command| match command {
			egui::OutputCommand::OpenUrl(open) => Some(open.url.clone()),
			_ => None,
		})
	})
}

fn full_output_url(output: &egui::FullOutput) -> Option<String> {
	output
		.platform_output
		.commands
		.iter()
		.find_map(|command| match command {
			egui::OutputCommand::OpenUrl(open) => Some(open.url.clone()),
			_ => None,
		})
}

#[test]
fn open_in_app_emits_native_urls_and_leaves_other_links_for_confirmation() {
	for (raw, expected) in [
		(
			"https://open.spotify.com/track/abc?si=tracker",
			"spotify:track:abc",
		),
		(
			"https://store.steampowered.com/app/123",
			"steam://openurl/https://store.steampowered.com/app/123",
		),
		(
			"https://discord.com/channels/1/2/3",
			"discord://-/channels/1/2/3",
		),
	] {
		let ctx = egui::Context::default();
		let mut opening = Some(raw.to_owned());
		markdown::confirm_external_link_with_native(&ctx, &mut opening, true, true);
		assert!(opening.is_none());
		assert_eq!(emitted_url(&ctx), Some(expected.to_owned()));
	}

	let ctx = egui::Context::default();
	let raw = "https://open.spotify.com/track/abc";
	let mut opening = Some(raw.to_owned());
	markdown::confirm_external_link_with_native(&ctx, &mut opening, false, false);
	assert!(opening.is_none());
	assert_eq!(emitted_url(&ctx), Some(raw.to_owned()));

	let ctx = egui::Context::default();
	ctx.run_ui(
		egui::RawInput {
			screen_rect: Some(egui::Rect::from_min_size(
				egui::Pos2::ZERO,
				egui::vec2(1000.0, 800.0),
			)),
			..Default::default()
		},
		|_| {},
	)
	.drop_without_applying_deltas();
	let raw = "https://example.com/search?q=rust";
	let mut opening = Some(raw.to_owned());
	markdown::confirm_external_link_with_native(&ctx, &mut opening, true, true);
	assert_eq!(opening.as_deref(), Some(raw));
	assert!(emitted_url(&ctx).is_none());

	for raw in ["file:///etc/passwd", "javascript:alert(1)"] {
		let ctx = egui::Context::default();
		let mut opening = Some(raw.to_owned());
		markdown::confirm_external_link_with_native(&ctx, &mut opening, false, true);
		assert!(opening.is_none());
		assert!(emitted_url(&ctx).is_none());
	}
}

#[test]
fn external_link_mods_use_real_timeline_and_profile_confirmation_sinks() {
	for profile in [false, true] {
		for trusted in [false, true] {
			let ctx = egui::Context::default();
			let mut state = test_support::demo_state();
			let user = state.user.clone().unwrap();
			let mut view = MessagingUi {
				always_trust: trusted,
				..Default::default()
			};
			view.reading_preferences.confirm_external_links = true;
			if profile {
				state.profile = Some(client_core::profile::ProfileView {
					user: user.id,
					guild: Some(Id(10)),
					request: 0,
					loading: false,
					error: None,
					data: None,
				});
				view.profile.open_full(user);
				view.profile_link = Some("https://example.com".into());
			} else {
				view.timeline.opening = Some("https://example.com".into());
			}
			let output = ctx.run_ui(
				egui::RawInput {
					screen_rect: Some(egui::Rect::from_min_size(
						egui::Pos2::ZERO,
						egui::vec2(1000.0, 800.0),
					)),
					..Default::default()
				},
				|ui| {
					view.show(ui, &mut state);
				},
			);
			assert_eq!(
				full_output_url(&output).as_deref(),
				trusted.then_some("https://example.com/"),
				"profile={profile}, trusted={trusted}"
			);
			output.drop_without_applying_deltas();
			let pending = if profile {
				&view.profile_link
			} else {
				&view.timeline.opening
			};
			assert_eq!(pending.is_some(), !trusted);
			assert!(view.reading_preferences.confirm_external_links);
		}
	}
}

#[test]
fn open_in_app_uses_real_routing_and_preserves_internal_discord_navigation() {
	let ctx = egui::Context::default();
	let mut state = test_support::demo_state();
	let mut view = MessagingUi {
		open_in_app: true,
		..Default::default()
	};
	view.timeline.opening = Some("https://open.spotify.com/track/abc".into());
	let output = ctx.run_ui(Default::default(), |ui| {
		view.show(ui, &mut state);
	});
	assert_eq!(
		full_output_url(&output).as_deref(),
		Some("spotify:track:abc")
	);
	output.drop_without_applying_deltas();
	assert!(view.timeline.opening.is_none());

	let ctx = egui::Context::default();
	let mut view = MessagingUi {
		always_trust: true,
		..Default::default()
	};
	view.timeline.opening = Some("https://open.spotify.com/track/abc".into());
	let output = ctx.run_ui(Default::default(), |ui| {
		view.show(ui, &mut state);
	});
	assert_eq!(
		full_output_url(&output).as_deref(),
		Some("https://open.spotify.com/track/abc")
	);
	output.drop_without_applying_deltas();
	assert!(view.timeline.opening.is_none());

	let ctx = egui::Context::default();
	let mut view = MessagingUi {
		open_in_app: true,
		..Default::default()
	};
	view.reading_preferences.confirm_external_links = true;
	view.timeline.opening = Some("https://example.com/search?q=rust".into());
	let output = ctx.run_ui(Default::default(), |ui| {
		view.show(ui, &mut state);
	});
	assert!(full_output_url(&output).is_none());
	output.drop_without_applying_deltas();
	assert!(view.timeline.opening.is_some());

	let ctx = egui::Context::default();
	let mut view = MessagingUi {
		open_in_app: true,
		..Default::default()
	};
	view.timeline.opening = Some("https://discord.com/channels/10/20/100".into());
	let mut commands = Vec::new();
	let output = ctx.run_ui(Default::default(), |ui| {
		commands = view.show(ui, &mut state);
	});
	assert!(full_output_url(&output).is_none());
	output.drop_without_applying_deltas();
	assert!(view.timeline.opening.is_none());
	assert!(commands.iter().any(|command| matches!(
		command,
		Command::History {
			channel: Id(20),
			..
		}
	)));
}

#[test]
fn composer_mods_anonymise_filenames_and_transform_outgoing_messages() {
	let ctx = egui::Context::default();
	let mut state = edit_state();
	state.drafts.insert(Id(10), "see you +5m".into());

	let mut disabled = MessagingUi::default();
	disabled.preview_attachment("secret_report.pdf", 128, None);
	assert_eq!(
		disabled.prepare_send_names(Id(10)),
		vec!["secret_report.pdf".to_owned()]
	);
	let mut commands = Vec::new();
	disabled.submit_composer(&mut state, &ctx, &mut commands);
	assert!(matches!(
		commands.as_slice(),
		[Command::Send { content, .. }] if content == "see you +5m"
	));

	let mut state = edit_state();
	state.drafts.insert(Id(10), "see you +5m".into());
	let mut enabled = MessagingUi {
		anonymise_file_names: true,
		send_timestamps: true,
		..Default::default()
	};
	enabled.preview_attachment("secret_report.pdf", 128, None);
	let anon = enabled.prepare_send_names(Id(10));
	assert_eq!(anon.len(), 1);
	assert_ne!(anon[0], "secret_report.pdf");
	assert!(anon[0].ends_with(".pdf"));
	let mut commands = Vec::new();
	enabled.submit_composer(&mut state, &ctx, &mut commands);
	assert!(matches!(
		commands.as_slice(),
		[Command::Send { content, .. }]
			if content.contains("<t:") && content.ends_with(":f>")
	));
}

#[test]
fn composer_mods_friend_invites_and_spotify_share_and_preview_message() {
	let ctx = egui::Context::default();
	let mut state = edit_state();
	state.drafts.insert(Id(10), "/create friend invite".into());
	let mut view = MessagingUi {
		friend_invites: true,
		..Default::default()
	};
	let mut commands = Vec::new();
	view.submit_composer(&mut state, &ctx, &mut commands);
	assert!(commands.is_empty());
	assert!(!state.drafts.contains_key(&Id(10)));

	state.drafts.insert(
		Id(10),
		"/spotify track https://open.spotify.com/track/123".into(),
	);
	let mut view = MessagingUi {
		spotify_share_commands: true,
		..Default::default()
	};
	let mut commands = Vec::new();
	view.submit_composer(&mut state, &ctx, &mut commands);
	assert!(matches!(
		commands.as_slice(),
		[Command::Send { content, .. }] if content.contains("https://open.spotify.com/track/123")
	));

	let mut state = edit_state();
	state.drafts.insert(Id(10), "Live preview check".into());
	let mut view = MessagingUi {
		preview_message: true,
		..Default::default()
	};
	let output = ctx.run_ui(Default::default(), |ui| {
		view.composer(ui, &mut state, Id(10), &ctx, &mut vec![]);
	});
	fn has_text(shape: &egui::Shape, needle: &str) -> bool {
		match shape {
			egui::Shape::Text(text) => text.galley.job.text.contains(needle),
			egui::Shape::Vec(shapes) => shapes.iter().any(|s| has_text(s, needle)),
			_ => false,
		}
	}
	assert!(output.shapes.iter().any(|s| has_text(&s.shape, "Preview:")));
	output.drop_without_applying_deltas();
}
