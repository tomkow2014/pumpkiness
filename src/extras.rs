use std::time::{SystemTime, UNIX_EPOCH};

use pumpkin_plugin_api::{
    Enchantment, ItemStack, Player, Server, command::CommandSender, common::GameMode,
};

use crate::{Accent, Shared, commands::online, notice, player_id, state::LastSeen, teleport};

#[derive(Clone, Copy)]
pub enum Extra {
    Afk,
    Book,
    EditSign,
    InvSee,
    Mob,
    God,
    Vanish,
    VChat,
    VInteract,
    VChest,
    SocialSpy,
    Seen,
    Whois,
    Hat,
    Item,
    EnderChest,
    Near,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

pub fn record_logout(shared: &Shared, id: String, name: String) {
    let logout = now();
    let result = shared.lock().unwrap().update(|saved| {
        saved.last_seen.insert(id, LastSeen { name, logout });
        Ok(())
    });
    if let Err(error) = result {
        pumpkin_plugin_api::logging::log(pumpkin_plugin_api::logging::LogLevel::Error, &error);
    }
}

pub fn hide_on_join(shared: &Shared, server: &Server, viewer: &Player) {
    let hidden = shared.lock().unwrap().vanished.clone();
    for id in hidden.into_keys() {
        if let Some(target) = teleport::online(server, &id) {
            viewer.hide_player(target);
        }
    }
}

#[derive(Clone, Copy)]
pub struct BeforeVanish {
    pub entity_id: u32,
    pub settings: crate::state::VanishConfig,
    pub status_after: std::time::Instant,
    invisible: bool,
    flying: bool,
    flight: bool,
    god: bool,
    mode: GameMode,
}

impl BeforeVanish {
    fn capture(player: &Player, settings: crate::state::VanishConfig) -> Self {
        let abilities = player.get_abilities();
        let entity = player.as_entity();
        Self {
            entity_id: entity.get_id(),
            settings,
            status_after: std::time::Instant::now(),
            invisible: entity.is_invisible(),
            flying: abilities.flying,
            flight: abilities.allow_flying,
            god: abilities.invulnerable,
            mode: player.get_gamemode(),
        }
    }
}

fn clear_pursuit(player: &Player) {
    let entity = player.as_entity();
    let id = entity.get_id();
    for nearby in entity.get_nearby_entities(64., 64., 64.) {
        if let Some(mob) = nearby.as_mob()
            && mob.get_target().is_some_and(|target| target.get_id() == id)
        {
            mob.set_target(None);
            mob.stop_navigation();
        }
    }
}

// Pumpkin 0.3 tracks invisible players' equipment separately. Override only
// the viewer's copy, never the inventory or its item components.
pub async fn sync_equipment(shared: &Shared, server: &Server, player: &Player, hidden: bool) {
    use pumpkin_plugin_api::host::world::EquipmentSlot::*;
    let id = player_id(player);
    let entity = player.as_entity().get_id();
    let world = player.get_world();
    let (x, _, z) = player.get_position();
    let inventory = player.get_inventory();
    for viewer in server.get_all_players() {
        let (vx, _, vz) = viewer.get_position();
        if player_id(&viewer) == id
            || (vx - x).hypot(vz - z) > 512.
            || viewer.get_world().get_id() != world.get_id()
            || viewer.as_java().is_none()
        {
            continue;
        }
        for (slot, stack) in [
            (MainHand, inventory.get_main_hand()),
            (OffHand, inventory.get_off_hand()),
            (Head, inventory.get_helmet()),
            (Chest, inventory.get_chestplate()),
            (Legs, inventory.get_leggings()),
            (Feet, inventory.get_boots()),
        ] {
            if hidden && stack.is_none() {
                continue;
            }
            if shared.lock().unwrap().vanished.contains_key(&id) != hidden {
                return;
            }
            viewer
                .send_equipment_change(entity, slot, if hidden { None } else { stack })
                .await;
        }
    }
}

pub async fn maintain_vanish(shared: &Shared, server: &Server) {
    let hidden = shared.lock().unwrap().vanished.clone();
    for (id, snapshot) in hidden {
        if let Some(player) = teleport::online(server, &id)
            && shared.lock().unwrap().vanished.contains_key(&id)
        {
            let entity = player.as_entity();
            if entity.get_id() != snapshot.entity_id
                && let Some(saved) = shared.lock().unwrap().vanished.get_mut(&id)
            {
                saved.entity_id = entity.get_id();
            }
            if !entity.is_invisible() {
                entity.set_invisible(true);
            }
            let mut abilities = player.get_abilities();
            if !abilities.invulnerable || !abilities.allow_flying {
                abilities.invulnerable = true;
                abilities.allow_flying = true;
                player.set_abilities(abilities);
            }
            // Some Pumpkin AI goals set their targets without a cancellable event.
            clear_pursuit(&player);
            sync_equipment(shared, server, &player, true).await;
        }
    }
}

pub fn visibility(server: &Server, target: &Player, hidden: bool, previous: BeforeVanish) {
    let mut abilities = target.get_abilities();
    let mode = target.get_gamemode();
    if hidden {
        clear_pursuit(target);
        abilities.allow_flying = true;
        abilities.invulnerable = true;
    } else if mode == previous.mode {
        abilities.allow_flying = previous.flight;
        abilities.flying = previous.flying;
        abilities.invulnerable = previous.god;
    } else {
        let protected = matches!(mode, GameMode::Creative | GameMode::Spectator);
        abilities.allow_flying = protected;
        abilities.invulnerable = protected;
        abilities.flying = protected && abilities.flying;
    }
    target.set_abilities(abilities);
    // hide_player updates Pumpkin's visibility filter, but existing clients
    // also need an immediate metadata and tab-list update.
    target
        .as_entity()
        .set_invisible(hidden || previous.invisible || mode == GameMode::Spectator);
    target.set_tab_list_listed(!hidden);
    let id = player_id(target);
    for viewer in server.get_all_players() {
        if player_id(&viewer) == id {
            continue;
        }
        // The host consumes the player handle on each hide/show call.
        if let Some(other) = server.get_player_by_uuid(target.get_id()) {
            if hidden {
                viewer.hide_player(other);
            } else {
                viewer.show_player(other);
            }
        }
    }
}

fn toggle(input: &str) -> Option<bool> {
    match input {
        "on" => Some(true),
        "off" => Some(false),
        _ => None,
    }
}

fn status(enabled: bool) -> &'static str {
    if enabled { "enabled" } else { "disabled" }
}

