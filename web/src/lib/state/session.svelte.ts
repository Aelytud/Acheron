import { createSession } from '@aelytud/kronos-ui';
import { api } from '../api/client.js';

export const session = createSession(api);
