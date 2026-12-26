// Stands in for the script of Spotify's small player. When nobody has started a song a
// moment after it was put in, it does what the listener would do: it presses play. For
// songs with "Shy" in their address, a program that presses play only gets a preview.
const log = what => fetch('http://127.0.0.1:PORT/pressed/' + what, { mode: 'no-cors' });
const api = {
  createController(place, options, made) {
    const heard = {};
    const tell = (name, data) => (heard[name] || []).forEach(f => f({ data }));
    let uri, at = 0, paused = true, long = 200000, wait;
    const box = document.createElement('div');
    box.style.cssText = 'height:100vh;border-radius:12px;background:#1fa34a;color:#fff;font:600 14px sans-serif;padding:16px;box-sizing:border-box;word-break:break-all';
    place.replaceWith(box);
    const show = () => { box.textContent = `Stand-in player: ${uri} ${paused ? 'paused' : 'playing'} ${Math.round(at / 1000)} of ${long / 1000}`; };
    // Sound that nobody can hear, so that Windows' mixer knows about it.
    const sound = new AudioContext(), silence = sound.createGain(), tone = sound.createOscillator();
    silence.gain.value = 0;
    tone.connect(silence).connect(sound.destination);
    tone.start();
    const update = () => { show(); tell('playback_update', { playingURI: uri, position: at, duration: long, isPaused: paused, isBuffering: false }); };
    const begin = (who, length) => {
      clearTimeout(wait);
      [paused, long] = [false, length];
      log(`${who}-starts`);
      tell('playback_started', { playingURI: uri });
      update();
    };
    const load = given => {
      [uri, at, paused, long] = [given, 0, true, 200000];
      show(); log('load-' + given.replaceAll(':', '-'));
      clearTimeout(wait);
      wait = setTimeout(() => begin('listener', 200000), 1500);
    };
    setInterval(() => {
      if (paused) return;
      at += 500;
      if (at >= long) [at, paused] = [0, true];
      update();
    }, 500);
    const push = () => begin('program', uri.includes('Shy') ? 30000 : 200000);
    made({
      addListener: (name, f) => (heard[name] ||= []).push(f),
      loadUri: load,
      play: push,
      resume() { log('resume'); push(); },
      pause() { paused = true; log('pause'); update(); },
      seek(seconds) { at = seconds * 1000; log('seek-' + seconds); update(); },
    });
    setTimeout(() => tell('ready', {}), 50);
  },
};
// The page may press play right after it gets the player, so the song is there first.
const create = api.createController;
api.createController = (place, options, made) => create(place, options, player => { player.loadUri(options.uri); made(player); });
window.onSpotifyIframeApiReady(api);
