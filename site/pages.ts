// Les pages de playvesper.app, en anglais et en français. Les mots de l'interface viennent de src/locales

export const LANGS = ['en', 'fr'] as const;
export type Lang = (typeof LANGS)[number];
export type Page = 'home' | 'guide';

export const ORIGIN = 'https://playvesper.app';
export const PATHS: Record<Lang, Record<Page, string>> = {
  en: { home: '/', guide: '/install/' },
  fr: { home: '/fr/', guide: '/fr/installer/' }
};

const REPO = 'https://github.com/aaronlbrn/vesper';
const DISCORD = 'https://discord.gg/B9BWJZh6dk';
const HOST = 'Cloudflare, Inc., 101 Townsend Street, San Francisco, CA 94107, USA';

/** Les écrans du premier démarrage, dans l'ordre, et pour qui ils s'affichent */
const STEPS = [
  ['mode', 'pc tv handheld'],
  ['pad', 'pc tv'],
  ['pair', 'pc tv'],
  ['tv', 'tv'],
  ['switch', 'tv'],
  ['sound', 'tv'],
  ['edges', 'tv'],
  ['reading', 'pc tv handheld'],
  ['music', 'pc tv handheld'],
  ['capture', 'pc tv handheld'],
  ['power', 'tv'],
  ['power-pc', 'pc handheld']
] as const;
type Step = Exclude<(typeof STEPS)[number][0], 'power-pc'>;
type Pair = [title: string, text: string];

interface Texts {
  other: string;
  nav: { guide: string };
  download: string;
  home: {
    title: string; description: string; h1: string; lead: string; need: string; how: string; shot: string;
    ways: Pair[];
    library: { h2: string; text: string[]; alt: string };
    control: { h2: string; text: string; alt: string };
    hub: { h2: string; text: string; alt: string };
    more: { h2: string; items: Pair[] };
    price: Pair[];
    last: Pair;
  };
  guide: {
    title: string; description: string; h1: string; lead: string;
    get: { h2: string; text: string; discord: string; alt: string; cap: string };
    open: { h2: string; text: string[]; heading: string; first: string; more: string; second: string; run: string; stop: string; caps: [string, string] };
    setup: { h2: string; text: string[]; alt: string; caps: string[] };
    ask: { h2: string; text: string; who: string; list: string; prev: string; next: string; count: string; ways: Record<'pc' | 'tv' | 'handheld', string>; steps: Record<Step, Pair> };
    play: { h2: string; text: string; keys: Pair[]; after: string };
    help: { h2: string; items: Pair[]; more: string; ask: string };
  };
  foot: { privacy: string; code: string; discord: string; report: string; legal: string };
}

const keys = (...names: string[]) => `<span class="nb">${names.map((name) => `<kbd>${name}</kbd>`).join(' ')}</span>`;

/** Les boutons de manette, dessinés comme dans Vesper (src/js/glyphs.ts) */
const GLYPHS = {
  options: '<rect x="6.4" y="2.4" width="11.2" height="19.2" rx="5.6"/><path d="M9.4 9.3h5.2M9.4 12h5.2M9.4 14.7h5.2"/>',
  circle: '<circle cx="12" cy="12" r="9.6"/><circle cx="12" cy="12" r="5.5"/>',
  menu: '<circle cx="12" cy="12" r="9.6"/><path d="M8.2 9.2h7.6M8.2 12h7.6M8.2 14.8h7.6"/>',
  b: '<circle cx="12" cy="12" r="9.6"/><path d="M9.3 7.5v9h3.4c1.5 0 2.4-.9 2.4-2.3S14.2 12 12.6 12H9.3m0-4.5h3.1c1.4 0 2.3.8 2.3 2.2S13.8 12 12.4 12"/>'
};
const pad = (glyph: keyof typeof GLYPHS, name: string) => `<span class="nb"><svg class="pad" viewBox="0 0 24 24" aria-hidden="true">${GLYPHS[glyph]}</svg>${name}</span>`;

