#[test]
#[ignore = "manual release timing; run with --release --ignored --nocapture"]
fn guild_lookup_benchmark() {
	let state = State {
		guilds: (1..=1_000)
			.map(|id| Guild {
				default_message_notifications: None,
				stickers: None,
				id: Id(id),
				name: "Synthetic".into(),
				icon: None,
				emojis: None,
			})
			.collect(),
		..State::default()
	};
	for run in 0..6 {
		let start = std::time::Instant::now();
		for _ in 0..10_000 {
			assert!(std::hint::black_box(state.guild(std::hint::black_box(Id(500)))).is_some());
			assert!(std::hint::black_box(state.guild(std::hint::black_box(Id(1_001)))).is_none());
		}
		println!("guild lookup run {run} (0 = warmup): {:?}", start.elapsed());
	}
}

pub(crate) fn grant_permissions(state: &mut State) {
	let Some(user) = &state.user else {
		return;
	};
	state
		.permissions
		.replace(model::permissions::Snapshot {
			guilds: state
				.guilds
				.iter()
				.map(|guild| model::permissions::Guild {
					id: guild.id,
					owner: Some(user.id),
					roles: Some(vec![]),
					member: None,
				})
				.collect(),
			channels: state
				.channels
				.iter()
				.filter_map(|channel| {
					channel.guild.map(|guild| model::permissions::Channel {
						id: channel.id,
						guild,
						overwrites: Some(vec![]),
					})
				})
				.collect(),
		})
		.unwrap();
}
#[test]
fn rejected_sends_do_not_invalidate_a_healthy_conversation() {
	let mut state = State {
		channels: vec![Channel {
			id: Id(1),
			guild: None,
			parent_id: None,
			kind: 1,
			name: "Synthetic DM".into(),
			position: 0,
			recipients: vec![],
			last_message: None,
			icon: None,
			member_list_id: None,
			tags: None,
			message_count: None,
		}],
		selected: Some(Id(1)),
		auth: auth::AuthState::Authenticated,
		freshness: Freshness::Fresh,
		gateway_connected: true,
		..State::default()
	};
	let command = state.prepare_send_with_attachment(Some("a.txt")).unwrap();
	let Command::Send { nonce, .. } = &command else {
		panic!()
	};
	let nonce = nonce.clone();
	state.selected = Some(Id(2));
	state.command_rejected(command);
	assert_eq!(state.pending[0].delivery, Delivery::Rejected);
	assert_eq!(state.freshness, Freshness::Fresh);
	apply(
		&mut state,
		Event::SendResult {
			nonce: nonce.clone(),
			result: Err(auth::Failure::ProtocolAt(
				"Upload cancelled; no message was sent",
			)),
		},
	);
	assert_eq!(state.freshness, Freshness::Fresh);
	assert!(state.gateway_connected);
	apply(
		&mut state,
		Event::SendResult {
			nonce,
			result: Err(auth::Failure::Expired),
		},
	);
	assert_eq!(state.auth, auth::AuthState::Expired);
	assert_eq!(state.freshness, Freshness::Stale);
	assert!(!state.gateway_connected);
}
#[test]
fn attachment_only_sends_are_bounded_and_keep_existing_confirmation() {
	let mut state = State {
		channels: vec![Channel {
			id: Id(1),
			guild: None,
			parent_id: None,
			kind: 1,
			name: "Synthetic DM".into(),
			position: 0,
			recipients: vec![],
			last_message: None,
			icon: None,
			member_list_id: None,
			tags: None,
			message_count: None,
		}],
		selected: Some(Id(1)),
		auth: auth::AuthState::Authenticated,
		freshness: Freshness::Fresh,
		gateway_connected: true,
		..State::default()
	};
	assert!(state.prepare_send().is_none());
	state.drafts.insert(Id(1), "@silent".into());
	state.reply = Some(Reply::to(Id(7)));
	assert!(state.prepare_send().is_none());
	assert_eq!(state.drafts[&Id(1)], "@silent");
	assert!(state.pending.is_empty() && state.reply.is_some());
	let full = format!("@silent {}", "é".repeat(MAX_CONTENT));
	state.drafts.insert(Id(1), full.clone());
	assert!(matches!(state.prepare_send(), Some(Command::Send { content, .. }) if content == full));
	assert_eq!(state.pending[0].content, full);
	state.pending.clear();
	state
		.drafts
		.insert(Id(1), format!("@silent {}", "x".repeat(MAX_CONTENT + 1)));
	assert!(state.prepare_send().is_none());
	assert!(!state.drafts[&Id(1)].is_empty() && state.pending.is_empty());
	state.drafts.clear();
	for invalid in [
		"",
		" ",
		".",
		"..",
		"../secret.txt",
		"C:\\secret.txt",
		"a\nb",
	] {
		assert!(state.prepare_send_with_attachment(Some(invalid)).is_none());
	}
	assert!(
		state
			.prepare_send_with_attachment(Some(&"é".repeat(129)))
			.is_none()
	);
	assert!(
		state
			.prepare_send_with_attachments(&["a.txt"; MAX_ATTACHMENTS + 1])
			.is_none()
	);
	assert!(
		state
			.prepare_send_with_attachments(&["a.txt", "../b.txt"])
			.is_none()
	);
	assert!(state.pending.is_empty());
	let batch = state
		.prepare_send_with_attachments(&["a.png", "b.png", "c.pdf"])
		.unwrap();
	assert_eq!(state.pending[0].attachments, ["a.png", "b.png", "c.pdf"]);
	state.command_rejected(batch);
	state.pending.clear();
	state.reply = Some(Reply::to(Id(4)));
	let Command::Send {
		content,
		nonce,
		reply,
		..
	} = state
		.prepare_send_with_attachment(Some("résumé.txt"))
		.unwrap()
	else {
		panic!()
	};
	assert!(content.is_empty());
	assert_eq!(reply, Some(Reply::to(Id(4))));
	assert_eq!(state.pending[0].attachments, ["résumé.txt"]);
	assert!(state.draft_bytes() >= "résumé.txt".len() + nonce.len() + size_of::<Pending>());
	apply(
		&mut state,
		Event::SendResult {
			nonce: nonce.clone(),
			result: Err(auth::Failure::Ambiguous),
		},
	);
	assert_eq!(state.pending[0].delivery, Delivery::Ambiguous);
	let mut confirmed = message(10);
	confirmed.nonce = Some(nonce.clone());
	apply(
		&mut state,
		Event::SendResult {
			nonce,
			result: Ok(confirmed),
		},
	);
	assert!(state.pending.is_empty());
	state.freshness = Freshness::Fresh;
	state.drafts.insert(
		Id(2),
		"x".repeat(MAX_DRAFT_BYTES - size_of::<Pending>() - 32),
	);
	assert!(state.prepare_send_with_attachment(Some("a.txt")).is_none());
	state.logout();
	assert!(!state.has_unsent());
}
use super::*;

