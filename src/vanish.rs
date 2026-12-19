use std::time::{Duration, Instant};

use crate::{
    Accent, PlayerEvents, Shared, extras::BeforeVanish, player_id, state::VanishConfig, teleport,
    tools, warn,
};
use pumpkin_plugin_api::{
    Player, Server, World,
    common::{BlockPos, Hand},
    events::{
        BlockBreakEvent, BlockPlaceEvent, EventHandler, EventRef, PlayerInteractEntityEvent,
        PlayerInteractEvent,
    },
    host::{
        block_entity::BlockEntityType, event::InteractAction, gui::Gui, screens::Screen,
        world::get_block_properties,
    },
    text::TextComponent,
};

// Let transient action-bar messages finish before restoring the vanish status.
pub fn notification(shared: &Shared, player: &Player, message: TextComponent) {
    let id = player_id(player);
    if let Some(session) = shared.lock().unwrap().vanished.get_mut(&id) {
        session.status_after = Instant::now() + Duration::from_secs(2);
    }
    player.send_system_message(message, true);
}

pub fn refresh(shared: &Shared, server: &Server) {
    let sessions = shared.lock().unwrap().vanished.clone();
    for (id, session) in sessions {
        if let Some(player) = teleport::online(server, &id) {
            show_status(&player, session);
        }
    }
}

pub fn show_status(player: &Player, session: BeforeVanish) {
    if Instant::now() < session.status_after {
        return;
    }
    let setting = |label, enabled| {
        if enabled {
            Accent::Economy.labeled(label, "ON")
        } else {
            Accent::Error.labeled(label, "OFF")
        }
    };
    let settings = session.settings;
    player.send_system_message(
        Accent::Warp
            .text("Vanished")
            .add_child(setting(" · Chat: ", settings.chat))
            .add_child(setting(" · Interact: ", settings.interactions))
            .add_child(setting(" · Silent chests: ", settings.silent_chests)),
        true,
    );
}

impl PlayerEvents {
    pub(super) fn vanish_settings(&self, player: &Player) -> Option<VanishConfig> {
        let id = player_id(player);
        self.0.lock().unwrap().vanished.get(&id).map(|v| v.settings)
    }

    fn blocked(&self, player: &Player) -> bool {
        self.vanish_settings(player)
            .is_some_and(|s| !s.interactions)
    }
}

impl EventHandler<BlockBreakEvent> for PlayerEvents {
    async fn handle(&self, _: Server, handle: EventRef<'_, BlockBreakEvent>) {
        if let Ok(mut event) = handle.get()
            && !event.cancelled
            && event.player.as_ref().is_some_and(|p| self.blocked(p))
        {
            event.cancelled = true;
            let _ = handle.set(event);
        }
    }
}

impl EventHandler<BlockPlaceEvent> for PlayerEvents {
    async fn handle(&self, _: Server, handle: EventRef<'_, BlockPlaceEvent>) {
        if let Ok(mut event) = handle.get()
            && !event.cancelled
            && self.blocked(&event.player)
        {
            event.cancelled = true;
            let _ = handle.set(event);
        }
    }
}

impl EventHandler<PlayerInteractEntityEvent> for PlayerEvents {
    async fn handle(&self, _: Server, handle: EventRef<'_, PlayerInteractEntityEvent>) {
        if let Ok(mut event) = handle.get()
            && !event.cancelled
            && self.blocked(&event.player)
        {
            event.cancelled = true;
            let _ = handle.set(event);
        }
    }
}

impl EventHandler<PlayerInteractEvent> for PlayerEvents {
    async fn handle(&self, server: Server, handle: EventRef<'_, PlayerInteractEvent>) {
        let Ok(mut event) = handle.get() else { return };
        if event.cancelled {
            return;
        }
        let player = &event.player;
        tools::return_from_afk(&self.0, &server, player);
        let Some(settings) = self.vanish_settings(player) else {
            return;
        };
        let inspect = settings.silent_chests
            && matches!(event.action, InteractAction::RightClickBlock)
            && matches!(
                event.block.trim_start_matches("minecraft:"),
                "chest" | "trapped_chest" | "ender_chest"
            )
            && !(player.is_sneaking()
                && settings.interactions
                && (player.get_inventory().get_main_hand().is_some()
                    || player.get_inventory().get_off_hand().is_some()));
        if !inspect && settings.interactions {
            return;
        }
        if inspect
            && matches!(event.hand, Hand::Right)
            && let Some(pos) = event.clicked_pos
            && preview(player, pos).await.is_none()
        {
            warn(player, "Cannot inspect this chest.");
        }
        event.cancelled = true;
        let _ = handle.set(event);
    }
}

// The right half appears first in a vanilla double chest.
fn halves(world: &World, pos: BlockPos) -> Option<Vec<BlockPos>> {
    let state = world.get_block_state(pos);
    let props = get_block_properties(state.id);
    let property = |key| {
        props
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    };
    let (sign, opposite) = match property("type") {
        Some("left") => (1, "right"),
        Some("right") => (-1, "left"),
        _ => return Some(vec![pos]),
    };
    let facing = property("facing")?;
    let (dx, dz) = match facing {
        "north" => (1, 0),
        "east" => (0, 1),
        "south" => (-1, 0),
        "west" => (0, -1),
        _ => return None,
    };
    let other = BlockPos {
        x: pos.x + dx * sign,
        z: pos.z + dz * sign,
        ..pos
    };
    let neighbor = world.get_block_state(other);
    let props = get_block_properties(neighbor.id);
    if neighbor.block_name != state.block_name
        || !props.iter().any(|(k, v)| k == "type" && v == opposite)
        || !props.iter().any(|(k, v)| k == "facing" && v == facing)
    {
        return None;
    }
    Some(if sign == 1 {
        vec![other, pos]
    } else {
        vec![pos, other]
    })
}

// Copy stacks into a locked GUI without registering a viewer on the real chest.
async fn preview(player: &Player, pos: BlockPos) -> Option<()> {
    let world = player.get_world();
    let positions = halves(&world, pos)?;
    let screen = if positions.len() == 2 {
        Screen::Generic9x6
    } else {
        Screen::Generic9x3
    };
    let gui = Gui::new(screen, TextComponent::text("Chest (read only)"));
    gui.set_allow_grab_items(false).await;
    gui.set_allow_put_items(false).await;
    let display = gui.get_inventory().await;
    for (index, pos) in positions.into_iter().enumerate() {
        let source = match world.get_block_entity(pos)? {
            BlockEntityType::ChestBlockEntity(chest) => chest.get_container().get_inventory(),
            BlockEntityType::TrappedChestBlockEntity(chest) => {
                chest.get_container().get_inventory()
            }
            BlockEntityType::EnderChestBlockEntity(_) => player.get_ender_chest(),
            _ => return None,
        };
        for slot in 0..27 {
            if let Some(item) = source.get_item(slot) {
                display.set_item(index as u32 * 27 + slot, Some(item)).await;
            }
        }
    }
    player.open_gui(gui).await;
    Some(())
}
