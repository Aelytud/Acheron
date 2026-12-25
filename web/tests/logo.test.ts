import assert from 'node:assert/strict';
import { test } from 'node:test';
import { judgeLogo, logoSize, luminance, type Pixels } from '../src/lib/logo.ts';

const NIGHT = luminance(10, 10, 12);
const PAPER = luminance(250, 250, 250);

/** Letters as stripes in one colour, with an empty border of 4 pixels. */
function logo([r, g, b]: [number, number, number], every = 2): Pixels {
  const [width, height] = [48, 24];
  const data = new Uint8ClampedArray(width * height * 4);
  for (let y = 4; y < height - 4; y += 1)
    for (let x = 4; x < width - 4; x += 1)
      if (x === 4 || x === width - 5 || x % every === 0) data.set([r, g, b, 255], (y * width + x) * 4);
  return { data, width, height };
}

test('a logo that stands out stays as it is', () => {
  assert.equal(judgeLogo(logo([240, 240, 240]), NIGHT).use, 'keep');
  assert.equal(judgeLogo(logo([20, 30, 90]), PAPER).use, 'keep');
});

test('a logo as dark or as light as the page gets the colour of the text', () => {
  assert.equal(judgeLogo(logo([20, 30, 90]), NIGHT).use, 'tint');
  assert.equal(judgeLogo(logo([240, 240, 240]), PAPER).use, 'tint');
});

test('one word in the colour of the page is enough for the colour of the text', () => {
  const mixed = logo([200, 20, 40]);
  const white = logo([250, 250, 250]);
  const half = mixed.data.length / 2;
  const data = Array.from(mixed.data, (v, i) => (i < half ? v : white.data[i]!));
  assert.equal(judgeLogo({ ...mixed, data }, PAPER).use, 'tint');
  assert.equal(judgeLogo({ ...mixed, data }, NIGHT).use, 'keep');
});

test('a box or nothing at all is replaced by the name', () => {
  assert.equal(judgeLogo(logo([20, 30, 90], 1), NIGHT).use, 'text');
  assert.equal(judgeLogo({ data: new Uint8ClampedArray(64), width: 4, height: 4 }, NIGHT).use, 'text');
});

test('the empty border is cut off', () => {
  assert.deepEqual(judgeLogo(logo([240, 240, 240]), NIGHT).box, { x: 4, y: 4, width: 40, height: 16 });
});

test('long and square logos keep inside the limits', () => {
  for (const [width, height] of [[800, 80], [300, 300], [100, 400]] as const) {
    const size = logoSize({ width, height }, [400, 120]);
    assert.ok(size.width <= 400 && size.height <= 120, JSON.stringify(size));
  }
  assert.equal(logoSize({ width: 300, height: 300 }, [400, 120]).height, 120);
});
