// Spotify's player tells the page around it what it does, and listens to it, in the way
// that its iFrame API uses. Here it is a page of its own, so it tells itself. This only
// passes that on to Kelpline and changes nothing.
(() => {
  if (window !== window.top || !location.pathname.startsWith('/embed/')) return;
  // Which song this page is for, as the next one may be on its way already.
  const page = location.pathname;
  const say = word => window.ipc.postMessage(JSON.stringify({ page, ...word }));
  addEventListener('message', e => {
    if (e.source !== window || !e.data) return;
    const { type, payload } = e.data;
    if (type === 'ready') say({ kind: 'ready' });
    if (type === 'playback_update' && payload) say({
      kind: 'update', uri: payload.playingURI, position: payload.position,
      duration: payload.duration, paused: payload.isPaused, buffering: payload.isBuffering,
    });
  });
})();
