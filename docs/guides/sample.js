// Each timestamp is also a media fragment link when JavaScript is unavailable.
const player = document.querySelector('audio');
const cues = Array.from(document.querySelectorAll('.cue a'));
const start = cue => Number(cue.hash.slice(3));
for (const cue of cues) {
  cue.addEventListener('click', event => {
    if (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
    event.preventDefault();
    player.currentTime = start(cue);
    player.play().catch(error => {
      if (error.name !== 'AbortError') location.assign(cue.href);
    });
  });
}
function highlight() {
  const active = cues.filter(cue => start(cue) <= player.currentTime).pop();
  for (const cue of cues) {
    const end = Number(cue.dataset.end ?? Infinity);
    if (cue === active && !player.ended && player.currentTime < end) cue.setAttribute('aria-current', 'time');
    else cue.removeAttribute('aria-current');
  }
}
player.addEventListener('timeupdate', highlight);
player.addEventListener('ended', highlight);
