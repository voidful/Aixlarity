#!/usr/bin/env node
/*
 * Writes the website: one whole page for every file in chapters/, plus what search
 * engines and AI assistants read first (sitemap.xml, llms.txt, llms-full.txt).
 *
 *     node docs/build.mjs        after every change in chapters/
 *
 * Every page used to be fetched by a script and had only a `#name`. Who reads without
 * running scripts, as most crawlers of AI assistants do, saw the front page and nothing
 * else. Now the text is in the page, and each page has an address of its own.
 *
 * The results are part of the repository, because GitHub Pages serves this folder as it
 * is. validate.mjs fails when they do not fit their sources.
 */

import { createHash } from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { worksheet } from '../experiments/feedback/worksheet.mjs';
import { scenarios } from '../experiments/try/scenarios.mjs';
import { practice } from './practice.mjs';
import { pains, needs } from './usage.mjs';

const docs = path.dirname(fileURLToPath(import.meta.url));
const chapters = path.join(docs, 'chapters');
const recording = name => JSON.parse(fs.readFileSync(path.join(docs, '../experiments/try', name), 'utf8'));
const exercises = practice(scenarios, recording('runs.json'), recording('quotas.json'));
const DATES = path.join(chapters, 'dates.json');
export const SITE = 'https://aixlarity.com';
// The public stream ID is the only Google setting shipped to a browser.
const MEASUREMENT = '';
const REPOSITORY = 'https://github.com/voidful/Aixlarity';
const LICENSE = 'https://www.apache.org/licenses/LICENSE-2.0';

/** What the frame says. Everything else is in chapters/. */
const WORDS = {
	'zh-Hant': {
		locale: 'zh_TW', skip: '跳到主要內容', menu: '章節選單', home: 'Aixlarity 首頁', tabs: '網站分頁',
		find: '找章節或操作（按 /）', findLabel: '找章節或操作', chapters: '章節導覽', here: '本章內容', top: '回到頂端',
		minutes: count => `約 ${count} 分鐘讀完`, updated: date => `更新於 ${date}`, before: '← ', after: '下一頁：',
		other: 'English', card: 'aixlarity-card.png', cardText: 'Aixlarity 多代理協作平台。時間軸顯示 Claude 和 Antigravity 正在工作，Codex 等你核准。',
	},
	en: {
		locale: 'en_US', skip: 'Skip to the text', menu: 'Pages', home: 'Aixlarity, front page', tabs: 'Parts of this site',
		find: 'Find a topic (press /)', findLabel: 'Find a page or topic', chapters: 'Pages', here: 'On this page', top: 'Back to the top',
		minutes: count => `${count} min to read`, updated: date => `Updated ${date}`, before: '← ', after: 'Next: ',
		other: '繁中', card: 'aixlarity-card-en.png', cardText: 'Aixlarity, an open-source multi-agent platform. Claude and Antigravity keep working while Codex waits for approval.',
	},
};

export const manifest = JSON.parse(fs.readFileSync(path.join(chapters, 'manifest.json'), 'utf8'));

/** Every page, in the order of the manifest. */
export const pages = manifest.languages.flatMap(language => language.tabs.flatMap(tab => tab.nav.flatMap(group => group.items.map(item => ({
	...item,
	language: language.id,
	tab: tab.id,
	group: group.title,
	source: `chapters/${language.path}${item.id}.html`,
	address: `/${language.path}${item.id === 'home' ? '' : `${item.id}/`}`,
})))));

const hash = text => createHash('sha256').update(text).digest('hex').slice(0, 12);
const escape = text => text.replaceAll('&', '&amp;').replaceAll('<', '&lt;').replaceAll('>', '&gt;').replaceAll('"', '&quot;');
const unescape = text => text.replaceAll('&lt;', '<').replaceAll('&gt;', '>').replaceAll('&quot;', '"').replaceAll('&#39;', "'").replaceAll('&nbsp;', ' ').replaceAll('&amp;', '&');
const plain = html => unescape(html.replace(/<[^>]+>/g, '')).replace(/\s+/g, ' ').trim();
const file = address => `${address.slice(1)}index.html`;

