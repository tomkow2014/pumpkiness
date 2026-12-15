# PumpkinEss commands

| Commands | Behavior |
| --- | --- |
| `/balance [player]`, `/bal`, `/money` | Check your balance or another online player's balance. |
| `/pay <player> <amount>`, `/sendmoney` | Send money to another online player. Both players receive a receipt. |
| `/balancetop`, `/baltop`, `/moneytop` | Show the ten highest balances, including offline players. |
| `/eco <give\|take\|set> <player> <amount>`, `/economy` | Manage an online player's balance (operator level 2). |
| `/heal [player]`, `/eheal` | Restore maximum health, hunger and saturation (operator level 2). |
| `/feed [player]`, `/eat`, `/efeed` | Refill hunger and saturation and clear exhaustion (operator level 2). |
| `/fly [player]`, `/flight` | Toggle permission to fly in survival or adventure (operator level 2). |
| `/ping [player]`, `/latency` | Check connection latency in milliseconds. |
| `/sethome [name]`, `/home [name]`, `/delhome [name]` | `/sethome` creates the default home once. Use `/sethome home` to move it or `/sethome <name>` to create or move a named home. Bare `/home` visits the default or sole home; otherwise it lists homes. |
| `/warp [name]`, `/setwarp <name>`, `/delwarp <name>` | Visit or list shared warps. Setting or deleting a warp requires operator level 2 by default. |
| `/spawn`, `/setspawn` | Visit the plugin spawn. An operator level 2+ sets it in-game. Beds and vanilla respawn still work independently. |
| `/tpa <player>`, `/tpahere <player>` | Send a request to an online player by name. A player can have one outgoing request or batch at a time. |
| `/tpaccept [player]`, `/tpdeny [player]`, `/tpacancel` | Respond to an incoming request or cancel your outgoing request. Specify the requester when more than one request is pending. |
| `/back` | Return to the origin of your last successful plugin teleport in this login session. |
| `/msg <player> <message>`, `/reply <message>`, `/ignore <player>` | Message one online player by name, reply to the last conversation, or toggle private messages to and from a player. Ignores survive restart. `/tell`, `/w`, and `/r` also work. |
| `/rules`, `/motd` | Show the configured server rules or message of the day. |
| `/gm <mode> [player]` | Change game mode. Accepts `0`–`3`, mode names, or `s`, `c`, `a`, `sp`. Shortcuts: `/gms` (`/gm0`), `/gmc` (`/gm1`), `/gma` (`/gm2`), `/gmsp` (`/gm3`, `/spec`). Each takes an optional player. |
| `/day`, `/night` | Set time using Pumpkin's `/time set` command. |
| `/sun`, `/rain`, `/thunder` | Set weather using Pumpkin's `/weather` command. Use `/weather` directly for its other arguments. |
| `/seen <player>`, `/lastseen` | Show online status or elapsed time since the last recorded logout. History starts when the plugin observes a logout. |
| `/hat [remove]`, `/head` | Swap a single held item with your helmet. Select an empty hotbar slot to remove it. Respects Curse of Binding. |
| `/afk` | Toggle away status. Moving, looking around, interacting, clicking inventory slots, chatting or using another command resets the idle timer and clears AFK. Private messages still arrive and the sender gets an AFK notice. Vanished players' status changes stay private. |
| `/book` | Hold one book you signed to turn it back into a book and quill. Page text is retained; signing information and rich page formatting are removed. |

## Operator tools

These commands default to operator level 2.

