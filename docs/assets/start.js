// Leave release selection available if GitHub is unreachable or changes its file names.
async function connectDownloads() {
  const repo = 'https://github.com/tancheng33/tingo/releases';
  try {
    const response = await fetch('https://api.github.com/repos/tancheng33/tingo/releases/latest', {
      credentials: 'omit', referrerPolicy: 'no-referrer'
    });
    if (!response.ok) return;
    const release = await response.json();
    if (release.draft || release.prerelease || !/^v\d+\.\d+\.\d+$/.test(release.tag_name)) return;
    const version = release.tag_name.slice(1);
    for (const link of document.querySelectorAll('[data-installer]')) {
      const name = 'Tingo_' + version + '_' + link.dataset.installer;
      const url = repo + '/download/' + release.tag_name + '/' + name;
      if (release.assets.some(a => a.name === name && a.browser_download_url === url && a.state === 'uploaded')) {
        link.href = url;
        link.title = name;
        document.querySelector('#release-version').textContent = release.tag_name + ' · ';
      }
    }
  } catch {
    // The static buttons already link to the latest release.
  }
}
connectDownloads();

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