/** A new name for a new content, so that nobody sees new pages with an old style. */
const versions = Object.fromEntries([
	'style.css', 'script.js', 'score.js', 'try.js', 'try.css', 'usage-site.mjs',
	...Object.values(WORDS).map(({ card }) => `assets/${card}`),
].map(name => [name, hash(fs.readFileSync(path.join(docs, name)))]));
const asset = name => `/${name}?v=${versions[name]}`;
const preview = language => SITE + asset(`assets/${WORDS[language].card}`);

/** The day on which the text of a page last changed. */
function dated(known, today) {
	return Object.fromEntries(pages.map(({ source, address }) => {
		const now = hash(fs.readFileSync(path.join(docs, source)));
		return [address, known[address]?.text === now ? known[address] : { text: now, day: today }];
	}));
}

/** The questions of a page: every `<h3>` that ends with a question mark, and what follows it. */
function questions(body) {
	return [...body.matchAll(/<h3[^>]*>([^<]*[?？])<\/h3>([\s\S]*?)(?=<h[23]|<\/div>\s*$|$)/g)]
		.map(([, question, answer]) => ({ '@type': 'Question', name: plain(question), acceptedAnswer: { '@type': 'Answer', text: plain(answer) } }));
}

const maker = { '@type': 'Person', name: 'voidful', url: 'https://github.com/voidful' };

/** Only what is true and stands on the page. */
function facts(page, body, day) {
	const url = SITE + page.address;
	const front = pages.find(({ id, language }) => id === 'home' && language === page.language);
	const site = { '@type': 'WebSite', '@id': `${SITE}/#site`, name: 'Aixlarity', url: `${SITE}/`, inLanguage: manifest.languages.map(({ id }) => id) };
	if (page.id === 'home') {
		return [site, {
			'@type': 'SoftwareApplication',
			'@id': `${SITE}/#app`,
			name: 'Aixlarity',
			description: page.description,
			url,
			inLanguage: page.language,
			applicationCategory: 'DeveloperApplication',
			operatingSystem: 'macOS, Linux',
			isAccessibleForFree: true,
			offers: { '@type': 'Offer', price: '0', priceCurrency: 'USD' },
			license: LICENSE,
			author: maker,
			sameAs: REPOSITORY,
			image: `${SITE}/assets/aixlarity-icon-512.png`,
			screenshot: [...body.matchAll(/<img src="([^"]+)"/g)].map(([, source]) => SITE + source),
		}, { '@type': 'SoftwareSourceCode', name: 'Aixlarity', codeRepository: REPOSITORY, programmingLanguage: 'Rust', license: LICENSE, targetProduct: { '@id': `${SITE}/#app` } }];
	}
	const asked = page.id === 'faq' ? questions(body) : [];
	return [{
		'@type': asked.length ? 'FAQPage' : 'TechArticle',
		'@id': url,
		url,
		...(asked.length ? { name: page.title, mainEntity: asked } : { headline: page.title, author: maker, image: preview(page.language) }),
		description: page.description,
		inLanguage: page.language,
		dateModified: day,
		isPartOf: site,
	}, {
		'@type': 'BreadcrumbList',
		itemListElement: [[front.label, front.address], [page.label, page.address]]
			.map(([name, address], index) => ({ '@type': 'ListItem', position: index + 1, name, item: SITE + address })),
	}];
}

/** Headings get an address, and links that leave the site say so. */
function finished(html) {
	let count = 0;
	return html
		.replace(/<(h[23])>/g, (_, tag) => `<${tag} id="section-${++count}">`)
		.replace(/<a href="(https?:[^"]+)"/g, '<a class="external-link" href="$1" rel="noreferrer"');
}

