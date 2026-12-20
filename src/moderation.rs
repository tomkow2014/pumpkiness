pub mod mute;
use crate::{Shared, player_id};
use pumpkin_plugin_api::{
    Context, Player, Server,
    command::CommandSender,
    events::{AsyncPlayerPreLoginEvent, EventHandler, EventPriority, EventRef, ServerCommandEvent},
    host::{
        player::{BanIpOptions, BanPlayerOptions, BedrockKickOptions, JavaKickOptions},
        server::{self, BannedIpEntry, BannedPlayerEntry},
    },
    text::TextComponent,
    uuid,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    net::{IpAddr, SocketAddr},
};

// Pumpkin's IP records have no player identity. Only link players affected
// by a ban, never record the addresses of ordinary joins or logouts.
pub type IpLinks = BTreeMap<String, IpLink>;

#[derive(serde::Serialize, serde::Deserialize)]
pub struct IpLink {
    created: String,
    players: BTreeMap<String, String>,
}

impl IpLink {
    fn current(&self, entry: &BannedIpEntry) -> bool {
        // Pumpkin persists creation times at second precision across restarts.
        self.created == entry.created
            || (!entry.created.contains('.')
                && self
                    .created
                    .split_once('.')
                    .is_some_and(|(seconds, _)| Some(seconds) == entry.created.strip_suffix('Z')))
    }
    fn matches(&self, target: &str) -> bool {
        self.players.contains_key(target) || self.players.values().any(|name| name == target)
    }
}

fn save_links(state: &crate::State) {
    if let Err(error) = state.save_ip_links() {
        pumpkin_plugin_api::logging::log(pumpkin_plugin_api::logging::LogLevel::Error, &error);
    }
}

fn remember(shared: &Shared, entry: &BannedIpEntry, players: BTreeMap<String, String>) {
    if players.is_empty() {
        return;
    }
    let mut state = shared.lock().unwrap();
    let links = &mut state.ip_links;
    if let Some(link) = links.get_mut(&entry.ip).filter(|link| link.current(entry)) {
        if players
            .iter()
            .all(|(id, name)| link.players.get(id) == Some(name))
        {
            return;
        }
        link.players.extend(players);
    } else {
        links.insert(
            entry.ip.clone(),
            IpLink {
                created: entry.created.clone(),
                players,
            },
        );
    }
    save_links(&state);
}

// Also capture native /ban-ip disconnects. A rejected login alone is not
// evidence that the username belongs to the banned address.
pub fn on_leave(shared: &Shared, server: &Server, player: &Player) {
    if let Some(entry) = address(&player.get_ip())
        .and_then(|ip| server.get_ban_manager().get_ip_ban(&ip.to_string()))
    {
        remember(
            shared,
            &entry,
            BTreeMap::from([(player_id(player), player.get_name())]),
        );
    }
}

// Only Pumpkin decides whether a ban is active. Drop links after expiry,
// a native pardon, or a different ban on the same address.
fn active_links<T: Default>(
    shared: &Shared,
    server: &Server,
    read: impl FnOnce(&IpLinks, BTreeMap<String, BannedIpEntry>) -> T,
) -> T {
    if shared.lock().unwrap().ip_links.is_empty() {
        return T::default();
    }
    let entries: BTreeMap<_, _> = server
        .get_ban_manager()
        .list_ip_bans()
        .into_iter()
        .map(|b| (b.ip.clone(), b))
        .collect();
    let mut state = shared.lock().unwrap();
    let before = state.ip_links.len();
    state
        .ip_links
        .retain(|ip, link| entries.get(ip).is_some_and(|b| link.current(b)));
    if state.ip_links.len() != before {
        save_links(&state);
    }
    read(&state.ip_links, entries)
}

fn linked_bans(shared: &Shared, server: &Server, target: &str) -> Vec<BannedIpEntry> {
    active_links(shared, server, |links, mut entries| {
        links
            .iter()
            .filter(|(_, link)| link.matches(target))
            .filter_map(|(ip, _)| entries.remove(ip))
            .collect()
    })
}

pub fn linked_names(shared: &Shared, server: &Server) -> BTreeSet<String> {
    active_links(shared, server, |links, _| {
        links
            .values()
            .flat_map(|link| link.players.values().cloned())
            .collect()
    })
}

