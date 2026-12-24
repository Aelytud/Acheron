/** Runs at once and then every `interval` ms, but not in a hidden tab and never twice at a time. */
export function pollVisible(refresh: () => Promise<void>, interval: number): () => void {
  let busy = false;
  async function tick(): Promise<void> {
    if (document.hidden || busy) return;
    busy = true;
    try {
      await refresh();
    } finally {
      busy = false;
    }
  }
  void tick();
  const timer = setInterval(() => void tick(), interval);
  document.addEventListener('visibilitychange', tick);
  return () => {
    clearInterval(timer);
    document.removeEventListener('visibilitychange', tick);
  };
}
