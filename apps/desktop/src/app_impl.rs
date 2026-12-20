use super::*;

impl eframe::App for Desktop {
	fn clear_color(&self, visuals: &egui::Visuals) -> [f32; 4] {
		if self.window_transparent {
			egui::Color32::TRANSPARENT.to_normalized_gamma_f32()
		} else {
			// Opaque windows need opaque pixels too, including uncovered panel corners.
			visuals.panel_fill.to_opaque().to_normalized_gamma_f32()
		}
	}
	fn persist_egui_memory(&self) -> bool {
		false
	}
	fn raw_input_hook(&mut self, ctx: &egui::Context, raw_input: &mut egui::RawInput) {
		// Before the pass begins, so the whole frame resolves System to the same theme.
		self.sync_system_theme(ctx);
		// Read native size independently of viewport rectangles: Wayland has no global position,
		// so egui-winit cannot supply either rectangle there. Native scale excludes egui zoom.
		if !self.fixture_only
			&& !self.state.demo
			&& self.app_settings.loaded
			&& let Some(viewport) = raw_input.viewports.get(&raw_input.viewport_id)
			&& viewport.minimized != Some(true)
			&& viewport.maximized != Some(true)
			&& viewport.fullscreen != Some(true)
			&& !viewport.close_requested()
			&& self.window.is_visible() != Some(false)
		{
			let size = self
				.window
				.inner_size()
				.to_logical::<u32>(self.window.scale_factor());
			let geometry = local_store::WindowGeometry {
				size: [size.width, size.height],
				position: self
					.window
					.outer_position()
					.ok()
					.map(|position| [position.x, position.y]),
			};
			if geometry.is_valid() && self.app_settings.current.window_geometry != Some(geometry) {
				self.app_settings.current.window_geometry = Some(geometry);
				self.app_settings.state.dirty = true;
			}
		}
		// Monitor size also detects Wayland moves without a global window position.
		if let Some(viewport) = raw_input.viewports.get(&raw_input.viewport_id) {
			let geometry = (
				viewport.outer_rect,
				viewport.native_pixels_per_point,
				viewport.monitor_size,
			);
			if self.monitor_geometry != Some(geometry) {
				self.monitor_geometry = Some(geometry);
				self.monitor_period = self.refresh_monitor();
			}
		}
		if let Some(period) = self.frame_period() {
			raw_input.predicted_dt = period.as_secs_f32();
		}
		let track = self.messaging.tracking_pointer();
		let intercepted = self.pointer.intercept(
			raw_input,
			&self.window,
			ctx.pixels_per_point(),
			track,
			self.messaging.wants_mouse_buttons(),
		);
		self.messaging.middle_button(intercepted.middle);
		self.messaging.side_buttons(intercepted.side);
		if track
			&& let Some(egui::Event::PointerMoved(pos)) = raw_input.events.last()
			&& !ctx.content_rect().contains(*pos)
		{
			ctx.request_repaint();
		}
	}
	fn on_exit(&mut self) {
		if self.updater.finish_restart().is_err() {
			eprintln!(
				"Could not hand off the prepared update. The installed app was not replaced."
			);
		}
	}
	/// One UI frame: pumps workers, expires challenges, renders and drains commands.
	fn logic(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
		let search_focused = {
			#[cfg(feature = "demo")]
			{
				self.frame_metrics.sample.is_some() && self.messaging.friends_sample_focused(ctx)
			}
			#[cfg(not(feature = "demo"))]
			{
				false
			}
		};
		self.frame_metrics.begin(ctx, search_focused);
		// Startup ends at the first painted frame, so the timing phase is recorded from the
		// frame loop and the run log gets exactly one line for the whole session.
		self.startup_timings.first_frame();
		self.startup_timings
			.report_once(self.messaging.startup_timings);
		// `consoleJanitor` guards the run log, so the preference reaches the sink every frame.
		client_core::runlog::set_console_janitor(self.messaging.console_janitor);
		self.startup.sync(
			ctx,
			&self.runtime,
			&mut self.messaging,
			self.fixture_only || self.state.demo,
		);
		self.messaging.sync_reading_zoom(ctx);
		self.poll(ctx);
		self.sync_fonts(ctx);
		self.hotkeys.sync(&self.messaging.keybinds, &self.runtime);
		self.messaging.global_keybind_status = self.hotkeys.status();
		let voice_toggles = self.hotkeys.take_toggle_pending()
			| self
				.messaging
				.voice_toggle_pressed(ctx, self.hotkeys.global_toggle_mask());
		if voice_toggles != 0 && !self.fixture_only {
			// Toggle from the newest choice; a mute and deafen in one frame apply in order.
			let mut latest = None;
			if voice_toggles & 1 != 0 {
				latest = Some(self.messaging.toggle_voice(false));
			}
			if voice_toggles & 2 != 0 {
				latest = Some(self.messaging.toggle_voice(true));
			}
			let (muted, deafened) =
				latest.unwrap_or((self.messaging.voice_muted, self.messaging.voice_deafened));
			if self.state.auth == AuthState::Authenticated
				&& let Some(command) = self.state.set_call_mute(muted, deafened)
				&& !self.state.demo
			{
				self.command(command);
			}
		}
		if self.updater.sync(
			ctx,
			&self.runtime,
			&mut self.messaging.updates,
			!cfg!(debug_assertions)
				&& !self.fixture_only
				&& !self.state.demo
				&& (self.app_settings.loaded || self.app_settings.state.touched),
		) {
			// Installing needs a real exit, so this close must not stop at the tray.
			self.tray_window.quit(ctx);
		}
		self.state.expire_interaction(std::time::Instant::now());
		if self.state.interactions.busy() {
			ctx.request_repaint_after(Duration::from_millis(250));
		}
		self.poll_interaction_files(ctx);
		self.state.expire_verification();
		if self.state.verification().is_some() {
			ctx.request_repaint_after(Duration::from_secs(1));
		}
		if self.login.is_some()
			|| self.state.auth != AuthState::Authenticated
			|| ctx.input(|input| input.viewport().close_requested())
		{
			self.captcha.close();
			self.messaging.verification.active = false;
		}
		self.extensions.tick(
			&mut self.state,
			&mut self.messaging,
			ctx,
			&self.runtime,
			&self.window,
			self.fixture_only,
		);
		if self.extensions.api_proxy_ready() {
			let route = self.proxy_auth.tick(
				self.extensions.api_proxy(),
				&mut self.messaging.extensions.proxy_auth,
				&self.runtime,
				ctx,
				self.fixture_only,
			);
			self.api_proxy.send_if_modified(|current| {
				if *current == route {
					false
				} else {
					*current = route;
					true
				}
			});
		}
		self.sync_customization(ctx);
		#[cfg(feature = "demo")]
		if self.demo_typing
			&& let Some(channel) = self.state.selected
		{
			let wall = std::time::SystemTime::now();
			let timestamp = wall
				.duration_since(std::time::UNIX_EPOCH)
				.map(|age| age.as_secs())
				.unwrap_or_default();
			for user in [2, 3] {
				self.state.observe_typing_at(
					client_core::typing::Signal {
						channel,
						user: model::Id(user),
						timestamp,
					},
					wall,
					std::time::Instant::now(),
				);
			}
		}
		let mut tray_events = Vec::with_capacity(4);
		if let Some(tray) = &mut self.tray {
			// The Linux worker can refill event bits while this frame consumes them.
			for _ in 0..4 {
				let Some(event) = tray.take_event() else {
					break;
				};
				tray_events.push(event);
			}
		}
		#[cfg(target_os = "linux")]
		let quitting = tray_events.contains(&platform::tray::Event::Quit);
		for event in tray_events {
			match event {
				platform::tray::Event::Quit => {
					self.tray_window.quit(ctx);
				}
				platform::tray::Event::Show => self.tray_window.show(ctx),
				#[cfg(target_os = "linux")]
				platform::tray::Event::Minimize => {
					if !quitting {
						self.tray_window.minimize(ctx);
					}
				}
				platform::tray::Event::Unavailable => {
					self.tray = None;
					self.tray_error = Some(if cfg!(target_os = "linux") {
						"Tray unavailable. Start a StatusNotifier host, then toggle the tray off/on."
					} else {
						"Tray unavailable. The window will stay visible."
					});
					self.tray_window.show(ctx);
				}
			}
		}
		if self.instance.take_show_request() {
			self.tray_window.show(ctx);
		}
		self.tray_window.logic(
			ctx,
			self.background_available(),
			self.window.is_visible().is_some(),
		);
		// The hide command lands after this frame, so the flag leads reported visibility.
		// Occlusion can occur during macOS fullscreen transitions; it is not a request
		// to stop playback (which would also restore the window out of fullscreen).
		let hidden_or_closing = self.tray_window.hidden
			|| ctx.input(|input| {
				input.viewport().minimized == Some(true) || input.viewport().close_requested()
			});
		if self.state.user.is_none()
			|| (!self.state.demo && self.state.auth != AuthState::Authenticated)
			|| hidden_or_closing
		{
			self.audio.stop();
			self.messaging.audio().stop();
			self.video.stop();
			self.messaging.video().stop();
		}
		self.video.poll(self.messaging.video(), ctx);
		let audio = self.audio.poll();
		let player = self.messaging.audio();
		player.position = audio.position.as_secs_f64();
		player.duration = audio.duration.as_secs_f64();
		player.state = match audio.state {
			audio::State::Idle => ui::AudioState::Idle,
			audio::State::Loading => ui::AudioState::Loading,
			audio::State::Playing => ui::AudioState::Playing,
			audio::State::Paused => ui::AudioState::Paused,
			audio::State::Ended => ui::AudioState::Ended,
			audio::State::Failed(error) => ui::AudioState::Failed(error),
		};
		if self.state.auth != AuthState::Authenticated && !self.state.demo {
			self.notifications.clear();
		}
		if let Some(channel) = self.notifications.take_activation()
			&& self.state.auth == AuthState::Authenticated
		{
			self.tray_window.show(ctx);
			if let Some(command) = self.state.select(channel) {
				self.command(command);
			}
		}
		if let Some(alert) = self.notification_runtime.poll(
			&mut self.state,
			&mut self.messaging,
			&self.window,
			ctx,
			self.fixture_only,
		) {
			match alert {
				notification_runtime::Alert::Message {
					channel,
					title,
					body,
					avatar_key,
					image_path,
				} => {
					if self
						.notifications
						.notify_channel(channel, title, body, image_path)
						&& let Some(worker) = &self.avatars
					{
						worker.request(avatar_key);
					}
				}
			}
		}
		self.messaging.voice_ptt_active = self.messaging.voice_push_to_talk
			&& self.state.voice.active.is_some()
			&& (self.messaging.push_to_talk_down(ctx) || self.hotkeys.push_to_talk_down());
		self.messaging.voice_ptm_active = self.state.voice.active.is_some()
			&& (self.messaging.push_to_mute_down(ctx) || self.hotkeys.push_to_mute_down());
		if self.state.auth == AuthState::Authenticated || self.state.demo {
			self.poll_voice(ctx);
		} else {
			self.voice.stop();
		}
		self.sync_tray(ctx);
		if self.state.voice.active.is_some() {
			// Speaking, notices, remote video, devices, hotkeys and deadlines each wake the UI
			// themselves; this heartbeat only bounds a missed wake, so a call does not repaint at 20 Hz.
			ctx.request_repaint_after(std::time::Duration::from_secs(1));
		}
	}
	fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
		let ctx = ui.ctx().clone();
		let title_bar_height = if self.login.is_some() {
			platform::LOGIN_HEADER_HEIGHT
		} else if self.state.user.is_some() {
			ui::design::TITLE_BAR_HEIGHT
		} else {
			sign_in::SIGN_IN_HEADER_HEIGHT
		};
		self.tray_window.ui(&ctx);
		// Change native hints before drawing, so the clear color and panel alpha
		// agree for the whole frame. OS calls happen only when an effect changes.
		self.sync_window_effects();
		let (close_requested, dropped) = ctx.input_mut(|input| {
			(
				input.viewport().close_requested(),
				std::mem::take(&mut input.raw.dropped_files),
			)
		});
		ui::design::paint_backdrop(&ctx);
		let upload_allowed = self.state.user.is_some()
			&& self.state.gateway_connected
			&& self.state.freshness == model::Freshness::Fresh;
		// A forum container carries its own attachment permission for a post's first message.
		let can_attach = self.state.selected.is_some_and(|channel| {
			self.state.can_attach(channel) || self.state.can_attach_post(channel)
		});
		if let Some(paste) = &self.clipboard
			&& let Some(result) = paste.poll()
		{
			if paste.generation == self.state.generation
				&& Some(paste.channel) == self.state.selected
				&& self.state.user.is_some()
				&& !self.messaging.has_edit_in(self.state.selected)
			{
				match result {
					Ok(clipboard::Content::Text(text))
						if upload_allowed && can_attach && {
							let draft = self
								.state
								.drafts
								.get(&paste.channel)
								.map_or("", String::as_str);
							model::message_options::content(draft).0.chars().count()
								+ text.chars().count() > self.state.content_limit()
						} =>
					{
						// Text that cannot fit one message is attached as `message.txt`, like Discord.
						if let Err(error) =
							discord_api::upload::Source::pasted_text(text).and_then(|source| {
								self.uploads.select_pasted(
									paste.generation,
									paste.channel,
									vec![source],
									self.runtime.handle(),
									&ctx,
								)
							}) {
							self.messaging.toasts.push(ui::design::Level::Error, error);
						}
					}
					Ok(clipboard::Content::Text(text)) => {
						self.messaging.pasted_text = Some((paste.channel, paste.target, text));
					}
					Ok(clipboard::Content::File(source)) if upload_allowed && can_attach => {
						if let Err(error) = self.uploads.select_pasted(
							paste.generation,
							paste.channel,
							source,
							self.runtime.handle(),
							&ctx,
						) {
							self.messaging.toasts.push(ui::design::Level::Error, error);
						}
					}
					Ok(clipboard::Content::File(..)) => self.messaging.toasts.push(
						ui::design::Level::Error,
						"Attaching files is unavailable here",
					),
					Err(error) => self.messaging.toasts.push(ui::design::Level::Error, error),
				}
			}
			self.clipboard = None;
		}
		if !can_attach {
			self.uploads.cancel();
		}
		self.uploads.poll(
			self.state.generation,
			self.state.selected,
			self.state.user.is_some() && self.state.gateway_connected,
			&ctx,
		);
		if let Some(command) = self.uploads.image_send(&mut self.state, can_attach)
			&& !self.state.demo
		{
			// Explicit artwork Send finishes asynchronously; retain its prepared thumbnails.
			self.messaging.attachment_previews = self.uploads.previews();
			self.messaging.attachment_files = self.uploads.files();
			self.messaging.stage_pending_upload(&ctx, &command);
			if let Command::Send { channel, .. } = &command {
				self.messaging.draft_changes.push(*channel);
			}
			self.command(command);
		}
		// Move native handles once; never load dropped bytes on the rendering thread.
		if !dropped.is_empty() {
			if self.messaging.accepts_server_emoji_drops() {
				let paths: Vec<_> = dropped
					.into_iter()
					.take(11)
					.map(|file| file.path().to_path_buf())
					.collect();
				if !paths.is_empty() {
					self.messaging.queue_server_emoji_drop(paths);
				}
			} else if upload_allowed
				&& can_attach
				&& self.login.is_none()
				&& !self.confirming_close
				&& !self.confirming_logout
				&& !self.messaging.has_edit_in(self.state.selected)
				&& !self.downloads.is_active()
				&& let Some(channel) = self.state.selected
			{
				if let Err(error) = self.uploads.start_drop(
					self.state.generation,
					channel,
					self.runtime.handle(),
					&ctx,
					dropped,
				) {
					self.messaging.toasts.push(ui::design::Level::Error, error);
				}
			} else {
				self.messaging.toasts.push(
					ui::design::Level::Error,
					"File not attached; return to a connected conversation and drop it again",
				);
			}
		}
		// Offline fixtures may stage a synthetic attachment without any upload selection.
		if !self.state.demo || self.uploads.selection().is_some() {
			self.messaging.attachment = self
				.uploads
				.selection()
				.map(|(name, size)| (name.to_owned(), size));
			self.messaging.attachment_previews = self.uploads.previews();
			self.messaging.attachment_files = self.uploads.files();
		}
		self.messaging
			.external_upload
			.progress(self.uploads.public_progress());
		if let Some(result) = self.uploads.take_public_result() {
			self.messaging.external_upload.complete(result);
		}
		self.messaging.upload_busy = self.uploads.busy() || self.clipboard.is_some();
		self.messaging.attach_busy = !self.uploads.accepting();
		self.messaging.attachment_loading = self.uploads.loading();
		if let Some(notice) = self.uploads.take_notice() {
			self.messaging.toasts.push(ui::design::Level::Error, notice);
		}
		if !self.state.demo {
			let (progress, sending) = self.uploads.transfer_progress();
			self.messaging.update_upload_progress(progress, sending);
		}
		if self.state.user.is_none() {
			self.downloads.cancel();
		}