fn unban_ip(shared: &Shared, server: &Server, target: &str) -> Result<(), String> {
    let key = if let Ok(ip) = target.parse::<IpAddr>() {
        ip.to_string()
    } else {
        let bans = linked_bans(shared, server, target);
        match bans.as_slice() {
            [entry] => entry.ip.clone(),
            [] => return Err(tr!("moderation.ip_missing", target = target)),
            _ => return Err(tr!("moderation.ip_multiple", target = target)),
        }
    };
    let manager = server.get_ban_manager();
    if !manager.is_ip_banned(&key) || !manager.unban_ip(&key) {
        return Err(tr!("moderation.ip_missing", target = target));
    }
    let mut state = shared.lock().unwrap();
    if state.ip_links.remove(&key).is_some() {
        save_links(&state);
    }
    Ok(())
}

#[derive(Clone, Copy)]
pub enum Kind {
    Mute,
    TempMute,
    Unmute,
    Kick,
    Ban,
    TempBan,
    BanIp,
    TempBanIp,
    Unban,
    UnbanIp,
}

fn duration(input: &str) -> Option<u64> {
    let mut total = 0u64;
    let mut rest = input;
    while !rest.is_empty() {
        let end = rest.find(|c: char| !c.is_ascii_digit())?;
        let n = rest[..end].parse::<u64>().ok()?;
        let scale = match rest.as_bytes()[end].to_ascii_lowercase() {
            b's' => 1,
            b'm' => 60,
            b'h' => 3600,
            b'd' => 86400,
            b'w' => 604800,
            _ => return None,
        };
        total = total.checked_add(n.checked_mul(scale)?)?;
        rest = &rest[end + 1..];
    }
    // Bound the duration before Pumpkin adds it to the current timestamp.
    (1..=36500 * 86400).contains(&total).then_some(total)
}

fn address(s: &str) -> Option<IpAddr> {
    s.parse::<SocketAddr>()
        .map(|v| v.ip())
        .or_else(|_| s.parse())
        .ok()
}

fn word(input: &str) -> (&str, &str) {
    input
        .trim()
        .split_once(char::is_whitespace)
        .map(|(word, rest)| (word, rest.trim_start()))
        .unwrap_or((input.trim(), ""))
}

// Do not turn a partial username into a destructive action.
fn online(server: &Server, target: &str) -> Option<Player> {
    server
        .get_all_players()
        .into_iter()
        .find(|p| p.get_name() == target || player_id(p) == target)
}

fn unique<T>(mut matches: impl Iterator<Item = T>) -> Result<Option<T>, String> {
    let first = matches.next();
    if matches.next().is_some() {
        return Err(tr!("moderation.ambiguous"));
    }
    Ok(first)
}

fn find_ban(server: &Server, target: &str) -> Result<Option<BannedPlayerEntry>, String> {
    unique(
        server
            .get_ban_manager()
            .list_player_bans()
            .into_iter()
            .filter(|entry| entry.name == target || uuid::to_string(entry.uuid) == target),
    )
}

fn identity(shared: &Shared, server: &Server, target: &str) -> Result<(String, String), String> {
    if let Some(player) = online(server, target) {
        return Ok((player_id(&player), player.get_name()));
    }
    let state = shared.lock().unwrap();
    unique(
        state
            .saved
            .last_seen
            .iter()
            .filter(|(id, record)| record.name == target || *id == target)
            .map(|(id, r)| (id.clone(), r.name.clone())),
    )?
    .ok_or_else(|| tr!("moderation.unknown"))
}

fn expiry(timestamp: Option<&str>) -> String {
    let Some(time) = timestamp else {
        return tr!("moderation.permanent");
    };
    local_time(
        time,
        crate::locale::timezone().unwrap_or(jiff::tz::TimeZone::UTC),
    )
}

fn local_time(time: &str, timezone: jiff::tz::TimeZone) -> String {
    match time.parse() {
        Ok(stamp) => crate::timezone::format_timestamp(stamp, timezone),
        Err(_) => time.to_owned(),
    }
}

#[test]
fn expiries_follow_the_zone_at_the_ban_deadline() {
    let zone = jiff::tz::TimeZone::get("Europe/Warsaw").unwrap();
    assert_eq!(
        local_time("2026-03-29T00:59:59.999Z", zone.clone()),
        "2026-03-29 01:59:59 CET"
    );
    assert_eq!(
        local_time("2026-03-29T01:00:00Z", zone.clone()),
        "2026-03-29 03:00:00 CEST"
    );
    assert_eq!(
        local_time("2026-12-31T23:30:00+00:00", zone),
        "2027-01-01 00:30:00 CET"
    );
}