#[test]
fn server_selection_restores_viewed_channels_and_revalidates_access() {
	{
		use model::permissions as p;
		let mut state = State {
			user: Some(message(1).author),
			guilds: (1..=2)
				.map(|id| Guild {
					default_message_notifications: None,
					stickers: None,
					id: Id(id),
					name: "Synthetic".into(),
					icon: None,
					emojis: None,
				})
				.collect(),
			channels: [(10, 1, 0), (11, 1, 0), (12, 1, 2), (20, 2, 0), (30, 0, 1)]
				.into_iter()
				.map(|(id, guild, kind)| Channel {
					id: Id(id),
					guild: (guild != 0).then_some(Id(guild)),
					kind,
					name: "Synthetic".into(),
					position: id as i32,
					parent_id: None,
					recipients: vec![],
					last_message: None,
					icon: None,
					member_list_id: None,
					tags: None,
					message_count: None,
				})
				.collect(),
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
				channels: state
					.channels
					.iter()
					.filter_map(|c| {
						c.guild.map(|guild| p::Channel {
							id: c.id,
							guild,
							overwrites: Some(vec![]),
						})
					})
					.collect(),
			})
			.unwrap();
		assert!(matches!(
			state.select_guild(Id(1)),
			Some(Command::History {
				channel: Id(10),
				..
			})
		));
		// A joined server opens once delivered; choosing another server cancels that.
		state.invite_join.navigate = Some((std::time::Instant::now(), Id(2)));
		assert!(state.navigate_after_join().is_some());
		assert_eq!(
			state
				.selected
				.and_then(|id| state.channel(id))
				.and_then(|c| c.guild),
			Some(Id(2))
		);
		assert!(state.navigate_after_join().is_none());
		state.invite_join.navigate = Some((std::time::Instant::now(), Id(2)));
		state.select(Id(11));
		assert!(state.navigate_after_join().is_none());
		assert_eq!(state.selected, Some(Id(11)));
		state.select(Id(20));
		assert!(matches!(
			state.select_guild(Id(1)),
			Some(Command::History {
				channel: Id(11),
				..
			})
		));
		state.drafts.insert(Id(11), "Unsent draft".into());
		let request = state.request;
		assert!(state.select_guild(Id(1)).is_none());
		assert_eq!(state.request, request);
		assert_eq!(state.drafts[&Id(11)], "Unsent draft");
		state.select(Id(30));
		assert_eq!(
			state.last_viewed_channels.len(),
			2,
			"DMs are not server history"
		);
		assert!(matches!(
			state.select_guild(Id(1)),
			Some(Command::History {
				channel: Id(11),
				..
			})
		));
		state.select(Id(20));
		state
			.permissions
			.channels
			.get_mut(&Id(11))
			.unwrap()
			.overwrites = Some(vec![p::Overwrite {
			id: Id(1),
			kind: 0,
			allow: 0,
			deny: p::VIEW_CHANNEL,
		}]);
		state.permissions.clear_cache();
		assert!(matches!(
			state.select_guild(Id(1)),
			Some(Command::History {
				channel: Id(10),
				..
			})
		));
		state.select(Id(20));
		state.channels.retain(|c| c.id != Id(10));
		state.invalidate_navigation();
		assert!(matches!(
			state.select_guild(Id(1)),
			Some(Command::History {
				channel: Id(12),
				..
			})
		));
		assert!(state.voice.active.is_none());
		assert_eq!(
			state.selected,
			Some(Id(12)),
			"voice is only viewed, never joined"
		);
		state.select(Id(20));
		assert!(matches!(
			state.select_guild(Id(1)),
			Some(Command::History {
				channel: Id(12),
				..
			})
		));
		assert!(state.voice.active.is_none());
		assert_eq!(
			state.selected,
			Some(Id(12)),
			"remember a viewed voice channel too"
		);
		state.select(Id(20));
		state.permissions.guilds.remove(&Id(1));
		state.permissions.clear_cache();
		assert!(state.select_guild(Id(1)).is_none());
		assert_eq!(
			state.selected,
			Some(Id(20)),
			"no accessible channel leaves the conversation intact"
		);
		state.last_viewed_channels = (100..100 + MAX_VIEWED_SERVERS as u64)
			.map(|id| (Id(id), Id(id)))
			.collect();
		state.remember_channel(Id(20));
		assert_eq!(state.last_viewed_channels.len(), MAX_VIEWED_SERVERS);
		assert!(state.last_viewed_channels.capacity() * size_of::<(Id, Id)>() <= 16 * 1024);
		assert!(
			!state
				.last_viewed_channels
				.iter()
				.any(|(id, _)| *id == Id(100))
		);
		state.logout();
		assert!(state.last_viewed_channels.is_empty());
	}
	{
		let guild = |id| Guild {
			default_message_notifications: None,
			stickers: None,
			id: Id(id),
			name: "Synthetic".into(),
			icon: None,
			emojis: None,
		};
		let mut state = State {
			guilds: vec![guild(1)],
			..State::default()
		};
		assert!(state.guild(Id(2)).is_none());
		{
			// A cached miss must not rebuild (and mutably borrow) the index.
			let _index = state.navigation_index.guilds.borrow();
			for _ in 0..3 {
				assert!(state.guild(Id(2)).is_none());
				assert_eq!(state.guild(Id(1)).unwrap().id, Id(1));
			}
		}
		apply(&mut state, Event::GuildJoined(guild(2)));
		assert_eq!(state.guild(Id(2)).unwrap().id, Id(2));
		assert_eq!(state.guild(Id(1)).unwrap().id, Id(1));
		state.guilds.swap(0, 1);
		assert_eq!(state.guild(Id(2)).unwrap().id, Id(2));
		state.guilds[0] = guild(3);
		state.invalidate_navigation();
		assert!(state.guild(Id(1)).is_none());
		assert_eq!(state.guild(Id(3)).unwrap().id, Id(3));
		state.guilds.retain(|guild| guild.id != Id(3));
		assert!(state.guild(Id(3)).is_none());
		assert_eq!(state.guild(Id(2)).unwrap().id, Id(2));
	}
	{
		let channel = Channel {
			id: Id(1),
			guild: Some(Id(10)),
			parent_id: None,
			kind: 0,
			name: "Original".into(),
			position: 7,
			recipients: vec![],
			last_message: Some(Id(80)),
			icon: None,
			member_list_id: Some("known-list".into()),
			tags: None,
			message_count: None,
		};
		let mut state = State {
			user: Some(message(1).author),
			channels: vec![channel.clone()],
			guilds: vec![Guild {
				default_message_notifications: None,
				stickers: None,
				id: Id(10),
				name: "Synthetic".into(),
				icon: None,
				emojis: None,
			}],
			selected: Some(Id(1)),
			auth: auth::AuthState::Authenticated,
			gateway_connected: true,
			freshness: Freshness::Fresh,
			..State::default()
		};
		grant_permissions(&mut state);
		let candidate = Channel {
			name: "Restored".into(),
			position: 0,
			last_message: None,
			icon: None,
			member_list_id: None,
			tags: None,
			message_count: None,
			..channel.clone()
		};
		apply(&mut state, Event::ChannelRestored(candidate.clone()));
		assert!(
			state.channels[0] == channel,
			"A candidate cannot replace a known channel's absent fields"
		);
		apply(
			&mut state,
			Event::ChannelChanged(ChannelPatch {
				icon: model::Patch::Absent,
				id: Id(1),
				name: Patch::Value("Renamed".into()),
				last_message: Patch::Absent,
				parent_id: Patch::Absent,
				position: Patch::Absent,
				kind: Patch::Absent,
				message_count: Patch::Absent,
				tags: Patch::Absent,
			}),
		);
		assert_eq!(state.channels[0].name, "Renamed");
		assert_eq!(state.channels[0].last_message, Some(Id(80)));
		assert_eq!(
			state.channels[0].member_list_id.as_deref(),
			Some("known-list")
		);
		state.drafts.insert(Id(1), "Preserved draft".into());
		state.history(None);
		let old_request = state.request;
		apply(&mut state, Event::Unavailable(Id(1)));
		for invalid in [
			Channel {
				guild: None,
				..candidate.clone()
			},
			Channel {
				guild: Some(Id(99)),
				..candidate.clone()
			},
			Channel {
				guild: Some(Id(0)),
				..candidate.clone()
			},
			Channel {
				id: Id(0),
				..candidate.clone()
			},
			Channel {
				kind: 1,
				..candidate.clone()
			},
			Channel {
				kind: 10,
				..candidate.clone()
			},
			Channel {
				kind: 11,
				..candidate.clone()
			},
			Channel {
				kind: 12,
				..candidate.clone()
			},
			Channel {
				kind: 255,
				..candidate.clone()
			},
		] {
			apply(&mut state, Event::ChannelRestored(invalid));
			assert!(state.channels.is_empty());
		}
		apply(&mut state, Event::ChannelRestored(candidate.clone()));
		assert!(state.channels[0] == candidate);
		assert_eq!(state.freshness, Freshness::Unavailable);
		assert!(!state.history_pending);
		apply(
			&mut state,
			Event::History {
				channel: Id(1),
				request: old_request,
				older: false,
				messages: vec![message(99)],
			},
		);
		assert!(state.timeline.is_empty());
		assert_eq!(state.drafts[&Id(1)], "Preserved draft");
		assert!(matches!(state.select(Id(1)), Some(Command::History { .. })));
		let request = state.request;
		apply(
			&mut state,
			Event::History {
				channel: Id(1),
				request,
				older: false,
				messages: vec![message(100)],
			},
		);
		assert_eq!(state.freshness, Freshness::Fresh);
		assert!(state.timeline.get(Id(100)).is_some());
	}
}

