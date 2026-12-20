use pumpkin_plugin_api::{Player, Server, command::CommandSender};
use serde::{Deserialize, Serialize};

use crate::{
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
    let invalid = || tr!("economy.invalid_amount");
    let (whole, fraction) = input.split_once('.').unwrap_or((input, "00"));
    if whole.is_empty()
        || !whole.bytes().all(|b| b.is_ascii_digit())
        || !(1..=2).contains(&fraction.len())
        || !fraction.bytes().all(|b| b.is_ascii_digit())
    {
        return Err(invalid());
    }
    let cents = fraction.parse::<u64>().unwrap() * if fraction.len() == 1 { 10 } else { 1 };
    whole
        .parse::<u64>()
        .ok()
        .and_then(|n| n.checked_mul(100))
        .and_then(|n| n.checked_add(cents))
        .ok_or_else(|| tr!("economy.amount_too_large"))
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

fn transfer(saved: &mut Saved, from: &str, to: &str, cents: u64) -> Result<u64, String> {
    if from == to {
        return Err(tr!("economy.pay_self"));
    }
    if cents == 0 {
        return Err(tr!("economy.minimum"));
    }
    let sender = saved
        .accounts
        .get(from)
        .ok_or_else(|| tr!("economy.sender_missing"))?;
    let remaining = sender
        .cents
        .checked_sub(cents)
        .ok_or_else(|| tr!("economy.insufficient", balance = money(sender.cents)))?;
    let recipient = saved
        .accounts
        .get_mut(to)
        .ok_or_else(|| tr!("economy.recipient_missing"))?;
    recipient.cents = recipient
        .cents
        .checked_add(cents)
        .ok_or_else(|| tr!("economy.maximum"))?;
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
                let player = if let Some(name) = args.first() {
                    visible(shared, server, name)?
                } else {
                    sender
                        .as_player()
                        .ok_or_else(|| tr!("economy.balance_console"))?
                };
                let value = money(balance(shared, &player)?);
                sender.send_system_message(if args.is_empty() {
                    msg!("economy.balance", balance = value)
                } else {
                    msg!(
                        "economy.balance_other",
                        player = player.get_name(),
                        balance = value
                    )
                });
            }
            Self::Top => {
                let state = shared.lock().unwrap();
                let mut accounts: Vec<_> = state.saved.accounts.values().collect();
                accounts.sort_by_key(|a| std::cmp::Reverse(a.cents));
                let mut lines = Vec::new();
                for account in accounts.iter().take(10) {
                    lines.push((account.name.clone(), money(account.cents)));
                }
                drop(state);
                if lines.is_empty() {
                    return Err(tr!("economy.no_balances"));
                }
                let mut message = notice(&tr!("economy.top_balances"));
                for (i, (name, value)) in lines.into_iter().enumerate() {
                    message = message.add_child(msg!(
                        "economy.entry",
                        rank = i + 1,
                        player = name,
                        balance = value
                    ));
                }
                sender.send_system_message(message);
            }
            Self::Pay => {
                let player = sender
                    .as_player()
                    .ok_or_else(|| tr!("economy.pay_console"))?;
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
                sender.send_system_message(msg!(
                    "economy.paid",
                    amount = value,
                    player = target.get_name(),
                    balance = money(remaining)
                ));
                target.send_system_message(
                    msg!(
                        "economy.received",
                        player = player.get_name(),
                        amount = value
                    ),
                    false,
                );
            }
            Self::Eco => {
                let op = args[0].to_ascii_lowercase();
                if !matches!(op.as_str(), "give" | "take" | "set") {
                    return Err(tr!("economy.usage"));
                }
                let cents = amount(args[2])?;
                if cents == 0 && op != "set" {
                    return Err(tr!("economy.minimum_change"));
                }
                let target = online(shared, server, args[1])?;
                balance(shared, &target)?;
                let id = player_id(&target);
                let new = shared.lock().unwrap().update(|saved| {
                    let account = saved
                        .accounts
                        .get_mut(&id)
                        .ok_or_else(|| tr!("economy.account_unavailable"))?;
                    account.cents = match op.as_str() {
                        "give" => account
                            .cents
                            .checked_add(cents)
                            .ok_or_else(|| tr!("economy.maximum"))?,
                        "take" => account
                            .cents
                            .checked_sub(cents)
                            .ok_or_else(|| tr!("economy.insufficient_other"))?,
                        "set" => cents,
                        _ => unreachable!(),
                    };
                    Ok(money(account.cents))
                })?;
                sender.send_system_message(msg!(
                    "economy.updated_other",
                    player = target.get_name(),
                    balance = new
                ));
                if sender.as_player().is_none_or(|p| player_id(&p) != id) {
                    target.send_system_message(msg!("economy.updated", balance = new), false);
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
