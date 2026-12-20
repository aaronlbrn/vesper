# Feuille de route — Vesper (Bascule Bureau ↔ Télé)

Ce fichier assure le suivi du développement de **Vesper**, application légère Windows (Tauri v2 + Rust) dédiée au passage du Bureau au Téléviseur à la manette, compatible avec Steam, Epic Games, Xbox, GOG et Playnite.

Légende : 🔨 en cours · ⏳ à faire · 🙋 attend l'utilisateur · ✅ fait

## En cours

*(Aucune tâche en cours — tout est compilé en release)*

## Prochaines étapes

*(Toutes les étapes prévues sont implémentées — en attente de tests sur matériel réel)*

## Attend l'utilisateur

- 🙋 **Tester le mode Streaming (Sunshine / Moonlight)** : dans *Réglages > Streaming (Moonlight)*, choisir l’écran virtuel, vérifier l’exclusion du Bureau (seuls LG + M27Q reviennent au Bureau) et tester `vesper.exe --stream` / `vesper.exe --desktop` dans Sunshine.

- 🙋 **Tester le menu par-dessus le jeu sur la télé** : lancer un jeu en « fenêtré plein écran », appuyer sur PS (le jeu reste visible), puis ○ (retour au jeu). Vérifier aussi que les boutiques restent cachées au lancement et que l'accueil revient vite en quittant un jeu.
- 🙋 **Tester le bouton PS / Guide pendant un jeu sur le Bureau** : la télé ne doit plus s'allumer, et les réveils ignorés sont notés dans les journaux.
- 🙋 **Tester sur la vraie télé** (rien de ceci n'a été essayé en vrai) : écran de lancement et passage du jeu devant, vibrations et sons des menus, souris à la manette dans les boutiques, volumes par application et sortie du son, mises à jour en direct, clips (à activer dans *Réglages > Clips*) et temps de jeu. Ensuite : fusion de `lot-2-fluidite-et-jeux` dans `main`.
- 🙋 **Tester le Lot 4 avec la vraie télé** (allumée, puis en veille) : Bureau → Télé, son sur la télé, puis retour au Bureau et vérification de la position des écrans.
- 🙋 **Tester le Lot 6** : lancer un jeu depuis le Bureau (modale Télé / Bureau), lancer depuis la Télé (direct sans question), tester la recherche (`/`), les favoris, la vue grille (`G`), les raccourcis `Ctrl+Alt+T` / `Ctrl+Alt+B` et les nouveaux launchers.
- 🙋 **Tester le Lot 5** : ajouter un jeu à la main, analyser un dossier, lancer et fermer un jeu depuis la télé, fermer Vesper avec la croix en mode Télé.
- 🙋 **Tester le Lot 3** :
  1. Lancer [lancer_vesper.bat](lancer_vesper.bat), puis fermer la fenêtre (`×`) ou appuyer sur `B` / `○` : Vesper se met en veille dans la barre des tâches Windows (icône près de l'horloge).
  2. Depuis le bureau Windows, appuyer sur le bouton **Xbox Guide**, le bouton **PS** (DualSense/DualShock) ou le combo **`LB + RB + Menu`** : Vesper bascule automatiquement sur la Télé et s'ouvre en plein écran.
  3. Dans **Réglages > Lancement**, tester le réglage **Démarrer en veille avec Windows** (`--tray`).

## Fait

- ✅ **Sans coupure entre Vesper et le jeu (20/12)** :
  - **Centre de contrôle par-dessus le jeu** ([over_game.rs](src-tauri/src/over_game.rs), [over-game.js](src/js/over-game.js)) : la fenêtre de Vesper devient transparente, rien n'est injecté. ○ et PS ramènent au jeu. En plein écran exclusif, ou si le jeu se réduit, le menu garde son fond.
  - **Boutiques cachées au lancement** ([launch.rs](src-tauri/src/launch.rs)) : l'écran de lancement reste devant jusqu'à la fenêtre du jeu, 25 s au plus si rien ne s'affiche. Sur la télé seulement.
  - **Retour rapide** ([switcher.rs](src-tauri/src/switcher.rs)) : l'accueil revient dès que le jeu se ferme ; s'il redémarre tout seul, il repasse devant.
- ✅ **Corrections du 2e audit (20/12)** :
  - **Quitter depuis l'icône** ([tray.rs](src-tauri/src/tray.rs)) : Vesper reste ouvert si les écrans du Bureau ne reviennent pas.
  - **Échec audible et visible** ([lib.rs](src-tauri/src/lib.rs)) : télé absente au bouton PS, au raccourci ou à l'icône, Vesper fait un son, vibre et affiche le message. Appui ignoré pendant un jeu : un son, au plus toutes les 10 minutes.
  - **Lecteurs vidéo en plein écran** ([running_game.rs](src-tauri/src/running_game.rs)) : ils ne bloquent plus le bouton PS.
  - **Installateur** : `npm run build`, dans `src-tauri/target/release/bundle/nsis`.
  - **Tests** : lancement, passage sur la télé, ajout de jeux et assistant ; lancés par GitHub à chaque envoi ([tests.yml](.github/workflows/tests.yml)).
  - Bibliothèque : plus de plantage quand la console affichée perd son dernier jeu.
- ✅ **Corrections de l'audit (19/12)** :
  - **Fuite de ressources** ([gamepad.rs](src-tauri/src/gamepad.rs)) : l'ancienne lecture des manettes de Windows (`joyGetPosEx`) est retirée, un test surveille qu'elle ne revienne pas.
  - **Bouton PS / Guide pendant un jeu sur le Bureau** : ignoré si un jeu tourne ou remplit l'écran ([running_game.rs](src-tauri/src/running_game.rs)). `Ctrl+Alt+T` et l'icône près de l'horloge marchent toujours.
  - **Journaux** ([logs.rs](src-tauri/src/logs.rs)) : `%APPDATA%\com.vesper.tv\logs`, ouverts depuis *Réglages > Lancement > Ouvrir les journaux*.
  - **Clés chiffrées** ([secrets.rs](src-tauri/src/secrets.rs)) : SteamGridDB et RetroAchievements, converties au premier démarrage.
  - **Code découpé** : un fichier par écran dans [src/js](src/js), les commandes dans [commands/](src-tauri/src/commands/mod.rs). Tests de l'interface et de la navigation à la manette dans [tests/](tests) (`npm test` lance tout).
  - Polices fournies avec Vesper ; durées des morceaux Spotify corrigées.
- ✅ **Confort console (19/12)** :
  - **Clips et captures** ([clips/](src-tauri/src/clips/mod.rs)) : les dernières 30 s à 5 min gardées en mémoire, enregistrées avec Create gardé appuyé ou le bouton PS. Capture de l'écran par Windows et encodage par la carte graphique, sans rien toucher au jeu. Désactivés par défaut.
  - **Temps de jeu** ([play.rs](src-tauri/src/play.rs)) : parties lancées depuis Vesper, plus le total de Steam ; profil, fiche du jeu et tri « Les plus joués ».
  - **Mises à jour en direct** ([updates.rs](src-tauri/src/updates.rs)) : Steam, Epic et Riot. Pour le nouveau lanceur Epic, lecture de son journal ([epic_launcher.rs](src-tauri/src/stores/epic_launcher.rs)) : mises à jour disponibles et état, sans pourcentage. Les autres boutiques n'écrivent rien de fiable sur le PC.
  - **Écran de lancement** ([launch.rs](src-tauri/src/launch.rs)), **souris à la manette** ([pointer.rs](src-tauri/src/pointer.rs)), **vibrations** ([haptics.rs](src-tauri/src/haptics.rs)), **sons des menus** ([sounds.js](src/js/sounds.js)), **volumes par application** ([mixer.rs](src-tauri/src/mixer.rs)).
  - **Fluidité** : accueil par rangées, jaquettes en une seule passe ([covers.rs](src-tauri/src/covers.rs)), copie de secours des réglages.
- ✅ **Lot 6 — Choix Bureau/Télé au lancement, nouveaux launchers, navigation & raccourcis globaux (19/12)** :
  - **Lancement Bureau / Télé** ([lib.rs](src-tauri/src/lib.rs), [app.js](src/js/app.js)) : depuis le Bureau, modale manette/clavier/souris pour choisir *Télé* ou *Bureau* (aucune question si déjà en mode Télé) ; bascule + profil par jeu en une seule passe ; préférence configurable dans *Réglages > Lancement*.
  - **Nouveaux launchers & dossiers surveillés** ([stores/mod.rs](src-tauri/src/stores/mod.rs)) : détection EA App, Ubisoft Connect, Battle.net, Riot Client et Rockstar Games Launcher (sans doublons) ; détection en arrière-plan des nouveaux jeux dans les dossiers surveillés avec badge sur `+ Ajouter un jeu`.
  - **Navigation** ([app.js](src/js/app.js), [index.html](src/index.html)) : recherche instantanée (`/` ou `Ctrl+F`), favoris épinglables, vue **Rail / Grille** (`G`, navigable en 2D à la manette).
  - **Audio, matériel & raccourcis globaux** ([audio.rs](src-tauri/src/audio.rs), [hotkeys.rs](src-tauri/src/hotkeys.rs)) : notification différée quand la sortie HDMI apparaît ou expire, rafraîchissement à chaud du matériel à l'ouverture des réglages, raccourcis `Ctrl+Alt+T` / `Ctrl+Alt+B`.
  - **Release** : compilé en `--release` (`64` tests OK, aucun avertissement).
- ✅ **Lot 5 — Allers-retours fluides & jeux ajoutés à la main (19/12)** :
  - **Allers-retours** ([lib.rs](src-tauri/src/lib.rs)) : la croix rend le bureau, une seule instance, bascule sans figer la fenêtre, plus de bascule surprise depuis le bureau, surveillance du jeu pendant 10 minutes au démarrage.
  - **Jeux sans launcher** ([manual.rs](src-tauri/src/stores/manual.rs)) : ajout d'un `.exe` ou `.lnk`, dossiers surveillés avec validation, jeux masqués, onglet « Ajoutés ».
  - Réglages sans effet retirés de l'interface (notifications, VRR).
  - Vérifications : 39 tests OK, compilation sans avertissement.
- ✅ **Lot 4 — Bascule fiable (19/12)** :
  - **Bon écran** ([displays.rs](src-tauri/src/displays.rs)) : la télé est reconnue par son identifiant matériel et non plus par `\\.\DISPLAYn` ; le résultat est vérifié, et le bureau est remis si la télé ne s'allume pas.
  - **Disposition gardée** ([switcher.rs](src-tauri/src/switcher.rs)) : sauvegarde exacte (position, résolution, Hz, rotation, échelle, HDR), restauration vérifiée et réessayée, copie permanente `last_desktop.json`. La disposition Télé n'est jamais enregistrée dans Windows : un redémarrage ramène le bureau.
  - **Son** ([audio.rs](src-tauri/src/audio.rs)) : option « Son de la télé (automatique) », qui attend le réveil de la sortie HDMI.
  - **Échelle Windows (DPI)** réellement appliquée. Fréquence la plus proche choisie si celle demandée n'existe pas.
  - Vérifications : 21 tests OK, bascule validée par Windows sur les vrais écrans sans l'appliquer (`cargo test -- --ignored --nocapture`).
- ✅ **Lot 3 — Icône barre des tâches Bureau & Réveil au bouton Guide / PS (17/12)** :
  - **System Tray Windows** ([tray.rs](src-tauri/src/tray.rs)) : clic gauche pour ouvrir Vesper, clic droit (*Passer sur la Télé*, *Ouvrir Vesper*, *Rendre le PC au Bureau*, *Quitter Vesper*). Fermer la fenêtre (`×`) ou appuyer sur `B` / `○` réduit proprement Vesper en veille dans le tray.
  - **Démarrage automatique Windows sans droits admin** ([autostart.rs](src-tauri/src/autostart.rs)) : clé utilisateur `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\Vesper` avec `--tray`, activable/désactivable directement depuis **Réglages > Lancement**.
  - **Réveil global à la manette en arrière-plan** ([gamepad.rs](src-tauri/src/gamepad.rs)) : écoute légère (`45 ms`) du bouton **Xbox Guide** (`XInputGetStateEx` ordinal `100`), du bouton **PS** (DualSense/DualShock) et du combo universel **`LB + RB + Menu`** lorsque Vesper est en veille et qu'aucun jeu surveillé ne tourne.
  - Vérifications : `node --check` OK, `12/12` tests unitaires Rust OK, `vesper.exe` compilé sans aucun avertissement.
- ✅ **Lot 2.2 — Bascule moderne `SetDisplayConfig` (CCD) & Étape Sortie Audio dans l'assistant (17/12)**.
- ✅ **Lot 2.1 — Écrans virtuels/déconnectés & Assistant première utilisation (16/12)**.
- ✅ **Intégration SteamGridDB & Lot 2 — Bascule matérielle Windows & Garde anti-plantage (16/12)**.
- ✅ **Correctifs Lot 1.1 — Manettes natives, Vraies jaquettes 16:9 & Icônes officielles (16/12)**.
- ✅ **Lot 1 — Partie Télé native & Connecteurs Steam, Epic Games, Xbox et GOG (16/12)**.
- ✅ **Maquette v3 validée — Direction artistique plein écran 16:9 (16/12)** : archivée dans [maquettes/index.html](maquettes/index.html).

---

## Refonte « console de salon » ✅

- Accueil avec une ligne de jaquettes 2:3, bibliothèque en grille, menu rapide (bouton PS / Guide), profil local.
- L'interface garde les mêmes proportions sur tous les écrans (`html { font-size }` suit la taille de l'écran).
- Images officielles (`official.rs`) : boutique Microsoft et Steam, vérifiées toutes les 6 heures et avec « Actualiser ». SteamGridDB fournit les titres dessinés et les images manquantes. Une image choisie à la main n'est plus remplacée.
- Détails : PEGI, genres, studio, année, description.
- Profil et succès (`achievements.rs`) : fichiers de Steam lus sur le PC, base de l'extension Playnite Achievements (Epic, EA, Xbox, GOG), API RetroAchievements avec le nom et la clé. Dernière version reçue gardée dans `achievements.json`.
- Jeux émulés (`emulation.rs`) : émulateurs et dossiers trouvés sur les disques internes, choix par console dans *Réglages > Émulation*, une catégorie de bibliothèque par console. Pendant la partie, c'est l'émulateur qui est surveillé, pas le dossier du jeu. Images de SteamGridDB uniquement : aucune plutôt qu'une fausse.
- Spotify : lecture, volume et morceau en cours lus dans Windows, sans compte (`media.rs`) ; playlists par l'API Web avec un Client ID personnel et un compte Premium (`spotify.rs`), jeton chiffré par Windows dans `spotify.json`.
- Images de profil prédéfinies (`src/assets/avatars`) ou jaquette d'un jeu.

À tester en vrai : bouton PS pendant un jeu (retour à Vesper, puis « Reprendre »), lisibilité sur la télé.

## Fiabilité et confort à la manette ✅ (compilé, à tester en vrai)

- Bouton PS en appui court ; en mode Télé il ouvre le menu rapide au lieu de refaire la bascule (`gamepad.rs`).
- Réglages de la télé appliqués tout de suite ; l'image attend la fermeture du jeu (`schedule_tv_change`).
- Télé débranchée ou éteinte : retour au Bureau après 9 s, 40 s après une veille du PC (`tv_watch.rs`).
- Suivi des jeux : 7 s de marge à la fermeture, utilitaires ignorés, vraie fenêtre du jeu retrouvée (`running_game.rs`).
- Menu rapide : volume, fermer le jeu, veille et arrêt du PC, batterie de la manette.
- Clavier à l'écran (`keyboard.js`), L1 / R1 entre Jeux et Bibliothèque, restauration du Bureau à la manette.
- Images servies par `vesper-art` au lieu du base64, recherche des jeux en arrière-plan au démarrage.

À tester en vrai : télé éteinte en pleine partie (beaucoup de télés en veille restent « branchées » pour Windows), fermeture d'un jeu, veille du PC, batterie en Bluetooth (la manette ne la donne pas toujours).

## Idées suivantes

- **Succès de plus** : Epic, EA, Xbox et GOG sans passer par Playnite (demande une connexion à chaque compte).