const TEXTS: Record<Lang, Texts> = {
  en: {
    other: 'Français',
    nav: { guide: 'How to install' },
    download: 'Download for Windows',
    home: {
      title: 'Vesper: your Windows PC becomes a console',
      description: 'One controller, and all your PC games in one place. On your desk monitor, on the living room TV or on a handheld. Free, for Windows 10 and 11.',
      h1: 'Your Windows PC becomes a console',
      lead: 'All your games on one screen, at your desk or on the living room TV, with the controller in your hands.',
      need: 'Free, for Windows 10 and 11, 64-bit.',
      how: 'See how to install it',
      shot: 'The Vesper home screen: a row of games, with the selected game shown large',
      ways: [
        ['At your desk', 'Vesper opens full screen on your PC monitor and Windows gets out of the way. Pick up the controller and choose a game.'],
        ['On the TV', `Press ${pad('options', 'Options')} + ${pad('circle', 'Circle')} or ${pad('menu', 'Menu')} + ${pad('b', 'B')}, and picture and sound move to the TV. When you leave, your desktop comes back as it was.`],
        ['On a handheld', 'Vesper works by touch on ROG Ally, Legion Go and MSI Claw, and keeps brightness and battery within reach.']
      ],
      library: {
        h2: 'Every store in one library',
        text: [
          'Steam, Epic Games, Xbox and Game Pass, GOG, EA, Ubisoft, Battle.net, Riot, Rockstar, your emulators, and the games you add by hand.',
          'Netflix, YouTube, Plex and other apps have their own page.'
        ],
        alt: 'The library: cover art from every store'
      },
      control: {
        h2: 'The Control Center, over your game',
        text: 'Press the PS or Xbox button in the middle of a game. Turn one app down, change the music, check the controller battery, look at your next achievements or switch games, then go back to playing.',
        alt: 'The Control Center open during a game'
      },
      hub: {
        h2: 'A page for each game',
        text: 'Your playtime, the length of the story, your achievements, your notes and the last picture of your game, to pick up where you left off.',
        alt: 'A game’s page: playtime and achievements'
      },
      more: {
        h2: 'Also in Vesper',
        items: [
          ['PlayStation and Xbox controllers', 'Everything works without a keyboard. One appears on screen when you need to type.'],
          ['Several players', 'Each with their own favorites, notes and home screen.'],
          ['Night Mode', 'For playing without waking up the house.'],
          ['Your own home screen', 'Themes, square or vertical covers, backgrounds and colors.'],
          ['Accessibility', 'Very large size, high contrast, reduced motion, Cross and Circle swapped.'],
          ['No account', 'Your games, playtime, notes and pictures stay on your PC. Vesper collects no statistics.']
        ]
      },
      price: [
        ['Free', 'Desk, TV and handheld modes, all PC stores, emulation, Control Center, playtime, achievements and all accessibility features. This part stays free forever.'],
        ['Vesper Pro, coming soon', 'It isn’t out yet. You will buy it once, and it will add the Cinema home screen, exclusive themes and your own wallpaper, unlimited collections, Year in Review and clip trimming.']
      ],
      last: ['An 8 MB download', 'The guide shows every click, from the file to your first game.']
    },
    guide: {
      title: 'How to install Vesper',
      description: 'Install Vesper on Windows 10 or 11, step by step and in pictures: the download, the Windows warning, the installer and the first launch.',
      h1: 'How to install Vesper',
      lead: 'Every click, in order, from the download to your first game.',
      get: {
        h2: 'Download Vesper',
        text: 'This button always gives you the latest version. The file is 8 MB.',
        discord: '<b>Coming from Discord?</b> The Download link in the updates channel opens GitHub. Under <b>Assets</b>, take the file ending in <b class="nb">x64-setup.exe</b> and leave the others.',
        alt: 'The files of a version on GitHub: the one to take is Vesper_1.2.1_x64-setup.exe',
        cap: 'The right file on GitHub (the number changes with each version)'
      },
      open: {
        h2: 'Open it, and get past the Windows warning',
        text: [
          'The file is in your <b>Downloads</b> folder. If the browser holds it back, open the download’s menu and choose to keep it.',
          'Windows may then show a blue screen, because the installer doesn’t have a paid signature yet. If your file comes from this site or from Vesper’s GitHub page, go on in two clicks.'
        ],
        heading: 'Windows protected your PC',
        first: 'Microsoft Defender SmartScreen prevented an unrecognized app from starting.',
        more: 'More info',
        second: 'App: Vesper_1.2.1_x64-setup.exe<br>Publisher: Unknown publisher',
        run: 'Run anyway',
        stop: 'Don’t run',
        caps: ['First, click “More info”', 'A new button appears: “Run anyway”']
      },
      setup: {
        h2: 'Follow the installer',
        text: ['It installs for your account only, without administrator rights. There is nothing to change along the way.', 'On some PCs it also downloads <b>WebView2</b>, a Microsoft component: let it finish.'],
        alt: 'The Vesper installer, window',
        caps: ['Click “Next”', 'Keep the suggested folder and click “Install”', 'When it is done, click “Next”', 'Leave both boxes checked and click “Finish”: Vesper opens']
      },
      ask: {
        h2: 'Answer Vesper’s questions',
        text: 'On first launch, Vesper sets itself up with you. <b>Choose how you play</b> to see the screens you will get.',
        who: 'How you play', list: 'The first launch screens', prev: 'Previous screen', next: 'Next screen', count: 'screens',
        ways: { pc: 'Desktop PC', tv: 'TV', handheld: 'Handheld console' },
        steps: {
          mode: ['How will you be playing?', 'Choose with the stick, the arrow keys or the mouse.'],
          pad: ['Turn on your controller', 'Press any button. If a controller is already there, you won’t see this screen.'],
          pair: ['If it isn’t linked yet', 'Follow the steps for PlayStation or Xbox, or plug in a USB cable.'],
          tv: ['Is this the right TV?', 'Turn the TV on first. If the name is wrong, choose “Another screen”.'],
          switch: ['Switch to the TV now?', 'If nothing shows up, the picture comes back to the PC on its own.'],
          sound: ['Can you hear this sound?', '“No, try elsewhere” moves to the next output.'],
          edges: ['Can you see all four corners?', 'Some TVs cut the edges. Increase until you see everything.'],
          reading: ['Is the text easy to read?', 'Pick the size from where you usually sit.'],
          music: ['How loud should the music be?', 'At zero, it stays silent.'],
          capture: ['Great moment? Keep it', 'The gestures for a clip or a screenshot. You can change them here.'],
          power: ['Open Vesper with the PC?', '“Yes”, and the PC starts like a console. “Not now” changes nothing.']
        }
      },
      play: {
        h2: 'Play',
        text: 'A short tour shows you the basics. These are the ones to remember:',
        keys: [
          ['Open the Control Center', 'PS or Xbox button, even during a game'],
          ['Switch to the TV', `${pad('options', 'Options')} + ${pad('circle', 'Circle')} or ${pad('menu', 'Menu')} + ${pad('b', 'B')} from the desktop, or ${keys('Ctrl', 'Alt', 'T')}`],
          ['Open Settings', `${pad('options', 'Options')} or ${pad('menu', 'Menu')}, or ${keys('M')}`]
        ],
        after: 'Later versions install by themselves when you close Vesper.'
      },
      help: {
        h2: 'If something gets in the way',
        items: [
          ['There is no “Run anyway” button', 'It is probably Smart App Control, in Windows 11. It refuses unsigned programs and allows no exceptions. Turning it off, in Windows Security, lowers the protection of the whole PC: if in doubt, wait for a signed version.'],
          ['The controller isn’t recognized', 'Plug it in with a USB cable: it works right away. You can link it over Bluetooth later.'],
          ['The TV stays black', `Wait: with no answer from you, the picture comes back to the PC. Otherwise, hold the PS or Xbox button for 5 seconds, then release, or press ${keys('Ctrl', 'Alt', 'B')}.`],
          ['You answered too fast', 'Nothing is final: everything can be changed in Vesper’s Settings.']
        ],
        more: 'Still stuck?', ask: 'Ask on Discord'
      }
    },
    foot: {
      privacy: 'Privacy', code: 'GitHub', discord: 'Discord', report: 'Report a problem',
      legal: `This site uses no cookies and no trackers. Games and artwork shown belong to their publishers, who are not affiliated with Vesper. Hosted by ${HOST}.`
    }
  },
  fr: {
    other: 'English',
    nav: { guide: 'Installer Vesper' },
    download: 'Télécharger pour Windows',
    home: {
      title: 'Vesper : votre PC Windows devient une console',
      description: 'Une manette, et tous vos jeux PC au même endroit. Sur l’écran du bureau, sur la télé du salon ou sur une console portable. Gratuit, pour Windows 10 et 11.',
      h1: 'Votre PC Windows devient une console',
      lead: 'Tous vos jeux sur un seul écran, au bureau ou sur la télé du salon, la manette en main.',
      need: 'Gratuit, pour Windows 10 et 11 en 64 bits.',
      how: 'Voir comment l’installer',
      shot: 'L’accueil de Vesper : une rangée de jeux, et le jeu choisi en grand',
      ways: [
        ['À votre bureau', 'Vesper s’ouvre en plein écran et Windows se fait oublier. Prenez la manette et choisissez un jeu.'],
        ['Sur la télé', `Faites ${pad('options', 'Options')} + ${pad('circle', 'Rond')} ou ${pad('menu', 'Menu')} + ${pad('b', 'B')}, et l’image et le son passent sur la télé. En quittant, votre bureau revient tel quel.`],
        ['Sur une console portable', 'Vesper se pilote au doigt sur ROG Ally, Legion Go et MSI Claw, avec la luminosité et la batterie à portée de main.']
      ],
      library: {
        h2: 'Toutes les boutiques, une seule bibliothèque',
        text: [
          'Steam, Epic Games, Xbox et Game Pass, GOG, EA, Ubisoft, Battle.net, Riot, Rockstar, vos émulateurs, et les jeux que vous ajoutez à la main.',
          'Netflix, YouTube, Plex et d’autres applis ont leur propre page.'
        ],
        alt: 'La bibliothèque : les jaquettes de toutes les boutiques'
      },
      control: {
        h2: 'Le Centre de contrôle, par-dessus le jeu',
        text: 'Appuyez sur le bouton PS ou Xbox en pleine partie. Baissez une application, changez de musique, vérifiez la batterie de la manette, regardez vos prochains succès ou passez à un autre jeu, puis reprenez.',
        alt: 'Le Centre de contrôle ouvert pendant une partie'
      },
      hub: {
        h2: 'Une fiche pour chaque jeu',
        text: 'Votre temps de jeu, la durée de l’histoire, vos succès, vos notes et la dernière image de votre partie, pour reprendre où vous en étiez.',
        alt: 'La fiche d’un jeu : temps de jeu et succès'
      },
      more: {
        h2: 'Aussi dans Vesper',
        items: [
          ['Manettes PlayStation et Xbox', 'Tout se fait sans clavier. Il s’en affiche un à l’écran quand il faut écrire.'],
          ['Plusieurs joueurs', 'Chacun ses favoris, ses notes et son accueil.'],
          ['Mode nuit', 'Pour jouer sans réveiller la maison.'],
          ['Un accueil à votre goût', 'Thèmes, jaquettes carrées ou verticales, fonds et couleurs.'],
          ['Accessibilité', 'Très grande taille, contraste renforcé, animations réduites, Croix et Rond inversés.'],
          ['Pas de compte', 'Vos jeux, votre temps de jeu, vos notes et vos images restent sur votre PC. Vesper ne collecte aucune statistique.']
        ]
      },
      price: [
        ['Gratuit', 'Modes Bureau, Télé et Console portable, toutes les boutiques PC, émulation, Centre de contrôle, temps de jeu, succès et toute l’accessibilité. Cette partie restera toujours gratuite.'],
        ['Vesper Pro, bientôt', 'Il n’est pas encore sorti. Vous l’achèterez une seule fois, et il ajoutera l’accueil Cinéma, des thèmes exclusifs et votre propre fond d’écran, les collections illimitées, le Bilan de l’année et la découpe des clips.']
      ],
      last: ['8 Mo à télécharger', 'Le guide montre chaque clic, du téléchargement au premier jeu.']
    },
    guide: {
      title: 'Installer Vesper',
      description: 'Installer Vesper sur Windows 10 ou 11, pas à pas et en images : le téléchargement, l’avertissement de Windows, l’installateur et le premier démarrage.',
      h1: 'Installer Vesper',
      lead: 'Tous les clics, dans l’ordre, du téléchargement à votre premier jeu.',
      get: {
        h2: 'Téléchargez Vesper',
        text: 'Ce bouton donne toujours la dernière version. Le fichier pèse 8 Mo.',
        discord: '<b>Vous venez de Discord ?</b> Le lien Download du salon updates ouvre GitHub. Sous <b>Assets</b>, prenez le fichier qui finit par <b class="nb">x64-setup.exe</b> et laissez les autres.',
        alt: 'Les fichiers d’une version sur GitHub : celui à prendre est Vesper_1.2.1_x64-setup.exe',
        cap: 'Le bon fichier sur GitHub (le numéro change à chaque version)'
      },
      open: {
        h2: 'Ouvrez-le et passez l’avertissement de Windows',
        text: [
          'Le fichier est dans votre dossier <b>Téléchargements</b>. Si le navigateur le retient, ouvrez le menu du téléchargement et choisissez de le conserver.',
          'Windows peut ensuite afficher un écran bleu, car l’installateur n’a pas encore de signature payante. Si votre fichier vient de ce site ou de la page GitHub de Vesper, continuez en deux clics.'
        ],
        heading: 'Windows a protégé votre ordinateur',
        first: 'Microsoft Defender SmartScreen a empêché le démarrage d’une application non reconnue.',
        more: 'Informations complémentaires',
        second: 'Application : Vesper_1.2.1_x64-setup.exe<br>Éditeur : Éditeur inconnu',
        run: 'Exécuter quand même',
        stop: 'Ne pas exécuter',
        caps: ['D’abord, cliquez sur « Informations complémentaires »', 'Un nouveau bouton apparaît : « Exécuter quand même »']
      },
      setup: {
        h2: 'Suivez l’installateur',
        text: ['Il installe Vesper pour votre compte seulement, sans droits administrateur. Il n’y a rien à changer en route.', 'Sur certains PC, il télécharge aussi <b>WebView2</b>, un composant de Microsoft : laissez-le finir.'],
        alt: 'L’installateur de Vesper, fenêtre',
        caps: ['Cliquez sur « Suivant »', 'Gardez le dossier proposé et cliquez sur « Installer »', 'Une fois terminé, cliquez sur « Suivant »', 'Laissez les deux cases cochées et cliquez sur « Fermer » : Vesper s’ouvre']
      },
      ask: {
        h2: 'Répondez aux questions de Vesper',
        text: 'Au premier démarrage, Vesper se règle avec vous. <b>Choisissez votre façon de jouer</b> pour voir les écrans qui vous attendent.',
        who: 'Votre façon de jouer', list: 'Les écrans du premier démarrage', prev: 'Écran précédent', next: 'Écran suivant', count: 'écrans',
        ways: { pc: 'PC Bureau', tv: 'Télé', handheld: 'Console portable' },
        steps: {
          mode: ['Comment allez-vous jouer ?', 'Choisissez avec le stick, les flèches ou la souris.'],
          pad: ['Allumez votre manette', 'Appuyez sur un bouton. Si une manette est déjà là, cet écran ne s’affiche pas.'],
          pair: ['Si elle n’est pas encore reliée', 'Suivez les gestes pour PlayStation ou Xbox, ou branchez un câble USB.'],
          tv: ['Cette télé est-elle la bonne ?', 'Allumez la télé avant. Si le nom ne va pas, prenez « Un autre écran ».'],
          switch: ['Passer sur la télé maintenant ?', 'Si rien ne s’affiche, l’image revient toute seule sur le PC.'],
          sound: ['Entendez-vous ce son ?', '« Non, essayer ailleurs » passe à la sortie suivante.'],
          edges: ['Voyez-vous les quatre coins ?', 'Certaines télés coupent les bords. Augmentez jusqu’à tout voir.'],
          reading: ['Le texte se lit bien ?', 'Réglez la taille depuis votre place habituelle.'],
          music: ['Quel volume pour la musique ?', 'À zéro, elle se tait.'],
          capture: ['Un beau moment ? Gardez-le', 'Les gestes pour garder un clip ou une capture. Vous pouvez les changer ici.'],
          power: ['Ouvrir Vesper avec le PC ?', '« Oui », et le PC démarre comme une console. « Pas maintenant » ne change rien.']
        }
      },
      play: {
        h2: 'Jouez',
        text: 'Une courte visite guidée vous montre l’essentiel. Retenez surtout ces gestes :',
        keys: [
          ['Ouvrir le Centre de contrôle', 'Bouton PS ou Xbox, même en plein jeu'],
          ['Passer sur la télé', `${pad('options', 'Options')} + ${pad('circle', 'Rond')} ou ${pad('menu', 'Menu')} + ${pad('b', 'B')} depuis le Bureau, ou ${keys('Ctrl', 'Alt', 'T')}`],
          ['Ouvrir les Réglages', `${pad('options', 'Options')} ou ${pad('menu', 'Menu')}, ou ${keys('M')}`]
        ],
        after: 'Les versions suivantes s’installent toutes seules, quand vous quittez Vesper.'
      },
      help: {
        h2: 'Si quelque chose bloque',
        items: [
          ['Pas de bouton « Exécuter quand même »', 'C’est sans doute le Contrôle intelligent des applications de Windows 11. Il refuse les programmes sans signature et n’accepte pas d’exception. Le couper, dans Sécurité Windows, baisse la protection de tout le PC : si vous hésitez, attendez une version signée.'],
          ['La manette n’est pas reconnue', 'Branchez-la avec un câble USB : elle marche tout de suite. Vous pourrez la relier en Bluetooth plus tard.'],
          ['La télé reste noire', `Attendez : sans réponse de votre part, l’image revient sur le PC. Sinon, maintenez le bouton PS ou Xbox 5 secondes puis relâchez, ou faites ${keys('Ctrl', 'Alt', 'B')}.`],
          ['Vous avez répondu trop vite', 'Rien n’est définitif : tout se change dans les Réglages de Vesper.']
        ],
        more: 'Toujours bloqué ?', ask: 'Demander sur Discord'
      }
    },
    foot: {
      privacy: 'Vie privée', code: 'GitHub', discord: 'Discord', report: 'Signaler un problème',
      legal: `Ce site n’utilise ni cookie ni traceur. Les jeux et images montrés appartiennent à leurs éditeurs, sans lien avec Vesper. Hébergé par ${HOST}.`
    }
  }
};

