use super::*;
#[cfg(feature = "demo")]
#[test]
fn demo_group_members_preserve_recipients_and_deduplicate_current_account() {
	let mut state = test_support::demo_state();
	let channel = model::Id(29);
	state.selected = Some(channel);
	let recipient = state.channel(channel).unwrap().recipients[1].clone();
	for include_current in [false, true] {
		if include_current {
			let current = state.user.clone().unwrap();
			state
				.channels
				.iter_mut()
				.find(|c| c.id == channel)
				.unwrap()
				.recipients = vec![current, recipient.clone()];
		}
		let Some(Command::Members { guild, request, .. }) = state.request_members() else {
			panic!("synthetic group member request");
		};
		let expected = state.members.as_ref().unwrap().clone();
		let response = demo_members(&state, guild, channel, request);
		state.apply(Envelope {
			generation: state.generation,
			event: Event::Members(response),
		});
		let list = state.members.as_ref().unwrap();
		assert_eq!(list.total, if include_current { 2 } else { 3 });
		assert_eq!(list.total, expected.total);
		let users = |list: &model::MemberList| {
			list.slots
				.iter()
				.filter_map(|slot| match slot {
					Some(model::MemberSlot::Person(member)) => Some(member.user.clone()),
					_ => None,
				})
				.collect::<Vec<_>>()
		};
		assert!(users(list) == users(&expected));
		assert!(users(list).contains(&recipient));
	}
}

#[test]
fn user_action_results_use_toasts() {
	let success = Event::UserAction(client_core::user_actions::Event::Written {
		action: client_core::user_actions::Action::Nickname {
			user: model::Id(2),
			text: "Synthetic".into(),
		},
		request: 1,
		result: Ok(()),
	});
	let (level, text) = user_action_notice(&success).unwrap();
	assert!(matches!(level, ui::design::Level::Success));
	assert_eq!(text, "Nickname saved");
}
#[test]
fn frame_sample_is_bounded_demo_only_and_excludes_warmup() {
	for (demo, value) in [
		(false, "=8,15"),
		(true, "=0,15"),
		(true, "=8,0"),
		(true, "=601,15"),
		(true, "=8,601"),
		(true, "=8,15,1"),
		(true, "=8.5,15"),
		(true, ""),
	] {
		assert!(parse_frame_sample(demo, value).is_err());
	}
	let durations = parse_frame_sample(true, "=8,15").unwrap();
	let mut metrics = FrameMetrics::new(Some(durations));
	let ready = metrics.sample.as_ref().unwrap().ready;
	assert!(!metrics.sample_active_at(ready - Duration::from_secs(1)));
	assert_eq!(metrics.frames, 0);
	assert!(metrics.sample_active_at(ready));
	assert!(metrics.sample_active_at(ready + Duration::from_secs(14)));
	assert!(!metrics.sample_active_at(ready + Duration::from_secs(15)));
	assert!(!metrics.sample_active_at(ready + Duration::from_secs(16)));
	assert!(metrics.sample.as_ref().unwrap().complete);
}
#[test]
fn disk_cache_does_not_replace_resident_previews_or_deleted_positions() {
	for deleted in [false, true] {
		let mut state = test_support::demo_state();
		let alpha = state.selected.unwrap();
		let beta = model::Id(900);
		let mut other = state
			.channels
			.iter()
			.find(|c| c.id == alpha)
			.unwrap()
			.clone();
		other.id = beta;
		other.guild = None;
		other.kind = 1;
		state.channels.push(other);
		state.timeline.clear();
		state
			.timeline
			.insert(test_support::message(1001, alpha), false, false)
			.unwrap();
		if deleted {
			state.timeline.delete(model::Id(1001)).unwrap();
		}
		state.select(beta).unwrap();
		state.apply(Envelope {
			generation: state.generation,
			event: Event::History {
				channel: beta,
				request: state.request,
				older: false,
				messages: vec![test_support::message(1002, beta)],
			},
		});
		state.select(alpha).unwrap();
		let request = state.request;
		assert_eq!(state.timeline.row_count(), 1);
		assert!(!wants_cached_history(&state, alpha, request));
		hydrate_cached_history(
			&mut state,
			alpha,
			request,
			vec![test_support::message(1003, alpha)],
		);
		assert_eq!(
			state.timeline.row_ids().collect::<Vec<_>>(),
			[model::Id(1001)]
		);
		assert_eq!(state.timeline.is_empty(), deleted);
		assert_eq!(state.freshness, model::Freshness::Loading);
		state.clear_cached_history();
		assert_eq!(
			state.timeline.row_count(),
			1,
			"Clear keeps the displayed conversation"
		);
		state.select(beta).unwrap();
		assert_eq!(
			state.timeline.row_count(),
			0,
			"Cleared dormant windows cannot return"
		);
		assert!(wants_cached_history(&state, beta, state.request));
	}
}
#[test]
fn delayed_cache_results_cannot_hydrate_after_a_known_deletion() {
	let mut state = test_support::demo_state();
	let channel = state.selected.unwrap();
	state.timeline.clear();
	state.history(None);
	let request = state.request;
	let safety = cache::HistorySafety::default();
	let outcome = |epoch| cache::Outcome::Channel {
		channel,
		request,
		epoch,
		messages: vec![test_support::message(1000, channel)],
	};
	let old_epoch = safety.epoch();
	safety.invalidate();
	hydrate_cache_result(&mut state, &safety, outcome(old_epoch));
	assert!(state.timeline.is_empty());
	safety.block();
	hydrate_cache_result(&mut state, &safety, outcome(safety.epoch()));
	assert!(state.timeline.is_empty());
	safety.cleared();
	hydrate_cache_result(&mut state, &safety, outcome(safety.epoch()));
	assert_eq!(state.timeline.len(), 1);
}

