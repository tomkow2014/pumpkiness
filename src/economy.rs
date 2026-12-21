pub(crate) mod api;
use pumpkin_plugin_api::{Player, Server, command::CommandSender};
use serde::{Deserialize, Serialize};

use crate::{
    Shared,
    commands::{online, visible},
    notice, player_id,
    state::{Change, State},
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
    let cents = state.saved.accounts.get(&id).map_or(cents, |a| a.cents);
    state.commit(Change::Accounts(vec![(id, Account { name, cents })]))?;
    Ok(cents)
}

#[derive(Debug)]
enum LedgerError {
    Missing,
    RecipientMissing,
    SameAccount,
    Zero,
    Insufficient(u64),
    Overflow,
    Storage,
}

impl LedgerError {
    fn message(self) -> String {
        match self {
            Self::Missing => tr!("economy.account_unavailable"),
            Self::RecipientMissing => tr!("economy.recipient_missing"),
            Self::SameAccount => tr!("economy.pay_self"),
            Self::Zero => tr!("economy.minimum"),
            Self::Insufficient(cents) => tr!("economy.insufficient", balance = money(cents)),
            Self::Overflow => tr!("economy.maximum"),
            Self::Storage => tr!("general.save_failed"),
        }
    }
}

enum Adjustment {
    Deposit(u64),
    Withdraw(u64),
    Set(u64),
}

fn adjust(state: &mut State, id: &str, change: Adjustment) -> Result<u64, LedgerError> {
    let mut account = state
        .saved
        .accounts
        .get(id)
        .cloned()
        .ok_or(LedgerError::Missing)?;
    let old = account.cents;
    account.cents = match change {
        Adjustment::Deposit(0) | Adjustment::Withdraw(0) => return Err(LedgerError::Zero),
        Adjustment::Deposit(cents) => old.checked_add(cents).ok_or(LedgerError::Overflow)?,
        Adjustment::Withdraw(cents) => old
            .checked_sub(cents)
            .ok_or(LedgerError::Insufficient(old))?,
        Adjustment::Set(cents) => cents,
    };
    let new = account.cents;
    state
        .commit(Change::Accounts(vec![(id.into(), account)]))
        .map_err(|_| LedgerError::Storage)?;
    Ok(new)
}

fn transfer(state: &mut State, from: &str, to: &str, cents: u64) -> Result<u64, LedgerError> {
    if from == to {
        return Err(LedgerError::SameAccount);
    }
    if cents == 0 {
        return Err(LedgerError::Zero);
    }
    let mut sender = state
        .saved
        .accounts
        .get(from)
        .cloned()
        .ok_or(LedgerError::Missing)?;
    let mut recipient = state
        .saved
        .accounts
        .get(to)
        .cloned()
        .ok_or(LedgerError::RecipientMissing)?;
    let remaining = sender
        .cents
        .checked_sub(cents)
        .ok_or(LedgerError::Insufficient(sender.cents))?;
    recipient.cents = recipient
        .cents
        .checked_add(cents)
        .ok_or(LedgerError::Overflow)?;
    sender.cents = remaining;
    state
        .commit(Change::Accounts(vec![
            (from.into(), sender),
            (to.into(), recipient),
        ]))
        .map_err(|_| LedgerError::Storage)?;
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
                let remaining = transfer(&mut shared.lock().unwrap(), &from, &to, cents)
                    .map_err(LedgerError::message)?;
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
                let change = match op.as_str() {
                    "give" => Adjustment::Deposit(cents),
                    "take" => Adjustment::Withdraw(cents),
                    "set" => Adjustment::Set(cents),
                    _ => unreachable!(),
                };
                let new = money(adjust(&mut shared.lock().unwrap(), &id, change).map_err(
                    |error| match error {
                        LedgerError::Insufficient(_) => tr!("economy.insufficient_other"),
                        other => other.message(),
                    },
                )?);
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
            assert!(transfer(&mut state, "a", to, cents).is_err());
        }
        assert_eq!(transfer(&mut state, "a", "b", 99).unwrap(), 1);
        let journal = dir.join("locations-and-players.jsonl");
        let hidden = dir.join("hidden");
        fs::rename(&journal, &hidden).unwrap();
        assert!(transfer(&mut state, "b", "a", 100).is_err());
        assert_eq!(state.saved.accounts["a"].cents, 1);
        assert_eq!(state.saved.accounts["b"].cents, 149);
        fs::rename(hidden, journal).unwrap();
        let reloaded = State::load(&dir).unwrap();
        assert_eq!(reloaded.saved.accounts["a"].cents, 1);
        assert_eq!(reloaded.saved.accounts["b"].cents, 149);
        fs::remove_dir_all(dir).unwrap();
    }
}