/** Pas de retour à la ligne avant une ponctuation double ni à l'intérieur des guillemets */
const french = (html: string) => html.replace(/ ([:;?!»])/g, '\u00a0$1').replace(/« /g, '«\u00a0');

const img = (src: string, alt: string, w: number, h: number, extra = '') =>
  `<img src="/img/${src}" alt="${alt}" width="${w}" height="${h}"${extra}>`;
const lazy = ' loading="lazy" decoding="async"';

function top(lang: Lang, page: Page) {
  const t = TEXTS[lang];
  const other: Lang = lang === 'en' ? 'fr' : 'en';
  return `<nav class="in top">
    <a class="logo" href="${PATHS[lang].home}">${img('logo-horizontal-fond-sombre.svg', 'Vesper', 1856, 512)}</a>
    <a href="${PATHS[lang].guide}"${page === 'guide' ? ' aria-current="page"' : ''}>${t.nav.guide}</a>
    <a href="${DISCORD}">Discord</a>
    <a href="${PATHS[other][page]}" lang="${other}" hreflang="${other}">${t.other}</a>
  </nav>`;
}

function foot(lang: Lang) {
  const { foot: f } = TEXTS[lang];
  return `<footer class="band"><div class="in">
    <a href="${REPO}/blob/main/PRIVACY.md">${f.privacy}</a><a href="${REPO}">${f.code}</a><a href="${DISCORD}">${f.discord}</a><a href="${REPO}/issues/new?template=probleme.yml">${f.report}</a>
    <p>${f.legal}</p>
  </div></footer>`;
}

