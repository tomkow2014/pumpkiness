<p align="center">
  <img src="assets/pumpkiness.svg" width="490" alt="PumpkinEss">
</p>

<p align="center">
  Homes, warps, payments and staff tools for <a href="https://github.com/Pumpkin-MC/Pumpkin">Pumpkin</a> survival servers.
</p>

<p align="center">
  <a href="#install">Install</a> ·
  <a href="COMMANDS.md">Commands &amp; permissions</a> ·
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
economy:
  starting_balance: 100
teleports:
  home_limit: 3
  request_timeout_seconds: 60
  warmup_seconds: 5
  cooldown_seconds: 5
  darkness: true
activity:
  afk_timeout_seconds: 300
messages:
  route_private_message_aliases: true
  motd:
    - 'Welcome! Use /rules to see the server rules.'
  rules:
    - 'Respect other players and their builds.'
```

On startup, PumpkinEss migrates flat settings into these sections and keeps
the original in `config.yml.bak`. If both formats specify the same setting,
the grouped value wins.

Teleports default to a five-second warmup and a five-second cooldown.
Stand still while the waypoint counts down above the hotbar.
The waypoint contracts as the screen dims briefly before the jump. Set
`teleports.darkness` to `false` to keep only the waypoint animation.
An interrupted teleport shows a red `X` and the reason. Set `warmup_seconds`
to `0` for instant teleports or `cooldown_seconds` to `0` to disable the cooldown.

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
