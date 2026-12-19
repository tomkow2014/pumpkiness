use std::time::{Duration, Instant};

mod directory;

use pumpkin_plugin_api::{
    Context, Player, Server,
    command::{
        Arg, ArgumentType, Command, CommandError, CommandNode, CommandSender, CommandSuggestion,
        CommandSuggestions, ConsumedArgs, StringType, SuggestionRequest,
    },
    commands::{CommandHandler, CommandSuggestionHandler},
    common::GameMode,
    host::sounds::{Sound, SoundCategory},
    permission::{Permission, PermissionDefault, PermissionLevel},
};

use crate::{
    Accent, Shared,
    economy::Economy,
    extras::{Extra, Extra::*},
    location::Location,
    player_id,
    state::Request,
    teleport::{self, Destination, online as online_id},
    tell,
};

#[derive(Clone, Copy)]
enum Action {
    Help,
    List,
    SetHome,
    Home,
    Homes,
    DelHome,
    SetWarp,
    Warp,
    DelWarp,
    SetSpawn,
    Spawn,
    Back,
    Tp,
    TpHere,
    TpAll,
    Tpa,
    TpaHere,
    TpaAll,
    Top,
    Utility(Extra),
    Accept,
    Deny,
    Cancel,
    Msg,
    Reply,
    Ignore,
    Rules,
    Motd,
    Gm,
    Mode(&'static str),
    Money(Economy),
    Heal,
    Feed,
    Fly,
    Ping,
    Native(&'static str),
}

use Action::*;

impl Action {
    fn permission_name(self, name: &str) -> &str {
        match self {
            Utility(VChat | VInteract | VChest) => "vanish",
            _ => name,
        }
    }

    fn accent(self) -> Accent {
        match self {
            SetHome | DelHome | Home | Homes => Accent::Home,
            SetWarp | DelWarp | Warp | SetSpawn | Spawn => Accent::Warp,
            Back | Top | Tp | TpHere | TpAll | Tpa | TpaHere | TpaAll | Accept | Deny | Cancel => {
                Accent::Teleport
            }
            Msg | Reply | Ignore | Utility(SocialSpy) => Accent::Message,
            Money(_) => Accent::Economy,
            _ => Accent::Utility,
        }
    }
}

type Definition = (
    Action,
    &'static str,
    &'static str,
    &'static [&'static str],
    bool,
    bool,
);

fn definitions() -> &'static [Definition] {
    &[
        (
            Help,
            "ehelp",
            "Browse PumpkinEss commands",
            &["category", "page"],
            true,
            false,
        ),
        (List, "ls", "List online players", &[], false, false),
        (Gm, "gm", "Change game mode", &["mode"], false, true),
        (Top, "top", "Teleport to the surface", &[], false, true),
        (
            Tp,
            "tp",
            "Teleport to a player or move one player to another",
            &["player", "destination"],
            true,
            true,
        ),
        (
            TpHere,
            "tphere",
            "Bring a player to you",
            &["player"],
            false,
            true,
        ),
        (
            TpAll,
            "tpall",
            "Bring everyone to you or a player",
            &["player"],
            true,
            true,
        ),
        (Utility(Afk), "afk", "Toggle away status", &[], false, false),
        (
            Utility(Book),
            "book",
            "Unlock your signed book",
            &[],
            false,
            false,
        ),
        (
            Utility(EditSign),
            "editsign",
            "Edit the sign in sight",
            &["side"],
            true,
            true,
        ),
        (
            Utility(InvSee),
            "invsee",
            "Inspect a player's inventory",
            &["player"],
            false,
            true,
        ),
        (
            Utility(Mob),
            "mob",
            "Spawn mobs at the targeted block",
            &["mob"],
            false,
            true,
        ),
        (
            TpaAll,
            "tpaall",
            "Invite everyone to teleport to one player",
            &["player"],
            true,
            true,
        ),
        (
            Utility(God),
            "god",
            "Toggle invulnerability",
            &["options"],
            true,
            true,
        ),
        (
            Utility(Vanish),
            "vanish",
            "Hide from other players",
            &["options"],
            true,
            true,
        ),
        (
            Utility(VChat),
            "vchat",
            "Toggle public chat while vanished",
            &["toggle"],
            true,
            true,
        ),
        (
            Utility(VInteract),
            "vinteract",
            "Toggle world interactions while vanished",
            &["toggle"],
            true,
            true,
        ),
        (
            Utility(VChest),
            "vchest",
            "Toggle silent chest inspection while vanished",
            &["toggle"],
            true,
            true,
        ),
        (
            Utility(SocialSpy),
            "socialspy",
            "Monitor plugin private messages",
            &["toggle"],
            true,
            true,
        ),
        (
            Utility(Seen),
            "seen",
            "Show when a player last logged out",
            &["player"],
            false,
            false,
        ),
        (
            Utility(Whois),
            "whois",
            "Inspect an online player",
            &["player"],
            false,
            true,
        ),
        (
            Utility(Hat),
            "hat",
            "Wear the item in your hand",
            &["action"],
            true,
            false,
        ),
        (
            Utility(Item),
            "eitem",
            "Give yourself an item",
            &["item"],
            false,
            true,
        ),
        (
            Utility(EnderChest),
            "enderchest",
            "Open your ender chest",
            &[],
            false,
            true,
        ),
        (
            Utility(Near),
            "near",
            "List nearby players",
            &["radius"],
            true,
            true,
        ),
        (
            Mode("survival"),
            "gms",
            "Switch to survival",
            &["player"],
            true,
            true,
        ),
        (
            Mode("creative"),
            "gmc",
            "Switch to creative",
            &["player"],
            true,
            true,
        ),
        (
            Mode("adventure"),
            "gma",
            "Switch to adventure",
            &["player"],
            true,
            true,
        ),
        (
            Mode("spectator"),
            "gmsp",
            "Switch to spectator",
            &["player"],
            true,
            true,
        ),
        (
            Money(Economy::Balance),
            "balance",
            "Check a balance",
            &["player"],
            true,
            false,
        ),
        (
            Money(Economy::Top),
            "balancetop",
            "List the ten highest balances",
            &[],
            false,
            false,
        ),
        (
            Money(Economy::Pay),
            "pay",
            "Send money",
            &["player", "amount"],
            false,
            false,
        ),
        (
            Money(Economy::Eco),
            "eco",
            "Manage balances",
            &["operation", "player", "amount"],
            false,
            true,
        ),
        (
            Heal,
            "heal",
            "Restore health and hunger",
            &["player"],
            true,
            true,
        ),
        (Feed, "feed", "Restore hunger", &["player"], true, true),
        (Fly, "fly", "Toggle flight", &["player"], true, true),
        (
            Ping,
            "ping",
            "Show connection latency",
            &["player"],
            true,
            false,
        ),
        (Homes, "homes", "List your homes", &[], false, false),
        (
            Native("time set day"),
            "day",
            "Set the time to day",
            &[],
            false,
            true,
        ),
        (
            Native("time set night"),
            "night",
            "Set the time to night",
            &[],
            false,
            true,
        ),
        (
            Native("weather clear"),
            "sun",
            "Clear the weather",
            &[],
            false,
            true,
        ),
        (
            Native("weather rain"),
            "rain",
            "Start rain",
            &[],
            false,
            true,
        ),
        (
            Native("weather thunder"),
            "thunder",
            "Start a thunderstorm",
            &[],
            false,
            true,
        ),
        (SetHome, "sethome", "Save a home", &["name"], true, false),
        (
            Home,
            "home",
            "Teleport home or list your homes",
            &["name"],
            true,
            false,
        ),
        (DelHome, "delhome", "Delete a home", &["name"], true, false),
        (
            SetWarp,
            "setwarp",
            "Save a public warp",
            &["name"],
            false,
            true,
        ),
        (
            Warp,
            "warp",
            "Teleport to a warp or list warps",
            &["name"],
            true,
            false,
        ),
        (
            DelWarp,
            "delwarp",
            "Delete a public warp",
            &["name"],
            false,
            true,
        ),
        (
            SetSpawn,
            "setspawn",
            "Set the plugin spawn",
            &[],
            false,
            true,
        ),
        (
            Spawn,
            "spawn",
            "Teleport to the plugin spawn",
            &[],
            false,
            false,
        ),
        (
            Back,
            "back",
            "Return to your previous teleport origin",
            &[],
            false,
            false,
        ),
        (
            Tpa,
            "tpa",
            "Request to teleport to another player",
            &["player"],
            false,
            false,
        ),
        (
            TpaHere,
            "tpahere",
            "Ask another player to teleport to you",
            &["player"],
            false,
            false,
        ),
        (
            Accept,
            "tpaccept",
            "Accept a teleport request",
            &["player"],
            true,
            false,
        ),
        (
            Deny,
            "tpdeny",
            "Deny a teleport request",
            &["player"],
            true,
            false,
        ),
        (
            Cancel,
            "tpacancel",
            "Cancel your outgoing teleport request",
            &[],
            false,
            false,
        ),
        (
            Msg,
            "emsg",
            "Send a private message",
            &["player", "message"],
            false,
            false,
        ),
        (
            Reply,
            "reply",
            "Reply to your last private conversation",
            &["message"],
            false,
            false,
        ),
        (
            Ignore,
            "ignore",
            "Toggle private messages from a player",
            &["player"],
            false,
            false,
        ),
        (Rules, "rules", "Show the server rules", &[], false, false),
        (
            Motd,
            "motd",
            "Show the message of the day",
            &[],
            false,
            false,
        ),
    ]
}

