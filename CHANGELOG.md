# Changelog — Vesper

Ce projet suit le versionnement sémantique ([SemVer](https://semver.org/lang/fr/)).

## [0.12.3] — Statut Discord, et une vingtaine de défauts réglés

### Nouveautés
- **Statut Discord** au choix (Réglages → Jeux et stockage) : Vesper dans les menus puis le jeu, seulement les jeux, ou rien.
- **Volume de la musique d'ambiance** : il se règle dès le premier démarrage, à l'oreille, puis dans Réglages → Son. À zéro, elle se tait.

### Correctifs
- **« Vous en étiez là »** : la dernière image de la partie est une petite vignette, à l'accueil et dans la Fiche. L'image du jeu reste en fond et sa bande-annonce revient : l'affichage du jeu ne se mêle plus aux menus de Vesper.
- **« Joue à Vesper » s'efface quand un jeu démarre** : Discord montre alors le jeu lui-même, avec son propre statut. Pour un jeu émulé, que Discord ne connaît pas, Vesper donne son nom et sa console.
- **Vesper rangé près de l'horloge** ne s'affiche plus sur Discord : il n'apparaît que quand ses menus sont à l'écran.
- **Internet derrière un antivirus ou en entreprise** : Vesper suit maintenant les certificats de Windows. Jaquettes, succès et mises à jour arrivent là où elles échouaient.
- **Jaquettes et fiches manquantes** : quand Steam demande de ralentir, Vesper attend et redemande, au lieu d'abandonner. Une bande-annonce qui n'a pas répondu est redemandée elle aussi.
- **« Reprendre » dans tous les modes** : le jeu ouvert se retrouve à l'accueil sur une console portable et au Bureau. Sur une console portable, Vesper prévient avant d'en ouvrir un deuxième.
- **Clips muets** : brancher un casque pendant une partie ne coupe plus le son des clips.
- **Jeu installé ou retiré ailleurs** : la bibliothèque se met à jour en revenant dans Vesper ou au réveil du PC, sans « Actualiser ».
- **Mises à jour** : Vesper les cherche une fois par jour, et plus seulement à l'ouverture. Jamais pendant un jeu.
- **Disque presque plein** : l'alerte arrive sans avoir ouvert Stockage.
- **Batterie faible** : un seul seuil partout, 20 %.
- **Désinstaller Vesper** retire aussi son ouverture automatique et les jeux « toujours autorisés ». Une mise à jour, elle, ne touche à rien.
- **Clavier polonais ou US international** : `AltGr + C` écrit de nouveau « ć » ou « © ». Vesper laisse au clavier les raccourcis dont il se sert pour écrire, et le dit dans les Réglages.
- **Au bout d'une liste**, une direction maintenue s'arrête, un nouvel appui fait le tour. Les menus ne défilent plus sans fin.
- **« Où voulez-vous jouer ? »** : un seul « Annuler », et seulement ce qui a été choisi pour ce jeu au lieu de « Hz natifs · HDR Inchangé ». La fenêtre de confirmation montre le bouton qui annule.
- **Âge conseillé** : une pastille simple (« 16+ ») remplace les logos PEGI, réservés aux éditeurs.
- **Textes** : plus de « 3 jeu(x) masqué(s) », des nombres justes dans chaque langue, moins de jargon, et les derniers mots français des autres langues traduits.
- **Horloge** sur 12 heures pour l'anglais des États-Unis (9:05 PM).
- **Bibliothèque et profil** : les onglets de boutiques s'effacent au bord au lieu d'être coupés net, et la liste du profil tient dans l'écran.
- **Stockage** : Gauche ne ferme plus la page par erreur.

## [0.12.2] — Vos sites dans le multimédia, et des jaquettes à ranger partout

### Nouveautés
- **Multimédia : ajouter vos sites**. La dernière case, « Ajouter », demande une adresse (`arte.tv` suffit) et propose un nom. Le site s'ouvre en plein écran, la manette sert de souris, et sa connexion est gardée à part. △ / Y le modifie, □ / X le retire et oublie sa connexion.
- **Multimédia : masquer une application** avec □ / X. Elle se retrouve dans la même dernière case. Chaque joueur masque les siennes.
- **Clavier à l'écran** : dans une adresse, la grande touche tape un point au lieu d'un espace.

### Correctifs
- **Ranger les jaquettes dans toutes les rangées** : « Jeux PC », « Soirée Canapé » et les consoles se rangent maintenant comme les favoris. Les jeux déplacés passent devant, les autres restent classés par nom. « Continuer » et le Game Pass suivent toujours leurs dates, et Vesper le dit au lieu de ne rien faire.
- **Pendant le rangement**, L1 / R1 ou le stick droit choisissent un autre jeu, sans ressortir. On atteint aussi ceux qui viennent après les 24 premiers.

## [0.12.1] — Premier démarrage simple, neuf langues et signaler un problème

### Nouveautés
- **Premier démarrage, manette d'abord** : sans manette reliée, l'assistant demande d'en allumer une, montre les boutons à maintenir pour l'associer en Bluetooth et la cherche tout seul. Les manettes Xbox récentes passent par la page Bluetooth de Windows, qu'un bouton ouvre.
- **L'accueil n'attend plus** : vos jeux s'affichent dès l'ouverture, tels qu'ils étaient la dernière fois. La recherche des nouveaux se fait derrière, sans déplacer votre choix.
- **Batterie des manettes Xbox** : son niveau s'affiche, avec une alerte quand elle est presque vide.
- **Signaler un problème** (Réglages → Avancé) : Vesper copie un rapport sans nom, sans e-mail et sans clé, puis ouvre la page où le coller. Rien ne part sans vous.

### Correctifs
- **Vesper parle votre langue partout** : les messages sur la manette, la télé, le Bluetooth, les mises à jour et les erreurs restaient en français dans les huit autres langues. L'icône près de l'horloge et les fenêtres de Windows sont traduites aussi.
- **Très grande taille** : le Centre de contrôle et le profil ne sortent plus de l'écran, dans les neuf langues.
- **Son sur un ampli ou une barre de son** : Vesper trouve la bonne sortie même si elle ne porte pas le nom de la télé. S'il hésite, il demande une fois et retient la réponse.

## [0.12.0] — Feeling console, veille sur la télé & musique du soir

### Nouveautés
- **Un seul curseur** : le même cadre dans toute l'interface, qui glisse d'un élément à l'autre.
- **Ranger comme on veut** : maintenir ✕ / A environ 2 secondes sur une jaquette, puis la déplacer avec les flèches. Marche pour les favoris, les collections et les applications multimédia. L2 / R2 déplacent la rangée entière, △ remet l'ordre par défaut, ○ annule. Dans Réglages → Apparence : favoris en premier, favoris par nom, par date ou dans votre ordre. Chaque joueur garde sa disposition.
- À l'accueil et dans Multimédia, un jeu ou une application s'ouvre donc quand on **relâche** le bouton.
- **Toujours autoriser un jeu** : un jeu qui demande les droits administrateur peut être autorisé une fois pour toutes. Vesper le propose avant de le lancer, et la fenêtre de Windows, qui ignore les manettes PlayStation, ne revient plus. Se retire dans les Options du jeu. Pour les jeux lancés directement, pas ceux d'une boutique.
- **Clips sans passer par le menu** : en jeu, deux appuis rapides sur Create / View gardent un clip, un appui long prend une capture d'écran, et `Ctrl + Alt + C` garde un clip au clavier. L'appui long enregistrait un clip jusqu'ici. Si les clips sont éteints, un message le dit et propose de les activer sur-le-champ. La visite du premier démarrage montre le geste, et le menu Clips le rappelle.
- **Veille sur la télé, comme une console** : le PC s'endort et se réveille sur la télé, que la veille vienne de Vesper, de Windows ou du bouton du PC. Fermer Vesper rend le Bureau. Si Windows ne voit plus la télé au réveil, le Bureau revient, puis Vesper retourne sur la télé dès qu'elle est rallumée, sauf si le clavier ou la souris a servi entre-temps.
- **Sortie de secours à la manette** : sur la télé, maintenir PS / Guide 5 secondes puis relâcher rend le Bureau, même sans image. La manette vibre quand c'est assez long.
- Le guide « Ouvrir Windows sans mot de passe » dit aussi si Windows redemande la connexion à la sortie de veille.
- **Allumage** : l'assistant de premier démarrage propose d'ouvrir Vesper quand le PC s'allume, directement sur la télé s'il y en a une. Rien ne change sans un « Oui ». Un guide montre ensuite comment ouvrir Windows sans mot de passe, avec le risque que cela comporte : le mot de passe se tape dans la fenêtre de Windows, jamais dans Vesper. Tout se retrouve dans Réglages → Avancé → Démarrage et fin de partie, avec « Ouvrir sans attendre », qui supprime le délai que Windows impose aux applications.
- **Accueil** : la première rangée s'appelle « Continuer » dès quatre jeux joués, puis viennent les « Jeux PC ». Sous le titre : « Hier · 12 h de jeu ». Plus rien n'est écrit deux fois, et les détails arrivent quand on s'arrête sur un jeu.
- **Lancer un jeu** : sa jaquette grandit et devient l'écran de lancement.
- **Fin de partie** : une grande carte montre la durée, les succès et ce qu'il reste de l'histoire. Create revoit le clip, ou marque le jeu comme terminé. Elle s'efface au premier geste.
- **Centre de contrôle** : hors jeu, il propose de continuer le dernier jeu ou d'en choisir un autre, et prévient si la manette ou un disque arrive au bout. En jeu, une seule carte pour la partie en cours.
- **Game Pass**, pour les abonnés seulement : Vesper lit la formule dans l'application Xbox, sans compte ni clé à donner. Les jeux PC qu'elle contient ont leur onglet ; les nouveautés et les départs sont à l'accueil, avec leur date. Vesper prévient quand un jeu installé va partir. *Installer* ouvre la page du jeu dans l'app Xbox. Se masque dans Réglages → Jeux et stockage.
- **« Vous en étiez là »** : Vesper garde la dernière image de chaque partie et la montre à l'accueil, avec votre note. Elle reste sur ce PC, et se coupe dans Réglages → Jeux et stockage.
- **Note de fin de partie** : □ sur la carte de fin écrit où vous en étiez, sans ouvrir la Fiche.
- **Fiche du jeu** refaite : jouer, votre partie, à propos. Plus aucun champ à remplir, tout ce qui se modifie est dans Options. L1 / R1 passent au jeu voisin, et le statut se choisit dans une liste.
- **Lancement raté** : l'écran reste, dit pourquoi, et propose de réessayer ou d'ouvrir le lanceur.
- **Manette perdue en jeu** : le message reste jusqu'à son retour.
- **Premier démarrage** en trois questions : « Cette télé est-elle la bonne ? », « Entendez-vous ce son ? » et « Ouvrir Vesper quand le PC s'allume ? ». « Régler moi-même » garde le détail.
- **Réglages** : 7 catégories au lieu de 11. Streaming, émulation, démarrage et comptes sont dans Avancé.
- **Accessibilité** : très grande taille, contraste renforcé, animations, durée des messages, inversion de Croix et Rond.
- **Moins de messages** : favori, statut, note ou minuteur se voient déjà à l'écran. Un seul message ordinaire à la fois, au-dessus de l'en-tête.
- Dates dites simplement : « hier », « il y a 3 jours ».
- **Musique du soir** : de 20 h à 8 h, l'accueil joue une ambiance plus lente, plus grave et plus discrète, avec quelques notes de piano feutré. En journée, la musique habituelle ne change pas. L'une s'efface pendant que l'autre arrive. Pour garder toujours la même : Réglages → Son → Musique du soir.
- **« Toujours faire ce choix »** dans la fenêtre « Télé ou Bureau » : la question n'est posée qu'une fois. Se change dans Réglages → Avancé → Démarrage et fin de partie.
- **Le mode nuit s'arrête tout seul à 8 h** et rend le volume, même si le PC était éteint. Pendant un jeu ou une musique, il attend. Le Centre de contrôle montre jusqu'à quand il dure.
- **Version de Vesper** écrite discrètement en bas des Réglages.

### Correctifs
- PS puis Accueil ferme aussi la Fiche, les filtres, la recherche et la sélection par lot.
- PS pendant le Bilan de l'année ou « Qui joue ? » : le menu s'ouvre devant, plus derrière.
- Manette branchée : plus aucun nom de touche du clavier, dès le démarrage et par-dessus un jeu.
- Badges et étoile en bas des jaquettes : ils ne cachent plus le nom des jeux.
- ○ à l'accueil revient au premier jeu, puis à la première rangée, au lieu d'ouvrir le Centre de contrôle.
- Seules les résolutions et fréquences annoncées par l'écran sont proposées.
- Les messages ont la même icône dans toutes les langues.
- Accueil fluide avec beaucoup de jeux : à 1 500 jeux, chaque déplacement prend 10 ms au lieu de 56.
- Chercher depuis l'accueil trouve tous les jeux, même si un filtre était resté dans la Bibliothèque. Dans la Bibliothèque, une recherche vide propose « Chercher dans tous les jeux ».
- Quitter Vesper quand une mise à jour est prête l'installe sans fenêtre, et Vesper ne se rouvre plus tout seul. Rien ne s'installe pendant que le PC s'éteint.
- Appuyer deux fois sur Valider dans la fenêtre « Télé ou Bureau » ne provoque plus d'erreur.

## [0.11.0] — Lunar Client, une seule jaquette Minecraft & sélecteur de jeux

### Nouveautés
- **Sélecteur** (bouton PS) : vos 5 derniers jeux s'y trouvent. En choisir un ferme le jeu ouvert, après confirmation, et lance l'autre au même endroit.
- **Lunar Client** : ses profils sont dans la bibliothèque et se lancent sans passer par la fenêtre de Lunar.
- **Minecraft** : une seule jaquette pour toutes les versions, de Lunar comme de Prism. *Jouer* demande laquelle, la dernière jouée en premier. Une version mise en favori garde sa propre jaquette dans cette rangée.
- **« À installer »** : un jeu présent dans plusieurs boutiques n'a plus qu'une jaquette, et Vesper demande laquelle l'installe. R3 n'affiche qu'une boutique.

### Correctifs
- Prism Launcher / MultiMC : Vesper reconnaît enfin que Minecraft tourne. Le temps de jeu est compté, l'écran de lancement s'efface, et le bouton PS permet d'y revenir ou de le fermer.
- Prism Launcher / MultiMC : une instance nommée d'après sa version (« 26.3 ») s'affiche « Minecraft 26.3 » et trouve ses images, sa description et ses durées.
- En-tête : le nombre de filtres actifs ne pousse plus l'image de profil hors de l'écran.

## [0.10.1] — Clavier dans les applications, jeux Epic et GOG à installer

### Nouveautés
- **Clavier à l'écran dans les applications multimédia** : R3 l'ouvre par-dessus Netflix, Stremio ou YouTube TV, dans la disposition de votre langue.
- **Volume** : L2 / R2 le règlent dans YouTube TV, Stremio et les sites.
- **« À installer »** montre aussi vos jeux Epic Games et GOG. Epic est lu dans son lanceur, GOG dans GOG Galaxy, sans compte ni clé à donner.
- **Discord** : « Joue à… » fonctionne sans identifiant à saisir, avec l'icône de Vesper.

### Correctifs
- Les messages de Vesper s'affichent de nouveau par-dessus les jeux et les applications.

## [0.10.0] — Multimédia à la manette, jeux à installer & nouvelle identité

### Nouveautés
- **Nouvelle identité** : un ours-manette bleu nuit, une icône Windows nette de 16 à 256 px et un écran de démarrage où l'ours s'éveille sous les étoiles. Le logo et le nom affichés en haut à gauche se masquent séparément dans Apparence.
- **Onglet « À installer »** : les jeux Steam possédés mais absents du PC, sans clé ni compte à saisir. *Installer* ouvre la fenêtre de Steam, la progression s'affiche sur la jaquette. La recherche les trouve aussi.
- **Minuteur de fin de soirée** (Centre de contrôle → Alimentation) : veille ou arrêt après un délai, à la fin du jeu ou des téléchargements, avec un avertissement annulable.
- **Onglet « Multimédia »** : YouTube TV, Netflix, Twitch, Plex, Jellyfin… depuis l'en-tête ou avec L1 / R1, en jaquettes comme les jeux. YouTube TV se pilote à la manette comme avec une télécommande (croix ou stick, ✕ valider, ○ retour, □ pause) ; les autres sites gardent la souris à la manette.
- **Mêmes boutons partout** : L1 / R1 change d'écran, L2 / R2 change de rangée ou de boutique. Le saut A–Z passe sur le stick droit.
- **En-tête** : icônes à la place des textes, l'aide du bas nomme le bouton choisi, l'horloge reste toujours visible.
- **Manette** : L3 cherche, R3 ouvre les filtres, le stick droit défile vite.
- **Taille des textes « Automatique »** : plus grande en mode Télé, normale au Bureau.

### Correctifs
- « Jouer » dans la Fiche lance toujours le jeu de la Fiche.
- Favoris, jaquettes, statuts et téléchargements s'affichent tout de suite dans les grandes bibliothèques.
- Chaque écran garde sa position ; l'accueil reste fluide avec des centaines de jeux.
- YouTube TV : vignettes nettes et vidéos jusqu'en 4K à 60 images par seconde, au lieu de 720p.
- YouTube TV s'ouvre dans Chrome : Edge affichait le site pour ordinateur.
- Vesper garde son plein écran après la fermeture d'un jeu ou d'une application depuis le Centre de contrôle.
- Stremio s'ouvre en plein écran et se pilote avec une DualSense en Bluetooth : stick droit pour le curseur, ✕ clic, stick gauche pour défiler, croix pour choisir, ○ retour, □ pause, △ plein écran. Il ne recevait rien d'elle, même avec sa propre prise en charge activée.
- Bouton PS : *Fermer* et *Reprendre* sont proposés aussi pour les applications multimédias installées, et fermer Stremio l'arrête vraiment au lieu de le cacher près de l'horloge.
- Multimédia : passer d'une jaquette à l'autre fait le même son que dans les jeux.
- Stremio s'ouvre de nouveau : sa nouvelle version refusait une option de lancement. Une application qui s'arrête aussitôt est maintenant signalée.
- Fermer une application multimédia depuis Vesper ne touche plus aux autres fenêtres du navigateur.
- Jaquettes coupées en taille Salon, et textes restés en français dans les autres langues.

## [0.9.1] — Barre lumineuse DualSense & bouton « Mettre à jour »

### Nouveautés
- **Bouton « Mettre à jour »** dans l'en-tête, à gauche de *Passer sur la Télé* / *Rendre au Bureau*, dès qu'une nouvelle version est prête. Traduit dans les 9 langues.

### Correctifs
- Barre lumineuse de la DualSense : elle prend enfin la couleur de la jaquette choisie, avec des teintes plus vives, et répond mieux en Bluetooth.

## [0.9.0] — Internationalisation (9 langues), nouvelles boutiques PC & allègement

### Nouveautés
- **Vesper en 9 langues** : Français, English, Español, Deutsch, Italiano, Português, Русский, 日本語, 中文. La langue se change en direct dans *Réglages → Apparence et ambiance*, et l'installateur est traduit aussi.
- **Clavier à l'écran** en AZERTY, QWERTY, QWERTZ et cyrillique.
- **Descriptions et succès dans votre langue** pour Steam, Microsoft Store, GOG Galaxy, Xbox et Epic.
- **5 nouvelles boutiques PC** : itch.io, Amazon Games, Heroic, HoYoPlay et Prism Launcher / MultiMC. Les raccourcis ajoutés à la main dans Steam sont lus aussi.
- **Mises à jour automatiques**, signées, depuis GitHub.
- **Installateur plus léger** : les 6 images de démonstration sont retirées (environ 4 Mo).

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
