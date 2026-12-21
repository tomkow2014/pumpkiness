use std::collections::BTreeMap;

use super::{Action, Action::*, Definition, Economy, Extra::*, definitions};
use crate::{Accent, Shared, notice, player_id};
use pumpkin_plugin_api::{Server, command::CommandSender};

fn recent_ticks(mut nanos: Vec<i64>, target: f32) -> Option<String> {
    // Pumpkin's rolling buffer starts with empty slots.
    nanos.retain(|&time| time > 0);
    if nanos.is_empty() || target <= 0.0 {
        return None;
    }
    nanos.sort_unstable();
    let count = nanos.len();
    let p95 = nanos[(95 * count).div_ceil(100) - 1] as f64 / 1e6;
    let peak = nanos[count - 1] as f64 / 1e6;
    let budget = 1e9 / f64::from(target);
    let slow = count - nanos.partition_point(|&time| time as f64 <= budget);
    Some(tr!(
        "performance.tick_times",
        p95 = format!("{p95:.1}"),
        peak = format!("{peak:.1}"),
        slow = slow,
        count = count,
        budget = format!("{:.1}", budget / 1e6)
    ))
}

pub(super) fn performance(sender: &CommandSender, server: &Server) {
    let tick = server.get_tick_info();
    let tps = if tick.is_frozen && !tick.is_stepping && !tick.is_sprinting {
        tr!("performance.frozen")
    } else {
        let rate = server.get_tps();
        let effective = if tick.is_sprinting {
            rate
        } else {
            rate.min(f64::from(tick.tick_rate))
        };
        format!("{effective:.2} / {}", tick.tick_rate)
    };
    let info = server.get_sys_info();
    let ram = match (info.used_memory, info.total_memory) {
        (Some(used), Some(total)) if total > 0 => {
            const GIB: f64 = (1 << 30) as f64;
            tr!(
                "performance.memory",
                available = format!("{:.2}", total.saturating_sub(used) as f64 / GIB),
                percent = format!("{:.1}", 100.0 * used as f64 / total as f64)
            )
        }
        _ => tr!("performance.unavailable"),
    };
    sender.send_system_message(msg!(
        "performance.summary",
        tps = tps,
        mspt = format!("{:.2}", tick.average_tick_time),
        online = server.get_player_count(),
        max = server.get_max_players()
    ));
    if let Some(summary) = recent_ticks(tick.tick_times_nanos, tick.tick_rate) {
        sender.send_system_message(msg!("performance.recent", summary = summary));
    }
    for world in server.get_all_worlds() {
        let dimension = world.get_dimension();
        let label = dimension.strip_prefix("minecraft:").unwrap_or(&dimension);
        let chunks = world.get_loaded_chunk_count();
        let entities = world.get_entities().len();
        sender.send_system_message(msg!(
            "performance.world",
            world = label,
            chunks = chunks,
            entities = entities
        ));
    }
    sender.send_system_message(msg!("performance.ram", ram = ram));
}

#[test]
fn recent_ticks_ignore_empty_slots_and_use_the_configured_rate() {
    assert_eq!(recent_ticks(vec![0; 100], 20.0), None);
    let mut times = vec![100_000_000; 19];
    times.extend([0, 125_000_000]);
    assert_eq!(
        recent_ticks(times, 10.0).unwrap(),
        "p95 100.0 ms · max 125.0 ms · 1/20 over 100.0 ms"
    );
}

fn category(action: Action) -> &'static str {
    match action {
        SetHome | Home | Homes | DelHome | SetWarp | Warp | DelWarp | SetSpawn | Spawn | Back
        | Top | Tp | TpHere | TpAll => "travel",
        Tpa | TpaHere | TpaAll | Accept | Deny | Cancel => "requests",
        Money(_) => "economy",
        Msg | Reply | Ignore | Utility(Afk | Seen | Playtime) => "chat",
        Help | Pess | Timezone | List | Gc | Ping | Motd | Rules => "info",
        Moderate(_)
        | Utility(
            InvSee | God | Vanish | Join | Leave | VChat | VInteract | VChest | SocialSpy | Whois
            | Near,
        ) => "moderation",
        Gm | Mode(_) | Native(_) | Utility(Mob) => "world",
        Heal | Feed | Fly | Utility(Book | EditSign | Hat | Item | EnderChest) => "tools",
    }
}

pub(super) fn usage(action: Action, name: &str, arguments: &[&str], optional: bool) -> String {
    match action {
        Moderate(kind) => kind.usage(name),
        Timezone => "/timezone [HH:MM|UTC±offset]".into(),
        Pess => "/pess help [category] [page]".into(),
        Tp => "/tp [player] <destination>".into(),
        Money(Economy::Eco) => "/eco <give|take|set> <player> <amount>".into(),
        Gm => "/gm <s|c|a|sp> [player]".into(),
        Utility(Item) => "/item <item> [amount]".into(),
        Utility(Mob) => "/mob <mob> [amount]".into(),
        Utility(God | Vanish) => format!("/{name} [player] [on|off]"),
        Utility(Hat) => "/hat [remove]".into(),
        Utility(SocialSpy | VChat | VInteract | VChest) => format!("/{name} [on|off]"),
        Utility(EditSign) => "/editsign [front|back]".into(),
        _ if arguments.is_empty() => format!("/{name}"),
        _ if optional => format!("/{name} [{}]", arguments.join("] [")),
        _ => format!("/{name} <{}>", arguments.join("> <")),
    }
}

