const releases = 'https://github.com/Nimloft/Afterclip/releases';
const stable = /^\d+\.\d+\.\d+$/;

async function getJson(url) {
  const response = await fetch(url, { signal: AbortSignal.timeout(4000) });
  if (!response.ok) throw new Error(`${new URL(url).host} returned ${response.status}`);
  return response.json();
}

const release = version => ({
  version,
  url: `${releases}/tag/v${version}`,
  installer: `${releases}/download/v${version}/Afterclip_${version}_x64-setup.exe`,
});

// The updater manifest published with each release.
async function fromGitHub() {
  const manifest = await getJson(`${releases}/latest/download/latest.json`);
  const version = manifest?.version;
  if (typeof version !== 'string' || !stable.test(version)) {
    throw new Error('GitHub release manifest has no stable version');
  }

  const found = release(version);
  // Releases published before the repository transfer still name the previous owner.
  // Only serve the canonical Nimloft URL, regardless of which exact path matched.
  const published = manifest.platforms?.['windows-x86_64']?.url;
  const legacy = found.installer.replace('/Nimloft/', '/minimalhandle/');
  if (published !== found.installer && published !== legacy) {
    throw new Error('GitHub release manifest has no matching Windows installer');
  }
  return found;
}

// The release list nimloft.com keeps for every app, for when GitHub refuses Cloudflare's shared addresses.
async function fromNimloft() {
  const { releases: list } = await getJson('https://nimloft.com/api/releases?latest');
  const latest = list?.find(({ repo, prerelease }) => repo === 'Nimloft/Afterclip' && !prerelease);
  const version = latest?.tag?.replace(/^v/, '');
  if (!version || !stable.test(version)) throw new Error('nimloft.com has no stable Afterclip release');

  const found = release(version);
  if (!latest.assets?.some(({ url }) => url === found.installer)) {
    throw new Error('nimloft.com lists no matching Windows installer');
  }
  return found;
}

export async function latestRelease() {
  try {
    return await fromGitHub();
  } catch (error) {
    console.warn(`Asking nimloft.com for the release instead: ${error.message}`);
    return fromNimloft();
  }
}
