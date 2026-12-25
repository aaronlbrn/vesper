/* Dessine des planètes avec la carte graphique. Leurs cartes (couleur, relief, brillance) sont fabriquées une seule
   fois par le moteur, voir planets.rs ; ici, elles sont seulement éclairées */

export type PlanetKind = 'earth' | 'giant' | 'lava' | 'ice' | 'desert' | 'moon' | 'mist';

export interface Planet {
  /** « lava-14-100-1a2b » : sorte, teinte, force de la couleur, graine. Le nom de ses cartes */
  world: string;
  kind: PlanetKind;
  hue: number;
  strength: number;
  seed: number;
  /** Des anneaux pour un jeu fini à 100 % */
  ring: boolean;
  tilt: number;
  lean: number;
}

/** Ses textures, une fois arrivées */
export interface Skin {
  color: WebGLTexture;
  data: WebGLTexture;
  rings: WebGLTexture | null;
}

export interface PlanetView {
  /** Centre et rayon, en pixels de la toile */
  x: number;
  y: number;
  r: number;
  spin: number;
  /** Direction du soleil ; y monte */
  sun: readonly [number, number, number];
  lit: number;
  /** Avance des nuages */
  drift: number;
  alpha: number;
}

export interface PlanetPainter {
  load(planet: Planet): Promise<Skin>;
  forget(skin: Skin): void;
  clear(): void;
  draw(planet: Planet, skin: Skin, view: PlanetView): void;
  close(): void;
}

const MAPS = 1; // le VERSION de planets.rs
const MAPS_URL = 'http://vesper-art.localhost/planet/';

const LOOKS: Record<PlanetKind, { bump: number; clouds: number; airy: number; sunny: number; glow: number }> = {
  earth: { bump: 1.05, clouds: 1, airy: 1, sunny: 1.9, glow: 0 },
  giant: { bump: 0.55, clouds: 0, airy: 0.75, sunny: 1.65, glow: 0 },
  mist: { bump: 0.4, clouds: 0, airy: 1.15, sunny: 1.6, glow: 0 },
  lava: { bump: 1.2, clouds: 0, airy: 0.75, sunny: 1.9, glow: 1 },
  ice: { bump: 1.2, clouds: 0.16, airy: 1, sunny: 1.32, glow: 0 },
  desert: { bump: 1.35, clouds: 0.1, airy: 0.7, sunny: 1.75, glow: 0 },
  moon: { bump: 1.15, clouds: 0, airy: 0, sunny: 1.9, glow: 0 }
};

const VERTEX = `#version 300 es
layout(location = 0) in vec2 a;
void main() { gl_Position = vec4(a, 0, 1); }`;

