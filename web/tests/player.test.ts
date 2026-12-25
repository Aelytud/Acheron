import assert from 'node:assert/strict';
import { test } from 'node:test';
import { clock, dayText, episodeLine, fileSize, languageCode, languageName, minutes, yearText } from '../src/lib/format.ts';
import { COUNTDOWN_SECS, initialSubtitle, matchAudio, matchSubtitle, nextOfferAt, skippableIntro, wantedFirst, wantedSubtitle, wishesOf } from '../src/lib/player/tracks.ts';
import { cuesAt, parseVtt } from '../src/lib/player/vtt.ts';

test('vtt: tags, entities, position and an unfinished last block', () => {
  const cues = parseVtt(
    'WEBVTT\r\n\r\n1\r\n00:01.000 --> 00:02.500\r\n<i>Know &amp; then</i> <v Bob>that</v>\r\n\r\n' +
      '01:00:03.000 --> 01:00:04.000 line:0\n{\\an8}Up\nhere\n\nNOTE nothing\n\n01:00:05.000 -->'
  );
  assert.equal(cues.length, 2);
  assert.deepEqual([cues[0]!.start, cues[0]!.end, cues[0]!.top], [1, 2.5, false]);
  assert.deepEqual(cues[0]!.lines[0]!.map((s) => [s.text, s.italic]), [['Know & then', true], [' ', false], ['that', false]]);
  assert.equal(cues[1]!.start, 3603);
  assert.equal(cues[1]!.top, true);
  assert.deepEqual(cues[1]!.lines.map((l) => l[0]!.text), ['Up', 'here']);
  assert.equal(cuesAt(cues, 2.5).length, 0);
  assert.equal(cuesAt(cues, 1).length, 1);
});

const audio = (language: string | null) => ({ index: 1, language, label: '', codec: 'aac', channels: 2, default: true });
const subs = [
  { id: 0, language: 'eng', label: 'English', forced: false },
  { id: 1, language: 'ger', label: 'German', forced: false },
  { id: 2, language: 'ger', label: 'German forced', forced: true }
];
const wishes = { audioLanguages: ['de'], subtitleLanguages: ['de', 'en'], subtitles: 'foreign' as const };

test('subtitles start only when they are needed', () => {
  assert.equal(initialSubtitle(subs, audio('jpn'), wishes, languageCode)?.id, 1);
  assert.equal(initialSubtitle(subs, audio('ger'), wishes, languageCode)?.id, 2);
  assert.equal(initialSubtitle(subs.slice(0, 2), audio('ger'), wishes, languageCode), null);
  assert.equal(initialSubtitle(subs, audio(null), wishes, languageCode), null);
  assert.equal(initialSubtitle(subs, audio('ger'), { ...wishes, subtitles: 'always' as const }, languageCode)?.id, 1);
});

test('subtitles that are off leave the signs; languages follow the account', () => {
  const off = { ...wishes, subtitles: 'off' as const };
  assert.equal(initialSubtitle(subs, audio('jpn'), off, languageCode), null);
  assert.equal(initialSubtitle(subs, audio('ger'), off, languageCode)?.id, 2);
  const own = { audioLanguages: ['auto', 'en', 'de'], subtitleLanguages: [], subtitles: 'off' as const, accountLanguage: 'de' };
  assert.deepEqual(wishesOf(own), { audioLanguages: ['de', 'en'], subtitleLanguages: ['de', 'en'], subtitles: 'off' });
  assert.equal(wantedSubtitle(subs, ['fr', 'de'], languageCode)?.id, 1);
  assert.deepEqual(wantedFirst(subs, ['de'], languageCode).map((t) => t.id), [1, 2, 0]);
});

test('tracks chosen by hand are found again in another file', () => {
  const track = (index: number, language: string | null, label = '') => ({ ...audio(language), index, label });
  const chosen = track(2, 'eng', 'English');
  const other = [track(1, 'ger'), track(4, 'en', 'Commentary'), track(5, 'en', 'English')];
  assert.equal(matchAudio(other, chosen, 1, languageCode)?.index, 5);
  assert.equal(matchAudio(other, { ...chosen, label: 'Surround' }, 5, languageCode)?.index, 5);
  assert.equal(matchAudio(other, track(2, 'jpn'), 1, languageCode), null);
  assert.equal(matchAudio(other, track(1, null), 1, languageCode), null);
  assert.equal(matchSubtitle(subs, { id: 9, language: 'de', label: 'Deutsch', forced: false }, languageCode)?.id, 1);
  assert.equal(matchSubtitle(subs, { id: 9, language: 'en', label: 'Signs', forced: true }, languageCode), null);
});

test('intro and next episode follow the chapter names', () => {
  const chapter = (title: string | null, startSecs: number, endSecs: number) => ({ title, startSecs, endSecs });
  const chapters = [chapter('Introduction of Paul', 0, 40), chapter('Opening Credits', 40, 95), chapter('Part 1', 95, 2400), chapter('End credits', 2400, 2500)];
  assert.equal(skippableIntro(chapters, 10), null);
  assert.equal(skippableIntro(chapters, 50)?.endSecs, 95);
  assert.equal(skippableIntro(chapters, 93), null);
  assert.equal(nextOfferAt(2500, chapters), 2400);
  assert.equal(nextOfferAt(2500, []), 2500 - COUNTDOWN_SECS);
  assert.equal(nextOfferAt(5, []), 0);
});

test('texts', () => {
  assert.deepEqual(['2011-2019', '2022\u2013', '2021', '2026-2026', null].map(yearText), ['2011 to 2019', 'Since 2022', '2021', '2026', '']);
  assert.deepEqual([clock(187), clock(3765), clock(NaN)], ['3:07', '1:02:45', '0:00']);
  assert.deepEqual([minutes(10), minutes(3600), minutes(7560)], ['1 min', '1 h', '2 h 6 min']);
  assert.deepEqual([fileSize(4.94 * 1024 ** 3), fileSize(700 * 1024 ** 2)], ['4.9 GB', '700 MB']);
  assert.equal(episodeLine(0, 2, 'Making of'), 'Special 2, Making of');
  assert.deepEqual(['ger', 'deu', 'und', 'Multi', null].map(languageName), ['German', 'German', 'Unknown language', 'Multi', 'Unknown language']);
  assert.equal(dayText('2026-12-23T22:00:00', new Date('2026-12-24T01:00:00')), 'Yesterday');
});
