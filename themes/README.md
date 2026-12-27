# Themes of the shop

Vesper reads [`v1/catalog.json`](v1/catalog.json) from the `main` branch when someone opens the theme shop. Each version of Vesper also carries the list as it was on the day it was built, so the shop is never empty. **What is pushed to `main` is live at once, without a new version of Vesper.**

## Add or change a theme

1. Add it to `v1/catalog.json` and **raise `revision` by one**. Vesper ignores a list older than the one it already has.
2. If it has its own background, set `"backdrop": "wallpaper"`, add a drawing to `PAINTERS` in [`scripts/theme-wallpapers.ts`](../scripts/theme-wallpapers.ts) and run `npx tsx scripts/theme-wallpapers.ts <id>`. It writes the picture and puts its name in the catalog.
3. Run `npm test`: it checks the names, the contrast, the files and their fingerprints.
4. Run `npm run dev` to try it. A development build reads the pictures from this folder.

| Field | Values |
| --- | --- |
| `id` | Lowercase letters, digits and `-`. Never reused, and never the one of a built-in theme |
| `names` | One name per language, 40 characters at most. The nine languages of Vesper |
| `bg`, `surface`, `accent` | `#rrggbb`. The accent must be readable on the surface (4.5:1) |
| `sounds` | `verre`, `velours`, `bois`, `retro` |
| `shape` | `portrait`, `square` |
| `home` | `covers`, `console`, `grid`, `minimal`. Leave it out to keep the home screen the player has |
| `outline` | `auto`, `theme`, `game` or `#rrggbb` |
| `frame` | `glow`, `thin`, `flat` |
| `backdrop` | `game`, `soft`, `color`, `wallpaper` |
| `wallpaper` | SHA-256 of the picture, which is also its file name. Only with `wallpaper` |
| `pro` | `true` if keeping the theme needs Vesper Pro. Anyone can try it |

## Rules

- **Never delete or replace a picture** that a published list has shown: someone may still use it. A new drawing gets a new name by itself.
- Pictures are WebP, 2560 × 1440, 3 MB at most, dark enough for white text, and drawn for Vesper. No brand, no game art.
- Stars stay on the start screen of Vesper.
- A theme that a version of Vesper does not understand is left out, and the others stay. A change that every older version would misread goes in a new `v2` folder.