const FRAGMENT = `#version 300 es
precision highp float;
uniform float uR, uAlpha, uSpin, uTilt, uLean, uLit, uRing, uClouds, uDrift, uBump, uGlow, uAiry, uSunny;
uniform vec2 uCenter;
uniform vec3 uSun, uAir;
uniform sampler2D uColor, uData, uCloud, uRings;
out vec4 frag;
const float PI = 3.14159265;

mat3 rotX(float a) { float c = cos(a), s = sin(a); return mat3(1, 0, 0, 0, c, s, 0, -s, c); }
mat3 rotY(float a) { float c = cos(a), s = sin(a); return mat3(c, 0, -s, 0, 1, 0, s, 0, c); }
mat3 rotZ(float a) { float c = cos(a), s = sin(a); return mat3(c, s, 0, -s, c, 0, 0, 0, 1); }
vec2 at(vec3 p, float turn) { return vec2(atan(p.z, p.x) / (2. * PI) + turn, .5 - asin(clamp(p.y, -1., 1.)) / PI); }
vec3 real(vec3 c) { return pow(c, vec3(2.2)); }
vec4 ringAt(float d, float w) {
  vec4 c = textureLod(uRings, vec2((clamp(d, 1.30, 2.36) - 1.30) / 1.06, .5), log2(max(1., w * 966.)));
  c.a *= smoothstep(1.30, 1.30 + w, d) * (1. - smoothstep(2.35 - w, 2.35, d));
  return c;
}

void main() {
  vec2 uv = (gl_FragCoord.xy - uCenter) / uR;
  float d = length(uv), px = 1. / uR;
  vec3 S = normalize(uSun);
  mat3 T = rotZ(uTilt) * rotX(uLean);
  vec3 axis = T * vec3(0, 1, 0);
  vec3 col = vec3(0);
  float alpha = 0.;

  // L'air, autour
  vec2 side = d > 0. ? uv / d : vec2(0);
  float toSun = clamp(dot(side, normalize(S.xy + 1e-4)) * .5 + .5, 0., 1.);
  if (d >= 1. - px) {
    float g = (exp(-(d - 1.) * 26.) * .62 + exp(-(d - 1.) * 6.) * .15) * mix(.03, 1., pow(toSun, 1.7)) * uAiry * (1. - smoothstep(1.3, 1.6, d));
    col = uAir * g * uLit;
    alpha = clamp(max(col.r, max(col.g, col.b)) * 1.15, 0., 1.);
  }

  float disc = 1. - smoothstep(1. - 1.6 * px, 1. + .4 * px, d), r2 = min(d, 1.), zs = sqrt(max(0., 1. - r2 * r2));
  vec3 n = normalize(vec3(uv, max(zs, .02)));
  mat3 L = rotY(uSpin);
  vec3 p = (n * T) * L, s = (S * T) * L, v = (vec3(0, 0, 1) * T) * L;
  // La couture de la carte ne doit pas se voir : la pente y est recalculée
  vec2 m = at(p, 0.), dx = dFdx(m), dy = dFdy(m);
  dx.x -= floor(dx.x + .5);
  dy.x -= floor(dy.x + .5);
  if (disc > 0.) {
    vec3 base = real(textureGrad(uColor, m, dx, dy).rgb), data = textureGrad(uData, m, dx, dy).rgb;
    vec2 slope = atanh(clamp(data.rg * 2. - 1., -.97, .97)) * uBump;
    vec3 east = normalize(vec3(-p.z, 0., p.x) + 1e-5), north = cross(east, p);
    north *= sign(north.y + 1e-5);
    vec3 b = normalize(p - east * slope.x - north * slope.y);
    float low = dot(p, s), ndl = dot(b, s), shine = uGlow > .5 ? 0. : data.b;
    float day = smoothstep(-.10, .22, low) * clamp(ndl * 1.08 + .05, 0., 1.25);
    // L'ombre des anneaux
    if (uRing > 0.) {
      float t = -dot(axis, n) / dot(axis, S);
      if (t > 0.) day *= 1. - .80 * ringAt(length(n + S * t), .01).a;
    }
    vec3 warm = mix(vec3(1.30, .58, .30), vec3(1.), smoothstep(-.04, .34, low)), sun = vec3(1.05, 1.01, .95) * warm * uSunny;
    vec3 c = base * sun * day;
    // Le reflet du soleil sur la mer et la glace
    float spec = max(dot(mix(p, b, .4), normalize(s + v)), 0.);
    c += shine * sun * vec3(1., .93, .80) * (pow(spec, 340.) * .20 + pow(spec, 40.) * .055) * smoothstep(0., .2, low);
    if (uClouds > 0.) {
      float cl = textureGrad(uCloud, m + vec2(uDrift, 0.), dx, dy).r * uClouds;
      vec2 ms = at(normalize(p + s * .030), uDrift);
      c *= 1. - .62 * textureGrad(uCloud, ms, dx, dy).r * uClouds * smoothstep(0., .25, low);
      float soft = textureGrad(uCloud, at(normalize(p + s * .018), uDrift), dx * 2., dy * 2.).r * uClouds;
      vec3 white = vec3(.93, .95, 1.) * warm * 1.62 * smoothstep(-.12, .26, low) * clamp(low + .12, 0., 1.) * (1.02 - .42 * soft);
      c = mix(c, white, cl);
    }
    c += uGlow * base * data.b * 1.9 * mix(.75, 1., 1. - smoothstep(-.1, .4, low)) * uLit;
    c += base * vec3(.030, .042, .075);
    // L'air s'épaissit au bord, et rougit là où le jour finit
    float rim = 1. - zs, lit = smoothstep(-.22, .50, low);
    vec3 haze = uAir * mix(vec3(1.25, .70, .52), vec3(1.), smoothstep(-.05, .35, low));
    c = mix(c, haze * lit * 1.25, clamp(pow(rim, 2.6) * .78 * uAiry, 0., 1.));
    c += haze * lit * pow(rim, 6.) * .75 * uAiry;
    c *= mix(.07, 1., uLit);
    col = mix(col, c, disc);
    alpha = mix(alpha, 1., disc);
  }
  if (uRing > 0.) {
    float z = -(axis.x * uv.x + axis.y * uv.y) / axis.z;
    vec3 q = vec3(uv, z);
    float far = length(q);
    vec4 ring = ringAt(far, max(px, length(vec2(dFdx(far), dFdy(far))) * 1.2));
    ring.a *= z > 0. ? 1. : smoothstep(1. - px, 1. + px, d);
    if (ring.a > 0.) {
      float along = dot(q, S), shade = along < 0. ? smoothstep(.95, 1.03, length(q - along * S)) : 1.;
      float a = min(1., ring.a * 1.12) * .97;
      col = mix(col, real(ring.rgb) * (.025 + 1.25 * shade) * mix(.09, 1., uLit), a);
      alpha += (1. - alpha) * a;
    }
  }
  col = col * (2.51 * col + .03) / (col * (2.43 * col + .59) + .14);
  col = pow(clamp(col, 0., 1.), vec3(1. / 2.2)) + (fract(sin(dot(gl_FragCoord.xy, vec2(12.9898, 78.233))) * 43758.5453) - .5) / 255.;
  frag = vec4(col * alpha, alpha) * uAlpha;
}`;