pub async fn register(context: &Context, state: &Shared) -> Result<(), String> {
    context.register_permission(&Permission {
        node: crate::inspect::EDIT.into(),
        description: "Edit other players' inventories through invsee".into(),
        default: PermissionDefault::Op(PermissionLevel::Two),
        children: vec![],
    })?;
    for &(action, name, description, arguments, optional, admin) in definitions() {
        let node = action.permission_name(name);
        let permission = format!("pumpkiness:command.{node}");
        if node == name {
            context.register_permission(&Permission {
                node: permission.clone(),
                description: description.into(),
                default: if admin {
                    PermissionDefault::Op(PermissionLevel::Two)
                } else {
                    PermissionDefault::Allow
                },
                children: vec![],
            })?;
        }

        let aliases: &[&str] = match action {
            Money(Economy::Balance) => &["bal", "money"],
            Money(Economy::Top) => &["baltop", "moneytop"],
            Money(Economy::Eco) => &["economy"],
            Money(Economy::Pay) => &["sendmoney"],
            Heal => &["eheal"],
            Feed => &["eat", "efeed"],
            Fly => &["flight"],
            Ping => &["latency"],
            Mode("spectator") => &["gm3", "spec"],
            Mode("creative") => &["gm1"],
            Mode("survival") => &["gm0"],
            Mode("adventure") => &["gm2"],
            Home => &["h"],
            SetHome => &["sh"],
            DelHome => &["rmhome", "removehome"],
            Warp => &["warps"],
            DelWarp => &["rmwarp", "removewarp"],
            Back => &["return"],
            Tpa => &["call", "tpask"],
            TpaHere => &["callhere"],
            Top => &["etop", "surface"],
            TpaAll => &["etpaall", "callall"],
            Utility(God) => &["godmode", "tgm", "egod"],
            Utility(Vanish) => &["v", "evanish"],
            Utility(SocialSpy) => &["ss", "esocialspy"],
            Utility(Seen) => &["lastseen", "eseen"],
            Utility(Whois) => &["ewhois", "playerinfo"],
            Utility(Hat) => &["head", "ehat"],
            Utility(Item) => &["i", "ei"],
            Utility(EnderChest) => &["ec", "echest"],
            Utility(Near) => &["nearby"],
            Utility(InvSee) => &["oi"],
            Utility(Mob) => &["spawnmob"],
            Accept => &["tpyes", "tpaaccept"],
            Deny => &["tpno", "tpadeny"],
            Cancel => &["tpcancel"],
            Tp => &["to"],
            Msg => &["pm", "epm", "m", "whisper"],
            Reply => &["r"],
            Native("weather clear") => &["clearweather"],
            _ => &[],
        };
        // Pumpkin owns /tp. Player name forms are routed here by BuiltinAliases.
        let mut names = vec![if matches!(action, Tp) { "etp" } else { name }.into()];
        names.extend(aliases.iter().map(|&alias| alias.to_owned()));
        let mut command = Command::new(&names, description);
        let handler = |count| Handler {
            action,
            name,
            arguments,
            count,
            optional,
            state: state.clone(),
        };
        command = command.execute(handler(0));
        let mut child = None;
        for (i, &argument) in arguments.iter().enumerate().rev() {
            let kind = if matches!(argument, "message" | "mode" | "options" | "item" | "mob") {
                StringType::Greedy
            } else {
                StringType::SingleWord
            };
            let parser = ArgumentType::String(kind);
            let node = CommandNode::argument(argument, &parser).execute(handler(i + 1));
            let node = if matches!(argument, "message" | "amount" | "radius" | "page") {
                node
            } else {
                node.suggest(handler(i + 1))
            };
            child = Some(match child {
                Some(child) => node.then(child),
                None => node,
            });
        }
        if let Some(node) = child {
            command = command.then(node);
        }
        context.register_command(command, permission.clone()).await;
        if matches!(action, Utility(Item)) {
            // An alias redirect cannot extend an existing literal. Register
            // a child on /item so replace and modify stay available too.
            let node = CommandNode::argument("material", &ArgumentType::String(StringType::Greedy))
                .suggest(handler(1));
            context
                .register_command(
                    Command::new(&["item".into()], description).then(node),
                    permission,
                )
                .await;
        }
    }
    Ok(())
}

