use crate::{Accent, Shared, mobs::MOBS, notice, player_id};
use pumpkin_plugin_api::{
    ItemStack, Player, Server,
    common::{BlockPos, NbtTag, NbtTree},
    host::block_entity::BlockEntityType,
};
use std::time::Instant;

fn announce(shared: &Shared, server: &Server, player: &Player, away: bool) {
    let suffix = if away { " is now AFK." } else { " is back." };
    let message = || {
        Accent::Utility
            .text(&player.get_name())
            .add_child(notice(suffix))
    };
    if shared
        .lock()
        .unwrap()
        .vanished
        .contains_key(&player_id(player))
    {
        player.send_system_message(message(), false);
    } else {
        for recipient in server.get_all_players() {
            recipient.send_system_message(message(), false);
        }
    }
}

pub struct Activity {
    position: pumpkin_plugin_api::common::Position,
    look: (f32, f32),
    last: Instant,
    pub away: bool,
}

impl Activity {
    fn sample(player: &Player) -> Self {
        Self {
            position: player.get_position(),
            look: (player.get_yaw(), player.get_pitch()),
            last: Instant::now(),
            away: false,
        }
    }

    fn tick(&mut self, current: Self, timeout: u32) -> Option<bool> {
        let (x, y, z) = self.position;
        let (a, b, c) = current.position;
        if (x - a).hypot(y - b).hypot(z - c) > 0.25 || self.look != current.look {
            let returned = self.away;
            *self = current;
            return returned.then_some(false);
        }
        if !self.away
            && timeout != 0
            && current.last.duration_since(self.last).as_secs() >= u64::from(timeout)
        {
            self.away = true;
            return Some(true);
        }
        None
    }
}

#[test]
fn auto_afk_fires_once_and_resets_on_activity() {
    let start = Instant::now();
    let sample = |seconds, yaw| Activity {
        position: (1., 2., 3.),
        look: (yaw, 0.),
        last: start + std::time::Duration::from_secs(seconds),
        away: false,
    };
    let mut player = sample(0, 0.);
    assert_eq!(player.tick(sample(299, 0.), 300), None);
    assert_eq!(player.tick(sample(300, 0.), 300), Some(true));
    assert_eq!(player.tick(sample(301, 0.), 300), None);
    assert_eq!(player.tick(sample(302, 1.), 300), Some(false));
    assert_eq!(player.tick(sample(601, 1.), 300), None);
    assert_eq!(player.tick(sample(900, 1.), 0), None);
}

pub fn toggle_afk(shared: &Shared, server: &Server, player: &Player) {
    let id = player_id(player);
    let mut activity = Activity::sample(player);
    let mut state = shared.lock().unwrap();
    let away = !state.activity.get(&id).is_some_and(|a| a.away);
    activity.away = away;
    state.activity.insert(id, activity);
    drop(state);
    announce(shared, server, player, away);
}

pub fn return_from_afk(shared: &Shared, server: &Server, player: &Player) {
    let activity = Activity::sample(player);
    if shared
        .lock()
        .unwrap()
        .activity
        .insert(player_id(player), activity)
        .is_some_and(|a| a.away)
    {
        announce(shared, server, player, false);
    }
}

pub fn check_activity(shared: &Shared, server: &Server) {
    for player in server.get_all_players() {
        let id = player_id(&player);
        let current = Activity::sample(&player);
        let change = {
            let mut state = shared.lock().unwrap();
            let timeout = state.config.activity.afk_timeout_seconds;
            match state.activity.entry(id) {
                std::collections::btree_map::Entry::Vacant(entry) => {
                    entry.insert(current);
                    None
                }
                std::collections::btree_map::Entry::Occupied(mut entry) => {
                    entry.get_mut().tick(current, timeout)
                }
            }
        };
        if let Some(away) = change {
            announce(shared, server, &player, away);
        }
    }
}

pub fn edit_sign(player: &Player, side: Option<&str>) -> Result<(), String> {
    let front = match side.unwrap_or("front") {
        "front" => true,
        "back" => false,
        _ => return Err("Use /editsign [front|back].".into()),
    };
    let aim = "Look at a sign within five blocks.";
    let pos = player.get_target_block_exact(5., false).ok_or(aim)?.pos;
    let waxed = match player.get_world().get_block_entity(pos) {
        Some(BlockEntityType::SignBlockEntity(sign)) => sign.is_waxed(),
        Some(BlockEntityType::HangingSignBlockEntity(sign)) => sign.is_waxed(),
        _ => return Err(aim.into()),
    };
    if waxed {
        return Err("That sign is waxed.".into());
    }
    player.open_sign_editor(pos, front);
    Ok(())
}