impl Extra {
    pub async fn run(
        self,
        shared: &Shared,
        sender: &CommandSender,
        server: &Server,
        arg: Option<&str>,
    ) -> Result<(), String> {
        match self {
            Self::God | Self::Vanish => {
                return self.toggle_player(shared, sender, server, arg).await;
            }
            Self::Seen => return seen(shared, sender, server, arg.unwrap()),
            Self::Whois => {
                let target = online(shared, server, arg.unwrap())?;
                let (x, y, z) = target.get_position();
                let id = player_id(&target);
                let hidden = shared.lock().unwrap().vanished.contains_key(&id);
                let mode = match target.get_gamemode() {
                    GameMode::Survival => "Survival",
                    GameMode::Creative => "Creative",
                    GameMode::Adventure => "Adventure",
                    GameMode::Spectator => "Spectator",
                };
                let info = Accent::Utility;
                sender.send_system_message(
                    info.labeled("Player: ", &target.get_name())
                        .add_child(info.labeled("\nUUID: ", &id))
                        .add_child(info.labeled(
                            "\nLocation: ",
                            &format!(
                                "{} ({:.0}, {:.0}, {:.0})",
                                target.get_world().get_dimension(),
                                x.floor(),
                                y.floor(),
                                z.floor()
                            ),
                        ))
                        .add_child(info.labeled("\nMode: ", mode))
                        .add_child(info.labeled(
                            "   Health: ",
                            &format!("{:.1}/{}", target.get_health(), target.get_max_health()),
                        ))
                        .add_child(
                            info.labeled("   Food: ", &format!("{}/20", target.get_food_level())),
                        )
                        .add_child(info.labeled("\nPing: ", &format!("{} ms", target.get_ping())))
                        .add_child(info.labeled("   Vanish: ", status(hidden))),
                );
                return Ok(());
            }
            _ => {}
        }
        let player = sender
            .as_player()
            .ok_or("This command requires an in-game player.")?;
        match self {
            Self::VChat | Self::VInteract | Self::VChest => {
                let requested = arg
                    .map(|value| toggle(value).ok_or("Specify on or off."))
                    .transpose()?;
                let id = player_id(&player);
                let mut state = shared.lock().unwrap();
                let session = state
                    .vanished
                    .get_mut(&id)
                    .ok_or("Enable vanish first with /v on.")?;
                let settings = &mut session.settings;
                let (label, value) = match self {
                    Self::VChat => ("Public chat", &mut settings.chat),
                    Self::VInteract => ("World interactions", &mut settings.interactions),
                    Self::VChest => ("Silent chest inspection", &mut settings.silent_chests),
                    _ => unreachable!(),
                };
                *value = requested.unwrap_or(!*value);
                let enabled = *value;
                let session = *session;
                drop(state);
                crate::vanish::show_status(&player, session);
                sender.send_system_message(
                    Accent::Utility.sentence(&format!("{label} while vanished: "), status(enabled)),
                );
            }
            Self::SocialSpy => {
                let id = player_id(&player);
                let mut state = shared.lock().unwrap();
                let enabled = match arg {
                    None => !state.spies.contains(&id),
                    Some(value) => toggle(value).ok_or("Use /socialspy [on|off].")?,
                };
                if enabled {
                    state.spies.insert(id);
                } else {
                    state.spies.remove(&id);
                }
                drop(state);
                sender
                    .send_system_message(Accent::Message.sentence("Social spy ", status(enabled)));
            }
            Self::Hat => hat(&player, arg).await?,
            Self::Item => {
                if !player.has_permission("minecraft:command.give".into()).await {
                    return Err("You don't have permission to give items.".into());
                }
                let (item, count) = item_request(arg.unwrap())?;
                give_item(&player, &item, count).await?;
                sender.send_system_message(
                    Accent::Utility
                        .sentence("Received ", &format!("{count} {}", item.replace('_', " "))),
                );
            }
            Self::EnderChest => player.open_ender_chest().await,
            Self::Afk => crate::tools::toggle_afk(shared, server, &player),
            Self::Book => crate::tools::book(&player).await?,
            Self::EditSign => crate::tools::edit_sign(&player, arg)?,
            Self::InvSee => {
                let target = crate::commands::visible(shared, server, arg.unwrap())?;
                crate::inspect::open(shared, &player, &target).await;
            }
            Self::Mob => crate::tools::spawn(&player, arg.unwrap()).await?,
            Self::Near => {
                let radius = arg
                    .unwrap_or("200")
                    .parse::<u16>()
                    .ok()
                    .filter(|r| (1..=1000).contains(r))
                    .ok_or("Choose a radius between 1 and 1000 blocks.")?;
                let hidden = shared.lock().unwrap().vanished.clone();
                let (x, y, z) = player.get_position();
                let world = player.get_world();
                let id = player_id(&player);
                let mut nearby = Vec::new();
                for other in server.get_all_players() {
                    let other_id = player_id(&other);
                    if other_id == id || hidden.contains_key(&other_id) {
                        continue;
                    }
                    let other_world = other.get_world();
                    if world.get_id() != other_world.get_id()
                        || world.get_dimension() != other_world.get_dimension()
                    {
                        continue;
                    }
                    let (a, b, c) = other.get_position();
                    let distance = (x - a).hypot(y - b).hypot(z - c);
                    if distance <= f64::from(radius) {
                        nearby.push((distance.round() as u16, other.get_name()));
                    }
                }
                nearby.sort();
                let entries = nearby
                    .into_iter()
                    .map(|(d, n)| format!("{n} ({d}m)"))
                    .collect::<Vec<_>>();
                sender.send_system_message(Accent::Utility.labeled(
                    &format!("Within {radius} blocks: "),
                    &if entries.is_empty() {
                        "none".into()
                    } else {
                        entries.join(", ")
                    },
                ));
            }
            _ => unreachable!(),
        }
        Ok(())
    }

