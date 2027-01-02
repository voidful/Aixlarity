#!/usr/bin/env node

import fs from 'node:fs';
import { createHash } from 'node:crypto';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { SITE, build, manifest, pages } from './build.mjs';
import feedback from '../experiments/feedback/feedback.js';
import { matchesReport } from '../experiments/scenarios/count.mjs';
import { words as desktopLabels } from '../crates/aixlarity-cli/ui/zh.js';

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

const addresses = new Set(pages.map(({ address }) => address));
const chinese = pages.filter(({ language }) => language === 'zh-Hant');

for (const { address, source } of pages) {
  if (pages.filter((page) => page.address === address).length > 1) fail(`the manifest lists ${address} twice`);
  if (!fs.existsSync(path.join(docsDir, source))) fail(`the manifest names a missing file: docs/${source}`);
}

// Pages are part of the repository, and nobody should have to remember to build them.
const built = build();
for (const [name, text] of built) {
  const target = path.join(docsDir, name);
  if (!fs.existsSync(target) || fs.readFileSync(target, 'utf8') !== text) {
    fail(`docs/${name} is out of date: run node docs/build.mjs`);
  }
}

const sources = fs.readdirSync(chaptersDir, { recursive: true }).filter((name) => name.endsWith('.html')).map((name) => `chapters/${name}`);

for (const file of [...sources, 'chapters/manifest.json', 'try.js']) {
  if (/彼此把關|互相檢查成果|工單/u.test(read(`docs/${file}`))) {
    fail(`docs/${file} should use the current site terms for peer checks and tasks`);
  }
}

for (const file of sources) {
  // Nothing leads to a file outside the manifest, so nobody notices when it goes out of
  // date: thirty of them once did.
  if (!pages.some(({ source }) => source === file)) fail(`docs/${file} is not in the manifest: list it there or delete it`);
  const text = read(`docs/${file}`);
  for (const tag of ['section', 'div', 'article', 'table', 'tbody', 'tr', 'pre']) {
    assertBalanced(file, text, tag);
  }
  const level = text.match(/<!--topics:(h[23])-->/)?.[1];
  if (level) {
    const { address } = pages.find(page => page.source === file);
    const html = built.get(address.slice(1) + 'index.html');
    const optional = text.split(`<!--topics:${level}-->`)[1];
    const expected = count(optional, new RegExp(`^    <${level}\\b`, 'gm'));
    const actual = count(html, /<details class="reading-topic">/g);
    if (!expected || expected !== actual) fail(`${file} has ${expected} topics but only ${actual} disclosures`);
    for (const tag of ['details', 'summary']) assertBalanced(address, html, tag);
    const ids = [...html.matchAll(/<h[23] id="([^"]+)"/g)].map(([, id]) => id);
    if (new Set(ids).size !== ids.length) fail(`${file} contains duplicate section links`);
  }
}

function practiceData(html) {
  return JSON.parse(html.match(/<script type="application\/json" id="practice-data">([\s\S]*?)<\/script>/)[1]);
}

/** Guide sections are linked from other chapters, releases and both READMEs.
 * A page can still exist after one of its sections has gone away. */