function head(page, body, day) {
	const words = WORDS[page.language];
	const title = page.id === 'home' ? page.title : `${page.title} | Aixlarity`;
	const twins = pages.filter(({ id }) => id === (page.id));
	const links = twins.length > 1 ? [
		...twins.map(twin => `<link rel="alternate" hreflang="${twin.language}" href="${SITE}${twin.address}">`),
		`<link rel="alternate" hreflang="x-default" href="${SITE}${twins.find(({ language }) => language === 'en').address}">`,
	] : [];
	const chapter = new RegExp(`^(${pages.filter(({ id, language }) => language === 'zh-Hant' && id !== 'home').map(({ id }) => id).join('|')})$`);
	return `<meta charset="UTF-8">
    <meta name="viewport" content="width=device-width, initial-scale=1.0">
    <title>${escape(title)}</title>
    <meta name="description" content="${escape(page.description)}">
    <meta name="robots" content="index,follow,max-image-preview:large">
    <meta name="theme-color" content="#131924">
    <link rel="canonical" href="${SITE}${page.address}">
    ${links.map(link => `${link}\n    `).join('')}<meta property="og:type" content="${page.id === 'home' ? 'website' : 'article'}">
    <meta property="og:locale" content="${words.locale}">
    <meta property="og:site_name" content="Aixlarity">
    <meta property="og:title" content="${escape(page.title)}">
    <meta property="og:description" content="${escape(page.description)}">
    <meta property="og:url" content="${SITE}${page.address}">
    <meta property="og:image" content="${preview(page.language)}">
    <meta property="og:image:type" content="image/png">
    <meta property="og:image:width" content="1200">
    <meta property="og:image:height" content="630">
    <meta property="og:image:alt" content="${escape(words.cardText)}">
    <meta name="twitter:card" content="summary_large_image">
    <meta name="twitter:image" content="${preview(page.language)}">
    <meta name="twitter:image:alt" content="${escape(words.cardText)}">
    <link rel="icon" href="/favicon.ico" sizes="any">
    <link rel="icon" href="/assets/aixlarity-icon.png" type="image/png">
    <link rel="apple-touch-icon" href="/apple-touch-icon.png">
    <link rel="manifest" href="/site.webmanifest">
    <link rel="stylesheet" href="${asset('style.css')}">${page.id === 'try' ? `
    <meta http-equiv="Content-Security-Policy" content="default-src 'self'; connect-src 'none'; object-src 'none'; base-uri 'none'; form-action 'none'">
    <link rel="stylesheet" href="${asset('try.css')}">` : ''}${page.address === '/' ? `
    <script>
        // Old README links used /#tools. The chapter on human oversight moved
        // to /steering/. Keep in-page links such as #install on the homepage.
        {
            const openChapter = () => {
                const id = location.hash.slice(1);
                const target = id === 'dual-harness' ? 'steering' : id;
                if (${chapter}.test(target)) location.replace('/' + target + '/');
            };
            addEventListener('hashchange', openChapter);
            openChapter();
        }
    </script>` : ''}
    <script type="application/ld+json">
${JSON.stringify({ '@context': 'https://schema.org', '@graph': facts(page, body, day) }, null, 2).replaceAll('<', '\\u003c')}
    </script>`;
}

/** The A and its ring are those of the icon: a line of work goes through a check. */
const WORDMARK = `<svg class="drawings" width="0" height="0" aria-hidden="true" focusable="false">
        <symbol id="wordmark" viewBox="0 -338 1664 426">
            <g fill="currentColor">
                <path d="M0 0 153-335H206L360 0H310L180-278 48 0Z"/>
                <path d="M69-54 86-89H122V-54ZM291-54 274-89H238V-54Z"/>
                <path d="M400-240H446V0H400ZM534-240H476L618 0H676ZM676-240H618L476 0H534ZM706-335H752V0H706ZM981-240H1027V0H981ZM1068-240H1114V0H1068ZM1242-240H1288V0H1242ZM1312-240H1440V-198H1312Z"/>
                <path d="M1504-240H1452L1560 14 1585-46ZM1664-240H1612L1476 86H1528Z"/>
                <circle cx="423" cy="-305" r="29"/><circle cx="1265" cy="-305" r="29"/>
            </g>
            <g fill="none" stroke="currentColor" stroke-width="45">
                <circle cx="904" cy="-120" r="100"/>
                <path d="M1091-112A106 106 0 0 1 1197-218H1212M1359-316V-76A53 53 0 0 0 1412-22.500H1440"/>
            </g>
            <circle class="wordmark-ring" cx="180" cy="-67" r="65" fill="none" stroke-width="21"/>
        </symbol>
    </svg>`;

