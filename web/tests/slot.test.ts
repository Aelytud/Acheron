import assert from 'node:assert/strict';
import { test } from 'node:test';
import { SessionSlot } from '../src/lib/player/slot.ts';
import type { OpenPlayback, PlaybackSession } from '../src/lib/types/playback.ts';

const order = {} as OpenPlayback;
const busy = (): Error => Object.assign(new Error('busy'), { code: 'too_many_sessions' });
const settled = (): Promise<void> => new Promise((done) => setImmediate(done));

/** Answers only when the test says so. */
function fake() {
  const calls: { signal: AbortSignal; answer: (id: string) => void; refuse: (err: Error) => void }[] = [];
  const closed: string[] = [];
  const waits: number[] = [];
  const slot = new SessionSlot(
    {
      open: (_order, signal) =>
        new Promise((done, refuse) => calls.push({ signal, answer: (id) => done({ id } as PlaybackSession), refuse })),
      close: async (id) => closed.push(id)
    },
    async (ms) => void waits.push(ms)
  );
  return { slot, calls, closed, waits };
}

test('a newer open aborts the earlier one and closes its late answer', async () => {
  const { slot, calls, closed } = fake();
  const first = slot.open(order);
  await settled();
  const second = slot.open(order);
  await settled();
  assert.equal(calls[0]!.signal.aborted, true);
  calls[1]!.answer('b');
  assert.equal((await second)?.id, 'b');
  calls[0]!.answer('a');
  assert.equal(await first, null);
  assert.deepEqual(closed, ['a']);
  assert.equal(slot.id, 'b');
});

test('an open that is superseded before it was sent never reaches the server', async () => {
  const { slot, calls } = fake();
  const opens = [slot.open(order), slot.open(order), slot.open(order)];
  await settled();
  assert.equal(calls.length, 1);
  calls[0]!.answer('c');
  assert.deepEqual((await Promise.all(opens)).map((s) => s?.id ?? null), [null, null, 'c']);
});

test('the old session is gone before the new one is asked for', async () => {
  const events: string[] = [];
  let finish = (): void => undefined;
  const slot = new SessionSlot({
    open: async () => (events.push('open'), { id: 'x' } as PlaybackSession),
    close: () => new Promise<void>((done) => (finish = () => { events.push('closed'); done(); }))
  });
  await slot.open(order);
  const early = slot.open(order);
  const latest = slot.open(order);
  await settled();
  assert.deepEqual(events, ['open']);
  finish();
  await Promise.all([early, latest]);
  assert.deepEqual(events, ['open', 'closed', 'open']);
});

test('a busy server is asked again for about five seconds', async () => {
  const { slot, calls, waits } = fake();
  const refused = assert.rejects(slot.open(order), { message: 'busy' });
  for (let i = 0; i < 6; i++) {
    await settled();
    calls[i]!.refuse(busy());
  }
  await refused;
  assert.equal(calls.length, 6);
  assert.equal(waits.reduce((a, b) => a + b), 5000);
});

test('other errors are reported at once, errors of a left player not at all', async () => {
  const { slot, calls, waits } = fake();
  const failing = assert.rejects(slot.open(order), { message: 'broken' });
  await settled();
  calls[0]!.refuse(new Error('broken'));
  await failing;
  assert.deepEqual(waits, []);
  const left = slot.open(order);
  await settled();
  slot.leave();
  calls[1]!.refuse(new Error('aborted'));
  assert.equal(await left, null);
});