export function hslRgb(hue: number, s: number, l: number): [number, number, number] {
  const h = ((hue % 360) + 360) % 360;
  const f = (n: number) => {
    const k = (n + h / 30) % 12;
    return l - s * Math.min(l, 1 - l) * Math.max(-1, Math.min(k - 3, 9 - k, 1));
  };
  return [f(0), f(8), f(4)];
}

/** La couleur de l'air, en lumière réelle */
function airOf({ kind, hue, strength }: Planet) {
  const sea = kind === 'earth';
  const lava = kind === 'lava';
  const shade = lava ? hue + 6 : hue + (sea ? -4 : 6);
  return hslRgb(shade, Math.min(1, (sea ? 0.85 : 0.7) * strength + 0.1), lava ? 0.52 : 0.66).map((c) => c ** 2.2);
}

/** Décodée hors de la page : rien ne saute pendant que les planètes arrivent */
async function picture(url: string) {
  const answer = await fetch(url);
  if (!answer.ok) throw new Error(`${url} : ${answer.status}`);
  return createImageBitmap(await answer.blob(), { colorSpaceConversion: 'none', premultiplyAlpha: 'none' });
}

export const mapsOf = (world: string) => ['color', 'data'].map((map) => `${MAPS_URL}${world}-${map}?v=${MAPS}`);

/** Des centaines de fils, une grande coupure, comme Saturne */
function ringPixels({ hue, strength, seed }: Planet) {
  const width = 1024;
  const pixels = new Uint8Array(width * 4);
  let a = (seed % 9973) * 7919 + 13;
  const roll = () => (a = (Math.imul(a, 1103515245) + 12345) & 0x7fffffff) / 0x7fffffff;
  const waves = Array.from({ length: 26 }, (_, i) => [3 + i * i * 0.55 + roll() * 4, roll() * 6.28, 1 / (1 + i * 0.16)]);
  const unit = (v: number) => Math.max(0, Math.min(1, v));
  for (let i = 0; i < width; i++) {
    const x = i / width;
    const k = waves.reduce((sum, [f, o, w]) => sum + Math.sin(x * f * 6.28 + o) * w, 0) / 7;
    const inner = unit((x - 0.02) / 0.26);
    const gap = 1 - Math.exp(-(((x - 0.63) / 0.022) ** 2));
    const slit = 1 - 0.8 * Math.exp(-(((x - 0.885) / 0.006) ** 2));
    const dense = unit(0.12 + 0.9 * inner + 0.34 * k * (0.35 + inner)) * gap * slit * unit((0.985 - x) / 0.02) * (x > 0.65 ? 0.8 : 1);
    const color = hslRgb(hue - 3 + k * 9, Math.min(0.55, 0.6 * strength), 0.4 + 0.22 * inner + 0.26 * k);
    pixels.set([...color, dense].map((v) => Math.round(255 * unit(v))), i * 4);
  }
  return { width, pixels };
}

/** Attend sans bloquer la page : la carte graphique traduit le dessin de son côté */
async function compiled(gl: WebGL2RenderingContext) {
  const program = gl.createProgram();
  for (const [type, source] of [[gl.VERTEX_SHADER, VERTEX], [gl.FRAGMENT_SHADER, FRAGMENT]] as const) {
    const shader = gl.createShader(type)!;
    gl.shaderSource(shader, source);
    gl.compileShader(shader);
    gl.attachShader(program, shader);
  }
  gl.linkProgram(program);
  const parallel = gl.getExtension('KHR_parallel_shader_compile');
  while (parallel && !gl.isContextLost() && !gl.getProgramParameter(program, parallel.COMPLETION_STATUS_KHR)) {
    await new Promise((done) => setTimeout(done, 12));
  }
  return gl.getProgramParameter(program, gl.LINK_STATUS) ? program : null;
}

