use std::{
    collections::{BTreeMap, BTreeSet},
    time::{Duration, Instant},
};

use pumpkin_plugin_api::{Player, Server, uuid};

use crate::{Accent, Shared, location::Location, player_id, warn};

#[derive(Default)]
pub struct Teleports {
    pending: BTreeMap<String, Pending>,
    cooldowns: BTreeMap<String, Instant>,
    in_flight: BTreeSet<String>,
}

impl Teleports {
    pub fn expire_cooldowns(&mut self) {
        let now = Instant::now();
        self.cooldowns.retain(|_, until| *until > now);
    }

    fn take_pending(&mut self, id: &str, ready_at: Instant) -> Option<Pending> {
        if self.pending.get(id)?.ready_at == ready_at {
            self.pending.remove(id)
        } else {
            None
        }
    }
}

pub enum Destination {
    Saved(Location, String, Accent),
    Player(String),
}

struct Pending {
    origin: Location,
    destination: Destination,
    ready_at: Instant,
}

pub async fn start(
    shared: &Shared,
    server: &Server,
    traveler: &Player,
    destination: Destination,
) -> Result<(), String> {
    if traveler.get_health() <= 0.0 {
        return Err("You cannot teleport while dead.".into());
    }
    let id = player_id(traveler);
    let origin = Location::of(traveler);
    let now = Instant::now();
    let pending = {
        let mut state = shared.lock().unwrap();
        let warmup = state.config.teleport_warmup_seconds;
        let teleports = &mut state.teleports;
        if teleports.pending.contains_key(&id) || teleports.in_flight.contains(&id) {
            return Err("You already have a teleport in progress.".into());
        }
        if let Some(time_left) = teleports
            .cooldowns
            .get(&id)
            .map(|until| until.saturating_duration_since(now))
            && !time_left.is_zero()
        {
            return Err(format!(
                "You can teleport again in {}s.",
                time_left.as_secs() + u64::from(time_left.subsec_nanos() != 0)
            ));
        }

        let pending = Pending {
            origin,
            destination,
            ready_at: now + Duration::from_secs(warmup.into()),
        };
        if warmup != 0 {
            teleports.pending.insert(id, pending);
            drop(state);
            traveler.send_system_message(
                crate::Accent::Teleport
                    .labeled("Teleporting in ", &format!("{warmup}s"))
                    .add_child(crate::notice(". Stand still.")),
                false,
            );
            return Ok(());
        }
        teleports.in_flight.insert(id.clone());
        pending
    };
    finish(shared, server, traveler, id, pending).await
}

pub async fn tick(shared: &Shared, server: &Server) {
    let pending: Vec<_> = shared
        .lock()
        .unwrap()
        .teleports
        .pending
        .iter()
        .map(|(id, pending)| (id.clone(), pending.origin.clone(), pending.ready_at))
        .collect();
    for (id, origin, ready_at) in pending {
        let Some(traveler) = online(server, &id) else {
            remove_pending(shared, &id, ready_at);
            continue;
        };
        let cancellation = if traveler.get_health() <= 0.0 {
            Some("Teleport cancelled because you died.")
        } else if !origin.still_at(&traveler) {
            Some("Teleport cancelled because you moved.")
        } else {
            None
        };
        if let Some(message) = cancellation {
            if remove_pending(shared, &id, ready_at) {
                warn(&traveler, message);
            }
            continue;
        }
        if Instant::now() >= ready_at {
            let pending = {
                let mut state = shared.lock().unwrap();
                let teleports = &mut state.teleports;
                let Some(pending) = teleports.take_pending(&id, ready_at) else {
                    continue;
                };
                teleports.in_flight.insert(id.clone());
                pending
            };
            if let Err(error) = finish(shared, server, &traveler, id, pending).await {
                warn(&traveler, format!("Teleport failed: {error}"));
            }
        }
    }
}

pub fn cancel_for_disconnect(shared: &Shared, server: &Server, id: &str) {
    let mut state = shared.lock().unwrap();
    state.disconnect(id);
    state.teleports.pending.remove(id);
    let mut cancelled = Vec::new();
    state.teleports.pending.retain(|traveler, pending| {
        if matches!(&pending.destination, Destination::Player(target) if target == id) {
            cancelled.push(traveler.clone());
            return false;
        }
        true
    });
    drop(state);
    for id in cancelled {
        if let Some(traveler) = online(server, &id) {
            warn(
                &traveler,
                "Teleport cancelled because the target disconnected.",
            );
        }
    }
}

fn remove_pending(shared: &Shared, id: &str, ready_at: Instant) -> bool {
    shared
        .lock()
        .unwrap()
        .teleports
        .take_pending(id, ready_at)
        .is_some()
}

async fn finish(
    shared: &Shared,
    server: &Server,
    traveler: &Player,
    id: String,
    pending: Pending,
) -> Result<(), String> {
    let destination = match pending.destination {
        Destination::Saved(location, label, accent) => Ok((location, label, accent)),
        Destination::Player(target) => online(server, &target)
            .filter(|_| !shared.lock().unwrap().vanished.contains_key(&target))
            .filter(|target| target.get_health() > 0.0)
            .map(|target| (Location::of(&target), target.get_name(), Accent::Teleport))
            .ok_or_else(|| "The target is offline or dead.".to_owned()),
    };
    let result = match destination {
        Ok((destination, label, accent)) => destination
            .teleport(server, traveler)
            .await
            .map(|()| (label, accent)),
        Err(e) => Err(e),
    };
    let mut state = shared.lock().unwrap();
    state.teleports.in_flight.remove(&id);
    let (label, accent) = result?;
    let cooldown = state.config.teleport_cooldown_seconds;
    if cooldown != 0 {
        state.teleports.cooldowns.insert(
            id.clone(),
            Instant::now() + Duration::from_secs(cooldown.into()),
        );
    }
    state.back.insert(id, pending.origin);
    drop(state);
    traveler.send_system_message(accent.sentence("Teleported to ", &label), false);
    Ok(())
}

pub fn online(server: &Server, id: &str) -> Option<Player> {
    uuid::parse(id).and_then(|id| server.get_player_by_uuid(id))
}