#[test]
fn reaction_readback_coalesces_races_and_never_replays_uncertain_writes() {
	use reactions::{Command as R, Event as E};
	let channel = Id(1);
	let id = Id(10);
	let emoji = ReactionEmoji {
		id: None,
		name: Some("👍".into()),
	};
	let values = vec![Reaction {
		emoji: emoji.clone(),
		count: 3,
		me: true,
		me_burst: false,
	}];
	let mut state = State {
		selected: Some(channel),
		channels: vec![Channel {
			id: channel,
			guild: None,
			parent_id: None,
			kind: 1,
			name: "Synthetic reaction conversation".into(),
			position: 0,
			recipients: vec![],
			last_message: None,
			icon: None,
			member_list_id: None,
			tags: None,
			message_count: None,
		}],
		gateway_connected: true,
		auth: auth::AuthState::Authenticated,
		freshness: Freshness::Fresh,
		..State::default()
	};
	state.timeline.insert(message(10), false, false).unwrap();
	let Command::Reactions(R::Set { request, add, .. }) =
		state.prepare_reaction(id, emoji.clone()).unwrap()
	else {
		panic!()
	};
	assert!(add);
	assert!(state.prepare_reaction(id, emoji.clone()).is_none());
	apply(
		&mut state,
		Event::Reactions(E::Written {
			channel,
			message: id,
			request,
			result: Err(auth::Failure::Ambiguous),
		}),
	);
	assert!(state.reactions.writing.is_none());
	let Command::Reactions(R::Read { request, .. }) = state.next_reaction_read().unwrap() else {
		panic!()
	};
	for _ in 0..100 {
		apply(
			&mut state,
			Event::Reactions(E::Changed {
				channel,
				message: id,
			}),
		);
	}
	assert!(state.next_reaction_read().is_none());
	apply(
		&mut state,
		Event::Reactions(E::Read {
			channel,
			message: id,
			request,
			result: Ok(values.clone()),
		}),
	);
	assert!(state.timeline.get(id).unwrap().reactions.is_none());
	let Command::Reactions(R::Read { request, .. }) = state.next_reaction_read().unwrap() else {
		panic!()
	};
	apply(
		&mut state,
		Event::Reactions(E::Read {
			channel,
			message: id,
			request,
			result: Ok(values.clone()),
		}),
	);
	assert_eq!(
		state.timeline.get(id).unwrap().reactions,
		Some(values.clone())
	);
	assert!(state.next_reaction_read().is_none());
	let command = state.prepare_reaction(id, emoji.clone()).unwrap();
	assert!(matches!(
		&command,
		Command::Reactions(R::Set { add: false, .. })
	));
	state.command_rejected(command);
	assert!(state.reactions.writing.is_none());
	assert_eq!(state.freshness, Freshness::Fresh);
	// Successful reaction removal/readback changes only reactions, not chat access.
	let original_content = state.timeline.get(id).unwrap().content.clone();
	let Command::Reactions(R::Set {
		request,
		add: false,
		..
	}) = state.prepare_reaction(id, emoji.clone()).unwrap()
	else {
		panic!()
	};
	apply(
		&mut state,
		Event::Reactions(E::Written {
			channel,
			message: id,
			request,
			result: Ok(()),
		}),
	);
	assert_eq!(state.timeline.get(id).unwrap().content, original_content);
	let Command::Reactions(R::Read { request, .. }) = state.next_reaction_read().unwrap() else {
		panic!()
	};
	apply(
		&mut state,
		Event::Reactions(E::Read {
			channel,
			message: id,
			request,
			result: Ok(vec![]),
		}),
	);
	assert_eq!(state.timeline.get(id).unwrap().content, original_content);
	assert_eq!(state.timeline.get(id).unwrap().reactions, Some(vec![]));
	assert_eq!(state.freshness, Freshness::Fresh);
	assert!(state.next_reaction_read().is_none());
	// Reaction events during history loading cannot be overwritten by that page.
	let _ = state.history(None);
	apply(
		&mut state,
		Event::Reactions(E::Changed {
			channel,
			message: Id(11),
		}),
	);
	let history_request = state.request;
	apply(
		&mut state,
		Event::History {
			channel,
			request: history_request,
			older: false,
			messages: vec![message(11)],
		},
	);
	assert!(state.timeline.get(Id(11)).unwrap().reactions.is_none());
	let Command::Reactions(R::Read {
		message: id,
		request,
		..
	}) = state.next_reaction_read().unwrap()
	else {
		panic!()
	};
	// Deletion wins over an in-flight reaction response.
	apply(&mut state, Event::Delete { channel, id });
	apply(
		&mut state,
		Event::Reactions(E::Read {
			channel,
			message: id,
			request,
			result: Ok(values.clone()),
		}),
	);
	assert!(state.timeline.get(id).is_none());
	// Rate limits leave an explicit retry, never an automatic loop.
	state.timeline.insert(message(12), false, false).unwrap();
	state.refresh_reactions(Id(12));
	let Command::Reactions(R::Read {
		message: id,
		request,
		..
	}) = state.next_reaction_read().unwrap()
	else {
		panic!()
	};
	apply(
		&mut state,
		Event::Reactions(E::Read {
			channel,
			message: id,
			request,
			result: Err(auth::Failure::RateLimited),
		}),
	);
	assert!(state.next_reaction_read().is_none());
	state.refresh_reactions(id);
	let Command::Reactions(R::Read { request, .. }) = state.next_reaction_read().unwrap() else {
		panic!()
	};
	state.reactions.reset(); // navigation/disconnect cancels this request
	apply(
		&mut state,
		Event::Reactions(E::Read {
			channel,
			message: id,
			request,
			result: Ok(values),
		}),
	);
	assert!(state.timeline.get(id).unwrap().reactions.is_none());
	state.refresh_reactions(id);
	let Command::Reactions(R::Read { request, .. }) = state.next_reaction_read().unwrap() else {
		panic!()
	};
	apply(
		&mut state,
		Event::Reactions(E::Read {
			channel,
			message: id,
			request,
			result: Err(auth::Failure::Forbidden),
		}),
	);
	assert!(state.timeline.is_empty());
	assert_eq!(state.freshness, Freshness::Unavailable);
	state.logout();
	assert!(state.next_reaction_read().is_none());
}

