import http from 'node:http';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const here = path.dirname(fileURLToPath(import.meta.url));
const PORT = Number(process.env.DELAYED_AI_PORT || 8151);
const DELAY_MS = Number(process.env.DELAYED_AI_MS || 6000);
const LOG = path.join(here, 'delayed-ai-requests.log');
const SUGGESTION =
  process.env.DELAYED_AI_TEXT || '（晚到模型建议）大家好，映序 🎬';

function log(entry) {
  fs.appendFileSync(
    LOG,
    JSON.stringify({ at: new Date().toISOString(), ...entry }) + '\n',
  );
}

const server = http.createServer((req, res) => {
  const origin = req.headers.origin || '';
  res.setHeader('Access-Control-Allow-Origin', origin || '*');
  res.setHeader('Access-Control-Allow-Methods', 'GET, POST, OPTIONS');
  res.setHeader('Access-Control-Allow-Headers', '*');
  if (req.method === 'OPTIONS') {
    log({ event: 'preflight', url: req.url, origin });
    res.writeHead(204);
    res.end();
    return;
  }
  if (req.method === 'GET' && req.url === '/health') {
    res.writeHead(200, { 'content-type': 'application/json' });
    res.end(JSON.stringify({ ok: true, delayMs: DELAY_MS }));
    return;
  }
  if (
    req.method !== 'POST' ||
    !String(req.url).startsWith('/v1/chat/completions')
  ) {
    res.writeHead(404, { 'content-type': 'application/json' });
    res.end(JSON.stringify({ error: 'not_found' }));
    return;
  }
  let body = '';
  req.on('data', (chunk) => {
    body += chunk;
  });
  req.on('end', () => {
    let parsed = null;
    try {
      parsed = JSON.parse(body);
    } catch {
      parsed = null;
    }
    const requestId = `req-${Date.now()}-${Math.random().toString(16).slice(2, 8)}`;
    log({
      event: 'received',
      requestId,
      url: req.url,
      origin,
      model: parsed?.model ?? null,
      messages: parsed?.messages ?? null,
      delayMs: DELAY_MS,
    });
    setTimeout(() => {
      const payload = {
        id: requestId,
        object: 'chat.completion',
        created: Math.floor(Date.now() / 1000),
        model: parsed?.model || 'delayed-local-test',
        choices: [
          {
            index: 0,
            message: { role: 'assistant', content: SUGGESTION },
            finish_reason: 'stop',
          },
        ],
        usage: { prompt_tokens: 32, completion_tokens: 9, total_tokens: 41 },
      };
      log({
        event: 'responded',
        requestId,
        delayMs: DELAY_MS,
        content: SUGGESTION,
      });
      res.writeHead(200, { 'content-type': 'application/json' });
      res.end(JSON.stringify(payload));
    }, DELAY_MS);
  });
});

server.listen(PORT, '127.0.0.1', () => {
  log({ event: 'listening', port: PORT, delayMs: DELAY_MS, content: SUGGESTION });
});