| Commands | Behavior |
| --- | --- |
| `/god [player] [on\|off]`, `/godmode`, `/tgm` | Toggle Pumpkin's invulnerability ability in survival or adventure. |
| `/top`, `/surface` | Move to a safe surface in your column. If already at or above it, stay in place without starting a cooldown or changing `/back`. |
| `/tpaall [player]`, `/callall` | Invite everyone to teleport to you or the named host. Each recipient can accept or decline independently. The host can use `/tpacancel` to withdraw the remaining invites. |
| `/vanish [player] [on\|off]`, `/v` | Hide a player for this session, remove them from the tab list, grant flight and invulnerability, block mob targeting events and clear nearby pursuit. |
| `/whois <player>`, `/playerinfo` | Show UUID, dimension, coordinates, game mode, health, food, latency and vanish status. |
| `/socialspy [on\|off]`, `/ss` | Receive copies of delivered plugin private messages for this session. Excludes your own conversations, blocked messages, and messages handled outside the plugin. |
| `/item <item> [amount]`, `/i`, `/ei`, `/eitem` | Give yourself a vanilla item, e.g. `/i oak_log 64`. Requires Pumpkin's `/give` permission. Accepts 1–2304 items, default one. Requires enough empty slots for all stacks; existing stacks are never merged. |
| `/enderchest`, `/ec`, `/echest` | Open your own ender chest. |
| `/near [radius]`, `/nearby` | List nearby players in your dimension, nearest first. Defaults to 200 blocks, maximum 1000. |
| `/editsign [front\|back]` | Open the editor for an unwaxed sign or hanging sign within five blocks. Defaults to the front. |
| `/invsee <player>`, `/oi` | Inspect a visible player's inventory, hotbar, armor and offhand. With `pumpkiness:command.invsee.edit` (operator level 2 by default), left-click to pick up, place or swap whole stacks, press 1–9 to swap with a hotbar slot, or shift-click to take a stack into an empty slot. Self-inspection is read-only. |
| `/mob <mob> [amount]`, `/spawnmob` | Spawn 1–10 mobs above the block in sight within 32 blocks. Requires Pumpkin's `/summon` permission. Example: `/mob cow 2`. |

Leaving vanish restores prior invisibility, flight and god settings. If the
game mode changed, the new mode determines flight and invulnerability.
On stock Pumpkin, equipment can briefly appear after a change. Native command
suggestions and other plugins can still reveal a vanished player's presence.

Player commands use PumpkinEss formatting for simple `/gamemode` changes,
`/time set day|night`, `/weather clear|rain|thunder`, `/give @s <item> [amount]`
and `/item <item> [amount]`. Item shortcuts use `pumpkiness:command.eitem`.
Pumpkin still handles `/item replace`, `/item modify`, weather durations,
game mode selectors and native console commands.

## Shortcuts

`/homes` always lists your homes. `/h` visits a home, `/sh` saves one and
`/rmhome` or `/removehome` deletes one. Use `/warps` to list or visit warps,
`/rmwarp` or `/removewarp` to delete one, and `/return` for `/back`.
`/clearweather` is shorthand for `/sun`.

Use `/call` or `/tpask` for `/tpa`, and `/callhere` for `/tpahere`.
Click a request in chat or use `/tpyes` (`/tpaaccept`) or `/tpno` (`/tpadeny`).
`/tpcancel` cancels an outgoing request. `/pm`, `/m` and `/whisper` send
private messages through `/emsg`.

## Economy

`starting_balance` is a nonnegative whole-dollar amount for new accounts.
The default is `$100`. Accounts are created
on join and follow the player's UUID. Changing the default won't reset balances.
Amounts use up to two decimal places: `/pay Alex 2.50` transfers $2.50.
Payments save both balances together and cannot overdraw. Operators can use
`/eco give Alex 50`, `/eco take Alex 5.25` or `/eco set Alex 0`.

## Permissions

Each command has a Pumpkin permission node `pumpkiness:command.<name>` (for
example, `pumpkiness:command.sethome`). Player `/msg`, `/tell`, and `/w` are
routed through `/emsg` and use `pumpkiness:command.emsg`. Set
`route_private_message_aliases` to `false` to keep Pumpkin's original player
commands; `/emsg`, `/reply` and their own aliases still respect the ignore list.
Pumpkin's own command logging can log private-message command text.
Aliases share the primary command's permission. Game mode, time and weather
shortcuts require operator level 2 by default and also respect the underlying
Pumpkin command's permission checks. For commands such as `/heal [player]`,
the same permission covers self and others. Console users must name a target.

## Teleport behavior

Success messages name the destination, including the actual home, warp or
player name, even after a warmup.

Warmups and cooldowns apply to `/home`, `/warp`, `/spawn`, `/back`, `/top`, and accepted
teleport requests. The timer applies to the player who moves. Movement during
warmup is checked once per server tick and cancels the teleport; turning in place
is allowed. For accepted requests, the destination is the target's position
when the warmup ends. The shared cooldown begins only after a successful
teleport and still applies if the player relogs before it expires.

For an unloaded destination, PumpkinEss asks Pumpkin to load the existing
chunk without generating new terrain. The plugin checks the world and
border, requires a safe full floor block and two air blocks, and centers
the player on the checked block. `/sethome` checks safety before saving;
a failed check leaves the previous home intact. Destinations are checked
again on arrival, and unavailable chunks are rejected.
