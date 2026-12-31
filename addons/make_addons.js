// Génère les add-ons groupés (catalogue Marketplace) dans addons/bundled/.
const fs = require('fs');
const path = require('path');
const root = path.join(__dirname, 'bundled');

const write = (rel, value) => {
  const file = path.join(root, rel);
  fs.mkdirSync(path.dirname(file), { recursive: true });
  fs.writeFileSync(file, JSON.stringify(value, null, 2) + '\n', 'utf8');
};

const themes = [
  {
    id: 'liner.aurora', name: 'Aurore boréale',
    desc: "Violet électrique et vert menthe sur une nuit polaire.",
    tags: ['sombre', 'violet', 'signature'],
    tokens: { '--bg': '#070912', '--bg-elev': '#0e1322', '--bg-light': '#f2f4fb', '--surface-light': '#ffffff', '--accent': '#6d8bff', '--accent-light': '#4f46e5', '--accent-2': '#3ef0c8' },
  },
  {
    id: 'liner.ember', name: 'Braise',
    desc: "Orange incandescent et rouge sombre, chaud pour les soirées d'hiver.",
    tags: ['sombre', 'orange', 'chaud'],
    tokens: { '--bg': '#0d0806', '--bg-elev': '#1a110d', '--bg-light': '#fbf3ee', '--surface-light': '#fffaf7', '--accent': '#ff7a45', '--accent-light': '#c2410c', '--accent-2': '#ffd166' },
  },
  {
    id: 'liner.forest', name: 'Sous-bois',
    desc: "Vert profond et mousse humide, calme et organique.",
    tags: ['sombre', 'vert', 'nature'],
    tokens: { '--bg': '#050b08', '--bg-elev': '#0c1712', '--bg-light': '#f0f7f2', '--surface-light': '#fbfffc', '--accent': '#4ade80', '--accent-light': '#047857', '--accent-2': '#a7f3d0' },
  },
  {
    id: 'liner.paper', name: 'Papier de riz',
    desc: "Encre sépia sur papier chaud, pensé pour les yeux fatigués.",
    tags: ['clair', 'papier', 'lecture'],
    tokens: { '--bg': '#1a1510', '--bg-elev': '#261f18', '--bg-light': '#f5efe4', '--surface-light': '#fffdf8', '--accent': '#e0a36c', '--accent-light': '#a1522a', '--accent-2': '#c9b28c' },
  },
  {
    id: 'liner.rose', name: 'Rose poudré',
    desc: "Prune nocturne et rose tendre, doux et lumineux.",
    tags: ['rose', 'doux', 'sombre'],
    tokens: { '--bg': '#0e070b', '--bg-elev': '#1b1017', '--bg-light': '#fdf2f8', '--surface-light': '#fffafd', '--accent': '#f472b6', '--accent-light': '#be185d', '--accent-2': '#fbcfe8' },
  },
  {
    id: 'liner.terminal', name: 'Terminal',
    desc: "Vert phosphore sur noir absolu, pour les puristes du clavier.",
    tags: ['sombre', 'vert', 'mono', 'terminal'],
    tokens: { '--bg': '#020403', '--bg-elev': '#07100a', '--bg-light': '#eef7ef', '--surface-light': '#f8fff9', '--accent': '#33ff88', '--accent-light': '#15803d', '--accent-2': '#a3e635' },
  },
];

for (const t of themes) {
  write(`${t.id}/addon.json`, {
    id: t.id, name: t.name, version: '1.0.0', type: 'theme', description: t.desc,
    author: 'Liner', homepage: 'https://github.com/liner/liner', entry: 'theme.json',
    tags: t.tags, hears: '>=0.1.0',
  });
  write(`${t.id}/theme.json`, { tokens: t.tokens });
}

const plugins = [
  {
    id: 'liner.lyrics-clean', name: 'Paroles épurées',
    desc: "Retire les crédits et les lignes répétées, adoucit le brouillard et resserre les paroles.",
    tags: ['paroles', 'épuré'],
    effects: { lyrics_clean: true, lyrics_fog: false, lyrics_font_scale: 0.94 },
  },
  {
    id: 'liner.audio-comfort', name: 'Confort auditif +',
    desc: "Abaisse le plafond du limiteur à 85 % et adoucit les attaques pour protéger les oreilles.",
    tags: ['audio', 'limiteur', 'sécurité'],
    effects: { limiter_ceiling: 0.85 },
  },
  {
    id: 'liner.signature', name: 'Signature Liner',
    desc: "Remplace le filigrane par « LINER · SON NATIF » avec une opacité renforcée.",
    tags: ['watermark', 'marque'],
    effects: { watermark_text: 'LINER · SON NATIF', watermark_opacity: 0.55 },
  },
  {
    id: 'liner.overlay-zen', name: 'Overlay Zen',
    desc: "Un overlay plus discret : opacité 82 % et filigrane minimal.",
    tags: ['overlay', 'discret'],
    effects: { overlay_opacity: 0.82, watermark_text: 'Liner', watermark_opacity: 0.32 },
  },
];

for (const p of plugins) {
  write(`${p.id}/addon.json`, {
    id: p.id, name: p.name, version: '1.0.0', type: 'plugin', description: p.desc,
    author: 'Liner', homepage: 'https://github.com/liner/liner', entry: 'effects.json',
    tags: p.tags, hears: '>=0.1.0',
  });
  write(`${p.id}/effects.json`, { effects: p.effects });
}
console.log('add-ons generated');
