use std::{
    collections::{BTreeMap, BTreeSet},
    time::{Duration, Instant},
};

use pumpkin_plugin_api::{
    Player, Server,
    host::status_effect::{StatusEffectInstance, StatusEffectType},
    uuid,
};

use crate::{Accent, Shared, location::Location, notice, player_id, warn};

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
    Player(String, String),
}

impl Destination {
    fn waypoint(&self) -> (&str, Accent) {
        match self {
            Self::Saved(_, label, accent) => (label, *accent),
            Self::Player(_, name) => (name, Accent::Teleport),
        }
    }
}

struct Pending {
    origin: Location,
    destination: Destination,
    ready_at: Instant,
    frame: Frame,
    fade_pending: bool,
}

const TRACK: usize = 14;
const TRANSITION: Duration = Duration::from_millis(700);
const DARKNESS_LEAD: Duration = Duration::from_millis(1700);

#[derive(Clone, Copy, PartialEq, Debug)]
struct Frame {
    position: usize,
    seconds: u64,
    closing: usize,
}

fn progress(remaining: Duration, total: Duration) -> Frame {
    let elapsed = total.saturating_sub(remaining);
    let position = elapsed.as_nanos() * TRACK as u128 / total.as_nanos().max(1);
    Frame {
        position: position as usize,
        seconds: remaining.as_secs() + u64::from(remaining.subsec_nanos() != 0),
        closing: (TRANSITION.saturating_sub(remaining).as_nanos() * TRACK as u128)
            .div_ceil(TRANSITION.as_nanos()) as usize,
    }
}

fn waypoint(
    player: &Player,
    label: &str,
    accent: Accent,
    Frame {
        position,
        seconds,
        closing,
    }: Frame,
) {
    if closing > 0 {
        // Reel in the trail, slowing down as the chevrons settle around the label.
        let left = TRACK - closing;
        let trail = position * left * left / (TRACK * TRACK);
        let start = if trail == 0 { "" } else { "◆" };
        let end = if closing <= TRACK / 2 { "1s" } else { "«" };
        player.send_system_message(
            notice(start)
                .add_child(accent.text(&"-".repeat(trail)))
                .add_child(notice("»  "))
                .add_child(accent.text(label))
                .add_child(notice(&format!("  {end}"))),
            true,
        );
        return;
    }
    let line = notice("◆")
        .add_child(accent.text(&format!("{}>", "-".repeat(position))))
        .add_child(notice(&"-".repeat(TRACK - 1 - position)))
        .add_child(accent.text(&format!("  {label}")))
        .add_child(notice(&format!("  {seconds}s")));
    player.send_system_message(line, true);
}

async fn dim(player: &Player, remaining: Duration) {
    if player.has_effect(StatusEffectType::Darkness)
        || player.has_effect(StatusEffectType::Blindness)
    {
        return;
    }
    player
        .add_effect(StatusEffectInstance {
            effect_type: StatusEffectType::Darkness,
            // Cover the remaining warmup, then allow the client's 22-tick fade out.
            duration: remaining.as_millis().div_ceil(50) as u32 + 22,
            amplifier: 0,
            ambient: true,
            show_particles: false,
            show_icon: false,
        })
        .await;
}