		let download_status = match self.downloads.poll() {
			downloads::Status::Idle | downloads::Status::Choosing => String::new(),
			downloads::Status::Downloading { total: 0, .. } => "Loading image…".into(),
			downloads::Status::Downloading { received, total } => {
				format!("Downloading: {} / {} KiB", received / 1024, total / 1024)
			}
			downloads::Status::Saved | downloads::Status::Cancelled | downloads::Status::Copied => {
				String::new()
			}
			downloads::Status::Failed(error) => (*error).into(),
		};
		self.messaging.downloads().active = self.downloads.is_active();
		self.messaging.downloads().status = download_status;
		if close_requested && self.extensions.cleanup_pending() {
			self.extension_close_pending = true;
			ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
		}
		if self.extension_close_pending && !self.extensions.cleanup_pending() {
			self.extension_close_pending = false;
			ctx.send_viewport_cmd(egui::ViewportCommand::Close);
		}
		if close_requested {
			self.downloads.cancel();
		}
		if close_requested && self.downloads.is_active() {
			self.download_close_pending = true;
			ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
		}
		if self.download_close_pending
			&& !self.downloads.is_active()
			&& (!self.confirming_close || self.close_approved)
		{
			self.download_close_pending = false;
			ctx.send_viewport_cmd(egui::ViewportCommand::Close);
		}
		self.poll_avatars(&ctx);
		if let Some((scope, result)) = self.group_icon.poll(&self.state) {
			self.messaging.accept_group_icon(&ctx, scope, result);
		}
		if let Some((scope, result)) = self
			.create_server_icon
			.poll_scoped(self.state.generation, |_| true)
		{
			self.messaging
				.accept_create_server_icon(&ctx, scope, result);
		}
		if let Some((scope, result)) = self
			.profile_avatar
			.poll_scoped(self.state.generation, |user| {
				self.state.user.as_ref().is_some_and(|own| own.id == user)
			}) {
			self.messaging.accept_profile_picture(&ctx, scope, result);
		}
		if let Some((scope, result)) = self.server_icon.poll_server(&self.state) {
			self.messaging.accept_server_icon(&ctx, scope, result);
		}
		if let Some((_, result)) = self.role_icon.poll_scoped(self.state.generation, |guild| {
			self.role_icon_scope.is_some_and(|scope| {
				scope.1 == guild
					&& self.state.server_admin.guild == Some(guild)
					&& self.state.can_edit_role_icon(guild, scope.2)
			})
		}) && let Some(scope) = self.role_icon_scope.take()
		{
			self.messaging.accept_server_role_icon(&ctx, scope, result);
		}

