// No decisions leave the page. A prefix of the visitor's choices selects a
// checkpoint from a recorded run. See practice.mjs for the consistency checks.
(() => {
    'use strict';
    const $ = selector => document.querySelector(selector);
    const { cases, version, batches } = JSON.parse($('#practice-data').textContent);
    const zh = document.documentElement.lang.startsWith('zh');
    const say = (tw, en) => zh ? tw : en;
    const el = (tag, text, cls) => {
        const node = document.createElement(tag);
        if (text) node.textContent = text;
        if (cls) node.className = cls;
        return node;
    };
    function button(name, value, title, onClick) {
        const node = el('button', title);
        node.type = 'button';
        node.dataset[name] = value;
        node.onclick = onClick;
        return node;
    }

    const labels = {
        integrated: say('已整合', 'Integrated'),
        waiting: say('等前置任務', 'Waiting'),
        asking: say('等你核准', 'Your approval'),
        parked: say('驗收失敗', 'Check failed'),
    };
    const decisions = {
        allow: say('允許這次', 'Allow once'),
        deny: say('拒絕', 'Deny'),
        retry: say('再試一次', 'Try again'),
    };
    const log = {
        allow: say('已允許一次', 'Allowed once'),
        deny: say('已拒絕', 'Denied'),
        retry: say('重試通過', 'Retry passed'),
    };
    const details = $('.decision');
    const fallback = $('[data-fallback]');
    const projects = new Map();
    const tickets = new Map();
    const marks = [];
    const progress = new Map();
    const fileStatus = $('.take-files [role=status]');
    const editor = $('#adapt');
    const draft = $('[data-draft]');
    const draftStatus = $('.copy-draft [role=status]');
    const drafts = new Map();
    const language = $('.language');
    let current, actions, selected;

    // Preserve button nodes as the work changes so a visitor doesn't lose
    // their spot in the diagram or have to tab through it from the beginning.
    for (const project of cases) {
        const node = button('case', project.id, project.label, () => {
            history.replaceState(null, '', '#' + project.id);
            choose(project);
        });
        $('.projects').append(node);
        projects.set(project.id, node);
    }
    for (const id of ['source', 'check', 'permission', 'join', 'finish']) {
        const node = button('ticket', id, '', () => inspect(id));
        node.setAttribute('aria-controls', 'ticket-detail');
        node.append(el('span'), el('strong'));
        $('.flow').append(node);
        tickets.set(id, node);
        const mark = el('i');
        $('.ticks').append(mark);
        marks.push(mark);
    }
    details.id = 'ticket-detail';
    const checkpoint = () => current.steps[actions.join(',')];
    const pending = state => state === 'asking' || state === 'parked';
    const item = id => current.goal.tickets.find(ticket => ticket.id === id);
    const firstPending = () => ['permission', 'check'].find(id => pending(checkpoint()[id]));
    // Keep the first decision within reach when the map starts below the
    // fold. Looking at the next question must never answer it.
    const shortcut = $('[data-next-ticket]');
    shortcut.setAttribute('aria-controls', details.id);
    shortcut.onclick = () => inspect(firstPending() ?? 'finish', true);
    const back = $('[data-back]');
    const reset = $('[data-reset]');
    const resultLab = $('.result-lab');
    const reportLab = $('.report-lab');
    let review;

    // Plain-language input for the real planner. Keep the simulated scripts,
    // test paths and permission prompts out of the user's project.
    function outline(project) {
        const task = id => item(id).title;
        return [
            project.brief,
            '',
            say('可平行進行的工作', 'Independent work'),
            '1. ' + task('source') + ' → ' + task('check'),
            '2. ' + task('permission') + ' → ' + task('join'),
            '',
            say('兩邊都完成後再做「' + task('finish') + '」。',
                'Once both are ready, proceed to “' + task('finish') + '”.'),
            say('驗收時請確認「' + item('finish').checks[0].name + '」。',
                'Verify the outcome against “' + item('finish').checks[0].name + '”.'),
            say('請先確認專案結構。若兩邊需改同一份檔案，請排出先後順序。每項任務列出可改的檔案和驗收方式。',
                'Check the project structure first. Order tasks that need to edit the same files. List the allowed files and checks on each ticket.'),
        ].join('\n');
    }
    draft.oninput = () => {
        drafts.set(current.id, draft.value);
        $('[data-copy-draft]').disabled = !draft.value.trim();
        draftStatus.textContent = '';
    };
    $('[data-copy-draft]').onclick = async () => {
        const text = draft.value;
        const project = current;
        try {
            await navigator.clipboard.writeText(text);
            if (project === current && text === draft.value) {
                draftStatus.textContent = say('已複製，尚未送出。', 'Copied. Nothing sent.');
            }
        } catch {
            if (project !== current || text !== draft.value) return;
            draft.focus();
            draft.select();
            draftStatus.textContent = say('請手動複製選取的文字。', 'Copy the selected text manually.');
        }
    };

    function choose(project) {
        if (current) progress.set(current.id, { actions, selected });
        // A review belongs to one branch of one exercise. Ticket IDs alone
        // would accidentally compare different projects with the same graph.
        review = undefined;
        resultLab.open = false;
        reportLab.open = false;
        resultLab.querySelector('ul').replaceChildren();
        current = project;
        ({ actions = [], selected = 'permission' } = progress.get(project.id) ?? {});
        for (const [id, node] of projects) node.setAttribute('aria-pressed', String(id === project.id));
        language.hash = project.id;
        $('.objective h2').textContent = project.goal.title;
        $('.objective p').textContent = project.brief;
        $('[data-name]').textContent = project.label;
        draft.value = drafts.get(project.id) ?? outline(project);
        $('[data-copy-draft]').disabled = !draft.value.trim();
        draftStatus.textContent = '';
        $('[data-download]').href = project.url;
        fallback.hidden = true;
        fallback.value = fileStatus.textContent = '';
        draw();
    }

    function inspect(id, follow = false) {
        selected = id;
        draw();
        // On a phone the choices are below the map. A jump from within the
        // panel also needs a stable focus target when its own button is gone.
        const moveFocus = follow || matchMedia('(max-width: 54rem)').matches;
        if (moveFocus) details.focus({ preventScroll: true });
        // In a short desktop window the selected ticket can be visible while
        // the actions beside it are clipped. Keep keyboard focus on the map,
        // and avoid scrolling it away when the panel is taller than the view.
        const margin = parseFloat(getComputedStyle(details).scrollMarginTop);
        const box = details.getBoundingClientRect();
        if (!moveFocus && box.height + margin > innerHeight) return;
        details.scrollIntoView({ block: 'nearest' });
        // Show the report with the final result when both fit at this zoom.
        if (id === 'finish' && details.dataset.stage === 'integrated') {
            const summary = reportLab.querySelector('summary');
            const height = summary.getBoundingClientRect().bottom - details.getBoundingClientRect().top;
            if (height + margin <= innerHeight) summary.scrollIntoView({ block: 'nearest' });
        }
    }

    function act(action) {
        const next = [...actions, action];
        if (!current.steps[next.join(',')]) return;
        // The native toggle event can still be queued when the user acts.
        if (resultLab.open && !review) showResult();
        actions = next;
        inspect(firstPending() ?? 'finish', true);
    }
    back.onclick = () => {
        const undone = actions.pop();
        if (review && actions.length < review.at) review = undefined;
        inspect(undone === 'retry' ? 'check' : 'permission', true);
    };
    reset.onclick = () => {
        actions = [];
        selected = 'permission';
        choose(current);
        tickets.get(selected).focus();
    };

    function draw() {
        const state = checkpoint();
        const done = Object.values(state).filter(stage => stage === 'integrated').length;
        const total = tickets.size;
        const completion = $('.completion b');
        shortcut.textContent = done === total ? say('查看結果', 'See result') : say('查看任務', 'View ticket');
        completion.textContent = say('已整合 ' + done + ' / ' + total, done + ' of ' + total + ' integrated');
        if (done === total) completion.dataset.complete = '';
        else delete completion.dataset.complete;
        for (const [id, node] of tickets) {
            node.dataset.stage = state[id];
            node.setAttribute('aria-pressed', String(id === selected));
            node.firstChild.textContent = labels[state[id]];
            node.lastChild.textContent = item(id).title;
        }
        marks.forEach((node, i) => node.classList.toggle('done', i < done));
        back.disabled = !actions.length;
        const trail = $('.trail p');
        if (actions.length === 0) {
            trail.textContent = say('有兩項任務等你處理，先選哪項都可以。', 'Two tickets need you. Start with either one.');
        } else {
            const before = current.steps[actions.slice(0, -1).join(',')];
            const moved = [...tickets.keys()].filter(id => before[id] !== state[id]).map(id => item(id).title);
            const update = done === total
                ? say('全部整合', 'All integrated')
                : say('已整合「' + moved.join('」和「') + '」', 'Integrated “' + moved.join('” and “') + '”');
            trail.textContent = [...actions.map(a => log[a]), update].join('  →  ');
        }
        const paths = current.waits[actions.join(',')];
        showWaits(paths);
        showReport(state, current.reports[actions.join(',')]);
        showResult();
        renderDetails(state, paths);
    }

    // Use the order recorded on this branch. Two paths can finish with the
    // same files but different checks rerun against the integrated tree.
    function showReport(state, { order, reran }) {
        const reused = order.length - reran.length;
        reportLab.querySelector('[data-check-count]').textContent = say(
            '整合時重跑 ' + reran.length + ' 項，沿用 ' + reused + ' 項',
            'Integration checks · ' + reran.length + ' rerun, ' + reused + ' reused');
        const pending = [...tickets.keys()].filter(key => state[key] !== 'integrated');
        const rows = [...order, ...pending].map((id, index) => {
            const row = el('li');
            const merged = index < order.length;
            const number = merged ? say('第 ' + (index + 1) + ' 項整合', 'Integrated #' + (index + 1)) : labels[state[id]];
            const link = button('reportTicket', id, item(id).title, () => inspect(id, true));
            link.setAttribute('aria-controls', 'ticket-detail');
            row.append(el('strong', number), link);
            let result;
            if (merged) {
                const isolated = id === 'check' ? say('重試後通過', 'Passed on retry') : say('單獨檢查通過', 'Passed in isolation');
                const integration = reran.includes(id) ? say('重跑後通過', 'Reran and passed') : say('沿用通過的結果', 'Reused passing check');
                result = isolated + ' → ' + integration;
            } else if (state[id] === 'parked') {
                result = say('單獨檢查未通過，尚未整合', 'Failed in isolation. Awaiting a retry.');
            } else {
                result = say('尚未檢查', 'No checks yet');
            }
            row.append(el('span', result));
            return row;
        });
        reportLab.querySelector('ul').replaceChildren(...rows);
    }

    // Each recorded exercise adds exactly one file per integrated ticket.
    // verify.py checks the content of every comparison against goal diff.
    const resultButton = action => resultLab.querySelector('[data-result="' + action + '"]');
    const ticketCount = n => say(n + ' 項任務', n === 1 ? '1 ticket' : n + ' tickets');
    const finishedAt = step => {
        const state = current.steps[actions.slice(0, step).join(',')];
        return current.goal.tickets.filter(t => state[t.id] === 'integrated');
    };
    resultLab.ontoggle = () => {
        if (!resultLab.open) review = undefined;
        showResult();
    };
    resultButton('compare').onclick = () => {
        review = { at: actions.length, since: review.at, recent: true };
        showResult();
        resultButton('recent').focus();
    };
    resultButton('refresh').onclick = () => {
        review = undefined;
        showResult();
        resultLab.querySelector('p').focus();
    };
    for (const scope of ['recent', 'all']) {
        resultButton(scope).onclick = () => {
            review.recent = scope === 'recent';
            showResult();
        };
    }

    function showResult() {
        const now = actions.length;
        const latest = finishedAt(now);
        resultLab.querySelector('[data-result-count]').textContent = ticketCount(latest.length);
        if (!resultLab.open) return;
        review ??= { at: now, recent: false };
        const { at, since, recent } = review;
        const full = finishedAt(at);
        const previous = since === undefined ? [] : finishedAt(since);
        const added = full.filter(t => !previous.includes(t));
        const more = latest.length - full.length;
        const status = resultLab.querySelector('p');
        const note = more
            ? say('你開啟成果後，又有 ' + more + ' 項任務完成整合。下方仍是先前的版本。',
                ticketCount(more) + ' integrated since this preview. The files below are from the earlier version.')
            : recent
                ? say('只列出這次新增的檔案。切換到「全部變更」可查看完整成果。',
                    'Only new files are shown. Choose All changes to see the complete result.')
                : now < 2
                    ? say('先保留這份成果。處理上方的任務後，回來比較新增的變更。',
                        'Leave this open. Handle a ticket above, then come back to compare the changes.')
                    : say('這是全部任務整合後的成果。練習不會修改你的專案。',
                        'All tickets are integrated. This exercise leaves your project untouched.');
        if (status.textContent !== note) status.textContent = note;
        resultLab.querySelector('.result-update').hidden = !more;
        resultLab.querySelector('.result-scopes').hidden = since === undefined;
        for (const [scope, count] of [['recent', added.length], ['all', full.length]]) {
            const control = resultButton(scope);
            control.setAttribute('aria-pressed', String((scope === 'recent') === recent));
            control.querySelector('b').textContent = ticketCount(count);
        }
        const list = resultLab.querySelector('ul');
        const files = recent ? added : full;
        const ids = files.map(t => t.id).join(' ');
        if (list.childElementCount && list.dataset.tickets === ids) return;
        list.dataset.tickets = ids;
        list.replaceChildren(...files.map(t => {
            const row = el('li');
            row.dataset.file = t.id;
            row.append(el('b', t.title), el('code', t.mandate.write[0]), el('span', t.checks[0].name));
            return row;
        }));
    }

    // These are the CLI's recorded shortest paths at the current step.
    // Aggregate by ticket ID. Summing the two source counts would count
    // the final deliverable twice at the start of every exercise.
    function showWaits(paths) {
        const lab = $('.wait-lab');
        const groups = Object.entries(paths);
        lab.hidden = !groups.length;
        if (!groups.length) return;
        const seen = new Set(groups.flatMap(([, via]) => Object.keys(via)));
        const shared = groups.length > 1;
        const counts = $('.wait-lab [data-wait-count]');
        counts.dataset.waitCount = seen.size;
        counts.textContent = shared
            ? say('2 項任務在等，其中 1 項同時等兩個來源。', 'Two tickets are waiting. One depends on both sources.')
            : seen.size === 2
                ? say('還有 2 項任務在等同一個來源。', 'Two tickets still depend on the same source.')
                : say('剩 1 項任務在等。', 'One ticket is still waiting.');
        const hint = $('.wait-lab p');
        hint.textContent = shared
            ? say('箭頭指向要等的任務。「' + item('finish').title + '」出現兩次，總數只算一次。',
                'Follow each arrow to the ticket it needs. “' + item('finish').title + '” appears twice and counts once.')
            : seen.size === 2
                ? say('檢查已通過。「' + item('join').title + '」的前置任務仍在等你回覆。',
                    'The check passed. “' + item('join').title + '” still needs your decision on the preceding ticket.')
                : say('你已回覆權限請求，還有一項任務要通過檢查。', 'You answered the request. One check still needs to pass.');
        const cards = groups.map(([source, via]) => {
            const card = el('div');
            card.dataset.waitSource = source;
            const jump = button('inspectSource', source, item(source).title + ' →', () => inspect(source, true));
            const n = Object.keys(via).length;
            card.append(jump, el('span', say(n + ' 項在等', n === 1 ? '1 ticket waiting' : n + ' tickets waiting')));
            const rows = el('ul');
            for (const child of Object.keys(via)) {
                const path = [child];
                // The build checks every recorded link against this exercise.
                while (path.at(-1) !== source) path.push(via[path.at(-1)]);
                const row = el('li');
                row.setAttribute('aria-label', path.map(id => item(id).title).join(say('，等候', ', waiting on ')));
                row.append(...path.map(id => el('span', item(id).title, 'step')));
                row.dataset.waitPath = path.join(' ');
                rows.append(row);
            }
            card.append(rows);
            return card;
        });
        $('.wait-lab .wait-groups').replaceChildren(...cards);
    }

    function renderDetails(state, paths) {
        const ticket = item(selected);
        const stage = state[selected];
        const title = el('h3', ticket.title);
        title.id = 'ticket-title';
        details.dataset.detail = selected;
        details.dataset.stage = stage;
        const n = Object.keys(paths[selected] ?? {}).length;
        const impact = n && pending(stage)
            ? say(' · 影響 ' + n + ' 項後續任務', ' · ' + n + ' downstream') : '';
        details.replaceChildren(el('b', labels[stage] + impact, 'kind'), title);
        const controls = el('div', '', 'respond');
        const respond = action => button('action', action, decisions[action], () => act(action));
        const jump = id => button('jump', id, item(id).title + ' →', () => inspect(id, true));
        if (stage === 'asking') {
            const question = ticket.instructions.split('\n').find(s => s.startsWith('ask ')).slice(4);
            details.append(el('p', current.permission), el('code', question),
                el('small', say('練習用提問。兩種選擇都會繼續，指令不會執行。',
                    'A practice request. Either answer continues without running the command.')));
            controls.append(respond('deny'), respond('allow'));
        } else if (stage === 'parked') {
            const first = ticket.instructions.split('\n').find(s => s.startsWith('write ')).split(' ').slice(2).join(' ');
            details.append(el('p', current.issue), el('s', first), el('strong', ticket.checks[0].name, 'correct'));
            controls.append(respond('retry'));
        } else if (stage === 'waiting') {
            const waiting = ticket.depends_on.filter(id => state[id] !== 'integrated');
            const names = waiting.map(id => item(id).title);
            details.append(el('p', say('等待「' + names.join('」和「') + '」整合。',
                'Waiting for “' + names.join('” and “') + '” to be integrated.')),
                el('small', say('前往需要你決定的任務', 'Go to a ticket that needs you')));
            for (const [id, via] of Object.entries(paths)) {
                if (Object.hasOwn(via, selected)) controls.append(jump(id));
            }
        } else {
            details.append(el('p', ticket.checks[0].name, 'result-line'), el('code', ticket.mandate.write[0]));
            if (firstPending()) {
                details.append(el('small', say('下一項需要你處理的任務', 'Next decision')));
                controls.append(jump(firstPending()));
            } else if (selected === 'finish') {
                details.append(el('small', say('全部驗收通過。到「協作說明」查看重試結果。',
                    'All checks passed. See “Team report” for the ticket that passed on retry.')));
                const next = cases[(cases.indexOf(current) + 1) % cases.length];
                controls.append(button('adapt', '', say('改寫目標', 'Adapt this goal'), () => {
                    editor.open = true;
                    draft.focus({ preventScroll: true });
                    editor.scrollIntoView({ block: 'start' });
                }), button('next', next.id, say('換個專案', 'Try another project') + ' →', () => {
                    projects.get(next.id).click();
                    projects.get(next.id).focus();
                }));
            } else controls.append(jump('finish'));
        }
        details.append(controls);
    }

    $('[data-copy]').onclick = async () => {
        const project = current;
        const json = JSON.stringify(project.goal, null, 2) + '\n';
        try {
            await navigator.clipboard.writeText(json);
            if (project !== current) return;
            fallback.hidden = true;
            fileStatus.textContent = say('已複製', 'Copied') + ' · ' + project.label;
        } catch {
            if (project !== current) return;
            fallback.value = json;
            fallback.hidden = false;
            fallback.focus();
            fallback.select();
            fileStatus.textContent = say('請手動複製選取的文字。', 'Copy the selected text manually.');
        }
    };

    // The browser chooses between four scheduler snapshots. Keep budgets
    // here independent of the six simulated projects and any private draft.
    const options = [
        [say('原訂額度', 'Original limits'),
            say('Codex 負責收據，Claude 同時更新價目表和優惠規則。這三項任務完成後就能驗收結帳金額。',
                'Codex handles receipts. Claude updates prices and discounts. Once those three tickets land, checkout can be verified.')],
        [say('暫停派給 Codex', 'Pause Codex'),
            say('「更新說明」補上空出的名額，首批仍可開始三項任務。但收據指定由 Codex 處理，必須等它恢復派工，才能完成結帳驗收。',
                'The guide fills the open slot. Three tickets can start, but only Codex can handle receipts, so checkout has to wait.')],
        [say('暫停派給 Claude', 'Pause Claude'),
            say('價目表改由 Codex 處理。兩個名額都用完了，優惠規則和說明得等下一批。每項任務可預留的金額也減少了。',
                'Prices move to Codex. Both slots are taken, so discounts and the guide wait. Each new ticket gets a smaller reservation.')],
        [say('多分給 Codex', 'Favor Codex'),
            say('價目表改由 Codex 處理，Claude 接下優惠規則。三項必要任務仍可同時開始，更新說明留到下一批。',
                'Prices move to Codex and Claude handles discounts. All three checkout tickets can start together. The guide waits.')],
    ];
    const names = {
        prices: say('更新價目表', 'Update prices'), receipt: say('編排收據', 'Format receipts'),
        coupon: say('設定優惠規則', 'Set discounts'), guide: say('更新說明', 'Edit the guide'),
        total: say('驗收結帳金額', 'Check totals'),
    };
    const waits = {
        quota: say('額度不足', 'Low quota'), workers: say('代理名額已滿', 'No free slots'),
        provider_capacity: say('服務名額已滿', 'Service full'), prerequisite: say('等前置任務', 'Waiting on work'),
    };
    const result = row => row.why === 'ready' ? (row.executor === 'claude' ? 'Claude' : 'Codex') : waits[row.why];
    const presets = batches.map((batch, i) => {
        const node = button('batch', i, '', () => preview(i));
        const [claude, codex] = batch.limits;
        const amounts = el('span', '', 'budget-pair');
        amounts.append(el('span', 'Claude $' + claude), el('span', 'Codex $' + codex));
        node.append(el('b', options[i][0]), amounts);
        $('.budget-options').append(node);
        return node;
    });
    function preview(index) {
        const batch = batches[index];
        presets.forEach((node, i) => node.setAttribute('aria-pressed', String(index === i)));
        $('[data-batch-metrics]').textContent = say(
            '首批 ' + batch.starts + ' 項任務 · 最多預留 ' + batch.reserve + ' 美元',
            batch.starts + ' tickets · up to US$' + batch.reserve + ' reserved');
        $('[data-batch-reason]').textContent = options[index][1];
        const rows = batch.rows.map((item, i) => {
            const tr = el('tr');
            tr.dataset.job = item.id;
            const label = el('th', names[item.id]);
            label.scope = 'row';
            const original = result(batches[0].rows[i]);
            const next = result(item);
            const final = el('td', next);
            if (original !== next) {
                final.className = 'changed';
                final.prepend(el('span', '→ '));
            }
            tr.append(label, el('td', original), final);
            return tr;
        });
        $('.batch-table tbody').replaceChildren(...rows);
    }
    preview(1);
    $('.budget-lab').hidden = false;

    // A read marker belongs to the viewer, never to a ticket. The open
    // decisions always come from the recorded state, even after a read.
    function catchUp() {
        const examples = cases.filter(c => c.recap);
        const read = new Set();
        const panel = $('.recap-detail');
        const status = $('.recap-foot [role=status]');
        const state = c => c.steps[c.recap.at];
        const pending = c => state(c).permission === 'asking' || state(c).check === 'parked';
        const unread = c => !read.has(c.id);
        const groups = [
            ['unread', say('未讀進度', 'Unread progress'), unread],
            ['recovered', say('失敗或中斷後已整合', 'Integrated after a setback'), c => unread(c) && c.recap.counts.recovered > 0],
            ['pending', say('等你處理', 'Needs you'), pending],
        ];
        const filters = new Map(), goals = new Map();
        let active = 'unread', selected;
        for (const [id, label] of groups) {
            const filter = button('recapFilter', id, label, () => {
                active = id;
                render();
            });
            filter.append(el('b'));
            filters.set(id, filter);
            $('.recap-filters').append(filter);
        }
        for (const c of examples) {
            const row = button('recapGoal', c.id, '', () => {
                selected = c;
                render();
                showDetail();
            });
            const total = c.goal.tickets.length;
            const count = c.recap.counts.integrated;
            const meter = el('span', '', 'recap-ticks');
            meter.setAttribute('aria-hidden', 'true');
            for (let i = 0; i < total; i++) meter.append(el('i', '', i < count ? 'done' : ''));
            const fraction = count + '/' + total;
            const progress = say('已整合 ' + fraction, fraction + ' integrated');
            row.append(el('strong', c.label), el('span'), meter, el('small', progress));
            goals.set(c, row);
            $('.recap-goals').append(row);
        }

        function showDetail() {
            // Firefox can focus a partially visible panel without revealing
            // its actions. Keep the decision and its effect in view together.
            panel.focus({ preventScroll: true });
            if (panel.getBoundingClientRect().top < parseFloat(getComputedStyle(panel).scrollMarginTop)
                || status.getBoundingClientRect().bottom > window.innerHeight) {
                panel.scrollIntoView({ block: 'center', behavior: 'instant' });
            }
        }

        function render(marked) {
            let visible;
            for (const [id, , include] of groups) {
                const matching = examples.filter(include);
                const filter = filters.get(id);
                filter.lastChild.textContent = matching.length;
                filter.setAttribute('aria-pressed', String(active === id));
                if (active === id) visible = matching;
            }
            if (!visible.includes(selected)) selected = visible[0];
            for (const [c, row] of goals) {
                row.hidden = !visible.includes(c);
                row.setAttribute('aria-pressed', String(c === selected));
                row.children[1].textContent = unread(c) ? say('未讀', 'Unread') : say('已讀', 'Read');
            }
            $('.recap-goals').hidden = !selected;
            panel.replaceChildren();
            const ack = marked ? say(marked.label + '的進度已標示為已讀。', marked.label + ' marked as read. ') : '';
            if (!selected) {
                panel.append(el('h3', say('這裡沒有未讀進度', 'No unread progress here')),
                    el('p', say('選「等你處理」，就能查看還沒解決的問題。', 'Choose “Needs you” to see open decisions.')));
                status.textContent = ack + say('已讀標記不會變更任務狀態。', 'Read markers leave ticket states unchanged.');
                return;
            }
            const c = selected;
            const { updated, recovered } = c.recap.counts;
            const asking = state(c).permission === 'asking';
            const check = recovered ? say('重試後已整合', 'Integrated after retry') : labels.parked;
            const permission = asking ? labels.asking : log[c.recap.at.split(',').find(a => a !== 'retry')];
            const row = (id, detail, needsYou) => {
                const line = el('li');
                line.append(el('span', c.goal.tickets.find(t => t.id === id).title),
                    el('b', detail, needsYou ? 'needs-you' : ''));
                return line;
            };
            const list = el('ul');
            list.append(row('check', check, !recovered), row('permission', permission, asking));
            const count = say('這次更新了 ' + updated + ' 項任務', updated + ' tickets updated');
            panel.append(el('p', c.label + ' · ' + count), el('h3', c.goal.title), list);
            const result = asking ? say('重試成功的任務已整合，另一項仍在等你核准。', 'The retry succeeded. A different ticket still needs approval.')
                : !recovered ? say('驗收失敗的任務還沒重試。', 'The failed check still needs a retry.')
                    : say('所有任務都已整合，成果尚未套用。', 'All tickets are integrated. The result has yet to be applied.');
            status.textContent = ack + result;
            if (unread(c)) {
                panel.append(button('recapRead', c.id, say('標示為已讀', 'Mark as read'), () => {
                    read.add(c.id);
                    if (pending(c)) active = 'pending';
                    render(c);
                    showDetail();
                }));
            } else {
                panel.append(el('p', say('已讀 · 任務狀態不變', 'Read · ticket states unchanged')));
            }
        }
        $('[data-recap-reset]').onclick = () => {
            read.clear();
            active = 'unread';
            selected = examples[0];
            render();
            filters.get(active).focus();
        };
        render();
        $('.recap-lab').hidden = false;
    }
    catchUp();

    function fromAddress() {
        if (location.hash === '#allocation' || location.hash === '#catch-up') {
            if (!current) choose(cases[0]);
            language.hash = location.hash;
            return;
        }
        const project = cases.find(c => c.id === location.hash.slice(1));
        if (location.hash !== '#mainContent' || !current) choose(project ?? cases[0]);
    }
    fromAddress();
    window.addEventListener('hashchange', fromAddress);
    $('#lab').hidden = editor.hidden = $('.take-files').hidden = shortcut.hidden = false;
    $('.origin p').prepend('Aixlarity ' + version + ' · ');
})();