pub(super) async fn available(
    sender: &CommandSender,
    selected: Option<&str>,
) -> BTreeMap<&'static str, Vec<Definition>> {
    let mut visible = BTreeMap::<_, Vec<_>>::new();
    for &command @ (action, name, ..) in definitions() {
        // /pess help and /ehelp share one directory entry.
        if matches!(action, Pess) {
            continue;
        }
        let key = category(action);
        if selected.map_or_else(
            || visible.contains_key(key),
            |s| !s.eq_ignore_ascii_case(key),
        ) {
            continue;
        }
        if !sender
            .has_permission(format!(
                "pumpkiness:command.{}",
                action.permission_name(name)
            ))
            .await
        {
            continue;
        }
        let native = match action {
            Gm | Mode(_) => Some("gamemode"),
            Tp | TpHere | TpAll => Some("teleport"),
            Native(cmd) => cmd.split_whitespace().next(),
            Utility(Item) => Some("give"),
            Utility(Mob) => Some("summon"),
            _ => None,
        };
        if let Some(node) = native
            && !sender
                .has_permission(format!("minecraft:command.{node}"))
                .await
        {
            continue;
        }
        visible.entry(key).or_default().push(command);
    }
    visible
}

pub(super) async fn help(sender: &CommandSender, args: &[&str]) -> Result<(), String> {
    let has_pess = sender
        .has_permission("pumpkiness:command.pess".into())
        .await;
    let prefix = if has_pess { "/pess help" } else { "/ehelp" };
    let groups = available(sender, args.first().copied()).await;
    if args.is_empty() {
        let mut index = Accent::Utility
            .text("PumpkinEss")
            .add_child(notice(&tr!("directory.index", prefix = prefix)));
        for (i, key) in groups.keys().enumerate() {
            if i > 0 {
                index = index.add_child(notice(" · "));
            }
            index = index.add_child(
                Accent::Home
                    .text(&tr!(&format!("categories.{key}")))
                    .click_run_command(&format!("{prefix} {key}")),
            );
        }
        if has_pess {
            index = index
                .add_child(
                    Accent::Utility
                        .text("\n/pess version")
                        .click_run_command("/pess version"),
                )
                .add_child(msg!("directory.version"));
        }
        if has_pess && sender.has_permission(super::RELOAD.into()).await {
            index = index
                .add_child(
                    Accent::Utility
                        .text("\n/pess reload")
                        .click_suggest_command("/pess reload"),
                )
                .add_child(msg!("directory.reload"));
        }
        sender.send_system_message(index);
        return Ok(());
    }
    let (key, mut commands) = groups
        .into_iter()
        .next()
        .ok_or_else(|| tr!("directory.unknown", prefix = prefix))?;
    commands.sort_by_key(|c| c.1);
    const SIZE: usize = 6;
    let pages = commands.len().div_ceil(SIZE);
    let page = args
        .get(1)
        .unwrap_or(&"1")
        .parse::<usize>()
        .ok()
        .filter(|p| (1..=pages).contains(p))
        .ok_or_else(|| tr!("directory.page", prefix = prefix, key = key, pages = pages))?;
    let mut header = Accent::Utility
        .text("PumpkinEss")
        .click_run_command(prefix)
        .add_child(notice(&format!(
            " · {} · {page}/{pages}",
            tr!(&format!("categories.{key}"))
        )));
    for (label, target) in [
        (tr!("directory.prev"), page - 1),
        (tr!("directory.next"), page + 1),
    ] {
        if (1..=pages).contains(&target) {
            header = header.add_child(
                Accent::Home
                    .text(&label)
                    .click_run_command(&format!("{prefix} {key} {target}")),
            );
        }
    }
    sender.send_system_message(header);
    for (action, name, _, arguments, _, _) in
        commands.into_iter().skip((page - 1) * SIZE).take(SIZE)
    {
        let description = tr!(&format!("help.{name}"));
        let syntax = tr!(&format!("syntax.{name}"));
        let suggestion = if arguments.is_empty() {
            format!("/{name}")
        } else {
            format!("/{name} ")
        };
        sender.send_system_message(
            action
                .accent()
                .text(&syntax)
                .click_suggest_command(&suggestion)
                .add_child(notice(&format!(" — {description}"))),
        );
    }
    Ok(())
}

pub(super) fn players(shared: &Shared, sender: &CommandSender, server: &Server) {
    let online: Vec<_> = server
        .get_all_players()
        .into_iter()
        .map(|p| (player_id(&p), p.get_name()))
        .collect();
    let mut players = {
        let state = shared.lock().unwrap();
        online
            .into_iter()
            .filter(|(id, _)| !state.vanished.contains_key(id))
            .map(|(id, name)| (name, state.activity.get(&id).is_some_and(|a| a.away)))
            .collect::<Vec<_>>()
    };
    players.sort_by_cached_key(|(name, _)| name.to_ascii_lowercase());
    sender.send_system_message(msg!("directory.online", count = players.len()));
    for row in players.chunks(5) {
        let mut line = notice("");
        for (i, (name, away)) in row.iter().enumerate() {
            if i > 0 {
                line = line.add_child(notice(" · "));
            }
            line = line.add_child(
                Accent::Teleport
                    .text(name)
                    .click_suggest_command(&format!("/emsg {name} ")),
            );
            if *away {
                line = line.add_child(Accent::Utility.text(&tr!("directory.afk")));
            }
        }
        sender.send_system_message(line);
    }
}