		if let Some((scope, result)) = self.emoji_upload.poll(self.state.generation, |guild| {
			self.state.server_admin.guild == Some(guild) && self.state.can_create_guild_emoji(guild)
		}) {
			self.messaging.accept_server_emojis(&ctx, scope, result);
		}
		if let Some((scope, result)) = self.sticker_upload.poll(self.state.generation, |guild| {
			self.state.server_admin.guild == Some(guild)
				&& self.state.can_create_guild_sticker(guild)
		}) {
			self.messaging.accept_server_sticker(&ctx, scope, result);
		}
		self.messaging.voice_available = true;
		if close_requested
			&& !self.close_approved
			&& ((self.state.demo && self.state.has_unsent())
				|| self
					.state
					.pending
					.iter()
					.any(|p| p.delivery != Delivery::Confirmed)
				|| self.messaging.has_edit()
				|| self.messaging.has_server_settings_changes()
				|| self.messaging.extensions.theme_editor_dirty()
				|| self.state.server_settings.pending
				|| self.state.server_admin.pending
				|| self.uploads.has_unsent()
				|| self.messaging.external_upload.has_unsent()
				|| self.forgetting
				|| self.messaging.startup_busy
				|| self.avatar_cleanup.is_some()
				|| self.cache_pending > 0
				|| self.cache_clears.pending()
				|| (!self.fixture_only && self.app_settings.state.needs_attention())
				|| (!self.fixture_only && self.reading.needs_attention())
				|| (!self.fixture_only && self.game_activity.needs_attention())
				|| (!self.fixture_only && self.tray_setting.needs_attention())
				|| self.cache_error)
		{
			ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
			self.confirming_close = true;
		}
		if self.login.is_some() {
			let p = ui::design::palette(ui);
			egui::Panel::top("login-header")
				.exact_size(platform::LOGIN_HEADER_HEIGHT)
				.show_separator_line(false)
				.frame(
					egui::Frame::NONE
						.fill(ui::design::window_palette(ui).surface)
						.stroke(egui::Stroke::new(1.0, p.border))
						.inner_margin(egui::Margin::symmetric(16, 0)),
				)
				.show(ui, |ui| {
					ui::design::window_drag(ui, ui.max_rect());
					ui.horizontal_centered(|ui| {
						ui.add_space(self.traffic_light_inset());
						let (rect, _) =
							ui.allocate_exact_size(egui::vec2(32.0, 32.0), egui::Sense::hover());
						ui.painter().rect_filled(rect, 8, p.accent);
						ui::icons::paint(
							ui.painter(),
							ui::icons::Icon::Serein,
							rect.shrink(7.0),
							p.accent_text,
						);
						ui.add_space(4.0);
						ui.vertical(|ui| {
							ui.spacing_mut().item_spacing.y = 1.0;
							ui.label(
								ui::design::semibold(
									ui,
									ui::i18n::translate("main-ui-sign-in-to-discord"),
									15.0,
								)
								.color(p.text_strong),
							);
							ui.label(
								egui::RichText::new(ui::i18n::translate(
									"main-ui-discord-com-temporary-login-window-passwords-and-2fa-never-leave",
								))
								.size(12.0)
								.color(p.muted),
							);
						});
						ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
							if !self.messaging.hide_title_bar {
								ui::design::window_controls(ui);
							}
							if ui
								.add(
									egui::Button::new(
										ui::design::medium(
											ui,
											ui::i18n::translate("main-ui-cancel"),
											13.0,
										)
										.color(p.text_strong),
									)
									.fill(p.raised)
									.stroke(egui::Stroke::new(1.0, p.border))
									.corner_radius(6)
									.min_size(egui::vec2(0.0, 32.0)),
								)
								.clicked()
							{
								self.login = None;
								self.state.auth = AuthState::Unauthenticated;
							}
						});
					});
				});
			egui::CentralPanel::default()
				.frame(egui::Frame::NONE.fill(p.canvas))
				.show(ui, |ui| {
					ui.centered_and_justified(|ui| {
						let default_quote = ui::i18n::translate("main-ui-loading-discord-com");
						const QUOTES: &[&str] = &[
							"Connecting to Discord…",
							"Warming up voice & text channels…",
							"Syncing guild state…",
						];
						let quote = ui::vencord_mods::select_loading_quote(
							QUOTES,
							self.frame_metrics.reflows.0 as usize,
							default_quote.as_str(),
							self.messaging.loading_quotes.into(),
						);
						ui.label(egui::RichText::new(quote).color(p.muted));
					});
				});
			if let Some(login) = &self.login {
				login.resize(&self.window);
			}
		} else if self.state.user.is_some() {
			self.messaging.storage_status = self.cache_status;
			self.messaging.notification_status = self.notifications.status().label();
			if self.app_settings.state.failed {
				self.messaging.notification_sound_status = "Could not save device notification settings. Changes apply only until restart.";
			}
			let mut commands = self.messaging.show(ui, &mut self.state);
			self.extensions.cancel_stale_message_events(&self.state);
			self.choose_interaction_files(&ctx);
			if let Some(command) = self.captcha.sync(
				&mut self.state,
				&mut self.messaging,
				&self.window,
				&ctx,
				!self.fixture_only && !self.confirming_close && !self.confirming_logout,
			) {
				commands.push(command);
			}
			let player = self.messaging.audio();
			if !player.seen
				|| player.active.is_none()
				|| (!self.state.demo && self.state.auth != AuthState::Authenticated)
			{
				self.audio.stop();
				player.stop();
			}
			if let Some(command) = player.command.take() {
				match command {
					ui::AudioCommand::Play(attachment) => {
						self.audio.volume(player.volume);
						if let Err(error) = self.audio.start(
							attachment,
							self.runtime.handle(),
							&ctx,
							self.fixture_only || self.state.demo,
						) {
							player.state = ui::AudioState::Failed(error);
						}
					}
					ui::AudioCommand::Pause(paused) => self.audio.pause(paused),
					ui::AudioCommand::Seek(seconds) => {
						self.audio.seek(Duration::from_secs_f64(seconds))
					}
					ui::AudioCommand::Volume(volume) => self.audio.volume(volume),
					ui::AudioCommand::Stop => self.audio.stop(),
				}
			}
			let player = self.messaging.video();
			if self.state.demo
				&& let Some(pause) = self.demo_video_autoplay
				&& let Some(message) = self.state.timeline.get(model::Id(601))
				&& let Some(attachment) = message.attachments.first().cloned()
			{
				if player.active.is_none() {
					player.active = Some((message.channel, message.id, attachment.clone()));
					player.state = ui::VideoState::Loading;
					player.seen = true;
					player.command = Some(ui::VideoCommand::Play(attachment));
				} else if player.state == ui::VideoState::Playing && player.position > 1.0 {
					if pause {
						player.command = Some(ui::VideoCommand::Pause(true));
					}
					self.demo_video_autoplay = None;
				}
			}
			if !player.seen
				|| player.active.is_none()
				|| (!self.state.demo && self.state.auth != AuthState::Authenticated)
			{
				self.video.stop();
				player.stop();
			}
			if let Some(command) = player.command.take() {
				self.video.command(
					command,
					player,
					self.runtime.handle(),
					&ctx,
					self.fixture_only || self.state.demo,
				);
			}
			self.notifications.set_enabled(
				self.messaging.notifications_enabled
					&& (!self.fixture_only || self.messaging.notification_test_available),
			);
			if std::mem::take(&mut self.messaging.notification_test_requested)
				&& self.messaging.notification_test_available
			{
				self.notifications.notify();
			}
			// Revalidate scope after navigation without polling workers a second time.
			self.uploads.revalidate_scope(
				self.state.generation,
				self.state.selected,
				self.state.user.is_some() && self.state.gateway_connected,
			);
			if !self.state.selected.is_some_and(|channel| {
				self.state.can_attach(channel) || self.state.can_attach_post(channel)
			}) {
				self.uploads.cancel();
			}
			if let Some(index) = self.messaging.host_attachment_requested.take()
				&& let Some(channel) = self.state.selected
				&& self.state.can_send(channel)
				&& !self.uploads.busy()
				&& let Some((filename, bytes)) = self.messaging.attachment_files.get(index).cloned()
			{
				self.messaging.external_upload.open(
					self.state.generation,
					channel,
					index,
					self.uploads.public_selection_key(index),
					filename,
					bytes,
				);
			}
			if std::mem::take(&mut self.messaging.external_upload.cancel_requested) {
				self.uploads.cancel_public();
			}
			if let Some(ui::external_upload::Request {
				generation,
				channel,
				index,
				key,
				filename,
				bytes,
				host,
			}) = self.messaging.external_upload.request.take()
			{
				let result = if generation != self.state.generation
					|| self.state.selected != Some(channel)
					|| !self.state.can_send(channel)
				{
					Err(model::public_upload::Error::ConversationChanged)
				} else {
					self.uploads.start_external(
						index,
						key,
						generation,
						channel,
						&filename,
						bytes,
						host,
						self.runtime.handle(),
						&ctx,
						self.state.demo,
					)
				};
				if let Err(error) = result {
					self.messaging.external_upload.complete(Err(error));
				}
			}
			if let Some(index) = self.messaging.remove_attachment_index.take() {
				self.uploads.remove_at(index);
				if self.state.demo {
					self.messaging.attachment = None;
					self.messaging.attachment_files.clear();
					self.messaging.attachment_previews.clear();
				}
			}
			if std::mem::take(&mut self.messaging.remove_attachment_requested) {
				self.uploads.remove();
				self.messaging.attachment = None;
				self.messaging.attachment_files.clear();
				self.messaging.attachment_previews.clear();
			}
			if std::mem::take(&mut self.messaging.cancel_upload_requested) {
				// The timeline row cancels its own upload, not files loading for the next message.
				self.uploads.cancel_transfer();
			}
			if let Some((generation, channel, assets, draft)) =
				self.messaging.image_share_requested.take()
				&& generation == self.state.generation
				&& self.state.selected == Some(channel)
				&& self.state.can_send(channel)
				&& self.state.can_attach(channel)
				&& let Err(error) = self.uploads.start_image_share(
					self.state.generation,
					channel,
					(assets, draft),
					self.runtime.handle(),
					&ctx,
					self.state.demo,
				) {
				self.state.status = error;
			}
			if let Some(request) = self.messaging.attachment_paste_requested.take()
				&& let Some(channel) = self.state.selected
			{
				if self.clipboard.is_none() {
					self.clipboard = Some(clipboard::Paste::start(
						self.state.generation,
						channel,
						request,
						self.runtime.handle(),
						&ctx,
					));
				} else {
					self.messaging.toasts.push(
						ui::design::Level::Error,
						"Wait for the current paste to finish",
					);
				}
			}
			if std::mem::take(&mut self.messaging.attach_requested)
				&& let Some(channel) = self.state.selected
				&& (self.state.can_attach(channel) || self.state.can_attach_post(channel))
				&& let Err(error) = self.uploads.start_choose(
					self.state.generation,
					channel,
					self.runtime.handle(),
					&ctx,
					self.window.clone(),
				) {
				self.state.status = error;
			}
			if std::mem::take(&mut self.messaging.downloads().dismiss_requested) {
				self.downloads.dismiss();
			}
			if std::mem::take(&mut self.messaging.downloads().cancel_requested) {
				self.downloads.cancel();
			}
			if let Some((media, copy)) = self.messaging.downloads().embed_request.take()
				&& !self.state.demo
				&& !self.fixture_only
				&& let Err(error) = self.downloads.start_embed(
					media,
					copy,
					self.runtime.handle(),
					&ctx,
					self.window.clone(),
				) {
				self.state.status = error;
			}
			if let Some(attachment) = self.messaging.downloads().copy_request.take()
				&& !self.state.demo
				&& !self.fixture_only
				&& let Err(error) =
					self.downloads
						.start_copy(attachment, self.runtime.handle(), &ctx)
			{
				self.state.status = error;
			}
			if let Some(attachment) = self.messaging.downloads().request.take()
				&& !self.state.demo
				&& !self.fixture_only
				&& let Err(error) = self.downloads.start(
					attachment,
					self.runtime.handle(),
					&ctx,
					self.window.clone(),
				) {
				self.state.status = error;
			}

			if let Some(scope) = self.messaging.take_profile_picture_request() {
				let result = if scope.0 != self.state.generation
					|| !self
						.state
						.user
						.as_ref()
						.is_some_and(|own| own.id == scope.1)
				{
					Err("Sign in before changing your profile picture")
				} else {
					self.profile_avatar.start(
						scope,
						self.runtime.handle(),
						&ctx,
						self.window.clone(),
						"Choose profile picture",
						256,
					)
				};
				if let Err(error) = result {
					self.messaging
						.accept_profile_picture(&ctx, scope, Err(error));
				}
			}
			if let Some(scope) = self.messaging.take_group_icon_request() {
				let result = if scope.0 != self.state.generation || !self.state.is_group_dm(scope.1)
				{
					Err("This group is no longer available")
				} else {
					self.group_icon.start(
						scope,
						self.runtime.handle(),
						&ctx,
						self.window.clone(),
						"Choose group icon",
						256,
					)
				};
				if let Err(error) = result {
					self.messaging.accept_group_icon(&ctx, scope, Err(error));
				}
			}
			if let Some(scope) = self.messaging.take_create_server_icon_request() {
				let result = if scope.0 != self.state.generation || scope.1 != model::Id(0) {
					Err("This server draft is no longer available")
				} else {
					self.create_server_icon.start(
						scope,
						self.runtime.handle(),
						&ctx,
						self.window.clone(),
						"Choose server icon",
						256,
					)
				};
				if let Err(error) = result {
					self.messaging
						.accept_create_server_icon(&ctx, scope, Err(error));
				}
			}
			if let Some(scope) = self.messaging.take_server_role_icon_request() {
				let result = if scope.0 != self.state.generation
					|| !self.state.can_edit_role_icon(scope.1, scope.2)
				{
					Err("You can no longer change this role icon")
				} else {
					self.role_icon.start(
						(scope.0, scope.1, scope.3),
						self.runtime.handle(),
						&ctx,
						self.window.clone(),
						"Choose role icon",
						128,
					)
				};
				match result {
					Ok(()) => self.role_icon_scope = Some(scope),
					Err(error) => self
						.messaging
						.accept_server_role_icon(&ctx, scope, Err(error)),
				}
			}
			if let Some(scope) = self.messaging.take_server_icon_request() {
				let result =
					if scope.0 != self.state.generation || !self.state.can_manage_guild(scope.1) {
						Err("You can no longer manage this server")
					} else {
						self.server_icon.start(
							scope,
							self.runtime.handle(),
							&ctx,
							self.window.clone(),
							"Choose server icon",
							512,
						)
					};
				if let Err(error) = result {
					self.messaging.accept_server_icon(&ctx, scope, Err(error));
				}
			}
			if let Some((generation, guild, request, paths)) =
				self.messaging.take_server_emoji_request()
			{
				let scope = (generation, guild, request);
				let result = if generation != self.state.generation
					|| !self.state.can_create_guild_emoji(guild)
				{
					Err("You can no longer upload emoji to this server")
				} else {
					self.emoji_upload.start(
						scope,
						paths,
						self.runtime.handle(),
						&ctx,
						self.window.clone(),
					)
				};
				if let Err(error) = result {
					self.messaging.accept_server_emojis(&ctx, scope, Err(error));
				}
			}
			if let Some((generation, guild, request)) = self.messaging.take_server_sticker_request()
			{
				let scope = (generation, guild, request);
				let result = if generation != self.state.generation
					|| !self.state.can_create_guild_sticker(guild)
				{
					Err("You can no longer upload stickers to this server")
				} else {
					self.sticker_upload.start(
						scope,
						self.runtime.handle(),
						&ctx,
						self.window.clone(),
					)
				};
				if let Err(error) = result {
					self.messaging
						.accept_server_sticker(&ctx, scope, Err(error));
				}
			}
			for key in self.messaging.take_avatar_requests() {
				if !self
					.avatars
					.as_ref()
					.is_some_and(|worker| worker.request(key.clone()))
				{
					self.messaging.accept_avatar(&ctx, key, None);
				}
			}
			// Idle frames are freed on a pass, so an otherwise idle window wakes once for them.
			if let Some(at) = self.messaging.avatar_release_at() {
				ctx.request_repaint_after(at.saturating_duration_since(std::time::Instant::now()));
			}
			if std::mem::take(&mut self.messaging.reconnect_requested) {
				if self.state.auth == AuthState::Authenticated {
					if let Some(connection) = &self.connection {
						connection.reconnect();
						self.state.status = "Reconnecting to Discord…";
					}
				} else {
					if let Some(store) = &mut self.store {
						store.cancel_load();
					}
					let wake = ctx.clone();
					match platform::LoginView::open(self.window.clone(), move || {
						wake.request_repaint()
					}) {
						Ok(login) => self.login = Some(login),
						Err(error) => self.state.status = error.label(),
					}
				}
			}
			let draft_changes = std::mem::take(&mut self.messaging.draft_changes);
			for channel in draft_changes {
				let content = recovery_draft(&self.state, channel);
				self.queue_cache(cache::Operation::SaveDraft { channel, content });
			}
			if self.messaging.clear_cache_requested {
				self.messaging.clear_cache_requested = false;
				self.state.clear_cached_history();
				self.clear_avatars(&ctx);
				self.queue_cache(cache::Operation::ClearHistory);
			}
			if let Some(command) = self.state.take_gif_favorites_command() {
				commands.push(command);
			}
			for command in commands {
				self.command(command);
			}
			if self.messaging.logout_requested {
				self.messaging.logout_requested = false;
				self.request_session_end(&ctx, SessionEnd::Logout);
			}
		} else if let Some(stage) = self.restoring() {
			self.restoring_screen(ui, &stage);
		} else {
			self.sign_in_screen(ui);
		}
		// Outside the signed-in branch so leaving an account still restores the window mode.
		let video = self.messaging.video().take_fullscreen_request();
		let voice = self.messaging.take_voice_fullscreen_request();
		for fullscreen in [video, voice].into_iter().flatten() {
			self.window.set_fullscreen(
				fullscreen
					.then(|| winit::window::Fullscreen::Borderless(self.window.current_monitor())),
			);
		}
		#[cfg(feature = "demo")]
		if let Some(diagnostic) = &self.rendering_demo {
			diagnostic.show(&ctx, &self.window);
		}
		let appearance = ctx.options(|options| options.theme_preference);
		#[cfg(target_os = "linux")]
		if self.window.is_decorated() == self.messaging.hide_window_decorations {
			self.window
				.set_decorations(!self.messaging.hide_window_decorations);
		}
		#[cfg(target_os = "windows")]
		if self.window.is_decorated() != self.messaging.hide_title_bar {
			self.window.set_decorations(self.messaging.hide_title_bar);
			align_undecorated_surface(&self.window);
		}
		#[cfg(target_os = "macos")]
		if let Err(error) =
			platform::window::set_native_title_bar(&self.window, self.messaging.hide_title_bar)
		{
			self.messaging.hide_title_bar = false;
			self.state.status = error;
		}
		if !self.messaging.hide_title_bar {
			frame.set_traffic_lights_position(&ctx, egui::Rangef::new(0.0, title_bar_height), 12.0);
		}
		self.sync_customization(&ctx);
		self.save_app_preferences();
		self.messaging.updates_save_failed = self.app_settings.state.failed;
		self.save_reading_preferences(&ctx);
		self.sync_own_presence(&ctx);
		self.sync_game_activity(&ctx);
		self.startup.sync(
			&ctx,
			&self.runtime,
			&mut self.messaging,
			self.fixture_only || self.state.demo,
		);
		if appearance != self.appearance {
			self.appearance = appearance;
			self.appearance_changed = true;
			let preference = match appearance {
				egui::ThemePreference::System => local_store::Appearance::System,
				egui::ThemePreference::Light => local_store::Appearance::Light,
				egui::ThemePreference::Dark => local_store::Appearance::Dark,
			};
			self.queue_cache_for(model::Id(0), cache::Operation::SaveAppearance(preference));
		}
		if std::mem::take(&mut self.state.gifs.favorites_changed) {
			let favorites = self.state.gifs.favorites.clone();
			self.queue_cache(cache::Operation::SaveGifFavorites(favorites));
		}
		if !self.fixture_only
			&& !self.state.demo
			&& let Some(user) = &self.state.user
		{
			self.cache_pending += usize::from(queue_channel_preferences(
				self.cache.as_ref(),
				&mut self.messaging,
				self.state.generation,
				user.id,
			));
		}
		if self.messaging.channel_preferences_changed
			&& !self.messaging.channel_preferences_save_pending
		{
			self.messaging.channel_preferences_changed = false;
			if !self.state.demo && !self.fixture_only {
				self.messaging.channel_preferences_save_pending =
					self.queue_cache(cache::Operation::SaveChannelPreferences(
						self.messaging.channel_preferences.clone(),
					));
				self.messaging.channel_preferences_status =
					if self.messaging.channel_preferences_save_pending {
						""
					} else {
						"Could not save channel preferences."
					};
			}
		}
		if let Some(variant) = self.messaging.theme_variant_changed.take() {
			self.variant_changed = true;
			let key = (variant != ui::design::Variant::Standard).then(|| variant.key().to_owned());
			self.queue_cache_for(model::Id(0), cache::Operation::SaveThemeVariant(key));
		}
		let switch = self.messaging.switch_account_requested.take();
		let add = std::mem::take(&mut self.messaging.add_account_requested);
		let forget = self.messaging.forget_account_requested.take();
		// Fixture builds render the switcher for captures but never end their offline session.
		if !self.fixture_only {
			if let Some(account) = switch
				&& self
					.state
					.user
					.as_ref()
					.is_none_or(|user| user.id != account)
			{
				self.request_session_end(&ctx, SessionEnd::Switch(account));
			}
			if add {
				self.request_session_end(&ctx, SessionEnd::Add);
			}
			if let Some(account) = forget {
				self.confirming_forget = Some(account);
			}
		}
		self.sync_account_roster();
		self.confirm_forget_dialog(&ctx);
		if self.confirming_close || self.confirming_logout {
			let public_upload_note = self
				.messaging
				.external_upload
				.has_unsent()
				.then(|| ui::i18n::translate("public-upload-leave"));
			let mut notes: Vec<&str> = Vec::new();
			if let Some(note) = public_upload_note.as_deref() {
				notes.push(note);
			}
			if self.messaging.extensions.theme_editor_dirty() {
				notes.push("Unsaved theme changes will be discarded.");
			}
			if self.forgetting {
				notes.push("Wait for saved-login removal to finish.");
			}
			if self.extensions.cleanup_pending() {
				notes.push("Removing extension data before closing.");
			}
			if self.cache_clears.pending() {
				notes.push(
					"Cached history cleanup is pending; closing now may leave deleted messages on disk.",
				);
			}
			if !self.fixture_only && self.app_settings.state.needs_attention() {
				notes.push(self.app_settings.state.status());
			}
			if !self.fixture_only && self.reading.needs_attention() {
				notes.push(self.reading.status());
			}
			if !self.fixture_only && self.game_activity.needs_attention() {
				notes.push(self.game_activity.status());
			}
			if !self.fixture_only && self.tray_setting.needs_attention() {
				notes.push(self.tray_setting.status());
			}
			let mut confirm = ui::dialog::Confirm::new(
				"leave-session",
				if self.confirming_logout && !self.end_intent.forgets() {
					"Leave this account?"
				} else {
					"Leave this session?"
				},
				if self.confirming_logout && !self.end_intent.forgets() {
					"Saved text drafts survive the switch; selected files must be reselected. This account stays in the switcher."
				} else {
					"Saved text drafts survive exit; selected files must be reselected. Logging out removes local account data."
				},
			)
			.danger()
			.confirm_label("Discard and Continue")
			.cancel_label("Keep Working")
			.enabled(!self.forgetting);
			if !notes.is_empty() {
				confirm = confirm.note(ui::dialog::Level::Warning, notes.join("\n"));
			}
			match confirm.show(&ctx) {
				Some(ui::dialog::Choice::Confirmed) => {
					if self.confirming_close {
						self.close_approved = true;
						self.uploads.cancel();
						if self.downloads.is_active() {
							self.downloads.cancel();
							self.download_close_pending = true;
						} else {
							ctx.send_viewport_cmd(egui::ViewportCommand::Close);
						}
					} else {
						let intent = self.end_intent;
						self.finish_session_end(&ctx, intent);
					}
				}
				Some(ui::dialog::Choice::Cancelled) => {
					self.updater.cancel_restart();
					self.confirming_close = false;
					self.tray_window.cancel_quit();
					self.extension_close_pending = false;
					self.confirming_logout = false;
					self.end_intent = SessionEnd::Logout;
					self.download_close_pending = false;
				}
				None => {}
			}
		}
		ui::design::window_resize(&ctx);
		self.frame_metrics.reflows = self.messaging.timeline_reflows();
		self.frame_metrics.finish();
	}
}