struct Handler {
    action: Action,
    name: &'static str,
    arguments: &'static [&'static str],
    count: usize,
    optional: bool,
    state: Shared,
}

impl CommandSuggestionHandler for Handler {
    async fn suggest(
        &self,
        sender: CommandSender,
        server: Server,
        request: SuggestionRequest,
    ) -> CommandSuggestions {
        let argument = self.arguments[self.count - 1];
        let (previous, token) = request
            .remaining
            .rsplit_once(' ')
            .unwrap_or(("", &request.remaining));
        let prefix = token.to_ascii_lowercase();
        let mut values = Vec::new();
        let second = !previous.is_empty();
        if matches!(argument, "player" | "destination" | "options") && !second
            || argument == "mode" && second
        {
            for (_, name) in matching_players(&self.state, &server, token) {
                values.push(CommandSuggestion {
                    value: name,
                    tooltip: None,
                });
            }
        }
        let mut add = |value: &str| {
            if value.to_ascii_lowercase().starts_with(&prefix) {
                values.push(CommandSuggestion {
                    value: value.into(),
                    tooltip: None,
                });
            }
        };
        match argument {
            "category" => {
                for category in directory::available(&sender, None).await.keys() {
                    add(category);
                }
            }
            "name" if matches!(self.action, Home | SetHome | DelHome) => {
                if let Some(player) = sender.as_player() {
                    let id = player_id(&player);
                    if let Some(homes) = self.state.lock().unwrap().saved.homes.get(&id) {
                        homes.keys().for_each(|name| add(name));
                    }
                }
            }
            "name" => self
                .state
                .lock()
                .unwrap()
                .saved
                .warps
                .keys()
                .for_each(|name| add(name)),
            "side" => ["front", "back"].into_iter().for_each(add),
            "mob" if !second => {
                for &(name, _) in crate::mobs::MOBS {
                    if prefix.contains(':') {
                        add(&format!("minecraft:{name}"));
                    } else {
                        add(name);
                    }
                }
            }
            "item" if !second => {
                // Registry keys from Pumpkin's protocol 778 assets/items.json, excluding air.
                for item in include_str!("items.txt").lines() {
                    if prefix.contains(':') {
                        add(&format!("minecraft:{item}"));
                    } else {
                        add(item);
                    }
                }
            }
            "mode" if !second => ["survival", "creative", "adventure", "spectator"]
                .into_iter()
                .for_each(add),
            "toggle" | "options" => ["on", "off"].into_iter().for_each(add),
            "operation" => ["give", "take", "set"].into_iter().for_each(add),
            "action" => add("remove"),
            _ => {}
        }
        CommandSuggestions {
            start: request.start + (request.remaining.len() - token.len()) as u32,
            length: token.len() as u32,
            values,
        }
    }
}

