import type { Instance, SystemStatus } from '$lib/types/system.js';
import { api } from './client.js';

export const systemApi = {
  instance: () => api.get<Instance>('/instance'),
  status: () => api.get<SystemStatus>('/status')
};