function bar(page) {
	const words = WORDS[page.language];
	const { tabs } = manifest.languages.find(({ id }) => id === page.language);
	const own = pages.filter(({ language }) => language === page.language);
	const others = pages.filter(({ language }) => language !== page.language);
	const twin = others.find(({ id }) => id === page.id) ?? others.find(({ id }) => id === 'home');
	const first = tab => own.find(other => other.tab === tab.id);
	return `<header class="site-bar">
        <button class="menu-btn" id="mobileMenuBtn" aria-label="${words.menu}" aria-controls="sidebar" aria-expanded="false">
            <span></span><span></span><span></span>
        </button>
        <a class="wordmark" href="${own[0].address}" aria-label="${words.home}"><svg aria-hidden="true"><use href="#wordmark"/></svg></a>
        <nav class="tabs" aria-label="${words.tabs}">
            ${tabs.map(tab => `<a href="${first(tab).address}"${tab.id === page.tab ? ' aria-current="page"' : ''}>${tab.label}</a>`).join('\n            ')}
        </nav>
        ${twin ? `<a class="bar-link language" href="${twin.address}" hreflang="${twin.language}" lang="${twin.language}"><svg aria-hidden="true" viewBox="0 0 24 24"><circle cx="12" cy="12" r="10"/><ellipse cx="12" cy="12" rx="4.5" ry="10"/><path d="M2 12h20"/></svg>${words.other}</a>` : ''}
        <a class="bar-link repo-link" href="${REPOSITORY}" rel="noreferrer">GitHub<svg aria-hidden="true" viewBox="0 0 24 24"><path d="M5 19 19 5M6 5h13v13"/></svg></a>
    </header>`;
}

// Index the same headings (and short link labels) a reader sees. Search
// stays local and can reach a closed disclosure from a different chapter.
function sectionIndex(language) {
	const index = {};
	for (const page of pages.filter(page => page.language === language && page.tab !== 'product')) {
		const body = finished(chapterSource(page));
		const jumps = body.match(/<nav class="topic-jumps"[\s\S]*?<\/nav>/)?.[0] ?? '';
		const shortcuts = new Map([...jumps.matchAll(/<a href="#([^"]+)">([^<]+)<\/a>/g)]
			.map(([, id, name]) => [id, plain(name)]));
		index[page.address] = [...body.matchAll(/<h[23] id="([^"]+)">([\s\S]*?)<\/h[23]>/g)]
			.map(([, id, title]) => shortcuts.has(id) ? [id, plain(title), shortcuts.get(id)] : [id, plain(title)]);
	}
	return JSON.stringify(index).replaceAll('<', '\\u003c');
}

function sidebar(page, index) {
	const words = WORDS[page.language];
	const { tabs } = manifest.languages.find(({ id }) => id === page.language);
	const entry = item => {
		const { address } = pages.find(({ id, language }) => id === item.id && language === page.language);
		const open = item.id === page.id;
		return `<a href="${address}" class="nav-item${open ? ' active' : ''}"${open ? ' aria-current="page"' : ''}><span class="nav-icon">${item.icon}</span><span>${item.label}</span></a>`;
	};
	const groups = tabs.filter(({ id }) => id !== 'product').flatMap(tab => tab.nav.map(group => `<div class="nav-group" data-tab="${tab.id}">
                <div class="nav-group-title">${group.title}</div>
                ${group.items.map(entry).join('\n                ')}
            </div>`));
	return `<aside class="sidebar" id="sidebar">
        <div class="sidebar-search">
            <input type="search" id="searchInput" placeholder="${words.find}" aria-label="${words.findLabel}" autocomplete="off" spellcheck="false">
            <svg class="search-icon" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><circle cx="11" cy="11" r="8"/><path d="m21 21-4.35-4.35"/></svg>
        </div>
        <nav class="sidebar-nav" id="sidebarNav" aria-label="${words.chapters}">
            ${groups.join('\n            ')}
        </nav>
        <script type="application/json" id="sectionIndex">${index}</script>
    </aside>`;
}

