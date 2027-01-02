import http from 'node:http';
import fs from 'node:fs';
import path from 'node:path';

const LISTEN_PORT = Number(process.env.T06LAT_PROXY_PORT || 8150);
const REAL_PORT = Number(process.env.T06LAT_REAL_PORT || 8152);
const LOG = path.resolve('target/t06lat-proxy.log');
fs.writeFileSync(LOG, '');
const write = (entry) => fs.appendFileSync(LOG, JSON.stringify(entry) + '\n');
let nextRequest = 0;

const server = http.createServer((req, res) => {
  const origin = req.headers.origin || '';
  const cors = {
    'access-control-allow-origin': origin || '*',
    'access-control-allow-methods': 'GET, POST, OPTIONS',
    'access-control-allow-headers': '*',
  };
  if (req.method === 'OPTIONS') {
    res.writeHead(204, cors);
    res.end();
    return;
  }
  const requestId = `obs-${++nextRequest}`;
  const startedAtMs = Date.now();
  const startedAt = new Date(startedAtMs).toISOString();
  const chunks = [];
  let bodyBytes = 0;
  req.on('data', (chunk) => {
    chunks.push(chunk);
    bodyBytes += chunk.length;
  });
  req.on('end', () => {
    const requestBody = Buffer.concat(chunks).toString('utf8');
    let parsedRequest = null;
    try { parsedRequest = JSON.parse(requestBody); } catch {}
    write({
      event: 'request',
      requestId,
      startedAt,
      startedAtMs,
      method: req.method,
      url: req.url,
      origin,
      bodyBytes,
      model: parsedRequest?.model ?? null,
      stream: parsedRequest?.stream ?? null,
      max_tokens: parsedRequest?.max_tokens ?? null,
      messages: parsedRequest?.messages ?? null,
    });
    const forwardHeaders = {};
    for (const [key, value] of Object.entries(req.headers)) {
      if (key === 'host' || key === 'origin' || key === 'content-length') continue;
      forwardHeaders[key] = value;
    }
    forwardHeaders.host = `127.0.0.1:${REAL_PORT}`;
    const upstream = http.request(
      {
        host: '127.0.0.1',
        port: REAL_PORT,
        method: req.method,
        path: req.url,
        headers: forwardHeaders,
      },
      (upstreamRes) => {
        const responseChunks = [];
        upstreamRes.on('data', (chunk) => responseChunks.push(chunk));
        upstreamRes.on('end', () => {
          const responseBody = Buffer.concat(responseChunks).toString('utf8');
          let parsedResponse = null;
          try { parsedResponse = JSON.parse(responseBody); } catch {}
          const finishedAtMs = Date.now();
          write({
            event: 'response',
            requestId,
            startedAtMs,
            finishedAtMs,
            finishedAt: new Date(finishedAtMs).toISOString(),
            durationMs: finishedAtMs - startedAtMs,
            status: upstreamRes.statusCode,
            model: parsedResponse?.model ?? null,
            usage: parsedResponse?.usage ?? null,
            content: parsedResponse?.choices?.[0]?.message?.content ?? null,
            finish_reason: parsedResponse?.choices?.[0]?.finish_reason ?? null,
            responseBytes: responseBody.length,
          });
          const headers = { ...upstreamRes.headers, ...cors };
          res.writeHead(upstreamRes.statusCode || 502, headers);
          res.end(responseBody);
        });
      },
    );
    upstream.on('error', (error) => {
      const finishedAtMs = Date.now();
      write({
        event: 'upstream_error',
        requestId,
        startedAtMs,
        finishedAtMs,
        durationMs: finishedAtMs - startedAtMs,
        error: String(error),
      });
      res.writeHead(502, { ...cors, 'content-type': 'application/json' });
      res.end(JSON.stringify({ error: 'observer_proxy_upstream_error' }));
    });
    upstream.end(requestBody);
  });
});
server.listen(LISTEN_PORT, '127.0.0.1', () => {
  write({ event: 'listening', port: LISTEN_PORT, upstreamPort: REAL_PORT, at: new Date().toISOString(), mode: 'transparent-observer-no-injected-delay' });
  console.log(`observer proxy listening on ${LISTEN_PORT} -> ${REAL_PORT}`);
});