impl CommandHandler for Handler {
    async fn handle(
        &self,
        sender: CommandSender,
        server: Server,
        args: ConsumedArgs,
    ) -> Result<i32, CommandError> {
        if self.count < self.arguments.len() && !self.optional
            || matches!(self.action, Tp) && self.count == 0
        {
            let usage = directory::usage(self.action, self.name, self.arguments, self.optional);
            sender.send_system_message(self.action.accent().labeled("Usage: ", &usage));
            return Ok(0);
        }
        let mut values = Vec::new();
        for key in &self.arguments[..self.count] {
            match args.get_value(key) {
                Arg::Simple(value) | Arg::Msg(value) => values.push(value),
                Arg::Players(players) if players.len() == 1 => values.push(players[0].get_name()),
                Arg::Players(_) => {
                    sender.send_system_message(crate::failure("Specify one online player."));
                    return Ok(0);
                }
                _ => return Err(CommandError::InvalidConsumption(Some((*key).into()))),
            }
        }
        let values: Vec<_> = values.iter().map(String::as_str).collect();
        match self.run(&sender, &server, &values).await {
            Ok(()) => Ok(1),
            Err(error) => {
                sender.send_system_message(crate::failure(&error));
                Ok(0)
            }
        }
    }
}

impl Handler {
    async fn utility(
        &self,
        sender: &CommandSender,
        server: &Server,
        name: Option<&str>,
    ) -> Result<(), String> {
        let target = match name {
            Some(name) if matches!(self.action, Ping) => visible(&self.state, server, name)?,
            Some(name) => online(&self.state, server, name)?,
            None => sender
                .as_player()
                .ok_or_else(|| format!("Use /{} <player> from the console.", self.name))?,
        };
        let name = target.get_name();
        let accent = self.action.accent();
        if matches!(self.action, Ping) {
            sender.send_system_message(accent.labeled(
                &format!("{name}'s ping: "),
                &format!("{} ms", target.get_ping()),
            ));
            return Ok(());
        }
        if target.get_health() <= 0.0 {
            return Err(format!("Wait for {name} to respawn first."));
        }
        let (personal, confirmation) = match self.action {
            Heal | Feed => {
                target.set_exhaustion(0.0);
                target.set_food_level(20).await;
                target.set_saturation(20.0);
                if matches!(self.action, Heal) {
                    target.set_health(target.get_max_health());
                    (
                        accent.sentence("You have been ", "healed"),
                        accent.sentence("Healed ", &name),
                    )
                } else {
                    (
                        accent.sentence("Your hunger has been ", "restored"),
                        accent.sentence("Fed ", &name),
                    )
                }
            }
            Fly => {
                if self
                    .state
                    .lock()
                    .unwrap()
                    .vanished
                    .contains_key(&player_id(&target))
                {
                    return Err("Flight is available while vanished.".into());
                }
                if matches!(
                    target.get_gamemode(),
                    GameMode::Creative | GameMode::Spectator
                ) {
                    return Err("Flight is built into creative and spectator modes.".into());
                }
                let enable = !target.get_abilities().allow_flying;
                if !enable && target.is_flying() {
                    target.set_flying(false);
                }
                target.set_allow_flight(enable);
                let status = if enable { "enabled" } else { "disabled" };
                (
                    accent.sentence("Flight ", status),
                    accent.sentence(&format!("Flight {status} for "), &name),
                )
            }
            _ => unreachable!(),
        };
        target.send_system_message(personal, false);
        if sender
            .as_player()
            .is_none_or(|p| player_id(&p) != player_id(&target))
        {
            sender.send_system_message(confirmation);
        }
        Ok(())
    }