#[test]
fn cached_history_requires_current_readable_navigation_and_pending_request() {
	let mut state = test_support::demo_state();
	let channel = state.selected.unwrap();
	state.timeline.clear();
	state.history(None);
	let request = state.request;
	hydrate_cached_history(
		&mut state,
		channel,
		request,
		vec![test_support::message(1000, channel)],
	);
	assert_eq!(state.timeline.len(), 1);
	assert_eq!(state.freshness, model::Freshness::Loading);
	state.timeline.clear();
	let permissions = state.permissions.clone();
	state.permissions.channels.remove(&channel);
	state.permissions.clear_cache();
	assert!(!state.can_read_history(channel));
	hydrate_cached_history(
		&mut state,
		channel,
		request,
		vec![test_support::message(1000, channel)],
	);
	assert!(
		state.timeline.is_empty(),
		"Loaded navigation alone does not authorize cached history"
	);
	state.permissions = permissions;
	for invalid in [
		vec![test_support::message(1001, model::Id(999))],
		vec![test_support::message(1002, channel)],
	] {
		hydrate_cached_history(&mut state, channel, request.wrapping_sub(1), invalid);
		assert!(state.timeline.is_empty());
	}
	hydrate_cached_history(
		&mut state,
		channel,
		request,
		vec![test_support::message(1001, model::Id(999))],
	);
	assert!(state.timeline.is_empty());
	state.history_pending = false;
	hydrate_cached_history(
		&mut state,
		channel,
		request,
		vec![test_support::message(1000, channel)],
	);
	assert!(state.timeline.is_empty());
	state.history_pending = true;
	let mut channels = state.channels.clone();
	channels.retain(|c| c.id != channel);
	state.apply(Envelope {
		generation: state.generation,
		event: Event::Ready {
			user: state.user.clone().unwrap(),
			guilds: state.guilds.clone(),
			permissions: test_support::permission_snapshot(&state),
			channels,
		},
	});
	hydrate_cached_history(
		&mut state,
		channel,
		request,
		vec![test_support::message(1000, channel)],
	);
	assert!(state.timeline.is_empty());
	// Even an inconsistent queued-cache admission state cannot bypass current navigation.
	state.selected = Some(channel);
	state.request = request;
	state.freshness = model::Freshness::Loading;
	state.history_pending = true;
	hydrate_cached_history(
		&mut state,
		channel,
		request,
		vec![test_support::message(1000, channel)],
	);
	assert!(state.timeline.is_empty());
	let mut restored = test_support::demo_state()
		.channels
		.into_iter()
		.find(|c| c.id == channel)
		.unwrap();
	restored.kind = 4; // Categories do not support text; voice channels do.
	state.channels.push(restored);
	hydrate_cached_history(
		&mut state,
		channel,
		request,
		vec![test_support::message(1000, channel)],
	);
	assert!(state.timeline.is_empty());
}
#[test]
fn correlated_confirmation_preserves_other_pending_text_and_ignores_unrelated_events() {
	let mut state = test_support::demo_state();
	let channel = state.selected.unwrap();
	state.drafts.insert(channel, "first pending draft".into());
	let Command::Send { nonce, .. } = state.prepare_send().unwrap() else {
		panic!()
	};
	state.drafts.insert(channel, "second pending draft".into());
	state.prepare_send().unwrap();
	let mut message = test_support::message(1000, channel);
	message.author = state.user.clone().unwrap();
	message.nonce = Some(nonce.clone());
	let mut foreign = message.clone();
	foreign.author.id = model::Id(999);
	assert!(confirmed_recovery_channel(&state, &Event::Message(foreign)).is_none());
	let confirmation = Event::SendResult {
		nonce,
		result: Ok(message),
	};
	assert_eq!(
		confirmed_recovery_channel(&state, &confirmation),
		Some(channel)
	);
	state.apply(Envelope {
		generation: state.generation,
		event: confirmation,
	});
	assert_eq!(recovery_draft(&state, channel), "second pending draft");
	state.drafts.insert(channel, String::new());
	assert_eq!(recovery_draft(&state, channel), "second pending draft");
	state.drafts.insert(channel, "new unsent edit".into());
	assert_eq!(recovery_draft(&state, channel), "new unsent edit");
	assert!(!changes_active_history(
		&state,
		&Event::Message(test_support::message(1001, model::Id(999)))
	));
	assert!(!changes_active_history(
		&state,
		&Event::History {
			channel,
			request: state.request.wrapping_sub(1),
			older: false,
			messages: vec![]
		}
	));
	assert!(changes_active_history(
		&state,
		&Event::DeleteBulk {
			channel,
			ids: vec![model::Id(1000)]
		}
	));
}