function home(lang: Lang) {
  const { home: t, download } = TEXTS[lang];
  const shot = (name: string, alt: string) => img(`${lang}/${name}.webp`, alt, 1600, 900, ` class="shot"${lazy}`);
  return `<header class="band night hero">
  ${top(lang, 'home')}
  <div class="in">
    <div class="pitch">
      <h1>${t.h1}</h1>
      <div><p>${t.lead}</p><a class="btn" href="/download">${download}</a><small>${t.need} <a href="${PATHS[lang].guide}">${t.how}</a></small></div>
    </div>
    <div class="set">
      ${img('ours.svg', '', 532, 532, ' class="bear"')}
      <div class="tv">${img(`${lang}/home.webp`, t.shot, 1600, 900)}</div>
    </div>
  </div>
</header>
<main>
<section class="band"><div class="in">
  <div class="ways">${t.ways.map(([where, what]) => `<div><h2>${where}</h2><p>${what}</p></div>`).join('')}</div>
</div></section>
<section class="band"><div class="in side">
  <div class="txt"><h2>${t.library.h2}</h2>${t.library.text.map((p) => `<p>${p}</p>`).join('')}</div>
  ${shot('library', t.library.alt)}
</div></section>
<section class="band night"><div class="in">
  <div class="wide"><h2>${t.control.h2}</h2><p class="lead">${t.control.text}</p></div>
  ${shot('control', t.control.alt)}
</div></section>
<section class="band"><div class="in side">
  <div class="txt"><h2>${t.hub.h2}</h2><p>${t.hub.text}</p></div>
  ${shot('hub', t.hub.alt)}
</div></section>
<section class="band"><div class="in side">
  <h2>${t.more.h2}</h2>
  <ul class="rows">${t.more.items.map(([title, text]) => `<li><h3>${title}</h3><p>${text}</p></li>`).join('')}</ul>
</div></section>
<section class="band"><div class="in price">${t.price.map(([title, text]) => `<div><h2>${title}</h2><p>${text}</p></div>`).join('')}</div></section>
<section class="band night last"><div class="in">
  <div class="txt"><h2>${t.last[0]}</h2><p>${t.last[1]}</p>
    <div class="acts"><a class="btn" href="/download">${download}</a><a href="${PATHS[lang].guide}">${t.how}</a></div></div>
  ${img('ours-succes.svg', '', 532, 532, lazy)}
</div></section>
</main>`;
}

