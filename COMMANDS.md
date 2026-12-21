# PumpkinEss commands and permissions

[Travel](#travel) · [Teleport requests](#teleport-requests) · [Economy](#economy) · [Chat](#chat-and-activity) · [Player tools](#player-tools) · [Moderation](#moderation) · [World](#world-and-game-modes)

`<required>` and `[optional]` mark arguments. **OP** means operator level 2 or higher by default.
Aliases use the same permission as the main command.

Most commands accept a unique part of a visible player's name. Press Tab to complete it or Enter to use the match. Matching ignores case and prefers exact names. Kicks and bans require an exact name or UUID.

## Player list and help

| Command | What it does | Permission | Default |
| --- | --- | --- | --- |
| `/ls`, `/list` | List visible players alphabetically with an online count and AFK markers. Click a name to start a private message. | `pumpkiness:command.ls` | All |
| `/pess`, `/pess help [category] [page]` | Browse the same commands as `/ehelp`. | `pumpkiness:command.pess` and `pumpkiness:command.ehelp` | All |
| `/timezone [HH:MM or UTC offset]` | Set the time zone for bans and last seen from your clock or an offset such as UTC+4. Optionally click a matching city to follow its clock changes. | `pumpkiness:command.timezone` | OP |
| `/pess version` | Show PumpkinEss, Pumpkin and Minecraft versions. | `pumpkiness:command.pess` | All |
| `/pess reload` | Reload PumpkinEss settings, colors and the active locale without restarting. | `pumpkiness:command.pess` and `pumpkiness:command.reload` | OP |
| `/ehelp [category] [page]` | Browse permitted PumpkinEss commands. Click a category or try `/ehelp travel`. Click a command to fill the chat input. | `pumpkiness:command.ehelp` | All |

Player `/list` commands use PumpkinEss. From the console, use `/ls` for the plugin list.
`/ehelp` supports tab completion for `info`, `travel`, `requests`, `economy`,
`chat`, `tools`, `moderation`, and `world`.

## Travel

| Command | What it does | Permission | Default |
| --- | --- | --- | --- |
| `/sethome [name]` | Save a home. Use `/sethome home` to move your default. | `pumpkiness:command.sethome` | All |
| `/home [name]` | Teleport to a home. | `pumpkiness:command.home` | All |
| `/homes` | List your homes. Click one to visit. | `pumpkiness:command.homes` | All |
| `/delhome [name]` | Delete a home. | `pumpkiness:command.delhome` | All |
| `/warp [name]` | Visit a warp or list all warps. | `pumpkiness:command.warp` | All |
| `/setwarp <name>` | Save a public warp. | `pumpkiness:command.setwarp` | OP |
| `/delwarp <name>` | Delete a public warp. | `pumpkiness:command.delwarp` | OP |
| `/spawn` | Teleport to spawn. | `pumpkiness:command.spawn` | All |
| `/setspawn` | Set the destination for `/spawn`. | `pumpkiness:command.setspawn` | OP |
| `/back` | Undo your last PumpkinEss teleport this session. | `pumpkiness:command.back` | All |
| `/top` | Move to the surface above you. | `pumpkiness:command.top` | OP |
| `/tp [player] <destination>` | Teleport yourself or another player to the destination player. | `pumpkiness:command.tp` | OP |
| `/tphere <player>` | Bring a player to you. | `pumpkiness:command.tphere` | OP |
| `/tpall [player]` | Bring all other visible players to you or a specified player. | `pumpkiness:command.tpall` | OP |

These three staff commands also require `minecraft:command.teleport`. They move
players immediately to the exact location, even in midair, and save each
traveler's previous location for `/back`. Coordinate and selector forms of
`/tp` still use Pumpkin. From the console use `/etp <player> <destination>`
or `/tpall <player>`.

## Teleport requests

You can also accept or decline in chat. If several requests are pending, specify a player.

| Command | What it does | Permission | Default |
| --- | --- | --- | --- |
| `/tpa <player>` | Ask to teleport to someone. | `pumpkiness:command.tpa` | All |
| `/tpahere <player>` | Invite someone to teleport to you. | `pumpkiness:command.tpahere` | All |
| `/tpaccept [player]` | Accept a request. | `pumpkiness:command.tpaccept` | All |
| `/tpdeny [player]` | Decline a request. | `pumpkiness:command.tpdeny` | All |
| `/tpacancel` | Cancel your outgoing requests. | `pumpkiness:command.tpacancel` | All |
| `/tpaall [player]` | Invite everyone to you or another player. | `pumpkiness:command.tpaall` | OP |

## Economy

| Command | What it does | Permission | Default |
| --- | --- | --- | --- |
| `/balance [player]` | Check a balance. | `pumpkiness:command.balance` | All |
| `/pay <player> <amount>` | Send money, e.g. `/pay Alex 2.50`. | `pumpkiness:command.pay` | All |
| `/balancetop` | Show the ten highest balances. | `pumpkiness:command.balancetop` | All |
| `/eco <action> <player> <amount>` | Use `give`, `take` or `set` to adjust a balance. | `pumpkiness:command.eco` | OP |

## Chat and activity

| Command | What it does | Permission | Default |
| --- | --- | --- | --- |
| `/emsg <player> <message>` | Send a private message. | `pumpkiness:command.emsg` | All |
| `/reply <message>` | Reply to the last sender. Enable `messages.reply_to_outgoing` to include outgoing messages. | `pumpkiness:command.reply` | All |
| `/ignore <player>` | Block or unblock private messages. | `pumpkiness:command.ignore` | All |
| `/afk` | Toggle your away status. | `pumpkiness:command.afk` | All |
| `/playtime [player]` | Show cumulative time online and the current session. Defaults to yourself. | `pumpkiness:command.playtime` | All |
| `/seen <player>` | Show session length or time since logout, with the local logout time when configured. | `pumpkiness:command.seen` | All |
| `/gc` | Show TPS, average and recent tick times, player count, loaded chunks and entities per dimension, and host RAM availability. | `pumpkiness:command.gc` | OP |
| `/ping [player]` | Check latency in milliseconds. | `pumpkiness:command.ping` | All |
| `/rules` | Read the server rules. | `pumpkiness:command.rules` | All |
| `/motd` | Show the message of the day. | `pumpkiness:command.motd` | All |

By default, `/msg`, `/tell` and `/w` use `/emsg` and its permission. Set
`route_private_message_aliases: false` under `messages` to use Pumpkin's own commands instead.

Vanished players still receive messages sent to their full name or through an
existing `/reply` conversation. The sender sees the offline error. Partial
names and Tab completion exclude vanished players, and `/ignore` still applies.

## Player tools

| Command | What it does | Permission | Default |
| --- | --- | --- | --- |
| `/hat [remove]` | Wear the item in your hand or take it off. | `pumpkiness:command.hat` | All |
| `/book` | Reopen a book you signed. Removes rich formatting. | `pumpkiness:command.book` | All |
| `/heal [player]` | Restore health and hunger. | `pumpkiness:command.heal` | OP |
| `/feed [player]` | Refill hunger. | `pumpkiness:command.feed` | OP |
| `/fly [player]` | Toggle flight in survival or adventure. | `pumpkiness:command.fly` | OP |
| `/god [player] [on\|off]` | Toggle invulnerability. | `pumpkiness:command.god` | OP |
| `/enderchest` | Open your ender chest. | `pumpkiness:command.enderchest` | OP |
| `/item <item> [amount]` | Give yourself items. Also requires `/give`. | `pumpkiness:command.eitem` | OP |
| `/editsign [front\|back]` | Edit the sign you're looking at. | `pumpkiness:command.editsign` | OP |
| `/mob <mob> [amount]` | Spawn up to 10 mobs. Also requires `/summon`. | `pumpkiness:command.mob` | OP |

## Moderation

| Command | What it does | Permission | Default |
| --- | --- | --- | --- |
| `/mute <player> [reason]` | Mute a player until explicitly unmuted. | `pumpkiness:command.mute` | OP 3 |
| `/tempmute <player> <duration> [reason]` | Mute for a duration such as `30m` or `1h30m`. | `pumpkiness:command.tempmute` | OP 3 |
| `/unmute <player>` | Restore chat access. | `pumpkiness:command.unmute` | OP 3 |
| `/kick <player> [reason]` | Disconnect an online player. | `pumpkiness:command.kick` | OP 3 |
| `/ban <player> [reason]` | Permanently ban a player by UUID. | `pumpkiness:command.ban` | OP 3 |
| `/tempban <player> <duration> [reason]` | Ban a player until the duration expires. | `pumpkiness:command.tempban` | OP 3 |
| `/banip <ip\|player> [reason]` | Ban an address and disconnect all players using it. | `pumpkiness:command.banip` | OP 3 |
| `/tempbanip <ip\|player> <duration> [reason]` | Temporarily ban an address. | `pumpkiness:command.tempbanip` | OP 3 |
| `/unban <player>` | Remove a player ban by name or UUID. | `pumpkiness:command.unban` | OP 3 |
| `/unbanip <ip\|player>` | Remove the IP ban linked to an offline player or an IPv4 or IPv6 address. | `pumpkiness:command.unbanip` | OP 3 |
| `/whois <player>` | View active mutes and bans, last seen, playtime and live or last recorded player details. | `pumpkiness:command.whois` | OP |
| `/near [radius]` | List nearby players, closest first. | `pumpkiness:command.near` | OP |
| `/invsee <player>` | View a player's inventory. | `pumpkiness:command.invsee` | OP |
| `/invsee` editing | Move items in another player's inventory. Also requires viewing access. | `pumpkiness:command.invsee.edit` | OP |
| `/vanish [player] [on\|off]` | Hide a player for this session. | `pumpkiness:command.vanish` | OP |
| `/join` | Announce your arrival in your current world. | `pumpkiness:command.join` | OP |
| `/leave` | Announce your departure in your current world. | `pumpkiness:command.leave` | OP |
| `/vchat [on\|off]` | Allow public chat while vanished. Off by default. Commands and private messages still work. | `pumpkiness:command.vanish` | OP |
| `/vinteract [on\|off]` | Allow breaking, placing, using blocks and items, and interacting with or attacking entities. Off by default. | `pumpkiness:command.vanish` | OP |
| `/vchest [on\|off]` | Inspect chests without opening them. On by default. | `pumpkiness:command.vanish` | OP |
| `/socialspy [on\|off]` | Monitor PumpkinEss private messages. | `pumpkiness:command.socialspy` | OP |

**OP 3** means operator level 3 or higher. Use exact names or UUIDs for
moderation. Player bans also work for offline players with a logout record.
To ban an IP, use an address or an online player. To lift it, use the address or the exact name or UUID of a player disconnected by the ban. Example commands include
`/tempban Alex 1h30m Repeated spam` and `/tempbanip 192.0.2.1 7d`.
See [ban screens and durations](CONFIGURATION.md#kicks-and-bans).

With `vanish.join_vanished = true`, players with `pumpkiness:command.vanish`
join hidden. Joining or leaving while vanished skips the public announcement.
Use `/leave` after vanishing and `/join` when returning. Both work while hidden
and leave your visibility and session unchanged. They use regular announcements
or Pumpkin's default wording when custom announcements are off. A blank custom
template suppresses the corresponding command. Neither sends a first-join welcome.

Omit `on` or `off` to toggle a setting. These settings apply to your current
vanish session. The action bar shows your settings, temporarily giving way to
private messages and teleport feedback. Silent inspection works even with interactions off. Right-click
a chest, double chest, trapped chest or ender chest for a read-only snapshot.
Reopen it to refresh. To move items normally, use `/vinteract on` and `/vchest off`.

While vanished, equipment changes can briefly show. Native command suggestions and other plugins can still reveal player names.

## World and game modes

Pumpkin also checks the underlying `/gamemode`, `/time` or `/weather` permission.

| Command | What it does | Permission | Default |
| --- | --- | --- | --- |
| `/gm <mode> [player]` | Change game mode by name or number. | `pumpkiness:command.gm` | OP |
| `/gms [player]` | Switch to survival. | `pumpkiness:command.gms` | OP |
| `/gmc [player]` | Switch to creative. | `pumpkiness:command.gmc` | OP |
| `/gma [player]` | Switch to adventure. | `pumpkiness:command.gma` | OP |
| `/gmsp [player]` | Switch to spectator. | `pumpkiness:command.gmsp` | OP |
| `/day` | Set daytime. | `pumpkiness:command.day` | OP |
| `/night` | Set nighttime. | `pumpkiness:command.night` | OP |
| `/sun` | Clear the weather. | `pumpkiness:command.sun` | OP |
| `/rain` | Start rain. | `pumpkiness:command.rain` | OP |
| `/thunder` | Start a thunderstorm. | `pumpkiness:command.thunder` | OP |

<details>
<summary>Command aliases</summary>

| Command | Aliases |
| --- | --- |
| `/sethome` | `/sh` |
| `/home` | `/h` |
| `/delhome` | `/rmhome`, `/removehome` |
| `/warp` | `/warps` |
| `/delwarp` | `/rmwarp`, `/removewarp` |
| `/back` | `/return` |
| `/top` | `/etop`, `/surface` |
| `/tp` | `/etp`, `/to` |
| `/tpa` | `/call`, `/tpask` |
| `/tpahere` | `/callhere` |
| `/tpaccept` | `/tpyes`, `/tpaaccept` |
| `/tpdeny` | `/tpno`, `/tpadeny` |
| `/tpacancel` | `/tpcancel` |
| `/tpaall` | `/etpaall`, `/callall` |
| `/balance` | `/bal`, `/money` |
| `/balancetop` | `/baltop`, `/moneytop` |
| `/pay` | `/sendmoney` |
| `/eco` | `/economy` |
| `/emsg` | `/pm`, `/epm`, `/m`, `/whisper` |
| `/reply` | `/r` |
| `/seen` | `/lastseen`, `/eseen` |
| `/gc` | `/mem`, `/tps` (players only for `/tps`, console keeps Pumpkin’s built-in command) |
| `/ping` | `/latency` |
| `/hat` | `/head`, `/ehat` |
| `/heal` | `/eheal` |
| `/feed` | `/eat`, `/efeed` |
| `/fly` | `/flight` |
| `/god` | `/godmode`, `/tgm`, `/egod` |
| `/enderchest` | `/ec`, `/echest` |
| `/item` | `/eitem`, `/i`, `/ei` |
| `/mob` | `/spawnmob` |
| `/kick` | `/ekick` |
| `/ban` | `/eban` |
| `/whois` | `/ewhois`, `/playerinfo` |
| `/near` | `/nearby` |
| `/invsee` | `/oi` |
| `/vanish` | `/v`, `/evanish` |
| `/socialspy` | `/ss`, `/esocialspy` |
| `/gms` | `/gm0` |
| `/gmc` | `/gm1` |
| `/gma` | `/gm2` |
| `/gmsp` | `/gm3`, `/spec` |
| `/sun` | `/clearweather` |

</details>
