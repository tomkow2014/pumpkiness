# PumpkinEss

Essential commands for [Pumpkin](https://github.com/Pumpkin-MC/Pumpkin) servers.
Works on stock Pumpkin `0.3.0+26.4-26.70`.

## Features

| | What you can do |
| --- | --- |
| Travel | Save named homes, browse clickable destinations, visit shared warps and return with `/back`. |
| Teleport requests | Send `/tpa` or `/tpahere` requests and accept them in chat. Configure warmups and cooldowns. |
| Economy | Pay players with `/pay Alex 2.50`, check balances and view the leaderboard with `/baltop`. |
| Chat and activity | Send private messages, ignore players, check `/seen` and mark idle players AFK automatically. |
| Moderation | Inspect inventories, look up player details, monitor private messages and toggle `/vanish`. |
| Server tools | Set spawn, change time and weather, switch game modes, heal players and enable flight. |

See the [command and permission reference](COMMANDS.md) for syntax, aliases and examples.
With `/vanish`, equipment changes can briefly show and native command suggestions
can still reveal player names.

## Install

1. Copy `pumpkin_ess.wasm` into your server's `plugins/` directory.
2. Start Pumpkin and approve the plugin's `fs.write.data` permission.
3. Look for `Loaded pumpkiness (0.3.0)` in the log. As an operator, run `/setspawn`
   and `/setwarp town` to give players their first destinations.

For unattended startup with an unsigned build, add this to `pumpkin.toml`:

```toml
[plugins.overrides.pumpkiness]
allow_unsigned = true
allowed_permissions = ["fs.write.data"]
```

## Configure

Stop the server before editing `plugins/data/pumpkiness/config.yml`, then restart
to apply changes. The default settings are:

```yaml
starting_balance: 100
home_limit: 3
request_timeout_seconds: 60
afk_timeout_seconds: 300
teleport_warmup_seconds: 0
teleport_cooldown_seconds: 0
route_private_message_aliases: true
motd:
  - 'Welcome! Use /rules to see the server rules.'
rules:
  - 'Respect other players and their builds.'
```

Set `afk_timeout_seconds` to `0` for manual AFK only, or `motd: []` to disable
the welcome message. Changing `starting_balance` only affects new accounts.
Back up `plugins/data/pumpkiness/` with your world to keep player data and warps.

## License

[GNU GPL version 3 only](LICENSE). PumpkinEss is an independent project
inspired by [EssentialsX](https://github.com/EssentialsX/Essentials).

## Build from source

```sh
rustup toolchain install 1.100.1 --profile minimal --target wasm32-wasip3
cargo +1.100.1 build --locked --release --target wasm32-wasip3
```

The unsigned plugin is written to `target/wasm32-wasip3/release/pumpkin_ess.wasm`.
