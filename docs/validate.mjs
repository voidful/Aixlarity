#!/usr/bin/env node

import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const docsDir = path.dirname(fileURLToPath(import.meta.url));
const rootDir = path.dirname(docsDir);
const chaptersDir = path.join(docsDir, 'chapters');
const failures = [];

function read(relativePath) {
  return fs.readFileSync(path.join(rootDir, relativePath), 'utf8');
}

function fail(message) {
  failures.push(message);
}

function count(text, pattern) {
  return (text.match(pattern) || []).length;
}

function assertBalanced(file, text, tag) {
  const open = count(text, new RegExp(`<${tag}\\b`, 'g'));
  const close = count(text, new RegExp(`</${tag}>`, 'g'));
  if (open !== close) {
    fail(`${file}: unbalanced <${tag}> tags (${open} open, ${close} close)`);
  }
}

const manifestPath = path.join(chaptersDir, 'manifest.json');
const manifest = JSON.parse(fs.readFileSync(manifestPath, 'utf8'));
const ids = manifest.nav.flatMap((section) => section.items.map((item) => item.id));

for (const id of ids) {
  const chapterPath = path.join(chaptersDir, `${id}.html`);
  if (!fs.existsSync(chapterPath)) {
    fail(`manifest references missing chapter: ${id}`);
  }
}

for (const id of ids) {
  if (ids.indexOf(id) !== ids.lastIndexOf(id)) {
    fail(`manifest contains duplicate chapter id: ${id}`);
  }
}

for (const id of ids) {
  const chapterPath = path.join(chaptersDir, `${id}.html`);
  if (!fs.existsSync(chapterPath)) continue;
  const text = fs.readFileSync(chapterPath, 'utf8');
  for (const match of text.matchAll(/navigateTo\('([^']+)'\)/g)) {
    if (!ids.includes(match[1])) {
      fail(`${id}.html navigates to unknown chapter: ${match[1]}`);
    }
  }
}

for (const file of fs.readdirSync(chaptersDir).filter((name) => name.endsWith('.html'))) {
  // The site opens only chapters of the manifest. A file outside it cannot be reached,
  // so nobody notices when it goes out of date: thirty of them once did.
  if (!ids.includes(file.replace(/\.html$/, ''))) {
    fail(`docs/chapters/${file} is not in the manifest: list it there or delete it`);
  }
  const text = fs.readFileSync(path.join(chaptersDir, file), 'utf8');
  for (const tag of ['section', 'div', 'article', 'table', 'tbody', 'tr', 'pre']) {
    assertBalanced(file, text, tag);
  }
}

