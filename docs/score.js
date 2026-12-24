/* The moving timeline on the front page: the same idea as the screen of `aixlarity ui`, and
   the same as the logo. Work runs along a line, and what counts goes through the ring.

   It is an illustration with a script, not a recording, and the page says so. The words
   of the page do not depend on it: without it, only this strip stays empty. */
(function () {
    'use strict';

    const score = document.getElementById('score');
    if (!score) return;

    const lanesBox = score.querySelector('[data-lanes]');
    const count = score.querySelector('[data-count]');
    const ask = score.querySelector('[data-ask]');
    const command = score.querySelector('[data-command]');
    const news = document.querySelector('[data-news]');
    const pause = document.querySelector('[data-pause]');

    const PACE = 13; // Pixels per second. Slow enough to read a title on the way.
    const CHECK = 5; // Seconds that the system checks a result.
    const GAP = 1.2;

    // Seconds of work, and what an agent wants to run in the middle of it.
    const isChinese = document.documentElement.lang.startsWith('zh');
    const LANES = isChinese ? [
        [['列出所有食譜', 26], ['儲存新食譜', 34], ['接受 5 MB 以內的照片', 30], ['每頁顯示 20 份', 22], ['錯誤訊息說人話', 29], ['依份量換算', 25]],
        [['用電子郵件連結登入', 38], ['限制每分鐘請求數', 27], ['登出其他裝置', 25], ['改暱稱和頭像', 23], ['刪除自己的帳號', 33]],
        [['每晚備份資料庫', 36, 'rm -rf backups/old'], ['加入 40 份範例食譜', 28], ['記住每次修改', 32], ['建立資料表', 21], ['合併重複的食材', 27]],
        [['加上搜尋索引', 30], ['用食材找食譜', 33], ['容許打錯字', 24], ['最符合的排前面', 26], ['搜尋框給建議', 28]],
        [['首頁的食譜卡片', 29], ['食譜步驟頁', 37], ['列印成一頁', 23], ['煮的時候不關螢幕', 27], ['找不到時的畫面', 24]],
        [['新食譜的表單', 40], ['深色模式', 22], ['選擇並裁切照片', 31], ['清掉舊的縮圖', 24, 'rm -rf public/thumbs'], ['拖曳調整步驟', 30]],
        [['說明怎麼啟動網站', 25], ['撰寫 API 說明', 35], ['整理新功能', 21], ['給作者的指南', 28], ['補上安裝步驟', 24]],
        [['同時 100 人的測試', 35], ['逐一測試每個網址', 28], ['點過整個網站一次', 32], ['壞掉的圖片連結', 23], ['測試登入流程', 27]],
    ] : [
        [['List all recipes', 26], ['Save a new recipe', 34], ['Accept photos up to 5 MB', 30], ['Show 20 on a page', 22], ['Errors that people understand', 29], ['Convert the servings', 25]],
        [['Sign in with a link by email', 38], ['Limit requests per minute', 27], ['Sign out other devices', 25], ['Change name and picture', 23], ['Delete one’s own account', 33]],
        [['Back up the database', 36, 'rm -rf backups/old'], ['Add 40 sample recipes', 28], ['Remember every change', 32], ['Create the tables', 21], ['Merge double ingredients', 27]],
        [['Add indexes for search', 30], ['Find recipes by ingredient', 33], ['Forgive typing errors', 24], ['Best match first', 26], ['Suggestions while typing', 28]],
        [['Recipe cards on the front page', 29], ['Recipe page with steps', 37], ['Print on one page', 23], ['Keep the screen on', 27], ['When nothing is found', 24]],
        [['Form for a new recipe', 40], ['Dark colors', 22], ['Choose and crop photos', 31], ['Clear old thumbnails', 24, 'rm -rf public/thumbs'], ['Drag steps into order', 30]],
        [['How to start the site', 25], ['Describe the API', 35], ['List what is new', 21], ['Guide for authors', 28], ['Add the install steps', 24]],
        [['Test 100 visitors at once', 35], ['Test every address', 28], ['Click through the site', 32], ['Broken picture links', 23], ['Test signing in', 27]],
    ];
    const ASKS_FIRST = LANES[2][0][0];

    let nowAt = 0;
    let width = 0;
    let waiting = null;
    let isPaused = false;
    let last = null;

    const lanes = LANES.map((script, index) => {
        const box = document.createElement('div');
        box.className = 'lane';
        lanesBox.appendChild(box);
        return { box, script, next: index, tickets: [], end: 0 };
    });

    function add(lane, asks = true) {
        const [title, work, wants] = lane.script[lane.next++ % lane.script.length];
        const bar = document.createElement('div');
        const past = document.createElement('i');
        const label = document.createElement('span');
        label.textContent = title;
        bar.append(past, label);
        lane.box.appendChild(bar);
        const ticket = { title, bar, past, label, start: lane.end + GAP, wants: asks && wants, lane };
        ticket.end = ticket.start + work;
        lane.end = ticket.end;
        lane.tickets.push(ticket);
        return ticket;
    }

    function topUp(lane) {
        while (lane.end * PACE < width - nowAt + 40) add(lane);
    }

    /** Where the clock stands decides what a ticket looks like. */
    function stateOf(ticket) {
        if (ticket === waiting) return 'asking';
        if (ticket.end <= 0) return 'integrated';
        if (ticket.start > 0) return 'waiting';
        return ticket.end <= CHECK ? 'claimed' : 'working';
    }

    /** Times count from now: what is negative is over. So letting time pass moves everything. */
    function letPass(seconds) {
        for (const lane of lanes) {
            const isStuck = waiting?.lane === lane;
            for (const ticket of lane.tickets) {
                const isOver = ticket.end <= 0;
                // Whoever waits for an answer does not get further, nor does who comes after.
                const isHeld = isStuck && !isOver;
                if (!isHeld || ticket === waiting) ticket.start -= seconds;
                if (!isHeld) ticket.end -= seconds;
            }
            lane.end = lane.tickets.at(-1).end;
            topUp(lane);
            while (lane.tickets[0].end * PACE < -nowAt - 40) lane.tickets.shift().bar.remove();
        }
        if (!waiting) {
            const asker = lanes.flatMap((lane) => lane.tickets)
                .find((ticket) => ticket.wants && ticket.start < 0 && ticket.end > CHECK && ticket.start + ticket.end < 4);
            if (asker) begin(asker);
        }
    }

    function draw() {
        let working = 0;
        for (const lane of lanes) {
            for (const ticket of lane.tickets) {
                const state = stateOf(ticket);
                if (state === 'working') working++;
                if (ticket.state !== state) {
                    ticket.state = state;
                    ticket.bar.className = `bar ${state}`;
                }
                const left = nowAt + ticket.start * PACE;
                const right = nowAt + ticket.end * PACE;
                ticket.bar.style.transform = `translateX(${left.toFixed(1)}px)`;
                ticket.bar.style.width = `${(right - left - 3).toFixed(1)}px`;
                ticket.past.style.width = `${Math.max(0, nowAt - left).toFixed(1)}px`;
                // The title stays in sight for as long as a part of its bar does.
                ticket.label.style.transform = left < 0 ? `translateX(${(-left).toFixed(1)}px)` : '';
            }
        }
        if (count.textContent !== String(working)) count.textContent = working;
    }

    function begin(ticket) {
        waiting = ticket;
        // Its bar ends at the line of now until somebody answers, and those behind it wait.
        ticket.rest = ticket.end;
        ticket.end = 0.01;
        command.textContent = ticket.wants;
        ask.style.setProperty('--lane-number', lanes.indexOf(ticket.lane));
        ask.hidden = false;
    }

    function answer(isYes) {
        const ticket = waiting;
        waiting = null;
        ticket.wants = null;
        ticket.end = ticket.rest;
        ask.hidden = true;
        const { title } = ticket;
        news.textContent = isChinese
            ? `${isYes ? `你准許了，「${title}」接著做。` : `你沒有准許，「${title}」會換個做法。`}你想的時候，其他代理沒有停下來。`
            : `${isYes ? `You said yes, and “${title}” goes on.` : `You said no, and “${title}” takes another way.`} The other agents did not stop while you thought.`;
        draw();
    }

    function measure() {
        width = score.clientWidth;
        nowAt = parseFloat(getComputedStyle(score.querySelector('.score-now')).left);
    }

    function fill() {
        measure();
        const began = [31, 12, 47, 20, 33, 8, 26, 17];
        lanes.forEach((lane, index) => {
            // Begin far enough in the past that the left edge is full, too.
            const past = nowAt / PACE + 50;
            lane.end = 0;
            let ticket;
            do { ticket = add(lane, false); } while (ticket.end < past || (index === 2 && ticket.title !== ASKS_FIRST));
            const by = ticket.start + Math.min(began[index], (ticket.end - ticket.start) * 0.72);
            for (const each of lane.tickets) { each.start -= by; each.end -= by; }
            lane.end -= by;
        });
        // One of them has a question already, so that there is something to do.
        const asker = lanes[2].tickets.find((ticket) => ticket.end > 0);
        asker.wants = 'rm -rf backups/old';
        begin(asker);
    }

    function tick(time) {
        const passed = last === null ? 0 : Math.min(0.1, (time - last) / 1000);
        last = time;
        letPass(passed);
        draw();
        frame = requestAnimationFrame(tick);
    }

    let frame = null;
    let isSeen = true;
    const calm = window.matchMedia('(prefers-reduced-motion: reduce)');

    function run() {
        const goes = isSeen && !isPaused && !calm.matches;
        if (goes && frame === null) {
            last = null;
            frame = requestAnimationFrame(tick);
        } else if (!goes && frame !== null) {
            cancelAnimationFrame(frame);
            frame = null;
        }
        pause.hidden = calm.matches;
    }

    ask.addEventListener('click', (event) => {
        const { answer: said } = event.target.dataset;
        if (said) answer(said === 'yes');
    });
    pause.addEventListener('click', () => {
        isPaused = !isPaused;
        pause.textContent = isChinese ? (isPaused ? '繼續動畫' : '暫停動畫') : (isPaused ? 'Go on' : 'Pause');
        run();
    });
    calm.addEventListener('change', run);
    // It costs nothing while nobody looks: further down on the page, or in another tab of it.
    new IntersectionObserver(([entry]) => { isSeen = entry.isIntersecting; run(); }).observe(score);
    new ResizeObserver(() => {
        if (!score.clientWidth) return;
        if (!width) fill();
        measure();
        lanes.forEach(topUp);
        draw();
    }).observe(score);
})();
