use std::{
    collections::{BTreeMap, BTreeSet},
    time::{Duration, Instant},
};

use pumpkin_plugin_api::{
    Player, Server,
    host::sounds::{Sound, SoundCategory},
    host::status_effect::{StatusEffectInstance, StatusEffectType},
    particles::Particle,
    uuid,
};

use crate::{Accent, Shared, location::Location, notice, player_id, vanish::notification, warn};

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

#[derive(Clone)]
pub enum Destination {
    Saved(Location, String, Accent),
    Player(String, String),
}

impl Destination {
    fn resolve(
        self,
        shared: &Shared,
        server: &Server,
    ) -> Result<(Location, String, Accent), String> {
        match self {
            Self::Saved(location, label, accent) => Ok((location, label, accent)),
            Self::Player(target, _) => online(server, &target)
                .filter(|_| !shared.lock().unwrap().vanished.contains_key(&target))
                .filter(|target| target.get_health() > 0.0)
                .map(|target| (Location::of(&target), target.get_name(), Accent::Teleport))
                .ok_or_else(|| tr!("teleport.target_offline")),
        }
    }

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
    warmup: Duration,
    frame: Frame,
    transition_pending: bool,
}

const TRACK: usize = 14;
const TRANSITION: Duration = Duration::from_millis(700);
const EFFECT_LEAD: Duration = Duration::from_millis(1700);

enum Portal {
    Gathering,
    Burst,
}

fn particles(server: &Server, origin: &Location, landing: Option<&Location>, phase: Portal) {
    // World broadcasts also send distant clients the coordinates of private homes.
    for viewer in server.get_all_players() {
        let at = Location::of(&viewer);
        for point in std::iter::once(origin).chain(landing) {
            if !at.within(point, 32.0) {
                continue;
            }
            let (x, y, z) = point.position();
            let center = (x, y + 0.9, z);
            match phase {
                Portal::Gathering => {
                    viewer.spawn_particles(Particle::Portal, center, 42, (0.3, 0.5, 0.3), 0.65);
                }
                Portal::Burst => {
                    viewer.spawn_particles(
                        Particle::ReversePortal,
                        center,
                        36,
                        (0.25, 0.45, 0.25),
                        0.12,
                    );
                    viewer.spawn_particles(Particle::EndRod, center, 8, (0.25, 0.45, 0.25), 0.045);
                }
            }
        }
    }
}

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
    shared: &Shared,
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
        let end = if closing <= TRACK / 2 {
            tr!("time.seconds", seconds = 1)
        } else {
            "«".into()
        };
        notification(
            shared,
            player,
            notice(start)
                .add_child(accent.text(&"-".repeat(trail)))
                .add_child(notice("»  "))
                .add_child(accent.text(label))
                .add_child(notice(&format!("  {end}"))),
        );
        return;
    }
    let line = notice("◆")
        .add_child(accent.text(&format!("{}>", "-".repeat(position))))
        .add_child(notice(&"-".repeat(TRACK - 1 - position)))
        .add_child(accent.text(&format!("  {label}")))
        .add_child(notice(&format!(
            "  {}",
            tr!("time.seconds", seconds = seconds)
        )));
    notification(shared, player, line);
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

