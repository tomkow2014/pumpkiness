//! The host supplies the sender name. Never take it from the JSON payload.
use super::{Adjustment, LedgerError, State, adjust, transfer};
use serde::Deserialize;
use serde_json::json;

#[derive(Deserialize)]
#[serde(tag = "op", deny_unknown_fields)]
enum Request {
    #[serde(rename = "economy.v1.has_account")]
    HasAccount { uuid: String },
    #[serde(rename = "economy.v1.balance")]
    Balance { uuid: String },
    #[serde(rename = "economy.v1.deposit")]
    Deposit { uuid: String, cents: u64 },
    #[serde(rename = "economy.v1.withdraw")]
    Withdraw { uuid: String, cents: u64 },
    #[serde(rename = "economy.v1.transfer")]
    Transfer {
        from: String,
        to: String,
        cents: u64,
    },
}

fn id(uuid: String) -> Result<String, &'static str> {
    if uuid.len() != 36
        || !uuid.bytes().enumerate().all(|(i, b)| match i {
            8 | 13 | 18 | 23 => b == b'-',
            _ => b.is_ascii_hexdigit(),
        })
    {
        return Err("invalid_uuid");
    }
    Ok(uuid.to_ascii_lowercase())
}

fn code(error: LedgerError) -> &'static str {
    match error {
        LedgerError::Missing | LedgerError::RecipientMissing => "account_not_found",
        LedgerError::SameAccount => "same_account",
        LedgerError::Zero => "invalid_amount",
        LedgerError::Insufficient(_) => "insufficient_funds",
        LedgerError::Overflow => "balance_overflow",
        LedgerError::Storage => "storage_error",
    }
}