// Keep the full reference in the static HTML. A chapter marks the start of
// the optional material, so its first steps always work without JavaScript.
function topics(page, body) {
	const [intro, level, rest, extra] = body.split(/<!--topics:(h[23])-->/);
	if (!level) return body;
	if (extra || !rest.endsWith('\n</div>')) throw new Error(`Check the topics marker in ${page.source}`);
	const en = page.language === 'en';
	const label = level === 'h3' ? (en ? 'Questions by topic' : '依主題找答案') : (en ? 'More topics' : '依需求查閱');
	// A third-level heading is part of its topic, except on FAQ pages where
	// each question is a separate summary under a visible category.
	const boundary = level === 'h3' ? /(?=^    <h[23] id=")/m : /(?=^    <h2 id=")/m;
	const sections = rest.replace(/\n<\/div>$/, '').trim().split(boundary);
	const rows = sections.map(part => {
		const section = part.trim();
		if (level === 'h3' && section.startsWith('<h2 ')) return section;
		const end = section.indexOf('\n');
		if (end < 0 || !section.startsWith(`<${level} id="`) || !section.slice(0, end).endsWith(`</${level}>`)) {
			throw new Error(`Each topic needs a heading followed by its content in ${page.source}`);
		}
		return `<details class="reading-topic">
        <summary>${section.slice(0, end)}</summary>
        <div class="topic-body">
${section.slice(end + 1)}
        </div>
    </details>`;
	});
	return `${intro}<div class="topic-list">
    <div class="topic-tools"><strong>${label}</strong><button type="button" data-expand-topics hidden>${en ? 'Expand all' : '全部展開'}</button></div>
    ${rows.join('\n    ')}
    </div>
</div>`;
}

function rail(page, body, day) {
	const words = WORDS[page.language];
	const reference = body.includes('<!--topics:');
	const headings = [...body.matchAll(/<(h[23]) id="([^"]+)">([\s\S]*?)<\/h[23]>/g)]
		.filter(([, level]) => !reference || level === 'h2');
	const text = plain(body);
	const signs = (text.match(/[\u3400-\u9fff]/g) ?? []).length;
	const spoken = text.replace(/[\u3400-\u9fff]/g, ' ').split(/\s+/).length;
	return `<aside class="chapter-rail" aria-label="${words.here}">
        <div class="rail-label">${words.here}</div>
        <nav class="chapter-toc" id="chapterToc">
            ${headings.map(([, level, id, title]) => `<a class="toc-item toc-${level}" href="#${id}">${plain(title)}</a>`).join('\n            ')}
        </nav>
        <p class="rail-meta">${reference ? '' : words.minutes(Math.max(1, Math.round(signs / 500 + spoken / 230))) + '<br>'}${words.updated(`<time datetime="${day}">${day}</time>`)}</p>
    </aside>`;
}

/** To the page before and after, of the whole tab. */
function steps(page) {
	const words = WORDS[page.language];
	const tab = pages.filter(({ language, tab }) => language === page.language && tab === page.tab);
	const at = tab.indexOf(page);
	const [before, after] = [tab[at - 1], tab[at + 1]];
	const step = (other, sign, rel, look) => other ? `<a class="btn ${look}" rel="${rel}" href="${other.address}">${sign}${other.label}${rel === 'next' ? ' →' : ''}</a>` : '<span></span>';
	return `<nav class="chapter-nav">
            ${step(before, words.before, 'prev', 'btn-outline')}
            ${step(after, words.after, 'next', 'btn-primary')}
        </nav>`;
}

