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
- **Player names** — In any PumpkinEss command that takes an online player, press Tab to complete part of a visible name or press Enter to use a unique match directly. Matching ignores case and exact names take priority.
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
  particles: true
  sound: true
activity:
  afk_timeout_seconds: 300
vanish:
  join_vanished: false
  chat: false
  interactions: false
  silent_chests: true
messages:
  route_private_message_aliases: true
  private_message_action_bar: true
  private_message_sound: true
  motd:
    - 'Welcome! Use /rules to see the server rules.'
  rules:
    - 'Respect other players and their builds.'
```

On startup, PumpkinEss migrates flat settings into these sections and keeps
the original in `config.yml.bak`. If both formats specify the same setting,
the grouped value wins.

Staff commands `/tp`, `/tphere` and `/tpall` are instant and save a `/back` location.
Other teleports default to a five-second warmup and a five-second cooldown.
Stand still while the waypoint counts down above the hotbar.
The waypoint contracts as the screen dims briefly before the jump. Set
`teleports.darkness` to `false` to disable dimming.
An interrupted teleport shows a red `X` and the reason. Set `warmup_seconds`
to `0` for instant teleports or `cooldown_seconds` to `0` to disable the cooldown.

Players within 32 blocks see portal particles gather at departure and at a
loaded landing spot, then burst at both ends on arrival. Vanished players
leave no particles. Set `teleports.particles` to `false` to disable the effect.
Only the traveler hears the player teleport sound on arrival. Set `teleports.sound`
to `false` to mute it.

Incoming private messages show `[name] message` above the hotbar and play a
quiet page turn for the recipient. Set `messages.private_message_action_bar`
or `messages.private_message_sound` to `false` to disable either cue.

Set `vanish.join_vanished` to `true` to automatically hide players with
`pumpkiness:command.vanish` whenever they join. Vanished players don't trigger
public join or leave messages.

Each time you enter vanish, the `vanish` settings apply. The action bar shows
your current settings. Use `/vchat`, `/vinteract` or `/vchest` to toggle a setting for that session. Silent
inspection shows a read-only snapshot even when other interactions are off.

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

## Multiplayer testing with one Minecraft window

### Join an existing server

```sh
python3 tools/multiplayer_test.py --connect localhost:25567 --name TestBot
```

Replace `localhost:25567` with the server's hostname or IP and port (default
`25565`). Use `[::1]:25567` for IPv6. This starts only the bot. Type player
commands like `/ls` or `/emsg YourName Hello` in the terminal. `quit` or
Ctrl+C disconnects the bot and leaves the server running. Server console
commands (`!`) and `platform` are available only in disposable mode.

The bot supports direct Java 26.4 (protocol 778) offline-mode connections,
including compression. For encrypted offline connections, install
`python3 -m pip install 'cryptography>=49'`. The bot has no Mojang session
and cannot join through an authenticated bridge or a proxy-only backend.

### Start a disposable server

Run `python3 tools/multiplayer_test.py` from this repository. It uses Python's
standard library, `../../pumpkin-X64-v3-Linux`, and `../../plugins/pumpkin_ess.wasm`.
Use `--server` and `--plugin` to point to other builds, or `--port` to change
the test port.

Join **`127.0.0.1:25567`** directly with **Java 26.4** (protocol 778).
The script starts a separate loopback-only offline server with a temporary
Creative world, default plugin settings, and a stationary player named `TestBot`.

| In the terminal | In Minecraft |
| --- | --- |
| `/emsg YourName Hello` | Check chat and the action bar, then `/reply Hi`. |
| `/tpa YourName` | Stand on solid ground and run `/tpaccept`. |
| `/tpaccept` | First send `/tpa TestBot` in Minecraft. |
| `!op YourName` | Try operator commands in the test world. |

Replace `YourName` with your username. `/` runs a command as the bot and `!`
runs it in the server console. If the bot spawns over unsafe terrain, type
`platform` to put it on a stone platform at Y=200 in the Overworld.
Type `quit` or press Ctrl+C to stop the server and discard the test world.