#[test]
fn guild_emoji_updates_replace_catalog_and_reject_stale_or_oversized_data() {
	{
		let emoji = CustomEmoji {
			id: Id(4),
			name: "wave".into(),
			animated: false,
			available: true,
			managed: false,
			roles: Some(vec![]),
		};
		let mut state = State {
			guilds: vec![Guild {
				default_message_notifications: None,
				stickers: None,
				id: Id(2),
				name: "Synthetic".into(),
				icon: None,
				emojis: None,
			}],
			..State::default()
		};
		let event = Event::GuildEmojis {
			guild: Id(2),
			emojis: vec![emoji.clone()],
		};
		assert!(event.bytes() >= size_of::<Event>() + custom_emoji_bytes(&vec![emoji.clone()]));
		apply(&mut state, event);
		assert_eq!(
			state.guilds[0].emojis.as_ref().unwrap()[0].markup(),
			"<:wave:4>"
		);
		state.apply(Envelope {
			generation: state.generation + 1,
			event: Event::GuildEmojis {
				guild: Id(2),
				emojis: vec![],
			},
		});
		assert_eq!(state.guilds[0].emojis.as_ref().unwrap().len(), 1);
		apply(
			&mut state,
			Event::GuildEmojis {
				guild: Id(2),
				emojis: vec![],
			},
		);
		assert!(state.guilds[0].emojis.as_ref().unwrap().is_empty());
		let mut huge = emoji.clone();
		huge.name = String::with_capacity(MAX_GUILD_EMOJI_BYTES);
		huge.name.push_str("wave");
		apply(
			&mut state,
			Event::GuildEmojis {
				guild: Id(2),
				emojis: vec![huge],
			},
		);
		assert!(state.guilds[0].emojis.is_none());
		apply(
			&mut state,
			Event::GuildEmojis {
				guild: Id(2),
				emojis: vec![emoji; MAX_GUILD_EMOJIS + 1],
			},
		);
		assert!(state.guilds[0].emojis.is_none());
		state.logout();
		assert!(state.guilds.is_empty());
	}
	{
		let emoji = CustomEmoji {
			id: Id(4),
			name: "wave".into(),
			animated: false,
			available: true,
			managed: false,
			roles: Some(vec![]),
		};
		let mut state = State::default();
		let mut guilds: Vec<_> = (1..=700)
			.map(|id| Guild {
				default_message_notifications: None,
				stickers: None,
				id: Id(id),
				name: "Synthetic".into(),
				icon: None,
				emojis: Some(vec![emoji.clone()]),
			})
			.collect();
		for guild in &mut guilds {
			let name = &mut guild.emojis.as_mut().unwrap()[0].name;
			name.reserve(192 * 1024);
		}
		assert!(
			guilds
				.iter()
				.all(|g| valid_custom_emojis(g.emojis.as_ref().unwrap()))
		);
		apply(
			&mut state,
			Event::Ready {
				permissions: model::permissions::Snapshot::default(),
				user: User {
					primary_guild: None,
					id: Id(1),
					name: "Synthetic".into(),
					avatar: None,
					webhook: false,
					kind: Default::default(),
					discriminator: 0,
				},
				guilds,
				channels: vec![],
			},
		);
		assert!(state.guilds.is_empty());
		assert!(matches!(state.auth, auth::AuthState::Failed));
	}
}

