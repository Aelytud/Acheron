/*
 * Who watches, for this browser. It ends with the browser session, so a shared computer asks again;
 * the server reads it with every request.
 */
const NAME = 'acheron_person';

export function chosenPerson(cookies = document.cookie): string | null {
  const pair = cookies.split('; ').find((c) => c.startsWith(`${NAME}=`));
  return pair?.slice(NAME.length + 1) || null;
}

export function choosePerson(id: string | null): void {
  const secure = location.protocol === 'https:' ? '; Secure' : '';
  document.cookie = `${NAME}=${id ?? ''}; Path=/; SameSite=Lax${secure}${id ? '' : '; Max-Age=0'}`;
}

/** Only pages of this app, and not the choice itself. */
export function returnPath(wanted: string | null): string {
  const isOwn = wanted !== null && /^\/(?![/\\])/.test(wanted) && !/^\/(people|login)(?![\w-])/.test(wanted);
  return isOwn ? wanted : '/';
}
