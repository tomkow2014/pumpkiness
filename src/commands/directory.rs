use std::collections::BTreeMap;

use super::{Action, Action::*, Definition, Economy, Extra::*, definitions};
use crate::{Accent, Shared, notice, player_id};
use pumpkin_plugin_api::{Server, command::CommandSender};

fn category(action: Action) -> &'static str {
    match action {
        SetHome | Home | Homes | DelHome | SetWarp | Warp | DelWarp | SetSpawn | Spawn | Back
        | Top | Tp | TpHere | TpAll => "travel",
        Tpa | TpaHere | TpaAll | Accept | Deny | Cancel => "requests",
        Money(_) => "economy",
        Msg | Reply | Ignore | Utility(Afk | Seen) => "chat",
        Help | List | Ping | Motd | Rules => "info",
        Utility(InvSee | God | Vanish | VChat | VInteract | VChest | SocialSpy | Whois | Near) => {
            "moderation"
        }
        Gm | Mode(_) | Native(_) | Utility(Mob) => "world",
        Heal | Feed | Fly | Utility(Book | EditSign | Hat | Item | EnderChest) => "tools",
    }
}

pub(super) fn usage(action: Action, name: &str, arguments: &[&str], optional: bool) -> String {
    match action {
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
    let groups = available(sender, args.first().copied()).await;
    if args.is_empty() {
        let mut index = Accent::Utility
            .text("PumpkinEss")
            .add_child(notice(" · /ehelp <category>\n"));
        for (i, key) in groups.keys().enumerate() {
            if i > 0 {
                index = index.add_child(notice(" · "));
            }
            index = index.add_child(
                Accent::Home
                    .text(key)
                    .click_run_command(&format!("/ehelp {key}")),
            );
        }
        sender.send_system_message(index);
        return Ok(());
    }
    let (key, mut commands) = groups
        .into_iter()
        .next()
        .ok_or("Unknown category. Use /ehelp to see available categories.")?;
    commands.sort_by_key(|c| c.1);
    const SIZE: usize = 6;
    let pages = commands.len().div_ceil(SIZE);
    let page = args
        .get(1)
        .unwrap_or(&"1")
        .parse::<usize>()
        .ok()
        .filter(|p| (1..=pages).contains(p))
        .ok_or_else(|| format!("Use /ehelp {key} with a page from 1 to {pages}."))?;
    let mut header = Accent::Utility
        .text("PumpkinEss")
        .click_run_command("/ehelp")
        .add_child(notice(&format!(" · {key} · {page}/{pages}")));
    for (label, target) in [("  ‹ Prev", page - 1), ("  Next ›", page + 1)] {
        if (1..=pages).contains(&target) {
            header = header.add_child(
                Accent::Home
                    .text(label)
                    .click_run_command(&format!("/ehelp {key} {target}")),
            );
        }
    }
    sender.send_system_message(header);
    for (action, name, description, arguments, optional, _) in
        commands.into_iter().skip((page - 1) * SIZE).take(SIZE)
    {
        let syntax = usage(action, name, arguments, optional);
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
    sender.send_system_message(
        Accent::Utility.labeled("Players online: ", &players.len().to_string()),
    );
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
                line = line.add_child(Accent::Utility.text(" [AFK]"));
            }
        }
        sender.send_system_message(line);
    }
}
