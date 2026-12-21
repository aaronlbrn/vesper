# Backlog d’audit — Vesper (Vers une release publique & commerciale)

Ce document recense tous les chantiers identifiés lors de l’audit complet qui **n’ont pas encore été traités dans le Lot 1** (sécurité, bugs techniques, lecteur média universel, Xbox UWP, mode Console portable Handheld, auto-updater, refonte de l’onboarding + visite guidée).

**Positionnement cible :** Le meilleur outil Windows pour jouer au PC sur une télé (concurrent « Steam Machine »), avec modes **Bureau seul** et **Console portable (Handheld)** en bonus.  
**Modèle économique visé :** Freemium (gratuit + fonctions Pro par abonnement ou don), 100 % autonome sans serveur relais pour les API tiers.  
**Langues visées (9) :** Anglais (`en`), Espagnol (`es`), Français (`fr`), Allemand (`de`), Chinois (`zh`), Russe (`ru`), Japonais (`ja`), Portugais (`pt`), Italien (`it`).

---

## 1. Bloquants avant lancement grand public (Distribution, Légal & Rebranding)

### A. Légal, droits d’auteur & conformité commerciale
- [ ] **Supprimer les artworks commerciaux embarqués (`src/assets/game_*.jpg` & `maquettes/assets/game_*.jpg`)** : ~3,94 Mo d’images de jeux AAA compilés dans l’installateur alors qu’ils ne servent qu’à l’aperçu navigateur. Remplacer `BROWSER_DEMO_GAMES` par des couvertures SVG/CSS procédurales.
- [ ] **Remplacer les logos PEGI officiels déposés (`src/assets/pegi/*`)** : les SVG portent des marques déposées `TM` / `www.pegi.info`. Remplacer par des pastilles typographiques neutres adaptées à la région (PEGI / ESRB / USK / CERO).
- [ ] **Documents légaux & conformité** :
  - `LICENSE` (ou EULA commerciale / source-available selon stratégie choisie) ;
  - `README.md` de présentation + `SECURITY.md` + `PRIVACY.md` (politique de confidentialité 100 % locale, requise pour la monétisation et les API tierces) ;
  - Écran **À propos & Licences tierces** dans Réglages (polices OFL Sora / IBM Plex Mono, crates Rust, mentions d’attribution IGDB & SteamGridDB).

### B. Confiance Windows, signature & rebranding
- [ ] **Rebranding & vraie icône Vesper** : remplacer `src-tauri/icons/icon.ico` (actuellement 1 seul frame placeholder de 1,4 Ko) par une icône multi-résolutions (`16`, `24`, `32`, `48`, `64`, `128`, `256 px`) reprenant l’identité Vesper (étoile sur l’horizon), et vérifier l’identifiant `com.vesper.tv` + métadonnées `publisher` / `copyright` / `shortDescription` dans `tauri.conf.json`.
- [ ] **Signature de code Windows (suppression de SmartScreen)** :
  - Option commerciale recommandée : **Azure Trusted Signing** (~10 €/mois, signature dans GitHub Actions, réputation SmartScreen immédiate).
  - Configurer les secrets GitHub (`TAURI_SIGNING_PRIVATE_KEY`, `TAURI_SIGNING_PUBLIC_KEY`, `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`) pour activer l’auto-updater en production (`.github/workflows/release.yml` est déjà prêt).
- [ ] **Nettoyage complet à la désinstallation** : supprimer aussi `HKCU\Software\Microsoft\Windows\CurrentVersion\RunOnce\VesperBureau` via un hook NSIS `POSTUNINSTALL`.
- [ ] **WebView2 hors-ligne** : évaluer `minimumWebview2Version` ou bootstrapper embarqué pour vieux PC Windows 10 sans accès réseau.

---

## 2. Internationalisation complète (9 langues)

Langues cibles : **EN, ES, FR, DE, ZH, RU, JA, PT, IT**.

