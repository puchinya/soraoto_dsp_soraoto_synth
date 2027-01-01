// Serves samples_out/physical on this machine only, with byte ranges so the players can seek.
import { createServer } from 'node:http';
import { createReadStream, statSync } from 'node:fs';
import { pipeline } from 'node:stream';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('../../samples_out/physical/', import.meta.url));
const port = Number(process.env.PORT ?? 8765);

createServer((req, res) => {
  const name = req.url.split('?')[0].slice(1) || 'index.html';
  if (!/^\w+\.(wav|html)$/.test(name)) return res.writeHead(404).end();
  const size = statSync(root + name, { throwIfNoEntry: false })?.size;
  if (!size) return res.writeHead(404).end();
  const head = {
    'content-type': name.endsWith('.wav') ? 'audio/wav' : 'text/html; charset=utf-8',
    'accept-ranges': 'bytes',
    'cache-control': 'no-store',
  };
  const range = /^bytes=(\d+)-(\d*)$/.exec(req.headers.range ?? '');
  const start = range ? Number(range[1]) : 0;
  const end = range?.[2] ? Math.min(Number(range[2]), size - 1) : size - 1;
  if (start > end) return res.writeHead(416, { 'content-range': `bytes */${size}` }).end();
  if (range) head['content-range'] = `bytes ${start}-${end}/${size}`;
  head['content-length'] = end - start + 1;
  res.writeHead(range ? 206 : 200, head);
  if (req.method === 'HEAD') return res.end();
  // Closes the file as well when the listener goes away, and ends the answer when the file cannot be read.
  pipeline(createReadStream(root + name, { start, end }), res, () => {});
}).listen(port, '127.0.0.1', () => console.log(`http://localhost:${port}`));
