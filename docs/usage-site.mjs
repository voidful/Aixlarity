import { actionFor, pageName, privacySignal, topicFor, visit } from './usage.mjs';

const panel = document.querySelector('[data-usage]');
// The tag needs a non-opaque origin. Only this separate, static site can receive
// the port. Never grant script + same-origin privileges to a frame on this host.
const collector = 'https://usage.aixlarity.com';
const page = pageName(location.pathname);
if (panel && page && window === top && location.origin === 'https://aixlarity.com'
    && /^G-[A-Z0-9]{8,15}$/.test(panel.dataset.usage)) {
    mount(panel, { page, lang: document.documentElement.lang.startsWith('zh') ? 'zh_tw' : 'en' });
}

function mount(panel, scope) {
    const choice = 'aixlarity.usage.v1';
    const tab = choice + '.tab';
    const say = (zh, en) => scope.lang === 'en' ? en : zh;
    const find = name => panel.querySelector('[data-' + name + ']');
    const status = find('status');
    const survey = find('questions');
    const allow = find('allow');
    const decline = find('decline');
    const open = find('open');
    const prompt = find('prompt');
    const offers = new Map();
    let frame, port, timer, record;

    function preference() {
        if (privacySignal(navigator)) return 'blocked';
        try { return localStorage.getItem(choice); } catch { return 'blocked'; }
    }

    function disable() {
        clearTimeout(timer);
        // Notify the tag before removing its document. A blocked frame may
        // never respond, so tear it down unconditionally after a short grace.
        const old = frame;
        const connection = port;
        if (old && record) {
            const remove = () => { connection.close(); old.remove(); };
            connection.onmessage = remove;
            connection.postMessage(null);
            setTimeout(remove, 250);
        } else {
            connection?.close();
            old?.remove();
        }
        record = undefined;
        port = undefined;
        frame = undefined;
        open.hidden = true;
        survey.hidden = true;
        survey.reset();
        for (const button of offers.values()) button.remove();
        offers.clear();
    }

    function unready() {
        disable();
        status.textContent = say('目前無法連上 Google Analytics，這一頁不會收集使用情形。',
            'Google Analytics is unavailable. Measurement is off on this page.');
    }

    function enable() {
        let client;
        try {
            client = sessionStorage.getItem(tab);
            if (!/^[a-f0-9]{32}$/.test(client)) {
                client = crypto.randomUUID().replaceAll('-', '');
                sessionStorage.setItem(tab, client);
            }
        } catch { return unready(); }

        status.textContent = say('正在連線至 Google Analytics…', 'Connecting to Google Analytics…');
        const channel = new MessageChannel();
        port = channel.port1;
        frame = document.createElement('iframe');
        frame.hidden = true;
        frame.title = 'Google Analytics';
        frame.setAttribute('sandbox', 'allow-scripts allow-same-origin');
        frame.referrerPolicy = 'no-referrer';
        frame.src = collector + '/';
        frame.addEventListener('load', () => {
            if (preference() !== 'yes' || port !== channel.port1) return;
            frame.contentWindow.postMessage({ id: panel.dataset.usage, client, ...scope }, collector, [channel.port2]);
        }, { once: true });
        timer = setTimeout(unready, 10000);
        port.onmessage = ({ data }) => {
            if (port !== channel.port1 || preference() !== 'yes') return;
            clearTimeout(timer);
            if (data !== 'ready') return unready();
            record = visit(scope, event => {
                if (preference() !== 'yes') return false;
                port.postMessage(event);
                return true;
            });
            record('view');
            record(topicFor(location));
            status.textContent = say('已開啟網站使用分析。', 'Site analytics is on.');
            open.hidden = false;
        };
        panel.appendChild(frame);
    }

    function update() {
        const current = preference();
        const yes = current === 'yes';
        const blocked = current === 'blocked';
        panel.hidden = false;
        prompt.hidden = yes || blocked || current === 'no';
        allow.hidden = yes || blocked;
        decline.hidden = blocked || current === 'no';
        decline.textContent = yes ? say('關閉分析', 'Turn off analytics') : say('不同意', 'Decline');
        allow.textContent = current === 'no' ? say('變更設定', 'Change choice') : say('同意', 'Allow');
        if (yes) {
            if (!frame) enable();
            return;
        }
        disable();
        try { sessionStorage.removeItem(tab); } catch { /* Already unavailable. */ }
        status.textContent = blocked ? say('依瀏覽器的隱私權設定，網站使用分析已關閉。',
            'Your browser privacy settings keep analytics off.')
            : current === 'no' ? say('網站使用分析已關閉。', 'Site analytics is off.') : '';
    }

    function choose(value) {
        try { localStorage.setItem(choice, value); }
        catch {
            disable();
            status.textContent = say('瀏覽器無法儲存設定，網站使用分析已關閉。', 'Could not save your choice. Analytics stays off.');
            return;
        }
        update();
    }
    allow.onclick = () => {
        if (preference() === 'no' && prompt.hidden) {
            prompt.hidden = decline.hidden = false;
            allow.textContent = say('同意', 'Allow');
            status.textContent = '';
        } else choose('yes');
    };
    decline.onclick = () => choose('no');
    open.onclick = () => {
        record?.('need_open');
        open.hidden = true;
        survey.hidden = false;
        for (const button of offers.values()) button.hidden = true;
        find('pain').focus();
    };
    find('cancel').onclick = () => {
        record?.('need_cancel');
        survey.reset();
        survey.hidden = true;
        open.hidden = false;
        for (const button of offers.values()) button.hidden = false;
        open.focus();
    };
    survey.onsubmit = event => {
        event.preventDefault();
        if (survey.hidden || !record?.('need_submit', { pain: find('pain').value, need: find('need').value })) return;
        survey.reset();
        survey.hidden = true;
        status.textContent = say('謝謝！已請 Google Analytics 傳送你選的兩項回覆。', 'Thank you! Your two choices were passed to Google Analytics.');
        status.focus();
    };
    addEventListener('storage', event => {
        if (event.key === choice || event.key === null) update();
    });
    addEventListener('pageshow', event => { if (event.persisted) update(); });
    addEventListener('hashchange', () => record?.(topicFor(location)));
    // Offer help next to a failed action without interrupting the retry,
    // preselecting an answer or treating an inferred problem as a response.
    const placement = new Map([
        ['search_miss', ['.sidebar-search', 'search_pick']],
        ['copy_manual', ['#install > div:last-child', 'copy_install']],
        ['repo_invalid', ['[data-codespace-form]', 'repo_valid']],
    ]);
    document.addEventListener('aixlarity-step', event => {
        if (!record) return;
        const step = event.detail;
        record(step);
        offers.get(step)?.remove();
        offers.delete(step);
        if (!placement.has(step) || open.hidden) return;
        const [selector, retry] = placement.get(step);
        const target = document.querySelector(selector);
        if (!target || offers.has(retry)) return;
        const button = document.createElement('button');
        button.type = 'button';
        button.className = 'usage-offer';
        button.textContent = say('告訴我們哪裡不好用', 'Tell us what got in the way');
        button.onclick = () => {
            document.querySelector('#mobileMenuBtn[aria-expanded="true"]')?.click();
            open.click();
            panel.scrollIntoView({ block: 'start' });
        };
        offers.set(retry, button);
        target.appendChild(button);
    });
    document.addEventListener('click', event => {
        if (!record || !event.isTrusted) return;
        // A reader can reach the same answer via its link or its disclosure.
        // Only count a direct opening, never print or "Expand all". The URL
        // stays here. topicFor returns a predefined code, visit deduplicates it.
        const summary = event.target.closest('.reading-topic:not([open]) > summary');
        const id = summary?.querySelector('h2, h3')?.id;
        if (id) {
            const topic = topicFor(new URL('#' + id, location.href));
            if (topic) setTimeout(() => {
                if (summary.parentElement.open) record?.(topic);
            }, 0);
        }
        const link = event.target.closest('a[href]');
        if (link instanceof HTMLAnchorElement) {
            const url = new URL(link.href);
            if (!topicFor(url)) record(actionFor(url));
        }
        const view = event.target.closest('.view-picker button[aria-controls]');
        if (view) record(view.getAttribute('aria-controls'));
    });
    update();
}