    async fn run(
        &self,
        sender: &CommandSender,
        server: &Server,
        args: &[&str],
    ) -> Result<(), String> {
        let accent = self.action.accent();
        match self.action {
            Help => return directory::help(sender, args).await,
            Tp | TpHere | TpAll => return self.direct(sender, server, args).await,
            List => {
                directory::players(&self.state, sender, server);
                return Ok(());
            }
            TpaAll if !args.is_empty() => {
                let host = visible(&self.state, server, args[0])?;
                self.request(server, &host, &player_id(&host), None)?;
                if sender
                    .as_player()
                    .is_none_or(|p| player_id(&p) != player_id(&host))
                {
                    sender.send_system_message(
                        accent.sentence("Invited everyone to ", &host.get_name()),
                    );
                }
                return Ok(());
            }
            Utility(command) => {
                return command
                    .run(&self.state, sender, server, args.first().copied())
                    .await;
            }
            Money(command) => return command.run(&self.state, sender, server, args),
            Heal | Feed | Fly | Ping => {
                return self.utility(sender, server, args.first().copied()).await;
            }
            _ => {}
        }
        if matches!(self.action, Gm | Mode(_)) {
            if !sender
                .has_permission("minecraft:command.gamemode".into())
                .await
            {
                return Err("You don't have permission to change game modes.".into());
            }
            let (mode, name) = match self.action {
                Mode(mode) => (mode, args.first().copied()),
                _ => {
                    let mut words = args[0].split_whitespace();
                    let mode = words.next().unwrap_or_default();
                    let name = words.next();
                    if words.next().is_some() {
                        return Err("Specify one player by Minecraft username.".into());
                    }
                    (mode, name)
                }
            };
            let (mode, label) = gamemode(mode)?;
            let target = match name {
                Some(name) => online(&self.state, server, name)?,
                None => sender
                    .as_player()
                    .ok_or("Specify a player from the console.")?,
            };
            if target.get_gamemode() != mode && !target.set_gamemode(mode).await {
                return Err("The game mode change was cancelled.".into());
            }
            target.send_system_message(accent.sentence("Game mode: ", label), false);
            if sender
                .as_player()
                .is_none_or(|p| player_id(&p) != player_id(&target))
            {
                sender.send_system_message(
                    accent.sentence(&format!("{}'s game mode: ", target.get_name()), label),
                );
            }
            return Ok(());
        }
        if let Native(command) = self.action {
            let (category, value) = command.rsplit_once(' ').unwrap();
            let time = category == "time set";
            let permission = if time {
                "minecraft:command.time"
            } else {
                "minecraft:command.weather"
            };
            if !sender.has_permission(permission.into()).await {
                return Err("You don't have permission to do that.".into());
            }
            let world = sender
                .world()
                .or_else(|| {
                    server
                        .get_all_worlds()
                        .into_iter()
                        .find(|w| w.get_dimension().ends_with("overworld"))
                })
                .ok_or("World unavailable.")?;
            if time {
                world.set_time_of_day(if value == "day" { 1000 } else { 13000 });
            } else {
                world.set_raining(value != "clear").await;
                world.set_thundering(value == "thunder").await;
                if world.is_raining() != (value != "clear")
                    || world.is_thundering() != (value == "thunder")
                {
                    return Err("The weather change was cancelled.".into());
                }
            }
            sender.send_system_message(accent.sentence(
                if time {
                    "Time set to "
                } else {
                    "Weather set to "
                },
                value,
            ));
            return Ok(());
        }
        if matches!(self.action, Rules | Motd) {
            let state = self.state.lock().unwrap();
            let lines = match self.action {
                Rules => state.config.messages.rules.clone(),
                _ => state.config.messages.motd.clone(),
            };
            drop(state);
            for line in lines {
                feedback(sender, line);
            }
            return Ok(());
        }
        if matches!(self.action, Warp) && args.is_empty() {
            let names = list(self.state.lock().unwrap().saved.warps.keys());
            sender.send_system_message(accent.labeled("Warps: ", &names));
            return Ok(());
        }
        if matches!(self.action, DelWarp) {
            let name = location_name(args[0])?;
            self.state.lock().unwrap().update(|saved| {
                saved
                    .warps
                    .remove(&name)
                    .ok_or_else(|| format!("No warp named '{name}'."))?;
                Ok(())
            })?;
            sender.send_system_message(accent.sentence("Deleted warp ", &name));
            return Ok(());
        }

        let player = sender
            .as_player()
            .ok_or("This command requires an in-game player.")?;
        let id = player_id(&player);
        let first = args.first().copied();
        match self.action {
            SetHome | DelHome => {
                let requested = first.map(location_name).transpose()?;
                let name = requested.as_deref().unwrap_or("home");
                let location = matches!(self.action, SetHome)
                    .then(|| Location::home(server, &player))
                    .transpose()?;
                let mut state = self.state.lock().unwrap();
                let limit = state.config.teleports.home_limit;
                let verb = state.update(|saved| {
                    if let Some(location) = location {
                        let homes = saved.homes.entry(id).or_default();
                        save_home(homes, requested.as_deref(), location, limit)?;
                        return Ok("Saved");
                    }
                    let Some(homes) = saved.homes.get_mut(&id) else {
                        return Err(format!("No home named '{name}'."));
                    };
                    homes
                        .remove(name)
                        .ok_or_else(|| format!("No home named '{name}'."))?;
                    if homes.is_empty() {
                        saved.homes.remove(&id);
                    }
                    Ok("Deleted")
                })?;
                drop(state);
                sender.send_system_message(accent.sentence(&format!("{verb} home "), name));
            }
            Home | Homes | Warp | Spawn | Back => {
                let destination = self.destination(&id, first)?;
                if let Some(destination) = destination {
                    teleport::start(&self.state, server, &player, destination).await?;
                } else {
                    let names = self
                        .state
                        .lock()
                        .unwrap()
                        .saved
                        .homes
                        .get(&id)
                        .map(|homes| homes.keys().cloned().collect::<Vec<_>>())
                        .unwrap_or_default();
                    let message = if names.is_empty() {
                        accent
                            .labeled("You have no homes. Set one with ", "/sethome")
                            .click_suggest_command("/sethome ")
                    } else {
                        let mut message = crate::notice("Homes: ");
                        for (index, name) in names.iter().enumerate() {
                            if index != 0 {
                                message = message.add_child(crate::notice(", "));
                            }
                            message = message.add_child(
                                accent
                                    .text(name)
                                    .click_run_command(&format!("/home {name}")),
                            );
                        }
                        message
                    };
                    sender.send_system_message(message);
                }
            }
            SetWarp | SetSpawn => {
                let name = first.map(location_name).transpose()?;
                let location = Location::of(&player);
                self.state.lock().unwrap().update(|saved| {
                    if let Some(name) = &name {
                        saved.warps.insert(name.clone(), location);
                    } else {
                        saved.spawn = Some(location);
                    }
                    Ok(())
                })?;
                sender.send_system_message(match name {
                    Some(name) => accent.sentence("Saved warp ", &name),
                    None => accent.text("Spawn").add_child(crate::notice(" set.")),
                });
            }
            Top => {
                teleport::start(
                    &self.state,
                    server,
                    &player,
                    Destination::Saved(Location::top(&player)?, "the surface".into(), accent),
                )
                .await?
            }
            Tpa | TpaHere | TpaAll => self.request(server, &player, &id, first)?,
            Accept | Deny => self.answer(server, &player, &id, first).await?,
            Cancel => {
                let mut state = self.state.lock().unwrap();
                state.expire_requests();
                let targets = state.cancel_requests(&id);
                drop(state);
                if targets.is_empty() {
                    return Err("You have no outgoing teleport request.".into());
                }
                for target in targets.iter().filter_map(|id| online_id(server, id)) {
                    tell(
                        &target,
                        format!("{} cancelled their teleport request.", player.get_name()),
                    );
                }
                feedback(sender, "Teleport request cancelled.");
            }
            Msg => {
                let target = online(&self.state, server, args[0])?;
                self.message(server, &player, &id, &target, args[1], Some(args[0]))
                    .await?
            }
            Reply => {
                let target = self
                    .state
                    .lock()
                    .unwrap()
                    .replies
                    .get(&id)
                    .cloned()
                    .ok_or("You have no recent private conversation.")?;
                let target =
                    online_id(server, &target).ok_or("That player is no longer online.")?;
                self.message(server, &player, &id, &target, args[0], None)
                    .await?;
            }
            Ignore => {
                let target = visible(&self.state, server, args[0])?;
                let target_id = player_id(&target);
                if target_id == id {
                    return Err("You cannot ignore yourself.".into());
                }
                let ignored = self.state.lock().unwrap().update(|saved| {
                    let ignored = saved.ignored.entry(id.clone()).or_default();
                    if ignored.remove(&target_id) {
                        if ignored.is_empty() {
                            saved.ignored.remove(&id);
                        }
                        return Ok(false);
                    }
                    ignored.insert(target_id);
                    Ok(true)
                })?;
                let verb = if ignored {
                    "Ignoring"
                } else {
                    "No longer ignoring"
                };
                sender
                    .send_system_message(accent.sentence(&format!("{verb} "), &target.get_name()));
            }
            Rules | Motd | DelWarp | Gm | Mode(_) | Native(_) | Money(_) | Heal | Feed | Fly
            | Ping | Utility(_) | Help | List | Tp | TpHere | TpAll => {
                unreachable!("handled before the player check")
            }
        }
        Ok(())
    }