/** Null sans carte graphique capable : l'écran reste beau avec ses étoiles seules */
export async function makePlanetPainter(canvas: HTMLCanvasElement): Promise<PlanetPainter | null> {
  const gl = canvas.getContext('webgl2', { alpha: true, premultipliedAlpha: true, antialias: false, depth: false });
  const program = gl && (await compiled(gl));
  if (!gl || !program) return null;
  gl.useProgram(program);
  gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
  gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW);
  gl.enableVertexAttribArray(0);
  gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);
  gl.enable(gl.BLEND);
  gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
  gl.pixelStorei(gl.UNPACK_COLORSPACE_CONVERSION_WEBGL, gl.NONE);

  const places = new Map<string, WebGLUniformLocation | null>();
  const place = (name: string) => {
    if (!places.has(name)) places.set(name, gl.getUniformLocation(program, name));
    return places.get(name)!;
  };
  ['uColor', 'uData', 'uCloud', 'uRings'].forEach((name, i) => gl.uniform1i(place(name), i));

  const fine = gl.getExtension('EXT_texture_filter_anisotropic');
  const texture = (wrap: number, fill: () => void) => {
    const made = gl.createTexture();
    gl.bindTexture(gl.TEXTURE_2D, made);
    fill();
    gl.generateMipmap(gl.TEXTURE_2D);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, wrap);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR);
    if (fine) gl.texParameterf(gl.TEXTURE_2D, fine.TEXTURE_MAX_ANISOTROPY_EXT, 8);
    return made;
  };
  const fromPixels = (width: number, pixels: Uint8Array) =>
    texture(gl.CLAMP_TO_EDGE, () => gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, width, 1, 0, gl.RGBA, gl.UNSIGNED_BYTE, pixels));
  const fromUrl = async (url: string) => {
    const image = await picture(url);
    const made = texture(gl.REPEAT, () => gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, image));
    image.close();
    return made;
  };

  const none = fromPixels(1, new Uint8Array(4));
  // Deux ciels pour tout le monde. Sans eux, la planète est dessinée sans nuages
  const skies: (WebGLTexture | null)[] = [null, null];
  const asked = new Set<number>();
  const skyOf = ({ kind, seed }: Planet) => (LOOKS[kind].clouds ? seed % 2 : -1);
  const loadSky = async (i: number) => {
    if (i < 0 || asked.has(i)) return;
    asked.add(i);
    skies[i] = await fromUrl(`assets/planets/clouds-${i}.webp`).catch(() => null);
  };

  return {
    async load(planet) {
      const [[color, data]] = await Promise.all([Promise.all(mapsOf(planet.world).map(fromUrl)), loadSky(skyOf(planet))]);
      const rings = planet.ring ? ringPixels(planet) : null;
      return { color, data, rings: rings && fromPixels(rings.width, rings.pixels) };
    },
    forget: ({ color, data, rings }) => [color, data, rings].forEach((made) => gl.deleteTexture(made)),
    clear() {
      gl.viewport(0, 0, canvas.width, canvas.height);
      gl.clearColor(0, 0, 0, 0);
      gl.clear(gl.COLOR_BUFFER_BIT);
    },
    draw(planet, skin, { x, y, r, spin, sun, lit, drift, alpha }) {
      if (r < 0.5 || alpha <= 0) return;
      const look = LOOKS[planet.kind];
      const half = Math.ceil(r * (planet.ring ? 2.42 : 1.62));
      const up = canvas.height - y;
      gl.viewport(Math.floor(x) - half, Math.floor(up) - half, half * 2 + 1, half * 2 + 1);
      const sky = skies[skyOf(planet)] ?? null;
      [skin.color, skin.data, sky || none, skin.rings || none].forEach((made, i) => {
        gl.activeTexture(gl.TEXTURE0 + i);
        gl.bindTexture(gl.TEXTURE_2D, made);
      });
      const values = {
        uR: r, uAlpha: alpha, uSpin: spin, uTilt: planet.tilt, uLean: planet.lean, uLit: lit, uRing: planet.ring ? 1 : 0,
        uClouds: sky ? look.clouds : 0, uDrift: drift, uBump: look.bump, uGlow: look.glow, uAiry: look.airy, uSunny: look.sunny
      };
      for (const [name, value] of Object.entries(values)) gl.uniform1f(place(name), value);
      gl.uniform2f(place('uCenter'), x, up);
      gl.uniform3f(place('uSun'), ...sun);
      gl.uniform3fv(place('uAir'), airOf(planet));
      gl.drawArrays(gl.TRIANGLES, 0, 3);
    },
    // Rend tout de suite la mémoire de la carte graphique au prochain jeu
    close: () => gl.getExtension('WEBGL_lose_context')?.loseContext()
  };
}
