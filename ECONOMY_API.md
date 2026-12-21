# PumpkinEss economy API v1

Pumpkin plugins can query and change existing accounts by UUID, even while
players are offline. PumpkinEss creates accounts when players join. API calls
do not create accounts or send chat messages.

## Enable access

Both lists default to empty. Edit the existing `[economy]` section in
`plugins/data/pumpkiness/config.toml` and run `/pess reload`.

```toml
[economy]
starting_balance = 100
api_read = ["leaderboard"]
api_write = ["shop"]
```

Use exact, case-sensitive plugin metadata names. Pumpkin supplies the sender
name. Only install trusted builds under those names. **Write access includes
read access and lets the plugin add, remove or transfer funds on any account.**

## Call from Rust

Send a UTF-8 JSON object of at most 1,024 bytes to `pumpkiness` using Pumpkin IPC.
This example uses `pumpkin-plugin-api` and `serde_json`.

```rust
async fn balance(uuid: &str) -> Result<u64, String> {
    let request = serde_json::json!({"op":"economy.v1.balance", "uuid":uuid});
    let reply = pumpkin_plugin_api::ipc::send_ipc_message(
        "pumpkiness".into(), request.to_string().into_bytes(),
    ).await.map_err(|()| "ipc_unavailable".to_owned())??;
    let data: serde_json::Value =
        serde_json::from_slice(&reply).map_err(|e| e.to_string())?;
    data["balance_cents"].as_u64().ok_or_else(|| "invalid_reply".into())
}
```

## Requests and replies

Each request has an `op` string and exactly the fields below. Use hyphenated
UUIDs such as `30fecbe1-2271-3418-8553-d3ded0e95f56`. Amounts are positive
unsigned 64-bit integers in cents. For example, $2.50 is `250`. Returned
balances include the change.

| `op` | Other fields | Example successful reply |
| --- | --- | --- |
| `economy.v1.has_account` | `uuid` | `{"exists":true}` |
| `economy.v1.balance` | `uuid` | `{"balance_cents":10000}` |
| `economy.v1.deposit` | `uuid`, `cents` | `{"balance_cents":10250}` |
| `economy.v1.withdraw` | `uuid`, `cents` | `{"balance_cents":9750}` |
| `economy.v1.transfer` | `from`, `to`, `cents` | `{"from_balance_cents":9750,"to_balance_cents":10250}` |

Use a single withdrawal to charge a player. It checks funds and deducts them
together. A transfer writes both balances in one [journal record](CONFIGURATION.md#backups-and-recovery).
Each successful call applies once. **Do not automatically retry a write after
a lost reply** because sending it again can apply the change twice.

Pumpkin returns transport failures in the outer `Err(())`. PumpkinEss returns
a code in the inner `Err(String)` if it rejects the request.

- `access_denied`, `unavailable` or `storage_error`
- `invalid_request` for malformed JSON, unsupported operations, unexpected fields,
  oversized messages or amounts outside the unsigned integer type
- `invalid_uuid`, `account_not_found`, `same_account` or `invalid_amount` (zero)
- `insufficient_funds` or `balance_overflow`
