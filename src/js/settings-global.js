/* Réglages de Vesper */
import { appUpdateSettingsRow } from './app-update.js';
import { getCollectionRows } from './collections.js';
import { checkPadConflicts, padLabels } from './controller-help.js';
import { getIgdbRows } from './durations.js';
import { invokeBackend } from './backend.js';
import { openClips } from './clips.js';
import { BUTTON_STYLE_LABELS, BUTTON_STYLE_MODES, DPI_OPTIONS } from './constants.js';
import {
  audioOptions,
  availableRefreshRates,
  displayOptions,
  findDisplay,
  resolutionOptions,
  streamDisplayOptions,
  streamRefreshRates
} from './displays.js';
import { getEmulationRows } from './emulation.js';
import { showToast } from './feedback.js';
import { getHiddenGames } from './games.js';
import { applyHandheldMode, refreshBrightness, refreshSystemBattery } from './handheld.js';
import { renderStage } from './home.js';
import { openAddGame, openLibraryModal, rescanAllStores } from './library.js';
import { closeSettings } from './settings.js';
import { HDR_OPTIONS } from './settings-game.js';
import { openSetupWizard } from './setup.js';
import { state } from './state.js';
import { getThemeRows } from './theme.js';
import { startTour } from './tour.js';
import { activateStreamModeHardware, toggleFullscreenWindow } from './tv.js';

const AFTER_CLOSE_OPTIONS = [
  { value: 'vesper_tv', label: 'Revenir à Vesper sur la télé' },
  { value: 'restore_desktop', label: 'Revenir au Bureau' }
];

const DESKTOP_LAUNCH_OPTIONS = [
  { value: 'ask', label: 'Demander à chaque fois' },
  { value: 'tv', label: 'Toujours sur la télé' },
  { value: 'desktop', label: 'Toujours sur le Bureau' }
];

const DESK_SCREENS_OPTIONS = [
  { value: 'tv_only', label: 'Éteints', sub: 'Seule la télé reste allumée' },
  { value: 'tv_primary', label: 'Allumés', sub: 'La télé devient l’écran principal' },
  { value: 'extend', label: 'Inchangés', sub: 'La télé s’ajoute aux écrans du bureau' }
];