function usagePanel(page) {
	const en = page.language === 'en';
	const say = (zh, english) => en ? english : zh;
	const question = (attr, title, choices) => `<label>${title}
                <select required data-${attr}>
                    <option value="">${say('請選擇一項', 'Choose one')}</option>
                    ${Object.entries(choices).map(([id, names]) => `<option value="${id}">${escape(say(...names))}</option>`).join('\n                    ')}
                </select>
            </label>`;
	return `<section id="site-usage" class="usage-panel${page.id === 'home' ? ' wrap' : ''}" data-usage="${MEASUREMENT}" aria-label="${say('網站使用分析', 'Site analytics')}" hidden>
        <div class="usage-line">
            <div class="usage-copy">
                <p data-prompt>${say('<strong>願意分享網站使用情形嗎？</strong> 同意後，Google Analytics 會統計你瀏覽的頁面、操作和卡住的步驟。你也可以回答兩個問題，告訴我們想改善的地方。', '<strong>Share how you use this site?</strong> With your permission, Google Analytics measures page views, actions and obstacles. You can also answer two optional questions about what to improve.')}</p>
                <span role="status" tabindex="-1" data-status></span>
                <a href="${en ? '/en' : ''}/faq/#analytics">${say('資料如何使用', 'How we use this data')}</a>
            </div>
            <div class="usage-actions">
                <button type="button" data-open hidden>${say('分享遇到的問題或需求', 'Share a problem or request')}</button>
                <button type="button" data-decline>${say('不同意', 'Decline')}</button>
                <button type="button" data-allow>${say('同意', 'Allow')}</button>
            </div>
        </div>
        <form data-questions hidden autocomplete="off">
            ${question('pain', say('哪一步讓你卡住？', 'Where did you get stuck?'), pains)}
            ${question('need', say('最希望我們先改善什麼？', 'What should we improve first?'), needs)}
            <p>${say('按「確認送出」才會把兩項選擇交給 Google Analytics 統計。送出後無法單獨撤回。', 'Only Confirm and send shares both choices with Google Analytics. Individual answers cannot be withdrawn.')}</p>
            <div class="usage-actions">
                <button type="button" data-cancel>${say('取消', 'Cancel')}</button>
                <button type="submit">${say('確認送出', 'Confirm and send')}</button>
            </div>
        </form>
    </section>`;
}

function chapterSource(page) {
	const source = fs.readFileSync(path.join(docs, page.source), 'utf8');
	if (page.id !== 'faq' || MEASUREMENT) return source;
	// Do not send readers to a consent panel that is absent before launch.
	const off = page.language === 'en'
		? 'Google Analytics is not active on this site. No analytics events are sent.'
		: '官網尚未啟用 Google Analytics，目前不會傳送分析事件。';
	return source.replace(/<!--analytics-on-->[\s\S]*?<!--\/analytics-on-->/, `<p>${off}</p>`);
}

function whole(page, day, index) {
	const words = WORDS[page.language];
	const body = finished(chapterSource(page).trim())
		.replace('<!--goals-->', () => exercises.fallback(page.language));
	const product = page.tab === 'product';
	const isPractice = page.id === 'try';
	// Keep the choice away from the study invitation and the Play enrollment
	// steps. Agreeing to analytics never constitutes consent to either program.
	let content = topics(page, body);
	if (!isPractice) {
		const panel = usagePanel(page);
		if (product) content = body.replace('<!--usage-->', () => panel);
		else content += '\n\n' + panel;
	}
	return `<!DOCTYPE html>
<!-- Made by docs/build.mjs from docs/${page.source}. Change that file, not this one. -->
<html lang="${page.language}">
<head>
    ${head(page, body, day)}
</head>
<body data-tab="${page.tab}">
    <a class="skip-link" href="#mainContent">${words.skip}</a>
    ${WORDMARK}
    ${bar(page)}
    ${product ? '' : `${sidebar(page, index)}
    ${rail(page, body, day)}
    `}<main class="main-content" id="mainContent" tabindex="-1">
        <${product ? 'div' : 'article'} class="chapter${product ? ' home' : ''}">
${isLikeAnEmail.test(content) ? `<!--email_off-->\n${content}\n<!--/email_off-->` : content}
${product ? '' : `        ${steps(page)}\n`}        </${product ? 'div' : 'article'}>
    </main>
    ${isPractice ? exercises.markup(page.language) + '\n    ' : ''}${product ? `<script defer src="${asset(isPractice ? 'try.js' : 'score.js')}"></script>` : `<button class="back-to-top" id="backToTop" aria-label="${words.top}">↑</button>`}
    <script defer src="${asset('script.js')}"></script>${isPractice ? '' : `
    <script type="module" src="${asset('usage-site.mjs')}"></script>`}
</body>
</html>
`;
}

