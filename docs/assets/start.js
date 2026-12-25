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

// Without JavaScript the link opens the original GIF.
const demo = document.querySelector('.demo');
if (demo) {
  const screen = demo.querySelector('img');
  const label = demo.querySelector('span');
  const poster = screen.src, play = label.textContent;
  function showDemo(playing) {
    demo.classList.toggle('playing', playing);
    screen.src = playing ? demo.href : poster;
    label.textContent = playing ? demo.dataset.stop : play;
  }
  demo.setAttribute('role', 'button');
  demo.addEventListener('click', event => {
    if (event.ctrlKey || event.metaKey || event.shiftKey || event.altKey) return;
    event.preventDefault();
    showDemo(!demo.classList.contains('playing'));
  });
  demo.addEventListener('keydown', event => {
    if (event.key === ' ') {
      event.preventDefault();
      if (!event.repeat) demo.click();
    }
  });
  screen.addEventListener('error', () => {
    if (!demo.classList.contains('playing')) return;
    showDemo(false);
    label.textContent = demo.dataset.retry;
  });
}
