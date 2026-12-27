import schema from './feedback.js';

// An organizer's local reading aid. Do not copy identifiers or raw answers
// into it. Report the whole reviewed cohort before looking for trouble spots.
export function studySummary(report, language) {
    const zh = language === 'zh-TW';
    const t = (tw, en) => zh ? tw : en;
    const { goal, review, intake, reviewed, coordination } = report;
    const { n, paired, topAndPreferred } = reviewed;
    const lines = [
        t('實際任務回饋 · 本機摘要', 'Real tasks · Local summary'),
        t(`已核對 ${n} 人，目標 ${goal.target} 人。同一任務有比較經驗的共 ${paired} 人。`,
            `${n} people verified against a target of ${goal.target}. ${paired} compared tools on the same task.`),
        t(`同時給滿分、評分高於另一款工具，且明確首選 Aixlarity 的有 ${topAndPreferred} 人。`,
            `${topAndPreferred} rated Aixlarity 5/5, rated the alternative lower and explicitly preferred Aixlarity.`),
        t(`尚未核對 ${review.unconfirmedReceipts} 份，核對紀錄失效 ${review.stale} 份，身分或回覆有爭議 ${review.disputedPeople} 人。`,
            `${review.unconfirmedReceipts} unconfirmed receipts, ${review.stale} stale reviews, ${review.disputedPeople} disputed participants.`),
        t(`已排除示範 ${intake.demo} 份、模擬 ${intake.simulation} 份和無效回覆 ${intake.invalid} 份。`,
            `Excluded ${intake.demo} demos, ${intake.simulation} simulations and ${intake.invalid} invalid responses.`),
    ];
    if (!n) {
        lines.push(t('尚無已核對的參與者，無法判斷滿意度。', 'No verified participants yet. Satisfaction is unknown.'));
        return lines.join('\n');
    }
    const { unpaired = 0, belowFive = 0, equalFive = 0, otherChoice = 0 } = coordination.comparison;
    lines.push('',
        t('每人只列入第一個符合的項目', 'Each person counts in the first applicable group'),
        t(`沒有同一任務比較經驗 · ${unpaired}`, `No same-task comparison · ${unpaired}`),
        t(`有比較，給 Aixlarity 未滿 5 分 · ${belowFive}`, `Compared, rated Aixlarity below 5 · ${belowFive}`),
        t(`兩款都給 5 分 · ${equalFive}`, `Rated both 5/5 · ${equalFive}`),
        t(`Aixlarity 得 5 分且較高，未明確首選 · ${otherChoice}`, `Rated Aixlarity 5/5 and higher, without explicit preference · ${otherChoice}`),
        t(`滿分、較高且首選 · ${topAndPreferred}`, `Top score, higher and preferred · ${topAndPreferred}`));
    const ratio = item => item.applicable ? `${item.unclear}/${item.applicable}` : t('沒有適用的回覆', 'No applicable answers');
    const describe = row => t(
        `看不清楚代理進度 ${ratio(row.progress)}，不確定何時介入 ${ratio(row.action)}，未能開始或中途停止 ${row.stoppedOrBlocked}/${row.n}`,
        `Unclear progress ${ratio(row.progress)}, unclear when to intervene ${ratio(row.action)}, blocked or stopped ${row.stoppedOrBlocked}/${row.n}`);
    lines.push('',
        t('協作過程 · 前兩項含「有時看得出來」，分母排除「沒遇到這種情況」',
            'Coordination · The first two measures include “Sometimes” and exclude “Did not come up” from the denominator'),
        describe(coordination));
    const scenarios = coordination.scenarios.filter(row => row.n >= 5);
    if (scenarios.length) {
        lines.push('', t('依看不清楚進度或介入時機的人數排序，僅列出至少 5 人的組合',
            'Product and task groups of at least five, ordered by people who struggled with either question'));
        const choice = (key, value) => schema.questions[key][3].find(([id]) => id === value)[zh ? 2 : 1];
        for (const row of scenarios) {
            lines.push(`• ${choice('domain', row.domain)} · ${choice('task', row.task)} · ${row.eitherUnclear}/${row.n}`,
                `  ${describe(row)}`);
        }
    }
    lines.push('', goal.met ? t('這一輪經核對的參與者達到目標。', 'The reviewed cohort met the target.')
        : t('這一輪尚未達到目標。', 'This cohort has not met the target.'));
    if (!goal.singleBuild) lines.push(t('這些結果無法歸於單一發行版。', 'These results cannot be attributed to a single release.'));
    else lines.push(t(`核對的版本 · ${goal.singleBuild}`, `Reviewed build · ${goal.singleBuild}`));
    lines.push(t('結果只涵蓋本輪參與者。請勿據此推論全球偏好或公開小樣本明細。',
        'Results describe this cohort only. Do not infer global preferences or publish small groups.'));
    return lines.join('\n');
}