#[test]
fn guild_identity_patches_preserve_omitted_fields_and_change_icon_keys() {
	let mut state = State {
		guilds: vec![Guild {
			default_message_notifications: None,
			stickers: None,
			emojis: None,
			id: Id(2),
			name: "Synthetic server".into(),
			icon: Some("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".into()),
		}],
		..State::default()
	};
	let key = state.guilds[0].icon_key();
	apply(
		&mut state,
		Event::GuildChanged(GuildPatch {
			default_message_notifications: model::Patch::Absent,
			id: Id(2),
			name: Patch::Value("Renamed".into()),
			icon: Patch::Absent,
		}),
	);
	assert_eq!(state.guilds[0].name, "Renamed");
	assert_eq!(state.guilds[0].icon_key(), key);
	apply(
		&mut state,
		Event::GuildChanged(GuildPatch {
			default_message_notifications: model::Patch::Absent,
			id: Id(2),
			name: Patch::Absent,
			icon: Patch::Value("bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb".into()),
		}),
	);
	assert_ne!(state.guilds[0].icon_key(), key);
	assert_eq!(state.guilds[0].name, "Renamed");
	apply(
		&mut state,
		Event::GuildChanged(GuildPatch {
			default_message_notifications: model::Patch::Absent,
			id: Id(2),
			name: Patch::Absent,
			icon: Patch::Null,
		}),
	);
	assert!(state.guilds[0].icon_key().is_none());
	apply(
		&mut state,
		Event::GuildChanged(GuildPatch {
			default_message_notifications: model::Patch::Absent,
			id: Id(2),
			name: Patch::Value("x".repeat(1024)),
			icon: Patch::Value("../../invalid".into()),
		}),
	);
	assert_eq!(state.guilds[0].name.len(), 128);
	assert!(state.guilds[0].icon.is_none());
	apply(
		&mut state,
		Event::GuildChanged(GuildPatch {
			default_message_notifications: model::Patch::Absent,
			id: Id(3),
			name: Patch::Value("Unknown".into()),
			icon: Patch::Absent,
		}),
	);
	assert_eq!(state.guilds.len(), 1);
	state.apply(Envelope {
		generation: state.generation + 1,
		event: Event::GuildChanged(GuildPatch {
			default_message_notifications: model::Patch::Absent,
			id: Id(2),
			name: Patch::Value("Late event".into()),
			icon: Patch::Absent,
		}),
	});
	assert_eq!(state.guilds[0].name.len(), 128);
}

#[test]
fn channel_mutations_preserve_partial_metadata_and_remove_deleted_categories() {
	{
		let mut state = State {
			user: Some(message(1).author),
			guilds: vec![Guild {
				default_message_notifications: None,
				stickers: None,
				id: Id(1),
				name: "Synthetic".into(),
				icon: None,
				emojis: None,
			}],
			..State::default()
		};
		let channel = Channel {
			last_message: None,
			id: Id(2),
			guild: Some(Id(1)),
			parent_id: Some(Id(3)),
			position: 7,
			name: "Synthetic channel".into(),
			kind: 0,
			recipients: vec![],
			icon: None,
			member_list_id: None,
			tags: None,
			message_count: None,
		};
		apply(&mut state, Event::ChannelCreated(channel.clone()));
		apply(&mut state, Event::ChannelCreated(channel));
		assert_eq!(state.channels.len(), 1);
		apply(
			&mut state,
			Event::ChannelChanged(ChannelPatch {
				icon: model::Patch::Absent,
				last_message: model::Patch::Absent,
				id: Id(2),
				name: Patch::Absent,
				parent_id: Patch::Null,
				position: Patch::Value(0),
				kind: Patch::Absent,
				message_count: Patch::Absent,
				tags: Patch::Absent,
			}),
		);
		assert_eq!(state.channels[0].parent_id, None);
		assert_eq!(state.channels[0].position, 0);
		assert_eq!(state.channels[0].name, "Synthetic channel");
		assert_eq!(state.channels[0].kind, 0);
		grant_permissions(&mut state);
		assert!(state.select(Id(2)).is_some());
		apply(
			&mut state,
			Event::ChannelChanged(ChannelPatch {
				icon: model::Patch::Absent,
				last_message: model::Patch::Absent,
				id: Id(2),
				name: Patch::Absent,
				parent_id: Patch::Absent,
				position: Patch::Absent,
				kind: Patch::Value(4),
				message_count: Patch::Absent,
				tags: Patch::Absent,
			}),
		);
		assert!(state.selected.is_none());
		assert!(!state.history_pending);
		assert!(state.select(Id(2)).is_none());
		apply(&mut state, Event::Unavailable(Id(2)));
		assert!(state.channels.is_empty());
		for id in 1..=MAX_NAV + 1 {
			apply(
				&mut state,
				Event::ChannelCreated(Channel {
					last_message: None,
					id: Id(id as u64),
					guild: None,
					parent_id: None,
					position: 0,
					name: String::new(),
					kind: 4,
					recipients: vec![],
					icon: None,
					member_list_id: None,
					tags: None,
					message_count: None,
				}),
			);
		}
		assert_eq!(state.channels.len() + state.guilds.len(), MAX_NAV);
		assert_eq!(state.status, auth::Failure::Capacity.label());
	}
	{
		let mut state = State {
			user: Some(message(1).author),
			gateway_connected: true,
			auth: auth::AuthState::Authenticated,
			selected: Some(Id(1)),
			channels: vec![Channel {
				id: Id(1),
				guild: None,
				parent_id: None,
				kind: 1,
				position: 0,
				name: "Synthetic DM".into(),
				recipients: vec![],
				last_message: None,
				icon: None,
				member_list_id: None,
				tags: None,
				message_count: None,
			}],
			..State::default()
		};
		state.drafts.insert(Id(1), "unsent draft".into());
		state.history(None);
		let request = state.request;
		apply(
			&mut state,
			Event::History {
				channel: Id(1),
				request,
				older: false,
				messages: (100..150).map(message).collect(),
			},
		);
		let positions = state.timeline.row_ids().collect::<Vec<_>>();
		state.reply = Some(Reply::to(Id(100)));
		apply(
			&mut state,
			Event::Delete {
				channel: Id(2),
				id: Id(100),
			},
		);
		assert_eq!(state.reply_target(), Some(Id(100)));
		assert!(state.timeline.get(Id(100)).is_some());
		apply(
			&mut state,
			Event::Delete {
				channel: Id(1),
				id: Id(100),
			},
		);
		assert_eq!(state.reply, None);
		state.reply = Some(Reply::to(Id(101)));
		let mut ids: Vec<_> = (101..150).map(Id).collect();
		ids.extend([Id(101), Id(999)]); // Duplicate and unknown IDs create no extra rows.
		apply(
			&mut state,
			Event::DeleteBulk {
				channel: Id(1),
				ids,
			},
		);
		assert_eq!(state.reply, None);
		assert_eq!(state.timeline.row_ids().collect::<Vec<_>>(), positions);
		assert!(state.timeline.is_empty());
		assert_eq!(state.timeline.bytes(), 0);
		assert!(state.timeline.get_display(Id(100)).is_none());
		assert!(state.can_load_older());
		assert!(!state.can_edit(Id(1), Id(100)));
		assert!(matches!(
			state.older_history(),
			Some(Command::History {
				before: Some(Id(100)),
				..
			})
		));
		let request = state.request;
		apply(
			&mut state,
			Event::SendResult {
				nonce: "synthetic-late".into(),
				result: Ok(message(100)),
			},
		);
		assert!(state.timeline.get(Id(100)).is_none());
		apply(
			&mut state,
			Event::History {
				channel: Id(1),
				request,
				older: true,
				messages: vec![message(99)],
			},
		);
		assert_eq!(state.timeline.len(), 1);
		assert_eq!(state.timeline.row_count(), 51);
		assert_eq!(state.timeline.row_ids().next(), Some(Id(99)));
		state.history(None);
		let request = state.request;
		apply(
			&mut state,
			Event::Delete {
				channel: Id(1),
				id: Id(99),
			},
		);
		apply(
			&mut state,
			Event::History {
				channel: Id(1),
				request,
				older: false,
				messages: vec![message(99), message(150)],
			},
		);
		assert_eq!(
			state.timeline.row_ids().collect::<Vec<_>>(),
			[Id(99), Id(150)]
		);
		assert!(state.timeline.get(Id(99)).is_none());
		assert!(state.timeline.get_display(Id(99)).is_none());
		assert!(state.timeline.get(Id(150)).is_some());
		state.history(None);
		let request = state.request;
		apply(&mut state, Event::Resync);
		apply(
			&mut state,
			Event::History {
				channel: Id(1),
				request,
				older: false,
				messages: vec![message(99)],
			},
		);
		assert_eq!(state.timeline.row_count(), 0);
		assert_eq!(state.drafts[&Id(1)], "unsent draft");
	}
}