    async fn toggle_player(
        self,
        shared: &Shared,
        sender: &CommandSender,
        server: &Server,
        arg: Option<&str>,
    ) -> Result<(), String> {
        let words: Vec<_> = arg.unwrap_or_default().split_whitespace().collect();
        let (name, requested) = match words.as_slice() {
            [] => (None, None),
            [value] if toggle(value).is_some() => (None, toggle(value)),
            [name] => (Some(*name), None),
            [name, value] if toggle(value).is_some() => (Some(*name), toggle(value)),
            _ => return Err("Specify one player and optionally on or off.".into()),
        };
        let target = match name {
            Some(name) => online(shared, server, name)?,
            None => sender
                .as_player()
                .ok_or("Specify a player from the console.")?,
        };
        let id = player_id(&target);
        let (label, enabled) = if matches!(self, Self::God) {
            if shared.lock().unwrap().vanished.contains_key(&id) {
                return Err("God mode is active while vanished.".into());
            }
            if matches!(
                target.get_gamemode(),
                GameMode::Creative | GameMode::Spectator
            ) {
                return Err("Your game mode already protects you from damage.".into());
            }
            let enabled = requested.unwrap_or(!target.get_abilities().invulnerable);
            target.set_invulnerable(enabled);
            ("God mode", enabled)
        } else {
            (
                "Vanish",
                set_vanish(shared, server, &target, requested).await,
            )
        };
        target.send_system_message(
            Accent::Utility.sentence(&format!("{label} "), status(enabled)),
            false,
        );
        if sender.as_player().is_none_or(|p| player_id(&p) != id) {
            sender.send_system_message(Accent::Utility.sentence(
                &format!("{label} {} for ", status(enabled)),
                &target.get_name(),
            ));
        }
        Ok(())
    }
}

