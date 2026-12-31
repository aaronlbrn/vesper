# Privacy Policy — Vesper

**Short version:** Vesper has no user accounts, no telemetry, and no analytics. Its only server is its website. Your games, playtime, notes, ratings, settings, and captures stay on your PC.

## What stays on your PC

Vesper stores its data locally in `%APPDATA%\com.vesper.tv\` (and your clips/screenshots in the folder you choose):

- Your detected games, collections, favorites, custom artwork, playtime history, notes, and ratings.
- Your display, audio, controller, theme, and accessibility settings.
- Diagnostic logs (`%APPDATA%\com.vesper.tv\logs`), which never leave your PC unless you share them.
- Optional third-party API keys and tokens (SteamGridDB, IGDB, RetroAchievements, OpenXBL, Spotify) and your EA sign-in, encrypted locally using Windows DPAPI.

## What Vesper connects to automatically

To display artwork, game details, lyrics, and app updates, Vesper makes direct requests from your PC to public services (your IP address is visible to those services, as with any web request):

- **GitHub Releases** (`github.com/aaronlbrn/vesper`): checks for new Vesper versions (`latest.json`) shortly after launch and then regularly, and downloads signed updates automatically in the background.
- **GitHub, for the theme shop** (`raw.githubusercontent.com/aaronlbrn/vesper`): reads the list of themes and their backgrounds when you open the shop, and downloads the background you chose if it is missing from your PC. These are plain file downloads: nothing about you or your games is sent.
- **Steam Store & Steam CDN** (`store.steampowered.com`, `api.steampowered.com`, `steamstatic.com`): fetches public cover art, backdrops, descriptions, trailers, screenshots, reviews, and global achievement percentages for installed games.
- **Games given away** (`store-site-backend-static.ak.epicgames.com`, `store.steampowered.com`, `api.steampowered.com`): reads the public lists of the games Epic Games and Steam give away, a few times a day. Only a country and a language are sent: no account, nothing about you or your games. To stop it, turn off "Free games" in Settings → Games → Shop and subscriptions.
- **The Shop** (`store.steampowered.com`, `api.steampowered.com`, `catalog.gog.com`, `gamesdb.gog.com`, `playvesper.app`, and the image servers of Steam, GOG, and Epic Games): reads the lists of games on sale when you open the Shop tab, then at most a few times a day. Only a country and a language are sent, then the number or the title of the few deals shown in large, to find their logos, and the title of a deal you choose, to compare its price in these stores: no account, nothing about you or your games. Epic Games has no public list, so its deals and prices come from [egdata.app](https://egdata.app), an independent site, through Vesper's own website, hosted by Cloudflare: egdata never sees your PC, and Vesper keeps no record of these requests. It is off by default; turn "Shop" on or off in Settings → Games → Shop and subscriptions.
- **Microsoft Store / Xbox Game Pass catalog** (`catalog.gamepass.com`, `store-images.s-microsoft.com`): fetches public artwork and Game Pass catalog entries. With a plan that includes it, also reads the public list of Xbox Cloud Gaming games.
- **Xbox Cloud Gaming** (`play.xbox.com`): opened only when you start a game there, in Edge or Chrome, in a browser profile kept for it. You sign in with Microsoft on that page, and Vesper never reads your account or your password. What you do there is covered by Microsoft's own privacy policy.
- **Microsoft Store catalog** (`displaycatalog.mp.microsoft.com`): looks up some games by title to find their public artwork and details (sends the game's title, and your language and region).
- **Image servers of your stores** (such as Epic Games, GOG, Xbox, and itch.io): loads the cover art and achievement icons of your games, from the addresses given by those stores.
- **Epic Games** (`store.epicgames.com`): reads the achievements of your installed Epic games, if you use Epic on this PC. Vesper finds your Epic account ID in the files of the Epic launcher and sends only that ID, the game, and your language: no password, no sign-in. To stop it, choose "Stop reading Epic achievements" in Profile → Accounts, or enter another account ID there.
- **LRCLIB** (`lrclib.net`): fetches synchronized lyrics for the track currently playing when you open the Music view (sends only track title, artist, album, and duration).

## Optional services (off unless you set them up)

These services are never contacted unless you explicitly enter your own credentials or enable them in Settings:

- **SteamGridDB** (`steamgriddb.com`): fetches covers, hero artwork, and title logos using your own API key. During the first start, "I copied my key" reads the clipboard once: only text that looks like a key is sent to SteamGridDB, to check it.
- **IGDB / Twitch** (`igdb.com`, `id.twitch.tv`): fetches game details, genres, and release dates using your own Client ID and Secret.
- **RetroAchievements** (`retroachievements.org`): reads your achievements for emulated games using your own username and API key.
- **OpenXBL** (`xbl.io`): reads your Xbox achievements using your own API key. OpenXBL is an independent service, not run by Microsoft.
- **EA** (`myaccount.ea.com`, `accounts.ea.com`, `signin.ea.com`, `service-aggregation-layer.juno.ea.com`): reads the list of your EA games and their achievements once you connect your account. You sign in on EA's own page, in a separate window: Vesper never sees your password. It only keeps the cookies that hold your sign-in, encrypted on your PC and never included in an export of your settings. Signing out in Vesper deletes them.
- **Spotify** (`accounts.spotify.com`, `api.spotify.com`): connects to your Spotify account via OAuth using your own Client ID to browse playlists and control playback.
- **Amazon Luna** (`luna.amazon.com` and its country sites, `m.media-amazon.com`): when turned on in Settings, reads the public list of Luna games and their pictures. No account is used for this. Starting a game opens its page in Edge or Chrome, in a browser profile kept for Luna: you sign in with Amazon there, and Vesper never reads your account or your password. What you do on that page is covered by Amazon's own privacy policy.
- **GeForce NOW** (`api-prod.nvidia.com`, `img.nvidiagrid.net`): when turned on in Settings, reads NVIDIA's public list of games and their pictures. The whole list is read, then compared with your games on your PC: NVIDIA is not told which games you own, although your PC downloads the pictures of those shown. No account is used for this. Games start in the GeForce NOW app, where you sign in: Vesper never reads your NVIDIA account or your plan. What you do in that app is covered by NVIDIA's own privacy policy.
- **Discord Rich Presence**: talks locally to the Discord desktop app on your PC when enabled in Settings. The websites you add yourself are never shown, unless you turn on "Show on Discord" for one of them: Discord then gets the name you gave it and the address of its icon, which Vesper reads on the site when you open it.

## Vesper Pro

Vesper Pro license keys are verified entirely on your PC. Checking or activating a key contacts no server and sends nothing: not your key, not your name, not any identifier for your PC.

- A key contains only the edition, a license number, and an issue date, plus the signature that proves it is genuine.
- Your key is stored in `%APPDATA%\com.vesper.tv\pro.key`, encrypted with Windows DPAPI. Removing the key in Settings deletes this file.

This policy covers the Vesper app. Buying a key takes place outside the app, under the privacy policy of the store or payment provider you use.

## Problem reports

In **Settings → Help → Report a problem**, Vesper prepares a local diagnostic summary stripped of your Windows username, e-mail addresses, and API keys. Nothing is sent automatically: you read the report and decide whether to post it on GitHub.

## Changes

If a future version changes what Vesper stores or transmits, this policy will be updated beforehand to describe it.
