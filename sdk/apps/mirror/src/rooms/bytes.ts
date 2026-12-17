// Keep the compressed pack, never a second copy of the scene or its GPU resources.
const packs = new Map<string, Promise<ArrayBuffer>>();

export function roomBytes(url: string, priority: 'low' | 'high' = 'high') {
  let bytes = packs.get(url);
  if (!bytes) {
    bytes = fetch(url, { priority }).then(response => {
      if (!response.ok) throw new Error('Room file unavailable: ' + url);
      return response.arrayBuffer();
    }).catch(error => {
      packs.delete(url);
      throw error;
    });
    packs.set(url, bytes);
  }
  return bytes;
}
