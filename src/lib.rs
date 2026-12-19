mod commands;
mod economy;
mod extras;
mod inspect;
mod location;
mod mobs;
mod state;
mod teleport;
mod tools;
mod vanish;

use std::{
    path::Path,
    sync::{Arc, Mutex},
};

use pumpkin_plugin_api::{
    Context, Player, Plugin, PluginMetadata, Server,
    common::{NamedColor, RgbColor},
    events::{
        BlockBreakEvent, BlockPlaceEvent, EntityTargetEvent, EntityTargetLivingEntityEvent,
        EventHandler, EventPriority, EventRef, InventoryClickEvent, InventoryCloseEvent,
        PacketReceivedEvent, PlayerAnimationEvent, PlayerChatEvent, PlayerCommandPreprocessEvent,
        PlayerInteractEntityEvent, PlayerInteractEvent, PlayerJoinEvent, PlayerLeaveEvent,
    },
    permissions::FS_WRITE_DATA,
    register_plugin, scheduler,
    text::TextComponent,
    uuid,
};

use state::State;

type Shared = Arc<Mutex<State>>;

struct PumpkinEss(Mutex<Option<Shared>>);

impl Plugin for PumpkinEss {
    fn new() -> Self {
        Self(Mutex::new(None))
    }

    fn metadata(&self) -> PluginMetadata {
        PluginMetadata {
            name: "pumpkiness".into(),
            version: env!("CARGO_PKG_VERSION").into(),
            description: env!("CARGO_PKG_DESCRIPTION").into(),
            authors: vec!["PumpkinEss contributors".into()],
            dependencies: vec![],
            permissions: vec![FS_WRITE_DATA.into()],
        }
    }

    async fn on_load(&self, context: Context) -> Result<(), String> {
        let state = Arc::new(Mutex::new(State::load(Path::new(
            &context.get_data_folder(),
        ))?));
        commands::register(&context, &state).await?;
        *self.0.lock().unwrap() = Some(state.clone());
        let messages = state
            .lock()
            .unwrap()
            .config
            .messages
            .route_private_message_aliases;
        let aliases = BuiltinAliases {
            messages,
            state: state.clone(),
        };
        context.register_event_handler::<PacketReceivedEvent, _>(
            SuggestionAliases(messages),
            EventPriority::High,
            true,
        );
        context.register_event_handler::<PlayerCommandPreprocessEvent, _>(
            aliases,
            EventPriority::Normal,
            true,
        );
        context.register_event_handler::<PlayerChatEvent, _>(
            PlayerEvents(state.clone()),
            EventPriority::High,
            true,
        );
        context.register_event_handler::<PlayerInteractEvent, _>(
            PlayerEvents(state.clone()),
            EventPriority::Highest,
            true,
        );
        context.register_event_handler::<BlockBreakEvent, _>(
            PlayerEvents(state.clone()),
            EventPriority::High,
            true,
        );
        context.register_event_handler::<BlockPlaceEvent, _>(
            PlayerEvents(state.clone()),
            EventPriority::High,
            true,
        );
        context.register_event_handler::<PlayerInteractEntityEvent, _>(
            PlayerEvents(state.clone()),
            EventPriority::High,
            true,
        );
        context.register_event_handler::<PlayerAnimationEvent, _>(
            PlayerEvents(state.clone()),
            EventPriority::Normal,
            false,
        );
        context.register_event_handler::<InventoryClickEvent, _>(
            PlayerEvents(state.clone()),
            EventPriority::High,
            true,
        );
        context.register_event_handler::<InventoryCloseEvent, _>(
            PlayerEvents(state.clone()),
            EventPriority::Normal,
            true,
        );
        context.register_event_handler::<PlayerJoinEvent, _>(
            PlayerEvents(state.clone()),
            EventPriority::High,
            true,
        );
        context.register_event_handler::<PlayerLeaveEvent, _>(
            PlayerEvents(state.clone()),
            EventPriority::High,
            true,
        );
        context.register_event_handler::<EntityTargetEvent, _>(
            PlayerEvents(state.clone()),
            EventPriority::High,
            true,
        );
        context.register_event_handler::<EntityTargetLivingEntityEvent, _>(
            PlayerEvents(state.clone()),
            EventPriority::High,
            true,
        );
        let vanished = state.clone();
        scheduler::schedule_repeating_task(5, 5, move |server| {
            let vanished = vanished.clone();
            async move { extras::maintain_vanish(&vanished, &server).await }
        });
        let cleanup = state.clone();
        scheduler::schedule_repeating_task(20, 20, move |server| {
            let cleanup = cleanup.clone();
            async move {
                tools::check_activity(&cleanup, &server);
                vanish::refresh(&cleanup, &server);
                let mut state = cleanup.lock().unwrap();
                state.expire_requests();
                state.teleports.expire_cooldowns();
            }
        });
        if state.lock().unwrap().config.teleports.warmup_seconds > 0 {
            scheduler::schedule_repeating_task(1, 1, move |server| {
                let state = state.clone();
                async move { teleport::tick(&state, &server).await }
            });
        }
        Ok(())
    }