fn screen(ip: bool, player: &str, reason: &str, staff: &str, expires: &str) -> String {
    let key = if ip {
        "moderation.ip_screen"
    } else {
        "moderation.ban_screen"
    };
    tr!(
        key,
        player = player,
        reason = reason,
        staff = staff,
        expires = expires
    )
}

async fn disconnect(player: &Player, message: &str) {
    if let Some(java) = player.as_java() {
        java.kick(JavaKickOptions::new(crate::notice(message)))
            .await;
    } else if let Some(bedrock) = player.as_bedrock() {
        bedrock
            .kick(BedrockKickOptions {
                message: message.into(),
                ..Default::default()
            })
            .await;
    }
}

impl Kind {
    pub fn usage(self, name: &str) -> String {
        let target = match self {
            Self::BanIp | Self::TempBanIp | Self::UnbanIp => "<ip|player>",
            _ => "<player>",
        };
        let tail = match self {
            Self::Unban | Self::UnbanIp | Self::Unmute => "",
            Self::TempBan | Self::TempBanIp | Self::TempMute => " <duration> [reason]",
            _ => " [reason]",
        };
        format!("/{name} {target}{tail}")
    }

    pub async fn run(
        self,
        shared: &Shared,
        sender: &CommandSender,
        server: &Server,
        name: &str,
        args: &[&str],
    ) -> Result<(), String> {
        let usage = || tr!("general.usage", usage = tr!(&format!("syntax.{name}")));
        let (target, time, reason) = match (self, args) {
            (Self::TempBan | Self::TempMute, [target, time, reason @ ..]) => (
                *target,
                Some(*time),
                reason.first().copied().unwrap_or_default(),
            ),
            (Self::TempBanIp, [input]) => {
                let (target, rest) = word(input);
                let (time, reason) = word(rest);
                (target, Some(time), reason)
            }
            (Self::Mute, [target, reason @ ..]) => {
                (*target, None, reason.first().copied().unwrap_or_default())
            }
            (Self::TempBan | Self::TempMute, _) => return Err(usage()),
            (_, [input]) => {
                let (target, reason) = word(input);
                (target, None, reason)
            }
            _ => return Err(usage()),
        };
        if target.is_empty() || matches!(self, Self::Unban | Self::UnbanIp) && !reason.is_empty() {
            return Err(usage());
        }
        let seconds = time
            .map(|value| duration(value).ok_or_else(|| tr!("moderation.duration")))
            .transpose()?;
        if matches!(self, Self::Unmute) {
            return mute::remove(shared, server, sender, target);
        }
        if matches!(self, Self::Mute | Self::TempMute) {
            let staff = sender
                .as_player()
                .map_or_else(|| sender.get_name(), |p| p.get_name());
            return mute::apply(
                shared,
                server,
                sender,
                target,
                seconds,
                if reason.is_empty() {
                    tr!("moderation.default_reason")
                } else {
                    reason.into()
                },
                staff,
            );
        }
        let manager = server.get_ban_manager();
        if matches!(self, Self::UnbanIp) {
            unban_ip(shared, server, target)?;
            sender.send_system_message(msg!("moderation.ip_removed", target = target));
            return Ok(());
        }
        if matches!(self, Self::Unban) {
            let ban = find_ban(server, target)?;
            let lookup = ban.as_ref().map(|entry| uuid::to_string(entry.uuid));
            let ips = linked_bans(shared, server, lookup.as_deref().unwrap_or(target));
            let removed = ban.is_some_and(|entry| manager.unban_player(entry.uuid));
            if removed {
                sender.send_system_message(msg!("moderation.unbanned", target = target));
            }
            if !ips.is_empty() {
                let key = if removed {
                    "moderation.ip_remains"
                } else {
                    "moderation.ip_only"
                };
                sender.send_system_message(msg!(key, target = target));
                return Ok(());
            }
            if !removed {
                return Err(tr!("moderation.missing", target = target));
            }
            return Ok(());
        }
        let reason = if reason.is_empty() {
            tr!("moderation.default_reason")
        } else {
            reason.into()
        };
        let staff = sender
            .as_player()
            .map_or_else(|| sender.get_name(), |p| p.get_name());
        if matches!(self, Self::Kick) {
            let player = online(server, target).ok_or_else(|| tr!("moderation.offline"))?;
            disconnect(
                &player,
                &tr!(
                    "moderation.kick_screen",
                    player = player.get_name(),
                    staff = staff,
                    reason = reason
                ),
            )
            .await;
            sender.send_system_message(msg!("moderation.kicked", target = target, reason = reason));
            return Ok(());
        }
        // Pumpkin flattens reasons to console strings. Keep its record plain and
        // send a separate styled component both here and on subsequent logins.
        if matches!(self, Self::BanIp | Self::TempBanIp) {
            let ip = target
                .parse::<IpAddr>()
                .ok()
                .or_else(|| online(server, target).and_then(|p| address(&p.get_ip())))
                .ok_or_else(|| tr!("moderation.invalid_ip"))?;
            let key = ip.to_string();
            if manager.is_ip_banned(&key) {
                return Err(tr!("moderation.already"));
            }
            manager
                .ban_ip(
                    key.clone(),
                    BanIpOptions {
                        reason: Some(TextComponent::text(&reason)),
                        source: Some(staff.clone()),
                        duration_seconds: seconds,
                        kick_matching_players: false,
                        ..Default::default()
                    },
                )
                .await;
            let entry = manager
                .get_ip_ban(&key)
                .ok_or_else(|| tr!("moderation.ip_missing", target = target))?;
            let expires = expiry(entry.expires.as_deref());
            let affected: Vec<_> = server
                .get_all_players()
                .into_iter()
                .filter(|p| address(&p.get_ip()) == Some(ip))
                .collect();
            remember(
                shared,
                &entry,
                affected
                    .iter()
                    .map(|p| (player_id(p), p.get_name()))
                    .collect(),
            );
            for player in affected {
                disconnect(
                    &player,
                    &screen(true, &player.get_name(), &reason, &staff, &expires),
                )
                .await;
            }
            sender.send_system_message(msg!(
                "moderation.ip_banned",
                target = target,
                reason = reason,
                expires = expires
            ));
        } else {
            let (id, name) = identity(shared, server, target)?;
            let id = uuid::parse(&id).ok_or_else(|| tr!("moderation.unknown"))?;
            if manager.is_player_banned(id) {
                return Err(tr!("moderation.already"));
            }
            manager
                .ban_player(
                    name.clone(),
                    id,
                    BanPlayerOptions {
                        reason: Some(TextComponent::text(&reason)),
                        source: Some(staff.clone()),
                        duration_seconds: seconds,
                        kick_if_online: false,
                        ..Default::default()
                    },
                )
                .await;
            let expires = expiry(
                manager
                    .get_player_ban(id)
                    .and_then(|b| b.expires)
                    .as_deref(),
            );
            if let Some(player) = server.get_player_by_uuid(id) {
                disconnect(&player, &screen(false, &name, &reason, &staff, &expires)).await;
            }
            sender.send_system_message(msg!(
                "moderation.banned",
                target = name,
                reason = reason,
                expires = expires
            ));
        }
        Ok(())
    }
}

