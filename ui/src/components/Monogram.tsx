// Placeholder app icon until the service sends real .exe icons.
function hue(text: string): number {
  let h = 0;
  for (const ch of text) h = (h * 31 + ch.charCodeAt(0)) % 360;
  return h;
}

export function Monogram({ name, exe, size = 48 }: { name: string; exe: string; size?: number }) {
  const h = hue(exe);
  const letters = name
    .split(/[\s-]+/)
    .filter((w) => /^[\p{Lu}]/u.test(w))
    .slice(0, 2)
    .map((w) => w[0])
    .join('')
    .toUpperCase();
  return (
    <span
      className="monogram"
      aria-hidden="true"
      style={{
        width: size,
        height: size,
        fontSize: size * 0.38,
        background: `hsl(${h} 32% 22%)`,
        color: `hsl(${h} 75% 82%)`,
      }}
    >
      {letters}
    </span>
  );
}
