/* Le ciel du démarrage : les étoiles, et devant elles vos cinq derniers jeux terminés. L'ours les éclaire en
   s'éveillant ; la dernière planète naît devant vous, avec son nom */
import { hslRgb, makePlanetPainter } from './planet-painter.js';
import { diceOf, planetOf, skyPlanets } from './planets.js';
import type { Planet, PlanetPainter, Skin } from './planet-painter.js';
import type { SkyPlanet } from './planets.js';

// Dans un écran de 1600 sur 900, comme les étoiles. La dernière née d'abord
const WIDE = 1600;
const TALL = 900;
const PLACES = [[1330, 262], [286, 236], [1290, 682], [352, 706], [112, 470]];
const BEAR = [800, 420];
const AWAKE = 0.95; // s : l'écran de l'ours s'allume, voir boot-light dans la feuille de style
const BIRTH = 1.65;

interface Actor extends SkyPlanet {
  planet: Planet;
  skin: Skin | null;
  /** Quand il commence à paraître, une fois ses cartes arrivées */
  from: number;
  phase: number;
  turn: number;
}

export interface BootSky {
  play(): void;
  close(): void;
}

const unit = (v: number) => Math.max(0, Math.min(1, v));
const mix = (a: number, b: number, k: number) => a + (b - a) * k;
const slowing = (v: number) => 1 - (1 - unit(v)) ** 3;
/** Dépasse un peu, puis se pose */
const springing = (v: number) => 1 + 2.2 * (unit(v) - 1) ** 3 + 1.2 * (unit(v) - 1) ** 2;

/** Null s'il n'y a pas encore de jeu terminé : les étoiles seules, comme avant */
export function openBootSky(boot: HTMLElement): BootSky | null {
  const actors = skyPlanets()
    .toReversed()
    .flatMap((p, i): Actor[] => {
      const planet = planetOf(p.world, p.ring);
      if (!planet) return [];
      const roll = diceOf(planet.seed + 1);
      return [{ ...p, planet, skin: null, from: i ? 0.1 + i * 0.09 : BIRTH, phase: roll() * 6.3, turn: roll() * 6.28 }];
    });
  if (!actors.length) return null;

  const canvas = document.createElement('canvas');
  canvas.className = 'boot-planets';
  const birth = document.createElement('span');
  birth.className = 'boot-birth';
  birth.innerHTML = '<i></i><b></b>';
  birth.querySelector('b')!.textContent = actors[0].title;
  boot.querySelector('.boot-stars')?.after(birth, canvas);

  let painter: PlanetPainter | null = null;
  let start = 0;
  let frame = 0;
  let closed = false;

  // Le même cadrage que les étoiles (« slice »)
  const frameOf = () => {
    const scale = Math.max(boot.clientWidth / WIDE, boot.clientHeight / TALL);
    return { scale, left: (boot.clientWidth - WIDE * scale) / 2, top: (boot.clientHeight - TALL * scale) / 2 };
  };
  const radius = (actor: Actor) => 34 + 36 * actor.size;
  /** Le bord de l'écran ne coupe ni une planète, ni ses anneaux */
  const inside = (actor: Actor, x: number) => {
    const { scale, left } = frameOf();
    const edge = (radius(actor) * (actor.ring ? 2.3 : 1) + 14) * scale;
    return Math.max(edge, Math.min(boot.clientWidth - edge, left + x * scale));
  };

  function draw() {
    frame = requestAnimationFrame(draw);
    if (!painter || !start) return;
    const t = (performance.now() - start) / 1000;
    const dots = Math.min(2, window.devicePixelRatio || 1);
    const [width, height] = [boot.clientWidth, boot.clientHeight].map((v) => Math.round(v * dots));
    if (canvas.width !== width || canvas.height !== height) Object.assign(canvas, { width, height });
    painter.clear();
    const { scale, top } = frameOf();
    actors.forEach((actor, i) => {
      if (!actor.skin || t < actor.from) return;
      const fresh = i === 0;
      if (fresh) announce();
      const r = radius(actor);
      const near = fresh ? 0 : 0.13 * (1 - slowing((t - 0.05) / 2.2));
      const x = mix(PLACES[i][0], BEAR[0], near) + Math.cos(t * 0.5 + actor.phase) * 2.2;
      const y = mix(PLACES[i][1], BEAR[1], near) + Math.sin(t * 0.7 + actor.phase) * 4;
      const [dx, dy] = [BEAR[0] - x, BEAR[1] - y];
      const far = Math.hypot(dx, dy);
      const since = (t - actor.from) / 0.7;
      painter!.draw(actor.planet, actor.skin, {
        x: inside(actor, x) * dots,
        y: (top + y * scale) * dots,
        r: r * (fresh ? springing(since) : slowing(since)) * scale * dots,
        spin: actor.turn + t * 0.1,
        // L'ours est le soleil
        sun: [(dx / far) * 0.8, (-dy / far) * 0.8, 0.42],
        lit: fresh ? 1 : unit(((t - AWAKE) * 1500 - far + 260) / 420),
        drift: t * 0.002 + actor.phase,
        alpha: 1
      });
    });
  }

  /** Son nom et son halo */
  function announce() {
    if (birth.classList.contains('born')) return;
    const { scale, top } = frameOf();
    const [r, g, b] = hslRgb(actors[0].planet.hue, Math.min(1, actors[0].planet.strength * 0.9 + 0.1), 0.62).map((v) => Math.round(v * 255));
    const size = radius(actors[0]) * scale;
    const x = inside(actors[0], PLACES[0][0]);
    // Un long titre reste dans l'écran
    const room = 2 * Math.min(x, boot.clientWidth - x);
    birth.style.cssText = `left:${x}px;top:${top + PLACES[0][1] * scale}px;--r:${size}px;--room:${room}px;--tint:rgb(${r}, ${g}, ${b})`;
    birth.classList.add('born');
  }

  async function prepare() {
    painter = await makePlanetPainter(canvas);
    if (!painter || closed) return painter?.close();
    await Promise.all(
      actors.map(async (actor) => {
        actor.skin = await painter!.load(actor.planet);
        if (start) actor.from = Math.max(actor.from, (performance.now() - start) / 1000);
      })
    );
  }
  // Sans carte graphique, ou sans ses cartes : il reste les étoiles
  prepare().catch(() => {});

  return {
    play() {
      start = performance.now();
      draw();
    },
    close() {
      closed = true;
      cancelAnimationFrame(frame);
      painter?.close();
      canvas.remove();
      birth.remove();
    }
  };
}