- [ ] **Architecture i18n frontend** :
  - Extraire toutes les chaînes FR codées en dur (`src/index.html`, `src/js/*.js`) vers des dictionnaires `src/locales/{en,es,fr,de,zh,ru,ja,pt,it}.json` avec détection automatique de la langue Windows + sélecteur dans l’onboarding et Réglages.
  - Remplacer le pluriel artisanal `format.js` (`.replace('jeus', 'jeux')`) par `Intl.PluralRules`, `Intl.DateTimeFormat` et `Intl.NumberFormat`.
  - **Découpler la logique de la langue** : ne plus déduire les icônes de notifications à partir de mots français (`inferKindFromMessage` dans `notifications.js`) ni filtrer les messages backend par regex françaises (`ROUTINE` dans `feedback.js`) — utiliser des codes structurés envoyés par Rust.
- [ ] **Clavier virtuel multi-dispositions (`keyboard.js`)** : ajouter QWERTY, AZERTY, QWERTZ, cyrillique (RU) et saisie compatible CJK / IME (ZH, JA).
- [ ] **Architecture i18n backend & API externes** :
  - Localiser les requêtes Steam (`official.rs`, `achievements.rs`) et Microsoft Catalog (`market` / `languages`) selon la langue choisie (au lieu de `french` / `FR` en dur) et supporter ESRB / USK / CERO en plus de PEGI.
  - Localiser `mixer.rs` (`is_generic_connector_name`, `"Sons système"`), `tray.rs`, `hardware.rs` et `stores/manual.rs` (dossiers Bureau / Téléchargements dans les 9 langues via Windows Known Folders `SHGetKnownFolderPath`).
  - Traduire l’installateur NSIS (`languages` dans `tauri.conf.json`) dans les 9 langues.

---

## 3. Monétisation (Modèle Freemium / Pro / Dons)

- [ ] **Définir la frontière Gratuit vs Pro** (suggestion respectueuse des joueurs — cœur gratuit, confort avancé en Pro ou achat unique / abonnement / don) :
  - **Gratuit (le cœur « Steam Machine »)** : bascule Bureau ↔ Télé fiable, mode Bureau seul, mode Handheld de base, tous les launchers PC, menu rapide, son & mixeur, lecteur média universel + paroles, thèmes de base, favoris & collections.
  - **Vesper Pro / Supporter** : profils multi-joueurs illimités, Bilan de l’année exportable/partageable, clips instantanés 4K / réglages avancés, profils d’alimentation / scripts avant-après jeu, packs de thèmes & sons exclusifs, sauvegarde automatique des parties (saves).
- [ ] **Intégration paiement & licences hors-ligne** :
  - Prestataire Merchant-of-Record (ex. **Lemon Squeezy**, **Paddle** ou **Stripe** + **Ko-fi / GitHub Sponsors** pour les dons) gérant TVA internationale.
  - Validation de clé de licence avec **cache signé localement (grace period hors-ligne)** pour ne jamais bloquer un joueur sans Internet dans son salon.

---

## 4. Parité UX Souris / Clavier, Responsive & Grandes Bibliothèques

### A. Compléter la parité Souris & Clavier
- [ ] **Visionneuse de clips/captures (`clips.js`)** : ajouter une barre de contrôles cliquable/tactile (fermer `×`, précédent/suivant, barre de progression vidéo cliquable, ouvrir le dossier, supprimer). Actuellement, une capture d’écran ne peut pas se fermer à la souris.
- [ ] **Détails sur l’accueil (`home-details.js`)** : ajouter un bouton « Retour aux jeux » + support molette pour remonter vers le rail.
- [ ] **Scrolls & sliders à la souris** :
  - Activer le scroll horizontal à la molette + boutons gauche/droite discrets sur le rail de jeux, les onglets de rangées et les onglets de boutiques.
  - Permettre le glisser-déposer (drag) sur les sliders de volume (Son & Musique), et ajouter un glisser-déposer de fichiers `.exe` / `.lnk` / images directement sur Vesper.
- [ ] **Menu contextuel clic droit sur les jaquettes** : Jouer, Favori, Statut, Collection, Image locale, Ouvrir le dossier, Masquer.
- [ ] **Raccourcis & navigation clavier** :
  - Ne plus détourner `Tab` (garder `M` ou `F2` pour Réglages) ; ne plus forcer `btn.blur()` au clic ; ajouter un raccourci `Jeux ↔ Bibliothèque` ; support `Espace` pour lancer ; navigation 2D réelle dans le Hub jeu (`game-hub.js`).
  - Ajouter une **modale d’aide raccourcis (`?` / `F1`)**.
