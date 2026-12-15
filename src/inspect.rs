use std::sync::Arc;

use crate::{Accent, PlayerEvents, Shared, player_id, teleport::online, tools, warn};
use pumpkin_plugin_api::{
    Inventory, ItemStack, Player, Server,
    common::ClickType,
    events::{EventHandler, EventRef, InventoryClickEvent, InventoryCloseEvent},
    host::{gui::Gui, screens::Screen},
};

pub const EDIT: &str = "pumpkiness:command.invsee.edit";

#[derive(Clone)]
pub struct View {
    pub target: String,
    display: Arc<Inventory>,
}

// Main storage, hotbar, armor (helmet first), offhand.
fn target_slot(slot: i16) -> Option<u8> {
    match slot {
        0..=26 => Some(slot as u8 + 9),
        27..=35 => Some(slot as u8 - 27),
        36..=39 => Some(75 - slot as u8),
        40 => Some(40),
        _ => None,
    }
}

pub async fn open(shared: &Shared, player: &Player, target: &Player) {
    let viewer = player_id(player);
    let id = player_id(target);
    let edit = viewer != id && player.has_permission(EDIT.into()).await;
    let gui = Gui::new(
        Screen::Generic9x5,
        Accent::Utility.labeled(
            if edit { "Edit: " } else { "Inventory: " },
            &target.get_name(),
        ),
    );
    // The display is always locked. Only the click handler can transfer real items.
    gui.set_allow_grab_items(false).await;
    gui.set_allow_put_items(false).await;
    let display = Arc::new(gui.get_inventory().await);
    for slot in 0..=40 {
        if let Some(item) = target.get_inventory_item(target_slot(slot).unwrap()) {
            display.set_item(slot as u32, Some(item)).await;
        }
    }
    player.open_gui(gui).await;
    let mut state = shared.lock().unwrap();
    state.inspections.remove(&viewer);
    if edit && !state.vanished.contains_key(&id) {
        state.inspections.insert(
            viewer,
            View {
                target: id,
                display,
            },
        );
    }
}

impl EventHandler<InventoryCloseEvent> for PlayerEvents {
    async fn handle(&self, _: Server, handle: EventRef<'_, InventoryCloseEvent>) {
        if let Ok(event) = handle.get() {
            self.0
                .lock()
                .unwrap()
                .inspections
                .remove(&player_id(&event.player));
        }
    }
}

async fn unchanged(live: &Option<ItemStack>, shown: Option<ItemStack>) -> bool {
    match (live, shown) {
        (None, None) => true,
        (Some(a), Some(b)) => a.get_count().await == b.get_count().await && a.is_similar(b).await,
        _ => false,
    }
}

impl EventHandler<InventoryClickEvent> for PlayerEvents {
    async fn handle(&self, server: Server, handle: EventRef<'_, InventoryClickEvent>) {
        let Ok(mut event) = handle.get() else { return };
        tools::return_from_afk(&self.0, &server, &event.player);
        if event.cancelled || event.window_type != Some(Screen::Generic9x5) {
            return;
        }
        let slot = event.raw_slot;
        let Some(index) = target_slot(slot) else {
            return;
        };
        let id = player_id(&event.player);
        let Some(view) = self.0.lock().unwrap().inspections.get(&id).cloned() else {
            return;
        };
        let click = event.click_type;
        let button = event.hotbar_button;
        event.cancelled = true;
        if handle.set(event).is_err() {
            return;
        }
        let Some(viewer) = online(&server, &id) else {
            return;
        };
        let Some(target) = online(&server, &view.target) else {
            return;
        };
        if !viewer.has_permission(EDIT.into()).await
            || !viewer
                .has_permission("pumpkiness:command.invsee".into())
                .await
        {
            return;
        }
        let inventory = viewer.get_inventory();
        let other_slot = match click {
            ClickType::Left => None,
            ClickType::NumberKey if (0..9).contains(&button) => Some(button as u8),
            ClickType::ShiftLeft | ClickType::ShiftRight => {
                let Some(empty) = inventory.as_inventory().first_empty() else {
                    warn(&viewer, "Make room in your inventory first.");
                    return;
                };
                Some(empty as u8)
            }
            _ => return,
        };
        let live = target.get_inventory_item(index);
        if !unchanged(&live, view.display.get_item(slot as u32)).await {
            view.display.set_item(slot as u32, live).await;
            warn(&viewer, "That slot changed. Check it and click again.");
            return;
        }
        let incoming = match other_slot {
            Some(i) => viewer.get_inventory_item(i),
            None => inventory.get_cursor_item(),
        };
        if (36..=39).contains(&index)
            && let Some(item) = &incoming
            && item.get_count().await != 1
        {
            warn(&viewer, "Only a single item can go in an armor slot.");
            return;
        }
        {
            let state = self.0.lock().unwrap();
            if state.vanished.contains_key(&view.target)
                || !state
                    .inspections
                    .get(&id)
                    .is_some_and(|v| Arc::ptr_eq(&v.display, &view.display))
            {
                return;
            }
        }
        target.set_inventory_item(index, incoming).await;
        match other_slot {
            Some(i) => viewer.set_inventory_item(i, live).await,
            None => inventory.set_cursor_item(live).await,
        }
        view.display
            .set_item(slot as u32, target.get_inventory_item(index))
            .await;
    }
}