function guide(lang: Lang) {
  const { guide: t, download, foot: f } = TEXTS[lang];
  const head = (n: number, title: string, text: string[]) => `<div class="txt"><h2><span class="n">${n}</span> ${title}</h2>${text.map((p) => `<p>${p}</p>`).join('')}</div>`;
  const arrow = (d: string) => `<svg viewBox="0 0 20 20" aria-hidden="true"><path d="${d}"/></svg>`;
  return `<header class="band night hero guide">
  ${top(lang, 'guide')}
  <div class="in"><div class="pitch"><h1>${t.h1}</h1><div><p>${t.lead}</p></div></div></div>
</header>
<main>
<section class="band"><div class="in step">
  <div class="txt"><h2><span class="n">1</span> ${t.get.h2}</h2><p>${t.get.text}</p><a class="btn" href="/download">${download}</a><p>${t.get.discord}</p></div>
  <figure><div class="pic files">${img('assets.webp', t.get.alt, 1638, 655)}</div><figcaption class="cap">${t.get.cap}</figcaption></figure>
</div></section>
<section class="band"><div class="in">
  ${head(2, t.open.h2, t.open.text)}
  <div class="duo">
    <figure><div class="smart"><h3>${t.open.heading}</h3><p>${t.open.first}</p><u class="hit">${t.open.more}</u><div><span>${t.open.stop}</span></div></div><figcaption class="cap">${t.open.caps[0]}</figcaption></figure>
    <figure><div class="smart"><h3>${t.open.heading}</h3><p>${t.open.second}</p><div><span class="hit">${t.open.run}</span><span>${t.open.stop}</span></div></div><figcaption class="cap">${t.open.caps[1]}</figcaption></figure>
  </div>
</div></section>
<section class="band"><div class="in">
  ${head(3, t.setup.h2, t.setup.text)}
  <div class="duo">${t.setup.caps.map((cap, i) => `<figure><div class="pic setup">${img(`${lang}/setup-${i + 1}.webp`, `${t.setup.alt} ${i + 1}`, 581, 477, lazy)}</div><figcaption class="cap">${cap}</figcaption></figure>`).join('')}</div>
</div></section>
<section class="band night"><div class="in">
  ${head(4, t.ask.h2, [t.ask.text])}
  <div class="pick" id="pick" role="group" aria-label="${t.ask.who}">${Object.entries(t.ask.ways).map(([way, name], i) => `<button type="button" data-way="${way}" aria-pressed="${i === 0}">${name}</button>`).join('')}</div>
  <ol class="reel" id="reel" tabindex="0" aria-label="${t.ask.list}">${STEPS.map(([step, who]) => {
    const [title, text] = t.ask.steps[step === 'power-pc' ? 'power' : step];
    return `<li data-for="${who}"${who.includes('pc') ? '' : ' hidden'}>${img(`${lang}/${step}.webp`, '', 1120, 700, lazy)}<h3>${title}</h3><p>${text}</p></li>`;
  }).join('')}</ol>
  <div class="nav"><button type="button" id="prev" aria-label="${t.ask.prev}">${arrow('m12.5 4-6 6 6 6')}</button><button type="button" id="next" aria-label="${t.ask.next}">${arrow('m7.5 4 6 6-6 6')}</button><span aria-live="polite"><span id="count">${STEPS.filter(([, who]) => who.includes('pc')).length}</span> ${t.ask.count}</span></div>
</div></section>
<section class="band"><div class="in step">
  <div class="txt"><h2><span class="n">5</span> ${t.play.h2}</h2><p>${t.play.text}</p>
    <ul class="keys">${t.play.keys.map(([what, how]) => `<li><b>${what}</b><span>${how}</span></li>`).join('')}</ul>
    <p>${t.play.after}</p></div>
  ${img(`${lang}/control.webp`, TEXTS[lang].home.control.alt, 1600, 900, ` class="shot"${lazy}`)}
</div></section>
<section class="band"><div class="in side">
  <h2>${t.help.h2}</h2>
  <ul class="rows">${t.help.items.map(([title, text]) => `<li><h3>${title}</h3><p>${text}</p></li>`).join('')}</ul>
</div></section>
<section class="band night last"><div class="in">
  <div class="txt"><h2>${t.help.more}</h2>
    <div class="acts"><a class="btn" href="${DISCORD}">${t.help.ask}</a><a href="${REPO}/issues/new?template=probleme.yml">${f.report}</a></div></div>
  ${img('ours-succes.svg', '', 532, 532, lazy)}
</div></section>
</main>`;
}

