use super::*;

#[test]
fn held_push_to_mute_shows_a_slashed_microphone_without_toggling() {
	use crate::icons::Icon;
	assert_eq!(
		MessagingUi::mute_toggle_icon(false, false, false),
		Icon::Microphone
	);
	assert_eq!(
		MessagingUi::mute_toggle_icon(false, false, true),
		Icon::MicrophoneSlash
	);
	assert_eq!(
		MessagingUi::mute_toggle_icon(false, true, false),
		Icon::MicrophoneSlash
	);
	assert_eq!(
		MessagingUi::mute_toggle_icon(false, true, true),
		Icon::MicrophoneSlash
	);
	assert_eq!(
		MessagingUi::mute_toggle_icon(true, false, true),
		Icon::Headphones
	);
	assert_eq!(
		MessagingUi::mute_toggle_icon(true, true, false),
		Icon::HeadphonesSlash
	);
}

#[test]
fn explicit_join_audio_waits_for_call_switch_and_survives_teardown() {
	let mut state = test_support::call_demo_state();
	state.demo = false;
	state.gateway_connected = true;
	let mut view = MessagingUi {
		voice_available: true,
		..Default::default()
	};
	let before = (view.voice_muted, view.voice_deafened);
	let mut commands = Vec::new();
	view.request_call_with_audio(&mut state, Id(25), false, true, true, &mut commands)
		.unwrap();
	assert_eq!((view.voice_muted, view.voice_deafened), before);
	assert!(commands.is_empty());
	let origin = view.voice_switch.as_ref().unwrap().from;
	assert!(state.leave_call().is_some());
	view.voice_switch.as_mut().unwrap().confirmed_at = Some(std::time::Instant::now());
	state.apply_voice(client_core::voice::Event::Departed {
		channel: origin.0,
		request: origin.1,
	});
	let ctx = egui::Context::default();
	view.show_call_switch(&ctx, &mut state, &mut commands);
	assert!(commands.is_empty());
	assert_eq!((view.voice_muted, view.voice_deafened), before);
	view.voice_switch_ready = true;
	view.show_call_switch(&ctx, &mut state, &mut commands);
	assert!(matches!(
		&commands[..],
		[Command::Voice(client_core::voice::Command::Join {
			channel: Id(25),
			mute: true,
			deaf: true,
			..
		})]
	));
	assert_eq!((view.voice_muted, view.voice_deafened), (true, true));
	commands.clear();
	assert!(
		view.request_call_with_audio(&mut state, Id(999999), false, false, false, &mut commands)
			.is_err()
	);
	assert_eq!((view.voice_muted, view.voice_deafened), (true, true));
	assert!(commands.is_empty());
}

#[test]
fn frameless_avatars_stay_close_and_inside_short_or_narrow_stages() {
	// Two DM avatars: Discord-tight spacing instead of wide plates.
	let (columns, size) = frameless_fit(2, egui::vec2(800.0, 300.0));
	assert_eq!(columns, 2);
	assert!(size.x - tile_avatar(size, true) <= FRAMELESS_MARGIN + 0.5);
	for (count, area) in [
		(2, egui::vec2(800.0, 60.0)),
		(6, egui::vec2(220.0, 200.0)),
		(9, egui::vec2(150.0, 120.0)),
	] {
		let (columns, size) = frameless_fit(count, area);
		let rows = count.div_ceil(columns) as f32;
		assert!(
			size.y * rows + TILE_GAP * (rows - 1.0) <= area.y + 0.5,
			"{count} {area:?}"
		);
		assert!(size.x * columns as f32 <= area.x + 0.5);
		let avatar = tile_avatar(size, true);
		assert!(avatar <= size.x && avatar <= size.y.max(12.0));
	}
}

#[test]
fn deafening_mutes_and_undeafening_restores_the_microphone() {
	let mut view = MessagingUi::default();
	assert_eq!(view.toggle_voice(true), (false, true));
	assert_eq!(
		view.notification_preview,
		Some(model::notification_preferences::Sound::Deafen)
	);
	assert_eq!(view.toggle_voice(true), (false, false));
	view.toggle_voice(false);
	assert_eq!(view.toggle_voice(true), (true, true));
	assert_eq!(view.toggle_voice(true), (true, false));
	view.toggle_voice(true);
	// The microphone button while deafened clears both, with Discord's undeafen cue.
	assert_eq!(view.toggle_voice(false), (false, false));
	assert_eq!(
		view.notification_preview,
		Some(model::notification_preferences::Sound::Undeafen)
	);
}

#[test]
fn local_mutes_zero_one_speaker_and_keep_their_stored_volume() {
	let mut view = MessagingUi::default();
	view.set_voice_user_volume_overrides(&[(7, 150)]);
	assert!(!view.voice_user_locally_muted(Id(7)));
	view.set_voice_user_locally_muted(Id(7), true);
	assert_eq!(view.voice_user_mutes(), [7]);
	assert!(view.voice_user_volumes().contains(&(7, 0)));
	// Muting is device-local and never rewrites the volume chosen for that speaker.
	assert_eq!(view.voice_user_volume_overrides(), vec![(7, 150)]);
	view.set_voice_user_locally_muted(Id(9), true);
	assert!(view.voice_user_volumes().contains(&(9, 0)));
	view.set_voice_user_locally_muted(Id(7), false);
	assert!(view.voice_user_volumes().contains(&(7, 150)));
	assert_eq!(view.voice_user_mutes(), [9]);
	view.set_voice_user_mutes(&(0..200).collect::<Vec<u64>>());
	assert_eq!(view.voice_user_mutes().len(), MAX_USER_MUTES);
	assert!(!view.voice_user_mutes().contains(&0));
}

