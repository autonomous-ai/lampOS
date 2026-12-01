// Two small things every door of the backend uses: what a request carries, and an answer in JSON.

import type { IncomingMessage, ServerResponse } from 'node:http';

/** What a request carries, or null once it turns out larger than `most` bytes. */
export function sent(request: IncomingMessage, most: number): Promise<Buffer | null> {
  return new Promise((done) => {
    const length = Number(request.headers['content-length'] || 0);
    if (Number.isFinite(length) && length > most) { request.resume(); done(null); return; }
    const pieces: Buffer[] = [];
    let size = 0, over = false;
    request.on('data', (piece: Buffer) => {
      if (over) return;
      size += piece.length;
      if (size > most) { over = true; pieces.length = 0; return; }
      pieces.push(piece);
    });
    request.on('end', () => done(over ? null : Buffer.concat(pieces)));
    request.on('error', () => done(null));
  });
}

export const json = (response: ServerResponse, status: number, body: unknown, more: Record<string, string> = {}) => {
  const text = JSON.stringify(body);
  response.writeHead(status, { 'Content-Type': 'application/json; charset=utf-8', 'Content-Length': Buffer.byteLength(text), 'Cache-Control': 'no-store', ...more });
  response.end(text);
};