    fn destination(&self, id: &str, name: Option<&str>) -> Result<Option<Destination>, String> {
        let state = self.state.lock().unwrap();
        let saved = |location, label: &str| {
            Destination::Saved(location, label.into(), self.action.accent())
        };
        match self.action {
            Homes => Ok(None),
            Home => {
                let homes = state.saved.homes.get(id);
                if let Some(name) = name {
                    let name = location_name(name)?;
                    return homes
                        .and_then(|homes| homes.get(&name))
                        .cloned()
                        .map(|location| Some(saved(location, &name)))
                        .ok_or_else(|| format!("No home named '{name}'."));
                }
                Ok(homes
                    .and_then(|homes| {
                        homes.get_key_value("home").or_else(|| {
                            (homes.len() == 1)
                                .then(|| homes.first_key_value())
                                .flatten()
                        })
                    })
                    .map(|(name, location)| saved(location.clone(), name)))
            }
            Warp => {
                let name = location_name(name.expect("warp without a name was handled earlier"))?;
                state
                    .saved
                    .warps
                    .get(&name)
                    .cloned()
                    .map(|location| Some(saved(location, &name)))
                    .ok_or_else(|| format!("No warp named '{name}'."))
            }
            Spawn => state
                .saved
                .spawn
                .clone()
                .map(|location| Some(saved(location, "spawn")))
                .ok_or_else(|| "Spawn has not been set. Ask an operator to use /setspawn.".into()),
            Back => state
                .back
                .get(id)
                .cloned()
                .map(|location| Some(saved(location, "your previous location")))
                .ok_or_else(|| "You have no previous plugin teleport.".into()),
            _ => unreachable!("only teleport commands have a destination"),
        }
    }

    async fn direct(
        &self,
        sender: &CommandSender,
        server: &Server,
        args: &[&str],
    ) -> Result<(), String> {
        if !sender
            .has_permission("minecraft:command.teleport".into())
            .await
        {
            return Err("You don't have permission to teleport players.".into());
        }
        let lookup = |name: &str| visible(&self.state, server, name);
        let here = || {
            sender
                .as_player()
                .ok_or("Specify a destination player from the console.")
        };
        let (traveler, host) = match (self.action, args) {
            (Tp, [name]) => (here()?, lookup(name)?),
            (Tp, [from, to]) => (lookup(from)?, lookup(to)?),
            (TpHere, [name]) => (lookup(name)?, here()?),
            (TpAll, _) => {
                let host = match args.first() {
                    Some(name) => lookup(name)?,
                    None => here()?,
                };
                let host_id = player_id(&host);
                let mut moved = 0;
                let mut failed = 0;
                for (player, _) in matching_players(&self.state, server, "") {
                    if player_id(&player) == host_id {
                        continue;
                    }
                    match teleport::direct(&self.state, server, &player, &host).await {
                        Ok(()) => moved += 1,
                        Err(_) => failed += 1,
                    }
                }
                feedback(
                    sender,
                    format!(
                        "Teleported {moved} player(s) to {}. Failed: {failed}.",
                        host.get_name()
                    ),
                );
                return Ok(());
            }
            _ => unreachable!(),
        };
        teleport::direct(&self.state, server, &traveler, &host).await?;
        if sender
            .as_player()
            .is_none_or(|p| player_id(&p) != player_id(&traveler))
        {
            feedback(
                sender,
                format!("Teleported {} to {}.", traveler.get_name(), host.get_name()),
            );
        }
        Ok(())
    }