fn apply(state: &mut State, event: Event) {
	state.apply(Envelope {
		generation: state.generation,
		event,
	});
}
pub(super) fn message(id: u64) -> Message {
	Message {
		poll: None,
		sticker_items: Vec::new(),
		reactions: Some(vec![]),
		id: Id(id),
		channel: Id(1),
		author: User {
			primary_guild: None,
			id: Id(2),
			name: "Synthetic".into(),
			avatar: None,
			webhook: false,
			kind: Default::default(),
			discriminator: 0,
		},
		content: "Synthetic history".into(),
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
		components: vec![],
		application_id: None,
		flags: 0,
		ephemeral: false,
		extra_content: Default::default(),
		embeds: vec![],
		attachments: vec![],
		author_nick: None,
		author_roles: vec![],
		mention_roles: vec![],
		mention_everyone: false,
		suppress_notifications: false,
		mentions: Vec::new(),
		embeds_suppressed: false,
	}
}
#[test]
fn members_reject_late_requests_and_permission_invalidations() {
	let user = message(1).author;
	let mut state = State {
		user: Some(user.clone()),
		gateway_connected: true,
		auth: auth::AuthState::Authenticated,
		channels: vec![Channel {
			last_message: None,
			id: Id(1),
			guild: None,
			parent_id: None,
			position: 0,
			name: "DM".into(),
			kind: 1,
			recipients: vec![user.clone()],
			icon: None,
			member_list_id: None,
			tags: None,
			message_count: None,
		}],
		..State::default()
	};
	state.select(Id(1));
	state.request_members();
	assert_eq!(state.members.as_ref().unwrap().slots.len(), 1);
	let previous = state.members.clone().unwrap();
	state.close_members();
	apply(&mut state, Event::Members(previous.clone()));
	assert!(state.members.is_none());
	state.request_members();
	apply(&mut state, Event::PermissionsChanged);
	apply(&mut state, Event::Members(previous));
	assert!(state.members.is_none());
	apply(&mut state, Event::Resumed);
	assert!(state.members.is_none());
	state.request_members();
	apply(
		&mut state,
		Event::RecipientAdded {
			channel: Id(1),
			user: User {
				primary_guild: None,
				id: Id(3),
				name: "Other".into(),
				avatar: None,
				webhook: false,
				kind: Default::default(),
				discriminator: 0,
			},
		},
	);
	assert_eq!(state.members.as_ref().unwrap().slots.len(), 2);
	apply(
		&mut state,
		Event::RecipientRemoved {
			channel: Id(1),
			user: Id(3),
		},
	);
	assert_eq!(state.members.as_ref().unwrap().slots.len(), 1);
	let user = state.members.as_ref().unwrap().slots[0]
		.as_ref()
		.and_then(|slot| match slot {
			MemberSlot::Person(member) => Some(member.user.clone()),
			MemberSlot::Group(_) => None,
		})
		.unwrap();
	let kept = MemberList {
		guild: Some(Id(10)),
		channel: Id(1),
		request: 7,
		start: 0,
		slots: vec![Some(MemberSlot::Person(Member {
			roles: vec![],
			user: user.clone(),
			nick: Some("Kept".into()),
			status: None,
			custom_status: None,
			activities: vec![],
			clients: model::ClientPlatforms::default(),
		}))],
		total: 250,
		lazy: true,
		freshness: Freshness::Fresh,
		groups: vec![],
		ranges: vec![[0, 99]],
	};
	state.members = Some(kept.clone());
	state.member_chunks.merge(&kept);
	let holes = MemberList {
		start: 100,
		slots: vec![None; 100],
		ranges: vec![[100, 199]],
		freshness: Freshness::Loading,
		..kept.clone()
	};
	apply(&mut state, Event::Members(holes));
	match state.member_slot(0) {
		Some(MemberSlot::Person(member)) => assert_eq!(member.nick.as_deref(), Some("Kept")),
		_ => panic!("loading snapshot keeps the scrolled-away chunk"),
	}
	assert_eq!(state.members.as_ref().unwrap().ranges, vec![[0, 99]]);
	let mut later_slots = vec![None; 100];
	later_slots[0] = Some(MemberSlot::Person(Member {
		roles: vec![],
		user: user.clone(),
		nick: Some("Later".into()),
		status: None,
		custom_status: None,
		activities: vec![],
		clients: model::ClientPlatforms::default(),
	}));
	apply(
		&mut state,
		Event::Members(MemberList {
			start: 100,
			slots: later_slots,
			ranges: vec![[100, 199]],
			freshness: Freshness::Fresh,
			..kept.clone()
		}),
	);
	match state.member_slot(100) {
		Some(MemberSlot::Person(member)) => assert_eq!(member.nick.as_deref(), Some("Later")),
		_ => panic!("a snapshot for a left range stays in the cache"),
	}
	assert_eq!(state.members.as_ref().unwrap().ranges, vec![[0, 99]]);
	apply(
		&mut state,
		Event::Members(MemberList {
			start: 0,
			slots: vec![None; 100],
			ranges: vec![[0, 99]],
			freshness: Freshness::Loading,
			..kept
		}),
	);
	match state.member_slot(0) {
		Some(MemberSlot::Person(member)) => assert_eq!(member.nick.as_deref(), Some("Kept")),
		_ => panic!("a loading snapshot for the open range keeps the cached row"),
	}
}

