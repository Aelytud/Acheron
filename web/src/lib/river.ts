import { ASCII_STYLES, type AsciiStyleId } from '@aelytud/kronos-ui';

const LINES = 1.5;

/** How high the water stands at a place: long swells that run along the river, bent by slower ones. */
function water(x: number, y: number, t: number): number {
  const bend = Math.sin(y * 0.06 - t * 0.11) * 9 + Math.sin(x * 0.017 + t * 0.07) * 6;
  return (
    Math.sin((x + bend + t * 1.6) * 0.021 + y * 0.075) +
    0.7 * Math.sin((x - t * 0.9) * 0.033 - (y + bend) * 0.098) +
    0.3 * Math.sin((x + t * 1.2) * 0.058 + y * 0.12)
  );
}

/** The background of Acheron, named after the river: lines of equal height on slowly running water. */
export const river = 'acheron-river' as AsciiStyleId;
if (!ASCII_STYLES.some((s) => s.id === river))
  ASCII_STYLES.push({
    id: river,
    name: 'River',
    idea: 'Lines of equal height on slowly running water.',
    frame(put, cols, rows, t) {
      let above = Array.from({ length: cols + 1 }, (_, x) => Math.floor(water(x, 0, t) * LINES));
      for (let y = 0; y < rows; y++) {
        const below = Array.from({ length: cols + 1 }, (_, x) => Math.floor(water(x, (y + 1) * 2, t) * LINES));
        for (let x = 0; x < cols; x++) {
          const level = above[x]!;
          const down = below[x]! !== level;
          const side = above[x + 1]! !== level;
          if (!down && !side) continue;
          put(x, y, down && side ? '-' : down ? '~' : '.', down ? 1 : 0.7);
        }
        above = below;
      }
    }
  });
