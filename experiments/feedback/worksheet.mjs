// A single file that also works from disk. The participant keeps their
// observations. No executable script, form action, remote font or study link.
export function worksheet(lang) {
    const t = (tw, en) => lang === 'zh-TW' ? tw : en;
    const title = t('同一項任務，兩次試用', 'Two tools, one task');
    function field(label, chars = 12, options = '') {
        return `<label>${label}<input type="text" maxlength="${chars}" autocomplete="off" spellcheck="false" ${options}></label>`;
    }
    function choices(name, label, answers) {
        return `<fieldset><legend>${label}</legend><div class="options">${answers.map((answer, i) =>
            `<label><input type="radio" name="${name}" value="${i}">${answer}</label>`).join('')}</div></fieldset>`;
    }
    function trial(id, label) {
        const clarity = t(['看得出來', '有時', '看不出來', '沒遇到'], ['Yes', 'Sometimes', 'No', 'N/A']);
        return `<section class="trial" aria-labelledby="title-${id}">
<h3 id="title-${id}"><b>${id}</b>${label}</h3>
${field(t('工具和版本', 'Tool and version'), 21)}
<div class="pair">${field(t('總時間（分鐘）', 'Minutes elapsed'), 7, 'inputmode="numeric"')}${field(t('實際費用與幣別', 'Cost and currency'), 10)}</div>
${choices(id + '-progress', t('能看出各代理在做什麼嗎？', 'Could you tell what each agent was doing?'), clarity)}
${choices(id + '-action', t('能看出何時需要自己介入嗎？', 'Could you tell when to step in?'), clarity)}
${field(t('最先需要你處理的事（可留白）', 'First thing that needed you (optional)'), 21)}
${choices(id + '-result', t('符合事先約定的驗收條件嗎？', 'Did it meet your acceptance criteria?'),
            t(['符合', '需自行修正', '未完成', '無法開始'], ['Yes', 'After fixes', 'Unfinished', 'Blocked']))}
${choices(id + '-score', t('滿意度（1 最低，5 最高）', 'Satisfaction (1 lowest, 5 highest)'), ['1', '2', '3', '4', '5'])}
</section>`;
    }
    return `<!doctype html>
<html lang="${lang}">
<head>
<meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; form-action 'none'; base-uri 'none'">
<meta name="referrer" content="no-referrer">
<meta name="description" content="${t('列印或離線填寫兩次試用的紀錄，比較代理進度、介入時機與驗收結果。', 'A private printable sheet for checking progress, intervention and outcomes when trying two tools on the same task.')}">
<meta name="viewport" content="width=device-width,initial-scale=1">
<meta name="robots" content="noindex">
<title>${title} · Aixlarity</title>
<script type="application/ld+json">${JSON.stringify({ '@context': 'https://schema.org', '@type': 'DigitalDocument', name: title, inLanguage: lang })}</script>
<style>
* { box-sizing:border-box }
body { margin:0; background:#edf3f3; color:#12263c; font:16px/1.5 system-ui,sans-serif }
main { width:min(960px,100%); margin:0 auto; padding:clamp(16px,4vw,42px); background:white }
header { border-top:4px solid #00786f; padding-top:14px }
header b,h2 { color:#00695f }
h1 { margin:4px 0; font-size:clamp(26px,4vw,38px); line-height:1.18; letter-spacing:-.025em }
h2 { font-size:1.17em; margin:1.15em 0 .25em }
p { margin:.25em 0 .65em }
header p,footer { color:#40576a }
.pair,.trials { display:grid; grid-template-columns:repeat(2,minmax(0,1fr)); gap:1em }
h3 { margin:0 0 .6em; display:flex; gap:.55em; align-items:center }
h3 b { display:inline-grid; place-items:center; width:1.8em; height:1.8em; color:white; background:#00695f; border-radius:50% }
.trial { border:1px solid #a3b9bd; border-radius:10px; padding:1em; min-width:0 }
label,legend { display:block; min-width:0; font-weight:580 }
input { font:inherit; font-weight:400; accent-color:#00786f; color:inherit }
input[type=text] { display:block; width:100%; margin:.3em 0 .7em; background:#f5f9f9; padding:.4em; border:1px solid #758e96; border-radius:4px }
input:focus-visible { outline:3px solid #00695f; outline-offset:2px }
input[type=radio] { margin:0 .32em 0 0; flex:none; width:1em; height:1em }
fieldset,legend { border:0; padding:0; min-width:0; margin:0 }
fieldset + fieldset { margin-top:.65em; padding-top:.2em }
.options { display:flex; flex-wrap:wrap; align-items:center; gap:0 .85em }
.options label { display:flex; align-items:center; cursor:pointer; min-height:40px; font-weight:400 }
footer { margin-top:1.2em; padding-top:.8em; border-top:1px solid #b6c8ca; font-size:.9em }
@media screen and (max-width:800px) { .trials { grid-template-columns:minmax(0,1fr) } }
@media screen and (max-width:470px) { .pair { grid-template-columns:minmax(0,1fr); gap:0 } .trial { padding:.8em } }
@page { margin:12mm }
@media print {
 body { font-size:10pt; background:white; line-height:1.3 }
 main { width:100%; padding:0 }
 h1 { font-size:21pt } h2 { margin-top:.8em } h3 { margin-bottom:.3em }
 h3 b { color:#00695f; border:1px solid currentColor; background:white }
 header { padding-top:6pt }
 .trial { padding:9pt }
 .pair,.trials { gap:10pt }
 input[type=text] { background:white; padding:.25em; margin:.18em 0 .52em; height:2.35em; font-size:9pt }
 .options { gap:0 .65em; font-size:9pt }
 .options label { min-height:20pt }
 fieldset + fieldset { margin-top:.4em }
}
</style>
</head>
<body><main>
<header><b>Aixlarity · ${t('個人試用紀錄', 'Personal worksheet')}</b>
<h1>${title}</h1>
<p>${t('這份紀錄由你保管。可離線填寫或列印，不會傳送資料。請勿填入姓名、程式碼、金鑰或專案名稱。',
            'For your own use. Fill this in offline or print it. Nothing is sent. Leave out names, code, keys and project details.')}</p></header>
<h2>${t('1　先訂好相同的條件', '1　Set the conditions in advance')}</h2>
<p>${t('使用自己有權修改的專案，從相同的乾淨複本開始。例如，驗收時同一張折價券只能用一次。',
            'Start with separate, clean copies of a project you may change. For example, a coupon must work only once.')}</p>
${field(t('怎樣算完成？寫下一項可重複的檢查。', 'What counts as done? Write down one repeatable check.'), 48)}
<div class="pair">${field(t('每次時間上限（分鐘）', 'Time limit per run in minutes'), 7, 'inputmode="numeric"')}${field(t('每次費用上限與幣別', 'Spending limit and currency per run'), 12)}</div>
<h2>${t('2　分別記下兩次試用的結果', '2　Record each run separately')}</h2>
<p>${t('先決定試用順序。使用相同的指示、權限和驗收方式。保留卡住或中途放棄的結果。費用不明請留白。',
            'Choose the order first. Use the same instructions, permissions and criteria. Include stalled attempts. Leave unknown costs blank.')}</p>
<div class="trials">${trial('A', t('第一次', 'First run'))}${trial('B', t('第二次', 'Second run'))}</div>
<h2>${t('3　回頭看這項任務', '3　Reflect on the task')}</h2>
${choices('choice', t('如果條件相近，下次會選哪一款？', 'If the conditions were similar, which would you use next time?'),
            t(['A', 'B', '平手', '都不選', '還不確定', '無法比較'], ['A', 'B', 'Tie', 'Neither', 'Unsure', 'Cannot compare']))}
<footer>${t('用瀏覽器列印或另存為 PDF，關閉前請自行保存。這張表不會送出回覆。若要分享，請另外填寫自願回饋表，保留這份紀錄即可。',
            'Use your browser to print or save a PDF before closing. Keep this sheet private. To share your experience, use the separate voluntary feedback form.')}</footer>
</main></body>
</html>
`;
}
