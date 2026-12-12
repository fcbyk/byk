// GitHub Pages 不认 clean URL：rspress 只产出 `foo.html`，访问
// `/docs/cli/commands` 会直接 404。构建后给每页再补一份 `foo/index.html`，
// 带不带扩展名都能命中。CNAME 也在这里写，Pages 才能认出自定义域名。
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const DIST = path.resolve(__dirname, '..', 'doc_build');

function toDirectoryIndex(dir) {
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      toDirectoryIndex(full);
      continue;
    }
    if (!entry.name.endsWith('.html')) continue;
    if (entry.name === 'index.html' || entry.name === '404.html') continue;

    const page = full.slice(0, -'.html'.length);
    fs.mkdirSync(page, { recursive: true });
    fs.copyFileSync(full, path.join(page, 'index.html'));
  }
}

toDirectoryIndex(DIST);
fs.writeFileSync(path.join(DIST, 'CNAME'), 'cli.fcbyk.com\n');
console.log('[pages] clean URLs + CNAME ready');
