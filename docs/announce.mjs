// Tells search engines that pages of the website have changed, once they are online.
// IndexNow passes it on to Bing, Yandex, Naver, Seznam, and others, and needs no
// account: the key is a file on the website, so whoever has it may speak for the site.
// Google does not take part and finds the pages through sitemap.xml.
//
//   node docs/announce.mjs            after a change of docs/ is on main

import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const docs = path.dirname(fileURLToPath(import.meta.url));
const site = `https://${fs.readFileSync(path.join(docs, 'CNAME'), 'utf8').trim()}`;
const key = fs.readdirSync(docs).find(name => /^[0-9a-f]{32}\.txt$/.test(name)).slice(0, -4);
const sitemap = fs.readFileSync(path.join(docs, 'sitemap.xml'), 'utf8');

const online = async name => {
	const response = await fetch(`${site}/${name}?at=${Date.now()}`).catch(() => undefined);
	return response?.ok ? response.text() : undefined;
};
for (let tries = 0; await online('sitemap.xml') !== sitemap || await online(`${key}.txt`) !== key; tries++) {
	if (tries === 40) {
		throw new Error(`${site} does not have these pages yet`);
	}
	await new Promise(done => setTimeout(done, 15_000));
}

const urlList = [...sitemap.matchAll(/<loc>([^<]+)<\/loc>/g)].map(([, address]) => address);
const response = await fetch('https://api.indexnow.org/indexnow', {
	method: 'POST',
	headers: { 'content-type': 'application/json; charset=utf-8' },
	body: JSON.stringify({ host: new URL(site).host, key, keyLocation: `${site}/${key}.txt`, urlList }),
});
console.log(`${urlList.length} pages: ${response.status} ${await response.text()}`);
if (!response.ok) {
	process.exitCode = 1;
}
