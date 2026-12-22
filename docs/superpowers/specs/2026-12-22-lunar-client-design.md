# Lunar Client dans Vesper

Validé le 22/12/2026, puis revu le jour même : une seule jaquette Minecraft et un choix de version.

**But :** jouer à Minecraft via Lunar Client depuis le canapé, dans la version voulue, sans voir le lanceur.

## Comportement
- Une seule jaquette « Minecraft » pour toutes les versions, de Lunar comme de Prism. *Jouer* demande laquelle, la dernière jouée en premier ;
  si une version tourne déjà, *Jouer* y ramène.
- Les versions restent séparées dans l'onglet de leur lanceur et en sélection multiple. Seule dans une rangée (favori) ou une recherche,
  une version se lance directement.
- Un profil Lunar = une version, boutique « Lunar Client ». Un profil au nom d'origine affiche sa version exacte
  (« Minecraft 1.8.9 », « Minecraft 26.3 »), avec « (vanilla) » pour un profil vanilla. Un profil renommé garde son nom.
- Images, description et durées de Minecraft, comme pour Prism.
- Lancement : `Lunar Client.exe --launch <id du profil>`, lanceur ouvert ou fermé.
- Le lanceur reste derrière l'écran de lancement. Vesper attend plus longtemps avant « Le lanceur attend peut-être… ».
- Le jeu suivi est le `javaw.exe` du dossier `.lunarclient` : l'accueil revient quand Minecraft se ferme, même si Lunar reste ouvert.
- La 1.8 de Lunar perd sa fenêtre sans se terminer quand Windows lui demande de se fermer : Vesper la termine après le délai habituel.
- La liste vient d'une copie de `.lunarclient\db\profiles.db`. Rien n'est écrit chez Lunar, les comptes ne sont pas lus.

## Limites
- Lunar garde un profil par grande version : la jaquette lance la version choisie dans Lunar.

## Approches
1. Un profil = une jaquette : un seul appui, mais sept fois la même image sur l'accueil. Essayée, puis abandonnée.
2. Lancer Java sans Lunar : casserait la connexion et les mises à jour.
3. **Une seule jaquette avec un choix de version, option `--launch` de Lunar (retenue)** : un appui de plus, accueil lisible.

## Étapes
1. `stores/lunar.rs` : lecture des profils, titres, cible de lancement ; enregistrement et recherche sous « Minecraft ».
2. `launch.rs` : Lunar reconnu comme lanceur, attente plus longue.
3. Essais réels en 1.8.9 et 26.3, journal des changements.