    fn request(
        &self,
        server: &Server,
        player: &Player,
        id: &str,
        target: Option<&str>,
    ) -> Result<(), String> {
        let targets = if let Some(name) = target {
            let player = visible(&self.state, server, name)?;
            if id == player_id(&player) {
                return Err("You cannot send yourself a teleport request.".into());
            }
            vec![player]
        } else {
            server.get_all_players()
        };
        let mut targets: Vec<_> = targets.into_iter().map(|p| (player_id(&p), p)).collect();
        let bring_here = matches!(self.action, TpaHere | TpaAll);
        let mut state = self.state.lock().unwrap();
        state.expire_requests();
        if state.vanished.contains_key(id) {
            return Err("Turn off vanish before sending teleport requests.".into());
        }
        targets.retain(|(to, _)| to != id && !state.vanished.contains_key(to));
        if targets.is_empty() {
            return Err("No other players are available.".into());
        }
        if state.requests.keys().any(|(from, _)| from == id) {
            return Err("You already have an outgoing request. Use /tpacancel first.".into());
        }
        let seconds = state.config.teleports.request_timeout_seconds;
        let expires_at = Instant::now() + Duration::from_secs(seconds.into());
        for (to, _) in &targets {
            state.requests.insert(
                (id.into(), to.clone()),
                Request {
                    bring_here,
                    expires_at,
                },
            );
        }
        drop(state);
        let name = player.get_name();
        let invitation = if bring_here {
            format!("{name} wants you to teleport to them.")
        } else {
            format!("{name} wants to teleport to you.")
        };
        let button = |command: &str, accent: Accent| {
            let command = format!("/{command} {name}");
            accent
                .text(&format!(" [{command}]"))
                .click_run_command(&command)
        };
        for (_, target) in &targets {
            target.send_system_message(
                Accent::Teleport
                    .labeled(&format!("{invitation} Expires in "), &format!("{seconds}s"))
                    .add_child(crate::notice(".\n"))
                    .add_child(button("tpaccept", Accent::Teleport))
                    .add_child(button("tpdeny", Accent::Error)),
                false,
            );
        }
        let recipient = if targets.len() == 1 {
            targets[0].1.get_name()
        } else {
            format!("{} players", targets.len())
        };
        player.send_system_message(
            Accent::Teleport.sentence("Request sent to ", &recipient),
            false,
        );
        Ok(())
    }

    async fn answer(
        &self,
        server: &Server,
        player: &Player,
        id: &str,
        requester: Option<&str>,
    ) -> Result<(), String> {
        let named = requester
            .map(|name| visible(&self.state, server, name))
            .transpose()?;
        let named_id = named.as_ref().map(player_id);
        let (from, request) = {
            let mut state = self.state.lock().unwrap();
            state.expire_requests();
            let mut matching = state
                .requests
                .keys()
                .filter(|(from, to)| to == id && named_id.as_ref().is_none_or(|name| from == name));
            let (from, _) = matching
                .next()
                .ok_or("No pending teleport request matches.")?;
            if matching.next().is_some() {
                return Err(
                    "You have multiple requests; specify the requesting player's name.".into(),
                );
            }
            let from = from.clone();
            let request = state
                .requests
                .remove(&(from.clone(), id.to_owned()))
                .expect("request was read under the same lock");
            (from, request)
        };
        let requester = named
            .or_else(|| online_id(server, &from))
            .ok_or("That player is no longer online.")?;
        if matches!(self.action, Deny) {
            tell(
                &requester,
                format!("{} declined your teleport request.", player.get_name()),
            );
            tell(player, "Teleport request denied.");
            return Ok(());
        }
        let (traveler, target) = if request.bring_here {
            (player, &requester)
        } else {
            (&requester, player)
        };
        if let Err(error) = teleport::start(
            &self.state,
            server,
            traveler,
            Destination::Player(player_id(target), target.get_name()),
        )
        .await
        {
            if from != id {
                crate::warn(
                    &requester,
                    format!("Teleport request could not start: {error}"),
                );
            }
            return Err(error);
        }
        tell(&requester, "Teleport request accepted.");
        tell(player, "Teleport request accepted.");
        Ok(())
    }

    async fn message(
        &self,
        server: &Server,
        player: &Player,
        id: &str,
        target: &Player,
        message: &str,
        typed_name: Option<&str>,
    ) -> Result<(), String> {
        let target_id = player_id(target);
        if target_id == id || message.trim().is_empty() {
            return Err("A private message needs another player and a message.".into());
        }
        let offline = || {
            typed_name.map_or_else(
                || "That player is no longer online.".to_owned(),
                |name| format!("Player '{name}' is not online."),
            )
        };
        let (spies, away, action_bar, sound, hidden) = {
            let mut state = self.state.lock().unwrap();
            let hidden = state.vanished.contains_key(&target_id);
            let ignored = &state.saved.ignored;
            if ignored
                .get(&target_id)
                .is_some_and(|list| list.contains(id))
                || ignored
                    .get(id)
                    .is_some_and(|list| list.contains(&target_id))
            {
                return Err(if hidden {
                    offline()
                } else {
                    "You cannot send a private message to that player.".into()
                });
            }
            if !hidden {
                state.replies.insert(id.into(), target_id.clone());
            }
            state.replies.insert(target_id.clone(), id.into());
            (
                if hidden {
                    Default::default()
                } else {
                    state.spies.clone()
                },
                state.activity.get(&target_id).is_some_and(|a| a.away),
                state.config.messages.private_message_action_bar,
                state.config.messages.private_message_sound,
                hidden,
            )
        };
        for spy in spies {
            if spy != id
                && spy != target_id
                && let Some(observer) = online_id(server, &spy)
                && observer
                    .has_permission("pumpkiness:command.socialspy".into())
                    .await
            {
                observer.send_system_message(
                    Accent::Message
                        .text(&format!(
                            "[Spy: {} → {}] ",
                            player.get_name(),
                            target.get_name()
                        ))
                        .add_child(crate::notice(message)),
                    false,
                );
            }
        }
        let sender_name = player.get_name();
        target.send_system_message(
            Accent::Message
                .text(&format!("[{sender_name} → you] "))
                .add_child(crate::notice(message)),
            false,
        );
        if action_bar {
            crate::vanish::notification(
                &self.state,
                target,
                Accent::Message
                    .text(&format!("[{sender_name}] "))
                    .add_child(crate::notice(message)),
            );
        }
        if sound {
            target.play_sound(Sound::ItemBookPageTurn, SoundCategory::Players, 0.3, 1.0);
        }
        if hidden {
            return Err(offline());
        }
        player.send_system_message(
            Accent::Message
                .text(&format!("[You → {}] ", target.get_name()))
                .add_child(crate::notice(message)),
            false,
        );
        if away {
            player.send_system_message(
                Accent::Message
                    .text(&target.get_name())
                    .add_child(crate::notice(" is currently AFK.")),
                false,
            );
        }
        Ok(())
    }
}

