/* Runs as a bookmark on AniWorld or SerienStream, in the session of the person who clicks it. */
(async () => {
  const PATH = /^\/(anime|serie)\/(?:stream\/)?([^/?#]+)(?:\/(?:staffel-(\d+)|filme)\/(?:episode|film)-(\d+))?\/?$/;
  const box = document.createElement('div');
  box.style.cssText = 'position:fixed;top:16px;right:16px;z-index:2147483647;max-width:320px;padding:16px;border-radius:8px;background:#111;color:#fff;font:15px/22px sans-serif';
  const say = (text) => (box.textContent = `Acheron: ${text}`);
  const end = (text) => {
    say(text);
    setTimeout(() => box.remove(), 12000);
  };
  document.body.append(box);
  if (!/(^|\.)(aniworld|serienstream|s)\.[a-z]+$/.test(location.hostname)) return end('Open AniWorld or SerienStream first, then click the bookmark there.');
  const wait = (ms) => new Promise((r) => setTimeout(r, ms));
  const page = async (url) => {
    for (let i = 0; i < 3; i++) {
      const res = await fetch(url, { credentials: 'same-origin' }).catch(() => null);
      if (res && res.ok) return { url: new URL(res.url), doc: new DOMParser().parseFromString(await res.text(), 'text/html') };
      await wait(2000 * (i + 1));
    }
    return null;
  };
  const text = (node) => (node ? node.textContent.replace(/\s+/g, ' ').trim() : '');
  const place = (a) => PATH.exec(new URL(a.getAttribute('href'), location.origin).pathname);
  const shows = new Map();
  const show = (m, name) => {
    const path = `/${m[1]}/${m[2]}`;
    const known = shows.get(path) || { path, name: '', imdb: null, inList: false, views: [] };
    known.name = known.name || name;
    shows.set(path, known);
    return known;
  };
  const day = (card) => {
    const t = card.querySelector('time[datetime]');
    if (t && !isNaN(Date.parse(t.dateTime))) return new Date(t.dateTime).toISOString();
    const m = /(\d{1,2})\.(\d{1,2})\.(\d{4})(?:\D{1,6}(\d{1,2}):(\d{2}))?/.exec(card.textContent);
    return m ? new Date(+m[3], +m[2] - 1, +m[1], +(m[4] || 12), +(m[5] || 0)).toISOString() : null;
  };

  say('reading your history');
  const seen = new Set();
  let next = '/account/watch-history';
  for (let n = 1; next && n < 3000; n++) {
    const got = await page(next);
    if (got && got.url.pathname.startsWith('/login')) return end('You are not signed in here. Sign in and click the bookmark again.');
    if (!got) {
      if (n === 1) return end('The history could not be read.');
      say('a page did not load, the list is not complete');
      await wait(3000);
      break;
    }
    const before = seen.size;
    for (const a of got.doc.querySelectorAll('a[href]')) {
      const m = place(a);
      if (!m || !m[4]) continue;
      let card = a.parentElement;
      while (card.parentElement && card.parentElement !== got.doc.body && !card.matches('.card, tr, li') && !day(card)) card = card.parentElement;
      const key = `${m[2]}/${m[3] || 0}/${m[4]}`;
      if (seen.has(key)) continue;
      seen.add(key);
      const label = [...card.querySelectorAll('a[href]')].filter((x) => (place(x) || [])[4] === m[4]).map(text).find((x) => /\s[–-]\s/.test(x)) || '';
      const heads = [...card.querySelectorAll('h1, h2, h3, h4, h5, h6')].map(text).filter(Boolean);
      show(m, heads[0] || '').views.push({ season: +(m[3] || 0), episode: +m[4], name: label.split(/\s[–-]\s/).slice(1).join(' - '), at: day(card) });
    }
    say(`${seen.size} episodes found`);
    const link = got.doc.querySelector('a[rel="next"]') || [...got.doc.querySelectorAll('.pagination a[href*="cursor="], .pagination a[href*="page="]')].pop();
    next = link && seen.size > before ? link.href : null;
    if (next) next = new URL(link.getAttribute('href'), location.origin).href;
    await wait(250);
  }

  // Links that are on every page are no part of the lists.
  const links = (got) => new Map(got ? [...got.doc.querySelectorAll('a[href]')].map((a) => [a, place(a)]).filter(([, m]) => m && !m[4]).map(([a, m]) => [`/${m[1]}/${m[2]}`, [m, text(a) || (a.querySelector('img') || {}).alt || '']]) : []);
  const usual = links(await page('/faqs'));
  for (const list of ['/account/watchlist', '/account/subscribed']) {
    for (const [path, [m, name]] of links(await page(list))) if (!usual.has(path)) show(m, name).inList = true;
  }

  const all = [...shows.values()];
  if (!all.length) return end('Nothing was found in your history and lists.');
  let done = 0;
  const left = [...all];
  await Promise.all([1, 2, 3].map(async () => {
    for (let s = left.shift(); s; s = left.shift()) {
      const got = await page(s.path);
      if (got) {
        const imdb = got.doc.querySelector('a[href*="imdb.com/title/tt"]');
        s.imdb = imdb ? /tt\d+/.exec(imdb.href)[0] : null;
        s.name = text(got.doc.querySelector('h1')) || s.name;
      }
      say(`${++done} of ${all.length} titles`);
      await wait(200);
    }
  }));
  const file = document.createElement('a');
  file.href = URL.createObjectURL(new Blob([JSON.stringify({ acheron: 1, site: location.hostname, shows: all })], { type: 'application/json' }));
  file.download = `acheron-${location.hostname}.json`;
  file.click();
  end(`${all.length} titles saved. Drop the file ${file.download} into Acheron.`);
})();
