import { systemApi } from '$lib/api/system.js';
import { session } from './session.svelte.js';

/** Someone may see only folders that are shared with a group, which no permission tells. */
let hasFolders = $state(false);

export const rights = {
  /** Films and series beyond the library. */
  get catalog(): boolean {
    return session.can('media.watch');
  },
  get library(): boolean {
    return session.can('library.read') || hasFolders;
  }
};

export async function loadRights(): Promise<void> {
  if (rights.library) return;
  // Without an answer the pages show the error they get themselves.
  hasFolders = await systemApi.instance().then((i) => i.library, () => false);
}
