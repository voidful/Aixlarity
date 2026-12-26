// The web exercise and the downloaded GoalSpec must describe the same work.
// Each file contains one line. The check compares that whole line with the
// localized expected result, including amounts, timing and punctuation.
import { pathToFileURL } from 'node:url';

const record = (zhTitle, enTitle, zhText, enText) => ({
	title: [zhTitle, enTitle], text: [zhText, enText],
});

const examples = [
	{
		id: 'shop',
		label: ['網路商店', 'Online shop'],
		title: ['核對茶飲訂單的結帳明細', 'Check a tea order before checkout'],
		brief: [
			'紅茶每杯 120 元，買兩杯折 40 元，收據要列出小計 240 元和應付金額 200 元。',
			'Show two teas at NT$120 each, a subtotal of NT$240, a discount of NT$40 and a total of NT$200.',
		],
		permission: [
			'要允許代理統計優惠說明的行數，方便預留收據版面，還是略過這項檢查？',
			'Allow a line count to reserve space for the discount on the receipt, or skip this optional check?',
		],
		issue: [
			'第一版只算了一杯紅茶，重試時會把兩杯的小計改為 240 元。',
			'The first subtotal counted just one tea. Retry to include both cups for NT$240.',
		],
		miss: ['紅茶小計 120 元', 'Tea subtotal NT$120'],
		source: record('整理訂單品項', 'List the order items',
			'紅茶 2 杯，每杯 120 元', 'Two cups of tea at NT$120 each'),
		permissionTicket: record('整理優惠說明', 'Draft the discount terms',
			'紅茶買兩杯，每筆訂單折 40 元', 'Save NT$40 per order with two teas'),
		check: record('計算兩杯的小計', 'Calculate the subtotal for two cups',
			'紅茶 2 杯 × 120 元，小計 240 元', '2 teas × NT$120 = NT$240'),
		join: record('列出折抵金額', 'Add the savings line',
			'雙杯優惠折抵 40 元', 'Two-cup discount of NT$40'),
		finish: record('產生收據', 'Prepare the receipt',
			'紅茶 2 杯，小計 240 元，折抵 40 元，應付 200 元', '2 teas · NT$240 subtotal · NT$40 off · NT$200 due'),
	},
	{
		id: 'transit',
		label: ['公車提醒', 'Bus alerts'],
		title: ['設定上班前的公車提醒', 'Schedule a morning bus alert'],
		brief: [
			'307 路公車預計 08:40 到站，提前 5 分鐘顯示提醒，並在畫面上標明往板橋。',
			'Show an alert at 08:35 for bus 307 arriving at 08:40. Include the destination, Banqiao.',
		],
		permission: [
			'要允許代理統計站牌說明的行數，方便安排小螢幕版面，還是直接使用原稿？',
			'Allow a line count to help fit the stop details on a small display, or keep the draft as is?',
		],
		issue: [
			'第一版把到站時間當成提醒時間，重試時會提前 5 分鐘，改為 08:35。',
			'The alert used the arrival time. Retry to move the alert five minutes earlier to 08:35.',
		],
		miss: ['08:40 提醒搭車', 'Alert at 08:40'],
		source: record('整理公車時刻', 'Read the timetable',
			'307 路公車 08:40 到站，提前 5 分鐘提醒', 'Bus 307 arrives at 08:40 with a five-minute alert'),
		permissionTicket: record('整理站牌資料', 'Prepare stop details',
			'臺北車站，往板橋方向', 'Taipei Main Station, toward Banqiao'),
		check: record('推算提醒時間', 'Calculate the alert time',
			'08:35 提醒搭車，距到站還有 5 分鐘', 'Alert at 08:35, five minutes before arrival'),
		join: record('標示搭車方向', 'Label the destination',
			'請在臺北車站往板橋的站牌候車', 'Use the Banqiao stop at Taipei Main Station'),
		finish: record('組合到站提醒', 'Assemble the alert',
			'08:35 提醒，307 路往板橋，預計 08:40 抵達臺北車站', '08:35 alert · 307 to Banqiao · Taipei Main Station at 08:40'),
	},
	{
		id: 'notes',
		label: ['離線筆記', 'Offline notes'],
		title: ['合併兩份離線筆記', 'Merge two offline notes'],
		brief: [
			'合併兩份行前清單，保留護照和雨傘，再把原稿標為手機版與電腦版。',
			'Keep both the passport and umbrella in the packing list and label the originals by device.',
		],
		permission: [
			'要允許代理統計裝置標籤的行數，方便檢查顯示空間，還是略過統計？',
			'Allow a line count to estimate space for the device labels, or skip the count?',
		],
		issue: [
			'第一版只保留手機上的護照，重試時會補回電腦版的雨傘。',
			'The merge only kept the passport from the phone. Retry to bring back the umbrella from the laptop.',
		],
		miss: ['行前清單只有護照', 'Packing list with passport only'],
		source: record('比對兩份行前清單', 'Compare both packing lists',
			'手機版新增護照，電腦版新增雨傘', 'The phone added a passport and the laptop added an umbrella'),
		permissionTicket: record('擬定版本名稱', 'Draft version names',
			'在原稿名稱後加上裝置名稱', 'Add the device name after the original title'),
		check: record('合併兩邊新增的項目', 'Merge entries from both devices',
			'合併後保留護照、雨傘', 'Keep the passport and umbrella'),
		join: record('為兩份原稿加上標籤', 'Label the original drafts',
			'行前清單（手機版）、行前清單（電腦版）', 'Packing list (phone) and Packing list (laptop)'),
		finish: record('產生合併摘要', 'Summarize the merge',
			'行前清單保留護照與雨傘，原稿分為手機版、電腦版', 'Passport and umbrella retained · originals labeled phone and laptop'),
	},
	{
		id: 'audio',
		label: ['訪談字幕', 'Interview captions'],
		title: ['校對雙人訪談的字幕時間', 'Check caption timing for two speakers'],
		brief: [
			'主持人說到第 2 秒，來賓接著說到第 5 秒。字幕須標出兩位說話者，時間不可重疊。',
			'Label the host and guest. Show the host from 0 to 2 seconds and the guest from 2 to 5 with no overlap.',
		],
		permission: [
			'要允許代理統計說話者標籤的行數，協助安排字幕位置，還是略過統計？',
			'Allow a line count to plan space for speaker labels, or skip this optional check?',
		],
		issue: [
			'第一版讓兩段字幕重疊了 1 秒，重試時會把第二段的起點移到第 2 秒。',
			'The captions overlapped by one second. Retry to start the second caption at 2 seconds.',
		],
		miss: ['第一段 0–2 秒，第二段 1–5 秒', 'First cue 0–2 s, second cue 1–5 s'],
		source: record('整理訪談時間點', 'Mark both speech segments',
			'0 秒開始，2 秒換人，5 秒結束', 'Start at 0 s, switch speakers at 2 s, end at 5 s'),
		permissionTicket: record('擬定說話者標籤', 'Draft speaker labels',
			'第一位是主持人，第二位是來賓', 'The host speaks first and the guest speaks second'),
		check: record('排除字幕重疊', 'Remove overlapping captions',
			'第一段 0–2 秒，第二段 2–5 秒', 'First cue 0–2 s, second cue 2–5 s'),
		join: record('標示對話角色', 'Attribute each line',
			'主持人「早安！」來賓「大家好！」', 'Host “Good morning!” Guest “Hello, everyone!”'),
		finish: record('產生字幕預覽', 'Build a caption preview',
			'0–2 秒 主持人「早安！」／2–5 秒 來賓「大家好！」', '0–2 s Host “Good morning!” · 2–5 s Guest “Hello, everyone!”'),
	},
	{
		id: 'archive',
		label: ['地方典藏', 'Local archive'],
		title: ['整理老街照片的典藏資料', 'Catalog a historic street photo'],
		brief: [
			'為 1986 年拍攝的老街照片建檔，保留完整編號 P007，並在圖說標示地方文史館。',
			'Catalog a 1986 street photo under its full ID, P007, and credit the local history museum.',
		],
		permission: [
			'要允許代理統計來源說明的行數，方便預估展卡大小，還是略過統計？',
			'Allow a line count to size the credit on an exhibit card, or skip the count?',
		],
		issue: [
			'第一版把編號 P007 縮成 P7，重試時會補回前面的兩個零。',
			'The catalog shortened P007 to P7. Retry to restore both leading zeros.',
		],
		miss: ['P7 老街照片，1986 年', 'P7 Street photo, 1986'],
		source: record('抄錄原始照片編號', 'Transcribe the photo record',
			'原始編號 P007，1986 年拍攝的老街照片', 'Photo P007 shows the old street in 1986'),
		permissionTicket: record('整理館藏來源', 'Collect the source credit',
			'照片由地方文史館提供', 'Image provided by the local history museum'),
		check: record('保留原始編號格式', 'Preserve the full catalog ID',
			'P007 老街照片，1986 年', 'P007 Street photo, 1986'),
		join: record('撰寫展卡署名', 'Prepare the exhibit credit',
			'圖片來源為地方文史館', 'Courtesy of the local history museum'),
		finish: record('完成照片展卡', 'Assemble the exhibit card',
			'P007 老街照片，1986 年，地方文史館提供', 'P007 · Street photo, 1986 · Courtesy of the local history museum'),
	},
	{
		id: 'access',
		label: ['鍵盤導覽', 'Keyboard access'],
		title: ['檢查搜尋頁的鍵盤操作', 'Check keyboard navigation on a search page'],
		brief: [
			'Tab 鍵須依序移到搜尋、篩選和結果，按 Esc 關閉篩選面板後，焦點須回到篩選按鈕。',
			'Tab through Search, Filters and Results in order. Escape must close the panel and return focus to Filters.',
		],
		permission: [
			'要允許代理統計快速鍵說明的行數，方便安排提示區，還是略過統計？',
			'Allow a line count to size the keyboard help area, or skip the count?',
		],
		issue: [
			'第一版從搜尋直接跳到結果，重試時會把篩選按鈕加回 Tab 順序。',
			'Tab went straight from Search to Results. Retry to put Filters back in the sequence.',
		],
		miss: ['搜尋 → 結果', 'Search → Results'],
		source: record('列出可操作的元件', 'List the controls',
			'搜尋欄位、篩選按鈕、搜尋結果', 'Search field, Filters button and Results list'),
		permissionTicket: record('撰寫快速鍵說明', 'Draft keyboard help',
			'按 Esc 關閉篩選面板', 'Press Escape to close the filter panel'),
		check: record('核對 Tab 順序', 'Check the Tab sequence',
			'搜尋 → 篩選 → 結果', 'Search → Filters → Results'),
		join: record('記錄關閉面板後的焦點', 'Specify where focus returns',
			'按 Esc 關閉面板後，焦點回到篩選按鈕', 'Escape closes the panel and returns focus to Filters'),
		finish: record('整理鍵盤操作驗收步驟', 'Prepare the keyboard test steps',
			'Tab 順序為搜尋、篩選、結果。按 Esc 關閉面板後，焦點回到篩選按鈕。', 'Tab through Search, Filters and Results. Escape closes the panel and returns focus to Filters.'),
	},
];

