use pumpkin_plugin_api::{Player, Server, command::CommandSender};
use serde::{Deserialize, Serialize};

use crate::{
    Accent::Economy as MONEY,
    Shared,
    commands::{online, visible},
    notice, player_id,
    state::Saved,
};

#[derive(Clone, Deserialize, Serialize)]
pub struct Account {
    name: String,
    cents: u64,
}

#[derive(Clone, Copy)]
pub enum Economy {
    Balance,
    Pay,
    Eco,
    Top,
}

fn money(cents: u64) -> String {
    format!("${}.{:02}", cents / 100, cents % 100)
}

fn amount(input: &str) -> Result<u64, String> {
    let invalid = "Enter an amount like 10 or 2.50.";
    let (whole, fraction) = input.split_once('.').unwrap_or((input, "00"));
    if whole.is_empty()
        || !whole.bytes().all(|b| b.is_ascii_digit())
        || !(1..=2).contains(&fraction.len())
        || !fraction.bytes().all(|b| b.is_ascii_digit())
    {
        return Err(invalid.into());
    }
    let cents = fraction.parse::<u64>().unwrap() * if fraction.len() == 1 { 10 } else { 1 };
    whole
        .parse::<u64>()
        .ok()
        .and_then(|n| n.checked_mul(100))
        .and_then(|n| n.checked_add(cents))
        .ok_or_else(|| "That amount is too large.".into())
}

pub fn balance(shared: &Shared, player: &Player) -> Result<u64, String> {
    let id = player_id(player);
    let name = player.get_name();
    let mut state = shared.lock().unwrap();
    if let Some(account) = state.saved.accounts.get(&id)
        && account.name == name
    {
        return Ok(account.cents);
    }
    let cents = state.config.economy.starting_balance * 100;
    state.update(|saved| {
        let account = saved.accounts.entry(id).or_insert_with(|| Account {
            name: name.clone(),
            cents,
        });
        account.name = name;
        Ok(account.cents)
    })
}

const FULL: &str = "That would exceed the maximum balance.";

fn transfer(saved: &mut Saved, from: &str, to: &str, cents: u64) -> Result<u64, String> {
    if from == to {
        return Err("You cannot pay yourself.".into());
    }
    if cents == 0 {
        return Err("The minimum payment is $0.01.".into());
    }
    let sender = saved
        .accounts
        .get(from)
        .ok_or("Sender account unavailable.")?;
    let remaining = sender.cents.checked_sub(cents).ok_or_else(|| {
        format!(
            "Insufficient funds. Your balance is {}.",
            money(sender.cents)
        )
    })?;
    let recipient = saved
        .accounts
        .get_mut(to)
        .ok_or("Recipient account unavailable.")?;
    recipient.cents = recipient.cents.checked_add(cents).ok_or(FULL)?;
    saved.accounts.get_mut(from).unwrap().cents = remaining;
    Ok(remaining)
}