fn player_info(sender: &CommandSender, entry: BannedPlayerEntry) {
    sender.send_system_message(msg!(
        "moderation.player_info",
        reason = entry.reason,
        staff = entry.source,
        expires = expiry(entry.expires.as_deref())
    ));
}

// Pumpkin may have banned this player before PumpkinEss started recording logouts.
pub fn report_without_history(
    shared: &Shared,
    server: &Server,
    sender: &CommandSender,
    target: &str,
) -> Result<bool, String> {
    let identity = if let Some(entry) = find_ban(server, target)? {
        (uuid::to_string(entry.uuid), entry.name)
    } else {
        let ids: BTreeSet<_> = active_links(shared, server, |links, _| {
            links
                .values()
                .flat_map(|link| link.players.iter())
                .filter(|(id, name)| *id == target || *name == target)
                .map(|(id, name)| (id.clone(), name.clone()))
                .collect()
        });
        let Some(pair) = unique(ids.into_iter())? else {
            return Ok(false);
        };
        pair
    };
    sender.send_system_message(msg!(
        "moderation.identity",
        player = identity.1,
        uuid = identity.0
    ));
    report(shared, server, sender, &identity.0, None);
    Ok(true)
}

pub fn report(
    shared: &Shared,
    server: &Server,
    sender: &CommandSender,
    id: &str,
    player: Option<&Player>,
) {
    let manager = server.get_ban_manager();
    if let Some(info) = mute::message(shared, id, "mute.info") {
        sender.send_system_message(crate::notice(&info));
    }
    let ban = uuid::parse(id).and_then(|id| manager.get_player_ban(id));
    let mut ips = linked_bans(shared, server, id);
    if let Some(b) = player
        .and_then(|p| address(&p.get_ip()))
        .and_then(|ip| manager.get_ip_ban(&ip.to_string()))
        && !ips.iter().any(|entry| entry.ip == b.ip)
    {
        ips.push(b);
    }
    if let Some(b) = ban {
        player_info(sender, b);
    } else if ips.is_empty() {
        sender.send_system_message(msg!("moderation.clear"));
    }
    for b in ips {
        sender.send_system_message(msg!(
            "moderation.ip_info",
            reason = b.reason,
            staff = b.source,
            expires = expiry(b.expires.as_deref())
        ));
    }
}

