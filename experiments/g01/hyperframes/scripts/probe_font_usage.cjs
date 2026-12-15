// Supplementary DOM/CDP probe for the G01 R1 text spike.
// Serves the local spike projects over loopback and inspects the same HTML/CSS in
// system Chrome with puppeteer-core. It does NOT replace HyperFrames snapshot
// evidence; it records computed line boxes and the platform fonts Chrome chose
// for each text node.
const http = require('http');
const fs = require('fs');
const path = require('path');
const puppeteer = require('puppeteer-core');

const rootDir = path.resolve(__dirname, '..');
const chromePath = 'C:/Program Files/Google/Chrome/Application/chrome.exe';

const MIME = {
  '.html': 'text/html; charset=utf-8',
  '.js': 'text/javascript; charset=utf-8',
  '.css': 'text/css; charset=utf-8',
  '.ttf': 'font/ttf',
  '.png': 'image/png',
  '.json': 'application/json',
};

function startServer() {
  const server = http.createServer((req, res) => {
    try {
      const urlPath = decodeURIComponent(new URL(req.url, 'http://127.0.0.1').pathname);
      const file = path.resolve(rootDir, `.${urlPath}`);
      if (!file.startsWith(rootDir + path.sep)) {
        res.statusCode = 403;
        res.end('forbidden');
        return;
      }
      fs.readFile(file, (error, data) => {
        if (error) {
          res.statusCode = 404;
          res.end('not found');
          return;
        }
        res.setHeader('Content-Type', MIME[path.extname(file).toLowerCase()] || 'application/octet-stream');
        res.end(data);
      });
    } catch (error) {
      res.statusCode = 400;
      res.end('bad request');
    }
  });
  return new Promise((resolve) => {
    server.listen(0, '127.0.0.1', () => resolve(server));
  });
}

async function inspectPage(page, client, url, selectors) {
  await page.goto(url, { waitUntil: 'load' });
  await page.evaluate(() => document.fonts.ready);
  await new Promise((resolve) => setTimeout(resolve, 300));

  const loadedFonts = await page.evaluate(() =>
    Array.from(document.fonts).map((font) => ({
      family: font.family,
      weight: font.weight,
      status: font.status,
    })),
  );

  const DOM = await client.send('DOM.getDocument', { depth: -1 });
  const rootNodeId = DOM.root.nodeId;
  const nodes = [];
  for (const selector of selectors) {
    const { nodeId } = await client.send('DOM.querySelector', { nodeId: rootNodeId, selector });
    if (!nodeId) {
      nodes.push({ selector, error: 'selector not found' });
      continue;
    }
    const layout = await page.evaluate((sel) => {
      const el = document.querySelector(sel);
      if (!el) return null;
      const range = document.createRange();
      range.selectNodeContents(el);
      const rects = Array.from(range.getClientRects()).map((r) => ({
        x: Number(r.x.toFixed(2)),
        y: Number(r.y.toFixed(2)),
        width: Number(r.width.toFixed(2)),
        height: Number(r.height.toFixed(2)),
      }));
      const cs = getComputedStyle(el);
      return {
        text: el.textContent,
        rects,
        style: {
          fontFamily: cs.fontFamily,
          fontSize: cs.fontSize,
          fontWeight: cs.fontWeight,
          lineHeight: cs.lineHeight,
          maxWidth: cs.maxWidth,
          width: cs.width,
          whiteSpace: cs.whiteSpace,
        },
      };
    }, selector);
    let fonts = null;
    let fontError = null;
    try {
      const response = await client.send('CSS.getPlatformFontsForNode', { nodeId });
      fonts = response.fonts;
    } catch (error) {
      fontError = String(error && error.message ? error.message : error);
    }
    nodes.push({ selector, layout, fonts, fontError });
  }
  return { url, loadedFonts, nodes };
}

(async () => {
  const server = await startServer();
  const port = server.address().port;
  const base = `http://127.0.0.1:${port}`;
  let browser;
  try {
    browser = await puppeteer.launch({
      executablePath: chromePath,
      headless: true,
      args: [
        '--no-first-run',
        '--disable-background-networking',
        '--disable-extensions',
        '--hide-scrollbars',
        '--mute-audio',
      ],
    });
    const page = await browser.newPage();
    await page.setViewport({ width: 1920, height: 1080, deviceScaleFactor: 1 });
    await page.setRequestInterception(true);
    const blocked = [];
    page.on('request', (request) => {
      const requestUrl = request.url();
      if (requestUrl.startsWith(base) || requestUrl.startsWith('data:')) {
        request.continue();
      } else {
        blocked.push(requestUrl);
        request.abort();
      }
    });
    const client = await page.createCDPSession();
    await client.send('DOM.enable');
    await client.send('CSS.enable');
    const result = {
      chromeVersion: await browser.version(),
      blockedNonLocalRequests: blocked,
      pages: [],
    };
    result.pages.push(
      await inspectPage(page, client, `${base}/spike-project-r1-text/index.html`, ['#wrap', '#emoji']),
    );
    result.pages.push(
      await inspectPage(page, client, `${base}/r1-text-probes/index.html`, [
        '#noto-only',
        '#symbol-first',
        '#emoji-first',
        '#normal',
        '#missing',
        '#symbols',
      ]),
    );
    result.blockedNonLocalRequests = blocked;
    console.log(JSON.stringify(result, null, 2));
  } finally {
    if (browser) await browser.close().catch(() => {});
    await new Promise((resolve) => server.close(resolve));
  }
})().catch((error) => {
  console.error(error && error.stack ? error.stack : String(error));
  process.exitCode = 1;
});