fn interrupted(shared: &Shared, player: &Player, position: usize, reason: &str, detail: &str) {
    notification(
        shared,
        player,
        Accent::Error
            .text(&format!("◆{}X", "-".repeat(position)))
            .add_child(notice(&"-".repeat(TRACK - 1 - position)))
            .add_child(Accent::Error.text(&format!("  {reason}"))),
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
        return Err(tr!("teleport.dead"));
    }
    let id = player_id(traveler);
    let origin = Location::of(traveler);
    let now = Instant::now();
    let pending = {
        let mut state = shared.lock().unwrap();
        let warmup = state.config.teleports.warmup_seconds;
        let teleports = &mut state.teleports;
        if teleports.pending.contains_key(&id) || teleports.in_flight.contains(&id) {
            return Err(tr!("teleport.pending"));
        }
        if let Some(time_left) = teleports
            .cooldowns
            .get(&id)
            .map(|until| until.saturating_duration_since(now))
            && !time_left.is_zero()
        {
            return Err(tr!(
                "teleport.cooldown",
                seconds = time_left.as_secs() + u64::from(time_left.subsec_nanos() != 0)
            ));
        }

        let frame = Frame {
            position: 0,
            seconds: warmup.into(),
            closing: 0,
        };
        let warmup_duration = Duration::from_secs(warmup.into());
        let pending = Pending {
            origin,
            destination,
            ready_at: now + warmup_duration,
            warmup: warmup_duration,
            frame,
            transition_pending: true,
        };
        if warmup != 0 {
            let (label, accent) = pending.destination.waypoint();
            let label = label.to_owned();
            teleports.pending.insert(id, pending);
            drop(state);
            traveler.send_system_message(notice(&tr!("teleport.stand_still")), false);
            waypoint(shared, traveler, &label, accent, frame);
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
            Some((tr!("teleport.death"), tr!("teleport.cancel_death")))
        } else if !origin.still_at(&traveler) {
            Some((tr!("teleport.moved"), tr!("teleport.cancel_moved")))
        } else {
            None
        };
        if let Some((reason, message)) = cancellation {
            if let Some(pending) = remove_pending(shared, &id, ready_at) {
                interrupted(shared, &traveler, pending.frame.position, &reason, &message);
            }
            continue;
        }
        let now = Instant::now();
        if now < ready_at {
            let update = {
                let mut state = shared.lock().unwrap();
                let darkness = state.config.teleports.darkness;
                let visible = state.config.teleports.particles && !state.vanished.contains_key(&id);
                let Some(current) = state.teleports.pending.get_mut(&id) else {
                    continue;
                };
                let remaining = ready_at - now;
                let frame = progress(remaining, current.warmup);
                let begin = current.transition_pending && remaining <= EFFECT_LEAD;
                if current.ready_at != ready_at || (current.frame == frame && !begin) {
                    None
                } else {
                    if begin {
                        current.transition_pending = false;
                    }
                    let preview = (begin && visible).then(|| current.destination.clone());
                    current.frame = frame;
                    let (label, accent) = current.destination.waypoint();
                    Some((
                        label.to_owned(),
                        accent,
                        frame,
                        preview,
                        remaining,
                        begin && darkness,
                    ))
                }
            };
            let Some((label, accent, frame, preview, remaining, darken)) = update else {
                continue;
            };
            waypoint(shared, &traveler, &label, accent, frame);
            if let Some(destination) = preview
                && let Ok((location, _, _)) = destination.resolve(shared, server)
            {
                let landing = location.arrival_point(server);
                particles(server, &origin, landing.as_ref(), Portal::Gathering);
            }
            if darken {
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
                    shared,
                    &traveler,
                    TRACK - 1,
                    &tr!("teleport.failed"),
                    &tr!("teleport.failure", error = error),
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
                shared,
                &traveler,
                position,
                &tr!("teleport.disconnect"),
                &tr!("teleport.cancel_disconnect"),
            );
        }
    }
}

fn remove_pending(shared: &Shared, id: &str, ready_at: Instant) -> Option<Pending> {
    shared.lock().unwrap().teleports.take_pending(id, ready_at)
}

pub async fn direct(
    shared: &Shared,
    server: &Server,
    traveler: &Player,
    host: &Player,
) -> Result<(), String> {
    let id = player_id(traveler);
    let host_id = player_id(host);
    if id == host_id {
        return Err(tr!("teleport.same_player"));
    }
    if host.get_health() <= 0.0 || server.get_player_by_uuid(host.get_id()).is_none() {
        return Err(tr!("teleport.unavailable"));
    }
    let origin = Location::of(traveler);
    let destination = Location::of(host);
    {
        let mut state = shared.lock().unwrap();
        if !state.teleports.in_flight.insert(id.clone()) {
            return Err(tr!("teleport.in_progress"));
        }
        state.teleports.pending.remove(&id);
    }
    let result = destination.teleport_exact(server, traveler).await;
    let mut state = shared.lock().unwrap();
    state.teleports.in_flight.remove(&id);
    result?;
    let hidden = state.vanished.contains_key(&host_id);
    drop(state);
    arrival(shared, server, traveler, id, origin);
    let message = if hidden {
        notice(&tr!("teleport.teleported"))
    } else {
        msg!("teleport.arrival", destination = host.get_name())
    };
    traveler.send_system_message(message, false);
    Ok(())
}

async fn finish(
    shared: &Shared,
    server: &Server,
    traveler: &Player,
    id: String,
    pending: Pending,
) -> Result<(), String> {
    let destination = pending.destination.resolve(shared, server);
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
    drop(state);
    arrival(shared, server, traveler, id, pending.origin);
    if pending.frame.seconds != 0 {
        waypoint(
            shared,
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
    traveler.send_system_message(
        match accent {
            Accent::Home => msg!("homes.arrival", destination = label),
            Accent::Warp => msg!("warps.arrival", destination = label),
            _ => msg!("teleport.arrival", destination = label),
        },
        false,
    );
    Ok(())
}

fn arrival(shared: &Shared, server: &Server, traveler: &Player, id: String, origin: Location) {
    let mut state = shared.lock().unwrap();
    let visible = state.config.teleports.particles && !state.vanished.contains_key(&id);
    let sound = state.config.teleports.sound;
    state.back.insert(id, origin.clone());
    drop(state);
    if sound {
        traveler.play_sound(
            Sound::EntityPlayerTeleport,
            SoundCategory::Players,
            0.65,
            1.0,
        );
    }
    if visible {
        particles(
            server,
            &origin,
            Some(&Location::of(traveler)),
            Portal::Burst,
        );
    }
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
