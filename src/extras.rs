use pumpkin_plugin_api::{
    Enchantment, ItemStack, Player, Server, command::CommandSender, common::GameMode,
};

use crate::{Shared, commands::online, notice, player_id, teleport};

#[derive(Clone, Copy)]
pub enum Extra {
    Afk,
    Book,
    EditSign,
    InvSee,
    Mob,
    God,
    Vanish,
    Join,
    Leave,
    VChat,
    VInteract,
    VChest,
    SocialSpy,
    Seen,
    Playtime,
    Whois,
    Hat,
    Item,
    EnderChest,
    Near,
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

pub(crate) fn status(enabled: bool) -> String {
    if enabled {
        tr!("general.enabled")
    } else {
        tr!("general.disabled")
    }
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
            Self::Seen | Self::Whois | Self::Playtime => {
                return crate::history::report(self, shared, sender, server, arg);
            }
            _ => {}
        }
        let player = sender
            .as_player()
            .ok_or_else(|| tr!("general.players_only"))?;
        match self {
            Self::Join | Self::Leave => {
                crate::chat::broadcast_presence(shared, &player, matches!(self, Self::Join))?;
            }
            Self::VChat | Self::VInteract | Self::VChest => {
                let requested = arg
                    .map(|value| toggle(value).ok_or_else(|| tr!("extras.toggle")))
                    .transpose()?;
                let id = player_id(&player);
                let mut state = shared.lock().unwrap();
                let session = state
                    .vanished
                    .get_mut(&id)
                    .ok_or_else(|| tr!("vanish.required"))?;
                let settings = &mut session.settings;
                let (label, value) = match self {
                    Self::VChat => (tr!("extras.public_chat"), &mut settings.chat),
                    Self::VInteract => {
                        (tr!("extras.world_interactions"), &mut settings.interactions)
                    }
                    Self::VChest => (
                        tr!("extras.silent_chest_inspection"),
                        &mut settings.silent_chests,
                    ),
                    _ => unreachable!(),
                };
                *value = requested.unwrap_or(!*value);
                let enabled = *value;
                let session = *session;
                drop(state);
                crate::vanish::show_status(&player, session);
                sender.send_system_message(msg!(
                    "extras.vanish_toggle",
                    label = label,
                    status = status(enabled)
                ));
            }
            Self::SocialSpy => {
                let id = player_id(&player);
                let mut state = shared.lock().unwrap();
                let enabled = match arg {
                    None => !state.spies.contains(&id),
                    Some(value) => toggle(value).ok_or_else(|| tr!("extras.spy_usage"))?,
                };
                if enabled {
                    state.spies.insert(id);
                } else {
                    state.spies.remove(&id);
                }
                drop(state);
                sender.send_system_message(msg!("extras.spy", status = status(enabled)));
            }
            Self::Hat => hat(&player, arg).await?,
            Self::Item => {
                if !player.has_permission("minecraft:command.give".into()).await {
                    return Err(tr!("extras.item_denied"));
                }
                let (item, count) = item_request(arg.unwrap())?;
                give_item(&player, &item, count).await?;
                sender.send_system_message(msg!(
                    "extras.received",
                    count = count,
                    item = item.replace('_', " ")
                ));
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
                    .ok_or_else(|| tr!("extras.invalid_radius"))?;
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
                sender.send_system_message(msg!(
                    "extras.near",
                    radius = radius,
                    players = if entries.is_empty() {
                        tr!("general.none")
                    } else {
                        entries.join(", ")
                    }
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
            _ => return Err(tr!("extras.toggle_usage")),
        };
        let target = match name {
            Some(name) => online(shared, server, name)?,
            None => sender
                .as_player()
                .ok_or_else(|| tr!("general.console_target"))?,
        };
        let id = player_id(&target);
        let (label, enabled) = if matches!(self, Self::God) {
            if shared.lock().unwrap().vanished.contains_key(&id) {
                return Err(tr!("extras.god_vanished"));
            }
            if matches!(
                target.get_gamemode(),
                GameMode::Creative | GameMode::Spectator
            ) {
                return Err(tr!("extras.god_protected"));
            }
            let enabled = requested.unwrap_or(!target.get_abilities().invulnerable);
            target.set_invulnerable(enabled);
            (tr!("extras.god_mode"), enabled)
        } else {
            (
                tr!("extras.vanish"),
                set_vanish(shared, server, &target, requested).await,
            )
        };
        target.send_system_message(
            msg!("extras.setting", label = label, status = status(enabled)),
            false,
        );
        if sender.as_player().is_none_or(|p| player_id(&p) != id) {
            sender.send_system_message(msg!(
                "extras.setting_other",
                label = label,
                status = status(enabled),
                player = target.get_name()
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

async fn give_item(player: &Player, item: &str, count: u16) -> Result<(), String> {
    let stack = ItemStack::new(item, 1);
    if stack
        .get_registry_key()
        .await
        .trim_start_matches("minecraft:")
        != item
        || item == "air"
    {
        return Err(tr!("extras.unknown_item", item = item));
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
        return Err(tr!("extras.inventory_full"));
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
        return Err(tr!("extras.invalid_item"));
    }
    let count = words
        .next()
        .unwrap_or("1")
        .parse::<u16>()
        .ok()
        .filter(|n| (1..=2304).contains(n) && words.next().is_none())
        .ok_or_else(|| tr!("extras.item_usage"))?;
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
        return Err(tr!("extras.hat_usage"));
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
        return Err(tr!("extras.hat_bound"));
    }
    let held = inventory.get_item(slot);
    if arg.is_some() {
        if held.is_some() {
            return Err(tr!("extras.hat_slot"));
        }
        if helmet.is_none() {
            return Err(tr!("extras.hat_missing"));
        }
        equipment.set_helmet(None).await;
        inventory.set_item(slot, helmet).await;
        crate::tell(player, tr!("extras.hat_removed"));
    } else {
        let item = held.ok_or_else(|| tr!("extras.hat_empty"))?;
        if item.get_count().await != 1 {
            return Err(tr!("extras.hat_stack"));
        }
        equipment.set_helmet(Some(item)).await;
        inventory.set_item(slot, helmet).await;
        crate::tell(player, tr!("extras.hat_equipped"));
    }
    Ok(())
}