- [ ] **Glyphes dynamiques Clavier/Souris & Nintendo Switch** : afficher les vraies touches (`Entrée`, `Échap`, `F`, `I`…) quand l’utilisateur utilise clavier/souris, ajouter les glyphes Nintendo Switch, et adapter les textes (« bouton PS / Create / Options + Rond ») à la manette réellement connectée.

### B. Responsive, Accessibilité & Performance 500+ jeux
- [x] **Ultrawide 21:9 / 32:9 & petites fenêtres (`960×540`)** :
  - Remplacer `repeat(7, 1fr)` en Bibliothèque par `repeat(auto-fill, minmax(11.5rem, 1fr))` ; centrer les Réglages en ultrawide ; éviter le débordement de l’en-tête en petite fenêtre.
  - Ajouter un réglage **Densité / Taille d’interface** (Compact Bureau / Standard / Salon 10-foot).
- [x] **Virtualisation DOM & performances (500–1 000+ jeux)** :
  - Ne plus mettre tous les jeux PC dans le rail horizontal d’accueil (limiter les rangées d’accueil à 20–30 éléments + carte « Tout voir »).
  - Virtualiser la grille Bibliothèque + ajouter un **saut alphabétique A–Z** et des **filtres combinables** (Statut, Collection, Genre, Durée, Jamais joué) + actions par lot + **Annuler (Undo)** lors du masquage / suppression de collection.
  - Ne plus reconstruire tout le `innerHTML` à chaque déplacement de focus dans `quick-menu.js`, `players.js`, `game-hub.js` (préserve les transitions CSS et évite d’appeler `refreshGlyphs()` sur tout le document à chaque tap).
- [x] **Accessibilité (a11y)** : gérer `aria-hidden` / `inert` sur les 7 modales fermées, respecter `prefers-reduced-motion` aussi dans le JS (`boot.js`, `.animate()`, `behavior: 'smooth'`), renforcer les contrastes sur fonds clairs et dans les paroles, corriger la collision de `z-index` (`rest-screen` vs `notif-stack`, `who-screen` vs `vesper-keyboard`).
- [x] **Image personnalisée locale pour TOUS les jeux** : permettre de choisir une image locale (jaquette / fond / logo) même pour les jeux Steam/Epic/Xbox sans exiger de clé SteamGridDB.

---

## 5. Émulation (reporté volontairement à un lot ultérieur)

- [ ] **Nettoyage & neutralité publique d’`emulation.rs`** : retirer les dossiers personnels (`saves intéressantes`, `nintendo 2`, `modding consoles`, `imazing.backups`, `immich`, `medal`, `apps utiles`, `crack`), les noms de teams warez dans `META_TOKENS`, et évaluer un format de définitions d’émulateurs externe/JSON (évite de coder en dur des noms sensibles juridiquement).
- [ ] **Ajouter RetroArch** + un **émulateur NES** (Mesen / FCEUX — le système NES est actuellement déclaré mais inutilisable) + émulateurs modernes (Xenia, Vita3K, Flycast, Ares).
- [ ] **Vérification BIOS / firmware** : avertir proprement l’utilisateur quand un émulateur échoue faute de BIOS.

---

## 6. Boutiques, Matériel Windows & Fonctionnalités « Killer »

### A. Boutiques & sources supplémentaires (non retenues dans le Lot 1)
- [ ] **itch.io** (`%APPDATA%\itch\db\butler.db`), **Amazon Games** (`GameInstallInfo.sqlite`), **Heroic Games Launcher**, **HoYoPlay**, **Minecraft / Prism Launcher**.
- [ ] **Raccourcis non-Steam** (`shortcuts.vdf`) et fichiers **`.url`** dans les jeux manuels / dossiers surveillés.
- [ ] **Jeux possédés non installés** (option d’affichage grisé avec bouton « Installer »).

