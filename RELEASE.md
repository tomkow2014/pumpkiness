# PumpkinEss 0.3.0 release checklist

Target stock Pumpkin `0.3.0+26.4-26.70`. A disposable Pumpkin server loaded the release Wasm and two Java bots completed a payment.

## Before sharing the Wasm

- [ ] Follow the [install instructions](README.md#install) on a fresh, unpatched server. Check that PumpkinEss loads and creates its config and locale.
- [ ] Join with an operator and a regular player. Try homes, warps, accepting and cancelling a teleport, paying another player, messaging and ignoring.
- [ ] Check that the regular player cannot inspect inventories, use Social Spy, vanish or moderate through commands or aliases. Repeat with Auth and Permissions if advertising compatibility.
- [x] Recover a damaged snapshot and interrupted journal on Pumpkin. Both balances and the saved home survived.
- [ ] Restart and check warps and mutes. Confirm custom messages survive a reload.
- [ ] Try several payments with a populated player file and watch for lag. Include a five-minute [snapshot](CONFIGURATION.md#backups-and-recovery) in the test.
- [ ] Build from the release tag using the [build instructions](README.md#build-from-source). Run `python3 tools/package.py` and attach `pumpkin_ess.zip`. If distributing the Wasm separately, link the matching archive alongside it. Mention the tested Pumpkin build and [vanish limitations](COMMANDS.md#moderation) in the release notes.

## Before submitting to PumpkinMarket

- [ ] Use the existing [icon](assets/icon.png), an accurate category and description, and genuine gameplay screenshots if included. Link the [README](README.md) and [command list](COMMANDS.md).
- [ ] Explain `fs.write.data` for plugin storage and `sys.info.ram` for `/gc`. Mention that staff can monitor routed private messages and that IP-ban associations are stored locally.
- [ ] Disclose any external reporting and provide an opt-out if used. Justify and disclose any file access outside the plugin data folder.
- [x] Package the [GPL license](LICENSE), [third-party notices](THIRD_PARTY_NOTICES.txt), Rust notices and matching plugin source with the Wasm.
- [x] Confirm asset sources. The developer recorded the gameplay previews and used a generated PumpkinEss logo.
- [ ] Check the listing against [PumpkinMarket’s branding terms](https://market.pumpkinmc.org/terms) and include the [Minecraft disclaimer](https://www.minecraft.net/en-us/usage-guidelines).
- [ ] List a monitored support email or Discord on both the developer profile and plugin page. Aim to reply within five business days, including for free plugins.

PumpkinMarket reviews submissions for functionality, stability, originality and accurate listings. Check the submission form for file size and image limits, which were unverified in this review.

[Review guidelines](https://market.pumpkinmc.org/guidelines) · [Developer agreement](https://market.pumpkinmc.org/developer-terms) · [Marketplace terms](https://market.pumpkinmc.org/terms)
