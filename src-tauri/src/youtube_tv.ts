// Ajouté à la page de YouTube TV avant son chargement, voir tv_page.rs.
// Le lecteur demande ce que l'appareil sait lire, avec des valeurs absurdes au milieu (9999 images par seconde).
// Une télé les refuse. Chrome ignore ces précisions et dit oui à tout : YouTube ne le croit plus et s'arrête à 720p.
// Idée reprise de VacuumTube (licence MIT) : https://github.com/shy1132/VacuumTube
(() => {
  if (location.hostname !== 'www.youtube.com' || typeof MediaSource === 'undefined') return;

  const onHdrScreen = () => matchMedia('(dynamic-range: high)').matches;
  const upTo = (limit: number) => (value: unknown) => Number(value) > 0 && Number(value) <= limit;
  const checks: Record<string, (value: string) => boolean> = {
    width: upTo(7680),
    height: upTo(4320),
    framerate: upTo(120),
    bitrate: upTo(200_000_000),
    channels: upTo(8),
    eotf: (value) => value === 'bt709' || (['smpte2084', 'arib-std-b67'].includes(value) && onHdrScreen()),
    cryptoblockformat: (value) => value === 'subsample',
    'decode-to-texture': (value) => value === 'true' || value === 'false'
  };
  // Courbe HDR (16 : PQ, 18 : HLG) écrite dans le nom du codec
  const isHdr = (codec: string) => {
    const parts = codec.trim().split('.');
    return ['16', '18'].includes(({ vp09: parts[6], av01: parts[7] } as Record<string, string>)[parts[0]]);
  };

  const chrome = MediaSource.isTypeSupported.bind(MediaSource);
  MediaSource.isTypeSupported = (type) => {
    const [format, ...params] = String(type).split(';').map((part) => part.trim());
    const known = [format];
    for (const param of params) {
      const [name, ...rest] = param.split('=');
      const value = rest.join('=').trim().replace(/^"|"$/g, '');
      const check = checks[name.trim().toLowerCase()];
      if (check) {
        if (!check(value)) return false;
        continue;
      }
      if (name.trim().toLowerCase() === 'codecs' && value.split(',').some(isHdr) && !onHdrScreen()) return false;
      known.push(param);
    }
    return chrome(known.join('; '));
  };
})();
