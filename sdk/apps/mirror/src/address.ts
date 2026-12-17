// Which lamp a Mirror page shows, and how it shows another. A lamp's bridge takes its WebSocket only from its own
// page and from this computer's loopback (sdk/bridge/src/origin.rs, #9502): a Mirror page served by lamp A can never
// read lamp B. So a page served by a lamp shows that lamp, and another lamp's address typed in its header opens
// that lamp's own Mirror (http://<lamp>:8765/); a page served from loopback (the dev server, a tunnel, a fake
// bridge) reads any lamp with ?lamp=host:port.

/** The bridge's port, when an address names none. */
export const PORT = 8765;

/** This computer's loopback, as the bridge's origin check has it: localhost, 127.0.0.0/8 and ::1, and 127.x in
    IPv6 (::ffff:7f00:1, as a browser writes ::ffff:127.0.0.1); a name under .localhost is not, there. */
export function isLoopback(hostname: string): boolean {
  const host = hostname.toLowerCase().replace(/^\[|\]$/g, '').replace(/\.$/, '');
  return host === 'localhost' || host === '::1' || /^127(\.\d{1,3}){3}$/.test(host) || /^::ffff:7f[0-9a-f]{2}:[0-9a-f]{1,4}$/.test(host);
}

/** A lamp's address as typed (host, host:port, an IPv6 address, or a URL) as host:port, lower case, with the
    bridge's port when none is given; null for what is no address. */
export function hostPort(typed: string): string | null {
  let text = typed.trim().replace(/^(?:wss?|https?):\/\//i, '').replace(/\/.*$/, '').toLowerCase();
  if (!text || /[\s@?#]/.test(text)) return null;
  if (!text.startsWith('[') && (text.match(/:/g) ?? []).length > 1) text = `[${text}]`;   // a bare IPv6 address
  const port = /^(\[[^\]]+\]|[^:[\]]+)(?::(\d{1,5}))?$/.exec(text);
  if (!port || (port[2] !== undefined && !(Number(port[2]) >= 1 && Number(port[2]) <= 65535))) return null;
  return `${port[1]}:${port[2] ?? PORT}`;
}

/** The page's own lamp, as host:port, when the page is served by a lamp (not from loopback); else null. Its port
    is the page's, its scheme's own when the address names none. */
export function servingLamp(page: { protocol: string; host: string; hostname: string }): string | null {
  if (!page.protocol.startsWith('http') || !page.host || isLoopback(page.hostname)) return null;
  const named = /:\d+$/.test(page.host.replace(/^\[[^\]]*\]/, ''));
  return hostPort(named ? page.host : `${page.host}:${page.protocol === 'https:' ? 443 : 80}`);
}

/** A lamp's own Mirror: its bridge's page. */
export const mirrorOf = (address: string, protocol = 'http:'): string => `${protocol === 'https:' ? 'https' : 'http'}://${address}/`;

/** What Enter does with an address typed in the header of a page showing `showing`: open that lamp's own Mirror
    when the page is served by a lamp ({navigate}; its own lamp's when it was asked for another), else read it
    here ({lamp}, for ?lamp=); null when it is no address, or the lamp this page reads already. */
export function switchTo(page: { protocol: string; host: string; hostname: string }, showing: string, typed: string):
  { navigate: string } | { lamp: string } | null {
  const next = hostPort(typed), own = servingLamp(page);
  if (!next) return null;
  if (own) return next === own && hostPort(showing) === own ? null : { navigate: mirrorOf(next, page.protocol) };
  return next === hostPort(showing) ? null : { lamp: next };
}

/** Why a page served by one lamp cannot read another lamp asked for with ?lamp=, or null when it can. */
export function foreignTo(page: { protocol: string; host: string; hostname: string }, asked: string | null | undefined): string | null {
  const own = servingLamp(page), wanted = asked ? hostPort(asked) : null;
  if (!own || !wanted || wanted === own) return null;
  return `${wanted} takes only its own page and pages on this computer, not ${own}'s`;
}

/** The explicit robot link also works through a loopback tunnel. Keep legacy simulator URLs working. */
export function destination(page: Parameters<typeof servingLamp>[0], params: URLSearchParams) {
  const explicit = params.get('robot')?.trim();
  const requested = explicit || params.get('lamp')?.trim();
  const address = requested ? hostPort(requested) : page.host || '127.0.0.1:8765';
  const refused = !address ? 'Enter a valid robot address' : foreignTo(page, requested);
  const remote = address && !isLoopback(address.slice(0, address.lastIndexOf(':')));
  return { address: address || '', robot: !!(explicit || servingLamp(page) || (requested && remote)), refused };
}