fn interrupted(player: &Player, position: usize, reason: &str, detail: &str) {
    player.send_system_message(
        Accent::Error
            .text(&format!("◆{}X", "-".repeat(position)))
            .add_child(notice(&"-".repeat(TRACK - 1 - position)))
            .add_child(Accent::Error.text(&format!("  {reason}"))),
        true,
    );
    warn(player, detail);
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
        let warmup = state.config.teleports.warmup_seconds;
        let fade_pending = state.config.teleports.darkness;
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

        let frame = Frame {
            position: 0,
            seconds: warmup.into(),
            closing: 0,
        };
        let pending = Pending {
            origin,
            destination,
            ready_at: now + Duration::from_secs(warmup.into()),
            frame,
            fade_pending,
        };
        if warmup != 0 {
            let (label, accent) = pending.destination.waypoint();
            let label = label.to_owned();
            teleports.pending.insert(id, pending);
            drop(state);
            traveler.send_system_message(notice("Stand still to teleport."), false);
            waypoint(traveler, &label, accent, frame);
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
            Some(("You died", "Teleport cancelled because you died."))
        } else if !origin.still_at(&traveler) {
            Some(("You moved", "Teleport cancelled because you moved."))
        } else {
            None
        };
        if let Some((reason, message)) = cancellation {
            if let Some(pending) = remove_pending(shared, &id, ready_at) {
                interrupted(&traveler, pending.frame.position, reason, message);
            }
            continue;
        }
        let now = Instant::now();
        if now < ready_at {
            let mut state = shared.lock().unwrap();
            let total = Duration::from_secs(state.config.teleports.warmup_seconds.into());
            let Some(current) = state.teleports.pending.get_mut(&id) else {
                continue;
            };
            let remaining = ready_at - now;
            let frame = progress(remaining, total);
            let begin_fade = current.fade_pending && remaining <= DARKNESS_LEAD;
            if current.ready_at != ready_at || (current.frame == frame && !begin_fade) {
                continue;
            }
            if begin_fade {
                current.fade_pending = false;
            }
            current.frame = frame;
            let (label, accent) = current.destination.waypoint();
            let label = label.to_owned();
            drop(state);
            waypoint(&traveler, &label, accent, frame);
            if begin_fade {
                dim(&traveler, remaining).await;
            }
        } else {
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
                interrupted(
                    &traveler,
                    TRACK - 1,
                    "Teleport failed",
                    &format!("Teleport failed: {error}"),
                );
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
        if matches!(&pending.destination, Destination::Player(target, _) if target == id) {
            cancelled.push((traveler.clone(), pending.frame.position));
            return false;
        }
        true
    });
    drop(state);
    for (id, position) in cancelled {
        if let Some(traveler) = online(server, &id) {
            interrupted(
                &traveler,
                position,
                "Target disconnected",
                "Teleport cancelled because the target disconnected.",
            );
        }
    }
}

fn remove_pending(shared: &Shared, id: &str, ready_at: Instant) -> Option<Pending> {
    shared.lock().unwrap().teleports.take_pending(id, ready_at)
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
        Destination::Player(target, _) => online(server, &target)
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
    let cooldown = state.config.teleports.cooldown_seconds;
    if cooldown != 0 {
        state.teleports.cooldowns.insert(
            id.clone(),
            Instant::now() + Duration::from_secs(cooldown.into()),
        );
    }
    state.back.insert(id, pending.origin);
    drop(state);
    if pending.frame.seconds != 0 {
        waypoint(
            traveler,
            &label,
            accent,
            Frame {
                position: TRACK,
                seconds: 0,
                closing: TRACK,
            },
        );
    }
    traveler.send_system_message(accent.sentence("Teleported to ", &label), false);
    Ok(())
}

pub fn online(server: &Server, id: &str) -> Option<Player> {
    uuid::parse(id).and_then(|id| server.get_player_by_uuid(id))
}

#[test]
fn waypoint_counts_down_without_reaching_the_end_early() {
    let total = Duration::from_secs(4);
    assert_eq!(
        progress(total, total),
        Frame {
            position: 0,
            seconds: 4,
            closing: 0,
        }
    );
    assert_eq!(
        progress(total / 2, total),
        Frame {
            position: 7,
            seconds: 2,
            closing: 0,
        }
    );
    assert_eq!(
        progress(Duration::from_nanos(1), total),
        Frame {
            position: TRACK - 1,
            seconds: 1,
            closing: TRACK,
        }
    );
    assert_eq!(
        progress(Duration::ZERO, total),
        Frame {
            position: TRACK,
            seconds: 0,
            closing: TRACK,
        }
    );
}
