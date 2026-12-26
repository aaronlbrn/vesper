# Privacy Policy — Vesper

**Short version:** Vesper has no user accounts, no telemetry, no analytics, and no servers of its own. Your games, playtime, notes, ratings, settings, and captures stay on your PC.

## What stays on your PC

Vesper stores its data locally in `%APPDATA%\com.vesper.tv\` (and your clips/screenshots in the folder you choose):

- Your detected games, collections, favorites, custom artwork, playtime history, notes, and ratings.
- Your display, audio, controller, theme, and accessibility settings.
- Diagnostic logs (`%APPDATA%\com.vesper.tv\logs`), which never leave your PC unless you share them.
- Optional third-party API keys and tokens (SteamGridDB, IGDB, RetroAchievements, Spotify), encrypted locally using Windows DPAPI.

## What Vesper connects to automatically

To display artwork, game details, lyrics, and app updates, Vesper makes direct requests from your PC to public services (your IP address is visible to those services, as with any web request):

- **GitHub Releases** (`github.com/aaronlbrn/vesper`): checks for new Vesper versions (`latest.json`) and downloads signed updates when you choose to update.
- **Steam Store & Steam CDN** (`store.steampowered.com`, `api.steampowered.com`, `steamstatic.com`): fetches public cover art, backdrops, descriptions, trailers, screenshots, reviews, and global achievement percentages for installed games.
- **Microsoft Store / Xbox Game Pass catalog** (`catalog.gamepass.com`, `store-images.s-microsoft.com`): fetches public artwork and Game Pass catalog entries.
- **LRCLIB** (`lrclib.net`): fetches synchronized lyrics for the track currently playing when you open the Music view (sends only track title, artist, album, and duration).

## Optional services (off unless you set them up)

These services are never contacted unless you explicitly enter your own credentials or enable them in Settings:

- **SteamGridDB** (`steamgriddb.com`): fetches covers, hero artwork, and title logos using your own API key.
- **IGDB / Twitch** (`igdb.com`, `id.twitch.tv`): fetches game details, genres, and release dates using your own Client ID and Secret.
- **RetroAchievements** (`retroachievements.org`): reads your achievements for emulated games using your own username and API key.
- **Spotify** (`accounts.spotify.com`, `api.spotify.com`): connects to your Spotify account via OAuth using your own Client ID to browse playlists and control playback.
- **Discord Rich Presence**: talks locally to the Discord desktop app on your PC when enabled in Settings.

## Vesper Pro

Vesper Pro license keys are verified entirely on your PC. Checking or activating a key contacts no server and sends nothing: not your key, not your name, not any identifier for your PC.

- A key contains only the edition, a license number, and an issue date, plus the signature that proves it is genuine.
- Your key is stored in `%APPDATA%\com.vesper.tv\pro.key`, encrypted with Windows DPAPI. Removing the key in Settings deletes this file.

This policy covers the Vesper app. Buying a key takes place outside the app, under the privacy policy of the store or payment provider you use.

## Problem reports

In **Settings → Advanced → Report a problem**, Vesper prepares a local diagnostic summary stripped of your Windows username, e-mail addresses, and API keys. Nothing is sent automatically: you read the report and decide whether to post it on GitHub.

## Changes

If a future version changes what Vesper stores or transmits, this policy will be updated beforehand to describe it.