### B. Fiabilité matériel Windows & manettes
- [ ] **Confirmation 15 s au premier switch Télé** (« Garder ces réglages ? » avec retour automatique au Bureau si écran noir).
- [ ] **Conflits manettes** : détecter DS4Windows / Steam Input pour éviter le double-input et ne pas bloquer l’accès HID exclusif dans `playstation.rs` ; option pour éviter les collisions du bouton Guide avec Xbox Game Bar / Steam.
- [ ] **Fréquences fractionnaires NTSC (`59.94` / `119.88` Hz)** dans `displays.rs`, et gestion des laptops hybrides Optimus (ne pas garder la dGPU éveillée dans `tv_watch.rs`, filtrer l’encodeur matériel par LUID GPU dans `clips/encoder.rs`).
- [ ] **Clips instantanés** : gérer le changement de sortie audio en cours de partie (`IMMNotificationClient` dans `clips/audio.rs`), synchronisation du pool NV12, avertissement sur Windows 10 < 21H2 (bordure jaune WGC), unifier le dossier par défaut (`Videos\Vesper`).
- [ ] **Audio TV automatique (`audio.rs`)** : améliorer l’appariement HDMI / ampli AVR / barre de son (matching souple au lieu d’égalité exacte du nom EDID).
- [ ] **Réduire les 3 pollers de processus redondants** (`launch.rs`, `play.rs`, `switcher.rs`) en un observateur unique + éviter la mutation forcée `SetWindowLongW` sur les jeux fenêtrés quand non souhaitée (rendre l’option activable par jeu).
- [ ] **Tests de conformité TLS Windows** : activer `rustls-platform-verifier` sur `ureq` pour les PC avec certificats d’entreprise / antivirus, et propager les HTTP 429 de Steam (`official.rs`) vers `covers::global_rate_limiter()`.

### C. Nouvelles fonctionnalités à fort potentiel
- [ ] **Mode Console portable v2 (ROG Ally / Legion Go / Claw)** :
  - Sélecteur de **profil d’alimentation Windows** (Éco / Équilibré / Performances) dans le Centre de contrôle ;
  - **Mode Dock intelligent** : propose automatiquement la bascule Télé lorsqu’un écran externe HDMI/USB-C est branché à la console portable.
- [ ] **Minuteur d’arrêt & « Télécharger puis éteindre »** : éteindre ou mettre en veille après 30 min / 1 h / fin de jeu / fin des téléchargements Steam & Epic.
- [ ] **Sauvegarde automatique des parties (saves)** : copie versionnée locale à la fermeture d’un jeu (ou intégration Ludusavi).
- [ ] **Profils par jeu avancés** : arguments de lancement personnalisés, scripts avant/après jeu (Lossless Scaling, Wallpaper Engine…), profil d’alimentation Windows par jeu.
- [ ] **Diagnostic 1 clic anonymisé** : copier/exporter un rapport propre (OS, GPU, écrans, dernières erreurs sans chemins perso ni clés) pour le support utilisateurs.

---

## 7. Architecture & Dette technique

- [ ] **Unifier la persistance** : migrer les notes perso, statuts de jeu, durées manuelles et préférences d’apparence de `localStorage` WebView2 vers `settings.json` (évite les pertes si le cache WebView2 est vidé et supprime les clés orphelines lors de la suppression d’un joueur).
- [ ] **Découper les fichiers monolithiques** : `emulation.rs` (3 425 L), `covers.rs` (2 706 L), `spotify.rs` (2 498 L), `updates.rs` (2 184 L), `styles.css` (4 224 L) + supprimer les imports circulaires JS et nettoyer les listeners persistants (`boot.js`, polling `ambience.js` quand Spotify/média absent).
- [ ] **Tests & CI** :
  - Ajouter des tests UI pour clavier/souris, Visionneuse de clips, Clavier virtuel, Émulation, mode 0 jeu / 500 jeux ;
  - Marquer `hardware.rs:567` (`lists_real_windows_displays_without_ghost_ports`) en `#[ignore]` pour les runners CI headless ;
  - Ajouter `cargo clippy -- -D warnings` et `cargo audit` dans `.github/workflows/tests.yml`.
