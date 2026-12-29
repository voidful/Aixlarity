/* What a page can do beyond being read. Every page is whole without this file: the
   texts, the chapters and the links are in it already (see build.mjs). */
(function () {
    'use strict';

    const isChinese = document.documentElement.lang.startsWith('zh');
    const say = (chinese, english) => isChinese ? chinese : english;
    const find = (selector) => document.querySelector(selector);
    // Only an opted-in public page can record an outcome. Keep the command,
    // search text and repository name out of this notification entirely.
    const result = step => document.dispatchEvent(new CustomEvent('aixlarity-step', { detail: step }));

    // While a reader stays scrolled to a picture, WebKit can keep the old
    // source until the next scroll. Ask it to reselect on a breakpoint
    // change. Keep the HTML media condition as the only sizing rule.
    for (const source of document.querySelectorAll('picture > source[media]')) {
        const query = source.media;
        window.matchMedia(query).addEventListener?.('change', () => { source.media = query; });
    }
    const all = (selector, inside = document) => Array.from(inside.querySelectorAll(selector));

    all('.code-window').forEach(addCopyButton);
    all('.comparison-table table').forEach(labelCells);
    all('[data-codespace-form]').forEach(checkRepository);

    function addCopyButton(box) {
        const header = box.querySelector('.window-header');
        const code = box.querySelector('pre code');
        if (!header || !code) return;

        const button = document.createElement('button');
        button.type = 'button';
        button.className = 'copy-btn';
        button.setAttribute('aria-live', 'polite');
        button.textContent = say('複製', 'Copy');
        button.addEventListener('click', async () => {
            const before = button.textContent;
            const install = box.closest('#install');
            try {
                await navigator.clipboard.writeText(code.textContent);
                button.textContent = say('已複製', 'Copied');
                if (install) result('copy_install');
            } catch {
                const range = document.createRange();
                range.selectNodeContents(code);
                const selection = window.getSelection();
                selection?.removeAllRanges();
                selection?.addRange(range);
                button.textContent = say('請手動複製', 'Copy manually');
                if (install) result('copy_manual');
            }
            button.disabled = true;
            setTimeout(() => {
                button.textContent = before;
                button.disabled = false;
            }, 1200);
        });
        header.appendChild(button);
    }

    /** On a phone, each cell shows the name of its column. */
    function labelCells(table) {
        const names = all('thead th', table).map((cell) => cell.textContent.trim());
        all('tbody tr', table).forEach((row) => {
            Array.from(row.children).forEach((cell, index) => cell.setAttribute('data-label', names[index] || ''));
        });
    }

    /** The form itself opens the page, so nothing that is typed here goes anywhere but GitHub. */
    function checkRepository(form) {
        const input = form.querySelector('[data-repository]');
        const hint = form.querySelector('.repo-hint');
        const start = form.action;
        const advice = hint.textContent;

        const show = (problem) => {
            input.setAttribute('aria-invalid', String(Boolean(problem)));
            hint.classList.toggle('is-problem', Boolean(problem));
            hint.textContent = problem || advice;
        };

        input.addEventListener('input', () => show(''));
        form.addEventListener('submit', (event) => {
            const repository = repositoryName(input.value);
            if (!repository) {
                event.preventDefault();
                result('repo_invalid');
                show(say(
                    '請輸入「擁有者/名稱」，例如 octocat/hello-world，或貼上 GitHub 網址。',
                    'Write owner/name, such as octocat/hello-world, or paste an address of GitHub.'
                ));
                input.focus();
                return;
            }
            show('');
            form.action = start + repository;
            result('repo_valid');
        });
    }

    /** "owner/name", also from an address that somebody pasted. */
    function repositoryName(text) {
        const [owner = '', name = ''] = text.trim()
            .replace(/^(https?:\/\/|ssh:\/\/)?(git@)?(www\.)?github\.com[/:]/i, '')
            .split(/[/?#]/);
        const repository = name.replace(/\.git$/, '');
        const valid = /^[a-z\d][a-z\d-]{0,38}$/i.test(owner) && /^(?!\.{1,2}$)[\w.-]{1,100}$/.test(repository);
        return valid ? `${owner}/${repository}` : '';
    }

    // The front page has no list of chapters.
    const sidebar = find('#sidebar');
    if (!sidebar) return;

    const search = find('#searchInput');
    const empty = document.createElement('p');
    empty.className = 'search-empty';
    empty.setAttribute('role', 'status');
    search.parentElement.appendChild(empty);
    const menu = find('#mobileMenuBtn');
    const backToTop = find('#backToTop');
    const entries = all('.nav-item', sidebar);
    const sections = all('#chapterToc .toc-item').map((link) => ({ link, heading: document.getElementById(link.hash.slice(1)) }));
    const nav = find('#sidebarNav');
    const matches = document.createElement('div');
    matches.className = 'section-matches';
    nav.appendChild(matches);
    const index = JSON.parse(find('#sectionIndex').textContent);
    const normalize = text => text.normalize('NFKC').toLowerCase().trim();
    const headings = entries.flatMap(entry => (index[entry.pathname] ?? []).map(([id, title, shortcut = '']) => ({
        text: normalize(title + ' ' + shortcut), shortcut: normalize(shortcut), title,
        chapter: entry.lastElementChild.textContent, href: entry.pathname + '#' + id,
    })));

    find('.nav-item.active')?.scrollIntoView({ block: 'nearest' });

    // A link from the app, a bookmark and a repeated click on the same
    // chapter link must all reveal the requested answer, even on Safari.
    const topics = all('.reading-topic');
    if (topics.length) {
        const expand = find('[data-expand-topics]');
        function syncTopics() {
            const allOpen = topics.every(topic => topic.open);
            expand.textContent = allOpen ? say('全部收合', 'Collapse all') : say('全部展開', 'Expand all');
            expand.setAttribute('aria-expanded', String(allOpen));
        }
        expand.hidden = false;
        expand.addEventListener('click', () => {
            const open = topics.some(topic => !topic.open);
            for (const topic of topics) topic.open = open;
            syncTopics();
        });
        for (const topic of topics) topic.addEventListener('toggle', syncTopics);
        syncTopics();

        const language = find('.language');
        const translation = language?.getAttribute('href');
        function revealTopic() {
            const target = document.getElementById(location.hash.slice(1));
            // Automatically numbered sections can differ across translations.
            if (translation && translation.replace(/^\/en\//, '/') === location.pathname.replace(/^\/en\//, '/')) {
                language.href = translation + (target?.matches('h2, h3') && !target.id.startsWith('section-') ? location.hash : '');
            }
            const topic = target?.closest('.reading-topic');
            if (!topic) return;
            topic.open = true;
            target.scrollIntoView({ block: 'start' });
        }
        window.addEventListener('hashchange', revealTopic);
        document.addEventListener('click', event => {
            if (event.defaultPrevented || event.ctrlKey || event.metaKey || event.shiftKey || event.altKey) return;
            const link = event.target.closest('a[href]');
            if (link?.hash && link.href === location.href) revealTopic();
        });
        revealTopic();

        // Printing a reference should include the commands and answers, and
        // closing the print preview should leave the reader where they were.
        let closed = [];
        window.addEventListener('beforeprint', () => {
            closed = topics.filter(topic => !topic.open);
            for (const topic of closed) topic.open = true;
        });
        window.addEventListener('afterprint', () => {
            for (const topic of closed) topic.open = false;
            closed = [];
        });
    }

    search.addEventListener('input', () => {
        // Search the static index. Never add the reader's words to a URL,
        // local storage or the optional aggregate search outcome.
        const query = normalize(search.value);
        const words = query.split(/\s+/);
        const includes = text => words.every(word => text.includes(word));
        nav.classList.toggle('is-searching', query !== '');
        nav.scrollTop = 0;
        entries.forEach((entry) => {
            entry.classList.toggle('search-hidden', !includes(normalize(entry.textContent)));
        });
        matches.replaceChildren();
        if (query) {
            const hits = headings.filter(item => includes(item.text));
            // Put an exact shortcut like “配對手機” before a broader topic.
            hits.sort((a, b) => Number(b.shortcut === query) - Number(a.shortcut === query));
            for (const hit of hits) {
                const link = document.createElement('a');
                link.className = 'nav-item section-link';
                link.href = hit.href;
                const chapter = document.createElement('small');
                chapter.textContent = hit.chapter;
                link.append(chapter, hit.title);
                matches.appendChild(link);
            }
        }
        empty.textContent = query && !nav.querySelector('.nav-item:not(.search-hidden)')
            ? say('找不到相關內容，請換個關鍵字。', 'No matching topics. Try a shorter search.') : '';
    });
    // Count deliberate searches, never intermediate keystrokes or IME composition.
    search.addEventListener('keydown', (event) => {
        if (event.key !== 'Enter' || event.isComposing || event.keyCode === 229) return;
        if (empty.textContent) result('search_miss');
        else if (search.value.trim()) nav.querySelector('.nav-item:not(.search-hidden)')?.click();
    });
    search.addEventListener('blur', () => {
        if (empty.textContent) result('search_miss');
    });
    sidebar.addEventListener('click', event => {
        const link = event.target.closest('.is-searching .nav-item:not(.search-hidden)');
        if (!link) return;
        result('search_pick');
        if (event.ctrlKey || event.metaKey || event.shiftKey || event.altKey) return;
        openMenu(false);
        if (link.hash && link.pathname === location.pathname) {
            requestAnimationFrame(() => {
                const heading = document.getElementById(link.hash.slice(1));
                if (!heading) return;
                heading.tabIndex = -1;
                heading.focus({ preventScroll: true });
            });
        }
    });

    function openMenu(open) {
        sidebar.classList.toggle('open', open);
        menu.classList.toggle('active', open);
        menu.setAttribute('aria-expanded', String(open));
    }

    menu.addEventListener('click', () => openMenu(!sidebar.classList.contains('open')));
    find('#mainContent').addEventListener('click', () => openMenu(false));
    backToTop.addEventListener('click', () => {
        // Return keyboard navigation to the article before this button hides.
        find('#mainContent').focus({ preventScroll: true });
        window.scrollTo({ top: 0 });
    });

    function mark() {
        backToTop.classList.toggle('visible', window.scrollY > 420);
        let current = sections[0];
        for (const section of sections) {
            if (section.heading.getClientRects().length && section.heading.getBoundingClientRect().top <= 150) current = section;
        }
        for (const section of sections) section.link.classList.toggle('active', section === current);
    }

    let frame = null;
    const markSoon = () => {
        frame ??= requestAnimationFrame(() => {
            frame = null;
            mark();
        });
    };
    window.addEventListener('scroll', markSoon, { passive: true });
    window.addEventListener('resize', markSoon);
    for (const topic of topics) topic.addEventListener('toggle', markSoon);
    mark();

    document.addEventListener('keydown', (event) => {
        // First, because it is most often pressed while the search has the focus.
        if (event.key === 'Escape') {
            search.value = '';
            search.dispatchEvent(new Event('input'));
            search.blur();
            openMenu(false);
            return;
        }
        if (/^(INPUT|TEXTAREA|SELECT)$/.test(event.target.tagName)) return;
        // With another key, they belong to the browser: Command and left goes back.
        if (event.altKey || event.ctrlKey || event.metaKey) return;

        // Up and down scroll, as everywhere.
        const to = { ArrowLeft: 'prev', ArrowRight: 'next' }[event.key];
        if (to) {
            find(`.chapter-nav [rel="${to}"]`)?.click();
        } else if (event.key === '/') {
            event.preventDefault();
            if (menu.getClientRects().length) openMenu(true);
            search.focus();
        }
    });
})();
