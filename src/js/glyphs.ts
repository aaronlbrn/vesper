/* Jeu d'icônes vectorielles filaires Xbox, PlayStation & Nintendo (variantes Blanc et Couleur) */
(function () {
  'use strict';

  const XBOX_COLORS: Record<string, string> = {
    confirm: '#28b846', // Button A (Vert)
    cancel: '#e03232',  // Button B (Rouge)
    west: '#2574e8',    // Button X (Bleu)
    north: '#ecc018'    // Button Y (Jaune)
  };

  const XBOX_COLORS_ON_LIGHT: Record<string, string> = {
    confirm: '#1c9636',
    cancel: '#c92424',
    west: '#1b60c7',
    north: '#b89008'
  };

  const PS_COLORS: Record<string, string> = {
    confirm: '#586ae2', // Croix (Bleu-indigo)
    cancel: '#d62454',  // Rond (Rouge-carmin)
    west: '#e069a8',    // Carré (Rose)
    north: '#1eb86e'    // Triangle (Vert)
  };

  const PS_COLORS_ON_LIGHT: Record<string, string> = {
    confirm: '#4354c7',
    cancel: '#b81943',
    west: '#c24889',
    north: '#149456'
  };

  // Les couleurs de la Super Nintendo : les boutons de la Switch n'en ont pas
  const NINTENDO_COLORS: Record<string, string> = {
    confirm: '#e03232', // A (Rouge)
    cancel: '#ecc018',  // B (Jaune)
    west: '#28b846',    // Y (Vert)
    north: '#2574e8'    // X (Bleu)
  };

  const NINTENDO_COLORS_ON_LIGHT: Record<string, string> = {
    confirm: '#c92424',
    cancel: '#b89008',
    west: '#1c9636',
    north: '#1b60c7'
  };

  // Clic d'un stick : le stick vu de dessus, avec son nom
  function stickIcon(label: string, fg: string) {
    return `<svg width="26" height="24" viewBox="0 0 26 24" fill="none" aria-hidden="true">
      <circle cx="13" cy="12" r="10.4" stroke="${fg}" stroke-opacity="0.55" stroke-width="1.5"/>
      <circle cx="13" cy="12" r="7.6" stroke="${fg}" stroke-width="1.75"/>
      <text x="13" y="15" text-anchor="middle" fill="${fg}" font-size="8" font-weight="700" font-family="Sora, sans-serif">${label}</text>
    </svg>`;
  }

  // Stick droit incliné vers le haut ou le bas, sans clic
  function tiltIcon(fg: string) {
    return `<svg width="26" height="24" viewBox="0 0 26 24" fill="none" aria-hidden="true">
      <circle cx="13" cy="12" r="6" stroke="${fg}" stroke-width="1.75"/>
      <text x="13" y="14.9" text-anchor="middle" fill="${fg}" font-size="8" font-weight="700" font-family="Sora, sans-serif">R</text>
      <path d="M10 3.6L13 1L16 3.6M10 20.4L13 23L16 20.4" stroke="${fg}" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"/>
    </svg>`;
  }

  function xboxIcon(btn: string | null, onLight: boolean, colored: boolean) {
    const baseFg = onLight ? '#0b0d11' : '#f5f6f8';
    if (btn === 'rs') return tiltIcon(baseFg);
    if (btn === 'l3' || btn === 'r3') return stickIcon(btn === 'l3' ? 'LS' : 'RS', baseFg);
    const palette = onLight ? XBOX_COLORS_ON_LIGHT : XBOX_COLORS;
    const stroke = colored && palette[btn!] ? palette[btn!] : baseFg;

    if (btn === 'lb') {
      return `<svg width="36" height="22" viewBox="0 0 38 24" fill="none" aria-hidden="true">
        <path d="M2.8 13.2L8.4 6.2C9.3 5.1 10.6 5.1 11.7 6.1L13.8 7.8H33.2C34.6 7.8 35.4 8.7 35.4 10.1V13.6C35.4 16.9 32.6 18.8 28.8 18.8H9.4C5.4 18.8 2.8 16.5 2.8 13.2Z" stroke="${baseFg}" stroke-width="1.85" stroke-linejoin="round"/>
        <text x="20" y="15.4" text-anchor="middle" fill="${baseFg}" font-size="8.8" font-weight="700" font-family="Sora, sans-serif">LB</text>
      </svg>`;
    }

    if (btn === 'rb') {
      return `<svg width="36" height="22" viewBox="0 0 38 24" fill="none" aria-hidden="true">
        <path d="M35.2 13.2L29.6 6.2C28.7 5.1 27.4 5.1 26.3 6.1L24.2 7.8H4.8C3.4 7.8 2.6 8.7 2.6 10.1V13.6C2.6 16.9 5.4 18.8 9.2 18.8H28.6C32.6 18.8 35.2 16.5 35.2 13.2Z" stroke="${baseFg}" stroke-width="1.85" stroke-linejoin="round"/>
        <text x="18" y="15.4" text-anchor="middle" fill="${baseFg}" font-size="8.8" font-weight="700" font-family="Sora, sans-serif">RB</text>
      </svg>`;
    }

    if (btn === 'lt') {
      return `<svg width="34" height="24" viewBox="0 0 36 24" fill="none" aria-hidden="true">
        <path d="M6.2 4.5H27.4C29.8 4.5 31.4 6.2 31.4 8.6V14.8C31.4 18.1 28.8 20 25.2 20H11.2C7.4 20 4.6 17.6 4.6 13.8V6.1C4.6 5.2 5.3 4.5 6.2 4.5Z" stroke="${baseFg}" stroke-width="1.85" stroke-linejoin="round"/>
        <text x="18" y="15.2" text-anchor="middle" fill="${baseFg}" font-size="8.8" font-weight="700" font-family="Sora, sans-serif">LT</text>
      </svg>`;
    }

    if (btn === 'rt') {
      return `<svg width="34" height="24" viewBox="0 0 36 24" fill="none" aria-hidden="true">
        <path d="M8.6 4.5H29.8C30.7 4.5 31.4 5.2 31.4 6.1V13.8C31.4 17.6 28.6 20 24.8 20H10.8C7.2 20 4.6 18.1 4.6 14.8V8.6C4.6 6.2 6.2 4.5 8.6 4.5Z" stroke="${baseFg}" stroke-width="1.85" stroke-linejoin="round"/>
        <text x="18" y="15.2" text-anchor="middle" fill="${baseFg}" font-size="8.8" font-weight="700" font-family="Sora, sans-serif">RT</text>
      </svg>`;
    }

    if (btn === 'dpad') {
      return `<svg width="24" height="24" viewBox="0 0 24 24" fill="none" aria-hidden="true">
        <circle cx="12" cy="12" r="9.6" stroke="${baseFg}" stroke-width="1.8"/>
        <path d="M10.1 6.2C10.1 5.6 10.6 5.1 11.2 5.1H12.8C13.4 5.1 13.9 5.6 13.9 6.2V10.1H17.8C18.4 10.1 18.9 10.6 18.9 11.2V12.8C18.9 13.4 18.4 13.9 17.8 13.9H13.9V17.8C13.9 18.4 13.4 18.9 12.8 18.9H11.2C10.6 18.9 10.1 18.4 10.1 17.8V13.9H6.2C5.6 13.9 5.1 13.4 5.1 12.8V11.2C5.1 10.6 5.6 10.1 6.2 10.1H10.1V6.2Z" stroke="${baseFg}" stroke-width="1.55" stroke-linejoin="round"/>
      </svg>`;
    }

    if (btn === 'dpad_down') {
      return `<svg width="24" height="24" viewBox="0 0 24 24" fill="none" aria-hidden="true">
        <circle cx="12" cy="12" r="9.6" stroke="${baseFg}" stroke-opacity="0.48" stroke-width="1.8"/>
        <path d="M10.1 6.2C10.1 5.6 10.6 5.1 11.2 5.1H12.8C13.4 5.1 13.9 5.6 13.9 6.2V10.1H17.8C18.4 10.1 18.9 10.6 18.9 11.2V12.8C18.9 13.4 18.4 13.9 17.8 13.9H13.9V17.8C13.9 18.4 13.4 18.9 12.8 18.9H11.2C10.6 18.9 10.1 18.4 10.1 17.8V13.9H6.2C5.6 13.9 5.1 13.4 5.1 12.8V11.2C5.1 10.6 5.6 10.1 6.2 10.1H10.1V6.2Z" stroke="${baseFg}" stroke-opacity="0.48" stroke-width="1.55" stroke-linejoin="round"/>
        <path d="M10.1 13.9H13.9V17.8C13.9 18.4 13.4 18.9 12.8 18.9H11.2C10.6 18.9 10.1 18.4 10.1 17.8V13.9Z" fill="${baseFg}" stroke="${baseFg}" stroke-width="1.55" stroke-linejoin="round"/>
      </svg>`;
    }

    if (btn === 'dpad_up') {
      return `<svg width="24" height="24" viewBox="0 0 24 24" fill="none" aria-hidden="true">
        <circle cx="12" cy="12" r="9.6" stroke="${baseFg}" stroke-opacity="0.48" stroke-width="1.8"/>
        <path d="M10.1 6.2C10.1 5.6 10.6 5.1 11.2 5.1H12.8C13.4 5.1 13.9 5.6 13.9 6.2V10.1H17.8C18.4 10.1 18.9 10.6 18.9 11.2V12.8C18.9 13.4 18.4 13.9 17.8 13.9H13.9V17.8C13.9 18.4 13.4 18.9 12.8 18.9H11.2C10.6 18.9 10.1 18.4 10.1 17.8V13.9H6.2C5.6 13.9 5.1 13.4 5.1 12.8V11.2C5.1 10.6 5.6 10.1 6.2 10.1H10.1V6.2Z" stroke="${baseFg}" stroke-opacity="0.48" stroke-width="1.55" stroke-linejoin="round"/>
        <path d="M10.1 10.1H13.9V6.2C13.9 5.6 13.4 5.1 12.8 5.1H11.2C10.6 5.1 10.1 5.6 10.1 6.2V10.1Z" fill="${baseFg}" stroke="${baseFg}" stroke-width="1.55" stroke-linejoin="round"/>
      </svg>`;
    }

    if (btn === 'menu') {
      return `<svg width="24" height="24" viewBox="0 0 24 24" fill="none" aria-hidden="true">
        <circle cx="12" cy="12" r="9.6" stroke="${baseFg}" stroke-width="1.85"/>
        <line x1="8.2" y1="9.2" x2="15.8" y2="9.2" stroke="${baseFg}" stroke-width="1.75" stroke-linecap="round"/>
        <line x1="8.2" y1="12" x2="15.8" y2="12" stroke="${baseFg}" stroke-width="1.75" stroke-linecap="round"/>
        <line x1="8.2" y1="14.8" x2="15.8" y2="14.8" stroke="${baseFg}" stroke-width="1.75" stroke-linecap="round"/>
      </svg>`;
    }

    if (btn === 'view') {
      return `<svg width="24" height="24" viewBox="0 0 24 24" fill="none" aria-hidden="true">
        <circle cx="12" cy="12" r="9.6" stroke="${baseFg}" stroke-width="1.85"/>
        <rect x="7.4" y="8.2" width="5.4" height="4.4" rx="1" stroke="${baseFg}" stroke-width="1.55"/>
        <rect x="11.2" y="11.2" width="5.4" height="4.4" rx="1" fill="${onLight ? '#f5f6f8' : '#0b0d11'}" stroke="${baseFg}" stroke-width="1.55"/>
      </svg>`;
    }

    return letterIcon({ confirm: 'A', cancel: 'B', west: 'X', north: 'Y' }[btn!], stroke);
  }

  const LETTERS: Record<string, string> = {
    A: 'M8.6 16.3L12 7.4L15.4 16.3M9.7 13.5H14.3',
    B: 'M9.3 7.5V16.5H12.7C14.2 16.5 15.1 15.6 15.1 14.2C15.1 12.9 14.2 12 12.6 12H9.3M9.3 7.5H12.4C13.8 7.5 14.7 8.3 14.7 9.7C14.7 11 13.8 12 12.4 12',
    X: 'M8.9 7.6L15.1 16.4M15.1 7.6L8.9 16.4',
    Y: 'M8.7 7.6L12 12.3L15.3 7.6M12 12.3V16.5'
  };

  // Un signe tracé dans un rond
  function roundIcon(path: string, stroke: string) {
    return `<svg width="24" height="24" viewBox="0 0 24 24" fill="none" aria-hidden="true">
      <circle cx="12" cy="12" r="9.6" stroke="${stroke}" stroke-width="1.85"/>
      ${path && `<path d="${path}" stroke="${stroke}" stroke-width="1.85" stroke-linecap="round" stroke-linejoin="round"/>`}
    </svg>`;
  }

  const letterIcon = (letter: string | undefined, stroke: string) => roundIcon(letter ? LETTERS[letter] : '', stroke);

  // Nintendo Switch : les lettres de Xbox à d'autres places, un X en haut et un A à droite
  function nintendoIcon(btn: string | null, onLight: boolean, colored: boolean) {
    const baseFg = onLight ? '#0b0d11' : '#f5f6f8';
    if (btn === 'l3' || btn === 'r3') return stickIcon(btn.toUpperCase(), baseFg);
    if (btn === 'menu') return roundIcon('M12 7.6V16.4M7.6 12H16.4', baseFg);
    if (btn === 'view') return roundIcon('M7.6 12H16.4', baseFg);
    if (btn === 'guide') return roundIcon('M7 12L12 7.4L17 12M8.8 11V16.2H15.2V11', baseFg);
    // L et R : une barre arrondie du côté extérieur. ZL et ZR : la même, plus haute
    const shoulder = { lb: 'L', rb: 'R', lt: 'ZL', rt: 'ZR' }[btn!];
    if (shoulder) {
      const path =
        shoulder.length === 1
          ? 'M11.5 5.4H26.4C28 5.4 29 6.4 29 8V16C29 17.6 28 18.6 26.4 18.6H5.6C4 18.6 3 17.6 3 16V13.9C3 8.8 6.4 5.4 11.5 5.4Z'
          : 'M14.5 3H26.4C28 3 29 4 29 5.6V18.4C29 20 28 21 26.4 21H5.6C4 21 3 20 3 18.4V14.5C3 7.6 7.6 3 14.5 3Z';
      const mirror = shoulder.endsWith('R') ? ' transform="matrix(-1 0 0 1 32 0)"' : '';
      return `<svg width="32" height="24" viewBox="0 0 32 24" fill="none" aria-hidden="true">
        <path d="${path}"${mirror} stroke="${baseFg}" stroke-width="1.85" stroke-linejoin="round"/>
        <text x="16" y="15.2" text-anchor="middle" fill="${baseFg}" font-size="8.8" font-weight="700" font-family="Sora, sans-serif">${shoulder}</text>
      </svg>`;
    }
    const letter = { confirm: 'A', cancel: 'B', west: 'Y', north: 'X' }[btn!];
    if (!letter) return xboxIcon(btn, onLight, colored); // la croix et le stick incliné
    const palette = onLight ? NINTENDO_COLORS_ON_LIGHT : NINTENDO_COLORS;
    return letterIcon(letter, colored ? palette[btn!] : baseFg);
  }

  function playstationIcon(btn: string | null, onLight: boolean, colored: boolean) {
    const baseFg = onLight ? '#0b0d11' : '#f5f6f8';
    if (btn === 'rs') return tiltIcon(baseFg);
    if (btn === 'l3' || btn === 'r3') return stickIcon(btn.toUpperCase(), baseFg);
    const palette = onLight ? PS_COLORS_ON_LIGHT : PS_COLORS;
    const stroke = colored && palette[btn!] ? palette[btn!] : baseFg;

    if (['lb', 'rb', 'lt', 'rt'].includes(btn!)) {
      const label = { lb: 'L1', rb: 'R1', lt: 'L2', rt: 'R2' }[btn!];
      return `<svg width="30" height="22" viewBox="0 0 32 24" fill="none" aria-hidden="true">
        <path d="M4.5 19.2C3.4 19.2 2.8 18.5 2.8 17.3V12.2C2.8 6.4 7.2 4.2 16 4.2C24.8 4.2 29.2 6.4 29.2 12.2V17.3C29.2 18.5 28.6 19.2 27.5 19.2H4.5Z" stroke="${baseFg}" stroke-width="1.85" stroke-linejoin="round"/>
        <text x="16" y="15.2" text-anchor="middle" fill="${baseFg}" font-size="8.8" font-weight="700" font-family="Sora, sans-serif">${label}</text>
      </svg>`;
    }

    if (btn === 'dpad') {
      return `<svg width="24" height="24" viewBox="0 0 24 24" fill="none" aria-hidden="true">
        <path d="M9.6 3.5C9.6 2.8 10.2 2.3 10.9 2.3H13.1C13.8 2.3 14.4 2.8 14.4 3.5V7.3L12 9.7L9.6 7.3V3.5Z" stroke="${baseFg}" stroke-width="1.6" stroke-linejoin="round"/>
        <path d="M9.6 20.5C9.6 21.2 10.2 21.7 10.9 21.7H13.1C13.8 21.7 14.4 21.2 14.4 20.5V16.7L12 14.3L9.6 16.7V20.5Z" stroke="${baseFg}" stroke-width="1.6" stroke-linejoin="round"/>
        <path d="M3.5 9.6C2.8 9.6 2.3 10.2 2.3 10.9V13.1C2.3 13.8 2.8 14.4 3.5 14.4H7.3L9.7 12L7.3 9.6H3.5Z" stroke="${baseFg}" stroke-width="1.6" stroke-linejoin="round"/>
        <path d="M20.5 9.6C21.2 9.6 21.7 10.2 21.7 10.9V13.1C21.7 13.8 21.2 14.4 20.5 14.4H16.7L14.3 12L16.7 9.6H20.5Z" stroke="${baseFg}" stroke-width="1.6" stroke-linejoin="round"/>
      </svg>`;
    }

    if (btn === 'dpad_down') {
      return `<svg width="24" height="24" viewBox="0 0 24 24" fill="none" aria-hidden="true">
        <path d="M9.6 3.5C9.6 2.8 10.2 2.3 10.9 2.3H13.1C13.8 2.3 14.4 2.8 14.4 3.5V7.3L12 9.7L9.6 7.3V3.5Z" stroke="${baseFg}" stroke-opacity="0.48" stroke-width="1.5" stroke-linejoin="round"/>
        <path d="M9.6 20.5C9.6 21.2 10.2 21.7 10.9 21.7H13.1C13.8 21.7 14.4 21.2 14.4 20.5V16.7L12 14.3L9.6 16.7V20.5Z" fill="${baseFg}" stroke="${baseFg}" stroke-width="1.5" stroke-linejoin="round"/>
        <path d="M3.5 9.6C2.8 9.6 2.3 10.2 2.3 10.9V13.1C2.3 13.8 2.8 14.4 3.5 14.4H7.3L9.7 12L7.3 9.6H3.5Z" stroke="${baseFg}" stroke-opacity="0.48" stroke-width="1.5" stroke-linejoin="round"/>
        <path d="M20.5 9.6C21.2 9.6 21.7 10.2 21.7 10.9V13.1C21.7 13.8 21.2 14.4 20.5 14.4H16.7L14.3 12L16.7 9.6H20.5Z" stroke="${baseFg}" stroke-opacity="0.48" stroke-width="1.5" stroke-linejoin="round"/>
      </svg>`;
    }

    if (btn === 'dpad_up') {
      return `<svg width="24" height="24" viewBox="0 0 24 24" fill="none" aria-hidden="true">
        <path d="M9.6 3.5C9.6 2.8 10.2 2.3 10.9 2.3H13.1C13.8 2.3 14.4 2.8 14.4 3.5V7.3L12 9.7L9.6 7.3V3.5Z" fill="${baseFg}" stroke="${baseFg}" stroke-width="1.5" stroke-linejoin="round"/>
        <path d="M9.6 20.5C9.6 21.2 10.2 21.7 10.9 21.7H13.1C13.8 21.7 14.4 21.2 14.4 20.5V16.7L12 14.3L9.6 16.7V20.5Z" stroke="${baseFg}" stroke-opacity="0.48" stroke-width="1.5" stroke-linejoin="round"/>
        <path d="M3.5 9.6C2.8 9.6 2.3 10.2 2.3 10.9V13.1C2.3 13.8 2.8 14.4 3.5 14.4H7.3L9.7 12L7.3 9.6H3.5Z" stroke="${baseFg}" stroke-opacity="0.48" stroke-width="1.5" stroke-linejoin="round"/>
        <path d="M20.5 9.6C21.2 9.6 21.7 10.2 21.7 10.9V13.1C21.7 13.8 21.2 14.4 20.5 14.4H16.7L14.3 12L16.7 9.6H20.5Z" stroke="${baseFg}" stroke-opacity="0.48" stroke-width="1.5" stroke-linejoin="round"/>
      </svg>`;
    }

    if (btn === 'menu') {
      // Options PlayStation : pilule verticale avec 3 barres horizontales
      return `<svg width="22" height="24" viewBox="0 0 24 24" fill="none" aria-hidden="true">
        <rect x="6.4" y="2.4" width="11.2" height="19.2" rx="5.6" stroke="${baseFg}" stroke-width="1.85"/>
        <line x1="9.4" y1="9.3" x2="14.6" y2="9.3" stroke="${baseFg}" stroke-width="1.7" stroke-linecap="round"/>
        <line x1="9.4" y1="12" x2="14.6" y2="12" stroke="${baseFg}" stroke-width="1.7" stroke-linecap="round"/>
        <line x1="9.4" y1="14.7" x2="14.6" y2="14.7" stroke="${baseFg}" stroke-width="1.7" stroke-linecap="round"/>
      </svg>`;
    }

    if (btn === 'view') {
      // Create : petite pilule sous trois traits
      return `<svg width="22" height="24" viewBox="0 0 24 24" fill="none" aria-hidden="true">
        <rect x="8.2" y="10" width="7.6" height="11.6" rx="3.8" stroke="${baseFg}" stroke-width="1.85"/>
        <path d="M12 2.4V6.2M5.2 4.6L7.6 7.5M18.8 4.6L16.4 7.5" stroke="${baseFg}" stroke-width="1.85" stroke-linecap="round"/>
      </svg>`;
    }

    let inner = '';
    if (btn === 'confirm') {
      // Croix
      inner = `<path d="M8.3 8.3L15.7 15.7M15.7 8.3L8.3 15.7" stroke="${stroke}" stroke-width="1.85" stroke-linecap="round"/>`;
    } else if (btn === 'cancel') {
      // Rond (double cercle concentrique)
      inner = `<circle cx="12" cy="12" r="5.5" stroke="${stroke}" stroke-width="1.85"/>`;
    } else if (btn === 'west') {
      // Carré
      inner = `<rect x="7.4" y="7.4" width="9.2" height="9.2" rx="0.8" stroke="${stroke}" stroke-width="1.85"/>`;
    } else if (btn === 'north') {
      // Triangle
      inner = `<polygon points="12,6.5 16.9,15.3 7.1,15.3" stroke="${stroke}" stroke-width="1.85" stroke-linejoin="round"/>`;
    }

    return `<svg width="24" height="24" viewBox="0 0 24 24" fill="none" aria-hidden="true">
      <circle cx="12" cy="12" r="9.6" stroke="${stroke}" stroke-width="1.85"/>
      ${inner}
    </svg>`;
  }

  function parseStyleSpec(mode: string, detectedBrand: string | null) {
    if (mode === 'playstation') return { family: 'playstation', colored: false };
    if (mode === 'playstation_color') return { family: 'playstation', colored: true };
    if (mode === 'xbox_color') return { family: 'xbox', colored: true };
    if (mode === 'xbox') return { family: 'xbox', colored: false };
    if (mode === 'nintendo_color') return { family: 'nintendo', colored: true };
    if (mode === 'nintendo') return { family: 'nintendo', colored: false };
    const fam = detectedBrand === 'playstation' || detectedBrand === 'nintendo' ? detectedBrand : 'xbox';
    return {
      family: fam,
      colored: mode === 'auto_color',
      label: { playstation: 'Auto (PS)', nintendo: 'Auto (Nintendo)' }[fam as string] || 'Auto (Xbox)'
    };
  }

  // Noms des touches dans la langue de Vesper, donnés par applyAll
  let keys = { enter: 'Entrée', escape: 'Échap', del: 'Suppr', arrows: 'Flèches', pgup: 'Page préc.', pgdn: 'Page suiv.' };

  function keyLabelFor(btn: string | null, el: Element | null) {
    if (!el || !btn) return null;
    if (el.hasAttribute('data-key-label')) {
      const custom = el.getAttribute('data-key-label');
      return custom || null;
    }
    if (el.closest<HTMLElement>('#tvHeader')) return null;
    if (el.closest<HTMLElement>('#restScreen')) return btn === 'north' ? 'Y' : null;
    if (el.closest<HTMLElement>('#clipViewer')) {
      return { confirm: keys.enter, cancel: keys.escape, lb: 'Q', rb: 'E', west: keys.del }[btn] || null;
    }
    if (el.closest<HTMLElement>('#setupModal')) {
      return { confirm: keys.enter, cancel: keys.escape }[btn] || null;
    }
    if (el.closest<HTMLElement>('#notifStack, #sessionCard')) {
      return { view: 'Ctrl+Z', west: 'F' }[btn] || null;
    }
    if (el.closest<HTMLElement>('#gameHub')) {
      return { confirm: keys.enter, cancel: keys.escape, west: 'F', north: 'Y', lb: 'Q', rb: 'E' }[btn] || null;
    }
    if (el.closest<HTMLElement>('.hero-actions, .tv-stage:is(.look-console, .look-minimal) > .stage-hints')) {
      return { confirm: keys.enter, cancel: keys.escape, west: 'F', view: 'I', north: 'Y', dpad_up: '↑', dpad_down: '↓' }[btn] || null;
    }
    if (el.closest<HTMLElement>('#themeShop, #quickMenu, #giftPanel') && (btn === 'west' || btn === 'north')) return btn === 'west' ? 'F' : 'Y';
    if (el.closest<HTMLElement>('#rowName')) {
      return { lt: keys.pgup, rt: keys.pgdn }[btn] || null;
    }
    return (
      {
        confirm: keys.enter,
        cancel: keys.escape,
        dpad: keys.arrows,
        dpad_down: '↓',
        lb: 'Q',
        rb: 'E',
        lt: keys.pgup,
        rt: keys.pgdn,
        l3: '/',
        r3: 'T',
        rs: '⇧ Page',
        menu: 'M'
      }[btn] || null
    );
  }

  window.VesperGlyphs = {
    swapped: false, // Accessibilité : les boutons Valider et Retour sont échangés
    render(family, name, onLight, colored) {
      const btn = (this.swapped && { confirm: 'cancel', cancel: 'confirm' }[name!]) || name;
      const icon = family === 'playstation' ? playstationIcon : family === 'nintendo' ? nintendoIcon : xboxIcon;
      return icon(btn, Boolean(onLight), Boolean(colored));
    },
    keyLabelFor,
    applyAll(configuredMode, detectedBrand, usingPad = true, keyNames = null) {
      if (keyNames) keys = keyNames;
      const pad = Boolean(usingPad);
      const spec = parseStyleSpec(configuredMode, detectedBrand);
      if (document.documentElement) {
        document.documentElement.classList.toggle('input-pad', pad);
        document.documentElement.classList.toggle('input-kbd', !pad);
      }
      document.querySelectorAll<HTMLElement>('[data-pad-btn]').forEach((el) => {
        const btn = el.getAttribute('data-pad-btn');
        const onLight = el.getAttribute('data-pad-theme') === 'on-light';
        if (pad) {
          const cacheKey = `pad|${this.swapped ? 1 : 0}|${spec.family}|${spec.colored ? 1 : 0}|${onLight ? 1 : 0}|${btn}`;
          el.classList.remove('is-key-cap', 'pad-hint-empty');
          if (el.dataset.glyphKey !== cacheKey) {
            el.dataset.glyphKey = cacheKey;
            el.innerHTML = this.render(spec.family, btn, onLight, spec.colored);
          }
          return;
        }
        const label = keyLabelFor(btn, el);
        if (!label) {
          el.classList.remove('is-key-cap');
          el.classList.add('pad-hint-empty');
          if (el.dataset.glyphKey !== 'kbd|empty') {
            el.dataset.glyphKey = 'kbd|empty';
            el.innerHTML = '';
          }
          return;
        }
        const cacheKey = `kbd|${onLight ? 1 : 0}|${label}`;
        el.classList.remove('pad-hint-empty');
        el.classList.add('is-key-cap');
        if (el.dataset.glyphKey !== cacheKey) {
          el.dataset.glyphKey = cacheKey;
          el.innerHTML = `<kbd class="key-cap${onLight ? ' on-light' : ''}">${label}</kbd>`;
        }
      });
      document.querySelectorAll<HTMLElement>('.pad-hints > span').forEach((item) => {
        const glyphs = item.querySelectorAll<HTMLElement>('[data-pad-btn]');
        if (!glyphs.length) return;
        const allEmpty = Array.from(glyphs).every((g) => g.classList.contains('pad-hint-empty'));
        item.classList.toggle('pad-hint-empty', allEmpty);
      });
    }
  };
})();
