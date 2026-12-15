<p align="center">
  <img src="assets/pumpkiness.svg" width="490" alt="PumpkinEss">
</p>

<p align="center">
  Homes, warps, payments and staff tools for <a href="https://github.com/Pumpkin-MC/Pumpkin">Pumpkin</a> survival servers.
</p>

<p align="center">
  <a href="#install">Install</a> ·
  <a href="COMMANDS.md">Commands</a> ·
  <a href="COMMANDS.md#permissions">Permissions</a> ·
  <a href="#configure">Configuration</a>
</p>

## Features

- **Homes and warps** — Save a base with `/sethome base`, click a name in `/homes` to return, or share a destination with the whole server.
- **Teleport requests** — Ask to join a friend with `/tpa`. They can accept or decline in chat.
- **Economy** — Send money with `/pay Alex 2.50` and check the leaderboard with `/baltop`.
- **Chat and activity** — Message friends, ignore players and automatically mark idle players AFK.
- **Staff tools** — Inspect inventories, heal players, enable flight and manage time and weather.

## Install

Targets stock Pumpkin `0.3.0+26.4-26.70`. [Build the plugin](#build-from-source) to get the Wasm file.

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