/**
 * Cloudflare, which delivers the site, hides what it takes for an email address. It did
 * that to `postgres://app@127.0.0.1` in an example, which nobody could copy any more.
 */
const isLikeAnEmail = /[\w.+-]+@[\w-]+\.[\w.-]+/;

/** Enough Markdown for the few kinds of blocks that the chapters use. */
function markdown(html) {
	const line = text => unescape(text
		.replace(/<br\s*\/?>/g, ' ')
		.replace(/<a [^>]*?href="([^"]+)"[^>]*>([\s\S]*?)<\/a>/g, (_, to, name) => `[${plain(name)}](${to.startsWith('/') ? SITE + to : to})`)
		.replace(/<(strong|b)>([\s\S]*?)<\/\1>/g, '**$2**')
		.replace(/<(code|kbd)[^>]*>([\s\S]*?)<\/\1>/g, '`$2`')
		.replace(/<[^>]+>/g, '')).replace(/\s+/g, ' ').trim();
	const kept = [];
	// A list item or caption may wrap content already set aside. Resolve
	// earlier blocks before storing the parent so a single final pass is
	// enough, even for nested markup. No marker may reach llms-full.txt.
	const restore = part => part.replace(/\u0000(\d+)\u0000/g, (_, index) => kept[index]);
	const keep = text => `\n\n\u0000${kept.push(restore(text)) - 1}\u0000\n\n`;
	return html
		.replace(/<(svg|noscript|style|script|form)\b[\s\S]*?<\/\1>/g, '')
		.replace(/<div class="window-header">[\s\S]*?<\/div>/g, '')
		.replace(/<pre\b[^>]*>([\s\S]*?)<\/pre>/g, (_, code) => keep(`\`\`\`\n${unescape(code.replace(/<[^>]+>/g, '')).trimEnd()}\n\`\`\``))
		.replace(/<table\b[^>]*>([\s\S]*?)<\/table>/g, (_, table) => {
			const caption = table.match(/<caption>([\s\S]*?)<\/caption>/)?.[1];
			const rows = [...table.matchAll(/<tr>([\s\S]*?)<\/tr>/g)].map(([, row]) => [...row.matchAll(/<t[hd][^>]*>([\s\S]*?)<\/t[hd]>/g)].map(([, cell]) => line(cell).replaceAll('|', '\\|')));
			rows.splice(1, 0, rows[0].map(() => '---'));
			return (caption ? keep(line(caption)) : '') + keep(rows.map(row => `| ${row.join(' | ')} |`).join('\n'));
		})
		.replace(/<img [^>]*alt="([^"]*)"[^>]*>/g, (_, text) => keep(`(${unescape(text)})`))
		.replace(/<h([1-4])\b[^>]*>([\s\S]*?)<\/h\1>/g, (_, level, text) => {
			const title = line(text);
			return title ? keep(`${'#'.repeat(Number(level) + 1)} ${title}`) : '';
		})
		.replace(/<li\b[^>]*>((?:(?!<\/?li\b)[\s\S])*)<\/li>/g, (_, text) =>
			// Keep multi-paragraph steps and fenced commands on their own lines.
			/\u0000|<p\b/.test(text) ? text : keep(`- ${line(text)}`))
		.replace(/<(p|dt|dd|figcaption)\b[^>]*>([\s\S]*?)<\/\1>/g, (_, open, text) => keep(line(text)))
		.replace(/<(div class="callout-title"|span class="chapter-number")[^>]*>([\s\S]*?)<\/(?:div|span)>/g, (_, open, text) => keep(line(text)))
		.replace(/<[^>]+>/g, '')
		.split('\n').map(part => part.trim()).filter(Boolean)
		.map(restore)
		.filter(Boolean).join('\n\n').replace(/\n\n(?=- )/g, '\n');
}

