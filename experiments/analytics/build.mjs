// A standalone local file can be opened without a server, OAuth or build tools.
import { readFileSync } from 'node:fs';
import { pages } from '../../docs/build.mjs';

const read = file => readFileSync(new URL(file, import.meta.url), 'utf8');
const pageLabels = Object.fromEntries(pages.filter(p => p.language === 'zh-Hant').map(p => [p.id, p.label]));
const script = [
    read('../../docs/usage.mjs'),
    read('report.mjs').replace("import { signal } from '../../docs/usage.mjs';", ''),
    'const pageLabels = ' + JSON.stringify(pageLabels) + ';',
    read('dashboard.mjs'),
].join('\n');
if (/<\/script/i.test(script) || /^import /m.test(script)) throw Error('Unexpected script dependency');
process.stdout.write(read('dashboard.html').replace('/* offline */', () => script));
