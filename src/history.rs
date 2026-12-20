use std::time::{Instant, SystemTime, UNIX_EPOCH};

use pumpkin_plugin_api::{Player, Server, command::CommandSender};

use crate::{Shared, commands::visible_match, extras::Extra, player_id, state::LastSeen};

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

pub fn join(shared: &Shared, player: &Player) -> bool {
    let id = player_id(player);
    let mut state = shared.lock().unwrap();
    // Every join creates a persistent account, even before the first logout.
    let first = !state.saved.accounts.contains_key(&id) && !state.saved.last_seen.contains_key(&id);
    let previous = state.sessions.insert(id, Instant::now());
    first && previous.is_none()
}

fn mode(player: &Player) -> &'static str {
    use pumpkin_plugin_api::common::GameMode;
    match player.get_gamemode() {
        GameMode::Survival => "Survival",
        GameMode::Creative => "Creative",
        GameMode::Adventure => "Adventure",
        GameMode::Spectator => "Spectator",
    }
}

fn location(player: &Player) -> String {
    let (x, y, z) = player.get_position();
    format!(
        "{} ({:.0}, {:.0}, {:.0})",
        player.get_world().get_dimension(),
        x.floor(),
        y.floor(),
        z.floor()
    )
}

fn total(previous: Option<&LastSeen>, session: u64) -> u64 {
    previous
        .and_then(|record| record.playtime_seconds)
        .unwrap_or_default()
        .saturating_add(session)
}

pub fn logout(shared: &Shared, player: &Player) {
    let id = player_id(player);
    let Some(start) = shared.lock().unwrap().sessions.remove(&id) else {
        return;
    };
    let seconds = start.elapsed().as_secs();
    let mut record = LastSeen {
        name: player.get_name(),
        logout: now(),
        playtime_seconds: None,
        location: Some(location(player)),
        mode: Some(mode(player).into()),
    };
    let result = shared.lock().unwrap().update(|saved| {
        record.playtime_seconds = Some(total(saved.last_seen.get(&id), seconds));
        saved.last_seen.insert(id, record);
        Ok(())
    });
    if let Err(error) = result {
        pumpkin_plugin_api::logging::log(pumpkin_plugin_api::logging::LogLevel::Error, &error);
    }
}

fn duration(seconds: u64) -> String {
    match seconds {
        0..60 => tr!("time.seconds", seconds = seconds),
        60..3600 => tr!(
            "time.minutes",
            minutes = seconds / 60,
            seconds = seconds % 60
        ),
        3600..86400 => tr!(
            "time.hours",
            hours = seconds / 3600,
            minutes = seconds / 60 % 60
        ),
        _ => tr!(
            "time.days",
            days = seconds / 86400,
            hours = seconds / 3600 % 24,
            minutes = seconds / 60 % 60
        ),
    }
}

fn last_seen(logout: u64, current: u64, zone: Option<jiff::tz::TimeZone>) -> String {
    let ago = tr!("time.ago", time = duration(current.saturating_sub(logout)));
    let Some(zone) = zone else { return ago };
    let Some(stamp) = i64::try_from(logout)
        .ok()
        .and_then(|s| jiff::Timestamp::from_second(s).ok())
    else {
        return ago;
    };
    tr!(
        "history.last_seen_time",
        ago = ago,
        timestamp = crate::timezone::format_timestamp(stamp, zone)
    )
}

#[test]
fn logout_uses_configured_zone_only() {
    assert_eq!(last_seen(0, 65, None), "1m 5s ago");
    assert_eq!(
        last_seen(0, 65, crate::timezone::fixed("UTC-3:30")),
        "1m 5s ago (1969-12-31 20:30:00 UTC-3:30)"
    );
    let summer = "2026-07-01T12:00:00Z"
        .parse::<jiff::Timestamp>()
        .unwrap()
        .as_second() as u64;
    assert_eq!(
        last_seen(
            summer,
            summer + 65,
            Some(jiff::tz::TimeZone::get("Europe/Warsaw").unwrap())
        ),
        "1m 5s ago (2026-07-01 14:00:00 CEST)"
    );
}

