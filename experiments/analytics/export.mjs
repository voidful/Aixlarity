// Read one week of aggregate GA4 data. The OAuth token exists only in the
// calling process and is sent only to the official Analytics Data endpoint.
import { pathToFileURL } from 'node:url';
import { fromApi, query } from './report.mjs';

export async function exportWeek(property, token, send = fetch) {
    if (!/^[1-9]\d{3,15}$/.test(property ?? '') || !token || /\s/.test(token)) {
        throw Error('請提供 GA4 資源編號，並在環境變數 GA4_ACCESS_TOKEN 設定有讀取權限的短期憑證。');
    }
    const result = await send('https://analyticsdata.googleapis.com/v1beta/properties/' + property + ':runReport', {
        method: 'POST', redirect: 'error', signal: AbortSignal.timeout(30000),
        headers: { 'Content-Type': 'application/json', Authorization: 'Bearer ' + token },
        body: JSON.stringify(query),
    });
    if (!result.ok) {
        const detail = result.status === 400 ? '請核對六個事件自訂維度。' :
            [401, 403].includes(result.status) ? '請核對權限、憑證和 Analytics Data API 是否已啟用。' : '請稍後再試。';
        throw Error('Google Analytics 查詢失敗（HTTP ' + result.status + '）。' + detail);
    }
    const data = await result.json();
    const checked = fromApi(data);
    if (checked.excluded) throw Error('出現未定義的事件或欄位，請先核對 GA4 事件設定。');
    return {
        dimensionHeaders: query.dimensions, metricHeaders: query.metrics,
        rowCount: checked.rows.length, metadata: { subjectToThresholding: checked.thresholded },
        rows: checked.rows.map(({ name, surface, page, lang, step, pain, need, n }) => ({
            dimensionValues: [name, surface, page, lang, step, pain, need].map(value => ({ value })),
            metricValues: [{ value: String(n) }],
        })),
    };
}
if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
    try {
        const data = await exportWeek(process.argv[2], process.env.GA4_ACCESS_TOKEN);
        console.log(JSON.stringify(data));
    } catch (error) {
        console.error(/^(請|Google Analytics|出現|只取得)/.test(error.message) ? error.message :
            '無法讀取 GA4 彙整報表。請檢查網路和資源設定。');
        process.exitCode = 1;
    }
}