struct Moderation;
pub fn register(context: &Context) {
    context.register_event_handler::<AsyncPlayerPreLoginEvent, _>(
        Moderation,
        EventPriority::High,
        true,
    );
    context.register_event_handler::<ServerCommandEvent, _>(Moderation, EventPriority::High, true);
}

impl EventHandler<AsyncPlayerPreLoginEvent> for Moderation {
    async fn handle(&self, server: Server, handle: EventRef<'_, AsyncPlayerPreLoginEvent>) {
        let Ok(mut event) = handle.get() else { return };
        if event.cancelled {
            return;
        }
        let manager = server.get_ban_manager();
        let message = if let Some(b) =
            uuid::parse(&event.player_uuid).and_then(|id| manager.get_player_ban(id))
        {
            screen(
                false,
                &event.player_name,
                &b.reason,
                &b.source,
                &expiry(b.expires.as_deref()),
            )
        } else if let Some(b) =
            address(&event.ip_address).and_then(|ip| manager.get_ip_ban(&ip.to_string()))
        {
            screen(
                true,
                &event.player_name,
                &b.reason,
                &b.source,
                &expiry(b.expires.as_deref()),
            )
        } else {
            return;
        };
        event.kick_message = crate::notice(&message);
        event.cancelled = true;
        let _ = handle.set(event);
    }
}

pub fn route(input: &str) -> Option<String> {
    let (cmd, args) = word(input);
    if !matches!(cmd, "ban" | "kick") || args.starts_with('@') {
        return None;
    }
    Some(format!("e{}", input.trim()))
}

impl EventHandler<ServerCommandEvent> for Moderation {
    async fn handle(&self, server: Server, handle: EventRef<'_, ServerCommandEvent>) {
        let Ok(mut event) = handle.get() else { return };
        if event.cancelled {
            return;
        }
        let Some(command) = route(&event.command) else {
            return;
        };
        // The console dispatcher checks cancellation but ignores edited text.
        event.cancelled = true;
        if handle.set(event).is_ok() {
            server
                .execute_command(command, server::CommandSender::Console)
                .await;
        }
    }
}

#[test]
fn moderation_inputs() {
    assert_eq!(duration("1w2d3h4m5s"), Some(788645));
    for bad in [
        "",
        "0s",
        "1",
        "-5m",
        "1.5h",
        "4m7",
        "2y",
        "99💡",
        "18446744073709551615w",
        "36501d",
    ] {
        assert_eq!(duration(bad), None);
    }
    assert_eq!(address("[::1]:25565"), Some("::1".parse().unwrap()));
    assert_eq!(
        address("192.0.2.1:1234"),
        Some("192.0.2.1".parse().unwrap())
    );
    assert_eq!(
        route("ban Alex spam again").as_deref(),
        Some("eban Alex spam again")
    );
    assert!(route("kick @a").is_none());
    assert!(route("ban-ip 192.0.2.1").is_none());
}

#[test]
fn link_matches_only_original_ban_and_exact_players() {
    let link = IpLink {
        created: "2026-12-20T19:03:25.123Z".into(),
        players: BTreeMap::from([("id1".into(), "Luca".into()), ("id2".into(), "Alex".into())]),
    };
    assert!(link.matches("Luca") && link.matches("id2"));
    assert!(!link.matches("Lu"));
    let mut entry = BannedIpEntry {
        ip: "192.0.2.1".into(),
        created: link.created.clone(),
        source: "Server".into(),
        reason: "test".into(),
        expires: None,
    };
    assert!(link.current(&entry));
    entry.created = "2026-12-20T19:03:25Z".into();
    assert!(link.current(&entry));
    entry.created = "2026-12-20T19:03:26Z".into();
    assert!(!link.current(&entry));
    entry.created = "2026-12-20T19:03:25.999Z".into();
    assert!(!link.current(&entry));
}