impl Economy {
    pub fn run(
        self,
        shared: &Shared,
        sender: &CommandSender,
        server: &Server,
        args: &[&str],
    ) -> Result<(), String> {
        match self {
            Self::Balance => {
                let (player, owner) = if let Some(name) = args.first() {
                    let player = visible(shared, server, name)?;
                    let owner = format!("{}'s", player.get_name());
                    (player, owner)
                } else {
                    (
                        sender
                            .as_player()
                            .ok_or("Use /bal <player> from the console.")?,
                        "Your".into(),
                    )
                };
                let value = balance(shared, &player)?;
                sender.send_system_message(
                    MONEY.labeled(&format!("{owner} balance: "), &money(value)),
                );
            }
            Self::Top => {
                let state = shared.lock().unwrap();
                let mut accounts: Vec<_> = state.saved.accounts.values().collect();
                accounts.sort_by_key(|a| std::cmp::Reverse(a.cents));
                let mut lines = Vec::new();
                for (i, account) in accounts.iter().take(10).enumerate() {
                    lines.push((
                        format!("\n{}. {}: ", i + 1, account.name),
                        money(account.cents),
                    ));
                }
                drop(state);
                if lines.is_empty() {
                    return Err("No balances to show yet.".into());
                }
                let mut message = notice("Top balances");
                for (label, value) in lines {
                    message = message.add_child(MONEY.labeled(&label, &value));
                }
                sender.send_system_message(message);
            }
            Self::Pay => {
                let player = sender
                    .as_player()
                    .ok_or("Use /eco give <player> <amount> from the console.")?;
                let cents = amount(args[1])?;
                let target = visible(shared, server, args[0])?;
                balance(shared, &player)?;
                balance(shared, &target)?;
                let (from, to) = (player_id(&player), player_id(&target));
                let remaining = shared
                    .lock()
                    .unwrap()
                    .update(|saved| transfer(saved, &from, &to, cents))?;
                let value = money(cents);
                sender.send_system_message(MONEY.labeled("Paid ", &value).add_child(
                    MONEY.labeled(
                        &format!(" to {}. Balance: ", target.get_name()),
                        &money(remaining),
                    ),
                ));
                target.send_system_message(
                    MONEY.sentence(&format!("{} paid you ", player.get_name()), &value),
                    false,
                );
            }
            Self::Eco => {
                let op = args[0].to_ascii_lowercase();
                if !matches!(op.as_str(), "give" | "take" | "set") {
                    return Err("Use /eco <give|take|set> <player> <amount>.".into());
                }
                let cents = amount(args[2])?;
                if cents == 0 && op != "set" {
                    return Err("Enter at least $0.01, or use /eco set <player> 0.".into());
                }
                let target = online(shared, server, args[1])?;
                balance(shared, &target)?;
                let id = player_id(&target);
                let new = shared.lock().unwrap().update(|saved| {
                    let account = saved.accounts.get_mut(&id).ok_or("Account unavailable.")?;
                    account.cents = match op.as_str() {
                        "give" => account.cents.checked_add(cents).ok_or(FULL)?,
                        "take" => account
                            .cents
                            .checked_sub(cents)
                            .ok_or("That player has insufficient funds.")?,
                        "set" => cents,
                        _ => unreachable!(),
                    };
                    Ok(money(account.cents))
                })?;
                sender.send_system_message(
                    MONEY.sentence(&format!("{}'s balance is now ", target.get_name()), &new),
                );
                if sender.as_player().is_none_or(|p| player_id(&p) != id) {
                    target.send_system_message(
                        MONEY.sentence("An administrator updated your balance to ", &new),
                        false,
                    );
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::State;

    #[test]
    fn amounts_are_exact_and_bounded() {
        for (input, cents) in [
            ("0.01", 1),
            ("2.5", 250),
            ("10", 1000),
            ("184467440737095516.15", u64::MAX),
        ] {
            assert_eq!(amount(input).unwrap(), cents);
            assert_eq!(amount(&money(cents)[1..]).unwrap(), cents);
        }
        for input in [
            "",
            "-1",
            "+2",
            "2.",
            ".3",
            "1.234",
            "2..1",
            "1e9",
            "NaN",
            "184467440737095516.16",
        ] {
            assert!(amount(input).is_err(), "{input}");
        }
    }

    #[test]
    fn payments_persist_together_and_failed_writes_roll_back() {
        use std::fs;
        let dir = std::env::temp_dir().join(format!("pumpkiness-ledger-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let mut state = State::load(&dir).unwrap();
        assert_eq!(state.config.economy.starting_balance, 100);
        for (name, cents) in [("a", 100), ("b", 50), ("full", u64::MAX)] {
            state.saved.accounts.insert(
                name.into(),
                Account {
                    name: name.into(),
                    cents,
                },
            );
        }
        for (to, cents) in [("a", 10), ("b", 0), ("b", 101), ("full", 1)] {
            assert!(state.update(|s| transfer(s, "a", to, cents)).is_err());
        }
        assert_eq!(state.update(|s| transfer(s, "a", "b", 99)).unwrap(), 1);
        fs::create_dir(dir.join("locations-and-players.tmp")).unwrap();
        assert!(state.update(|s| transfer(s, "b", "a", 100)).is_err());
        assert_eq!(state.saved.accounts["a"].cents, 1);
        assert_eq!(state.saved.accounts["b"].cents, 149);
        fs::remove_dir(dir.join("locations-and-players.tmp")).unwrap();
        let reloaded = State::load(&dir).unwrap();
        assert_eq!(reloaded.saved.accounts["a"].cents, 1);
        assert_eq!(reloaded.saved.accounts["b"].cents, 149);
        fs::remove_dir_all(dir).unwrap();
    }
}