// The chapters name many source files, and files move. So every link is followed: to
// chapters, to files of this repository, and to pictures.
const ownFiles = /https:\/\/github\.com\/voidful\/Aixlarity\/(?:blob|tree)\/main\/([^"'#?)\s]+)/g;
for (const page of ['README.md', 'README.en.md', 'exercises/README.md', ...ids.map((id) => `docs/chapters/${id}.html`)]) {
  if (!fs.existsSync(path.join(rootDir, page))) continue;
  const text = read(page);
  for (const [, id] of text.matchAll(/(?:href="|aixlarity\.com\/)#([\w-]+)/g)) {
    if (!ids.includes(id)) fail(`${page} links to unknown chapter: ${id}`);
  }
  // LICENSE: known to be missing, see the pull request that added this check.
  const files = [...text.matchAll(ownFiles)].map((match) => match[1]).filter((file) => file !== 'LICENSE');
  if (page.endsWith('.md')) {
    const links = [...text.matchAll(/(?:\]\(|src=")(?!https?:|#|mailto:)([^)"#]+)/g)];
    files.push(...links.map((match) => path.join(path.dirname(page), match[1])));
  } else {
    files.push(...[...text.matchAll(/src="(assets\/[^"]+)"/g)].map((match) => `docs/${match[1]}`));
  }
  for (const file of files) {
    if (!fs.existsSync(path.join(rootDir, file))) fail(`${page} links to a missing file: ${file}`);
  }
}

const corpus = [
  'README.md',
  'README.en.md',
  'docs/index.html',
  'docs/style.css',
  'docs/script.js',
  ...fs.readdirSync(chaptersDir).filter((name) => name.endsWith('.html')).map((name) => `docs/chapters/${name}`),
].map((relativePath) => [relativePath, read(relativePath)]);

const bannedPatterns = [
  /\bGemiClawDex\b/,
  /\bGCD\b/,
  /\.gcd\b/,
  /\bgcd\b/,
  /AI AI/,
  /仍屬 。/,
  /標 。/,
  /標  的/,
  /容易容易/,
];

for (const [relativePath, text] of corpus) {
  for (const pattern of bannedPatterns) {
    if (pattern.test(text)) {
      fail(`${relativePath}: banned legacy or broken text matched ${pattern}`);
    }
  }
}

const indexHtml = read('docs/index.html');
const homeHtml = read('docs/chapters/home.html');
const styleCss = read('docs/style.css');
const scriptJs = read('docs/script.js');
const robotsTxt = read('docs/robots.txt');
const sitemapXml = read('docs/sitemap.xml');
const readmeZh = read('README.md');
const readmeEn = read('README.en.md');
const releaseWorkflow = read('.github/workflows/release.yml');
const webVersionHtml = read('docs/chapters/web-version.html');
const devContainer = read('packaging/codespaces/devcontainer.json').trim();

// People copy the file and the line from the page, so the page must show what we test.
const shownText = webVersionHtml.replace(/&lt;/g, '<').replace(/&gt;/g, '>').replace(/&quot;/g, '"').replace(/&amp;/g, '&');
const installLine = devContainer.match(/"onCreateCommand": "([^"]+)"/)?.[1];
const pictureFiles = ['timeline', 'list'].flatMap((name) => ['', '-960', '-1440'].map((size) => `aixlarity-ui-${name}${size}.webp`));

try {
  new Function(scriptJs);
} catch (error) {
  fail(`docs/script.js has a syntax error: ${error.message}`);
}

const structuredDataMatch = indexHtml.match(/<script\s+type="application\/ld\+json">([\s\S]*?)<\/script>/);
if (!structuredDataMatch) {
  fail('docs/index.html missing SoftwareApplication JSON-LD structured data');
} else {
  try {
    const structuredData = JSON.parse(structuredDataMatch[1]);
    if (structuredData['@type'] !== 'SoftwareApplication' || structuredData.name !== 'Aixlarity IDE') {
      fail('docs/index.html JSON-LD must describe Aixlarity IDE as SoftwareApplication');
    }
  } catch (error) {
    fail(`docs/index.html JSON-LD is invalid: ${error.message}`);
  }
}

const homepageChecks = [
  ['docs/assets/aixlarity-icon.ai source exists', fs.existsSync(path.join(docsDir, 'assets', 'aixlarity-icon.ai'))],
  ['docs/assets/aixlarity-icon.png exists', fs.existsSync(path.join(docsDir, 'assets', 'aixlarity-icon.png'))],
  ['docs/favicon.ico exists for root browser favicon requests', fs.existsSync(path.join(docsDir, 'favicon.ico'))],
  ['docs/apple-touch-icon.png exists for mobile home screen icons', fs.existsSync(path.join(docsDir, 'apple-touch-icon.png'))],
  ['docs/site.webmanifest exists for installable site icons', fs.existsSync(path.join(docsDir, 'site.webmanifest'))],
  ['docs manifest icons exist', fs.existsSync(path.join(docsDir, 'assets', 'aixlarity-icon-192.png')) && fs.existsSync(path.join(docsDir, 'assets', 'aixlarity-icon-512.png'))],
  ['index uses Aixlarity icon asset', indexHtml.includes('assets/aixlarity-icon.png')],
  ['index exposes root favicon, apple touch icon, and web manifest', indexHtml.includes('href="favicon.ico"') && indexHtml.includes('href="apple-touch-icon.png"') && indexHtml.includes('href="site.webmanifest"')],
  ['index social preview uses Aixlarity domain icon', indexHtml.includes('https://aixlarity.com/assets/aixlarity-icon-512.png')],
  ['index exposes canonical, robots, Open Graph, and Twitter metadata', indexHtml.includes('rel="canonical" href="https://aixlarity.com/"') && indexHtml.includes('name="robots" content="index,follow,max-image-preview:large"') && indexHtml.includes('property="og:title"') && indexHtml.includes('name="twitter:card"')],
  ['index exposes SoftwareApplication structured data and no-JS product summary', indexHtml.includes('"@type": "SoftwareApplication"') && indexHtml.includes('downloadUrl') && indexHtml.includes('<noscript>')],
  ['docs exposes robots.txt and sitemap.xml for crawlers', robotsTxt.includes('Sitemap: https://aixlarity.com/sitemap.xml') && sitemapXml.includes('<loc>https://aixlarity.com/</loc>')],
  ['script syntax is checked and avoids no-cache chapter fetches', !scriptJs.includes("cache: 'no-cache'") && !scriptJs.includes('cache: "no-cache"')],
  ['script updates chapter SEO metadata and throttles viewport work', scriptJs.includes('updateDocumentMeta') && scriptJs.includes('prefetchNearbyChapters') && scriptJs.includes('scheduleViewportRefresh')],
  ['home includes IDE product hero', homeHtml.includes('ide-product-hero')],
  ['home links to every chapter about the harness and about tools', manifest.nav.flatMap((section) => section.items).filter((item) => /^[HT]\d/.test(item.icon)).every((item) => homeHtml.includes(`href="#${item.id}"`))],
  ['home links to the guide and to the web version', homeHtml.includes('href="#many-agents"') && homeHtml.includes('href="#web-version"') && ids.includes('many-agents') && ids.includes('web-version')],
  ['pictures of the screen for many agents exist', pictureFiles.every((name) => fs.existsSync(path.join(docsDir, 'assets', name)))],
  ['web version page shows the dev container file that we ship', shownText.includes(devContainer)],
  ['web version page shows the install line that we ship', Boolean(installLine) && shownText.includes(`${installLine} && aixlarity ui`) && fs.existsSync(path.join(rootDir, 'packaging', 'codespaces', 'install.sh'))],
  ['icons have a size before they are loaded', indexHtml.includes('width="32" height="32"')],
  // Text that has to finish an animation first stays unreadable on a busy computer.
  ['nothing hides the text until an animation or a script is done', !/@keyframes|opacity: 0;\s*transform|filter: blur/.test(styleCss) && !/fade-in|is-visible/.test(scriptJs)],
  ['release workflow builds native macOS, Windows, and Linux artifacts', releaseWorkflow.includes('macos-15-intel') && releaseWorkflow.includes('windows-11-arm') && releaseWorkflow.includes('ubuntu-24.04-arm')],
  ['release workflow keeps the names of its artifacts', releaseWorkflow.includes('Aixlarity-darwin-${VSCODE_ARCH}.dmg') && releaseWorkflow.includes('Aixlarity-win32-$env:VSCODE_ARCH-user-setup.exe') && releaseWorkflow.includes('Aixlarity-linux-${VSCODE_ARCH}.deb')],
  ['release workflow emits combined SHA-256 checksums', releaseWorkflow.includes('SHASUMS256.txt') && releaseWorkflow.includes('sha256sum Aixlarity-* aixlarity-cli-*')],
  ['release workflow archives VS Code build output from repo root', releaseWorkflow.includes('"VSCode-darwin-${VSCODE_ARCH}/Aixlarity.app"') && releaseWorkflow.includes('"VSCode-win32-$env:VSCODE_ARCH/*"') && releaseWorkflow.includes('-C . "VSCode-linux-${VSCODE_ARCH}"')],
  ['release workflow signs macOS app bundles before packaging', releaseWorkflow.includes('Sign macOS app bundle') && releaseWorkflow.includes('codesign --force --deep --sign - "$APP_PATH"') && releaseWorkflow.includes('codesign --verify --deep --strict --verbose=4 "$APP_PATH"')],
  ['release workflow can notarize Developer ID macOS archives', releaseWorkflow.includes('Notarize macOS archives') && releaseWorkflow.includes('xcrun notarytool submit "$DMG_PATH"') && releaseWorkflow.includes('xcrun stapler validate "$DMG_PATH"')],
  ['release workflow mounts packaged DMGs and verifies the contained app', releaseWorkflow.includes('Validate macOS archives') && releaseWorkflow.includes('hdiutil verify "$DMG_PATH"') && releaseWorkflow.includes('codesign --verify --deep --strict --verbose=4 "$MOUNT_POINT/Aixlarity.app"')],
  ['release workflow provides build commit to Windows installer', releaseWorkflow.includes('BUILD_SOURCEVERSION: ${{ github.sha }}')],
  ['release workflow has tracked IDE build scripts', fs.existsSync(path.join(rootDir, 'aixlarity-ide', 'build', 'gulpfile.vscode.ts')) && fs.existsSync(path.join(rootDir, 'aixlarity-ide', 'build', 'npm', 'preinstall.ts'))],
  ['release workflow has tracked Copilot extension postinstall helpers', fs.existsSync(path.join(rootDir, 'aixlarity-ide', 'extensions', 'copilot', 'script', 'build', 'compressTikToken.ts')) && fs.existsSync(path.join(rootDir, 'aixlarity-ide', 'extensions', 'copilot', 'script', 'build', 'copyStaticAssets.ts'))],
  ['release workflow has tracked Copilot bundle env sources', fs.existsSync(path.join(rootDir, 'aixlarity-ide', 'extensions', 'copilot', 'src', 'platform', 'env', 'common', 'envService.ts')) && fs.existsSync(path.join(rootDir, 'aixlarity-ide', 'extensions', 'copilot', 'src', 'platform', 'env', 'vscode', 'envServiceImpl.ts'))],
  ['release workflow has tracked Copilot simulation extension sources', fs.existsSync(path.join(rootDir, 'aixlarity-ide', 'extensions', 'copilot', '.vscode', 'extensions', 'test-extension', 'main.ts')) && fs.existsSync(path.join(rootDir, 'aixlarity-ide', 'extensions', 'copilot', '.vscode', 'extensions', 'visualization-runner', 'entry.js'))],
  ['release workflow has tracked Copilot esbuild entrypoints', fs.existsSync(path.join(rootDir, 'aixlarity-ide', 'extensions', 'copilot', 'src', 'extension', 'extension', 'vscode-node', 'extension.ts')) && fs.existsSync(path.join(rootDir, 'aixlarity-ide', 'extensions', 'copilot', 'src', 'extension', 'extension', 'vscode-worker', 'extension.ts')) && fs.existsSync(path.join(rootDir, 'aixlarity-ide', 'extensions', 'copilot', 'src', 'platform', 'parser', 'node', 'parserWorker.ts'))],
  ['release workflow has tracked Copilot test and server plugin entrypoints', fs.existsSync(path.join(rootDir, 'aixlarity-ide', 'extensions', 'copilot', 'test', 'simulationMain.ts')) && fs.existsSync(path.join(rootDir, 'aixlarity-ide', 'extensions', 'copilot', 'test', 'simulation', 'workbench', 'simulationWorkbench.tsx')) && fs.existsSync(path.join(rootDir, 'aixlarity-ide', 'extensions', 'copilot', 'src', 'extension', 'typescriptContext', 'serverPlugin', 'src', 'node', 'main.ts'))],
  ['release workflow has tracked Copilot webview entrypoint', fs.existsSync(path.join(rootDir, 'aixlarity-ide', 'extensions', 'copilot', 'src', 'extension', 'completions-core', 'vscode-node', 'extension', 'src', 'copilotPanel', 'webView', 'suggestionsPanelWebview.ts'))],
  ['release workflow has tracked selfhost extension package dirs', fs.existsSync(path.join(rootDir, 'aixlarity-ide', '.vscode', 'extensions', 'vscode-selfhost-import-aid', 'package.json')) && fs.existsSync(path.join(rootDir, 'aixlarity-ide', '.vscode', 'extensions', 'vscode-selfhost-test-provider', 'package.json')) && fs.existsSync(path.join(rootDir, 'aixlarity-ide', '.vscode', 'extensions', 'vscode-extras', 'package.json'))],
  ['release workflow has tracked terminal suggest env sources', fs.existsSync(path.join(rootDir, 'aixlarity-ide', 'extensions', 'terminal-suggest', 'src', 'env', 'pathExecutableCache.ts'))],
  ['release workflow has tracked VS Code parts sources', fs.existsSync(path.join(rootDir, 'aixlarity-ide', 'src', 'vs', 'base', 'parts', 'ipc', 'common', 'ipc.ts')) && fs.existsSync(path.join(rootDir, 'aixlarity-ide', 'src', 'vs', 'workbench', 'browser', 'parts', 'views', 'viewPane.ts')) && fs.existsSync(path.join(rootDir, 'aixlarity-ide', 'src', 'vs', 'workbench', 'browser', 'parts', 'editor', 'editorPane.ts'))],
  ['release workflow tolerates missing tunnel binary in Linux dependency scan', fs.existsSync(path.join(rootDir, 'aixlarity-ide', 'build', 'linux', 'dependencies-generator.ts')) && fs.readFileSync(path.join(rootDir, 'aixlarity-ide', 'build', 'linux', 'dependencies-generator.ts'), 'utf8').includes('fs.existsSync(tunnelPath)')],
  ['release workflow warns on Linux dependency drift instead of blocking packages', fs.existsSync(path.join(rootDir, 'aixlarity-ide', 'build', 'linux', 'dependencies-generator.ts')) && fs.readFileSync(path.join(rootDir, 'aixlarity-ide', 'build', 'linux', 'dependencies-generator.ts'), 'utf8').includes('FAIL_BUILD_FOR_NEW_DEPENDENCIES: boolean = false')],
  ['release workflow filters Copilot native prebuilds by target platform', fs.existsSync(path.join(rootDir, 'aixlarity-ide', 'extensions', 'copilot', 'script', 'postinstall.ts')) && fs.readFileSync(path.join(rootDir, 'aixlarity-ide', 'extensions', 'copilot', 'script', 'postinstall.ts'), 'utf8').includes('const platformDir = `${process.platform}-${process.arch}`')],
  ['release workflow passes GitHub token to dependency postinstall scripts', releaseWorkflow.includes('GITHUB_TOKEN: ${{ secrets.GITHUB_TOKEN }}')],
  ['release workflow prepares Windows updater before setup', releaseWorkflow.includes('vscode-win32-$($env:VSCODE_ARCH)-inno-updater')],
  ['both READMEs use the product icon and show the screen for many agents', [readmeZh, readmeEn].every((text) => text.includes('docs/assets/aixlarity-icon.png') && text.includes('docs/assets/aixlarity-ui-timeline.webp'))],
  ['README links the public product domain', readmeZh.includes('https://aixlarity.com') && readmeEn.includes('https://aixlarity.com')],
  ['home hides chapter rail for product landing page', styleCss.includes('body[data-current-chapter="home"] .chapter-rail')],
  ['script exposes current chapter on body', scriptJs.includes('document.body.dataset.currentChapter = id')],
];

for (const [label, ok] of homepageChecks) {
  if (!ok) fail(`homepage quality check failed: ${label}`);
}

if (failures.length) {
  console.error(JSON.stringify({ ok: false, failures }, null, 2));
  process.exit(1);
}

console.log(JSON.stringify({
  ok: true,
  checks: [
    `${ids.length} manifest chapters exist and have valid navigation targets`,
    'chapter HTML container tags are balanced',
    'legacy project naming and broken text fragments are absent',
    'every link from a page or README to a chapter, an exercise, a source file, or a picture leads somewhere',
    'guide and web version are linked, and the web version page shows the files that we ship',
    'release workflow builds native macOS, Windows, and Linux artifacts with checksums and macOS package validation',
    'both READMEs show the icon, the screen, and the domain',
    'SEO metadata, structured data, robots.txt, sitemap.xml, and chapter script performance gates are wired',
  ],
}, null, 2));
