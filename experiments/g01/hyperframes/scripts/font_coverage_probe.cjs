const fontkit = require('fontkit');
const fonts = {
  noto: fontkit.openSync('C:/Windows/Fonts/NotoSansSC-VF.ttf'),
  sym: fontkit.openSync('C:/Windows/Fonts/seguisym.ttf'),
  emoji: fontkit.openSync('C:/Windows/Fonts/seguiemj.ttf'),
};
for (const [k,f] of Object.entries(fonts)) {
  console.log(k, f.familyName, f.fullName, 'postscript=', f.postscriptName, 'numGlyphs=', f.numGlyphs, 'tables=', ['COLR','CPAL','CBDT','CBLC','sbix','SVG '].filter(t=>f[t]||f.directory?.tables?.[t]).join(','));
}
const texts = {
  wrap: '自动视频工具需要准确的中文排版、字体回退、换行和标点，以及 English words、数字 12345 与符号 ★。',
  emoji: '自动 Emoji 回退: 😀 🎬 ✅',
  symbols: '☀ ☺ ♠ ✔ ✉ ⚠ ☎ ★ ✂ ♥ ♦ ♣ ♪',
  missing: '\uE123\uFFFF\u{10FFFD}\u{10FFFF}\u0378\u20BB7'
};
for (const [name, text] of Object.entries(texts)) {
  console.log('---', name, '---');
  const seen = new Set();
  for (const ch of Array.from(text)) {
    if (seen.has(ch)) continue; seen.add(ch);
    if (/\s/.test(ch)) continue;
    const cp = ch.codePointAt(0).toString(16).toUpperCase().padStart(4,'0');
    const cover = Object.entries(fonts).map(([k,f])=>`${k}:${typeof f.hasGlyphForCodePoint==='function' ? f.hasGlyphForCodePoint(ch.codePointAt(0)) : 'n/a'}`).join(' ');
    console.log(`${ch} U+${cp} ${cover}`);
  }
}