/** Le guide : choisir sa façon de jouer, faire défiler les écrans */
export const GUIDE_SCRIPT = `{
const $ = (id) => document.getElementById(id);
const reel = $('reel');
const shown = () => [...reel.children].filter((li) => !li.hidden);
const spot = (li) => li.offsetLeft - shown()[0].offsetLeft;
const here = () => { const all = shown(); return all.reduce((best, li, i) => Math.abs(spot(li) - reel.scrollLeft) < Math.abs(spot(all[best]) - reel.scrollLeft) ? i : best, 0); };
const mark = () => {
  $('prev').disabled = reel.scrollLeft < 4;
  $('next').disabled = reel.scrollLeft + reel.clientWidth >= reel.scrollWidth - 4;
};
const go = (by) => {
  const all = shown();
  const to = all[Math.max(0, Math.min(all.length - 1, here() + by))];
  reel.scrollTo({ left: spot(to), behavior: matchMedia('(prefers-reduced-motion:reduce)').matches ? 'auto' : 'smooth' });
};
$('pick').addEventListener('click', (e) => {
  const way = e.target.dataset.way;
  if (!way) return;
  for (const b of $('pick').children) b.setAttribute('aria-pressed', b === e.target);
  for (const li of reel.children) li.hidden = !li.dataset.for.split(' ').includes(way);
  $('count').textContent = shown().length;
  reel.scrollTo({ left: 0, behavior: 'instant' });
  mark();
});
$('prev').addEventListener('click', () => go(-1));
$('next').addEventListener('click', () => go(1));
reel.addEventListener('scroll', mark, { passive: true });
reel.addEventListener('keydown', (e) => {
  const by = { ArrowLeft: -1, ArrowRight: 1 }[e.key];
  if (by) { e.preventDefault(); go(by); }
});
addEventListener('resize', mark);
mark();
}`;

