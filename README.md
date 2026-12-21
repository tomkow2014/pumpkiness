<p align="center">
  <img src="assets/pumpkiness.svg" width="490" alt="PumpkinEss">
</p>

<p align="center">
  Homes, warps, payments and staff tools for <a href="https://github.com/Pumpkin-MC/Pumpkin">Pumpkin</a> survival servers.
</p>

<p align="center">
  <a href="https://github.com/tomkow2014/pumpkiness/releases">Download</a> ·
  <a href="COMMANDS.md">Commands &amp; permissions</a> ·
  <a href="CONFIGURATION.md">Configuration</a> ·
  <a href="ECONOMY_API.md">Economy API</a>
</p>

<details>
  <summary>Preview</summary>

  <p align="center">
    <img src="assets/preview.gif" alt="A player saves a home with /sethome base, types /home base and watches the teleport countdown in the action bar.">
  </p>
  <p align="center">
    <img src="assets/gamemode.gif" alt="A player switches to survival mode with /gm 0.">
  </p>
  <p align="center">
    <img src="assets/heal.gif" alt="A player types /heal and the missing hearts refill.">
  </p>
</details>

## Install

1. Download **`pumpkin_ess.zip`** from [GitHub Releases](https://github.com/tomkow2014/pumpkiness/releases) and extract `pumpkin_ess.wasm`. This version targets Pumpkin `0.3.0+26.4-26.70`.
2. Put the file in your server’s `plugins/` folder and start Pumpkin.
3. Approve `fs.write.data` to save plugin data and `sys.info.ram` for the memory report in `/gc`.
4. Run `/pess version` to confirm the plugin loaded.

For [unattended startup](CONFIGURATION.md#unattended-startup), set permissions in `pumpkin.toml`.

## Getting started

As an operator, stand at your spawn point and run `/setspawn`. Use `/setwarp town` to give everyone a destination they can reach with `/warp town`.

| To… | Try |
| --- | --- |
| Save a home and return to it | `/sethome base`, then `/home base` |
| Ask to teleport to a friend | `/tpa Alex` |
| Send a private message | `/msg Alex Meet at spawn?` |
| Pay another player | `/pay Alex 2.50` |
| Browse commands you can use | `/pess help` |

The [command list](COMMANDS.md) covers permissions, aliases, moderation and staff tools.

## Configuration

Edit `plugins/data/pumpkiness/config.toml` and run `/pess reload` as an operator.
See the [configuration guide](CONFIGURATION.md) for teleport settings, chat formatting, translations and more.

Before upgrading, stop the server and back up the entire `plugins/data/pumpkiness/` folder. See [backups and recovery](CONFIGURATION.md#backups-and-recovery).

## Build from source

```sh
rustup toolchain install 1.100.1 --profile minimal --target wasm32-wasip3
cargo +1.100.1 build --locked --release --target wasm32-wasip3
```

The unsigned plugin is written to `target/wasm32-wasip3/release/pumpkin_ess.wasm`.
Run `python3 tools/package.py` to build a ZIP alongside it with the source, license and notices.

## License

[GNU GPL version 3 only](LICENSE) · [Third-party notices](THIRD_PARTY_NOTICES.txt)

PumpkinEss is an independent project
inspired by [EssentialsX](https://github.com/EssentialsX/Essentials).

**Unofficial Minecraft plugin.** PumpkinEss is not affiliated with or endorsed by PumpkinMC, Mojang or Microsoft.