    async fn on_unload(&self, context: Context) -> Result<(), String> {
        let shared = self.0.lock().unwrap().take();
        if let Some(shared) = shared {
            let server = context.get_server();
            let hidden = std::mem::take(&mut shared.lock().unwrap().vanished);
            for (id, previous) in hidden {
                if let Some(player) = teleport::online(&server, &id) {
                    extras::visibility(&server, &player, false, previous);
                    extras::sync_equipment(&shared, &server, &player, false).await;
                }
            }
        }
        Ok(())
    }
}

register_plugin!(PumpkinEss);

struct BuiltinAliases {
    messages: bool,
    state: Shared,
}

// Native suggestions run before command preprocessing and include hidden players.
struct SuggestionAliases(bool);

impl EventHandler<PacketReceivedEvent> for SuggestionAliases {
    async fn handle(&self, _: Server, handle: EventRef<'_, PacketReceivedEvent>) {
        use pumpkin_plugin_api::{host::event::ServerboundPacket, java_packets as java};
        let Ok(mut event) = handle.get() else { return };
        if event.cancelled {
            return;
        }
        let ServerboundPacket::Java(java::ServerboundPacket::SCommandSuggestion(request)) =
            &event.packet
        else {
            return;
        };
        let Some((command, args)) = request.command.split_once(' ') else {
            return;
        };
        // Same-width aliases preserve both packet lengths and completion offsets.
        // Pumpkin applies changes to raw_payload, not the decoded packet view.
        let alias = match command.to_ascii_lowercase().as_str() {
            "/msg" if self.0 => "/epm",
            "/tell" if self.0 => "/emsg",
            "/w" if self.0 => "/m",
            "/tp" if !args.contains('@') && args.matches(' ').count() <= 1 => "/to",
            _ => return,
        };
        if event.raw_payload.ends_with(request.command.as_bytes()) {
            let start = event.raw_payload.len() - request.command.len();
            event.raw_payload[start..start + command.len()].copy_from_slice(alias.as_bytes());
            let _ = handle.set(event);
        }
    }
}

impl EventHandler<PlayerCommandPreprocessEvent> for BuiltinAliases {
    async fn handle(&self, server: Server, handle: EventRef<'_, PlayerCommandPreprocessEvent>) {
        let Ok(mut event) = handle.get() else { return };
        // Pumpkin already owns these command names. Route player invocations
        // through the plugin's permission check and ignore list.
        if !event.cancelled {
            let command = event.command.trim_start();
            let command = command.strip_prefix('/').unwrap_or(command);
            let end = command.find(char::is_whitespace).unwrap_or(command.len());
            let rest = &command[end..];
            if !command[..end].eq_ignore_ascii_case("afk") {
                tools::return_from_afk(&self.state, &server, &event.player);
            }
            let args = rest.split_whitespace().collect::<Vec<_>>();
            match command[..end].to_ascii_lowercase().as_str() {
                "list" if args.is_empty() => event.command = "ls".into(),
                "tp" if args.len() <= 2 && !rest.contains('@') => {
                    event.command = format!("etp{rest}")
                }
                "msg" | "tell" | "w" if self.messages => event.command = format!("emsg{rest}"),
                "i" | "ei" => event.command = format!("eitem{rest}"),
                "gamemode" if !rest.contains('@') && args.len() <= 2 => {
                    event.command = format!("gm{rest}")
                }
                "time" => {
                    if let ["set", value @ ("day" | "night")] = args.as_slice() {
                        event.command = (*value).into();
                    }
                }
                "weather" => match args.as_slice() {
                    ["clear"] => event.command = "sun".into(),
                    [value @ ("rain" | "thunder")] => event.command = (*value).into(),
                    _ => {}
                },
                "give"
                    if matches!(args.as_slice(), ["@s", _] | ["@s", _, _])
                        && !rest.contains('[') =>
                {
                    event.command = format!("eitem {}", args[1..].join(" "));
                }
                "item" if !matches!(rest.split_whitespace().next(), Some("replace" | "modify")) => {
                    event.command = format!("eitem{rest}");
                }
                _ => {}
            }
        }
        let _ = handle.set(event);
    }
}

struct PlayerEvents(Shared);

impl EventHandler<PlayerAnimationEvent> for PlayerEvents {
    async fn handle(&self, server: Server, handle: EventRef<'_, PlayerAnimationEvent>) {
        if let Ok(event) = handle.get() {
            tools::return_from_afk(&self.0, &server, &event.player);
        }
    }
}

