# Changelog — Vesper

This project follows semantic versioning ([SemVer](https://semver.org/)).

## [Unreleased]

## [1.5.0] — Clearer settings, profile codes, GeForce NOW and the Shop

### New
- **The Shop, a new tab with the best deals of the moment**: next to Media, five great deals fill the screen, one at a time. Go down for the others, row after row: best sellers, ending soon, low prices, big discounts, top rated, then by genre. They are well-reviewed games on sale at Steam and GOG, and the best sellers on sale at Epic Games, with their price, their discount and the end of the offer when the store gives it. Choosing a game compares its price at Steam, GOG and Epic Games, on sale there or not, with the lowest first; choosing a store opens its page: Steam in its app, GOG and Epic Games in your browser. You buy there, never in Vesper, which earns nothing from it. Prices follow the country set in Windows. Games you own are left out, and a game sold in several stores shows once, at the lower price. In some countries, Steam asks not to show the discount of certain games: Vesper then shows only their price. Epic Games has no public list of its sales: they come from [egdata.app](https://egdata.app), an independent site, which does not say what players think of them. Off by default: turn on "Shop" in Settings → Games → Shop and subscriptions to show the tab. While it is off, Vesper does not contact these stores for deals.
- **Uninstall a game right from its page or options**: you no longer have to go through Settings → Games → Storage. Game Hub and Game Options now have an "Uninstall" button for store games, with a confirmation first. Xbox and Microsoft Store games are removed directly from your PC without opening the Xbox app, and Vesper refreshes your library right away.
- **A code for your profile**: in Profile → Players, "Set a Code" protects your profile with 4 digits, to keep brothers, sisters and friends out of your favorites, collections, notes and statuses. Vesper asks for it at startup, when the PC wakes up and when someone picks your profile, with the controller, the keyboard or a finger. A padlock shows which profiles have one. While your profile is locked, the PS or Guide button only offers to put the PC to sleep or shut it down, or takes you back to the open game. After 5 wrong codes, you wait 30 seconds. The first player can remove the code of the others; if they forget their own, "Forgot your code?" asks Windows for the PIN, face or fingerprint of the PC, and without one the code goes away after 24 hours. It is free and optional. Games, clips and settings stay shared, so another profile can still start your games.
- **GeForce NOW**: the games you own that GeForce NOW can start get their own tab in the library, installed or not, with search and favorites. Off by default, in Settings → Games → Shop and subscriptions, where it shows once the GeForce NOW app is on this PC. Games you have not installed yet get "Play on GeForce NOW" next to "Install", and installed ones have it in their options. The game opens in the NVIDIA app and is followed like any other: launch screen, PS button, playtime and TV mode. You need an NVIDIA account, and you sign in in the app. Steam, Epic Games, GOG, Xbox, Ubisoft, EA and Battle.net games are recognized.
- **Nintendo Switch button icons**: with a Switch controller, Vesper now shows its own buttons, such as A on the right, ZL, ZR, + and −, everywhere a button is named, and the controller test draws them where they are. You can also always show them, in white or in color, in Settings → Controller.
- **HoYoPlay games work like those of the other stores**: when one does not start, for example because it needs an update, the launch screen now has a button to open HoYoPlay. The games HoYoPlay knows on this PC but that are not installed show in the "To install" tab, and "Uninstall" opens HoYoPlay, where you remove the game. Petit Planet joins Genshin Impact, Honkai: Star Rail, Zenless Zone Zero and Honkai Impact 3rd.
- **Wuthering Waves and 12 other games with a launcher of their own**: Punishing: Gray Raven, Arknights, Arknights: Endfield, Infinity Nikki, Neverness to Everness, Tower of Fantasy, Girls' Frontline 2, Snowbreak, Duet Night Abyss, NIKKE, Reverse: 1999 and Stella Sora now show in the library once installed, under "Official launcher". Wuthering Waves and Punishing: Gray Raven start directly; if they ask for administrator rights, "Always allow this game" works for them. The others open their launcher, where the controller acts as a mouse to press "Play". When that launcher itself needs administrator rights, Windows blocks the controller there: Vesper tells you beforehand to use a mouse. The copies from Steam and Epic stay with their store.
- **Find a setting in your own words**: a "What do you want to change?" field now sits at the top of the settings. Type "the picture is cut off at the edges", "no sound" or "text too small", and the settings that answer show as you type, with where they live and their current value. Change them right there. Open it with Y / Triangle, with "/" or Ctrl + F, or by moving up from the first category. It works in all nine languages, forgives typos, and stays entirely on your PC: nothing you type is sent anywhere.

### Changed
- **The menus of the Console home screen unroll**: going up, Games, Library, Media and Shop now come down from the top of the screen and push the rows, such as Continue or PC Games, one line lower, where they stay in view. Both are in the middle, one under the other. Going back down folds everything up again. To make room, "Switch to TV" is an icon there.
- **A clearer "Add games" window**: choose the file and Vesper fills in the name, so adding a game takes two presses. The path, arguments, working directory and cover are under "More Options". Games found in your folders now come first, already ticked, and the button says how many it will add. The arrows follow what is on screen, the title and the buttons stay in place while the list scrolls, and there is a single "Close".
- **Clearer settings**: every setting now has one obvious place, and most categories fit on one screen. "Advanced" is gone: what it held now sits with its subject. "General" has the language, where you play, PC startup and sleep, notifications, accounts, backup and updates; "Help" has the guided tour, the setup assistant and problem reports. What happens when a game starts or ends on the TV is in "TV and picture". Lines that open a page now show an arrow, names are plainer, such as "Frame color" instead of "Outline", and explanations are shorter. In each category, what you change most often comes first. "Nightfall" is now called "Reduce blue light in the evening". None of your choices change.

### Fixed
- **Games added to Steam by hand no longer show the pictures of another game**: with a SteamGridDB key, a game such as Red Dead Redemption 2 could get the logo of Skullgirls, and sometimes its cover and background too. Vesper now looks these games up by their name, and replaces the wrong pictures by itself. Those you chose yourself stay.
- **Wired Switch controllers no longer have their buttons mixed up**: on those made by PDP, PowerA, HORI and others, Y acted as A, A as X, the ZL and ZR triggers as − and +, and − and + as the stick clicks. Each button now does what is printed on it, and ZL, ZR and Home work.
- **Installed HoYoPlay games that did not show**: Vesper now looks where HoYoPlay itself keeps the folder of each game, worldwide and Chinese versions alike. The report in the settings also says which ones were found.

## [1.4.0] — Your playtime, your volume and your Rockstar games

### New
- **Your Rockstar games in the "To install" tab**: games the Rockstar Games Launcher has already installed on this PC, such as Red Dead Redemption 2, now show there with their cover, and "Rockstar Games" is one of the stores you can filter by. "Install" opens the launcher, where you start the installation. Rockstar keeps the rest of your library to itself: a game you never installed on this PC does not show. Games bought on Steam or Epic stay with their store.
- **The first start invites you to add beautiful artwork**: a new step explains what a free SteamGridDB key brings, which is missing covers, game logos and the choice of your own pictures. It opens the right page, with the controller as a mouse. Copy your key there, come back, and Vesper takes it from the clipboard and checks it with SteamGridDB: nothing to type. You can skip it and add a key later in Settings → Advanced → Going Further.
- **A countdown before the PC shuts down or restarts**: "Shut Down PC" and "Restart PC" in the Control Center now show five seconds on screen, during which you can cancel or go right away. It replaces the question; with a game open, or over the desktop, Vesper still asks first.
- **A volume for sound effects**: a new bar in Settings → Sound makes the sounds of the menus, startup and achievements louder or quieter, apart from the ambient music. Each step plays at the new volume. At zero, the effects are silent and the music goes on.
- **Enter your playtime for games you added and emulated games**: in the options of the game, "Your game" → "Playtime", type the hours you had already played, such as 40 or 12h30. Your next sessions are added to it, and it counts everywhere Vesper shows or sorts by playtime. Leave it blank to go back to the time Vesper counted. Each player has their own. These hours have no date, so they stay out of the week and the Year in Review.

### Changed
- **On-screen keyboard: L2 / LT now switches to capitals and R2 / RT to symbols**, while L1 / R1 (LB / RB) move the cursor. They have traded places. Over a media app, L2 / R2 no longer change the volume while the keyboard is open.
- **Even lighter in the background**: while you play, or while Vesper waits near the clock, it now reads a PlayStation controller about 25 times per second instead of several hundred, and no longer keeps searching for Xbox controllers that are not there. The PS button answers as before. An Xbox controller you turn on may take up to two seconds to be seen.

### Fixed
- **Every media app you left open can be closed from the Control Center**: opening Stremio after YouTube TV, for example, made Vesper forget the first one, which stayed open with no way to close it. The switcher now has a "Close" line with the name of each media app still open, even behind a game.
- **Installed Rockstar games that did not show**, such as a GTA V installed before the Rockstar Games Launcher existed: Vesper now looks where the launcher itself keeps the folder of each game, and no longer only in the list of programs of Windows. A Rockstar game you added to Steam yourself now shows under Rockstar Games, and no longer as a Steam game. The report in the settings also says which Rockstar games were found.
- **The selection frame no longer gets lost in a game's options**: after opening the library filters, it could stay on an empty spot of the screen while you moved through the options or the settings.
- **Roblox from the Microsoft Store opens in full screen**: it reopened the way it was last closed, so once left in a window, it stayed in one. Vesper now turns on Roblox's own full screen setting each time it starts it. The very first time Roblox opens on a PC, it has no settings yet and may still show in a window.
- **Vesper Pro looks no longer stay on without Vesper Pro**: in Settings → Appearance, choosing the Cinema home screen or a Pro background opened the Vesper Pro page, but left the preview on screen, and it could then be saved with your next choice. You can still preview them; your own look now comes back.

## [1.3.0] — Free games, cloud gaming and your own buttons

### New
- **Xbox Cloud Gaming**, for Game Pass Essential, Premium and Ultimate subscribers: the games of your plan that can be played online get their own tab in the library, with search and favorites. Vesper finds your plan in the Xbox app; without one that includes cloud gaming, nothing shows. Choosing a game opens it full screen in Edge or Chrome, and the controller goes straight to it. The first time, you sign in on Microsoft's own page, with the controller as a mouse if you like. In the Game Pass tab, "Play in the cloud" starts a game without installing it. Microsoft limits the hours per month, depending on the plan. You can hide it in Settings → Games and storage. This is brand new: if a game does not open, tell us on Discord.
- **Choose your music app**, in Music → App: Vesper lists the ones installed on your PC, such as Spotify, Apple Music, Deezer or TIDAL, and the "Open" button starts the one you picked. Spotify still opens behind Vesper; the others come in front, and your controller moves the mouse so you can pick your music. The Music button now also shows when you do not have Spotify.
- **Games given away**: when Epic Games or Steam gives a paid game for a few days, a gift now shows at the top of the screen, next to your profile, with the number of games to get. It opens the list, the first to end coming first, each with its end date. Choosing a game opens its page: Epic in your browser, Steam in its app. Claim it there and it is yours to keep. Games you own are left out; if Vesper does not know yet that you have one, say so with X or □. When there is nothing left, the gift goes away. On the last day it turns orange. A notification tells you about each new game, once, and once more on its last day if you still do not have it, never while you play. Games that are always free, free weekends and add-ons are not shown. You can turn it off in Settings → Games and storage.
- **Choose your own buttons for clips and screenshots**, in Settings → Clips: press the button, the combination or the keyboard shortcut you want, and Vesper recognizes it. One button, several together, a double press or a long press all work, on PlayStation and Xbox controllers alike. Vesper warns you when many games already use that button. The ones you have now do not change, and the Share button of Xbox Series controllers keeps its own setting.
- **The first start shows how to keep a clip or take a screenshot**, and lets you change both right there.
- **Games no store knows now have a picture**: when no cover is found anywhere, SteamGridDB included, Vesper uses the icon of the game's own program, on a background of the same color, with the name of the game below. A real cover takes its place as soon as one is found. Emulated games keep the card with their name, as their program is the emulator.
- **Your own picture as your profile banner**: in Profile → Customize → Banner, "Import" puts any picture from your PC behind your name, and it stays there to pick again if you switch to a game. The new "Position" setting chooses which part of the banner stays in view, for your picture and for the art of your games. It is free, each player has their own, and it follows your settings to another PC.
- **"No cover art found"**: a notification, once per game, takes you straight to where you can choose your own image. It also stays in the Control Center's notifications.

### Changed
- **Discord shows the logo of what you are watching**: YouTube, Netflix, Twitch and the other media apps appear with their own logo, and Vesper in the corner. The websites you add yourself stay off Discord, unless you turn on "Show on Discord" for one of them: your friends then see its name and its own icon.
- **Your friends always see Vesper on Discord**: the setting to replace it with your own Discord application is gone, and an ID you had typed is no longer used.
- **"Show on Discord"** is now a simple switch, in the Notifications settings. If you had chosen "Only games", nothing changes until you turn it off and on again.
- **Vesper stays on screen until your game is there, on the desktop too**: the windows of Steam and the other stores open behind the launch screen, as they already did on the TV. Switch to another application and Vesper steps aside. If the store is waiting for something, Vesper still tells you and takes you to it.
- **The Rockstar Games Launcher opens from Vesper**: when a Rockstar game does not start, the launch screen now has a button to open its launcher, as it already did for the other stores. While that launcher updates itself, Vesper knows it is not your game yet.
- **Steam opens quietly**: when it is closed, starting a Steam game no longer opens its main window. Steam stays near the clock.

### Fixed
- **Netflix and the other media sites open again when Opera or Opera GX is your default browser**: Opera showed its own start page instead of the site. They now open in Edge, where you sign in once; YouTube TV still opens in Opera.

### Legal
- **Privacy policy**: it now covers Xbox Cloud Gaming, which Vesper only asks about when your plan includes it.

## [1.2.1] — Xbox achievements counted right

### Changed
- **Achievements by Game**, in your profile, is now sorted by store: Steam, Xbox and EA first, then the others, with the games of each store from A to Z.

### Fixed
- **Xbox games are no longer shown as 100% complete when they are not**: Xbox does not give the number of achievements of its recent games, and Vesper took the ones you had unlocked for the whole list. It now reads the real total, for your installed and latest games first, and shows your progress as a percentage until it has it.
- **Achievements from GOG Galaxy and Playnite** also count the ones you have not unlocked yet, so a game no longer looks finished too early.
- **The same game in two stores**: Xbox achievements no longer show on the copy from another store, and a game you finished appears only once on your wall.

## [1.2.0] — Theme shop and three new home screens

### New
- **Theme shop**, in Settings → Appearance: each theme changes the covers, the background, the outline and the colors at once. Try one and your real home screen puts it on. While you try it, one button switches between vertical and square covers, another goes through the home screens, Cinema included, and a third opens every background: the game's picture, your screenshots, plain colors, the ones from the other themes, or your own image with Vesper Pro. Then keep it or go back. New themes arrive without updating Vesper.
- **Three new home screens**, in Settings → Appearance. **Console**: one row of covers, with the menus as round icons below. **Grid**: up to 27 games at a glance, the first one large. **Minimal**: the game's picture, its title, and nothing else. All three are free, and a theme can bring its own.
- **New games show up by themselves**: install a game from any store while Vesper is open and it lands first in "Continue", in front of you, with a "New" tag until you start it. No restart, no "Refresh". If you are playing or in another screen, it waits for you to come back to the home screen.
- **EA achievements**: connect your EA account in Profile → Accounts to see the achievements of your EA games, installed or not, and get a notification when you unlock one. You sign in on EA's own page, so Vesper never sees your password. EA offers no official access to them: they may stop showing if EA changes its service.
- **Epic Games achievements without typing your account ID**: Vesper finds the account in the Epic launcher and follows it when you switch. Your Epic profile must be public. You can still type another ID, or stop reading them, in Profile → Accounts.
- **Finished games you no longer have installed**: "Choose a Completed Game" on your wall now also offers the games you own or have played in your stores, installed or not, the most played first. They join your wall and your galaxy, and selecting one lets you install it again or take it off. A game you finished stays on the wall after you uninstall it.
- **Choose the day you finished a game**: Vesper asks when you put it on your wall, and leaving it empty means today. You can change it later in the game's options, or from the wall for a game that is not installed.
- **Playtime of games that are not installed**: the hours counted by Steam, Epic Games, GOG Galaxy, Xbox and Playnite now show in your profile and in the "To install" tab.
- **Amazon Luna**: its games get their own tab in the library, with search and favorites. Off by default, in Settings → Games and storage. Choosing a game opens it full screen in Edge or Chrome and starts it, and the controller goes straight to Luna. You need an Amazon account that includes Luna, and you sign in on Amazon's own page.
- **Square covers**: in Settings → Appearance, covers can be square on Home and in the library. With a SteamGridDB key, Vesper looks for a real square image; otherwise it uses the game's large artwork with its title on top.
- **Outline color**: the frame around whatever you select can follow the theme or the game, or keep a color you choose.
- **Your own wallpaper** behind the home screen and the library, with Vesper Pro.
- **Each player keeps their whole look**: covers, outline, frame, background and colors. The evening theme only changes the colors.

### Changed
- **The first question is now how you play**: desktop PC, handheld console or TV. Each answer leads only to the questions that matter, and a handheld is no longer asked about a TV.

### Fixed
- **Epic Games achievements** show up again: Epic had closed the address Vesper used. Vesper now also tells you when the account ID is wrong or when your Epic profile is private.
- **Xbox achievements**: Vesper said "OpenXBL rejects this Xbox API key" even when the key was good, because it could not read OpenXBL's answer. It now reads it, and only blames the key when OpenXBL really refuses it.
- **Vesper opens much sooner when the PC turns on**: Windows starts its startup apps one after the other, and Vesper could wait up to a minute and a half behind them. It now opens as soon as your session does, and stays in front while the other apps load. If you had already turned this on, Vesper switches by itself.
- **The desktop no longer shows while Vesper opens with Windows**: Vesper's screen covers every display until it is ready. If the TV takes long to wake up, Vesper appears on the current screen meanwhile.
- **Opening Windows without a password**: the guide now says which account to pick and which password to type. A mistake there made Windows show a duplicate account and keep asking for the password, while Vesper said it was done. Vesper now tells you when Windows kept the wrong account.
- **The Vesper Pro page lists only what Pro unlocks**: longer clips, 4K, the evening theme, frame styles, screenshot backdrops, row arrangement, the profile banner and its colors were shown as Pro, though everyone has them for free.
- **Holding a key no longer makes Vesper go wild**: keeping Esc, Q, E or any other shortcut pressed now acts once, instead of opening and closing the menu or changing screens over and over. Arrows, Page Up and Page Down still scroll while held, and holding L2 or R2 in the library now goes through the tabs at a pace you can follow.
- **Music screen when nothing is playing**: the text and the "Open Spotify" button no longer touch the artwork, and the help sentence shows in full.

### Legal
- **Privacy policy**: it now says that Vesper reads your Epic achievements with the account found in the Epic launcher, and how to stop it.
- **Privacy policy**: it now covers EA, which Vesper only contacts once you connect your account.
- **Privacy policy**: it now covers Amazon Luna, which Vesper only contacts once you turn it on.
- **Privacy policy**: it now says that the theme shop reads its list and its backgrounds from GitHub, only when you open the shop or when the background you chose is missing from your PC.

## [1.1.2] — Clips that always save

### Fixed
- **Right-click a game to open its menu**: its page, its options, or arranging the home screen. Right-clicking no longer shows the browser menu with Refresh and Print.
- **A game that cannot start says so at once**, with the reason: a missing file, or the Windows error. Vesper used to wait 25 seconds, then talk about a store that was taking its time.
- **Clips are saved every time**: when the picture or the sound had stopped for a few seconds, for example on the way back to the game, saving the clip never ended and nothing said so. Trimming a clip had the same problem.

### Security
- **SQLite updated** to a version without the known flaw CVE-2026-119375. Vesper uses it to read the libraries of your other launchers.

## [1.1.1] — Clearer privacy and licenses

### Legal
- **More complete privacy policy**: it now lists every service Vesper contacts, including the Microsoft Store catalog, OpenXBL, Epic Games and store image servers, and says that updates download automatically.
- **About page**: the third-party licenses line now points to the full list installed with Vesper.

## [1.1.0] — Test your controller, choose your clips folder

### New
- **Test your controller**: in Settings → Controller, every button lights up when pressed and stays checked, the triggers show how far they go, and each stick tells whether it drifts once you let go of it. Hold B or Circle to leave.
- **Choose where clips are saved**: in Settings → Clips. Existing clips stay where they are and in your gallery. If the drive is unplugged, new clips go to your Videos folder instead of being lost.
- **Low controller battery**: the message now comes with a picture, in the menus, in the Control Center and over games.

### Fixed
- **Buttons no longer vanish on the TV**: the top bar keeps the same buttons after switching to the TV, with a controller too, and the Control Center shows "Return to Desktop" next to your recent games when there is room.

### Legal
- **Clearer license**: what you may do with Vesper and with a Vesper Pro key is now written out in full. The privacy policy explains that a Pro key is checked on your PC only.
- **Third-party licenses** are now installed with Vesper, in `THIRD-PARTY-LICENSES.txt`.

## [1.0.0] — Vesper 1.0

### New
- **Launch options for your games**: add your own arguments, a program or script to open before the game, and another one after it, in the game's Options → Launch. Arguments work for Steam games and for games Vesper starts itself.
- **Trim a clip with the controller**: open a clip, press Menu, choose the start and the end, and save. The result is a new clip, the original stays.
- **Clips for games started outside Vesper**: the last minutes are kept there too, once clips are turned on.
- **Choose how to keep a clip**: double press, long press, or both sticks clicked. On Xbox Series controllers, the Share button can do it too, once turned on in Settings.
- **Recent Xbox controllers pair from the couch**: Vesper now finds Bluetooth Low Energy controllers.
- **The battery of every controller**: with several connected, the Control Center shows each one.
- **Disney+, Prime Video and Canal+** in Multimedia.
- **Sleep after an hour without you** (off by default): Vesper warns you two minutes before, and any button cancels. Never during a game, a video, music or a download.
- **"Resume" first on wake**: if a game was left open when the PC went to sleep, one press takes you back to it.
- **Wake without a keyboard**: Settings → Advanced → Startup and end of game can turn off the Windows password on wake, so a controller is enough to get back to Vesper. Vesper states the risk first, Windows asks for permission once, and the same switch brings the password back.
- **Close a game right from Vesper**: a Close button sits next to Resume (Square / X on a controller), and the top bar of every screen names the open game and closes it. Vesper always asks first.
- **Screen edges and text size at first start**: two short steps, each skipped with one press.
- **"See this game" on the rest screen**: when a picture makes you want to play, press Triangle (Y on Xbox and on the keyboard) to open that game's page. Any other button still brings you back where you were.
- **Nightlight**: in Control Center → Power, your games' pictures play with soft music for 30 minutes to 2 hours. The picture and the music then fade out over the last minute and the PC goes to sleep. Any button stops it.
- **Nightfall** (off by default): from the hour you choose, Vesper's screen slowly gets warmer, its sounds quieter and the DualSense light bar dimmer, over one hour and until 8 AM. Your games are never touched. In Settings → Appearance.
- **Your galaxy**: every game you complete becomes a planet of its own. Its world comes from the genre, its color from the cover, its size from your hours, and a 100% game gets rings. Your five latest planets float around the bear when Vesper starts, and the newest one is born before your eyes. Visit them all from your profile: left and right to travel, L1 / R1 to change year, one press to open the game. Uninstalled games keep their planet, and everything is drawn on your PC.
- **Vesper by touch, on a handheld**: every button hint at the bottom of the screen can now be touched, so a finger is always enough to go back, close or open the options. Hold a finger on a game for its menu: its page, its options, or arranging the home screen. Touching a text field opens Vesper's own keyboard.
- **About page in Settings**: Settings → Advanced → About shows Vesper's version, privacy summary, artwork and data credits, bundled font licenses, and third-party libraries.
- **Vesper Pro (offline one-time license)**: Settings → Advanced → Vesper Pro lets you activate an offline-verified Ed25519 license key (stored encrypted on your PC) to unlock Pro customization, unlimited collections, Year in Review, Clips Pro, Streaming mode, and full export/import. Your Galaxy and all core play features stay free.

### Improved
- **Calmer light**: the rest screen now melts into the home screen when you pick up the controller, with no black flash, and switching screens with L1 / R1 or L2 / R2 no longer dips to black.
- **Night mode covers everything**: the selection frame, the rest screen and the good night screen are softened too.
- **The keyboard sounds like the controller** in the Control Center, dialogs, the tour and every shortcut.
- **Lighter header on the TV**: with a controller, only Search, your profile, the battery and the clock remain.
- **Nothing to set up first**: the services that need a key now sit under "To go further", one page each.
- **Your tastes are kept with your settings**: theme, sounds, sorting, Night mode and recent searches are saved in Vesper's settings file, no longer only in its page.
- **Steadier screens**: a game's page and the Control Center only redraw what changed when an answer arrives late.
- **Step into your game**: on launch, Vesper now moves into the game's large picture instead of stretching its cover. It works the same from the home screen, the Library, a game's page and your media apps.
- **Out of the way while you play**: once a game has filled the screen for half a minute, Vesper stops drawing and gives most of its memory (RAM) back. The PS button answers just as fast.
- **Your playtime moves with you**: exported settings now include the sessions Vesper counted. On the other PC, they are added to those already there.
- **Every press answers**: launching a game has its own sound and vibration again, a game's page opens and closes with its own sounds, a switch goes up when you turn it on and down when you turn it off, and a button with nothing to do here gives a small bump instead of silence.
- **Quieter covers**: the full badge now shows only on the game you are on. The others keep a small sign, a check when finished and a cup at 100%, so the artwork stays visible.
- **A steady home screen**: from one game to the next, the logo, the playtime line and the buttons keep the exact same place. "You left off here" now sits above the logo, right under the covers, and the genre and description come twice as fast when you stop on a game.
- **A smoother home screen on handhelds and modest PCs**: moving from game to game asks far less of the processor, most of all when you hold a direction. The game's color now settles once you stop on it.
- **One place, from the home screen to a game's page**: opening or closing a game's page now glides its logo into place over the same picture, without two titles crossing in mid-air.
- **Softer details**: notifications give a light tap on the controller (silenced at night and during Nightlight), and a game's page top bar now fades smoothly over scrolling cards instead of cutting them with a hard line.
- **Settings move like the rest of Vesper**: they fade in over the home screen with no empty picture in between, and categories and pages slide in the direction you press.
- **Honest estimates**: time left reads "~8 h", no longer "~8 h 07".
- **Easier to touch**: on a handheld, small buttons, tabs, hints and sliders answer over a larger area without being drawn any bigger. When you swipe through your games, the selection follows, so Play always starts a game you can see.
- **Messages that belong to Vesper**: notifications now share the look of the Control Center, in the menus and over your games. They are fully opaque, so the game never shows through the text, and they are much larger over games on a TV or a 4K screen, so you can read them from the couch. Color is kept for what matters: gold for an achievement, amber for a low battery, red for a problem. Reduced motion and high contrast now apply over games too.
- **One bar in the handheld Library**: the button hints no longer run underneath Play, Favorite and Options.

### Fixed
- **An expired Spotify session** is now recognized in every language, not only in French, and asks you to connect again.
- **Imported settings no longer bring programs without asking**: Vesper shows each program, launch argument or network folder the file would add, and you decide. Windows' own tools and programs on another computer are always left out.
- **Playtime survives a power cut**: it is written more safely and has a backup copy, used if the file is ever damaged.
- **The 7-day chart** no longer sticks out of its card in German, Japanese and Chinese, and long lists in a message scroll instead of pushing the buttons off the screen.
- **An empty Library** no longer offers Play, Favorite and Options when there is no game to use them on.
- **Year in Review**: a month never shows more hours than the year's total.
- **"Session #10 on this game"** only appears when Vesper has seen nearly all of your time on that game.
- **The date of your latest achievements** is no longer cut off in your profile.
- **Captures of games with ":" in their name**, such as Armored Core VI: Fires of Rubicon, now show up on the game's page and when you finish playing.
- **Tidier details**: both drives look the same in Storage, the main button of the Add games window is as large as the others, "View All" keeps its margins in the Cinema home screen, and the Metacritic score is written in full.
- **A game's page**: the clock no longer slides off the top when you change game or open a list, the text at the bottom stays readable over every picture, with reduced motion too, and opening then closing it quickly no longer flickers.
- **Writing a note from the home screen** with a controller: the text now shows above the on-screen keyboard instead of behind it.
- **End-of-session card**: Cross (A on Xbox) now only closes the card, it no longer starts the game you just left. While the card is there, its buttons are the only ones shown.
- **Arranging your games**: "Arrange…" no longer overlaps the badge while you hold the button, and the buttons fit on one line.
- **100% games** are counted the same way everywhere in your profile.
- **Brightness and volume by touch** stay where your finger leaves them. They used to drop to the minimum.
- **The rest screen by touch**: the first touch wakes the screen and does nothing else. It used to go straight through to the game underneath, and a second one could start it.
- **Writing a note at the end of a game** by touch or with the mouse: pressing a key of the on-screen keyboard no longer closes the card.
- **"Turn off the controller"** is only offered when a connected controller can be turned off. It always failed with the built-in one of a handheld.

## [0.16.0] — All your playtime, deeper personalization, and a smoother TV experience

### New
- **All your playtime, added up**: a game played on several stores now shows one total. 500 h of Fortnite on Epic and 1,000 h on Xbox make 1,500 h, with the share of each store on the game's page. Hours that two launchers both counted, such as a Ubisoft game started from Steam or Epic, are only counted once.
- **Two more sources**: playtime is also read from the new Epic Games launcher, and from Prism Launcher and MultiMC for Minecraft.
- **Deeper personalization**: pick a custom accent color (ten presets or a hue slider), set an evening theme from 8 pm to 7 am, choose a glowing, thin or flat selection frame, use your own screenshots as the home screen backdrop, hide home rows while arranging, and pick a short startup or replay it from Settings.
- **Profile summary, banner and favorites**: your profile now opens on an at-a-glance summary with a game banner, three favorite games, this week's playtime, recent achievements, and twelve profile colors. Empty profile screens now offer an action to fill them.
- **Notification history and Do Not Disturb**: browse your last 50 notifications in the Control Center, silence non-essential alerts (automatically during full-screen videos), and open what a notification refers to.
- **Hold PS to switch games**: hold the PlayStation button briefly to jump straight to the Switcher, both on Vesper and over a running game.
- **Wake the TV with your controller, and quiet Windows in TV mode**: optionally switch to TV mode when a controller connects (with safeguards for PC wake-up and full-screen desktop apps), and pause Windows pop-up notifications and Sticky Keys while on the TV, restoring your exact settings when you leave.

### Improved
- **Much smoother on modest PCs**: changing games no longer recalculates the whole screen, sounds and cover colors prepare ahead of your first press, the Control Center pre-warms at rest, and oversized game logos and covers are cached in smaller copies in the background.
- **Console-grade Settings**: category icons, the clock and controller battery at the top right, live full-screen theme previews with miniature thumbnails, and grouped Appearance sections.
- **Lighter home screen and clearer header**: shows two key tags by default (configurable to full, short or none), header icons show their name when focused or hovered, and the favorite star always sits in the same corner on a readable badge.
- **Smarter search, compact keyboard and side-panel filters**: titles starting with your query come first, recent searches appear above a slimmer keyboard that leaves results visible, the Library footer shows playtime and last session, and filters slide in from the right with live updates.
- **Focused Control Center and safer closing**: eight default icons for new layouts (keeping any custom layout you already made), one-line labels in Accessories and Power, initials for games without cover art in the Switcher, and "Close game" placed away from "Resume" with a short hold to confirm.
- **Richer game pages and smoother launch**: game pages stay well composed even without achievements, display the clock, slide smoothly from the home screen, and keep the centered launch screen readable over any backdrop.
- **Refined Storage, Year Review and Guided Tour**: Storage removes the duplicate legend to highlight your drives, the Year Review tightens large figures and softens low-resolution art, and the Guided Tour removes duplicate buttons and all-caps titles.
- **A brighter picture behind your games**: on the default home screen, the shade now sits behind the text and lets more light through elsewhere. The picture also slides in from the side you are moving to.
- **Button hints that never move**: they sit at the exact same spot on the home screen, the Library, Settings, a game's page and the Control Center.
- **A calmer Control Center**: larger, brighter pictures, no more capital letters, and the clock stays in place when you open it.
- **One typeface for every number**: times, sizes and durations use Vesper's own font, with digits that keep their width.
- **Finer details**: confirmation windows are now glass, the glow of the selected cover and the shadow of game logos are no longer cut off, dark covers stand out from the background, and long lists fade out instead of stopping short.
- **Storage at a glance**: the chart, its legend and your drives fit on one screen.
- **Smoother on a 4K TV**: opening Settings no longer freezes the picture for almost half a second, and large game logos no longer hold up the home screen.
- **At rest when you are**: left on a screen, Vesper no longer keeps your graphics card and processor busy. The glow of the frame breathes for a few seconds, then stays still.
- **An empty Library with a face**: when no game is found, the Vesper bear naps until there is one.

### Fixed
- **Visual and wording fixes**: removed the dark box behind game logos and the vertical seam in YouTube TV's backdrop, stopped text from being cut mid-letter in large sizes and German, cleared the right column behind the "Session ended" card, moved notifications below the header, fixed "Reduced motion" on glowing borders, corrected the hold-to-arrange hint across all nine languages, allowed the startup screen to appear even without initial focus, and replaced technical error messages with plain language.

## [0.15.0] — A Cinema home screen, and a Control Center of your own

### New
- **Cinema home screen**: the game's picture fills the screen, with small covers at the bottom. Choose it in Settings → Appearance → Home screen look.
- **Your own Control Center**: press △ / Y on its icons to move or hide them. Each player keeps their own. Also in Settings → Appearance.
- **Recompiled games**: Pokémon Pokopia (Recompia), Ocarina of Time (Longshot), Mario Kart World (mkw-recomp) and Majora's Mask (Zelda 64: Recompiled) appear in the Library under "Recomp", once built on your PC. The last two are looked for in your watched folders. Recompia's co-op has its own card, which opens Recompia to host or join.
- **Updates without the desktop**: while an update installs, a Vesper screen stays on your TV until the new version is there, instead of the Windows desktop. You will see it from the next update on.

### Fixed
- **The frame stays on the covers**: moving quickly up or down in the Library no longer sends the frame over the tabs or off the bottom of the screen.

## [0.14.1] — Lighter in the background

### Fixed
- **Much less memory used in the background**: ten seconds after Vesper is minimized or hidden near the clock, it goes to rest and gives its memory back to your games. It still opens at once with the controller.

## [0.14.0] — Change PC without starting over, and a finer console feel

### New
- **Export and import your settings**: in Settings → Advanced, save your settings, players, favorites, notes and pictures to a file, and bring them back on another PC. Your keys are included, protected by a password you choose. The screen, sound and startup of each PC stay as they are.
- **Screen margins**: if your TV cuts off the edges of the picture, bring the four corners back into view in Settings → TV and picture.
- **Uninstall a game** from Storage, with △ / Y. Vesper opens the game's uninstaller or its store, and you confirm there.
- **No game yet**: open Steam, Epic Games, GOG Galaxy or Xbox right from the home screen. If none is installed, a button takes you to Steam.
- **See a setting before you choose it**: themes, sounds and other lists preview live in Settings, and going back restores what you had.
- **DualSense lights**: colors fade smoothly, a low battery pulses amber, and the player and mute lights follow Vesper.

### Changed
- **A finer console feel**: buttons, switches and covers respond to each press, with new menu sounds, softer transitions and a gradual Night Mode.
- **Covers stay in place**: on the home screen and in Media, only the frame moves from game to game. The row slides only when you get close to the edge of the screen.
- **Media opens in your default browser**: Chrome, Edge, Firefox, Brave, Vivaldi or Opera. You sign in once more to each site if it isn't Edge. YouTube TV does the same when the browser can show its TV interface; with Edge or Firefox, it opens in Chrome, Brave, Vivaldi or Opera instead.

### Fixed
- **Updates on a PC you always turn off with Vesper open**: the update is now installed the next time Vesper starts, instead of never.
- **YouTube TV without a browser that can show it**: Vesper says so before you open it, with a button to install Chrome.
- **Resting screen on a handheld and in desktop-only mode**: it was only there on the TV.
- **Game options** open on what you use most. Status, notes and game length come after.

## [0.13.1] — Epic games found again

### Fixed
- **Epic games missing from the library**: on PCs with only the new Epic Games launcher, installed games were not found. Their updates and achievements are back too.

## [0.13.0] — Good night, your own pictures, and screens that slide

### New
- **Good night**: with no game open, Sleep no longer asks a question. A last screen shows what you played today, gives you five seconds to cancel, then fades to black. ✕ / A sleeps right away.
- **Screens slide in** from the side of the button you press: Games, Library, Media, and the store tabs. Quick presses never wait.
- **Media apps open like games**: the cover grows into a full screen in the app's color until the app is in front. If it fails, you can try again from there.
- **Restart the PC** from the Control Center, in Power.
- **Your own pictures**: import a photo as your profile picture, and choose the cover of the sites you add in Media. Logos, photos and screenshots all fit: Vesper makes the cover and the background.
- **Discord status**: a "Download" button under your status takes your friends to the Vesper page.
- **"You left off here" in full screen**: from the home screen, press Down to reach the picture, then ✕ / A. In the Game Hub, it's above the buttons. A click works too.
- **What's new**: after an update, a short message lists its biggest additions, once. "Don't show again" turns it off, and Settings → Advanced turns it back on.
- **PEGI logos** are back for the age rating.

### Changed
- **Library on the TV**: seven covers per row instead of five, two full rows on screen, and a single line of buttons at the bottom.
- **Lighter header on the TV**: "Back to Desktop" is now a simple icon. Music is in the Control Center, and adding a game is in Settings.
- **Control Center**: the name of the chosen icon is written right below it.
- **Hold ✕ / A to rearrange** takes less than a second instead of two.
- **First launch asks before switching to the TV**: once your TV is found, go to it right away or stay on the desktop and finish setting up there.

### Fixed
- **Storage with a controller**: press up from the first game to reach your drives, the chart view and Refresh. X still switches drives.

## [0.12.3] — Discord status, and twenty or so bugs fixed

### New
- **Discord status**, your choice (Settings → Games and storage): Vesper in the menus and then the game, only games, or nothing.
- **Ambient music volume**: set it by ear on first launch, then in Settings → Sound. At zero, the music stops.

### Fixed
- **"You left off here"**: the last picture of your game is now a small thumbnail, on the home screen and in the Game Hub. The game's artwork stays in the background and its trailer is back, so the game's own display no longer mixes with Vesper's menus.
- **"Playing Vesper" goes away when a game starts**: Discord then shows the game itself, with its own status. For an emulated game, which Discord doesn't know, Vesper gives its name and console.
- **Vesper sitting next to the clock** no longer shows on Discord: it only appears when its menus are on screen.
- **Internet behind an antivirus or a company network**: Vesper now follows Windows certificates. Cover art, achievements and updates arrive where they used to fail.
- **Missing cover art and game details**: when Steam asks to slow down, Vesper waits and asks again instead of giving up. A trailer that didn't answer is requested again too.
- **"Resume" in every mode**: the running game is on the home screen on a handheld and on the desktop too. On a handheld, Vesper warns you before opening a second one.
- **Silent clips**: plugging in a headset during a game no longer cuts the sound of your clips.
- **Games installed or removed elsewhere**: the library updates when you come back to Vesper or when the PC wakes up, without "Refresh".
- **Updates**: Vesper checks once a day, not only when it opens. Never during a game.
- **Disk almost full**: the warning appears even if you haven't opened Storage.
- **Low battery**: a single threshold everywhere, 20%.
- **Uninstalling Vesper** also removes its automatic start and the "always allowed" games. An update doesn't touch any of it.
- **Polish and US International keyboards**: `AltGr + C` types "ć" or "©" again. Vesper leaves the keyboard the shortcuts it needs for typing, and says so in Settings.
- **At the end of a list**, holding a direction stops there, and pressing again goes back around. Menus no longer scroll forever.
- **"Where would you like to play?"**: a single "Cancel", and only what you chose for this game instead of "Native Hz · HDR Unchanged". The confirmation window shows which button cancels.
- **Age rating**: a simple badge ("16+") replaces the PEGI logos, which are reserved for publishers.
- **Wording**: correct plurals in every language, less jargon, and the last French words in the other languages are translated.
- **12-hour clock** for US English (9:05 PM).
- **Library and profile**: store tabs fade at the edge instead of being cut off, and the profile list fits on the screen.
- **Storage**: Left no longer closes the page by mistake.

## [0.12.2] — Your own sites in Media, and cover art you can arrange everywhere

### New
- **Media: add your own sites**. The last tile, "Add", asks for an address (`arte.tv` is enough) and suggests a name. The site opens full screen, the controller works as a mouse, and its sign-in is kept separate. △ / Y edits it, □ / X removes it and forgets its sign-in.
- **Media: hide an app** with □ / X. You will find it again in that same last tile. Each player hides their own.
- **On-screen keyboard**: in an address, the big key types a dot instead of a space.

### Fixed
- **Arrange cover art in every row**: "PC Games", "Couch night" and consoles can now be arranged like favorites. The games you move come first, the others stay sorted by name. "Continue" and Game Pass still follow their dates, and Vesper says so instead of doing nothing.
- **While arranging**, L1 / R1 or the right stick picks another game without leaving. You can also reach those after the first 24.

## [0.12.1] — Simple first launch, nine languages and problem reports

### New
- **First launch, controller first**: with no controller connected, the assistant asks you to turn one on, shows which buttons to hold to pair it over Bluetooth, and looks for it by itself. Recent Xbox controllers go through the Windows Bluetooth page, one button away.
- **The home screen no longer waits**: your games appear as soon as Vesper opens, just as they were last time. New ones are searched for in the background, without moving your selection.
- **Xbox controller battery**: its level is shown, with a warning when it is almost empty.
- **Report a problem** (Settings → Advanced): Vesper copies a report with no name, no e-mail and no key, then opens the page where you can paste it. Nothing is sent without you.

### Fixed
- **Vesper speaks your language everywhere**: messages about the controller, the TV, Bluetooth, updates and errors stayed in French in the eight other languages. The icon next to the clock and the Windows dialogs are translated too.
- **Very large size**: the Control Center and the profile no longer run off the screen, in all nine languages.
- **Sound through an amplifier or a soundbar**: Vesper finds the right output even if it isn't named after the TV. If it isn't sure, it asks once and remembers the answer.

## [0.12.0] — Console feel, sleep on the TV and evening music

### New
- **One single cursor**: the same frame across the whole interface, gliding from one item to the next.
- **Arrange things your way**: hold ✕ / A for about 2 seconds on a cover, then move it with the arrows. Works for favorites, collections and media apps. L2 / R2 move the whole row, △ restores the default order, ○ cancels. In Settings → Appearance: favorites first, favorites by name, by date or in your own order. Each player keeps their own layout.
- On the home screen and in Media, a game or an app therefore opens when you **release** the button.
- **Always allow a game**: a game that asks for administrator rights can be allowed once and for all. Vesper offers it before launching, and the Windows prompt, which ignores PlayStation controllers, doesn't come back. You can undo it in the game's Options. For games launched directly, not those from a store.
- **Clips without going through the menu**: in a game, two quick presses on Create / View save a clip, a long press takes a screenshot, and `Ctrl + Alt + C` saves a clip from the keyboard. Until now, the long press saved a clip. If clips are off, a message says so and offers to turn them on right away. The first-launch tour shows the gesture, and the Clips menu reminds you of it.
- **Sleep on the TV, like a console**: the PC goes to sleep and wakes up on the TV, whether sleep comes from Vesper, from Windows or from the PC's button. Closing Vesper gives the desktop back. If Windows no longer sees the TV when waking up, the desktop comes back, then Vesper returns to the TV as soon as it is turned on again, unless the keyboard or mouse has been used in the meantime.
- **Emergency exit with the controller**: on the TV, hold PS / Guide for 5 seconds and release to get the desktop back, even with no picture. The controller vibrates once you have held it long enough.
- The "Open Windows without a password" guide also says whether Windows asks you to sign in again after sleep.
- **Power on**: the first-launch assistant offers to open Vesper when the PC turns on, straight on the TV if there is one. Nothing changes without a "Yes". A guide then shows how to open Windows without a password, and the risk that comes with it: the password is typed in the Windows dialog, never in Vesper. It's all in Settings → Advanced → Startup and end of game, along with "Open without waiting", which removes the delay Windows imposes on apps.
- **Home screen**: the first row is called "Continue" once you have played four games, followed by "PC Games". Under the title: "Yesterday · 12h played". Nothing is written twice anymore, and details appear when you stop on a game.
- **Launching a game**: its cover grows and becomes the launch screen.
- **End of a game**: a large card shows how long you played, your achievements and how much of the story is left. Create plays the clip back, or marks the game as completed. It goes away at your first move.
- **Control Center**: outside a game, it offers to continue the last game or pick another one, and warns you if the controller or a disk is running low. In a game, a single card for the current session.
- **Game Pass**, for subscribers only: Vesper reads your plan in the Xbox app, with no account or key to provide. The PC games it includes have their own tab; new arrivals and departures are on the home screen, with their dates. Vesper warns you when an installed game is about to leave. *Install* opens the game's page in the Xbox app. You can hide it in Settings → Games and storage.
- **"You left off here"**: Vesper keeps the last picture of each game and shows it on the home screen, with your note. It stays on this PC, and can be turned off in Settings → Games and storage.
- **End-of-game note**: □ on the end card writes down where you were, without opening the Game Hub.
- **Game Hub** redesigned: play, your game, about. No more fields to fill in, everything you can change is in Options. L1 / R1 go to the next game, and the status is picked from a list.
- **Failed launch**: the screen stays, says why, and offers to try again or open the launcher.
- **Controller lost during a game**: the message stays until it comes back.
- **First launch** in three questions: "Is this the right TV?", "Can you hear this sound?" and "Open Vesper when the PC turns on?". "Set it up myself" keeps the details.
- **Settings**: 7 categories instead of 11. Streaming, emulation, startup and accounts are in Advanced.
- **Accessibility**: very large size, high contrast, animations, how long messages stay, swapped Cross and Circle.
- **Fewer messages**: favorite, status, rating and timer can already be seen on screen. Only one ordinary message at a time, above the header.
- Dates in plain words: "yesterday", "3 days ago".
- **Evening Music**: from 8 PM to 8 AM, the home screen plays a slower, deeper and quieter ambience, with a few notes of felt piano. During the day, the usual music doesn't change. One fades out while the other comes in. To always keep the same one: Settings → Sound → Evening Music.
- **"Always do this"** in the "TV or Desktop" window: the question is only asked once. Change it in Settings → Advanced → Startup and end of game.
- **Night Mode ends by itself at 8 AM** and gives the volume back, even if the PC was off. During a game or music, it waits. The Control Center shows until when it lasts.
- **Vesper's version** is discreetly written at the bottom of Settings.

### Fixed
- PS then Home also closes the Game Hub, filters, search and batch selection.
- PS during the Year in Review or "Who's Playing?": the menu opens in front, no longer behind.
- Controller connected: no more keyboard key names, from startup and over a game.
- Badges and star at the bottom of the covers: they no longer hide the game's name.
- ○ on the home screen goes back to the first game, then to the first row, instead of opening the Control Center.
- Only the resolutions and refresh rates reported by the screen are offered.
- Messages have the same icon in every language.
- Smooth home screen with many games: with 1,500 games, each move takes 10 ms instead of 56.
- Searching from the home screen finds every game, even if a filter was left on in the Library. In the Library, an empty search offers "Search All Games".
- Closing Vesper when an update is ready installs it without a window, and Vesper no longer reopens by itself. Nothing is installed while the PC is shutting down.
- Pressing Confirm twice in the "TV or Desktop" window no longer causes an error.

## [0.11.0] — Lunar Client, a single Minecraft cover and a game switcher

### New
- **Switcher** (PS button): your last 5 games are there. Picking one closes the running game, after confirmation, and launches the other in the same place.
- **Lunar Client**: its profiles are in the library and launch without going through the Lunar window.
- **Minecraft**: a single cover for every version, from Lunar as well as Prism. *Play* asks which one, last played first. A version marked as a favorite keeps its own cover in that row.
- **"To install"**: a game you own in several stores now has a single cover, and Vesper asks which one should install it. R3 shows only one store.

### Fixed
- Prism Launcher / MultiMC: Vesper finally recognizes that Minecraft is running. Playtime is counted, the launch screen goes away, and the PS button lets you go back to it or close it.
- Prism Launcher / MultiMC: an instance named after its version ("26.3") is shown as "Minecraft 26.3" and finds its artwork, description and lengths.
- Header: the number of active filters no longer pushes the profile picture off the screen.

## [0.10.1] — Keyboard in apps, Epic and GOG games to install

### New
- **On-screen keyboard in media apps**: R3 opens it over Netflix, Stremio or YouTube TV, in your language's layout.
- **Volume**: L2 / R2 change it in YouTube TV, Stremio and websites.
- **"To install"** also shows your Epic Games and GOG games. Epic is read from its launcher, GOG from GOG Galaxy, with no account or key to provide.
- **Discord**: "Playing…" works without any ID to enter, with Vesper's icon.

### Fixed
- Vesper's messages show over games and apps again.

## [0.10.0] — Media with the controller, games to install and a new identity

### New
- **New identity**: a midnight blue controller-bear, a Windows icon that is sharp from 16 to 256 px, and a startup screen where the bear wakes up under the stars. The logo and the name at the top left can be hidden separately in Appearance.
- **"To install" tab**: Steam games you own that aren't on the PC, with no key or account to enter. *Install* opens the Steam window, and progress is shown on the cover. Search finds them too.
- **End-of-evening timer** (Control Center → Power): sleep or shut down after a delay, at the end of the game or of the downloads, with a warning you can cancel.
- **"Media" tab**: YouTube TV, Netflix, Twitch, Plex, Jellyfin… from the header or with L1 / R1, as covers just like games. YouTube TV is controlled with the controller like a remote (D-pad or stick, ✕ confirm, ○ back, □ pause); other sites keep the controller as a mouse.
- **Same buttons everywhere**: L1 / R1 change screen, L2 / R2 change row or store. The A–Z jump moves to the right stick.
- **Header**: icons instead of text, the help at the bottom names the selected button, and the clock is always visible.
- **Controller**: L3 searches, R3 opens the filters, the right stick scrolls fast.
- **"Automatic" text size**: larger in TV mode, normal on the desktop.

### Fixed
- "Play" in the Game Hub always launches the game you are looking at.
- Favorites, covers, statuses and downloads show right away in large libraries.
- Each screen keeps its position; the home screen stays smooth with hundreds of games.
- YouTube TV: sharp thumbnails and videos up to 4K at 60 frames per second, instead of 720p.
- YouTube TV opens in Chrome: Edge showed the desktop site.
- Vesper stays full screen after closing a game or an app from the Control Center.
- Stremio opens full screen and can be controlled with a DualSense over Bluetooth: right stick for the cursor, ✕ click, left stick to scroll, D-pad to choose, ○ back, □ pause, △ full screen. It received nothing from it, even with its own support turned on.
- PS button: *Close* and *Resume* are also offered for installed media apps, and closing Stremio really stops it instead of hiding it next to the clock.
- Media: moving from one cover to the next makes the same sound as in games.
- Stremio opens again: its new version refused a launch option. An app that stops right away is now reported.
- Closing a media app from Vesper no longer touches the browser's other windows.
- Covers cut off in Living Room size, and text left in French in the other languages.

## [0.9.1] — DualSense light bar and "Update" button

### New
- **"Update" button** in the header, to the left of *Switch to TV* / *Return to Desktop*, as soon as a new version is ready. Translated into all 9 languages.

### Fixed
- DualSense light bar: it finally takes the color of the selected cover, with brighter shades, and responds better over Bluetooth.

## [0.9.0] — Nine languages, new PC stores and a lighter app

### New
- **Vesper in 9 languages**: English, Français, Español, Deutsch, Italiano, Português, Русский, 日本語, 中文. The language changes live in *Settings → Appearance and ambience*, and the installer is translated too.
- **On-screen keyboard** in AZERTY, QWERTY, QWERTZ and Cyrillic.
- **Descriptions and achievements in your language** for Steam, Microsoft Store, GOG Galaxy, Xbox and Epic.
- **5 new PC stores**: itch.io, Amazon Games, Heroic, HoYoPlay and Prism Launcher / MultiMC. Shortcuts added by hand in Steam are read too.
- **Automatic updates**, signed, from GitHub.
- **Lighter installer**: the 6 demo pictures are gone (about 4 MB).

## [0.8.0] — Console immersion, storage, playtime from every launcher and automatic full screen

### New
- **PS5-style Control Center**: activity cards in a game (*Current session* and *Next achievements*), switching panels with `L1`/`R1`, and volume sliders you can drag with the mouse.
- **Audio and DualSense**: RGB light bar matching the main color of the selected game (Ambilight), dedicated vibrations (`launch`, `trophy`, `limit`), a soundscape for each game (fading video preview or local `theme.mp3`/`.ogg` music) and small sound details.
- **HowLongToBeat / IGDB lengths**: a built-in table (~420 PC, console and Pokémon games), a more flexible search (editions, Roman numerals), a progress bar comparing time played with the game's length, and status / 100% badges on covers.
- **Rich details without an API key**: controller support, local co-op (*Couch night* row), Metacritic score, Steam reviews, official screenshot gallery (Steam and Microsoft Store) and a trailer player in the Game Hub.
- **Storage**: a dedicated view in Settings with an interactive pie chart for each disk and the local size of each game.
- **Playtime from every launcher**: read-only totals from Steam, GOG Galaxy 2.0 (GOG, Epic, EA, Xbox, Ubisoft, Rockstar), Xbox App, Playnite, Ryujinx and RetroArch.
- **Profile and sharing**: end-of-game summary, PNG export of the Year in Review, personal rating (1–5 ★) and *Completed Games Wall*.
- **Console-like startup**: automatic full-screen launch and an option to **open in the foreground when the PC starts** (`--foreground`) in *Settings → Launch*.

### Fixed
- Smooth navigation in the Game Hub (back to the home screen with `Up` at the top, full access to the bottom with the controller, no scroll jumps during background refreshes).
- Selection borders are no longer cut off on the home screen and in the Library, the Settings title stays fixed with a visible scroll bar, and the direction glyph stands out in the tips.

## [0.7.0] — Desktop and handheld modes, achievements from several stores and reliability
- Desktop-only and handheld modes, a floating quick menu on the desktop, GOG / Epic / Xbox / RetroAchievements achievements, Bluetooth, Discord Rich Presence, auto-updater, a TV safety net, and keyboard and mouse on par with the controller.

## [0.6.0] — Menu over the game and Moonlight streaming
- See-through Control Center over games without injection, a Streaming profile (Sunshine/Moonlight) with its own virtual display, and a complete Game Hub.

## [0.5.0] — Console comfort
- Video clips and screenshots using Windows hardware, playtime tracking, live updates, a volume mixer for each app, vibration, and the controller as a mouse.

## [0.4.0] — Emulation and music
- Emulated game scanner by console, Spotify/GSMTC player with synced lyrics, and the on-demand artwork protocol `vesper-art`.

## [0.3.0] — Several stores and a library
- Detection of Steam, Epic, Xbox, GOG, EA App, Ubisoft, Battle.net, Riot, Rockstar and manual games, watched folders, and a grid Library view.

## [0.2.0] — TV standby and assistant
- Standby in the notification area (`--tray`), wake-up with the PS / Guide button, TV profiles for each game and a first-launch assistant.

## [0.1.0] — First foundations
- The first foundations of Vesper: Desktop ↔ TV switching and a 10-foot launcher for Windows, in Tauri v2 + Rust.
