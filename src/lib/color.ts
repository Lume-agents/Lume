/** Plain color math for the appearance and the live wallpapers: sRGB channels 0..255, with OKLCH in between. */
export type Rgb = [red: number, green: number, blue: number];

export const hexColor = (value: string | undefined | null) => (value && /^#[0-9a-f]{6}$/i.test(value) ? value.toLowerCase() : undefined);
export const toRgb = (hex: string) => [1, 3, 5].map((index) => Number.parseInt(hex.slice(index, index + 2), 16)) as Rgb;
export const toHex = (color: Rgb) => `#${color.map((channel) => Math.round(Math.min(255, Math.max(0, channel))).toString(16).padStart(2, "0")).join("")}`;

const toLinear = (channel: number) => { const c = channel / 255; return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4; };
const toChannel = (linear: number) => Math.round(255 * Math.min(1, Math.max(0, linear <= 0.0031308 ? linear * 12.92 : 1.055 * linear ** (1 / 2.4) - 0.055)));

export function toOklch([red, green, blue]: Rgb): [lightness: number, chroma: number, hue: number] {
  const r = toLinear(red), g = toLinear(green), b = toLinear(blue);
  const l = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b);
  const m = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b);
  const s = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b);
  const a = 1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s, z = 0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s;
  return [0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s, Math.hypot(a, z), Math.atan2(z, a)];
}

function linearFromOklch(lightness: number, chroma: number, hue: number): Rgb {
  const a = chroma * Math.cos(hue), b = chroma * Math.sin(hue);
  const l = (lightness + 0.3963377774 * a + 0.2158037573 * b) ** 3;
  const m = (lightness - 0.1055613458 * a - 0.0638541728 * b) ** 3;
  const s = (lightness - 0.0894841775 * a - 1.291485548 * b) ** 3;
  return [
    4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
    -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
    -0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s,
  ];
}
export const fromOklch = (lightness: number, chroma: number, hue: number) => linearFromOklch(lightness, chroma, hue).map(toChannel) as Rgb;

/** The hex color closest to an OKLCH one: a chroma the screen cannot show is lowered, which keeps the hue true. */
export function oklchHex(lightness: number, chroma: number, hue: number): string {
  const light = Math.min(1, Math.max(0, lightness)), shows = (at: number) => linearFromOklch(light, at, hue).every((channel) => channel >= -0.0005 && channel <= 1.0005);
  let kept = Math.max(0, chroma);
  if (!shows(kept)) {
    let low = 0;
    for (let step = 0; step < 14; step += 1) { const middle = (low + kept) / 2; if (shows(middle)) low = middle; else kept = middle; }
    kept = low;
  }
  return toHex(fromOklch(light, kept, hue));
}

export const luminance = ([red, green, blue]: Rgb) => toLinear(red) * 0.2126 + toLinear(green) * 0.7152 + toLinear(blue) * 0.0722;
export function contrast(a: Rgb, b: Rgb): number {
  const one = luminance(a), other = luminance(b);
  return (Math.max(one, other) + 0.05) / (Math.min(one, other) + 0.05);
}
export const blend = (under: Rgb, over: Rgb, alpha: number): Rgb => [0, 1, 2].map((channel) => under[channel] + (over[channel] - under[channel]) * alpha) as Rgb;
/** One color pulled toward another, like CSS `color-mix(in srgb, …)`. */
export const toward = (color: string, other: string, percent: number) => toHex(blend(toRgb(color), toRgb(other), percent / 100));

/** A color made lighter or darker, its hue kept, until it stands out from `under` by `ratio`; one that already does stays as it is. */
export function standingOut(color: string, under: string, ratio: number): string {
  const ground = toRgb(under);
  if (contrast(toRgb(color), ground) >= ratio) return color;
  const [lightness, chroma, hue] = toOklch(toRgb(color)), step = luminance(ground) > 0.18 ? -0.01 : 0.01;
  let next = color;
  for (let light = lightness + step; light > 0 && light < 1; light += step) {
    next = oklchHex(light, chroma, hue);
    if (contrast(toRgb(next), ground) >= ratio) break;
  }
  return next;
}
