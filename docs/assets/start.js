const clip = document.querySelector('.clip');
clip.setAttribute('role', 'button');
clip.setAttribute('aria-pressed', 'false');
const audio = document.querySelector('#excerpt');
const progress = document.querySelector('#elapsed');
const start = 85.023, end = 92.378;
function resetClip() {
  audio.pause();
  clip.setAttribute('aria-pressed', 'false');
  progress.setAttribute('width', '0');
}
clip.addEventListener('click', event => {
  if (event.ctrlKey || event.metaKey || event.shiftKey || event.altKey) return;
  event.preventDefault();
  if (!audio.paused) return resetClip();
  audio.currentTime = start;
  audio.play().catch(error => {
    resetClip();
    if (error.name !== 'AbortError') location.assign(clip.href);
  });
});
clip.addEventListener('keydown', event => {
  if (event.key === ' ') {
    event.preventDefault();
    clip.click();
  }
});
audio.addEventListener('playing', () => clip.setAttribute('aria-pressed', 'true'));
audio.addEventListener('pause', resetClip);
audio.addEventListener('timeupdate', () => {
  if (audio.currentTime >= end) return resetClip();
  if (!audio.paused) progress.setAttribute('width', String(300 * Math.max(0, audio.currentTime - start) / (end - start)));
});