function isServed(address) {
  const [place] = address.split(/[?#]/);
  if (!addresses.has(place)) return !place.endsWith('/') && fs.existsSync(path.join(docsDir, place));
  const fragment = address.split('#')[1];
  if (!fragment) return true;
  const html = built.get(place.slice(1) + 'index.html');
  if (html.includes(`id="${fragment}"`)) return true;
  // The practice page also switches exercises by their ID in the URL.
  return place.endsWith('/try/') && practiceData(html).cases.some(({ id }) => id === fragment);
}

// The chapters name many source files, and files move. So every link is followed: to
// pages, to files of this repository, and to pictures.
const ownFiles = /https:\/\/github\.com\/voidful\/Aixlarity\/(?:blob|tree)\/main\/([^"'#?)\s]+)/g;
for (const page of ['README.md', 'README.en.md', 'CONTRIBUTING.md', 'docs/architecture.md', 'exercises/README.md', 'exercises/01-many-agents/README.md', 'exercises/02-own-goal/README.md']) {
  const text = read(page);
  for (const [, address] of text.matchAll(/https:\/\/aixlarity\.com(\/[^)"\s]*)/g)) {
    if (address.startsWith('/#') || !isServed(address)) fail(`${page} links to a page that does not exist: ${address}`);
  }
  const links = [...text.matchAll(/(?:\]\(|src=")(?!https?:|#|mailto:)([^)"#]+)/g)].map((match) => path.join(path.dirname(page), match[1]));
  for (const file of [...links, ...[...text.matchAll(ownFiles)].map((match) => match[1])]) {
    if (!fs.existsSync(path.join(rootDir, file))) fail(`${page} links to a missing file: ${file}`);
  }
}

const seen = { title: new Map(), description: new Map() };
for (const [name, text] of built) {
  if (!name.endsWith('.html')) continue;
  for (const [, file] of text.matchAll(ownFiles)) {
    if (!fs.existsSync(path.join(rootDir, file))) fail(`docs/${name} links to a missing file: ${file}`);
  }
  const parts = [...text.matchAll(/ (?:src|href)="([^"]+)"/g)].map((match) => match[1])
    .concat([...text.matchAll(/ srcset="([^"]+)"/g)].flatMap((match) => match[1].split(',').map((part) => part.trim().split(' ')[0])));
  for (const link of parts) {
    if (/^(https?:|mailto:)/.test(link)) continue;
    // From a page in a folder, an address without the first stroke leads somewhere else.
    if (link.startsWith('#') ? !text.includes(`id="${link.slice(1)}"`) : !link.startsWith('/') || !isServed(link)) {
      fail(`docs/${name} has a link that leads nowhere: ${link}`);
    }
  }
  // Inspect the rendered tag. A template can put the text alternative on a
  // different line, and a decorative image still needs an explicit empty alt.
  for (const [tag] of text.matchAll(/<img\b[^>]*>/gi)) {
    if (!/\s+alt\s*=\s*(?:"[^"]*"|'[^']*')/i.test(tag)) {
      fail(`docs/${name} is missing an image description: ${tag}`);
    }
  }
  // Two pages with the same words in the results of a search compete with each other.
  for (const [what, pattern] of [['title', /<title>([^<]+)</], ['description', /<meta name="description" content="([^"]+)"/]]) {
    const words = text.match(pattern)?.[1];
    if (!words) fail(`docs/${name} has no ${what}`);
    if (seen[what].has(words)) fail(`docs/${name} has the ${what} of docs/${seen[what].get(words)}`);
    seen[what].set(words, name);
  }
  if (count(text, /<h1[ >]/g) !== 1) fail(`docs/${name} must have exactly one <h1>`);
  // See `isLikeAnEmail` in build.mjs.
  if (/[\w.+-]+@[\w-]+\.[\w.-]+/.test(text.replace(/<!--email_off-->[\s\S]*?<!--\/email_off-->/g, ''))) {
    fail(`docs/${name} has something like an email address, which Cloudflare would replace`);
  }
  try {
    JSON.parse(text.match(/<script type="application\/ld\+json">([\s\S]*?)<\/script>/)[1]);
  } catch (error) {
    fail(`docs/${name} has no readable structured data: ${error.message}`);
  }
}

const corpus = [
  'README.md',
  'README.en.md',
  'docs/style.css',
  'docs/script.js',
  'docs/score.js',
  'docs/try.js',
  'docs/chapters/llms.md',
  ...sources.map((name) => `docs/${name}`),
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
const englishHtml = read('docs/en/index.html');

// A stale card can outlive a corrected headline in social caches. Require the
// content hash and the actual dimensions on every page in the same language.
for (const [language, name] of [['zh-Hant', 'aixlarity-card.png'], ['en', 'aixlarity-card-en.png']]) {
  const bytes = fs.readFileSync(path.join(docsDir, 'assets', name));
  if (bytes.length < 24 || bytes.toString('hex', 0, 8) !== '89504e470d0a1a0a' ||
      bytes.readUInt32BE(16) !== 1200 || bytes.readUInt32BE(20) !== 630) fail(`${name}: expected a 1200 × 630 PNG`);
  const url = `${SITE}/assets/${name}?v=${createHash('sha256').update(bytes).digest('hex').slice(0, 12)}`;
  for (const { address } of pages.filter(page => page.language === language)) {
    const html = read(`docs${address}index.html`);
    for (const tag of ['og:image', 'twitter:image']) {
      if (!html.includes(`"${tag}" content="${url}"`) ||
          !html.includes(`"${tag}:alt" content="Aixlarity`)) fail(`${address}: missing or stale ${tag} preview`);
    }
  }
}
const learnHtml = read('docs/chapters/learn.html');
const styleCss = read('docs/style.css');
const scriptJs = read('docs/script.js');
const scoreJs = read('docs/score.js');
const robotsTxt = read('docs/robots.txt');
const sitemapXml = read('docs/sitemap.xml');
const readmeZh = read('README.md');
const readmeEn = read('README.en.md');
const releaseWorkflow = read('.github/workflows/app-release.yml');
const macBuild = read('packaging/macos/build.sh');
const uiServer = read('crates/aixlarity-cli/src/ui.rs');
const webVersionHtml = read('docs/chapters/web-version.html');
const devContainer = read('packaging/codespaces/devcontainer.json').trim();

// People copy the file and the line from the page, so the page must show what we test.
const shownText = webVersionHtml.replace(/&lt;/g, '<').replace(/&gt;/g, '>').replace(/&quot;/g, '"').replace(/&amp;/g, '&');
const installLine = devContainer.match(/"onCreateCommand": "([^"]+)"/)?.[1];

for (const [name, source] of [['script.js', scriptJs], ['score.js', scoreJs], ['try.js', read('docs/try.js')]]) {
  try {
    new Function(source);
  } catch (error) {
    fail(`docs/${name} has a syntax error: ${error.message}`);
  }
}

const app = JSON.parse(indexHtml.match(/<script type="application\/ld\+json">([\s\S]*?)<\/script>/)[1])['@graph'].find((part) => part['@type'] === 'SoftwareApplication');
const faqs = pages.filter(({ id }) => id === 'faq').map(({ address }) => read(`docs${address}index.html`));

// The UI stores English message keys and the Taiwan wording side by side.
// Checking both rendered guides also catches a button that changed in just
// one language. The import guide uses a concrete example on line 3.
function verifyControls(file, controls, language, source = read(file)) {
  for (const key of controls) {
    const label = language === 'en' ? key : desktopLabels[key];
    if (!Object.hasOwn(desktopLabels, key) || !label) {
      fail(`Missing desktop label for "${key}" in ui/zh.js`);
      continue;
    }
    const name = label.split(' · {')[0];
    if (!source.includes(name)) fail(`${file} should call "${key}" by its desktop label "${name}"`);
  }
}

const resultControls = [
  'Preview integrated work · {}', 'Refresh the result', 'Review new changes', 'New changes', 'All changes',
];
const guideControls = [
  ...resultControls, 'Partial preview',
  'Key source', 'Key label (optional)', 'How was this estimated?', 'Reading expired',
  'Checks for this file', 'Edited again', 'Missing evidence',
  'Other goals', 'Across recent projects', 'Goal activity', 'Ready to review', 'Dispatch preview',
  'Reason', 'Sort by', 'Most tickets held up', 'Longest wait', 'Permission needed',
  'Handoff blocked', 'Review needs your attention',
  'Overlapping files', 'Catch up', 'Show newer activity', 'Mark as read', 'Team', 'Latest activity', 'Longest gap', 'No update for over 3 min',
  'Wait overview', 'Show waiting tickets', 'Show path', 'Paste tickets as JSON', 'Show the plan',
  'Impact', 'Trace wait', 'Open ticket', 'Show path · {} tickets', 'Try the demo', 'Open the demo',
  'Light', 'Dark', 'System theme', 'Goal mode', 'Adjust allocation', 'Apply limits', 'Add tests',
  'Next batch preview', 'Keep my edits and compare', 'Load current limits', 'Refresh preview',
  'Resolve TODOs', 'Write docs', 'Who does it', 'At most US$', 'Review model', 'Plan it',
  'Put into my project', 'Take it out again', 'Check again', 'Give agents only some folders',
  'Copy pairing command', 'Share in a browser', 'Full control link', 'Read-only link',
  'Revoke all read-only links', 'A message when I am needed', 'Use an API key',
];
const supervisionControls = [
  'Mutual supervision', 'Simulate an incident', 'Model checks', 'Project audit', 'Scan locally',
  'Open report', 'Download report', 'Mutual supervision across providers', 'Inspect risks and decide',
  'Allow this revision only', 'Run model check', 'Send for independent review', 'Refresh records',
  'Working tree and index', 'Two Git revisions', 'Pasted patch', 'Pasted instructions', 'Run simulation',
];
const tryControls = [
  ...resultControls,
  'Wait overview', 'Paste tickets as JSON', 'Show the plan', 'Try again', 'Make it one', 'I trust this project',
  'What should be done?', 'Plan it',
];
for (const [language, prefix] of [['zh-TW', ''], ['en', 'en/']]) {
  const guide = `docs/chapters/${prefix}many-agents.html`;
  verifyControls(guide, guideControls, language);
  verifyControls(`docs/chapters/${prefix}supervision.html`, supervisionControls, language);
  const select = language === 'en' ? 'Select line {}' : desktopLabels['Select line {}'];
  const example = select?.replace(language === 'en' ? '{}' : '{0}', '3');
  const section = read(guide).split('<h3 id="import">')[1]?.split('<h3')[0];
  if (!example || !section?.includes(example)) fail(`${guide} should demonstrate "${example}" in the import section`);
  const exercise = `${prefix}try/index.html`;
  verifyControls('docs/' + exercise, tryControls, language, built.get(exercise));
}
verifyControls('exercises/01-many-agents/README.md', [
  'Open the demo', 'I trust this project', 'Put into my project', 'Take it out again',
  'Try the demo', 'Team', 'Wait overview', 'Show waiting tickets', 'Show path', 'Timeline',
  'No, do this instead…', 'Try again', 'Hold', 'Tell agents', 'Plan work', 'Pause', 'Resume', 'Look at the result',
], 'zh-TW');
const recipeGuide = read('exercises/01-many-agents/README.md');
const recipeNames = JSON.parse(read('crates/aixlarity-cli/ui/demo-zh.json'));
for (const ticket of ['Back up the database every night', 'Show the best match first', 'Measure 100 visitors at once']) {
  const title = recipeNames[ticket];
  if (!title || !recipeGuide.includes('| ' + title + ' |')) fail('The recipe exercise needs the desktop title for ' + ticket);
}

if (!matchesReport(read('docs/research/user-scenarios.md'))) {
  fail('The scenario report no longer matches the needs, role scores or totals. Run node experiments/scenarios/count.mjs --open.');
}

// A retry, duplicate or partial batch cannot support a full matrix on the site.
// These entries test the UI. They are never read by the participant survey.
const scenarios = JSON.parse(read('experiments/desktop/collaboration-500-recap.json'));
const products = new Set(scenarios.map(row => row.product));
const pairs = new Set(scenarios.map(row => JSON.stringify([row.product, row.case])));
// A screenshot name or control byte is no substitute for its description.
const expanded = built.get('llms-full.txt');
const imageDescriptions = pages.flatMap(({ source }) =>
  [...read(`docs/${source}`).matchAll(/<img\b[^>]*\s+alt="([^"]+)"/gi)]
    .map(([, text]) => text.replaceAll('&quot;', '"').replaceAll('&#39;', "'")
      .replaceAll('&lt;', '<').replaceAll('&gt;', '>').replaceAll('&nbsp;', ' ').replaceAll('&amp;', '&')));

const homepageChecks = [
  ['the plain text has no control markers or empty headings', ['llms.txt', 'llms-full.txt'].every(name =>
    !/[\x00-\x08\x0b\x0c\x0e-\x1f]|^#{1,6}[ \t]*$/m.test(built.get(name)))],
  ['the plain text preserves image descriptions inside linked figures', imageDescriptions.length > 0
    && imageDescriptions.every(text => expanded.includes(`(${text})`))],
  ['the quota examples keep costs and agent counts in separate columns in both languages',
    count(expanded, /^\| (Claude|Codex|Antigravity) \| US\$[0-9]+ \| [0-9]+ \|$/gm) === 6],
  ['the Codespace installation command survives the list in the plain text',
    expanded.includes('```\n' + installLine + ' && aixlarity ui\n```')],
  ['both browser exercises link from the homepage, block connections and offer the same six goals with scripts off',
    [['', indexHtml], ['en/', englishHtml]].every(([prefix, front]) => {
      const html = built.get(prefix + 'try/index.html');
      const data = practiceData(html);
      const fallback = html.match(/<noscript>([\s\S]*?)<\/noscript>/)[1];
      return front.includes('href="/' + prefix + 'try/"') && html.includes("connect-src 'none'")
        && html.includes('data-draft') && data.cases.length === 6
        && data.batches.length === 4 && html.includes('id="allocation"')
        && front.includes('href="/' + prefix + 'try/#allocation"')
        && front.includes('href="/' + prefix + 'try/#catch-up"') && html.includes('id="catch-up"')
        && html.includes('class="report-lab"') && html.includes('href="/' + prefix + 'many-agents/#team-report"')
        && data.cases.every(c => Object.keys(c.reports).length === 8 &&
          c.reports[''].order.join() === 'source' && c.reports[''].reran.length === 0 &&
          ['allow', 'deny'].every(choice =>
            c.reports['retry,' + choice].reran.join() === 'permission' &&
            c.reports[choice + ',retry'].reran.join() === 'permission,check'))
        && data.cases.filter(c => c.recap).length === 3
        && data.cases.every(c => !c.recap || c.steps[c.recap.at])
        && data.cases.every(({ id, goal, url, steps }) => url === '/' + prefix + 'try/goals/' + id + '.json'
          && fallback.includes('href="' + url + '"') && Object.keys(steps).length === 8
          && built.get(url.slice(1)) === JSON.stringify(goal, null, 2) + '\n');
    })],
  ['the desktop evidence covers 25 products and 20 distinct tasks per product',
    products.size === 25 && scenarios.length === 500 && pairs.size === 500
    && scenarios.every(row => Number.isInteger(row.case) && row.case >= 0 && row.case < 20
      && row.team_view === true && row.passed === true
      && row.recap === (row.case < 12 ? 'draft' : row.case === 15 ? 'recovered' : row.case === 16 ? 'blocked' : 'integrated'))],
  ['feedback is optional and separate from the automated results',
    [indexHtml, englishHtml].every(html => html.includes('collaboration-500') && html.includes('/feedback/index.html?lang='))
    && built.get('feedback/index.html').includes('connect-src https://feedback.aixlarity.com;')
    && built.get('feedback/index.html').includes('/feedback/online.js?v=')
    && read('experiments/feedback/index.html').includes("connect-src 'none'")
    && !read('experiments/feedback/index.html').includes('src="./online.js"')],
  ['both study invitations link to private preview and explain withdrawal',
    [['', 'zh-TW', indexHtml], ['en/', 'en', englishHtml]].every(([prefix, lang, front]) => {
      const page = built.get(prefix + 'participate/index.html');
      return front.includes('href="/' + prefix + 'participate/"')
        && page.includes('id="invite"') && page.includes(SITE + '/' + prefix + 'participate/')
        && page.includes('href="/feedback/index.html?lang=' + lang + '#withdraw"')
        && ['Muse Code', 'Grok Build', '500', '90'].every(text => page.includes(text));
    })],
  ['the two worksheets work from disk and cannot submit observations',
    [['', 'zh-TW'], ['en/', 'en']].every(([prefix, lang]) => {
      const file = 'feedback/worksheet-' + lang + '.html';
      const sheet = built.get(file);
      return built.get(prefix + 'participate/index.html').includes('href="/' + file + '" download')
        && sheet.includes('<html lang="' + lang + '">') && sheet.includes("default-src 'none'")
        && sheet.includes("form-action 'none'") && sheet.includes('@media print')
        && !/(<script|<form|\s(?:href|src|action|onclick)=|url\()/i.test(
          sheet.replace(/<script type="application\/ld\+json">[^<]+<\/script>/, ''))
        && ['A', 'B'].every(id => ['progress', 'action', 'result', 'score'].every(field =>
          sheet.includes('name="' + id + '-' + field + '"')));
    })],
  ['each printable invitation links to the matching study and practice pages',
    [['', 'zh-TW'], ['en/', 'en']].every(([prefix, lang]) => {
      const asset = '/assets/aixlarity-invite-' + lang + '.pdf';
      const file = path.join(docsDir, asset);
      if (!fs.existsSync(file)) return false;
      // The flyers use plain URI annotations. Catch swapped languages in CI
      // without adding a PDF renderer to the offline documentation build.
      const pdf = fs.readFileSync(file);
      return built.get(prefix + 'participate/index.html').includes('href="' + asset + '" download')
        && pdf.subarray(0, 5).toString() === '%PDF-'
        && ['participate/', 'try/'].every(page => pdf.includes('/URI (' + SITE + '/' + prefix + page + ')'));
    })],
  ['the mobile guides suggest the latest feedback build for each platform in their own language',
    [['', 'zh-TW'], ['en/', 'en']].every(([prefix, lang]) => ['ios', 'android'].every(surface => {
      const [[latest]] = feedback.builds(surface);
      return built.get(prefix + 'many-agents/index.html').includes(
        `href="/feedback/index.html?lang=${lang}#surface=${surface}&amp;build=${latest}"`);
    }))],
  ['Android invitations keep group membership, Play opt-in and installation separate',
    [['', 'zh-TW'], ['en/', 'en']].every(([prefix, lang]) => {
      const page = built.get(prefix + 'android/index.html');
      const [[latest]] = feedback.builds('android');
      const group = 'https://groups.google.com/g/aixlarity-android-test/about?hl=' + lang;
      const join = 'https://play.google.com/apps/testing/ai.aixlarity.mobile';
      const store = 'https://play.google.com/store/apps/details?id=ai.aixlarity.mobile';
      const qr = '/assets/android-test-' + lang + '.png';
      const pdf = '/assets/android-test-' + lang + '.pdf';
      const guide = read('mobile/store/closed-test.md');
      return ['', 'many-agents/', 'participate/'].every(section =>
        built.get(prefix + section + 'index.html').includes('href="/' + prefix + 'android/"'))
        && page.includes('href="' + qr + '" download') && page.includes('src="' + qr + '"')
        && page.includes('href="' + pdf + '" download')
        && fs.existsSync(path.join(docsDir, pdf))
        && page.includes(SITE + '/' + prefix + 'android/</code>')
        && page.includes(`href="/feedback/index.html?lang=${lang}#surface=android&amp;build=${latest}"`)
        && [group, join, store].every(action => guide.includes(action) && page.includes('href="' + action + '"'))
        && page.indexOf(group) < page.indexOf(join) && page.indexOf(join) < page.indexOf(store);
    })],
  ['docs/assets/aixlarity-icon.ai source exists', fs.existsSync(path.join(docsDir, 'assets', 'aixlarity-icon.ai'))],
  ['docs/assets/aixlarity-icon.png exists', fs.existsSync(path.join(docsDir, 'assets', 'aixlarity-icon.png'))],
  ['docs/favicon.ico exists for root browser favicon requests', fs.existsSync(path.join(docsDir, 'favicon.ico'))],
  ['docs/apple-touch-icon.png exists for mobile home screen icons', fs.existsSync(path.join(docsDir, 'apple-touch-icon.png'))],
  ['docs/site.webmanifest exists for installable site icons', fs.existsSync(path.join(docsDir, 'site.webmanifest'))],
  ['docs manifest icons exist', fs.existsSync(path.join(docsDir, 'assets', 'aixlarity-icon-192.png')) && fs.existsSync(path.join(docsDir, 'assets', 'aixlarity-icon-512.png'))],
  ['index uses Aixlarity icon asset', indexHtml.includes('assets/aixlarity-icon.png')],
  ['index exposes root favicon, apple touch icon, and web manifest', indexHtml.includes('href="/favicon.ico"') && indexHtml.includes('href="/apple-touch-icon.png"') && indexHtml.includes('href="/site.webmanifest"')],
  ['index exposes canonical, robots, Open Graph, and Twitter metadata', indexHtml.includes('rel="canonical" href="https://aixlarity.com/"') && indexHtml.includes('name="robots" content="index,follow,max-image-preview:large"') && indexHtml.includes('property="og:title"') && indexHtml.includes('name="twitter:card"')],
  // The app has multiple installers. Keep the platform choice on the product page.
  ['the manifest and structured data agree on the name and show platform-specific downloads on the page', app?.name === 'Aixlarity' && JSON.parse(read('docs/site.webmanifest')).name === app.name && app.offers.price === '0' && Boolean(app.license) && !app.downloadUrl && !app.aggregateRating],
  ['the questions are in the structured data as they are on the page', faqs.length === manifest.languages.length && faqs.every((html) => html.includes('"FAQPage"') && count(html, /"@type": "Question"/g) === count(html, /<h3 id="[^"]+">[^<]*[?？]</g))],
  ['every page names its twin in the other language', pages.every(({ id, address }) => pages.filter((page) => page.id === id).length === 1 || count(built.get(`${address.slice(1)}index.html`), /rel="alternate" hreflang/g) === 3)],
  ['assistants find a summary and the whole text', built.get('llms.txt').startsWith('# Aixlarity\n\n> ') && pages.every(({ address }) => built.get('llms.txt').includes(`](${SITE}${address})`) && built.get('llms-full.txt').includes(`Source: ${SITE}${address}\n`))],
  ['docs exposes robots.txt and sitemap.xml for crawlers', robotsTxt.includes('Sitemap: https://aixlarity.com/sitemap.xml') && !/^Disallow: \/$/m.test(robotsTxt) && pages.every(({ address }) => sitemapXml.includes(`<loc>${SITE}${address}</loc>`))],
  ['links from before every page had its address still work', chinese.every(({ id }) => id === 'home' || indexHtml.match(/\/\^\(([^)]+)\)\$\//)?.[1].split('|').includes(id))],
  ['the product page needs no script', [indexHtml, englishHtml].every((html) => html.includes('<code class="language-bash">curl -fsSL https://aixlarity.com/install.sh | sh') && html.includes('<noscript>'))],
  ['everybody is told the same lines to install it', [readmeZh, readmeEn, ...pages.filter(({ id }) => id === 'home' || id === 'many-agents').map(({ address }) => read(`docs${address}index.html`))].every((text) => text.includes('curl -fsSL https://aixlarity.com/install.sh | sh') && text.includes('irm https://aixlarity.com/install.ps1 | iex'))],
  ['both homepages and READMEs link to the two Mac installers', [indexHtml, englishHtml, readmeZh, readmeEn].every(text =>
    ['arm64', 'x64'].every(arch => text.includes(`https://github.com/voidful/Aixlarity/releases/latest/download/Aixlarity-app-mac-${arch}.dmg`)))],
  ['the screenshot controls point to all ten app views in both languages', [indexHtml, englishHtml].every(html =>
    ['trace', 'report', 'overview', 'dispatch', 'coordination', 'recap', 'goal', 'timeline', 'list', 'team'].every(view => html.includes(`aria-controls="shot-${view}"`) && html.includes(`id="shot-${view}"`)))],
  ['the installer finds the files that a release has', ['aixlarity-cli-', 'Aixlarity-app-mac-', 'SHASUMS256.txt'].every((name) => read('docs/install.sh').includes(name) && releaseWorkflow.concat(macBuild).includes(name))],
  ['the course overview links to every chapter about the harness and about tools', chinese.filter(({ icon }) => /^[HT]\d/.test(icon)).every(({ address }) => learnHtml.includes(`href="${address}"`))],
  ['home links to the guide and to the web version', homeHtml.includes('href="/many-agents/"') && homeHtml.includes('href="/web-version/"')],
  ['web version page shows the dev container file that we ship', shownText.includes(devContainer)],
  ['web version page shows the install line that we ship', Boolean(installLine) && shownText.includes(`${installLine} && aixlarity ui`) && fs.existsSync(path.join(rootDir, 'packaging', 'codespaces', 'install.sh'))],
  ['pictures have a size before they are loaded', pages.every(({ source }) => [...read(`docs/${source}`).matchAll(/<img [^>]*>/g)].every(([tag]) => /width="\d+" height="\d+"/.test(tag)))],
  // Somebody who asked for less motion, or looks elsewhere, must not get it.
  ['the moving timeline can stop', scoreJs.includes('prefers-reduced-motion') && scoreJs.includes('IntersectionObserver') && homeHtml.includes('data-pause')],
  // Text that has to finish an animation first stays unreadable on a busy computer.
  ['nothing hides the text until an animation or a script is done', !/@keyframes|opacity: 0;\s*transform|filter: blur/.test(styleCss) && !/fade-in|is-visible/.test(scriptJs)],
  ['the release tests both architectures on macOS and Linux and the Windows installer in WSL',
    ['macos-15-intel', 'macos-15', 'ubuntu-24.04-arm', 'ubuntu-24.04', 'installed-windows:', 'wsl.exe', 'install.ps1'].every(text => releaseWorkflow.includes(text))],
  ['desktop and CLI installers publish the same checksums',
    ['packaging/linux/build.sh', 'packaging/macos/build.sh', 'packaging/try-install.sh', 'sha256sum -- * > SHASUMS256.txt'].every(text => releaseWorkflow.includes(text))],
  ['the Mac bundle has its own icon, an embedded helper, a verified signature and a disk image',
    fs.existsSync(path.join(rootDir, 'packaging/macos/Aixlarity.icns')) &&
    ['$here/Aixlarity.icns', 'Contents/Helpers/aixlarity', 'codesign --verify --strict', 'hdiutil create'].every(text => macBuild.includes(text))],
  ['both guides describe the handoff guard and instruction tracking, and the app embeds those views',
    [['supervision', 'handoff', 'oversight'], ['many-agents', 'deliveries', 'deliveries']].every(([page, section, script]) =>
      ['', 'en/'].every(lang => read('docs/' + lang + page + '/index.html').includes('id="' + section + '"')) &&
      uiServer.includes('"/' + script + '.js"') && fs.existsSync(path.join(rootDir, 'crates/aixlarity-cli/ui/' + script + '.js')))],
  ['both READMEs use the product icon and show the screen for many agents', [[readmeZh, 'zh-'], [readmeEn, '']].every(([text, tongue]) => text.includes('docs/assets/aixlarity-icon.png') && text.includes(`docs/assets/aixlarity-ui-${tongue}timeline.webp`))],
  ['README links the public product domain', readmeZh.includes('https://aixlarity.com') && readmeEn.includes('https://aixlarity.com')],
  ['the product page has no sidebar', !indexHtml.includes('class="sidebar"')],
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
    `${pages.length} pages fit their sources in docs/chapters, and each has its own address, title, and description`,
    'both browser exercises use the verified goals, recorded decisions and desktop button names',
    'chapter HTML container tags are balanced',
    'legacy project naming and broken text fragments are absent',
    'every link from a page or README to a page, an exercise, a source file, or a picture leads somewhere',
    'guide and web version are linked, and the web version page shows the files that we ship',
    'macOS and Linux packages, Windows via WSL, checksums, and built-in collaboration views',
    'both READMEs show the icon, the screen, and the domain',
    'metadata, structured data, robots.txt, sitemap.xml, and llms.txt fit the pages',
  ],
}, null, 2));
