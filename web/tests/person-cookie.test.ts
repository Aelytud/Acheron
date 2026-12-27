import assert from 'node:assert/strict';
import { test } from 'node:test';
import { chosenPerson, returnPath } from '../src/lib/state/person-cookie.ts';

test('the chosen person is found among other cookies', () => {
  assert.equal(chosenPerson('a=1; acheron_person=x-1; b=2'), 'x-1');
  assert.equal(chosenPerson('not_acheron_person=x'), null);
  assert.equal(chosenPerson('acheron_person='), null);
  assert.equal(chosenPerson(''), null);
});

test('after the choice only pages of the app are opened', () => {
  assert.equal(returnPath('/title/movie/tt1?x=1'), '/title/movie/tt1?x=1');
  for (const bad of [null, '', 'https://x.example', '//x.example', '/\\x.example', '/people?return_to=/', '/login']) {
    assert.equal(returnPath(bad), '/');
  }
});
