// Keep the official Releases page usable when GitHub is slow or an asset is missing.
async function connectDownloads() {
  const repo = 'https://github.com/tancheng33/tingo/releases';
  try {
    const response = await fetch('https://api.github.com/repos/tancheng33/tingo/releases/latest', {
      credentials: 'omit', referrerPolicy: 'no-referrer'
    });
    if (!response.ok) return;
    const release = await response.json();
    const tag = release.tag_name;
    if (release.draft !== false || release.prerelease !== false ||
        typeof tag !== 'string' || !/^v\d+\.\d+\.\d+$/.test(tag) || !Array.isArray(release.assets)) return;
    function findAsset(name) {
      const url = repo + '/download/' + tag + '/' + name;
      return release.assets.find(a => a && a.name === name && a.state === 'uploaded' &&
        a.browser_download_url === url);
    }

    for (const link of document.querySelectorAll('[data-installer]')) {
      const suffix = link.dataset.installer;
      const asset = findAsset('Tingo_' + tag.slice(1) + '_' + suffix);
      if (!asset) continue;
      link.href = asset.browser_download_url;
      link.title = asset.name;
      const size = link.querySelector('[data-size]');
      if (size && Number.isSafeInteger(asset.size) && asset.size > 0) {
        size.textContent = ' · ' + (asset.size / 1e6).toFixed(1) + ' MB';
      }
      for (const file of document.querySelectorAll('[data-filename]')) {
        if (file.dataset.filename === suffix) file.textContent = asset.name;
      }
      document.querySelector('#release-version').textContent = tag + ' · ';
    }

    const checksums = findAsset('checksums.txt');
    if (checksums) {
      for (const link of document.querySelectorAll('[data-checksums]')) link.href = checksums.browser_download_url;
    }
  } catch {
    // No automatic downloads or alternate mirrors.
  }
}
connectDownloads();
