# Nightreign Companion

Relic planner, damage calculator, run history and in-game overlay for Elden Ring Nightreign, using your own save.

- **Website:** https://georgiyvovk.github.io/nightreign-relic-planner/
- **Windows app:** [Releases](https://github.com/GeorgiyVovk/nightreign-relic-planner/releases)

The app finds your saves in `%APPDATA%\Nightreign` (`NR0000.sl2`, Seamless Co-op `NR0000.co2`). The save is only read, never changed. Everything stays on your device.

## What it does

- **Build:** Nightfarer, vessel and six relic slots with the stats you end up with; presets, including the ones saved in game
- **Relics:** your relic library with filters and search; flags relics the game can't make
- **Builder:** picks six of your relics for the effects you list
- **Damage calculator:** weapons, spells and enemies from the game's data, checked against in-game hits
- **History and Stats:** your runs, teammates, their gear and your Deep of Night rating
- **Overlay:** Nightlord, day timer, Dreglord timer and map on top of the game, and a warning while you carry a weapon with Night's Tide Damage Increased
- **Discord:** status while you play, and run posts to a channel
- **OBS:** a Browser Source row (`http://127.0.0.1:48777/`) with your rating, today's runs and this run's Nightlord
- **Twitch:** the app answers in your chat as you: `!build`, `!rating`, `!stats`, `!nl` (rename or turn off each), and your own commands that show a preset

## Develop

```
npm install
npm run build        # dist/web (website) and dist/app (desktop page)
npm test             # the calculator against values measured in game
npm run app:dev      # run the desktop app (needs Rust)
npm run app:build    # build the Windows installer
```

Every push to `main` builds the website and the Windows app and publishes release `v<version>` (version in `package.json`).

## Credits

Not affiliated with FromSoftware or Bandai Namco. Save reading is ported from [Relic Vault](https://github.com/tonydavis629/nightreign-relic-vault) and [RelicBrowser](https://github.com/metinc/nightreign-relic-browser) (both MIT). Game data is read with [Smithbox](https://github.com/vawser/Smithbox)'s param definitions. Game icons © FromSoftware / Bandai Namco. See [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).

MIT License.