pub async fn set_vanish(
    shared: &Shared,
    server: &Server,
    target: &Player,
    requested: Option<bool>,
) -> bool {
    let id = player_id(target);
    let defaults = shared.lock().unwrap().config.vanish;
    let snapshot = BeforeVanish::capture(target, defaults);
    let previous = {
        let mut state = shared.lock().unwrap();
        let previous = state.vanished.get(&id).copied();
        if requested == Some(previous.is_some()) {
            return previous.is_some();
        }
        if previous.is_none() {
            state.vanished.insert(id.clone(), snapshot);
            state.inspections.retain(|_, view| view.target != id);
            state
                .requests
                .retain(|(from, to), _| from != &id && to != &id);
        } else {
            state.vanished.remove(&id);
        }
        previous
    };
    let enabled = previous.is_none();
    visibility(server, target, enabled, previous.unwrap_or(snapshot));
    if enabled {
        crate::vanish::show_status(target, snapshot);
    } else if previous.is_some_and(|s| s.status_after <= std::time::Instant::now()) {
        target.send_system_message(notice(""), true);
    }
    sync_equipment(shared, server, target, enabled).await;
    enabled
}

fn seen(
    shared: &Shared,
    sender: &CommandSender,
    server: &Server,
    name: &str,
) -> Result<(), String> {
    let last = shared
        .lock()
        .unwrap()
        .saved
        .last_seen
        .values()
        .filter(|entry| entry.name.eq_ignore_ascii_case(name))
        .max_by_key(|entry| entry.logout)
        .cloned();
    // An exact logout record takes priority over partial online matches.
    let player = if last.is_some() {
        server.get_player_by_name(name).filter(|player| {
            !shared
                .lock()
                .unwrap()
                .vanished
                .contains_key(&player_id(player))
        })
    } else {
        crate::commands::visible_match(shared, server, name)?
    };
    if let Some(player) = player {
        sender.send_system_message(
            Accent::Utility.sentence(&format!("{} is ", player.get_name()), "online"),
        );
        return Ok(());
    }
    let last = last.ok_or("No logout recorded for that player yet.")?;
    let elapsed = now().saturating_sub(last.logout);
    let ago = match elapsed {
        0..60 => format!("{elapsed}s"),
        60..3600 => format!("{}m", elapsed / 60),
        3600..86400 => format!("{}h {}m", elapsed / 3600, elapsed / 60 % 60),
        _ => format!("{}d {}h", elapsed / 86400, elapsed / 3600 % 24),
    };
    sender.send_system_message(
        Accent::Utility
            .labeled(&format!("{} was last seen ", last.name), &ago)
            .add_child(notice(" ago.")),
    );
    Ok(())
}

