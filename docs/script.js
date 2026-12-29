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

    find('.nav-item.active')?.scrollIntoView({ block: 'nearest' });

    search.addEventListener('input', () => {
        const query = search.value.toLowerCase().trim();
        // Somebody who searches does not know in which tab it is.
        find('#sidebarNav').classList.toggle('is-searching', query !== '');
        entries.forEach((entry) => {
            entry.classList.toggle('search-hidden', query !== '' && !entry.textContent.toLowerCase().includes(query));
        });
        empty.textContent = query && entries.every(entry => entry.classList.contains('search-hidden'))
            ? say('找不到符合的章節，請換個關鍵字。', 'No matching chapters. Try a shorter search.') : '';
    });
    // Count deliberate searches, never intermediate keystrokes or IME composition.
    search.addEventListener('keydown', (event) => {
        if (event.key !== 'Enter' || event.isComposing || event.keyCode === 229) return;
        if (empty.textContent) result('search_miss');
        else entries.find((entry) => !entry.classList.contains('search-hidden'))?.click();
    });
    search.addEventListener('blur', () => {
        if (empty.textContent) result('search_miss');
    });
    sidebar.addEventListener('click', event => {
        if (event.target.closest('.is-searching .nav-item:not(.search-hidden)')) result('search_pick');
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
        const passed = sections.filter(({ heading }) => heading.getBoundingClientRect().top <= 150).length;
        sections.forEach(({ link }, index) => link.classList.toggle('active', index === Math.max(0, passed - 1)));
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
            search.focus();
        }
    });
})();