fn save_home(
    homes: &mut std::collections::BTreeMap<String, Location>,
    requested: Option<&str>,
    location: Location,
    limit: usize,
) -> Result<(), String> {
    let name = requested.unwrap_or("home");
    if homes.contains_key(name) {
        if requested.is_none() {
            return Err("You already have a default home. Use /sethome home to replace it.".into());
        }
    } else if homes.len() >= limit {
        return Err(format!("You can save up to {limit} homes."));
    }
    homes.insert(name.to_owned(), location);
    Ok(())
}

fn location_name(value: &str) -> Result<String, String> {
    if value.is_empty()
        || value.len() > 32
        || !value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
    {
        return Err("Names must be 1–32 letters, digits, underscores, or hyphens.".into());
    }
    Ok(value.to_ascii_lowercase())
}

fn list<'a>(names: impl Iterator<Item = &'a String>) -> String {
    let mut names = names.map(String::as_str).peekable();
    if names.peek().is_none() {
        return "none".into();
    }
    names.collect::<Vec<_>>().join(", ")
}

pub(crate) fn feedback(sender: &CommandSender, message: impl AsRef<str>) {
    sender.send_system_message(crate::notice(message.as_ref()));
}

// Staff commands can still address a vanished player by exact name.
pub(crate) fn online(shared: &Shared, server: &Server, name: &str) -> Result<Player, String> {
    match server.get_player_by_name(name) {
        Some(player) => Ok(player),
        None => visible(shared, server, name),
    }
}

fn matching_players(
    shared: &Shared,
    server: &Server,
    token: &str,
) -> impl Iterator<Item = (Player, String)> {
    let hidden = shared.lock().unwrap().vanished.clone();
    let token = token.to_ascii_lowercase();
    server
        .get_all_players()
        .into_iter()
        .filter_map(move |player| {
            if hidden.contains_key(&player_id(&player)) {
                return None;
            }
            let name = player.get_name();
            name.to_ascii_lowercase()
                .contains(&token)
                .then_some((player, name))
        })
}

pub(crate) fn visible_match(
    shared: &Shared,
    server: &Server,
    name: &str,
) -> Result<Option<Player>, String> {
    let mut found = None;
    let mut ambiguous = false;
    for (player, candidate) in matching_players(shared, server, name) {
        if candidate.eq_ignore_ascii_case(name) {
            return Ok(Some(player));
        }
        ambiguous = found.is_some();
        found = Some(player);
    }
    if ambiguous {
        return Err(format!(
            "Multiple players match '{name}'. Type more of the name or use Tab."
        ));
    }
    Ok(found)
}

pub(crate) fn visible(shared: &Shared, server: &Server, name: &str) -> Result<Player, String> {
    visible_match(shared, server, name)?.ok_or_else(|| format!("Player '{name}' is not online."))
}

fn gamemode(input: &str) -> Result<(GameMode, &'static str), String> {
    Ok(match input.to_ascii_lowercase().as_str() {
        "0" | "s" | "survival" => (GameMode::Survival, "survival"),
        "1" | "c" | "creative" => (GameMode::Creative, "creative"),
        "2" | "a" | "adventure" => (GameMode::Adventure, "adventure"),
        "3" | "sp" | "spectator" => (GameMode::Spectator, "spectator"),
        _ => {
            return Err("Use /gm <0|1|2|3|survival|creative|adventure|spectator> [player].".into());
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replacing_default_home_requires_its_name_even_at_the_limit() {
        let location = |x: i32| {
            serde_json::from_value(serde_json::json!({
                "world": "world", "dimension": "overworld", "x": x, "y": 70,
                "z": 10, "yaw": 0, "pitch": 0
            }))
            .unwrap()
        };
        let mut homes = Default::default();
        save_home(&mut homes, None, location(1), 2).unwrap();
        assert!(save_home(&mut homes, None, location(2), 2).is_err());
        assert_eq!(serde_json::to_value(&homes["home"]).unwrap()["x"], 1.0);
        save_home(&mut homes, Some("mine"), location(3), 2).unwrap();
        assert!(save_home(&mut homes, Some("farm"), location(4), 2).is_err());
        save_home(&mut homes, Some("home"), location(5), 2).unwrap();
        assert_eq!(serde_json::to_value(&homes["home"]).unwrap()["x"], 5.0);
        assert_eq!(homes.len(), 2);
    }
}
