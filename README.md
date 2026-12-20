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
- **Player names** — In most commands, press Tab to complete part of a visible name or press Enter to use a unique match directly. Matching ignores case and exact names take priority. Kicks and bans require exact names.
- **Economy** — Send money with `/pay Alex 2.50` and check the leaderboard with `/baltop`.
- **Chat and activity** — Message friends, ignore players and automatically mark idle players AFK.
- **Staff tools** — Inspect inventories, heal players, enable flight and manage time and weather.

## Install

Targets stock Pumpkin `0.3.0+26.4-26.70`. [Build the plugin](#build-from-source) to get the Wasm file.

1. Copy `pumpkin_ess.wasm` into your server's `plugins/` directory.
2. Start Pumpkin and approve `fs.write.data` for plugin data and `sys.info.ram` for the host memory report in `/gc`.
3. Look for `Loaded pumpkiness (0.3.0)` in the log. As an operator, run `/setspawn`
   and `/setwarp town` to give players their first destinations.

For unattended startup with an unsigned build, add this to `pumpkin.toml`:

```toml
[plugins.overrides.pumpkiness]
allow_unsigned = true
allowed_permissions = ["fs.write.data", "sys.info.ram"]
```

## Configure

Edit `plugins/data/pumpkiness/config.toml` or the active locale file and run `/pess reload` as an operator
or `pess reload` in the console. Invalid settings leave the previous configuration
active. Reloading preserves player data, active sessions and pending teleports.
Vanish defaults apply the next time a player enters vanish. Changes to Pumpkin's
own `pumpkin.toml` or the plugin binary still require a restart.

Use `/pess help` to browse commands. The default settings are:

```toml
locale = "en_US"
# Set the time zone here (e.g. "Europe/Warsaw" or "UTC+1") or use /timezone.
timezone = "auto"

[economy]
starting_balance = 100

[teleports]
home_limit = 3
request_timeout_seconds = 60
warmup_seconds = 5
cooldown_seconds = 5
darkness = true
particles = true
sound = true

[activity]
afk_timeout_seconds = 300

[messages]
# true: Send players' /msg, /tell and /w through PumpkinEss /emsg.
# This enables /reply, /ignore and Social Spy for those messages.
# false: Let Pumpkin handle those commands. /emsg still works.
route_private_message_aliases = true
# /reply and /r target the last person who messaged you. Set to true to include messages you send.
reply_to_outgoing = false
# Private messages while muted: blocked, replies_only (/reply and /r), or allowed.
muted_private_messages = "blocked"
private_message_action_bar = true
private_message_sound = true

[vanish]
join_vanished = false
chat = false
interactions = false
silent_chests = true

[announcements]
# true: Use the join, leave and first_join messages from the active locale file.
# false: Keep Pumpkin's normal join and leave messages, with no first-join welcome.
enabled = false

# Before enabling, set format = "{MESSAGE}" under [chat] in pumpkin.toml to avoid duplicate names.
# Restore Pumpkin's original format when disabling this or removing PumpkinEss.
[chat]
enabled = false
format = "&b{player} &7» &f{message}"

# Each color name is a tag in the locale file. For example, <teleport> uses
# the teleport color below. Quote hex values such as '#85C7C1'.
[colors]
primary = "#AAAAAA"
highlight = "#D8C092"
success = "#97C19E"
error = "#D98B8B"
home = "#94BDDE"
warp = "#B8A6DB"
teleport = "#85C7C1"
economy = "#97C19E"
message = "#D59EBA"
```

When `config.toml` is missing at startup, PumpkinEss imports `config.yml`
and leaves the original untouched. Grouped settings take priority over older
flat settings. Once the TOML file exists, edit only that file.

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

By default, `/reply` and `/r` answer the last player who sent you a private
message. Set `messages.reply_to_outgoing = true` to use the most recent
conversation in either direction. The `replies_only` mute mode always uses
the last incoming message.

Incoming private messages show `[name] message` above the hotbar and play a
quiet page turn for the recipient. Set `messages.private_message_action_bar`
or `messages.private_message_sound` to `false` to disable either cue.

Set `vanish.join_vanished` to `true` to automatically hide players with
`pumpkiness:command.vanish` whenever they join. Vanished players don't trigger
public join or leave messages.

Each time you enter vanish, the `vanish` settings apply. The action bar shows
your current settings. Use `/vchat`, `/vinteract` or `/vchest` to toggle a setting for that session. Silent
inspection shows a read-only snapshot even when other interactions are off.

Set `afk_timeout_seconds` to `0` for manual AFK only, or `motd: []` in the locale file to disable
the welcome message. Changing `starting_balance` only affects new accounts.
`/playtime [player]` counts connected time, including AFK time, from the first
join with this version. Totals are saved on logout. Use the full username for
offline lookups. Older logout records retain their last-seen time and gain
playtime, location and game mode after the next session.

Back up `plugins/data/pumpkiness/` with your world to keep player data and warps.

## Localization and colors

PumpkinEss uses one language for the entire server. Edit
`plugins/data/pumpkiness/locales/en_US.toml` directly, or set `locale = "pl_PL"`
in `config.toml` and run `/pess reload` to generate `locales/pl_PL.toml` with
English defaults. Translate the values and reload again. Keep the keys intact.
When a locale is first loaded without a TOML file, PumpkinEss imports the
matching `.yml` file and leaves it untouched. It also imports older MOTD,
rules and announcements from the YAML config into the selected locale.
Existing locale values take priority. Missing keys are filled from built-in English. When keys are added, the previous file
is backed up as `<locale>.toml.bak` before TOML is rewritten.

Example entries in a locale file:

```toml
motd = ["<highlight>Welcome! <primary>Use /rules to see the server rules."]
rules = ["Respect other players and their builds."]

[general]
usage = "<primary>Usage: <highlight>{usage}"

[history]
seen_online = "&b{player} &7has been online for &a{session}"

[economy]
received = "<economy>{amount} <primary>received from &#FFAA00{player}."

[announcements]
join = "&a+ &b{player} &7joined the server"
leave = "&c- &b{player} &7left the server"
first_join = "&eWelcome &b{player}&e to the server!"
```

- Color tags look up the matching key in `colors` in `config.toml`: `<teleport>`
  uses `colors.teleport`, `<home>` uses `colors.home`, `<highlight>` uses
  `colors.highlight`, and so on. Quote each hex value in TOML. The built-in keys
  are `primary`, `highlight`, `success`, `error`, `home`, `warp`, `teleport`,
  `economy` and `message`; additional keys under `colors` work as tags too.
- Use `&0`–`&f`, `&#RRGGBB`, `<bold>`, `<italic>`, `<underline>`,
  `<strikethrough>`, `<obfuscated>` and `<reset>`. Use `&&` for a literal ampersand.
- Move or repeat placeholders such as `{player}` without changing their names.
  Player text is inserted literally. Use the placeholders from the corresponding
  English entry. Use double quotes around strings containing `\n` for line breaks.
- `help` changes command descriptions, `syntax` changes plain-text usage examples
  and `categories` changes visible category labels. Click actions, actual commands,
  category arguments and permission nodes stay the same.

## Mutes

Use `/mute Alex Repeated spam` for an indefinite mute, `/tempmute Alex 30m Spam`
for a temporary mute, or `/unmute Alex` to restore chat. Use the full name or
UUID of an online player or someone with a saved logout record. Each command
requires operator level 3 by default.

Muted players can read messages. PumpkinEss blocks outgoing public chat,
team chat, `/me`, `/say` and `/tellraw`. Set `muted_private_messages` under
`[messages]` and use `/pess reload` to change outgoing private messages.

- `"blocked"` blocks private messages and replies (default).
- `"replies_only"` allows `/reply` and `/r` to the last player who sent a
  private message through PumpkinEss. Keep `route_private_message_aliases`
  enabled for incoming `/msg`, `/tell` and `/w` to count.
- `"allowed"` allows private messages and replies as usual.

Other plugins with their own chat commands may need separate restrictions.
Mutes persist by UUID across restarts. `/whois` shows the reason, staff member
and expiry. Edit `[mute]` in the active locale to customize the messages.

## Kicks and bans

PumpkinEss uses Pumpkin’s player and IP ban lists. Native `/banlist`, `/pardon`
and `/pardon-ip` work with these records. For example, `/tempban Alex 1h30m Spam`
lasts 90 minutes. Combine `s`, `m`, `h`, `d` and `w` up to 36,500 days.
Remove an active ban before replacing it.

Player and console commands `/kick` and `/ban` route to `/ekick` and `/eban`.
Selectors such as `@a` still go to Pumpkin. Each [moderation command](COMMANDS.md#moderation)
has its own permission, defaulting to operator level 3. Pumpkin's native
permissions still control native commands and selectors.

Use a full, case-sensitive name or UUID. For offline bans the player must
have a PumpkinEss logout record. `/whois` shows the active player ban, reason,
staff member and expiry even if only Pumpkin has a record.

When an IP ban disconnects players, PumpkinEss links their names and UUIDs to
that ban in `ip-ban-links.json`. Ordinary logouts do not store addresses.
`/whois Alex` checks those links against Pumpkin’s active bans, even offline.
`/unban Alex` removes only a player ban and warns about any linked IP ban.
`/unbanip Alex` removes the IP ban for everyone sharing the address.
Use the address if multiple bans match or no link exists. Links are discarded
on lookup after expiry or a native pardon.

Run `/timezone` as an operator and enter your current local time in 24-hour
format, for example `/timezone 18:30`. PumpkinEss compares it with UTC and
allows three minutes for typing. If two dates match, choose your local date.
You can also enter an offset directly, such as `/timezone UTC+4` or
`/timezone UTC-3:30`. The command saves the fixed offset in `config.toml`
and updates ban expiry and logout times for everyone immediately.
When a time zone is set, `/seen` and `/whois` show the local logout time
beside the elapsed time. With `auto` and no recognized TZ, only elapsed
time is shown. Customize the pair with `history.last_seen_time` in the locale.

After saving, PumpkinEss suggests cities that currently match the offset.
Click a city to follow its local clock, including daylight saving changes.
Ignore the suggestions to keep the fixed offset. From the console, use
`/timezone city Europe/Warsaw` with a matching zone. You can also set `timezone = "Europe/Warsaw"` or another IANA name beside
`locale` at the top of `config.toml` and run `/pess reload`. The default
`"auto"` uses the TZ environment variable if available and otherwise UTC.
The display setting leaves the actual ban deadline unchanged.

Edit `kick_screen`, `ban_screen` and `ip_screen` under `[moderation]` in the
active locale, then run `/pess reload`. The screen accepts `{player}`, `{staff}`
and `{reason}`. Ban screens also accept `{expires}` (local time or the `permanent`
label). For example, to add an appeal link, replace the existing entry with

```toml
ban_screen = "<error><bold>Banned<reset>\n<primary>Reason: &f{reason}\n<primary>Expires: <highlight>{expires}\n&bAppeal at example.org"
```

Java players see the configured screen on disconnect and reconnect.
Pumpkin checks Bedrock bans before the login event, so Bedrock reconnects
use Pumpkin’s native message.

## Join and leave announcements

Set `announcements.enabled` to `true` in `config.toml` and edit the
`announcements` section in the active locale file.
This works independently of chat formatting and needs no changes to `pumpkin.toml`.
Use the colors and player placeholders below, excluding `{message}`.

The first welcome replaces the regular join announcement for UUIDs with no
PumpkinEss account or logout record. Set `first_join: ''` to use the regular
join message instead. A blank `join` or `leave` silences that announcement.
Vanished players stay silent. The private `motd` is separate.

## Public chat formatting

To enable the example above, set `chat.enabled` to `true` in
`plugins/data/pumpkiness/config.toml`. Add the whole `chat` section if missing.
In the existing `[chat]` section of `pumpkin.toml`, set `format = "{MESSAGE}"`
so Pumpkin doesn't add a second player name. Restart the server.

The example shows an aqua name, a gray » and a white message. Templates accept
Minecraft colors `&0`–`&f`, styles `&k`–`&o`, reset `&r` and literal `&&`.
Include `{player}` (or `{displayname}`, currently the username) and exactly
one `{message}`. Optional fields are `{world}` (world ID), `{dimension}` and
`{ping}` (milliseconds). Placeholder names are case-insensitive.

For example, `'&8[{dimension}] &a{player}&7: &f{message}'` adds the dimension.
Player messages cannot supply formatting codes or expand placeholders.
Private messages use their own format. Pumpkin still delivers public chat
and logs the formatted text. If disabling or removing PumpkinEss, restore
Pumpkin's chat format (default `"<{DISPLAYNAME}> {MESSAGE}"`) to keep names visible.

## Build from source

```sh
rustup toolchain install 1.100.1 --profile minimal --target wasm32-wasip3
cargo +1.100.1 build --locked --release --target wasm32-wasip3
```

The unsigned plugin is written to `target/wasm32-wasip3/release/pumpkin_ess.wasm`.

## License

[GNU GPL version 3 only](LICENSE). PumpkinEss is an independent project
inspired by [EssentialsX](https://github.com/EssentialsX/Essentials).