fn offline(command: Extra, sender: &CommandSender, id: &str, record: LastSeen) {
    let ago = last_seen(record.logout, now(), crate::locale::timezone());
    let playtime = record
        .playtime_seconds
        .map(duration)
        .unwrap_or_else(|| tr!("history.unknown"));
    let message = match command {
        Extra::Seen => msg!("history.seen_offline", player = record.name, ago = ago),
        Extra::Playtime => msg!(
            "history.playtime_offline",
            player = record.name,
            playtime = playtime
        ),
        _ => msg!(
            "history.whois_offline",
            player = record.name,
            uuid = id,
            ago = ago,
            playtime = playtime,
            location = record.location.unwrap_or_else(|| tr!("history.unknown")),
            mode = record
                .mode
                .map(|m| crate::locale::mode(&m))
                .unwrap_or_else(|| tr!("history.unknown"))
        ),
    };
    sender.send_system_message(message);
}

pub fn report(
    command: Extra,
    shared: &Shared,
    sender: &CommandSender,
    server: &Server,
    arg: Option<&str>,
) -> Result<(), String> {
    let whois = matches!(command, Extra::Whois);
    let player = if let Some(name) = arg {
        let exact = server.get_player_by_name(name).filter(|p| {
            let id = player_id(p);
            whois || !shared.lock().unwrap().vanished.contains_key(&id)
        });
        if let Some(player) = exact {
            player
        } else {
            // Exact offline names take priority over partial online matches.
            let last = shared
                .lock()
                .unwrap()
                .saved
                .last_seen
                .iter()
                .filter(|(_, record)| record.name.eq_ignore_ascii_case(name))
                .max_by_key(|(_, record)| record.logout)
                .map(|(id, record)| (id.clone(), record.clone()));
            if let Some((id, record)) = last {
                offline(command, sender, &id, record);
                if whois {
                    crate::moderation::report(shared, server, sender, &id, None);
                }
                return Ok(());
            }
            if whois && crate::moderation::report_without_history(shared, server, sender, name)? {
                return Ok(());
            }
            visible_match(shared, server, name)?.ok_or_else(|| tr!("history.not_found"))?
        }
    } else {
        sender
            .as_player()
            .ok_or_else(|| tr!("general.console_target"))?
    };
    let name = player.get_name();
    let id = player_id(&player);
    let (session, playtime, hidden) = {
        let state = shared.lock().unwrap();
        let seconds = state
            .sessions
            .get(&id)
            .map_or(0, |start| start.elapsed().as_secs());
        (
            duration(seconds),
            duration(total(state.saved.last_seen.get(&id), seconds)),
            state.vanished.contains_key(&id),
        )
    };
    let message = match command {
        Extra::Seen => msg!("history.seen_online", player = name, session = session),
        Extra::Playtime => msg!(
            "history.playtime_online",
            player = name,
            playtime = playtime,
            session = session
        ),
        _ => msg!(
            "history.whois_online",
            player = name,
            uuid = id,
            playtime = playtime,
            session = session,
            location = location(&player),
            mode = crate::locale::mode(mode(&player)),
            health = format!("{:.1}/{}", player.get_health(), player.get_max_health()),
            food = player.get_food_level(),
            ping = player.get_ping(),
            vanish = crate::extras::status(hidden)
        ),
    };
    sender.send_system_message(message);
    if whois {
        crate::moderation::report(shared, server, sender, &id, Some(&player));
    }
    Ok(())
}

#[test]
fn old_records_and_repeated_sessions() {
    let mut record: LastSeen = serde_json::from_str(r#"{"name":"Alex","logout":123}"#).unwrap();
    assert_eq!(record.playtime_seconds, None);
    assert_eq!(total(Some(&record), 65), 65);
    record.playtime_seconds = Some(65);
    assert_eq!(duration(total(Some(&record), 58)), "2m 3s");
    assert_eq!(duration(90060), "1d 1h 1m");
}
