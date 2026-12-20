use super::*;
#[test]
fn notification_settings_forward_explicit_mention_suppression() {
	let setting = decode::<discord_protocol::notifications::Setting>(br#"{"guild_id":"1","muted":false,"message_notifications":1,"channel_overrides":[{"channel_id":"3","muted":true,"mute_config":{"end_time":"2020-01-01T00:00:00Z"}}],"suppress_everyone":false,"suppress_roles":true}"#).unwrap();
	let Event::NotificationPreferences(client_core::notifications::Event::Settings {
		entries,
		replace,
	}) = notification_settings(vec![setting], false)
	else {
		panic!()
	};
	assert!(!replace);
	assert_eq!(entries.len(), 1);
	assert_eq!(
		(entries[0].suppress_everyone, entries[0].suppress_roles),
		(Some(false), Some(true))
	);
	assert_eq!(entries[0].guild, Some(model::Id(1)));
	assert_eq!(
		entries[0].channel_mute_until,
		vec![(model::Id(3), 1577836800)]
	);
}
#[test]
fn guild_mute_without_channel_overrides_and_full_defaults_are_retained() {
	let setting = decode::<discord_protocol::notifications::Setting>(
		br#"{"guild_id":"1","muted":true,"mute_config":{"end_time":"2020-01-01T00:00:00Z"}}"#,
	)
	.unwrap();
	let client_core::notifications::Event::Settings { entries, .. } =
		notification_preferences(vec![setting], false)
	else {
		panic!()
	};
	assert_eq!(entries[0].muted, Some(true));
	assert_eq!(entries[0].mute_until, Some(1577836800));
	assert_eq!(entries[0].level, Some(3));
	assert_eq!(entries[0].suppress_roles, Some(false));
	assert!(entries[0].channels.is_empty());
}

#[test]
fn full_channel_overrides_default_omissions_but_keep_null_unknown() {
	let setting = decode::<discord_protocol::notifications::Setting>(br#"{"guild_id":"1","message_notifications":1,"channel_overrides":[{"channel_id":"3","message_notifications":0},{"channel_id":"4","muted":null,"message_notifications":0}]}"#).unwrap();
	let client_core::notifications::Event::Settings { entries, .. } =
		notification_preferences(vec![setting], false)
	else {
		panic!()
	};
	assert_eq!(
		entries[0].channels,
		vec![
			(model::Id(3), Some(false), Some(0)),
			(model::Id(4), None, Some(0))
		]
	);
}

use serde_json::{Value, json};
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::{
	WebSocketStream, accept_async,
	tungstenite::protocol::{CloseFrame, frame::coding::CloseCode},
};

pub(super) async fn packet(socket: &mut WebSocketStream<TcpStream>) -> Value {
	let frame = timeout(Duration::from_secs(5), socket.next())
		.await
		.unwrap()
		.unwrap()
		.unwrap();
	let Frame::Text(text) = frame else {
		panic!("expected synthetic JSON frame")
	};
	serde_json::from_str(&text).unwrap()
}
pub(super) async fn send(socket: &mut WebSocketStream<TcpStream>, value: Value) {
	socket
		.send(Frame::Text(value.to_string().into()))
		.await
		.unwrap();
}
pub(super) async fn acknowledge(socket: &mut WebSocketStream<TcpStream>, sequence: u64) {
	send(socket, json!({"op":1,"d":null})).await;
	// A timer heartbeat may already be queued before the preceding dispatch is read.
	for _ in 0..4 {
		let heartbeat = packet(socket).await;
		assert_eq!(heartbeat["op"], 1);
		send(socket, json!({"op":11,"d":null})).await;
		if heartbeat["d"] == sequence {
			return;
		}
	}
	panic!("dispatch sequence was not reflected in heartbeat");
}
pub(super) fn ready(sequence: u64, session: &str) -> Value {
	json!({"op":0,"t":"READY","s":sequence,"d":{
		"user":{"id":"1","username":"synthetic"}, "session_id":session,
		"resume_gateway_url":"wss://gateway.discord.gg/", "guilds":[], "private_channels":[]
	}})
}

#[tokio::test]
async fn late_recovery_preserves_ready_and_resumed_sockets() {
	timeout(Duration::from_secs(10), async {
		let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
		let endpoint = format!("ws://{}/", listener.local_addr().unwrap());
		let reconnect = Notify::new();
		let events = std::sync::Mutex::new(Vec::new());
		let (client_finished, terminal_observed) = tokio::sync::oneshot::channel();
		let server = async {
			let (stream, _) = listener.accept().await.unwrap();
			let mut socket = accept_async(stream).await.unwrap();
			send(
				&mut socket,
				json!({"op":10,"d":{"heartbeat_interval":1000}}),
			)
			.await;
			assert_eq!(packet(&mut socket).await["op"], 2);
			send(&mut socket, ready(41, "synthetic-recovery-session")).await;
			acknowledge(&mut socket, 41).await;
			// The READY callback queues recovery while the UI would still be disconnected.
			// Keep the established socket alive while that notification is consumed.
			assert!(
				timeout(Duration::from_millis(100), listener.accept())
					.await
					.is_err()
			);
			acknowledge(&mut socket, 41).await;
			send(&mut socket, json!({"op":7,"d":null})).await;
			// Disconnected queues another recovery request. It must still skip the >=2s backoff.
			let (stream, _) = timeout(Duration::from_millis(1500), listener.accept())
				.await
				.unwrap()
				.unwrap();
			drop(socket);
			let mut socket = accept_async(stream).await.unwrap();
			send(
				&mut socket,
				json!({"op":10,"d":{"heartbeat_interval":1000}}),
			)
			.await;
			let handshake = packet(&mut socket).await;
			assert_eq!(handshake["op"], 6);
			assert_eq!(handshake["d"]["session_id"], "synthetic-recovery-session");
			assert_eq!(handshake["d"]["seq"], 41);
			send(&mut socket, json!({"op":0,"t":"RESUMED","s":42,"d":{}})).await;
			acknowledge(&mut socket, 42).await;
			// A late send/Refresh pulse after RESUMED must also preserve the healthy socket.
			assert!(
				timeout(Duration::from_millis(100), listener.accept())
					.await
					.is_err()
			);
			acknowledge(&mut socket, 42).await;
			socket
				.send(Frame::Close(Some(CloseFrame {
					code: CloseCode::from(4004),
					reason: "synthetic expiration".into(),
				})))
				.await
				.unwrap();
			// Retain TCP until the terminal close is consumed, even if a heartbeat races it.
			terminal_observed.await.unwrap();
		};
		let client = async {
			let result = run_recoverable(
				Arc::new(
					SessionSecret::from_owner_input("synthetic-owner-session".into()).unwrap(),
				),
				"wss://gateway.discord.gg/".into(),
				watch::channel(None).1,
				mpsc::channel(1).1,
				None,
				Some(&reconnect),
				|event| {
					let label = match event {
						Event::Startup(_) => "ready",
						Event::Disconnected => "disconnected",
						Event::Resumed => "resumed",
						_ => return Ok(()),
					};
					let mut events = events.lock().unwrap();
					assert!(events.len() < 4, "recovery must not cycle a healthy socket");
					events.push(label);
					reconnect.notify_one();
					Ok(())
				},
				Some((&endpoint, &endpoint)),
			)
			.await;
			let _ = client_finished.send(());
			result
		};
		let ((), result) = tokio::join!(server, client);
		assert_eq!(result, Err(Failure::Expired));
		assert_eq!(
			events.into_inner().unwrap(),
			vec!["ready", "disconnected", "resumed"]
		);
	})
	.await
	.unwrap();
}

#[test]
fn reaction_dispatch_preserves_burst_and_falls_back_for_unsafe_details() {
	use client_core::reactions::Event as ReactionEvent;
	let wire = json!({"channel_id":"2","message_id":"3","user_id":"4","emoji":{"id":"5","name":null},"type":1,"burst":true});
	for (name, adding) in [
		("MESSAGE_REACTION_ADD", true),
		("MESSAGE_REACTION_REMOVE", false),
	] {
		let event = reaction_event(name, &serde_json::to_vec(&wire).unwrap(), true).unwrap();
		assert!(matches!(event, ReactionEvent::Delta {
				channel: Id(2), message: Id(3), user: Id(4), emoji, add, burst: true,
			} if add == adding && emoji.id == Some(Id(5)) && emoji.name.is_none()));
	}
	for fields in [
		json!({"type":2}),
		json!({"type":0}),
		json!({"user_id":null}),
		json!({"emoji":{"id":null,"name":"x".repeat(129)}}),
	] {
		let mut value = wire.clone();
		value
			.as_object_mut()
			.unwrap()
			.extend(fields.as_object().unwrap().clone());
		assert!(matches!(
			reaction_event(
				"MESSAGE_REACTION_ADD",
				&serde_json::to_vec(&value).unwrap(),
				true
			)
			.unwrap(),
			ReactionEvent::Changed {
				channel: Id(2),
				message: Id(3)
			}
		));
	}
	for name in [
		"MESSAGE_REACTION_ADD",
		"MESSAGE_REACTION_REMOVE",
		"MESSAGE_REACTION_REMOVE_ALL",
		"MESSAGE_REACTION_REMOVE_EMOJI",
	] {
		assert!(matches!(
			reaction_event(name, &serde_json::to_vec(&wire).unwrap(), false).unwrap(),
			ReactionEvent::Changed {
				channel: Id(2),
				message: Id(3)
			}
		));
	}
	assert!(matches!(
		reaction_event(
			"MESSAGE_REACTION_REMOVE_EMOJI",
			br#"{"channel_id":"2","message_id":"3"}"#,
			true
		)
		.unwrap(),
		ReactionEvent::Changed {
			channel: Id(2),
			message: Id(3)
		}
	));
	assert!(matches!(
		reaction_event(
			"MESSAGE_REACTION_ADD",
			br#"{"channel_id":"0","message_id":"3"}"#,
			true
		),
		Err(Failure::Protocol)
	));
}

#[tokio::test]
async fn outgoing_activity_waits_for_ready_coalesces_clears_and_resumes() {
	{
		timeout(Duration::from_secs(25), async {
	            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
	            let endpoint = format!("ws://{}/", listener.local_addr().unwrap());
	            let game = |name: &str| discord_protocol::rpc::ActivityFields::default().into_activity(Id(42), name.into()).unwrap();
	            let (activity, receiver) = watch::channel(Some(game("osu!")));
				let (own_presence, presence_receiver) = watch::channel(model::OwnPresence {
					status: model::PresenceStatus::DoNotDisturb, custom_status: "Synthetic focus".into(), expires_at_ms: None,
				});
	            let (observations, mut observed) = watch::channel(ActivityObservation::Unconfirmed);
	            let (finished, done) = tokio::sync::oneshot::channel();
	            let server = async {
	                let mut previous = None;
	                for connection in 0..2 {
	                    let (stream, _) = listener.accept().await.unwrap();
	                    let mut socket = accept_async(stream).await.unwrap();
	                    send(&mut socket, json!({"op":10,"d":{"heartbeat_interval":1000}})).await;
	                    let handshake = packet(&mut socket).await;
	                    assert_eq!(handshake["op"], if connection == 0 { 2 } else { 6 });
	                    if connection == 0 {
	                        assert_eq!(handshake["d"]["presence"]["activities"], json!([]));
							assert_eq!(handshake["d"]["presence"]["status"], "dnd");
	                    } else {
	                        observed.wait_for(|value| *value == ActivityObservation::Unconfirmed).await.unwrap();
	                    }
	                    // Before READY/RESUMED only heartbeats are allowed.
	                    let gate = Instant::now() + Duration::from_millis(100);
	                    while let Ok(value) = tokio::time::timeout_at(gate, packet(&mut socket)).await {
	                        assert_eq!(value["op"], 1);
	                        send(&mut socket, json!({"op":11,"d":null})).await;
	                    }
	                    send(&mut socket, if connection == 0 {
	                        ready(1, "synthetic-own-activity")
	                    } else { json!({"op":0,"t":"RESUMED","s":2,"d":{}}) }).await;
	                    let expected = if connection == 0 { vec![Some("osu!"), Some("Minecraft")] } else { vec![Some("Minecraft"), None] };
	                    for name in expected {
	                        let value = loop {
	                            let value = packet(&mut socket).await;
	                            if value["op"] == 1 {
	                                send(&mut socket, json!({"op":11,"d":null})).await;
	                            } else { break value; }
	                        };
	                        assert_eq!(value["op"], 3);
							let mut activities = name.map_or_else(Vec::new, |name| vec![json!({"name":name,"type":0,"application_id":"42"})]);
							activities.push(json!({"name":"Custom Status","type":4,"state":if name == Some("osu!") { "Synthetic focus" } else { "On a break" }}));
	                        assert_eq!(value["d"], json!({"since":null,"status":"dnd","afk":false,"activities":activities}));
	                        let now = Instant::now();
	                        // Receipt times include scheduling delay before the previous read,
	                        // which can only shorten the observed gap below the 5 s client pacing.
	                        if let Some(previous) = previous {
	                            assert!(now.duration_since(previous) >= Duration::from_millis(4500));
	                        }
	                        previous = Some(now);
	                        match name {
	                            Some("osu!") => {
	                                for (public, hidden, expected) in [
	                                    (true, false, ActivityObservation::ServerListed),
	                                    (false, true, ActivityObservation::ServerHidden),
	                                    (false, false, ActivityObservation::ServerMissing),
	                                ] {
	                                    let game = json!({"type":0,"application_id":"42"});
	                                    send(&mut socket, json!({"op":0,"t":"SESSIONS_REPLACE","s":2,"d":[{
	                                        "session_id":"all","status":"online",
	                                        "activities":if public {json!([game])} else {json!([])},
	                                        "hidden_activities":if hidden {json!([game])} else {json!([])}
	                                    }]})).await;
	                                    observed.wait_for(|value| *value == expected).await.unwrap();
	                                }
	                                activity.send(Some(game("Skipped intermediate"))).unwrap();
									own_presence.send_replace(model::OwnPresence {status:model::PresenceStatus::DoNotDisturb,custom_status:"On a break".into(),expires_at_ms:None});
	                                activity.send(Some(game("Minecraft"))).unwrap();
	                                observed.wait_for(|value| *value == ActivityObservation::Unconfirmed).await.unwrap();
	                            }
	                            Some(_) if connection == 1 => activity.send(None).unwrap(),
	                            Some(_) => {
	                                send(&mut socket, json!({"op":0,"t":"SESSIONS_REPLACE","s":3,"d":[{
	                                    "session_id":"all","status":"online","activities":[{"type":0,"application_id":"42"}]
	                                }]})).await;
	                                observed.wait_for(|value| *value == ActivityObservation::ServerListed).await.unwrap();
	                            }
	                            None => {}
	                        }
	                    }
	                    if connection == 0 {
	                        send(&mut socket, json!({"op":7,"d":null})).await;
	                    } else {
	                        socket.send(Frame::Close(Some(CloseFrame {
	                            code: CloseCode::from(4004), reason: "synthetic stop".into()
	                        }))).await.unwrap();
	                        done.await.unwrap();
	                        break;
	                    }
	                }
	            };
	            let client = async {
	                let result = run_inner(
	                    Arc::new(SessionSecret::from_owner_input("synthetic-owner-session".into()).unwrap()),
	                    "wss://gateway.discord.gg/".into(), watch::channel(None).1,
	                    mpsc::channel(1).1, Some(ActivityInput { spotify: watch::channel(None).1, member_queries: watch::channel(Default::default()).1, receiver, own_presence: presence_receiver, observe: &|value| { observations.send_replace(value); Ok(()) } }), |_| Ok(()), Some(&endpoint),
	                ).await;
	                finished.send(()).unwrap();
	                result
	            };
	            let ((), result) = tokio::join!(server, client);
	            assert_eq!(result, Err(Failure::Expired));
	        }).await.expect("synthetic activity lifecycle timed out");
	}
	{
		timeout(Duration::from_secs(10), async {
	            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
	            let endpoint = format!("ws://{}/", listener.local_addr().unwrap());
	            let (delivered, observed) = tokio::sync::oneshot::channel();
	            let delivered = std::sync::Mutex::new(Some(delivered));
	            let server = async {
	                let (stream, _) = listener.accept().await.unwrap();
	                let mut socket = accept_async(stream).await.unwrap();
	                send(&mut socket, json!({"op":10,"d":{"heartbeat_interval":1000}})).await;
	                let identify = packet(&mut socket).await;
	                assert_eq!(identify["op"], 2);
	                assert!(identify["d"].get("capabilities").is_none());
	                let mut initial = ready(1, "synthetic-legacy-presence");
	                initial["d"]["private_channels"] = json!([{"id":"2","type":1,"recipients":[{"id":"3","username":"Synthetic player"}]}]);
	                initial["d"]["presences"] = json!([{"user":{"id":"3"},"status":"online","activities":[{"type":0,"name":"Genshin Impact"}]}]);
	                initial["d"]["relationships"] = json!([{"id":"4","type":1,"user":{"id":"4","username":"Synthetic friend"}}]);
	                initial["d"]["presences"].as_array_mut().unwrap().push(json!({"user":{"id":"4"},"status":"idle","activities":[]}));
	                send(&mut socket, initial).await;
	                // No PRESENCE_UPDATE is sent: an unchanged running game must appear at startup.
	                observed.await.unwrap();
	            };
	            let state = std::sync::Mutex::new(client_core::State::default());
	            let client = run_inner(
	                Arc::new(SessionSecret::from_owner_input("synthetic-owner-session".into()).unwrap()),
	                "wss://gateway.discord.gg/".into(),
	                watch::channel(None).1,
	                mpsc::channel(1).1,
	                None,
	                |event| {
	                    let presence = matches!(event, Event::DirectPresence(_));
	                    let mut state = state.lock().unwrap();
	                    let generation = state.generation;
	                    state.apply(client_core::Envelope { generation, event });
	                    if presence {
	                        let activity = &state.presence_for(Id(3)).unwrap().activities[0];
	                        assert_eq!(activity.summary(), "Playing Genshin Impact");
	                        assert_eq!(state.presence_for(Id(4)).unwrap().status.as_deref(), Some("idle"));
	                        delivered.lock().unwrap().take().unwrap().send(()).unwrap();
	                        return Err(Failure::Expired); // Stop the synthetic connection after delivery.
	                    }
	                    Ok(())
	                },
	                Some(&endpoint),
	            );
	            let ((), result) = tokio::join!(server, client);
	            assert_eq!(result, Err(Failure::Expired));
	        }).await.expect("legacy READY presence was not delivered");
	}
}

#[tokio::test]
async fn local_ignored_dispatches_and_typing_keep_delivering_messages() {
	timeout(Duration::from_secs(10), async {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let endpoint = format!("ws://{}/", listener.local_addr().unwrap());
            let (client_finished, terminal_observed) = tokio::sync::oneshot::channel();
            let server = async {
                let (stream, _) = listener.accept().await.unwrap();
                let mut socket = accept_async(stream).await.unwrap();
                send(&mut socket, json!({"op":10,"d":{"heartbeat_interval":1000}})).await;
                assert_eq!(packet(&mut socket).await["op"], 2);
                send(&mut socket, ready(1, "synthetic-typing-session")).await;
                for (sequence, name) in [(2, Some("SYNTHETIC_PRIVATE_EVENT_NAME")), (3, None), (4, Some("")), (5, Some("AUTH_SESSION_CHANGE"))] {
                    send(&mut socket, json!({"op":0,"t":name,"s":sequence,"d":{
                        "token":"SYNTHETIC_PRIVATE_PAYLOAD", "permissions":"8", "content":"not a message"
                    }})).await;
                }
                for (sequence, data) in [
                    (6, json!({"channel_id":"2","user_id":"3","timestamp":1700000000,"member":{"user":{"username":"discarded"}}})),
                    (7, json!({"channel_id":"2","user_id":"3","timestamp":"invalid"})),
                    (8, json!({"channel_id":"2","user_id":"3","timestamp":1700000000,"member":{"padding":"x".repeat(discord_protocol::typing::MAX_WIRE)}})),
                ] {
                    send(&mut socket, json!({"op":0,"t":"TYPING_START","s":sequence,"d":data})).await;
                }
                send(&mut socket, json!({"op":0,"t":"MESSAGE_CREATE","s":9,"d":{"id":"4","channel_id":"2","author":{"id":"3","username":"Synthetic"},"content":"Message after invalid typing"}})).await;
                acknowledge(&mut socket, 9).await;
                // Exercise a heartbeat reply racing the terminal close.
                send(&mut socket, json!({"op":1,"d":null})).await;
                socket.send(Frame::Close(Some(CloseFrame {
                    code: CloseCode::from(4004), reason: "synthetic stop".into(),
                }))).await.unwrap();
                // Keep TCP alive: unread heartbeat bytes on drop can reset it and lose Close.
                terminal_observed.await.unwrap();
            };
            let observed = std::sync::Mutex::new(Vec::new());
            let client = run_inner(
                Arc::new(SessionSecret::from_owner_input("SYNTHETIC_TYPING_SESSION".into()).unwrap()),
                "wss://gateway.discord.gg/".into(), watch::channel(None).1,
                mpsc::channel(1).1,
                None,
                |event| {
                    match event {
                        Event::Typing(signal) => observed.lock().unwrap().push((signal.channel, signal.user, signal.timestamp)),
                        Event::Message(message) => {
                            assert_eq!(message.content, "Message after invalid typing");
                            observed.lock().unwrap().push((message.channel, message.author.id, 0));
                        }
                        _ => {}
                    }
                    Ok(())
                }, Some(&endpoint),
            );
            let client = async {
                let result = client.await;
                let _ = client_finished.send(());
                result
            };
            let ((), result) = tokio::join!(server, client);
            assert_eq!(result, Err(Failure::Expired));
            assert_eq!(observed.into_inner().unwrap(), vec![(Id(2), Id(3), 1700000000), (Id(2), Id(3), 0)]);
        }).await.unwrap();
}

#[tokio::test]
async fn local_category_create_move_permission_update_and_delete() {
	timeout(Duration::from_secs(10),async {
            let listener=TcpListener::bind("127.0.0.1:0").await.unwrap();
            let endpoint=format!("ws://{}/",listener.local_addr().unwrap());
            let (client_finished, terminal_observed)=tokio::sync::oneshot::channel();
            let server=async {
                let (stream,_)=listener.accept().await.unwrap();
                let mut socket=accept_async(stream).await.unwrap();
                send(&mut socket,json!({"op":10,"d":{"heartbeat_interval":1000}})).await;
                assert_eq!(packet(&mut socket).await["op"],2);
                let mut initial=ready(1,"synthetic-session");
                initial["d"]["read_state"]=json!([]);
                initial["d"]["guilds"]=json!([{"id":"2","name":"Synthetic guild","properties":{"owner_id":"9"},"roles":[{"id":"2","permissions":"68608"}],"threads":[{"id":"5","parent_id":"4","type":11,"name":"Initial thread"}]}]);
                initial["d"]["merged_members"]=json!([[{"user_id":"1","roles":[]}]]);
                send(&mut socket,initial).await;
                for (sequence,name,data) in [
                    (2,"CHANNEL_CREATE",json!({"id":"3","guild_id":"2","type":4,"name":"Synthetic category","position":0})),
                    (3,"CHANNEL_CREATE",json!({"id":"4","guild_id":"2","type":0,"name":"Synthetic channel","parent_id":"3","position":1})),
                    (4,"CHANNEL_UPDATE",json!({"id":"4","parent_id":null,"position":0})),
                    (5,"CHANNEL_UPDATE",json!({"id":"4","permission_overwrites":[]})),
                    (6,"CHANNEL_DELETE",json!({"id":"3","guild_id":"2","type":4})),
                    (7,"MESSAGE_REACTION_ADD",json!({"channel_id":"4","message_id":"9","user_id":"1","emoji":{"id":null,"name":"x"}})),
                    (7,"MESSAGE_REACTION_ADD",json!({"channel_id":"4","message_id":"9","user_id":"1","emoji":{"id":null,"name":"x"}})),
                    (8,"MESSAGE_REACTION_REMOVE",json!({"channel_id":"4","message_id":"9","user_id":"1","emoji":{"id":null,"name":"x"}})),
                    (9,"MESSAGE_REACTION_REMOVE_ALL",json!({"channel_id":"4","message_id":"9"})),
                    (10,"MESSAGE_REACTION_REMOVE_EMOJI",json!({"channel_id":"4","message_id":"9","emoji":{"id":null,"name":"x"}})),
                    (11,"MESSAGE_ACK",json!({"channel_id":"4","message_id":"8","version":2})),
                    (12,"PASSIVE_UPDATE_V2",json!({"updated_channels":[{"id":"4","last_message_id":"9"}]})),
                    (13,"THREAD_CREATE",json!({"id":"6","guild_id":"2","parent_id":"4","type":12,"name":"Private thread"})),
                    (14,"THREAD_UPDATE",json!({"id":"6","guild_id":"2","name":"Renamed thread"})),
                    (15,"THREAD_LIST_SYNC",json!({"guild_id":"2","channel_ids":["4"],"threads":[{"id":"6","parent_id":"4","type":12,"name":"Synced thread"}]})),
                    (16,"THREAD_MEMBERS_UPDATE",json!({"id":"6","guild_id":"2","removed_member_ids":["99"]})),
                    (17,"THREAD_MEMBERS_UPDATE",json!({"id":"6","guild_id":"2","removed_member_ids":["1"]})),
                    (18,"THREAD_CREATE",json!({"id":"7","guild_id":"2","parent_id":"4","type":11,"name":"Archive me"})),
                    (19,"THREAD_UPDATE",json!({"id":"7","guild_id":"2","thread_metadata":{"archived":true}})),
                    (20,"THREAD_CREATE",json!({"id":"8","guild_id":"2","parent_id":"4","type":10,"name":"Delete me"})),
                    (21,"THREAD_DELETE",json!({"id":"8","guild_id":"2","parent_id":"4","type":10})),
                    (22,"GUILD_CREATE",json!({"id":"2","emojis":[{"id":"20","name":"wave","roles":[],"available":true}]})),
                    (23,"GUILD_EMOJIS_UPDATE",json!({"guild_id":"2","emojis":[{"id":"21","name":"party","animated":true,"roles":[],"available":true}]})),
                    (24,"GUILD_ROLE_CREATE",json!({"guild_id":"2","role":{"id":"30","permissions":"32768"}})),
                    (25,"GUILD_ROLE_UPDATE",json!({"guild_id":"2","role":{"id":"30","permissions":"0"}})),
                    (26,"GUILD_MEMBER_UPDATE",json!({"guild_id":"2","user":{"id":"1"},"roles":["30"],"communication_disabled_until":null})),
                    (27,"GUILD_MEMBER_UPDATE",json!({"guild_id":"2","user":{"id":"8"},"roles":["30"]})),
                    (28,"GUILD_ROLE_DELETE",json!({"guild_id":"2","role_id":"30"})),
                    (29,"GUILD_UPDATE",json!({"id":"2","owner_id":"7"})),
                    (30,"PASSIVE_UPDATE_V2",json!({"guild_id":"2","updated_members":[{"user":{"id":"1","username":"Synthetic"},"roles":[],"communication_disabled_until":null}]})),
                    (31,"READY_SUPPLEMENTAL",json!({"guilds":[{"id":"2"}],"merged_members":[[{"user_id":"1","roles":[]}]]})),
                    (32,"GUILD_DELETE",json!({"id":"2"})),
                    (33,"GUILD_CREATE",json!({"id":"2","owner_id":"7","roles":[{"id":"2","permissions":"68608"}],"members":[{"user":{"id":"1","username":"Synthetic"},"roles":[]}],"channels":[{"id":"4","type":0,"name":"Synthetic channel","position":0,"parent_id":null,"last_message_id":"9","permission_overwrites":[]}]})),
                ] {send(&mut socket,json!({"op":0,"t":name,"s":sequence,"d":data})).await;}
                // A stale replay must neither change counts nor regress the heartbeat cursor.
                send(&mut socket,json!({"op":0,"t":"MESSAGE_REACTION_ADD","s":7,"d":{"channel_id":"4","message_id":"9","user_id":"1","emoji":{"id":null,"name":"x"}}})).await;
                acknowledge(&mut socket,33).await;
                // Force a heartbeat reply to race the following terminal close.
                send(&mut socket,json!({"op":1,"d":null})).await;
                socket.send(Frame::Close(Some(CloseFrame {code:CloseCode::from(4004),reason:"synthetic expiration".into()}))).await.unwrap();
                // Do not drop TCP with an unread timer heartbeat: that can reset the socket
                // and discard the close frame, correctly making the client try to resume.
                terminal_observed.await.unwrap();
            };
            let state=std::sync::Mutex::new(client_core::State::default());
            let permission_changes=std::sync::atomic::AtomicUsize::new(0);
            let reaction_changes=std::sync::atomic::AtomicUsize::new(0);
            let thread_events=std::sync::atomic::AtomicUsize::new(0);
            let emoji_changes=std::sync::atomic::AtomicUsize::new(0);
            let client=run_inner(
                Arc::new(SessionSecret::from_owner_input("synthetic-owner-session".into()).unwrap()),
                "wss://gateway.discord.gg/".into(),watch::channel(None).1,mpsc::channel(1).1,None,
                |event| {
					if let Event::Startup(startup) = &event {
						let (channels, permissions) = (&startup.channels, startup.permission_state());
                        assert!(channels.iter().any(|c| c.id == Id(5) && c.guild == Some(Id(2))));
                        assert_eq!(permissions.guilds[&Id(2)].owner,Some(Id(9)));
                        assert_eq!(permissions.guilds[&Id(2)].member.as_ref().unwrap().roles,Vec::<Id>::new());
						let client_core::read_state::Event::Snapshot {entries,version,partial} = &startup.read_state else { panic!("startup read snapshot missing") };
                        assert!(entries.as_ref().is_some_and(Vec::is_empty));
                        assert_eq!(*version,None);
                        assert!(!partial);
                    }
                    if matches!(event,Event::Permissions(_)) {permission_changes.fetch_add(1,std::sync::atomic::Ordering::Relaxed);}
                    if let Event::Permissions(client_core::permissions::Event::Channel {channel,guild,overwrites})=&event {
                        assert_eq!((*channel,*guild),(Id(4),None));
                        assert_eq!(*overwrites,model::Patch::Value(Vec::new()));
                    }
                    if let Event::Reactions(reaction)=&event {
                        let change=reaction_changes.fetch_add(1,std::sync::atomic::Ordering::Relaxed);
                        match reaction {
                            client_core::reactions::Event::Delta{channel,message,user,emoji,add,burst} => {
                                assert!(change < 2);
                                assert_eq!((*channel,*message,*user),(Id(4),Id(9),Id(1)));
                                assert_eq!(*add,change==0);
                                assert!(!burst);
                                assert_eq!(emoji.name.as_deref(),Some("x"));
                                assert_eq!(emoji.id,None);
                            }
                            client_core::reactions::Event::Cleared{channel,message,emoji} => {
                                assert!((2..4).contains(&change));
                                assert_eq!((*channel,*message),(Id(4),Id(9)));
                                assert_eq!(emoji.as_ref().and_then(|emoji|emoji.name.as_deref()),if change==2 {None}else{Some("x")});
                                assert!(emoji.as_ref().is_none_or(|emoji|emoji.id.is_none()));
                            }
                            _ => panic!("valid sequenced reactions must keep their typed change"),
                        }
                    }
                    if let Event::GuildEmojis {guild,emojis}=&event {
                        assert_eq!(*guild,Id(2));
                        let change=emoji_changes.fetch_add(1,std::sync::atomic::Ordering::Relaxed);
                        match change {
                            0 => assert_eq!(emojis[0].markup(),"<:wave:20>"),
                            1 => assert_eq!(emojis[0].markup(),"<a:party:21>"),
                            2 => assert!(emojis.is_empty()),
                            _ => panic!("unexpected emoji update"),
                        }
                    }
                    let mut state=state.lock().unwrap();
                    let thread_change=matches!(&event, Event::ThreadChanged{..}|Event::ThreadsSync{..}|Event::ThreadRemoved{..})
                        || matches!(&event,Event::ChannelCreated(c) if matches!(c.kind,10..=12));
                    let sync=matches!(&event,Event::ThreadsSync{..});
                    let unavailable=matches!(&event,Event::Permissions(client_core::permissions::Event::UnavailableGuild(Id(2))));
                    let generation=state.generation;
                    state.apply(client_core::Envelope {generation,event});
                    if unavailable {
                        assert!(!state.can_view(Id(4)));
                        assert_eq!(state.read_marker(Id(4)),None);
                    }
                    if thread_change {thread_events.fetch_add(1,std::sync::atomic::Ordering::Relaxed);}
                    if sync {
                        assert!(!state.channels.iter().any(|c|c.id==Id(5)));
                        assert_eq!(state.channels.iter().find(|c|c.id==Id(6)).unwrap().name,"Synced thread");
                    }
                    Ok(())
                },Some(&endpoint)
            );
            let client=async {
                let result=client.await;
                let _=client_finished.send(());
                result
            };
            let (result,())=tokio::join!(client,server);
            assert_eq!(result,Err(Failure::Expired));
            let state=state.into_inner().unwrap();
            assert_eq!(state.channels.len(),1);
            assert_eq!(state.channels[0].id,Id(4));
            assert_eq!(state.channels[0].parent_id,None);
            assert_eq!(state.channels[0].position,0);
            assert_eq!(state.channels[0].name,"Synthetic channel");
            assert_eq!(state.read_marker(Id(4)),Some(Some(Id(8))));
            assert_eq!(state.unread(Id(4)),Some(true));
            assert_eq!(permission_changes.load(std::sync::atomic::Ordering::Relaxed),11);
            assert_eq!(emoji_changes.load(std::sync::atomic::Ordering::Relaxed),3);
            assert!(state.guilds[0].emojis.as_ref().unwrap().is_empty());
            assert_eq!(reaction_changes.load(std::sync::atomic::Ordering::Relaxed),4);
            assert_eq!(thread_events.load(std::sync::atomic::Ordering::Relaxed),8);
        }).await.unwrap();
}

#[tokio::test]
async fn local_socket_identify_ack_drop_resume_and_invalid_session() {
	{
		timeout(Duration::from_secs(45), async {
			let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
			let endpoint = format!("ws://{}/", listener.local_addr().unwrap());
			let (client_finished, mut terminal_observed) = tokio::sync::oneshot::channel();
			let (invalid_session_consumed, mut invalid_session_observed) =
				tokio::sync::oneshot::channel();
			let invalid_session_consumed = std::sync::Mutex::new(Some(invalid_session_consumed));
			let (presence_consumed, mut presence_observed) = tokio::sync::oneshot::channel();
			let presence_consumed = std::sync::Mutex::new(Some(presence_consumed));
			let server = async {
				for connection in 0..3 {
					let (stream, _) = listener.accept().await.unwrap();
					let mut socket = accept_async(stream).await.unwrap();
					send(
						&mut socket,
						json!({"op":10,"d":{"heartbeat_interval":1000}}),
					)
					.await;
					let handshake = packet(&mut socket).await;
					assert_eq!(handshake["d"]["token"], "synthetic-owner-session");
					if connection == 1 {
						assert_eq!(handshake["op"], 6);
						assert_eq!(handshake["d"]["seq"], 41);
						assert_eq!(handshake["d"]["session_id"], "synthetic-first-session");
						send(
							&mut socket,
							json!({"op":0,"t":"PRESENCE_UPDATE","s":42,"d":{"user":{"id":"3"},"status":"idle"}}),
						)
						.await;
						// Replayed presence may precede RESUMED by longer than its batch deadline.
						sleep(Duration::from_millis(150)).await;
						send(&mut socket, json!({"op":0,"t":"RESUMED","s":43,"d":{}})).await;
						(&mut presence_observed).await.unwrap();
						acknowledge(&mut socket, 43).await;
						// Leave a heartbeat reply unread to exercise the TCP-reset race.
						send(&mut socket, json!({"op":1,"d":null})).await;
						send(&mut socket, json!({"op":9,"d":false})).await;
						// Keep TCP alive until the client processes invalid-session;
						// dropping it now can discard that frame with the unread reply.
						(&mut invalid_session_observed).await.unwrap();
					} else {
						assert_eq!(handshake["op"], 2);
						assert!(handshake["d"].get("session_id").is_none());
						assert_eq!(
							handshake["d"]["properties"]["browser"],
							client_core::fingerprint::browser()
						);
						assert_eq!(
							handshake["d"]["properties"]["browser_user_agent"],
							client_core::fingerprint::user_agent()
						);
						if connection == 0 {
							send(&mut socket, ready(41, "synthetic-first-session")).await;
							acknowledge(&mut socket, 41).await;
							// Drop TCP without a close frame: the next connection must Resume.
						} else {
							send(&mut socket, ready(1, "synthetic-new-session")).await;
							socket
								.send(Frame::Close(Some(CloseFrame {
									code: CloseCode::from(4004),
									reason: "synthetic expiration".into(),
								})))
								.await
								.unwrap();
							// An unread timer heartbeat can make dropping TCP reset the
							// socket and discard this close. Wait until the client has
							// consumed the terminal result, without adding a grace sleep.
							(&mut terminal_observed).await.unwrap();
						}
					}
				}
			};
			let events = std::sync::Mutex::new(Vec::new());
			let sessions = std::sync::Mutex::new(Vec::new());
			let secret = Arc::new(
				SessionSecret::from_owner_input("synthetic-owner-session".into()).unwrap(),
			);
			assert_eq!(
				run(
					secret.clone(),
					endpoint.clone(),
					watch::channel(None).1,
					|_| Ok(())
				)
				.await,
				Err(Failure::Protocol)
			);
			let client = run_inner(
				secret,
				"wss://gateway.discord.gg/".into(),
				watch::channel(None).1,
				mpsc::channel(1).1,
				None,
				|event| {
					let label = match event {
						Event::Interaction(client_core::interactions::Event::Session(session)) => {
							sessions.lock().unwrap().push(session.to_string());
							return Ok(());
						}
						Event::Startup(_) => "ready",
						Event::Onboarding(client_core::onboarding::Event::Gates {
							snapshot,
							gates,
						}) => {
							assert!(snapshot);
							assert!(gates.is_empty());
							"onboarding"
						}
						Event::UserAction(client_core::user_actions::Event::FriendsSince {
							entries,
							replace,
						}) => {
							assert!(replace);
							assert!(entries.is_empty());
							return Ok(());
						}
						Event::Resumed => "resumed",
						Event::DirectPresence(_) => "presence",
						Event::Resync => "resync",
						Event::Disconnected => "disconnected",
						// A fresh session after resume failure must refetch account settings.
						Event::AccountSettings {
							status: true,
							folders: true,
						} => "settings",
						Event::ReadState(client_core::read_state::Event::Snapshot { .. }) => {
							return Ok(());
						}
						Event::UserAction(
							client_core::user_actions::Event::Relationships(None)
							| client_core::user_actions::Event::Requests(None)
							| client_core::user_actions::Event::Friends(None)
							| client_core::user_actions::Event::Restrictions(None)
							| client_core::user_actions::Event::MessageRequests(_)
							| client_core::user_actions::Event::MessageSpams(_)
							| client_core::user_actions::Event::RequestSpams(_),
						) => return Ok(()),
						_ => return Err(Failure::Protocol),
					};
					let mut events = events.lock().unwrap();
					assert!(events.len() < 16);
					if label == "presence" {
						assert!(
							events.contains(&"resumed"),
							"Replay presence must wait until the reducer is connected"
						);
						presence_consumed
							.lock()
							.unwrap()
							.take()
							.unwrap()
							.send(())
							.unwrap();
					}
					// Emission is synchronous: the first connection's Disconnected
					// precedes Resumed, so it cannot release the second socket.
					if label == "disconnected"
						&& events.contains(&"resumed")
						&& let Some(consumed) = invalid_session_consumed.lock().unwrap().take()
					{
						consumed.send(()).unwrap();
					}
					events.push(label);
					Ok(())
				},
				Some(&endpoint),
			);
			let client = async {
				let result = client.await;
				let _ = client_finished.send(());
				result
			};
			let (result, ()) = tokio::join!(client, server);
			assert_eq!(result, Err(Failure::Expired));
			assert_eq!(
				sessions.into_inner().unwrap(),
				[
					"synthetic-first-session",
					"synthetic-first-session",
					"synthetic-new-session"
				]
			);
			let events = events.into_inner().unwrap();
			assert!(
				events
					.iter()
					.filter(|event| **event == "disconnected")
					.count() >= 2
			);
			assert_eq!(
				events
					.into_iter()
					.filter(|event| *event != "disconnected")
					.collect::<Vec<_>>(),
				[
					"ready",
					"onboarding",
					"resumed",
					"presence",
					"resync",
					"ready",
					"settings",
					"onboarding"
				]
			);
		})
		.await
		.expect("local lifecycle exceeded its bounded deadline");
	}
	{
		let mut heartbeat = Heartbeat::default();
		let now = Instant::now();
		let interval = Duration::from_secs(10);
		heartbeat.sent(now);
		// An unsolicited heartbeat immediately before the timer is not a missed ACK.
		assert!(
			heartbeat
				.tick(now + Duration::from_millis(1), interval)
				.is_ok()
		);
		assert!(heartbeat.tick(now + interval, interval).is_err());
		heartbeat.ack();
		assert!(heartbeat.tick(now + interval, interval).is_ok());
		assert_eq!(next_attempt(5, Some(Duration::from_secs(1))), 6);
		assert_eq!(next_attempt(5, Some(Duration::from_secs(60))), 1);
		assert_eq!(next_attempt(5, None), 6);
		assert_eq!(next_attempt(6, None), 6);
		assert_eq!(next_attempt(u32::MAX, None), 6);
		assert_eq!(close_action(4004), Reconnect::Stop);
		assert_eq!(close_action(4007), Reconnect::Identify);
		assert_eq!(close_action(1006), Reconnect::Resume);
		for url in [
			"ws://gateway.discord.gg/",
			"wss://gateway.discord.gg.evil.test/",
			"wss://user@gateway.discord.gg/",
			"wss://127.0.0.1/",
			"wss://gateway.discord.gg:444/",
			"wss://gateway.discord.gg/path",
		] {
			assert!(validated_url(url).is_err());
		}
		assert_eq!(
			validated_url("wss://gateway.discord.gg/?compress=zlib-stream").unwrap(),
			"wss://gateway.discord.gg/?v=10&encoding=json&compress=zlib-stream"
		);
	}
}

#[tokio::test]
async fn unjoined_dm_call_discovery_and_lifecycle_over_local_gateway() {
	use client_core::voice::{Command as V, Event as E};
	timeout(Duration::from_secs(45), async {
			let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
			let endpoint = format!("ws://{}/", listener.local_addr().unwrap());
			let (controls, receive) = mpsc::channel(8);
			let (deleted, mut deletion) = watch::channel(false);
			let observed = std::sync::Mutex::new(Vec::new());
			let (client_finished, terminal_observed) = tokio::sync::oneshot::channel();
			let server = async {
				let (stream, _) = listener.accept().await.unwrap();
				let mut socket = accept_async(stream).await.unwrap();
				send(&mut socket, json!({"op":10,"d":{"heartbeat_interval":1000}})).await;
				assert_eq!(packet(&mut socket).await["op"], 2);
				let mut snapshot = ready(1, "synthetic-main-session");
				snapshot["d"]["private_channels"] = json!([{"id":"2","type":1,"recipients":[{"id":"3","username":"Peer"}]}]);
				send(&mut socket, snapshot).await;
				loop {
					let packet = packet(&mut socket).await;
					if packet["op"] == 1 {
						send(&mut socket, json!({"op":11,"d":null})).await;
						continue;
					}
					assert_eq!(packet, json!({"op":13,"d":{"channel_id":"2"}}));
					break;
				}
				send(&mut socket, json!({"op":0,"t":"CALL_CREATE","s":2,"d":{"channel_id":"2","ringing":[],"voice_states":[{"channel_id":"2","user_id":"3","session_id":"synthetic-passive-session"}]}})).await;
				send(&mut socket, json!({"op":0,"t":"CALL_UPDATE","s":3,"d":{"channel_id":"2","ringing":[]}})).await;
				send(&mut socket, json!({"op":0,"t":"VOICE_STATE_UPDATE","s":4,"d":{"channel_id":"2","user_id":"3","session_id":"synthetic-passive-session","self_mute":true}})).await;
				send(&mut socket, json!({"op":0,"t":"CALL_DELETE","s":5,"d":{"channel_id":"2"}})).await;
				loop {
					tokio::select! {
						result = deletion.changed() => { result.unwrap(); break; }
						packet = packet(&mut socket) => {
							assert_eq!(packet["op"], 1, "discovery must not join or send other controls");
							send(&mut socket, json!({"op":11,"d":null})).await;
						}
					}
				}
				socket.send(Frame::Close(Some(CloseFrame { code: CloseCode::Library(4004), reason: "synthetic stop".into() }))).await.unwrap();
				// Keep TCP alive until the terminal frame is consumed: unread heartbeats can
				// otherwise reset the socket on drop and discard Close on Windows ARM.
				terminal_observed.await.unwrap();
			};
			let client = run_inner(
				Arc::new(SessionSecret::from_owner_input("synthetic-owner-session".into()).unwrap()),
				"wss://gateway.discord.gg/".into(), watch::channel(None).1, receive, None,
				|event| {
					match event {
						Event::Startup(_) => controls.try_send(V::Sync { channel: Id(2) }).unwrap(),
						Event::Voice(E::Call { channel, ringing, participants, unavailable }) => {
							assert_eq!(channel, Id(2));
							assert_eq!(ringing, Some(vec![]));
							assert!(!unavailable);
							observed.lock().unwrap().push(if let Some(rows) = participants { assert_eq!(rows[0].user, Id(3)); "create" } else { "update" });
						}
						Event::Voice(E::State { request, session, .. }) => { assert_eq!(request, None); assert!(session.is_none()); observed.lock().unwrap().push("state"); }
						Event::Voice(E::Deleted { channel }) => { assert_eq!(channel, Id(2)); observed.lock().unwrap().push("delete"); deleted.send(true).unwrap(); }
						_ => {}
					}
					Ok(())
				}, Some(&endpoint),
			);
			let client = async { let result = client.await; let _ = client_finished.send(()); result };
			let ((), result) = tokio::join!(server, client);
			assert_eq!(result, Err(Failure::Expired));
			assert_eq!(*observed.lock().unwrap(), ["create", "update", "state", "delete"]);
		}).await.unwrap();
}
#[tokio::test]
async fn explicit_dm_join_negotiation_and_leave_over_local_gateway() {
	use client_core::voice::{Command as V, Event as E};
	timeout(Duration::from_secs(10),async {
            let listener=TcpListener::bind("127.0.0.1:0").await.unwrap();let endpoint=format!("ws://{}/",listener.local_addr().unwrap());
            let (controls,receive)=mpsc::channel(8);
            let server=async {
                let (stream,_)=listener.accept().await.unwrap();let mut socket=accept_async(stream).await.unwrap();
                send(&mut socket,json!({"op":10,"d":{"heartbeat_interval":1000}})).await;
                assert_eq!(packet(&mut socket).await["op"],2);
                let mut ready=ready(1,"synthetic-main-session");ready["d"]["private_channels"]=json!([{"id":"2","type":1,"recipients":[{"id":"3","username":"Peer"}]}]);
                send(&mut socket,ready).await;
                let mut requested=false;let mut joined=false;
                loop {
                    let p=packet(&mut socket).await;
                    if p["op"]==1 {send(&mut socket,json!({"op":11,"d":null})).await;continue;}
                    if p["op"]==13 {assert_eq!(p["d"]["channel_id"],"2");requested=true;continue;}
                    assert_eq!(p["op"],4);assert!(p["d"]["guild_id"].is_null());
                    if !joined {
                        assert!(requested);assert_eq!(p["d"]["channel_id"],"2");joined=true;
                        send(&mut socket,json!({"op":0,"t":"VOICE_STATE_UPDATE","s":2,"d":{"user_id":"1","channel_id":"2","session_id":"synthetic-call-session","self_mute":false,"self_deaf":false}})).await;
                        send(&mut socket,json!({"op":0,"t":"VOICE_SERVER_UPDATE","s":3,"d":{"guild_id":null,"channel_id":"2","token":"synthetic-call-token","endpoint":"voice.discord.media:443"}})).await;
                    } else {assert!(p["d"]["channel_id"].is_null());break;}
                }
                socket.close(Some(CloseFrame{code:CloseCode::Library(4004),reason:"synthetic stop".into()})).await.unwrap();
            };
            let client=run_inner(Arc::new(SessionSecret::from_owner_input("synthetic-owner-session".into()).unwrap()),"wss://gateway.discord.gg/".into(),watch::channel(None).1,receive,None,|event| {
                match event {
                    Event::Startup(_)=>controls.try_send(V::Join{channel:Id(2),request:7,ring:false,mute:false,deaf:false}).unwrap(),
                    Event::Voice(E::State{request,session,..})=>{assert_eq!(request,Some(7));assert_eq!(session.unwrap().expose(),"synthetic-call-session");},
                    Event::Voice(E::Server{request,token,..})=>{assert_eq!(request,7);assert_eq!(token.unwrap().expose(),"synthetic-call-token");controls.try_send(V::Leave{channel:Id(2),request}).unwrap();},
                    _=>{},
                }
                Ok(())
            },Some(&endpoint));
            let ((),result)=tokio::join!(server,client);assert_eq!(result,Err(Failure::Expired));
        }).await.unwrap();
}