// Keep the same small vocabulary as verify.py. A newline would start a
// second instruction and a single quote would end the shell literal.
function singleLine(text) {
	const plain = text.replace(/NT\$(?=[0-9])/g, 'NT');
	if (!/^[A-Za-z0-9一-鿿][A-Za-z0-9一-鿿 !(),.:=·×–“”→、。「」！（），／-]*$/u.test(plain)) {
		throw new Error('Unsafe exercise text');
	}
	return text;
}

function scenario(example, lang) {
	const i = lang === 'zh-Hant' ? 0 : 1;
	if (!/^[a-z]+$/.test(example.id)) throw new Error('Invalid exercise folder');
	const file = id => `demo/${example.id}/${id}.txt`;

	function ticket(id, entry, depends_on, delay) {
		const path = file(id);
		const target = singleLine(entry.text[i]);
		const steps = depends_on.map(other => `read ${file(other)}`);
		steps.push(`sleep ${delay}`);
		// One try parks the incorrect first draft. [again] runs on a manual
		// retry. [2] would need a second automatic attempt.
		const retry = id === 'check' ? '[again] ' : '';
		if (retry) steps.push(`write ${path} ${singleLine(example.miss[i])}`);
		steps.push(`${retry}write ${path} ${target}`);
		// FakeExecutor displays the optional question but never runs wc.
		// Either answer resumes here, so no required output depends on it.
		if (id === 'permission') steps.push(`ask wc -l ${path}`);
		return {
			id, title: entry.title[i], depends_on,
			instructions: steps.join('\n'),
			mandate: { write: [path] },
			// -F treats punctuation literally and -x rejects partial matches.
			checks: [{ name: target, run: `grep -Fx '${target}' ${path}` }],
		};
	}

	return {
		id: example.id, lang,
		label: example.label[i], brief: example.brief[i],
		permission: example.permission[i], issue: example.issue[i],
		goal: {
			title: example.title[i], executor: 'fake', limits: { workers: 3, tries: 1 },
			tickets: [
				ticket('source', example.source, [], 600),
				ticket('permission', example.permissionTicket, [], 750),
				ticket('check', example.check, ['source'], 450),
				ticket('join', example.join, ['permission'], 500),
				ticket('finish', example.finish, ['check', 'join'], 600),
			],
		},
	};
}

export const scenarios = examples.flatMap(example => ['zh-Hant', 'en'].map(lang => scenario(example, lang)));

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
	console.log(JSON.stringify(scenarios));
}