export function getGlobalSettings() {
  const gp = state.globalProfile;
  if (!gp.stream_profile) {
    gp.stream_profile = {
      target_display: '',
      target_display_name: null,
      resolution: 'native',
      refresh_hz: 0,
      hdr_mode: 'keep',
      audio_device_id: 'keep',
      turn_off_desk_screens: true,
      exclude_from_desktop: true
    };
  }
  const sp = gp.stream_profile;
  const display = findDisplay(gp.target_display);
  const setting = (key, rest) => ({
    value: gp[key],
    set: (value) => {
      gp[key] = value;
    },
    ...rest
  });
  const streamSetting = (key, rest) => ({
    value: sp[key],
    set: (value) => {
      sp[key] = value;
    },
    ...rest
  });
  const found = state.watchedCandidates.count;
  const hidden = getHiddenGames().length;
  const desktopOnly = Boolean(gp.desktop_only);
  const handheldMode = Boolean(gp.handheld_mode);
  const noTvMode = desktopOnly || handheldMode;
  const usageMode = handheldMode ? 'handheld' : desktopOnly ? 'desktop' : 'tv';
  return [
    {
      label: handheldMode ? 'Console portable' : desktopOnly ? 'Mode Bureau seul' : 'Télé',
      note: handheldMode
        ? 'Interface 7–8" adaptée au tactile, batterie PC et luminosité intégrées dans le Centre de contrôle.'
        : desktopOnly
          ? 'Vesper fonctionne uniquement comme launcher PC, sans bascule vers une télé.'
          : 'Utilisé quand Vesper passe sur la télé. Chaque jeu peut avoir ses propres réglages.',
      rows: [
        {
          id: 'usage_mode',
          label: 'Mode d’utilisation',
          hint: 'Télé de salon (Steam Machine), Console portable (ROG Ally…) ou PC Bureau seul',
          value: usageMode,
          options: [
            { value: 'tv', label: 'Télé de salon (PC → Télé)', sub: 'Bascule image et son vers votre télé à la manette' },
            { value: 'handheld', label: 'Console portable (Handheld)', sub: 'ROG Ally, Legion Go, MSI Claw : batterie PC, luminosité et tactile 7–8"' },
            { value: 'desktop', label: 'Bureau seul (sans télé)', sub: 'Lance toujours vos jeux sur votre écran PC' }
          ],
          set: (mode) => {
            gp.handheld_mode = mode === 'handheld';
            gp.desktop_only = mode === 'desktop';
            if (mode !== 'tv') gp.desktop_launch_mode = 'desktop';
            applyHandheldMode();
            if (gp.handheld_mode) {
              refreshSystemBattery();
              refreshBrightness();
            }
            renderStage();
          }
        },
        ...(noTvMode
          ? []
          : [
              {
                id: 'display',
                label: 'Écran de la télé',
                value: display && display.id,
                options: displayOptions(),
                set: (id) => {
                  const d = state.hardware.displays.find((x) => x.id === id);
                  if (!d) return; // télé débranchée : garder son nom
                  gp.target_display = id;
                  gp.target_display_name = d.name;
                }
              },
              setting('multi_monitor_mode', { label: 'Écrans du bureau pendant le jeu', options: DESK_SCREENS_OPTIONS }),
              setting('audio_device_id', { id: 'audio', label: 'Sortie du son', options: audioOptions() }),
              setting('resolution', { id: 'resolution', label: 'Résolution', options: resolutionOptions() }),
              setting('refresh_hz', {
                label: 'Fréquence',
                options: availableRefreshRates().map((hz) => ({ value: hz, label: hz ? `${hz} Hz` : 'Celle de la télé' }))
              }),
              setting('hdr_mode', { label: 'HDR', options: HDR_OPTIONS }),
              setting('dpi_scale', {
                label: 'Taille du texte de Windows',
                options: DPI_OPTIONS.map((v) => ({ value: v, label: v ? `${v} %` : 'Ne pas modifier' }))
              })
            ])
      ]
    },
    {
      label: 'Streaming (Moonlight)',
      note: 'Profil dédié à votre écran virtuel. Dans Sunshine : Do = vesper.exe --stream, Undo = vesper.exe --desktop.',
      rows: [
        {
          id: 'stream_display',
          label: 'Écran virtuel',
          hint: 'S’allume uniquement en mode Streaming, jamais sur le Bureau',
          value: sp.target_display || '',
          options: streamDisplayOptions(sp),
          set: (id) => {
            sp.target_display = id || '';
            const d = state.hardware.displays.find((x) => x.id === id);
            sp.target_display_name = d ? d.name : null;
          }
        },
        streamSetting('turn_off_desk_screens', {
          label: 'Éteindre les écrans du bureau pendant Moonlight',
          hint: 'Coupe vos écrans physiques tant que la session streaming est active',
          toggle: true
        }),
        streamSetting('exclude_from_desktop', {
          label: 'Exclure l’écran virtuel du Bureau',
          hint: 'Garantit qu’au retour Bureau seuls vos écrans physiques sont rallumés',
          toggle: true
        }),
        streamSetting('resolution', { label: 'Résolution', options: resolutionOptions() }),
        streamSetting('refresh_hz', {
          label: 'Fréquence',
          options: streamRefreshRates(sp).map((hz) => ({ value: hz, label: hz ? `${hz} Hz` : 'Celle de l’écran virtuel' }))
        }),
        streamSetting('hdr_mode', { label: 'HDR', options: HDR_OPTIONS }),
        streamSetting('audio_device_id', { label: 'Sortie du son', options: audioOptions() }),
        {
          label: 'Passer en mode Streaming maintenant',
          hint: 'Allume l’écran virtuel et coupe vos écrans du bureau',
          run: () => {
            closeSettings();
            activateStreamModeHardware();
          }
        },
        {
          label: 'Copier les commandes Sunshine (Do / Undo)',
          hint: 'À coller dans Sunshine > Configuration > Command Preparations',
          run: copySunshineCommands
        }
      ]
    },
    { label: 'Apparence et ambiance', rows: getThemeRows() },
    {
      label: 'Manette et raccourcis',
      rows: [
        setting('button_style', {
          id: 'buttons',
          label: 'Boutons affichés',
          options: BUTTON_STYLE_MODES.map((v) => ({ value: v, label: BUTTON_STYLE_LABELS[v] }))
        }),
        setting('guide_wake_enabled', {
          label: 'Ouvrir Vesper avec la manette',
          hint: `${padLabels(true).guide.replace(/^./, (c) => c.toUpperCase())} pour le menu rapide sur le Bureau, ${padLabels(true).tvCombo} pour passer sur la télé`,
          toggle: true
        }),
        setting('menu_vibrations', {
          label: 'Vibrations dans les menus',
          hint: 'Seulement dans Vesper : les jeux gardent leurs propres vibrations',
          toggle: true
        }),
        setting('dualsense_effects', {
          label: 'Barre lumineuse DualSense',
          hint: 'Couleur adaptée au jeu et alerte batterie faible dans Vesper uniquement',
          toggle: true
        }),
        {
          label: 'Conflits manette (Steam / DS4Windows)',
          text:
            state.padConflicts && state.padConflicts.length
              ? state.padConflicts.map((c) => c.app_name).join(', ')
              : 'Aucun détecté',
          hint:
            state.padConflicts && state.padConflicts.length
              ? state.padConflicts[0].advice
              : `Vérifie DS4Windows, DualSenseX, reWASD et Steam Big Picture. Raccourci alternatif : ${padLabels(true).lb} + ${padLabels(true).rb} + ${padLabels(true).menu}.`,
          run: async () => {
            const list = await checkPadConflicts(false);
            if (list.length) {
              showToast(`${list[0].app_name} détecté : ${list[0].advice}`, false, {
                kind: 'pad',
                title: `Conflit manette : ${list[0].app_name}`,
                body: list[0].advice
              });
            } else {
              showToast('Aucun conflit manette détecté (DS4Windows / Steam Big Picture).');
            }
          }
        },
        setting('overlay_notifications', {
          label: 'Notifications sur les jeux',
          hint: 'Alerte discrète en haut à droite (succès, clips, batterie, son), sans toucher au jeu',
          toggle: true
        }),
        setting('discord_rpc_enabled', {
          label: 'Discord Rich Presence',
          hint: gp.discord_client_id
            ? 'Affiche « Console Vesper » et vos jeux émulés/hors-launcher sur Discord'
            : 'Il manque l’ID d’application Discord, à saisir dans Avancé',
          toggle: true
        }),
        {
          label: 'Tester une notification',
          hint: 'Un exemple de succès débloqué, avec son propre son',
          run: () => {
            invokeBackend('test_overlay_notification').catch(() => {});
          }
        },
        setting('global_hotkeys_enabled', {
          label: 'Raccourcis clavier',
          hint:
            gp.global_hotkeys_enabled && state.hotkeyWarning
              ? state.hotkeyWarning
              : 'Ctrl + Alt + T pour la télé, Ctrl + Alt + B pour le Bureau',
          toggle: true
        })
      ]
    },
    {
      label: 'Lancement',
      rows: [
        ...(noTvMode
          ? []
          : [
              setting('desktop_launch_mode', {
                label: 'Jeu lancé depuis le Bureau',
                value: gp.desktop_launch_mode || 'ask',
                options: DESKTOP_LAUNCH_OPTIONS
              }),
              setting('after_game_close', { label: 'Quand un jeu se ferme', options: AFTER_CLOSE_OPTIONS })
            ]),
        {
          label: 'Démarrer avec Windows',
          hint:
            gp.start_with_windows && gp.start_in_foreground
              ? 'Vesper s’ouvre directement en plein écran au démarrage du PC'
              : 'Vesper reste en veille près de l’horloge au démarrage du PC',
          value: Boolean(gp.start_with_windows),
          toggle: true,
          set: (value) => {
            gp.start_with_windows = Boolean(value);
            if (!value) gp.start_in_foreground = false;
          }
        },
        {
          label: 'Ouvrir au premier plan au démarrage du PC',
          hint: 'Affiche Vesper directement en plein écran à l’ouverture de Windows (sinon en veille près de l’horloge)',
          value: Boolean(gp.start_with_windows && gp.start_in_foreground),
          toggle: true,
          set: (value) => {
            gp.start_in_foreground = Boolean(value);
            if (value) gp.start_with_windows = true;
          }
        },
        { label: 'Activer ou quitter le plein écran', hint: 'Aussi avec la touche F11', run: toggleFullscreenWindow },
        appUpdateSettingsRow(),
        {
          label: 'Revoir la visite guidée',
          hint: 'Rappel rapide en 4 étapes sur l’écran d’accueil',
          run: () => {
            closeSettings();
            startTour();
          }
        },
        {
          label: 'Refaire l’assistant de premier démarrage',
          hint: 'Choisir entre Télé de salon, Console portable ou Bureau seul',
          run: () => {
            closeSettings();
            openSetupWizard();
          }
        },
        {
          label: 'Ouvrir les journaux',
          hint: 'Ce que Vesper a fait, et les erreurs rencontrées',
          run: () => invokeBackend('open_logs').catch((err) => showToast(String(err), true))
        }
      ]
    },
    {
      label: 'Clips',
      note: state.clipStatus && !state.clipStatus.available ? state.clipStatus.message : '',
      rows: [
        setting('clips_enabled', {
          id: 'clips',
          label: 'Garder les derniers instants de jeu',
          hint: 'Tout l’écran du jeu, en mémoire : rien n’est écrit tant que vous n’enregistrez pas de clip',
          toggle: true
        }),
        setting('clips_seconds', {
          label: 'Durée d’un clip',
          options: [30, 60, 120, 300].map((v) => ({ value: v, label: v < 60 ? `${v} s` : `${v / 60} min` }))
        }),
        setting('clips_height', {
          label: 'Qualité',
          options: [
            { value: 1080, label: '1080p' },
            { value: 1440, label: '1440p' },
            { value: 2160, label: '4K' }
          ]
        }),
        {
          label: 'Voir mes clips',
          hint: state.usingPad
            ? `En jeu : bouton ${padLabels().create} gardé appuyé une seconde, ou ${padLabels().guide} puis Clips`
            : 'En jeu : ouvrez le Centre de contrôle puis Clips',
          run: openClips
        }
      ]
    },
    {
      label: 'Émulation',
      note: 'Vos jeux de consoles, lancés avec les émulateurs de ce PC.',
      rows: getEmulationRows()
    },
    { label: 'Collections', note: 'Vos propres rangées sur l’accueil.', rows: getCollectionRows() },
    { label: 'Stockage', storage: true, rows: [] },
    {
      label: 'Bibliothèque',
      rows: [
        {
          label: 'Actualiser les jeux et les images',
          run: () => {
            closeSettings();
            rescanAllStores();
          }
        },
        {
          label: 'Ajouter des jeux',
          hint: found
            ? `${found} trouvé${found > 1 ? 's' : ''} dans vos dossiers surveillés`
            : 'Un jeu sans launcher, ou tout un dossier',
          run: () => {
            closeSettings();
            openAddGame();
          }
        },
        {
          label: 'Jeux masqués',
          text: hidden ? String(hidden) : 'Aucun',
          run: () => {
            closeSettings();
            openLibraryModal('hidden', null);
          }
        },
        {
          id: 'sgdb',
          label: 'Clé SteamGridDB',
          hint: 'Pour les titres dessinés, les jaquettes manquantes et le choix des images',
          text: gp.steamgriddb_api_key ? 'Enregistrée' : 'Aucune',
          input: {
            secret: true,
            hasSaved: Boolean(gp.steamgriddb_api_key),
            current: '',
            note: 'Clé gratuite sur steamgriddb.com, dans Preferences puis API. Chiffrée sur ce PC. Laissez vide pour l’effacer.',
            save: saveSgdbKey
          }
        },
        ...getIgdbRows()
      ]
    },
    {
      label: 'Avancé',
      rows: [
        {
          id: 'discord_client_id',
          label: 'ID d’application Discord',
          hint: 'Requis pour Discord Rich Presence : créez une app « Vesper » sur discord.com/developers/applications',
          text: gp.discord_client_id ? gp.discord_client_id : 'Non défini',
          input: {
            current: gp.discord_client_id || '',
            maxLength: 24,
            note: 'Collez l’Application ID numérique (17-20 chiffres) depuis discord.com/developers/applications.',
            save: saveDiscordClientId
          }
        }
      ]
    }
  ];
}

async function saveSgdbKey(key) {
  await invokeBackend('save_steamgriddb_key', { apiKey: key });
  state.globalProfile.steamgriddb_api_key = key || null;
  showToast(key ? 'Clé enregistrée. Recherche des titres et des images…' : 'Clé effacée.');
}

async function saveDiscordClientId(raw) {
  const clean = (raw || '').trim();
  if (clean && !/^\d{15,24}$/.test(clean)) {
    throw new Error('L’ID d’application Discord doit contenir uniquement des chiffres (15 à 24).');
  }
  state.globalProfile.discord_client_id = clean || null;
  await invokeBackend('save_global_profile', { profile: state.globalProfile });
  showToast(clean ? 'ID Discord enregistré.' : 'ID Discord effacé.');
}

async function copySunshineCommands() {
  try {
    const cmds = await invokeBackend('stream_sunshine_commands');
    const text = `Do : ${cmds.do_command}\nUndo : ${cmds.undo_command}`;
    if (navigator.clipboard && navigator.clipboard.writeText) {
      await navigator.clipboard.writeText(text);
      showToast('Commandes Sunshine copiées dans le presse-papiers.');
    } else {
      showToast(text);
    }
  } catch (err) {
    showToast(String(err), true);
  }
}