async fn give_item(player: &Player, item: &str, count: u16) -> Result<(), String> {
    let stack = ItemStack::new(item, 1);
    if stack
        .get_registry_key()
        .await
        .trim_start_matches("minecraft:")
        != item
        || item == "air"
    {
        return Err(format!("Unknown item '{item}'."));
    }
    let max = u16::from(stack.get_max_count().await).max(1);
    let inventory = player.get_inventory().as_inventory();
    // Do not merge by item ID: existing stacks may carry custom components.
    let empty = inventory
        .get_all_items()
        .into_iter()
        .enumerate()
        .filter_map(|(slot, stack)| stack.is_none().then_some(slot as u32))
        .collect::<Vec<_>>();
    if empty.len() < usize::from(count.div_ceil(max)) {
        return Err("Not enough empty inventory slots for those items.".into());
    }
    let mut remaining = count;
    for slot in empty {
        let amount = remaining.min(max);
        inventory
            .set_item(slot, Some(ItemStack::new(item, amount as u8)))
            .await;
        remaining -= amount;
        if remaining == 0 {
            break;
        }
    }
    Ok(())
}

fn item_request(input: &str) -> Result<(String, u16), String> {
    let mut words = input.split_whitespace();
    let item = words.next().unwrap_or_default().to_ascii_lowercase();
    let item = item.strip_prefix("minecraft:").unwrap_or(&item);
    if item.is_empty()
        || item.len() > 128
        || !item
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
    {
        return Err("Use an item name like stone or minecraft:oak_log.".into());
    }
    let count = words
        .next()
        .unwrap_or("1")
        .parse::<u16>()
        .ok()
        .filter(|n| (1..=2304).contains(n) && words.next().is_none())
        .ok_or("Use /item <item> [amount] with an amount from 1 to 2304.")?;
    Ok((item.into(), count))
}

#[test]
fn item_shortcut_accepts_only_a_name_and_bounded_amount() {
    assert_eq!(item_request("stone").unwrap(), ("stone".into(), 1));
    assert_eq!(
        item_request("minecraft:oak_log 64").unwrap(),
        ("oak_log".into(), 64)
    );
    for invalid in [
        "",
        "@a stone",
        "stone 0",
        "stone 2305",
        "stone 1 extra",
        "stone[custom_data={}]",
    ] {
        assert!(item_request(invalid).is_err());
    }
}

async fn hat(player: &Player, arg: Option<&str>) -> Result<(), String> {
    if arg.is_some_and(|a| a != "remove") {
        return Err("Use /hat or /hat remove.".into());
    }
    let equipment = player.get_inventory();
    let inventory = equipment.as_inventory();
    let slot = u32::from(equipment.get_selected_slot());
    let helmet = equipment.get_helmet();
    if let Some(stack) = &helmet
        && stack
            .get_enchantments()
            .await
            .iter()
            .any(|e| matches!(e.enchantment, Enchantment::BindingCurse))
    {
        return Err("Your helmet has Curse of Binding.".into());
    }
    let held = inventory.get_item(slot);
    if arg.is_some() {
        if held.is_some() {
            return Err("Select an empty hotbar slot first.".into());
        }
        if helmet.is_none() {
            return Err("You aren't wearing a hat.".into());
        }
        equipment.set_helmet(None).await;
        inventory.set_item(slot, helmet).await;
        crate::tell(player, "Hat removed.");
    } else {
        let item = held.ok_or("Hold an item to wear it as a hat.")?;
        if item.get_count().await != 1 {
            return Err("Hold a single item to wear it as a hat.".into());
        }
        equipment.set_helmet(Some(item)).await;
        inventory.set_item(slot, helmet).await;
        crate::tell(player, "Hat equipped.");
    }
    Ok(())
}