function shell(lang: Lang, head: string, body: string, script = '') {
  const typeset = lang === 'fr' ? french : (html: string) => html;
  // Le script reste tel quel : son empreinte est dans la règle de sécurité
  return `<!DOCTYPE html>
<html lang="${lang}">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
${typeset(head)}
<meta name="theme-color" content="#0d1840">
<link rel="icon" href="/favicon.svg" type="image/svg+xml">
<link rel="icon" href="/favicon.ico" sizes="32x32">
<link rel="preload" href="/fonts/sora.woff2" as="font" type="font/woff2" crossorigin>
<link rel="stylesheet" href="/site.css">
</head>
<body>
${typeset(body)}${script && `
<script>${script}</script>`}
</body>
</html>
`;
}

export function render(lang: Lang, page: Page) {
  const t = TEXTS[lang][page];
  const url = ORIGIN + PATHS[lang][page];
  const head = `<title>${t.title}</title>
<meta name="description" content="${t.description}">
<link rel="canonical" href="${url}">
${LANGS.map((l) => `<link rel="alternate" hreflang="${l}" href="${ORIGIN}${PATHS[l][page]}">`).join('\n')}
<link rel="alternate" hreflang="x-default" href="${ORIGIN}${PATHS.en[page]}">
<meta property="og:type" content="website">
<meta property="og:site_name" content="Vesper">
<meta property="og:title" content="${t.title}">
<meta property="og:description" content="${t.description}">
<meta property="og:url" content="${url}">
<meta property="og:image" content="${ORIGIN}/img/${lang}/share.png">
<meta property="og:image:width" content="1200">
<meta property="og:image:height" content="630">
<meta name="twitter:card" content="summary_large_image">`;
  const body = page === 'home' ? home(lang) : guide(lang);
  return shell(lang, head, `${body}\n${foot(lang)}`, page === 'guide' ? GUIDE_SCRIPT : '');
}

export const notFound = () =>
  shell('en', '<title>Page not found · Vesper</title>\n<meta name="robots" content="noindex">', `<main class="band night lost"><div class="in">
  ${img('ours-veille.svg', '', 532, 532)}
  <h1>This page is asleep</h1>
  <p>There is nothing at this address. <span lang="fr">Il n’y a rien à cette adresse.</span></p>
  <a class="btn" href="/">Back to the home page</a>
  <a href="/fr/" lang="fr">Retour à l’accueil</a>
</div></main>`);