pub async fn spawn(player: &Player, input: &str) -> Result<(), String> {
    if !player
        .has_permission("minecraft:command.summon".into())
        .await
    {
        return Err("You don't have permission to summon mobs.".into());
    }
    let mut words = input.split_whitespace();
    let name = words.next().unwrap_or_default().to_ascii_lowercase();
    let key = name.strip_prefix("minecraft:").unwrap_or(&name);
    let &(_, kind) = MOBS
        .iter()
        .find(|(name, _)| *name == key)
        .ok_or("Choose a summonable mob, such as cow or zombie.")?;
    let count = words
        .next()
        .unwrap_or("1")
        .parse::<u8>()
        .ok()
        .filter(|n| (1..=10).contains(n) && words.next().is_none())
        .ok_or("Use /mob <mob> [amount] with an amount from 1 to 10.")?;
    let BlockPos { x, y, z } = player
        .get_target_block_exact(32., false)
        .ok_or("Look at a block within 32 blocks.")?
        .pos;
    let world = player.get_world();
    if y + 2 >= world.get_max_y()
        || !(y + 1..=y + 2).all(|y| world.get_block_state(BlockPos { x, y, z }).is_air)
    {
        return Err("Choose a block with open space above it.".into());
    }
    let pos = (f64::from(x) + 0.5, f64::from(y + 1), f64::from(z) + 0.5);
    for _ in 0..count {
        world.spawn_entity(kind, pos).await;
    }
    let mob = key.replace('_', " ");
    let message = if count == 1 {
        Accent::Utility.sentence("Spawned ", &mob)
    } else {
        Accent::Utility.sentence(&format!("Spawned {count} mobs: "), &mob)
    };
    player.send_system_message(message, false);
    Ok(())
}

fn field(tree: &NbtTree, index: u32, key: &str) -> Option<u32> {
    let NbtTag::Compound(entries) = tree.tags.get(index as usize)? else {
        return None;
    };
    entries
        .iter()
        .find(|entry| entry.key == key)
        .map(|e| e.value)
}

fn unlock(tree: &mut NbtTree, name: &str) -> Result<(), &'static str> {
    const INVALID: &str = "This book has no readable signed content.";
    let id = field(tree, tree.root, "id").ok_or(INVALID)?;
    let components = field(tree, tree.root, "components").ok_or(INVALID)?;
    let key = "minecraft:written_book_content";
    let content = field(tree, components, key).ok_or(INVALID)?;
    let author = field(tree, content, "author").ok_or(INVALID)?;
    if !matches!(tree.tags.get(author as usize), Some(NbtTag::StringTag(value)) if value == name) {
        return Err("You can only unlock books you signed.");
    }
    let pages = field(tree, content, "pages").ok_or(INVALID)?;
    if !matches!(tree.tags.get(pages as usize), Some(NbtTag::ListTag(_)))
        || field(tree, components, "minecraft:writable_book_content").is_some()
    {
        return Err(INVALID);
    }
    // Pumpkin's writable codec reads the same filterable pages as plain text.
    let NbtTag::Compound(entries) = &mut tree.tags[components as usize] else {
        return Err(INVALID);
    };
    entries
        .iter_mut()
        .find(|e| e.key == key)
        .ok_or(INVALID)?
        .key = "minecraft:writable_book_content".into();
    tree.tags[id as usize] = NbtTag::StringTag("minecraft:writable_book".into());
    Ok(())
}

pub async fn book(player: &Player) -> Result<(), String> {
    let equipment = player.get_inventory();
    let inventory = equipment.as_inventory();
    let slot = u32::from(equipment.get_selected_slot());
    let hint = "Hold one signed book in your main hand.";
    let held = inventory.get_item(slot).ok_or(hint)?;
    if held
        .get_registry_key()
        .await
        .trim_start_matches("minecraft:")
        != "written_book"
        || held.get_count().await != 1
    {
        return Err(hint.into());
    }
    let error = "Could not convert that book.";
    let mut tree = held.to_nbt().await?.ok_or(error)?;
    unlock(&mut tree, &player.get_name())?;
    let writable = ItemStack::from_nbt(&tree).ok_or(error)?;
    let changed = "The held book changed. Try again.";
    let current = inventory.get_item(slot).ok_or(changed)?;
    if u32::from(equipment.get_selected_slot()) != slot
        || current.get_count().await != 1
        || !current.is_similar(held).await
    {
        return Err(changed.into());
    }
    inventory.set_item(slot, Some(writable)).await;
    player.send_system_message(
        Accent::Utility.sentence("Your book is now ", "editable"),
        false,
    );
    Ok(())
}

#[test]
fn unlocking_requires_the_author_and_keeps_pages_and_custom_components() {
    use pumpkin_plugin_api::common::NbtEntry;
    let compound = |fields: &[(&str, u32)]| {
        NbtTag::Compound(
            fields
                .iter()
                .map(|&(key, value)| NbtEntry {
                    key: key.into(),
                    value,
                })
                .collect(),
        )
    };
    let mut tree = NbtTree {
        root: 0,
        tags: vec![
            compound(&[("id", 1), ("components", 2)]),
            NbtTag::StringTag("minecraft:written_book".into()),
            compound(&[
                ("minecraft:written_book_content", 3),
                ("minecraft:custom_name", 4),
            ]),
            compound(&[("author", 5), ("pages", 6)]),
            NbtTag::StringTag("Journal".into()),
            NbtTag::StringTag("Alex".into()),
            NbtTag::ListTag(vec![7, 8]),
            NbtTag::StringTag("First".into()),
            NbtTag::StringTag("Second".into()),
        ],
    };
    assert!(unlock(&mut tree, "Steve").is_err());
    assert_eq!(field(&tree, 2, "minecraft:written_book_content"), Some(3));
    unlock(&mut tree, "Alex").unwrap();
    assert_eq!(field(&tree, 2, "minecraft:written_book_content"), None);
    assert_eq!(field(&tree, 2, "minecraft:writable_book_content"), Some(3));
    assert_eq!(field(&tree, 2, "minecraft:custom_name"), Some(4));
    assert_eq!(field(&tree, 3, "pages"), Some(6));
    assert!(matches!(&tree.tags[6], NbtTag::ListTag(pages) if pages == &[7,8]));
}
