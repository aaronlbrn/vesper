# Changelog — Vesper

Ce projet suit le versionnement sémantique ([SemVer](https://semver.org/lang/fr/)).

## [0.9.1] — Barre lumineuse DualSense & bouton « Mettre à jour »

### Nouveautés & correctifs
- **Barre lumineuse DualSense** : ajout de `Access-Control-Allow-Origin: *` sur `vesper-art` pour débloquer l'extraction de couleur par jaquette, couleurs LED vives et saturées dédiées (`toLedRgb`), et pause de 20 ms après `LightbarSetup` en Bluetooth.
- **Bouton « Mettre à jour » dans l'en-tête** : affiché juste à gauche de *Passer sur la Télé* / *Rendre au Bureau* dès qu'une nouvelle version est prête (traduit dans les 9 langues).

## [0.9.0] — Internationalisation (9 langues), nouvelles boutiques PC & allègement

### Nouveautés
- **Traduction complète en 9 langues** : Français, English, Español, Deutsch, Italiano, Português, Русский, 日本語, 中文 (1 267 clés vérifiées, changement en direct dans *Réglages → Apparence et ambiance*, installateur NSIS multilingue).
- **Clavier virtuel multi-dispositions** : AZERTY, QWERTY, QWERTZ et Cyrillique avec libellés traduits.
- **i18n backend** : synchronisation de la langue active (`set_app_locale`) pour les métadonnées et succès Steam, Microsoft Store, GOG Galaxy, Xbox et Epic.
- **5 nouvelles boutiques PC + raccourcis non-Steam** : **itch.io**, **Amazon Games**, **Heroic**, **HoYoPlay**, **Prism Launcher / MultiMC** et lecture binaire de `shortcuts.vdf` (Steam).
- **Auto-updater GitHub Releases** : pipeline de signature minisign configuré pour les mises à jour automatiques.

### Nettoyage & allègement
- Suppression des 6 images AAA de démo (~4 Mo retirés de l'installateur, remplacées par des couvertures SVG générées).
- Nettoyage de `emulation.rs` (retrait des dossiers personnels et tokens de scène) et ajout du `README.md`.

## [0.8.0] — Immersion console, stockage, temps de jeu multi-launchers & plein écran auto

### Nouveautés
- **Centre de contrôle PS5** : Cartes d'activité en jeu (*Session en cours* et *Prochains succès*), changement de tiroirs au `L1`/`R1` et curseurs de volume glissables à la souris.
- **Audio & DualSense** : barre lumineuse RGB synchronisée avec la couleur dominante du jeu sélectionné (Ambilight), retours haptiques dédiés (`launch`, `trophy`, `limit`), ambiances sonores par jeu (aperçu vidéo en fondu ou musique locale `theme.mp3`/`.ogg`) et micro-détails sonores.
- **Durées HowLongToBeat / IGDB** : table intégrée (~420 jeux PC, console et Pokémon), recherche assouplie (éditions, chiffres romains), jauge de progression temps joué vs durée et badges de statut / 100 % sur les jaquettes.
- **Données riches sans clé API** : compatibilité manette, coop locale (rangée *Soirée Canapé*), note Metacritic, avis Steam, galerie de captures officielles (Steam & Microsoft Store) et lecteur de bande-annonce dans la Fiche.
- **Stockage** : vue dédiée dans les Réglages avec camembert interactif par disque et taille locale de chaque jeu.
- **Temps de jeu multi-launchers** : agrégation en lecture seule depuis Steam, GOG Galaxy 2.0 (GOG, Epic, EA, Xbox, Ubisoft, Rockstar), Xbox App, Playnite, Ryujinx et RetroArch.
- **Profil & partage** : bilan de sortie de partie, export PNG du Bilan de l'année, notation personnelle (1–5 ★) et *Mur des jeux finis*.
- **Démarrage console** : lancement automatique en plein écran + option **Ouvrir au premier plan au démarrage du PC** (`--foreground`) dans *Réglages → Lancement*.

### Correctifs ergonomiques
- Navigation fluide dans la Fiche (retour à l'Accueil avec `Haut` en haut de fiche, accès au bas complet à la manette, pas de saut de défilement lors des rafraîchissements en arrière-plan).
- Bordures de sélection non coupées sur l'Accueil et la Bibliothèque, titre des Réglages fixe avec barre de défilement visible, et glyphe directionnel mis en évidence dans les astuces.

## [0.7.0] — Modes Bureau/Portable, succès multi-boutiques & fiabilité
- Modes Bureau seul et Console portable (Handheld), menu rapide flottant sur le Bureau, succès GOG / Epic / Xbox / RetroAchievements, Bluetooth, Discord Rich Presence, auto-updater, filet de sécurité télé et parité clavier/souris.

## [0.6.0] — Menu par-dessus le jeu & Streaming Moonlight
- Centre de contrôle transparent par-dessus les jeux sans injection, profil Streaming (Sunshine/Moonlight) avec écran virtuel dédié et Fiche de jeu complète.

## [0.5.0] — Confort console
- Clips vidéo et captures matériels Windows, suivi du temps de jeu, mises à jour en direct, mixeur audio par application, vibrations et souris à la manette.

## [0.4.0] — Émulation & Musique
- Scanner de jeux émulés par console, lecteur Spotify/GSMTC avec paroles synchronisées et protocole d'illustrations à la demande `vesper-art`.

## [0.3.0] — Multi-boutiques & Bibliothèque
- Détection Steam, Epic, Xbox, GOG, EA App, Ubisoft, Battle.net, Riot, Rockstar, jeux manuels, dossiers surveillés et vue Bibliothèque en grille.

## [0.2.0] — Veille Télé & assistant
- Veille dans la zone de notification (`--tray`), réveil par bouton PS / Guide, profils télé par jeu et assistant de premier démarrage.

## [0.1.0] — Base initiale
- Premières fondations de Vesper : bascule Bureau ↔ Téléviseur et lanceur 10-foot Windows en Tauri v2 + Rust.