function forAssistants(whole) {
	const about = fs.readFileSync(path.join(chapters, 'llms.md'), 'utf8').trim();
	const parts = manifest.languages.flatMap(({ id, tabs }) => tabs.map(tab => {
		const own = pages.filter(page => page.language === id && page.tab === tab.id);
		return whole
			? own.map(page => `---\n\nSource: ${SITE}${page.address}\n\n${markdown(chapterSource(page))}`).join('\n\n')
			: `## ${tab.label}\n\n${own.map(page => `- [${page.title}](${SITE}${page.address}): ${page.description}`).join('\n')}`;
	}));
	return `${[about, ...parts].join('\n\n')}\n`;
}

function sitemap(dates) {
	const entry = page => {
		const twins = pages.filter(({ id }) => id === page.id);
		return `  <url>
    <loc>${SITE}${page.address}</loc>
    <lastmod>${dates[page.address].day}</lastmod>
${twins.length > 1 ? twins.map(twin => `    <xhtml:link rel="alternate" hreflang="${twin.language}" href="${SITE}${twin.address}"/>\n`).join('') : ''}  </url>`;
	};
	return `<?xml version="1.0" encoding="UTF-8"?>
<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9" xmlns:xhtml="http://www.w3.org/1999/xhtml">
${pages.map(entry).join('\n')}
</urlset>
`;
}

// Local copies cannot send anything. Only the official site adds the
// opt-in transport and allows connections to one dedicated origin.
function feedbackFiles() {
	const read = name => fs.readFileSync(path.join(docs, '../experiments/feedback', name), 'utf8');
	const assets = ['feedback.css', 'feedback.js', 'online.js'].map(name => [`feedback/${name}`, read(name)]);
	let html = read('index.html')
		.replace("connect-src 'none'", 'connect-src https://feedback.aixlarity.com')
		.replace('<!-- online-sharing -->', '<script defer src="./online.js"></script>');
	for (const [address, contents] of assets) {
		html = html.replace(`"./${path.basename(address)}"`, `"/${address}?v=${hash(contents)}"`);
	}
	const sheets = ['zh-TW', 'en'].map(lang => [`feedback/worksheet-${lang}.html`, worksheet(lang)]);
	return [['feedback/index.html', html], ...assets, ...sheets];
}

/** Every file that this program writes, by its place in docs/. */
export function build(today = new Date().toISOString().slice(0, 10)) {
	const known = fs.existsSync(DATES) ? JSON.parse(fs.readFileSync(DATES, 'utf8')) : {};
	const dates = dated(known, today);
	const indices = new Map(manifest.languages.map(({ id }) => [id, sectionIndex(id)]));
	return new Map([
		...pages.map(page => [file(page.address), whole(page, dates[page.address].day, indices.get(page.language))]),
		...exercises.downloads,
		['sitemap.xml', sitemap(dates)],
		['llms.txt', forAssistants(false)],
		['llms-full.txt', forAssistants(true)],
		...feedbackFiles(),
		// People type these addresses, and the site has no other way to serve a file from there.
		// Windows PowerShell reads the BOM from a local file. The online version
		// goes through Invoke-Expression, which would run the BOM as a command.
		...['install.sh', 'windows/install.ps1'].map(name => [path.basename(name), fs.readFileSync(path.join(docs, '../packaging', name), 'utf8').replace(/^\uFEFF/, '')]),
		['chapters/dates.json', `${JSON.stringify(dates, null, 2)}\n`],
	]);
}

if (import.meta.url === pathToFileURL(process.argv[1]).href) {
	for (const [name, text] of build()) {
		const target = path.join(docs, name);
		if (fs.existsSync(target) && fs.readFileSync(target, 'utf8') === text) continue;
		fs.mkdirSync(path.dirname(target), { recursive: true });
		fs.writeFileSync(target, text);
		console.log(`docs/${name}`);
	}
}