pub(crate) fn handle(
    state: &mut State,
    sender: &str,
    bytes: &[u8],
) -> Result<Vec<u8>, &'static str> {
    let config = &state.config.economy;
    let write = config.api_write.contains(sender);
    if sender.is_empty() || !(write || config.api_read.contains(sender)) {
        return Err("access_denied");
    }
    if bytes.len() > 1024 {
        return Err("invalid_request");
    }
    let request: Request = serde_json::from_slice(bytes).map_err(|_| "invalid_request")?;
    let response = match request {
        Request::HasAccount { uuid } => {
            json!({"exists":state.saved.accounts.contains_key(&id(uuid)?)})
        }
        Request::Balance { uuid } => {
            let account = state
                .saved
                .accounts
                .get(&id(uuid)?)
                .ok_or("account_not_found")?;
            json!({"balance_cents":account.cents})
        }
        _ if !write => return Err("access_denied"),
        Request::Deposit { uuid, cents } => {
            let balance = adjust(state, &id(uuid)?, Adjustment::Deposit(cents)).map_err(code)?;
            json!({"balance_cents":balance})
        }
        Request::Withdraw { uuid, cents } => {
            let balance = adjust(state, &id(uuid)?, Adjustment::Withdraw(cents)).map_err(code)?;
            json!({"balance_cents":balance})
        }
        Request::Transfer { from, to, cents } => {
            let to = id(to)?;
            let remaining = transfer(state, &id(from)?, &to, cents).map_err(code)?;
            json!({"from_balance_cents":remaining,"to_balance_cents":state.saved.accounts[&to].cents})
        }
    };
    Ok(response.to_string().into_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{economy::Account, state::Change};
    use serde_json::Value;
    use std::{fs, path::PathBuf};

    const A: &str = "aaaaaaaa-0000-0000-0000-000000000001";
    const B: &str = "bbbbbbbb-0000-0000-0000-000000000002";

    fn fixture(name: &str) -> (PathBuf, State) {
        let dir = std::env::temp_dir().join(format!("pess-ipc-{name}-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let mut state = State::load(&dir).unwrap();
        state
            .commit(Change::Accounts(vec![
                (
                    A.into(),
                    Account {
                        name: "Alex".into(),
                        cents: 100,
                    },
                ),
                (
                    B.into(),
                    Account {
                        name: "Bob".into(),
                        cents: 50,
                    },
                ),
            ]))
            .unwrap();
        (dir, state)
    }

    fn call(state: &mut State, sender: &str, request: Value) -> Result<Value, &'static str> {
        let bytes = handle(state, sender, request.to_string().as_bytes())?;
        Ok(serde_json::from_slice(&bytes).unwrap())
    }

    #[test]
    fn permissions_default_closed_and_reload() {
        let (dir, mut s) = fixture("access");
        let read = json!({"op":"economy.v1.balance","uuid":A.to_uppercase()});
        let write = json!({"op":"economy.v1.deposit","uuid":A,"cents":1});
        assert_eq!(call(&mut s, "shop", read.clone()), Err("access_denied"));
        let path = dir.join("config.toml");
        fs::write(&path, "[economy]\napi_read=['board']\napi_write=['shop']").unwrap();
        s.reload_config().unwrap();
        assert_eq!(
            call(&mut s, "board", read.clone()),
            Ok(json!({"balance_cents":100}))
        );
        assert_eq!(call(&mut s, "board", write.clone()), Err("access_denied"));
        assert_eq!(call(&mut s, "Shop", write.clone()), Err("access_denied"));
        assert_eq!(
            call(&mut s, "shop", write.clone()),
            Ok(json!({"balance_cents":101}))
        );
        fs::write(&path, "[economy]\napi_write=[]").unwrap();
        s.reload_config().unwrap();
        assert_eq!(call(&mut s, "shop", write), Err("access_denied"));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn offline_transactions_replay_and_storage_errors_roll_back() {
        let (dir, mut s) = fixture("payment");
        s.config.economy.api_write.insert("shop".into());
        let mut request = |req| call(&mut s, "shop", req);
        assert_eq!(
            request(json!({"op":"economy.v1.has_account","uuid":A})),
            Ok(json!({"exists":true}))
        );
        assert_eq!(
            request(json!({"op":"economy.v1.withdraw","uuid":A,"cents":10})),
            Ok(json!({"balance_cents":90}))
        );
        let pay = json!({"op":"economy.v1.transfer","from":A,"to":B,"cents":40});
        assert_eq!(
            request(pay.clone()),
            Ok(json!({"from_balance_cents":50,"to_balance_cents":90}))
        );
        let journal = dir.join("locations-and-players.jsonl");
        let hidden = dir.join("hidden");
        fs::rename(&journal, &hidden).unwrap();
        assert_eq!(request(pay), Err("storage_error"));
        assert_eq!(s.saved.accounts[A].cents, 50);
        assert_eq!(s.saved.accounts[B].cents, 90);
        fs::rename(hidden, journal).unwrap();
        let loaded = State::load(&dir).unwrap();
        assert_eq!(loaded.saved.accounts[A].cents, 50);
        assert_eq!(loaded.saved.accounts[B].cents, 90);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn invalid_requests_do_not_change_accounts() {
        let (dir, mut s) = fixture("invalid");
        s.config.economy.api_write.insert("shop".into());
        let unknown = "cccccccc-0000-0000-0000-000000000003";
        assert_eq!(
            handle(&mut s, "shop", &[b' '; 1025]),
            Err("invalid_request")
        );
        let mut request = |req| call(&mut s, "shop", req);
        assert_eq!(
            request(json!({"op":"economy.v1.has_account","uuid":unknown})),
            Ok(json!({"exists":false}))
        );
        for (req, err) in [
            (
                json!({"op":"economy.v1.balance","uuid":"Alex"}),
                "invalid_uuid",
            ),
            (
                json!({"op":"economy.v1.deposit","uuid":unknown,"cents":5}),
                "account_not_found",
            ),
            (
                json!({"op":"economy.v1.deposit","uuid":A,"cents":0}),
                "invalid_amount",
            ),
            (
                json!({"op":"economy.v1.deposit","uuid":A,"cents":u64::MAX}),
                "balance_overflow",
            ),
            (
                json!({"op":"economy.v1.withdraw","uuid":A,"cents":101}),
                "insufficient_funds",
            ),
            (
                json!({"op":"economy.v1.transfer","from":A,"to":A.to_uppercase(),"cents":1}),
                "same_account",
            ),
            (
                json!({"op":"economy.v1.withdraw","uuid":A,"cents":-1}),
                "invalid_request",
            ),
            (
                json!({"op":"economy.v1.deposit","uuid":A,"cents":1.5}),
                "invalid_request",
            ),
            (
                json!({"op":"economy.v1.deposit","uuid":A,"cents":2,"sender":"shop"}),
                "invalid_request",
            ),
            (
                json!({"op":"economy.v2.balance","uuid":A}),
                "invalid_request",
            ),
        ] {
            assert_eq!(request(req), Err(err));
        }
        assert_eq!(s.saved.accounts.len(), 2);
        assert_eq!(s.saved.accounts[A].cents, 100);
        fs::remove_dir_all(dir).unwrap();
    }
}
