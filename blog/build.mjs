// Assembles blog/dist from the sources: the page from template.html and the
// section partials (maths rendered with KaTeX), plus css, js, fonts and the
// KaTeX assets. The WebAssembly in dist/pkg is built by build.sh.
//
//   node build.mjs                    build the page once
//   node build.mjs --watch --serve    rebuild on change and serve on :8000

import { cpSync, existsSync, mkdirSync, readFileSync, readdirSync, rmSync, watch, writeFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { dirname, extname, join, normalize, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import katex from 'katex';

const blog = dirname(fileURLToPath(import.meta.url));
// BLOG_DIST builds somewhere else, so several people can build at once.
const dist = process.env.BLOG_DIST ? resolve(process.env.BLOG_DIST) : join(blog, 'dist');
const modules = join(blog, 'node_modules');

/** Renders \( inline \) and \[ display \] maths outside <script>, <pre> and <code>. */
function renderMaths(html, file) {
  const kept = [];
  const masked = html.replace(/<(script|pre|code)\b[\s\S]*?<\/\1>/g, (block) => {
    kept.push(block);
    return `\u0000${kept.length - 1}\u0000`;
  });
  const render = (tex, displayMode) => {
    try {
      return katex.renderToString(tex, { displayMode, throwOnError: true, output: 'html' });
    } catch (error) {
      throw new Error(`${file}: ${error.message}`);
    }
  };
  return masked
    .replace(/\\\[([\s\S]+?)\\\]/g, (_, tex) => render(tex, true))
    .replace(/\\\(([\s\S]+?)\\\)/g, (_, tex) => render(tex, false))
    .replace(/\u0000(\d+)\u0000/g, (_, i) => kept[Number(i)]);
}

function page() {
  const sectionsDir = join(blog, 'sections');
  const files = readdirSync(sectionsDir).filter((f) => f.endsWith('.html')).sort();
  const sections = files.map((f) => renderMaths(readFileSync(join(sectionsDir, f), 'utf8'), f));
  // The table of contents lists each section's <h2>.
  const toc = sections
    .map((html) => {
      const id = html.match(/<section[^>]*\bid="([^"]+)"/)?.[1];
      const title = html
        .match(/<h2[^>]*>([\s\S]*?)<\/h2>/)?.[1]
        .replace(/<span class="tile">[\s\S]*?<\/span>/, '') // the number: the list counts
        .replace(/<[^>]+>/g, '')
        .trim();
      return id && title ? `<li><a href="#${id}">${title}</a></li>` : '';
    })
    .join('\n        ');
  const template = readFileSync(join(blog, 'template.html'), 'utf8');
  // Each section may have a stylesheet of its own: css/<n>-<name>.css.
  const styles = readdirSync(join(blog, 'css'))
    .filter((f) => /^\d+-.*\.css$/.test(f))
    .sort()
    .map((f) => `<link rel="stylesheet" href="css/${f}">`)
    .join('\n  ');
  return template
    .replace('<!-- SECTION_CSS -->', styles)
    .replace('<!-- TOC -->', toc)
    .replace('<!-- SECTIONS -->', sections.join('\n'));
}

function build() {
  const started = performance.now();
  mkdirSync(dist, { recursive: true });
  for (const dir of ['css', 'js', 'fonts', 'vendor']) rmSync(join(dist, dir), { recursive: true, force: true });
  cpSync(join(blog, 'css'), join(dist, 'css'), { recursive: true });
  cpSync(join(blog, 'js'), join(dist, 'js'), { recursive: true });
  if (existsSync(join(blog, 'assets'))) cpSync(join(blog, 'assets'), join(dist, 'assets'), { recursive: true });

  // Fonts: latin subsets only.
  mkdirSync(join(dist, 'fonts'));
  const fonts = {
    'atkinson-hyperlegible': ['latin-400-normal', 'latin-400-italic', 'latin-700-normal'],
    'silkscreen': ['latin-400-normal', 'latin-700-normal'],
  };
  for (const [family, styles] of Object.entries(fonts)) {
    for (const style of styles) {
      const file = `${family}-${style}.woff2`;
      cpSync(join(modules, '@fontsource', family, 'files', file), join(dist, 'fonts', file));
    }
    cpSync(join(modules, '@fontsource', family, 'LICENSE'), join(dist, 'fonts', `${family}-LICENSE.txt`));
  }

  // KaTeX: the stylesheet and fonts for build-time maths, and the module
  // for figures that typeset at run time (see renderMaths in js/lib/ui.js).
  const katexDist = join(modules, 'katex', 'dist');
  mkdirSync(join(dist, 'vendor', 'katex'), { recursive: true });
  for (const file of ['katex.min.css', 'katex.mjs']) cpSync(join(katexDist, file), join(dist, 'vendor', 'katex', file));
  cpSync(join(katexDist, 'fonts'), join(dist, 'vendor', 'katex', 'fonts'), {
    recursive: true,
    filter: (src) => !/\.(ttf|woff)$/.test(src),
  });
  cpSync(join(modules, 'katex', 'LICENSE'), join(dist, 'vendor', 'katex', 'LICENSE.txt'));

  writeFileSync(join(dist, 'index.html'), page());
  // The play page (play.html) is a page of its own, used as it is.
  cpSync(join(blog, 'play.html'), join(dist, 'play.html'));
  // GitHub Pages: serve files as they are.
  writeFileSync(join(dist, '.nojekyll'), '');
  if (!existsSync(join(dist, 'pkg', 'nim_web_bg.wasm'))) {
    console.warn('warning: dist/pkg is missing; run sh build.sh once to build the engine');
  }
  console.log(`page built in ${(performance.now() - started).toFixed(0)} ms`);
}

function serve(port = Number(process.env.PORT ?? 8000)) {
  const types = {
    '.html': 'text/html; charset=utf-8', '.js': 'text/javascript', '.mjs': 'text/javascript',
    '.css': 'text/css', '.wasm': 'application/wasm', '.woff2': 'font/woff2', '.svg': 'image/svg+xml',
    '.png': 'image/png', '.json': 'application/json', '.txt': 'text/plain',
  };
  createServer((request, response) => {
    let path = normalize(decodeURIComponent(new URL(request.url, 'http://x').pathname));
    if (path.endsWith('/')) path += 'index.html';
    const file = join(dist, path);
    if (!file.startsWith(dist) || !existsSync(file)) {
      response.writeHead(404).end('not found');
      return;
    }
    response.writeHead(200, { 'content-type': types[extname(file)] ?? 'application/octet-stream', 'cache-control': 'no-store' });
    response.end(readFileSync(file));
  }).listen(port, () => console.log(`serving blog/dist on http://localhost:${port}/`));
}

build();
if (process.argv.includes('--watch')) {
  let timer;
  for (const dir of ['sections', 'css', 'js', 'template.html', 'play.html']) {
    watch(join(blog, dir), { recursive: true }, () => {
      clearTimeout(timer);
      timer = setTimeout(() => {
        try {
          build();
        } catch (error) {
          console.error(error.message);
        }
      }, 100);
    });
  }
  console.log('watching sections/, css/, js/, template.html and play.html');
}
if (process.argv.includes('--serve')) serve();