#[test]
fn voice_toggle_cues_follow_the_resulting_state_and_preferences() {
	use model::notification_preferences::Sound;

	let mut view = MessagingUi::default();
	for (deafen, active, expected) in [
		(false, true, Sound::Mute),
		(false, false, Sound::Unmute),
		(true, true, Sound::Deafen),
		(true, false, Sound::Undeafen),
	] {
		view.notification_preview = None;
		view.queue_voice_toggle_cue(deafen, active);
		assert_eq!(view.notification_preview, Some(expected));
	}
	view.notification_options.mute = false;
	view.notification_preview = None;
	view.queue_voice_toggle_cue(false, true);
	assert_eq!(view.notification_preview, None);
}

#[test]
fn camera_settings_bound_layout_and_only_request_discovery_once() {
	let mut disabled = MessagingUi::default();
	egui::Context::default()
		.run_ui(Default::default(), |ui| {
			ui.add_enabled_ui(false, |ui| disabled.camera_settings_content(ui, false));
		})
		.drop_without_applying_deltas();
	assert!(!disabled.voice_refresh_cameras);
	assert!(disabled.voice_camera_device_status.is_empty());
	for demo in [false, true] {
		for theme in [egui::Theme::Dark, egui::Theme::Light] {
			let ctx = egui::Context::default();
			ctx.set_theme(theme);
			let mut messaging = MessagingUi {
				voice_cameras: vec![(
					"synthetic-camera".into(),
					"Long synthetic camera name ".repeat(20),
				)],
				voice_camera_device: Some("synthetic-camera".into()),
				..Default::default()
			};
			for width in [240.0, 640.0] {
				for frame in 0..2 {
					let mut output = ctx.run_ui(
						egui::RawInput {
							screen_rect: Some(egui::Rect::from_min_size(
								egui::Pos2::ZERO,
								egui::vec2(width, 600.0),
							)),
							..Default::default()
						},
						|ui| {
							let available = ui.available_width();
							let content =
								ui.scope(|ui| messaging.camera_settings_content(ui, demo));
							assert!(content.response.rect.width() <= available + 1.0);
						},
					);
					output.textures_delta.clear();
					assert_eq!(
						messaging.voice_camera_device.as_deref(),
						Some("synthetic-camera")
					);
					assert_eq!(
						messaging.voice_refresh_cameras,
						!demo
							&& cfg!(any(
								target_os = "windows",
								target_os = "macos",
								target_os = "linux"
							)) && width == 240.0 && frame == 0
					);
					assert!(messaging.voice_camera_preview.is_none());
					messaging.voice_refresh_cameras = false;
				}
			}
		}
	}
}