impl EventHandler<PlayerChatEvent> for PlayerEvents {
    async fn handle(&self, server: Server, handle: EventRef<'_, PlayerChatEvent>) {
        if let Ok(mut event) = handle.get()
            && !event.cancelled
        {
            if self.vanish_settings(&event.player).is_some_and(|s| !s.chat) {
                warn(
                    &event.player,
                    "Public chat is disabled while vanished. Use /vchat on.",
                );
                event.cancelled = true;
                let _ = handle.set(event);
                return;
            }
            tools::return_from_afk(&self.0, &server, &event.player);
        }
    }
}

impl PlayerEvents {
    fn hidden_target(&self, id: Option<i32>) -> bool {
        id.is_some_and(|id| {
            self.0
                .lock()
                .unwrap()
                .vanished
                .values()
                .any(|v| v.entity_id == id as u32)
        })
    }
}

impl EventHandler<EntityTargetEvent> for PlayerEvents {
    async fn handle(&self, _: Server, handle: EventRef<'_, EntityTargetEvent>) {
        let Ok(mut event) = handle.get() else { return };
        event.cancelled |= self.hidden_target(event.target_id);
        let _ = handle.set(event);
    }
}

impl EventHandler<EntityTargetLivingEntityEvent> for PlayerEvents {
    async fn handle(&self, _: Server, handle: EventRef<'_, EntityTargetLivingEntityEvent>) {
        let Ok(mut event) = handle.get() else { return };
        event.cancelled |= self.hidden_target(event.target_id);
        let _ = handle.set(event);
    }
}

impl EventHandler<PlayerJoinEvent> for PlayerEvents {
    async fn handle(&self, server: Server, handle: EventRef<'_, PlayerJoinEvent>) {
        let Ok(mut event) = handle.get() else { return };
        extras::hide_on_join(&self.0, &server, &event.player);
        let join_vanished = self.0.lock().unwrap().config.vanish.join_vanished;
        if join_vanished
            && event
                .player
                .has_permission("pumpkiness:command.vanish".into())
                .await
        {
            extras::set_vanish(&self.0, &server, &event.player, Some(true)).await;
        }
        tools::return_from_afk(&self.0, &server, &event.player);
        if let Err(error) = economy::balance(&self.0, &event.player) {
            use pumpkin_plugin_api::logging::{LogLevel, log};
            log(LogLevel::Error, &error);
        }
        let motd = self.0.lock().unwrap().config.messages.motd.clone();
        for line in motd {
            tell(&event.player, line);
        }
        // Pumpkin's join and leave events cancel only the public announcement.
        if self.vanish_settings(&event.player).is_some() {
            event.cancelled = true;
            let _ = handle.set(event);
        }
    }
}

impl EventHandler<PlayerLeaveEvent> for PlayerEvents {
    async fn handle(&self, server: Server, handle: EventRef<'_, PlayerLeaveEvent>) {
        let Ok(mut event) = handle.get() else { return };
        let id = player_id(&event.player);
        let previous = self.0.lock().unwrap().vanished.get(&id).copied();
        if let Some(previous) = previous {
            event.cancelled = true;
            extras::visibility(&server, &event.player, false, previous);
        }
        teleport::cancel_for_disconnect(&self.0, &server, &id);
        extras::record_logout(&self.0, id, event.player.get_name());
        let _ = handle.set(event);
    }
}

fn player_id(player: &Player) -> String {
    uuid::to_string(player.get_id())
}

fn tell(player: &Player, message: impl AsRef<str>) {
    player.send_system_message(notice(message.as_ref()), false);
}

#[derive(Clone, Copy)]
enum Accent {
    Economy,
    Home,
    Warp,
    Teleport,
    Message,
    Utility,
    Error,
}

impl Accent {
    fn text(self, value: &str) -> TextComponent {
        let (r, g, b) = match self {
            Self::Economy => (151, 193, 158),
            Self::Home => (148, 189, 222),
            Self::Warp => (184, 166, 219),
            Self::Teleport => (133, 199, 193),
            Self::Message => (213, 158, 186),
            Self::Utility => (216, 192, 146),
            Self::Error => (217, 139, 139),
        };
        TextComponent::text(value).color_rgb(RgbColor { r, g, b })
    }

    fn labeled(self, label: &str, value: &str) -> TextComponent {
        notice(label).add_child(self.text(value))
    }

    fn sentence(self, label: &str, value: &str) -> TextComponent {
        self.labeled(label, value).add_child(notice("."))
    }
}

fn notice(message: &str) -> TextComponent {
    TextComponent::text(message).color_named(NamedColor::Gray)
}

fn failure(message: &str) -> TextComponent {
    Accent::Error.text(message)
}

fn warn(player: &Player, message: impl AsRef<str>) {
    player.send_system_message(failure(message.as_ref()), false);
}