#[test]
fn voice_navigation_survives_ready_but_revocation_ends_the_call_before_restoration() {
	let channel = Channel {
		id: Id(1),
		guild: Some(Id(10)),
		parent_id: None,
		kind: 2,
		name: "Synthetic voice".into(),
		position: 0,
		recipients: vec![],
		last_message: None,
		icon: None,
		member_list_id: None,
		tags: None,
		message_count: None,
	};
	let guild = Guild {
		default_message_notifications: None,
		stickers: None,
		id: Id(10),
		name: "Synthetic".into(),
		icon: None,
		emojis: None,
	};
	let user = message(1).author;
	let mut state = State {
		user: Some(user.clone()),
		channels: vec![channel.clone()],
		guilds: vec![guild.clone()],
		selected: Some(Id(1)),
		auth: auth::AuthState::Authenticated,
		gateway_connected: true,
		..State::default()
	};
	grant_permissions(&mut state);
	assert!(state.start_call(Id(1), false).is_some());
	let permissions = model::permissions::Snapshot {
		guilds: state.permissions.guilds.values().cloned().collect(),
		channels: state.permissions.channels.values().cloned().collect(),
	};
	apply(
		&mut state,
		Event::Ready {
			permissions,
			user,
			guilds: vec![guild],
			channels: vec![channel.clone()],
		},
	);
	assert_eq!(
		state.selected,
		Some(Id(1)),
		"A visible guild voice selection survives READY"
	);
	assert!(!state.history_pending);
	state.voice.roster.push(voice::RosterEntry {
		guild: Id(10),
		channel: Id(1),
		member: None,
		participant: voice::Participant {
			user: Id(2),
			muted: false,
			deafened: false,
			server_muted: false,
			server_deafened: false,
			video: false,
			streaming: false,
		},
	});
	apply(&mut state, Event::Unavailable(Id(1)));
	assert!(state.voice.active.is_none());
	assert!(state.voice.roster.is_empty());
	assert!(!state.can_call(Id(1)));
	assert!(matches!(state.history(None), Command::CancelSearch));
	apply(&mut state, Event::ChannelRestored(channel));
	assert!(
		state.voice.active.is_none(),
		"Restoring metadata never rejoins a call"
	);
	assert!(state.can_call(Id(1)));
	assert!(
		matches!(
			state.select(Id(1)),
			Some(Command::History { channel: Id(1), .. })
		),
		"Voice navigation requests its channel chat history"
	);
	assert_eq!(state.selected, Some(Id(1)));
	assert!(state.history_pending);
	assert!(state.start_call(Id(1), false).is_some());
}