#[test]
fn camera_popup_selects_second_device_without_starting_capture() {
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
	let frame = |messaging: &mut MessagingUi, events: Vec<egui::Event>| {
		let mut output = ctx.run_ui(
			egui::RawInput {
				screen_rect: Some(egui::Rect::from_min_size(
					egui::Pos2::ZERO,
					egui::vec2(640.0, 600.0),
				)),
				events,
				..Default::default()
			},
			|ui| {
				let trigger = ui.button(crate::i18n::translate("voice-labels-choose-camera"));
				messaging.camera_settings_popup(&trigger, true);
			},
		);
		output.textures_delta.clear();
		let mut text = vec![];
		for shape in output.shapes {
			labels(&shape.shape, &mut text);
		}
		text
	};
	let click = |messaging: &mut MessagingUi, pos: egui::Pos2| {
		for pressed in [true, false] {
			frame(
				messaging,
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
	let mut messaging = MessagingUi::default();
	for label in ["Choose camera", "System default", "USB Camera (preview)"] {
		frame(&mut messaging, vec![]);
		let text = frame(&mut messaging, vec![]);
		let pos = text
			.iter()
			.find(|(text, _)| text == label)
			.unwrap_or_else(|| panic!("Missing control: {label}"))
			.1
			.center();
		click(&mut messaging, pos);
	}
	assert_eq!(
		messaging.voice_camera_device.as_deref(),
		Some("synthetic-usb")
	);
	assert!(!messaging.voice_refresh_cameras);
	assert!(messaging.voice_camera_preview.is_none());
	assert!(
		frame(&mut messaging, vec![])
			.iter()
			.any(|(text, _)| text == "Camera device"),
		"Selecting a device keeps the parent camera popup open"
	);
}

#[test]
fn existing_call_can_offer_recipient_action_after_prejoin_metadata_and_confirmation() {
	let mut state = test_support::existing_call_demo_state();
	state.demo = false;
	state.apply_voice(client_core::voice::Event::Call {
		channel: Id(22),
		ringing: Some(vec![]),
		participants: Some(vec![]),
		unavailable: false,
	});
	assert!(state.start_call(Id(22), false).is_some());
	let call = state.voice.active.as_mut().unwrap();
	let request = call.request;
	// Synthetic confirmed media phase; this test never starts a transport/device.
	call.phase = Phase::Waiting;
	let mut view = MessagingUi {
		voice_available: true,
		..Default::default()
	};
	view.ring_request = Some((Id(22), request, Id(2), false));
	let mut commands = vec![];
	view.apply_ring_request(&mut state, &mut commands);
	assert!(matches!(
		commands.as_slice(),
		[Command::Voice(client_core::voice::Command::RingRecipient {
			channel: Id(22),
			recipient: Id(2),
			stop: false,
			..
		})]
	));
	assert!(inactive_recipient(&state, Id(22), Id(2)));
}

#[test]
fn dm_stage_includes_only_ringing_absent_recipients_without_speaking_or_mute_state() {
	let mut state = test_support::call_demo_state();
	let call = state.voice.active.as_mut().unwrap();
	let channel = call.channel;
	let request = call.request;
	call.participants.retain(|p| p.user == Id(1));
	assert_eq!(stage_participants(&state, channel).len(), 1);
	state.demo = false;
	state.apply_voice(client_core::voice::Event::Call {
		channel,
		ringing: Some(vec![Id(2)]),
		participants: None,
		unavailable: false,
	});
	let entries = stage_participants(&state, channel);
	assert_eq!(entries.len(), 2);
	assert_eq!(entries[0].participant.user, Id(1));
	let peer = entries
		.iter()
		.find(|entry| entry.participant.user == Id(2))
		.unwrap();
	assert!(inactive_recipient(&state, channel, Id(2)));
	assert!(!peer.participant.muted);
	let mut view = MessagingUi::default();
	view.voice_speaking.push(Id(2));
	assert!(!view.is_speaking(&state, channel, &peer.participant));
	state.voice.ring_error = Some((channel, request, "Synthetic recipient error"));
	assert!(
		view.stage_notices(&state, channel, true)
			.contains(&("Synthetic recipient error".into(), true))
	);
	state.voice.ring_error = Some((channel, request + 1, "Stale recipient error"));
	assert!(
		!view
			.stage_notices(&state, channel, true)
			.iter()
			.any(|(text, _)| text == "Stale recipient error")
	);
	view.ring_request = Some((channel, request + 1, Id(2), false));
	let mut commands = vec![];
	view.apply_ring_request(&mut state, &mut commands);
	assert!(commands.is_empty());
	assert!(view.ring_request.is_none());
}
#[test]
fn solo_call_stages_show_both_local_previews_without_a_roster() {
	fn textures(shape: &egui::Shape, ids: &mut Vec<egui::TextureId>) {
		match shape {
			egui::Shape::Mesh(mesh) => ids.push(mesh.texture_id),
			egui::Shape::Rect(rect) => {
				if let Some(brush) = &rect.brush {
					ids.push(brush.fill_texture_id);
				}
			}
			egui::Shape::Vec(shapes) => shapes.iter().for_each(|shape| textures(shape, ids)),
			_ => {}
		}
	}
	for guild in [false, true] {
		for width in [320.0, 900.0] {
			for dark in [false, true] {
				let mut state = if guild {
					test_support::voice_demo_state()
				} else {
					test_support::call_demo_state()
				};
				state.voice.roster.clear();
				let call = state.voice.active.as_mut().unwrap();
				call.participants.clear();
				call.phase = Phase::Waiting;
				call.camera = true;
				let (channel, request) = (call.channel, call.request);
				let ctx = egui::Context::default();
				ctx.set_visuals(if dark {
					egui::Visuals::dark()
				} else {
					egui::Visuals::light()
				});
				let mut messaging = MessagingUi::default();
				let camera = ctx.load_texture(
					"synthetic-camera",
					egui::ColorImage::filled([4, 3], egui::Color32::RED),
					Default::default(),
				);
				let screen = ctx.load_texture(
					"synthetic-screen",
					egui::ColorImage::filled([16, 9], egui::Color32::BLUE),
					Default::default(),
				);
				let expected = [camera.id(), screen.id()];
				messaging.voice_camera_preview = Some(camera);
				messaging.screen.preview = Some(screen);
				messaging.screen.busy = true;
				messaging.screen.context = Some((state.generation, channel, request));
				assert_eq!(stage_participants(&state, channel).len(), 1);
				let mut commands = vec![];
				for phase in [Phase::Waiting, Phase::Connected, Phase::Failed] {
					state.voice.active.as_mut().unwrap().phase = phase;
					let mut output = ctx.run_ui(
						egui::RawInput {
							screen_rect: Some(egui::Rect::from_min_size(
								egui::Pos2::ZERO,
								egui::vec2(width, 800.0),
							)),
							..Default::default()
						},
						|ui| {
							if guild {
								messaging.voice_channel(ui, &mut state, channel, &mut commands);
							} else {
								messaging.call_bar(ui, &mut state, &mut commands, None);
							}
						},
					);
					let mut rendered = vec![];
					for shape in &output.shapes {
						textures(&shape.shape, &mut rendered);
					}
					output.textures_delta.clear();
					for id in expected {
						assert_eq!(
							rendered.contains(&id),
							phase != Phase::Failed,
							"guild={guild}, width={width}, phase={phase:?}, texture={id:?}"
						);
					}
				}
				assert!(
					commands.is_empty(),
					"Synthetic previews must never start media"
				);
				state.voice.active = None;
				assert!(stage_participants(&state, channel).is_empty());
			}
		}
	}
}

#[test]
fn existing_dm_call_banner_joins_without_ringing_and_disables_unavailable_actions() {
	fn frame(
		ctx: &egui::Context,
		messaging: &mut MessagingUi,
		state: &mut State,
		width: f32,
		events: Vec<egui::Event>,
	) -> (Vec<(String, egui::Rect)>, Vec<Command>) {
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
		let mut commands = vec![];
		let mut output = ctx.run_ui(
			egui::RawInput {
				screen_rect: Some(egui::Rect::from_min_size(
					egui::Pos2::ZERO,
					egui::vec2(width, 480.0),
				)),
				events,
				..Default::default()
			},
			|ui| messaging.call_bar(ui, state, &mut commands, None),
		);
		output.textures_delta.clear();
		let mut text = vec![];
		for shape in output.shapes {
			labels(&shape.shape, &mut text);
		}
		(text, commands)
	}
	for width in [320.0, 900.0] {
		for dark in [false, true] {
			for mode in 0..5 {
				let mut state = test_support::existing_call_demo_state();
				state.demo = mode == 1;
				state.gateway_connected = mode != 2;
				if mode == 4 {
					assert!(state.start_call(Id(25), false).is_some());
				}
				state
					.channels
					.iter_mut()
					.find(|c| c.id == Id(22))
					.unwrap()
					.name = "A long synthetic caller name ".repeat(8);
				let mut messaging = MessagingUi {
					voice_available: mode != 3,
					..Default::default()
				};
				let ctx = egui::Context::default();
				ctx.set_visuals(if dark {
					egui::Visuals::dark()
				} else {
					egui::Visuals::light()
				});
				frame(&ctx, &mut messaging, &mut state, width, vec![]);
				let (text, commands) = frame(&ctx, &mut messaging, &mut state, width, vec![]);
				assert!(
					commands.is_empty(),
					"Showing an ongoing call must never join"
				);
				let join = text
					.iter()
					.find(|(label, _)| label == "Join call")
					.expect("Visible Join call button")
					.1;
				assert!(
					join.left() >= 0.0 && join.right() <= width,
					"Join must fit narrow layouts"
				);
				assert!(text.iter().any(|(label, _)| label
					== if mode == 2 {
						"Reconnect to refresh call"
					} else {
						"Call in progress"
					}));
				let mut sent = vec![];
				for pressed in [true, false] {
					let (_, commands) = frame(
						&ctx,
						&mut messaging,
						&mut state,
						width,
						vec![
							egui::Event::PointerMoved(join.center()),
							egui::Event::PointerButton {
								pos: join.center(),
								button: egui::PointerButton::Primary,
								pressed,
								modifiers: egui::Modifiers::NONE,
							},
						],
					);
					sent.extend(commands);
				}
				if mode == 0 {
					assert!(matches!(
						sent.as_slice(),
						[Command::Voice(client_core::voice::Command::Join {
							channel: Id(22),
							ring: false,
							..
						})]
					));
				} else {
					assert!(
						sent.is_empty(),
						"Demo, offline, voice-unavailable and busy states cannot join"
					);
				}
				state.apply_voice(client_core::voice::Event::Deleted { channel: Id(22) });
				let (text, _) = frame(&ctx, &mut messaging, &mut state, width, vec![]);
				assert!(
					!text
						.iter()
						.any(|(label, _)| label == "Join call" || label == "Call in progress")
				);
			}
		}
	}
}

#[test]
fn voice_popup_keeps_device_selection_open_and_demo_controls_inert() {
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
	fn frame(
		ctx: &egui::Context,
		messaging: &mut MessagingUi,
		demo: bool,
		events: Vec<egui::Event>,
	) -> Vec<(String, egui::Rect)> {
		let mut output = ctx.run_ui(
			egui::RawInput {
				screen_rect: Some(egui::Rect::from_min_size(
					egui::Pos2::ZERO,
					egui::vec2(800.0, 800.0),
				)),
				events,
				..Default::default()
			},
			|ui| {
				let trigger = ui.button(crate::i18n::translate("voice-frame-open-voice"));
				messaging.voice_settings_popup(&trigger, demo, false, true);
			},
		);
		output.textures_delta.clear();
		let mut text = vec![];
		for shape in output.shapes {
			labels(&shape.shape, &mut text);
		}
		text
	}
	fn click(ctx: &egui::Context, messaging: &mut MessagingUi, demo: bool, pos: egui::Pos2) {
		for pressed in [true, false] {
			frame(
				ctx,
				messaging,
				demo,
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
	let position = |text: &[(String, egui::Rect)], label: &str| {
		text.iter()
			.find(|(value, _)| value == label)
			.unwrap_or_else(|| panic!("Missing visible control: {label}"))
			.1
			.center()
	};
	for demo in [false, true] {
		let ctx = egui::Context::default();
		let mut messaging = MessagingUi {
			voice_available: true,
			voice_inputs: vec![("synthetic-input".into(), "Synthetic headset".into())],
			voice_gain: crate::VoiceGain {
				input_percent: 140,
				output_percent: 80,
			},
			..Default::default()
		};
		frame(&ctx, &mut messaging, demo, vec![]);
		let text = frame(&ctx, &mut messaging, demo, vec![]);
		click(&ctx, &mut messaging, demo, position(&text, "Open voice"));
		let text = frame(&ctx, &mut messaging, demo, vec![]);
		click(
			&ctx,
			&mut messaging,
			demo,
			position(&text, "System default"),
		);
		let text = frame(&ctx, &mut messaging, demo, vec![]);
		if demo {
			assert!(
				!egui::Popup::is_any_open(&ctx),
				"Disabled devices must not open a picker"
			);
			click(
				&ctx,
				&mut messaging,
				demo,
				position(&text, "Refresh devices"),
			);
			let text = frame(&ctx, &mut messaging, demo, vec![]);
			click(&ctx, &mut messaging, demo, position(&text, "Reset levels"));
			assert_eq!(messaging.voice_input, None);
			assert!(!messaging.voice_refresh_devices);
			assert_eq!(messaging.voice_gain.input_percent, 140);
			assert_eq!(messaging.voice_gain.output_percent, 80);
		} else {
			assert!(
				egui::Popup::is_any_open(&ctx),
				"The device picker must survive its opening frame"
			);
			click(
				&ctx,
				&mut messaging,
				demo,
				position(&text, "Synthetic headset"),
			);
			assert_eq!(messaging.voice_input.as_deref(), Some("synthetic-input"));
			assert!(!egui::Popup::is_any_open(&ctx));
		}
		let text = frame(&ctx, &mut messaging, demo, vec![]);
		assert!(
			text.iter().any(|(value, _)| value == "All voice settings"),
			"Changing settings must keep the voice popup open"
		);
		click(&ctx, &mut messaging, demo, egui::pos2(760.0, 760.0));
		let text = frame(&ctx, &mut messaging, demo, vec![]);
		assert!(
			!text.iter().any(|(value, _)| value == "All voice settings"),
			"Clicking outside must close the popup"
		);
	}
}

#[test]
fn gain_sliders_accept_keyboard_input_and_reset_with_the_session() {
	let mut messaging = MessagingUi::default();
	assert_eq!(messaging.voice_gain.input_percent, 100);
	assert_eq!(messaging.voice_gain.output_percent, 100);
	let ctx = egui::Context::default();
	let raw = || egui::RawInput {
		screen_rect: Some(egui::Rect::from_min_size(
			egui::Pos2::ZERO,
			egui::vec2(240.0, 260.0),
		)),
		..Default::default()
	};
	ctx.run_ui(raw(), |ui| {
		gain_controls(ui, &mut messaging.voice_gain)[0].request_focus();
	})
	.drop_without_applying_deltas();
	let mut input = raw();
	input.events.push(egui::Event::Key {
		key: egui::Key::ArrowRight,
		physical_key: None,
		pressed: true,
		repeat: false,
		modifiers: egui::Modifiers::NONE,
	});
	ctx.run_ui(input, |ui| {
		let controls = gain_controls(ui, &mut messaging.voice_gain);
		assert!(
			controls
				.iter()
				.all(|r| r.rect.right() <= ui.max_rect().right() + 1.0)
		);
	})
	.drop_without_applying_deltas();
	assert_eq!(messaging.voice_gain.input_percent, 101);
	assert_eq!(messaging.voice_gain.output_percent, 100);
	assert!(
		!messaging.voice_refresh_devices,
		"Gain does not enumerate devices"
	);
	messaging.voice_gain.input_percent = u16::MAX;
	messaging.voice_gain.output_percent = 0;
	ctx.run_ui(raw(), |ui| {
		gain_controls(ui, &mut messaging.voice_gain);
	})
	.drop_without_applying_deltas();
	assert_eq!(messaging.voice_gain.input_percent, 200);
	assert_eq!(messaging.voice_gain.output_percent, 0);
	messaging.clear();
	assert_eq!(messaging.voice_gain.input_percent, 100);
	assert_eq!(messaging.voice_gain.output_percent, 100);
}

#[test]
fn vc_double_click_gates_the_real_join_command_only_when_enabled() {
	for enabled in [false, true] {
		let mut state = test_support::demo_state();
		state.demo = false;
		assert!(matches!(
			state.select(Id(25)),
			Some(client_core::Command::History {
				channel: Id(25),
				..
			})
		));
		let mut messaging = MessagingUi {
			voice_available: true,
			vc_double_click: enabled,
			..Default::default()
		};
		let ctx = egui::Context::default();
		let commands = std::cell::RefCell::new(vec![]);
		let mut time = 0.0;
		let mut frame = |events: Vec<egui::Event>| {
			time += 1.0 / 60.0;
			let mut rect = egui::Rect::NOTHING;
			let output = ctx.run_ui(
				egui::RawInput {
					screen_rect: Some(egui::Rect::from_min_size(
						egui::Pos2::ZERO,
						egui::vec2(300.0, 100.0),
					)),
					time: Some(time),
					events,
					focused: true,
					..Default::default()
				},
				|ui| {
					rect = messaging
						.call_button(ui, &mut state, Id(25), &mut commands.borrow_mut())
						.rect;
				},
			);
			output.drop_without_applying_deltas();
			rect
		};
		let rect = frame(vec![]);
		let point = rect.center();
		for pressed in [true, false] {
			frame(vec![
				egui::Event::PointerMoved(point),
				egui::Event::PointerButton {
					pos: point,
					button: egui::PointerButton::Primary,
					pressed,
					modifiers: egui::Modifiers::NONE,
				},
			]);
		}
		if enabled {
			assert!(commands.borrow().is_empty(), "single click must not join");
			for pressed in [true, false] {
				frame(vec![
					egui::Event::PointerMoved(point),
					egui::Event::PointerButton {
						pos: point,
						button: egui::PointerButton::Primary,
						pressed,
						modifiers: egui::Modifiers::NONE,
					},
				]);
			}
		}
		let commands = commands.into_inner();
		assert!(
			matches!(
				commands.as_slice(),
				[Command::Voice(client_core::voice::Command::Join {
					channel: Id(25),
					ring: false,
					..
				})]
			),
			"enabled={enabled}, command count={}",
			commands.len()
		);
	}
}

#[test]
fn vc_double_click_preserves_keyboard_and_accessibility_activation() {
	for accessibility in [false, true] {
		let mut state = test_support::demo_state();
		state.demo = false;
		assert!(matches!(
			state.select(Id(25)),
			Some(client_core::Command::History {
				channel: Id(25),
				..
			})
		));
		let mut messaging = MessagingUi {
			voice_available: true,
			vc_double_click: true,
			..Default::default()
		};
		let ctx = egui::Context::default();
		ctx.enable_accesskit();
		let mut commands = vec![];
		let button_id = std::cell::Cell::new(egui::Id::NULL);
		let screen_rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(300.0, 100.0));
		ctx.run_ui(
			egui::RawInput {
				screen_rect: Some(screen_rect),
				focused: true,
				..Default::default()
			},
			|ui| {
				let response = messaging.call_button(ui, &mut state, Id(25), &mut commands);
				if accessibility {
					button_id.set(response.id);
				} else {
					response.request_focus();
				}
			},
		)
		.drop_without_applying_deltas();
		assert!(commands.is_empty(), "setup must not join");
		let activation = if accessibility {
			egui::Event::AccessKitActionRequest(egui::accesskit::ActionRequest {
				action: egui::accesskit::Action::Click,
				target_tree: egui::accesskit::TreeId::ROOT,
				target_node: button_id.get().accesskit_id(),
				data: None,
			})
		} else {
			egui::Event::Key {
				key: egui::Key::Enter,
				physical_key: None,
				pressed: true,
				repeat: false,
				modifiers: egui::Modifiers::NONE,
			}
		};
		ctx.run_ui(
			egui::RawInput {
				screen_rect: Some(screen_rect),
				events: vec![activation],
				focused: true,
				..Default::default()
			},
			|ui| {
				messaging.call_button(ui, &mut state, Id(25), &mut commands);
			},
		)
		.drop_without_applying_deltas();
		assert!(
			matches!(
				commands.as_slice(),
				[Command::Voice(client_core::voice::Command::Join {
					channel: Id(25),
					ring: false,
					..
				})]
			),
			"accessibility={accessibility}, command count={}",
			commands.len()
		);
	}
}

#[test]
fn guild_voice_requires_explicit_keyboard_join_and_demo_never_emits_media() {
	let mut state = test_support::demo_state();
	state.demo = false;
	assert!(matches!(
		state.select(Id(25)),
		Some(client_core::Command::History {
			channel: Id(25),
			..
		})
	));
	assert_eq!(state.selected, Some(Id(25)));
	assert!(state.voice.active.is_none());
	let mut messaging = MessagingUi {
		voice_available: true,
		..Default::default()
	};
	let context = egui::Context::default();
	let mut commands = vec![];
	context
		.run_ui(Default::default(), |ui| {
			messaging
				.call_button(ui, &mut state, Id(25), &mut commands)
				.request_focus();
		})
		.drop_without_applying_deltas();
	assert!(commands.is_empty());
	assert!(state.voice.active.is_none());
	let enter = egui::RawInput {
		events: vec![egui::Event::Key {
			key: egui::Key::Enter,
			physical_key: None,
			pressed: true,
			repeat: false,
			modifiers: egui::Modifiers::NONE,
		}],
		..Default::default()
	};
	context
		.run_ui(enter, |ui| {
			messaging.call_button(ui, &mut state, Id(25), &mut commands);
		})
		.drop_without_applying_deltas();
	assert!(matches!(
		commands.as_slice(),
		[Command::Voice(client_core::voice::Command::Join {
			channel: Id(25),
			ring: false,
			..
		})]
	));
	let call = state.voice.active.as_mut().unwrap();
	assert!(elapsed_label(call).is_none());
	call.connected_at = Some(std::time::Instant::now() - std::time::Duration::from_secs(3663));
	call.phase = Phase::Waiting;
	assert_eq!(elapsed_label(call).as_deref(), Some("01:01:03"));
	call.channel_started_at =
		Some(std::time::Instant::now() - std::time::Duration::from_secs(7540));
	assert_eq!(elapsed_label(call).as_deref(), Some("02:05:40"));
	call.phase = Phase::Failed;
	assert!(elapsed_label(call).is_none());
	state.demo = true;
	for width in [640.0, 1120.0] {
		let mut output = context.run_ui(
			egui::RawInput {
				screen_rect: Some(egui::Rect::from_min_size(
					egui::Pos2::ZERO,
					egui::vec2(width, 480.0),
				)),
				..Default::default()
			},
			|ui| {
				assert!(
					messaging
						.show(ui, &mut state)
						.iter()
						.all(|c| !matches!(c, Command::Voice(_) | Command::History { .. }))
				);
			},
		);
		output.textures_delta.clear();
	}
	assert!(messaging.take_avatar_requests().is_empty());
	state.voice.active = None;
	assert!(messaging.call_unavailable(&state, Id(25)).is_some());
	state.demo = false;
	messaging.voice_available = false;
	assert!(
		messaging
			.call_unavailable(&state, Id(25))
			.unwrap()
			.contains("Voice is unavailable")
	);
}

#[test]
fn streaming_roster_hover_has_preview_and_watch_action() {
	let mut state = test_support::demo_state();
	state.voice.roster = vec![RosterEntry {
		guild: Id(10),
		channel: Id(25),
		participant: client_core::voice::Participant {
			user: Id(2),
			muted: false,
			deafened: false,
			server_muted: false,
			server_deafened: false,
			video: false,
			streaming: true,
		},
		member: None,
	}];
	let mut messaging = MessagingUi::default();
	let ctx = egui::Context::default();
	ctx.memory_mut(|memory| memory.set_everything_is_visible(true));
	let first = ctx.run_ui(
		egui::RawInput {
			screen_rect: Some(egui::Rect::from_min_size(
				egui::Pos2::ZERO,
				egui::vec2(640.0, 420.0),
			)),
			..Default::default()
		},
		|ui| {
			ui.set_width(190.0);
			messaging.voice_participant(ui, &state, &state.voice.roster[0]);
		},
	);
	first.drop_without_applying_deltas();
	let mut output = ctx.run_ui(
		egui::RawInput {
			screen_rect: Some(egui::Rect::from_min_size(
				egui::Pos2::ZERO,
				egui::vec2(640.0, 420.0),
			)),
			..Default::default()
		},
		|ui| {
			ui.set_width(190.0);
			messaging.voice_participant(ui, &state, &state.voice.roster[0]);
		},
	);
	fn labels(shape: &egui::Shape, text: &mut String) {
		match shape {
			egui::Shape::Text(label) => text.push_str(&label.galley.job.text),
			egui::Shape::Vec(shapes) => shapes.iter().for_each(|shape| labels(shape, text)),
			_ => {}
		}
	}
	let mut text = String::new();
	output
		.shapes
		.iter()
		.for_each(|shape| labels(&shape.shape, &mut text));
	output.textures_delta.clear();
	assert!(
		text.contains("Streaming Now") && text.contains("Watch Stream"),
		"{text}"
	);
	assert_eq!(
		messaging.stream_preview_request,
		Some((Id(10), Id(25), Id(2)))
	);
	messaging.stream_preview_request = None;
	for render_row in [true, false, true] {
		ctx.run_ui(Default::default(), |ui| {
			if render_row {
				messaging.voice_participant(ui, &state, &state.voice.roster[0]);
			}
		})
		.drop_without_applying_deltas();
		if !render_row {
			assert!(messaging.stream_preview_request.is_none());
		}
	}
	assert_eq!(
		messaging.stream_preview_request.take(),
		Some((Id(10), Id(25), Id(2))),
		"Reopening after the row disappears must refresh the still"
	);
	ctx.run_ui(Default::default(), |ui| {
		messaging.voice_participant(ui, &state, &state.voice.roster[0]);
	})
	.drop_without_applying_deltas();
	assert!(
		messaging.stream_preview_request.is_none(),
		"An uninterrupted hover requests only once"
	);
}

#[test]
fn bigger_stream_preview_changes_real_popup_dimensions_and_clamps_viewport() {
	fn contains_rect(shape: &egui::Shape, expected: egui::Vec2) -> bool {
		match shape {
			egui::Shape::Rect(rect) => {
				(rect.rect.width() - expected.x).abs() < 0.01
					&& (rect.rect.height() - expected.y).abs() < 0.01
			}
			egui::Shape::Vec(shapes) => shapes.iter().any(|shape| contains_rect(shape, expected)),
			_ => false,
		}
	}

	for (enabled, expected) in [
		(false, egui::vec2(300.0, 169.0)),
		(true, egui::vec2(512.0, 288.0)),
	] {
		let mut state = test_support::voice_demo_state();
		state.voice.roster = vec![RosterEntry {
			guild: Id(10),
			channel: Id(25),
			participant: client_core::voice::Participant {
				user: Id(2),
				muted: false,
				deafened: false,
				server_muted: false,
				server_deafened: false,
				video: false,
				streaming: true,
			},
			member: None,
		}];
		state.voice.preview = None;
		let mut messaging = MessagingUi {
			bigger_stream_preview: enabled,
			..Default::default()
		};
		let ctx = egui::Context::default();
		ctx.memory_mut(|memory| memory.set_everything_is_visible(true));
		let input = || egui::RawInput {
			screen_rect: Some(egui::Rect::from_min_size(
				egui::Pos2::ZERO,
				egui::vec2(900.0, 700.0),
			)),
			..Default::default()
		};
		ctx.run_ui(input(), |ui| {
			ui.set_width(190.0);
			messaging.voice_participant(ui, &state, &state.voice.roster[0]);
		})
		.drop_without_applying_deltas();
		let output = ctx.run_ui(input(), |ui| {
			ui.set_width(190.0);
			messaging.voice_participant(ui, &state, &state.voice.roster[0]);
		});
		assert!(
			output
				.shapes
				.iter()
				.any(|shape| contains_rect(&shape.shape, expected)),
			"enabled={enabled}"
		);
		output.drop_without_applying_deltas();
	}

	let (popup_width, media) = stream_preview_metrics(
		true,
		egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 300.0)),
	);
	assert!((media.x - 352.0).abs() < 0.01);
	assert!((media.y - 198.0).abs() < 0.01);
	assert!((popup_width - 376.0).abs() < 0.01);
}

#[test]
fn streaming_roster_click_still_opens_profile() {
	let state = test_support::voice_demo_state();
	let entry = &state.voice.roster[2];
	assert!(entry.participant.streaming);
	let mut messaging = MessagingUi::default();
	let ctx = egui::Context::default();
	let mut rect = egui::Rect::NOTHING;
	ctx.run_ui(Default::default(), |ui| {
		rect = ui
			.scope(|ui| messaging.voice_participant(ui, &state, entry))
			.response
			.rect;
	})
	.drop_without_applying_deltas();
	let pos = rect.left_center() + egui::vec2(40.0, 0.0);
	for pressed in [true, false] {
		ctx.run_ui(
			egui::RawInput {
				events: vec![
					egui::Event::PointerMoved(pos),
					egui::Event::PointerButton {
						pos,
						button: egui::PointerButton::Primary,
						pressed,
						modifiers: egui::Modifiers::NONE,
					},
				],
				..Default::default()
			},
			|ui| {
				ui.scope(|ui| messaging.voice_participant(ui, &state, entry));
			},
		)
		.drop_without_applying_deltas();
	}
	assert_eq!(
		messaging.profile.open_user().map(|user| user.id),
		Some(entry.participant.user)
	);
}

#[test]
fn stream_preview_watch_clears_rejected_and_completed_intents() {
	for phase in [Phase::Connected, Phase::Waiting] {
		for present in [false, true] {
			let mut state = test_support::voice_demo_state();
			let call = state.voice.active.as_mut().unwrap();
			call.phase = phase;
			if !present {
				call.participants
					.retain(|participant| participant.user != Id(3));
			}
			let mut messaging = MessagingUi {
				stream_preview_watch: Some((Id(25), Id(3))),
				..Default::default()
			};
			let mut commands = vec![];
			messaging.apply_stream_preview_watch(&mut state, &mut commands);
			assert!(messaging.stream_preview_watch.is_none());
			assert_eq!(
				state.voice.active.as_ref().unwrap().watching,
				present.then_some(Id(3))
			);
			assert!(commands.is_empty());
			if !present {
				assert_eq!(
					state.status,
					"This stream is not available in the connected voice channel"
				);
			} else {
				state.status = "";
				messaging.stream_preview_watch = Some((Id(25), Id(3)));
				messaging.apply_stream_preview_watch(&mut state, &mut commands);
				assert!(messaging.stream_preview_watch.is_none());
				assert!(state.status.is_empty());
			}
		}
	}
}

#[test]
fn viewing_an_incoming_call_never_answers_and_preview_cannot_call() {
	let mut state = State {
		demo: true,
		selected: Some(Id(1)),
		auth: AuthState::Authenticated,
		gateway_connected: true,
		channels: vec![model::Channel {
			last_message: None,
			id: Id(1),
			guild: None,
			parent_id: None,
			position: 0,
			name: "Synthetic DM".into(),
			kind: 1,
			recipients: vec![model::User {
				id: Id(2),
				name: "Synthetic peer".into(),
				avatar: None,
				webhook: false,
				kind: Default::default(),
				discriminator: 0,
				primary_guild: None,
			}],
			member_list_id: None,
			tags: None,
			message_count: None,
			icon: None,
		}],
		..Default::default()
	};
	state.voice.incoming = Some(Id(1));
	let mut messaging = MessagingUi {
		voice_available: true,
		..Default::default()
	};
	let context = egui::Context::default();
	let output = context.run_ui(Default::default(), |ui| {
		let commands = messaging.show(ui, &mut state);
		assert!(
			commands
				.iter()
				.all(|command| !matches!(command, Command::Voice(_)))
		);
	});
	output.drop_without_applying_deltas();
	assert!(state.voice.active.is_none());
	assert_eq!(state.voice.incoming, Some(Id(1)));
	assert!(messaging.call_unavailable(&state, Id(1)).is_some());
	state.demo = false;
	let output = context.run_ui(Default::default(), |ui| {
		let commands = messaging.show(ui, &mut state);
		assert!(
			commands
				.iter()
				.all(|command| !matches!(command, Command::Voice(_)))
		);
	});
	output.drop_without_applying_deltas();
	assert!(
		state.voice.active.is_none(),
		"Incoming calls require an explicit answer"
	);
	messaging.voice_available = false;
	assert!(
		messaging
			.call_unavailable(&state, Id(1))
			.unwrap()
			.contains("Voice is unavailable")
	);
	messaging.voice_available = true;
	assert!(messaging.call_unavailable(&state, Id(1)).is_none());
}

#[test]
fn voice_vencord_mods_respect_enabled_and_disabled_states() {
	let disabled = MessagingUi::default();
	assert!(!disabled.prevent_call_idle_kick());
	assert!(!disabled.show_pip_button(true));
	assert!(!disabled.use_secret_ringtone(false));

	let enabled = MessagingUi {
		disable_call_idle: true,
		picture_in_picture: true,
		secret_ring_tone: true,
		..Default::default()
	};
	assert!(enabled.prevent_call_idle_kick());
	assert!(enabled.show_pip_button(true));
	assert!(!enabled.show_pip_button(false));
	assert!(enabled.use_secret_ringtone(false));
	assert!(!enabled.use_secret_ringtone(true));
}
