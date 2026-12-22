# Vesper

**Transformez votre PC Windows en console de salon en un appui manette.**

Vesper est un lanceur 10-foot léger (Tauri v2 + Rust) pensé pour jouer sur une télé depuis son canapé, sur un PC de bureau ou sur une console portable Windows (ROG Ally, Legion Go, MSI Claw).

---

## Ce que fait Vesper

- **Bascule Bureau ↔ Télé en 1 clic (ou bouton PS / Guide)** : change l'écran actif, la résolution, la fréquence (Hz), le HDR et la sortie audio HDMI, puis restaure exactement votre Bureau en quittant.
- **Tous vos jeux au même endroit** : Steam, Epic Games, Xbox / Game Pass, GOG, EA App, Ubisoft Connect, Battle.net, Riot, Rockstar, jeux manuels et émulateurs.
- **Interface 100 % manette (PlayStation & Xbox)** : navigation fluide à distance, clavier virtuel, souris à la manette dans les boutiques et barre lumineuse DualSense synchronisée avec la jaquette.
- **Centre de contrôle par-dessus le jeu** : cartes d'activité (*Session en cours*, *Prochains succès*), mixeur audio par application, musique (Spotify / lecteur Windows), Bluetooth, batterie manette et clips/captures.
- **Suivi complet sans compte obligatoire** : temps de jeu agrégé depuis vos launchers (Steam, GOG Galaxy, Xbox, Playnite, émulateurs), durées estimées (*HowLongToBeat* / IGDB), succès, vue **Stockage** par disque, **Mur des jeux finis** et **Bilan de l'année** exportable en PNG.
- **100 % local et privé** : aucune télémétrie, aucun compte Vesper, vos réglages et clés API optionnelles restent chiffrés sur votre PC.

---

## Installation (Windows 10 / 11)

1. Téléchargez l'installateur `Vesper_x.y.z_x64-setup.exe` depuis la page [Releases](https://github.com/aaronlbrn/vesper/releases).
2. Lancez l'installateur et suivez l'assistant de premier démarrage (Télé de salon, Bureau seul ou Console portable).
3. L'assistant propose d'ouvrir Vesper quand le PC s'allume. C'est éteint par défaut, et se change dans **Réglages → Avancé → Démarrage et fin de partie** : rien, près de l'horloge, en plein écran, ou directement sur la télé. La même page montre comment ouvrir Windows sans mot de passe.

---

## Raccourcis utiles

| Action | Manette | Clavier |
| --- | --- | --- |
| Ouvrir le Centre de contrôle | Bouton **PS** / **Xbox Guide** | `Échap` (depuis l'accueil) |
| Passer sur la Télé / Revenir au Bureau | `PS` / `Guide` (en veille) | `Ctrl + Alt + T` / `Ctrl + Alt + B` |
| Rendre le Bureau, même sans image | Maintenir `PS` / `Guide` 5 secondes, puis relâcher | `Ctrl + Alt + B` |
| Ouvrir la Fiche du jeu | `Bas` (depuis l'accueil) | `I` ou `↓` |
| Favori | `□` / `X` | `F` |
| Rechercher | `L3` (clic du stick gauche) | `/` ou `Ctrl + F` |
| Filtres de la bibliothèque | `R3` (clic du stick droit) | `T` |
| Défiler vite (bibliothèque : de lettre en lettre si triée par nom ; Fiche, réglages) | Stick droit | `Maj + Page préc.` / `Page suiv.` (bibliothèque) |
| Changer d'écran (Jeux, Bibliothèque, Multimédia) | `L1` / `R1` | `Q` / `E` |
| Changer de rangée ou de boutique | `L2` / `R2` | `Page préc.` / `Page suiv.` |
| Garder un clip en jeu | `Create` / `View` deux fois | `Ctrl + Alt + C` |
| Prendre une capture en jeu | Maintenir `Create` / `View` 1 seconde | — |
| Volume dans une application multimédia | `L2` / `R2` | Touches de volume |
| Clavier à l'écran dans une application multimédia | `R3` : ouvrir ou fermer, `Options` : valider | — |
| Télécommande dans YouTube TV | Croix ou stick gauche, `✕` valider, `○` retour, `□` pause | — |
| Ranger l'accueil, les favoris ou le multimédia | Maintenir `✕` / `A` 2 secondes sur une jaquette | Maintenir `Entrée` |
| Réglages | `Options` / `Menu` | `M` |
| Basculer le plein écran | — | `F11` |

---

## Développement

Prérequis : **Node.js 22+**, **Rust (stable)** et **WebView2** (inclus dans Windows 10/11).

```powershell
# Installer les dépendances
npm install

# Lancer en mode développement
npm run dev

# Lancer tous les tests (interface + Rust)
npm test

# Compiler la version release + installateur NSIS
npm run build
```

### Architecture rapide

- `src/` — Interface ES modules sans framework (`js/`, `locales/`, `styles.css`, `index.html`)
- `src-tauri/src/` — Backend Rust / Win32 (écrans, audio, manettes, boutiques, temps de jeu, clips, stockage)
- `tests/` — Tests automatisés de l'interface et de la navigation manette/clavier (`node --test`)
- [CHANGELOG.md](CHANGELOG.md) — Historique des versions

---

## Langues

Vesper prend en charge **9 langues** (détection automatique de la langue système ou choix manuel dans *Réglages → Apparence et ambiance*) :
Français, English, Español, Deutsch, Italiano, Português, Русский, 日本語, 中文.
