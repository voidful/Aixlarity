// An interactive illustration only. Nothing here can reach a shell or a model.
// Leave all screenshots in the document when scripts are turned off.
(function () {
    'use strict';

    const picker = document.querySelector('.view-picker');
    const views = Array.from(picker.querySelectorAll('button'));
    function show(selected) {
        for (const button of views) {
            const match = button === selected;
            document.getElementById(button.getAttribute('aria-controls')).hidden = !match;
            button.setAttribute('aria-pressed', String(match));
        }
    }
    for (const button of views) button.addEventListener('click', () => show(button));
    show(views[0]);
    picker.hidden = false;

    const score = document.getElementById('score');
    const find = selector => score.querySelector(selector);
    const say = (zh, en) => document.documentElement.lang.startsWith('zh') ? zh : en;
    const tracks = Array.from(score.querySelectorAll('.ticket'));
    const pause = find('[data-pause]');
    const answers = score.querySelectorAll('[data-answer]');
    const reset = find('[data-reset]');
    const news = find('[data-news]');
    const command = find('[data-command]');
    const prompt = news.textContent;
    const example = command.textContent;
    const motion = matchMedia('(prefers-reduced-motion: reduce)');
    let paused = motion.matches;
    let inView = false;
    const initial = [62, 68, 39];
    let progress = initial.slice();
    let timer;

    // Only Codex waits for approval. The rest of the team carries on.
    function tick() {
        const answered = score.classList.contains('answered');
        for (const [i, ticket] of tracks.entries()) {
            if (i === 1 && !answered) continue;
            progress[i] = Math.min(100, progress[i] + (i === 0 ? 2 : 3));
            ticket.style.setProperty('--progress', progress[i] + '%');
        }
        if (finished()) run();
    }

    function finished() {
        return progress.every((value, i) =>
            value === 100 || (i === 1 && !score.classList.contains('answered')));
    }

    function run() {
        clearInterval(timer);
        pause.hidden = finished();
        if (!pause.hidden && !paused && inView && !document.hidden) timer = setInterval(tick, 650);
        pause.toggleAttribute('data-stopped', paused);
        const label = paused ? say('播放動畫', 'Play animation') : say('暫停動畫', 'Pause animation');
        pause.title = label;
        pause.setAttribute('aria-label', label);
    }
    pause.textContent = '';
    pause.addEventListener('click', () => {
        paused = !paused;
        run();
    });
    motion.addEventListener('change', () => {
        paused = motion.matches;
        run();
    });
    document.addEventListener('visibilitychange', run);
    new IntersectionObserver(([entry]) => {
        inView = entry.isIntersecting;
        run();
    }).observe(score);

    find('.choices').hidden = false;
    for (const button of answers) button.addEventListener('click', () => {
        const allowed = button.dataset.answer === 'yes';
        score.classList.add('answered');
        run();
        news.textContent = allowed
            ? say('已允許這次操作，Codex 繼續建立索引。', 'Approved once. Codex is rebuilding the index.')
            : say('已拒絕刪除，Codex 改用新資料夾。', 'Deletion denied. Codex is using a new folder.');
        command.textContent = say('這是示範，檔案不會變更。', 'Demo only. No files changed.');
        for (const item of answers) item.hidden = true;
        reset.hidden = false;
        reset.focus({ preventScroll: true });
    });
    reset.addEventListener('click', () => {
        score.classList.remove('answered');
        progress = initial.slice();
        run();
        tracks.forEach(track => track.style.removeProperty('--progress'));
        news.textContent = prompt;
        command.textContent = example;
        reset.hidden = true;
        for (const button of answers) button.hidden = false;
        answers[0].focus({ preventScroll: true });
    });

    // The browser may have scrolled while all ten screenshots still took
    // up space. Resolve bookmarks against the final gallery layout.
    function revealSection() {
        const target = document.getElementById(location.hash.slice(1));
        if (!target?.matches('.home section, .home h2, .showcase figure')) return;
        const selected = views.find(button => button.getAttribute('aria-controls') === target.id);
        if (selected) show(selected);
        target.scrollIntoView({ block: 'start' });
    }
    if (location.hash) requestAnimationFrame(revealSection);
    window.addEventListener('hashchange', revealSection);
})();
