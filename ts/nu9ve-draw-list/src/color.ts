/** A color as the list carries it: 0xRRGGBB, and the alpha apart (sRGB, not premultiplied). */
export interface Color {
  readonly rgb: number;
  readonly alpha: number;
}

const NAMED: Record<string, Color> = {
  transparent: { rgb: 0, alpha: 0 },
  black: { rgb: 0, alpha: 1 },
  white: { rgb: 0xffffff, alpha: 1 },
};
const cache = new Map<string, Color>();

/** Reads `#rgb`, `#rgba`, `#rrggbb`, `#rrggbbaa`, `rgb()` and `rgba()`. Anything else throws: a canvas would ignore it. */
export function parseColor(text: string): Color {
  const known = cache.get(text);
  if (known) return known;
  const color = read(text.trim().toLowerCase());
  if (!color) throw new TypeError(`draw list: cannot read the color ${JSON.stringify(text)}`);
  if (cache.size >= 4096) cache.clear();
  cache.set(text, color);
  return color;
}

function read(text: string): Color | undefined {
  if (/^#([0-9a-f]{3,4}|[0-9a-f]{6}|[0-9a-f]{8})$/.test(text)) {
    let hex = text.slice(1);
    if (hex.length < 6) hex = hex.replace(/./g, '$&$&');
    return { rgb: parseInt(hex.slice(0, 6), 16), alpha: hex.length === 8 ? parseInt(hex.slice(6), 16) / 255 : 1 };
  }
  const call = /^rgba?\(([^()]+)\)$/.exec(text);
  if (!call) return NAMED[text];
  const parts = call[1].split(/[\s,/]+/).filter(Boolean);
  if (parts.length !== 3 && parts.length !== 4) return undefined;
  const values = parts.map((part, i) => (part.endsWith('%') ? (Number(part.slice(0, -1)) / 100) * (i < 3 ? 255 : 1) : Number(part)));
  if (values.some((v) => Number.isNaN(v))) return undefined;
  const channel = (v: number) => Math.max(0, Math.min(255, Math.round(v)));
  return {
    rgb: channel(values[0]) * 65536 + channel(values[1]) * 256 + channel(values[2]),
    alpha: Math.max(0, Math.min(1, values[3] ?? 1)),
  };
}