#[test]
fn ready_replacement_and_removed_reload_cannot_restore_unavailable_history() {
	{
		let channel = |kind| Channel {
			id: Id(1),
			guild: None,
			parent_id: None,
			kind,
			name: "Synthetic".into(),
			position: 0,
			recipients: vec![],
			last_message: None,
			icon: None,
			member_list_id: None,
			tags: None,
			message_count: None,
		};
		let user = || User {
			primary_guild: None,
			id: Id(2),
			name: "Synthetic".into(),
			avatar: None,
			webhook: false,
			kind: Default::default(),
			discriminator: 0,
		};
		for replacement in [None, Some(channel(4))] {
			let mut state = State {
				user: Some(user()),
				channels: vec![channel(1)],
				selected: Some(Id(1)),
				auth: auth::AuthState::Authenticated,
				gateway_connected: true,
				freshness: Freshness::Fresh,
				..State::default()
			};
			state.timeline.insert(message(80), true, false).unwrap();
			state.drafts.insert(Id(1), "Preserve this draft".into());
			state.reply = Some(Reply::to(Id(80)));
			assert!(matches!(state.history(None), Command::History { .. }));
			let request = state.request;
			apply(
				&mut state,
				Event::Ready {
					permissions: model::permissions::Snapshot::default(),
					user: user(),
					guilds: vec![],
					channels: replacement.into_iter().collect(),
				},
			);
			assert!(state.selected.is_none());
			assert!(state.timeline.is_empty());
			assert!(state.reply.is_none());
			assert_eq!(state.freshness, Freshness::Unavailable);
			assert!(!state.history_pending);
			assert_ne!(state.request, request);
			assert_eq!(state.drafts[&Id(1)], "Preserve this draft");
			assert!(
				matches!(state.history(None), Command::CancelSearch),
				"Reload cannot schedule HTTP or a cache load for an unavailable channel"
			);
			apply(
				&mut state,
				Event::History {
					channel: Id(1),
					request,
					older: false,
					messages: vec![message(99)],
				},
			);
			apply(&mut state, Event::Message(message(100)));
			assert!(state.timeline.is_empty());
			assert!(!state.history_pending);
			assert_eq!(state.freshness, Freshness::Unavailable);
		}

		let mut state = State {
			user: Some(user()),
			channels: vec![channel(1)],
			selected: Some(Id(1)),
			auth: auth::AuthState::Authenticated,
			gateway_connected: true,
			freshness: Freshness::Fresh,
			..State::default()
		};
		state.timeline.insert(message(80), true, false).unwrap();
		state.history(None);
		let old_request = state.request;
		apply(
			&mut state,
			Event::Ready {
				permissions: model::permissions::Snapshot::default(),
				user: user(),
				guilds: vec![],
				channels: vec![channel(1)],
			},
		);
		assert_eq!(state.selected, Some(Id(1)));
		assert_eq!(state.freshness, Freshness::Stale);
		assert!(!state.history_pending);
		assert_ne!(state.request, old_request);
		apply(
			&mut state,
			Event::History {
				channel: Id(1),
				request: old_request,
				older: false,
				messages: vec![message(99)],
			},
		);
		assert!(state.timeline.get(Id(99)).is_none());
		assert_eq!(state.freshness, Freshness::Stale);
		let Command::History { request, .. } = state.history(None) else {
			panic!()
		};
		apply(
			&mut state,
			Event::History {
				channel: Id(1),
				request,
				older: false,
				messages: vec![message(100)],
			},
		);
		assert_eq!(state.freshness, Freshness::Fresh);
		assert!(state.timeline.get(Id(100)).is_some());
		apply(&mut state, Event::Unavailable(Id(1)));
		assert_eq!(
			state.selected,
			Some(Id(1)),
			"The existing unavailable state may retain its old selection"
		);
		assert!(matches!(state.history(None), Command::CancelSearch));
		assert!(!state.history_pending);
		assert!(state.timeline.is_empty());
		assert_eq!(state.freshness, Freshness::Unavailable);
		assert!(matches!(
			State::default().history(None),
			Command::CancelSearch
		));
	}
	{
		let mut state = State::default();
		apply(
			&mut state,
			Event::Ready {
				permissions: model::permissions::Snapshot::default(),
				user: User {
					primary_guild: None,
					id: Id(2),
					name: "Synthetic".into(),
					avatar: None,
					webhook: false,
					kind: Default::default(),
					discriminator: 0,
				},
				guilds: vec![],
				channels: vec![Channel {
					last_message: None,
					id: Id(1),
					guild: None,
					parent_id: None,
					position: 0,
					name: "Synthetic".into(),
					kind: 1,
					recipients: vec![],
					icon: None,
					member_list_id: None,
					tags: None,
					message_count: None,
				}],
			},
		);
		state.select(Id(1));
		let old_request = state.request;
		apply(&mut state, Event::Disconnected);
		apply(
			&mut state,
			Event::History {
				channel: Id(1),
				request: old_request,
				older: false,
				messages: vec![message(99)],
			},
		);
		assert_eq!(state.freshness, Freshness::Stale);
		assert!(state.timeline.is_empty());
		assert!(!state.can_load_older());

		apply(&mut state, Event::Resumed);
		state.history(None);
		let request = state.request;
		apply(
			&mut state,
			Event::History {
				channel: Id(1),
				request,
				older: false,
				messages: (51..101).map(message).collect(),
			},
		);
		assert_eq!(state.freshness, Freshness::Fresh);
		assert!(state.can_load_older());
		assert!(matches!(
			state.older_history(),
			Some(Command::History {
				before: Some(Id(51)),
				..
			})
		));
		assert!(state.older_history().is_none()); // no duplicate concurrent page
		let request = state.request;
		apply(
			&mut state,
			Event::HistoryFailed {
				channel: Id(1),
				request: old_request,
				failure: auth::Failure::Forbidden,
			},
		);
		assert_eq!(state.freshness, Freshness::Loading);
		apply(
			&mut state,
			Event::History {
				channel: Id(1),
				request,
				older: true,
				messages: vec![message(50)],
			},
		);
		assert_eq!(state.timeline.len(), 51);
		assert!(!state.can_load_older()); // short final page
		apply(
			&mut state,
			Event::DeleteBulk {
				channel: Id(1),
				ids: vec![Id(50), Id(51)],
			},
		);
		assert_eq!(state.timeline.len(), 49);
		assert!(state.timeline.get(Id(50)).is_none());

		state.history(None);
		let request = state.request;
		apply(
			&mut state,
			Event::History {
				channel: Id(1),
				request,
				older: false,
				messages: vec![message(100)],
			},
		);
		assert_eq!(state.timeline.len(), 1); // old records absent from fresh page disappear
		state.history(Some(Id(100)));
		let request = state.request;
		apply(
			&mut state,
			Event::History {
				channel: Id(1),
				request,
				older: true,
				messages: vec![message(100)],
			},
		);
		assert_eq!(state.freshness, Freshness::Stale); // before boundary cannot repeat itself
		state.history(None);
		let request = state.request;
		apply(
			&mut state,
			Event::HistoryFailed {
				channel: Id(1),
				request,
				failure: auth::Failure::Forbidden,
			},
		);
		assert_eq!(state.freshness, Freshness::Unavailable);
		assert!(state.timeline.is_empty());
		apply(&mut state, Event::Message(message(200)));
		assert!(state.timeline.is_empty()); // queued live content cannot undo revocation
	}
}

#[test]
fn the_local_premium_override_raises_every_client_side_limit() {
	let mut state = State::default();
	assert_eq!(state.premium_type, 0);
	assert_eq!(state.content_limit(), MAX_CONTENT);
	assert_eq!(state.upload_limit(), 20 * 1024 * 1024);
	assert!(!state.stickers.external_allowed);

	state.set_local_premium(true);
	assert_eq!(state.effective_premium_type(), NITRO_FULL);
	assert_eq!(state.content_limit(), MAX_PREMIUM_CONTENT);
	assert_eq!(state.upload_limit(), 500 * 1024 * 1024);
	assert!(state.stickers.external_allowed);

	state.set_local_premium(false);
	assert_eq!(state.content_limit(), MAX_CONTENT);
	assert_eq!(state.upload_limit(), 20 * 1024 * 1024);
	assert!(!state.stickers.external_allowed);
}

#[test]
fn a_real_tier_is_kept_separate_from_the_override() {
	// The override is additive, not a rewrite: `premium_type` still reports what Discord said, so
	// the rest of the client is not being told the account holds something it does not.
	let mut state = State {
		premium_type: 2,
		..State::default()
	};
	state.set_local_premium(true);
	assert_eq!(state.premium_type, 2);
	assert_eq!(state.effective_premium_type(), NITRO_FULL);

	state.set_local_premium(false);
	assert_eq!(
		state.premium_type, 2,
		"turning the override off restores the real tier"
	);
	assert_eq!(state.effective_premium_type(), 2);
}
