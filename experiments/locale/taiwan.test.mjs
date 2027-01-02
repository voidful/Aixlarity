import { test } from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { matchesReport } from '../scenarios/count.mjs';
import { issues, original, reviewLine } from './taiwan.mjs';

test('Chinese UI, docs, packaging and agent handoffs are checked', () => {
	for (const path of [
		'crates/aixlarity-cli/ui/zh.js', 'crates/aixlarity-cli/ui/zh-json.js', 'crates/aixlarity-cli/src/help.rs',
		'crates/aixlarity-core/src/locale.rs', 'docs/chapters/faq.html',
		'docs/chapters/en/home.html', 'docs/build.mjs', 'mobile/store/metadata.json',
		'mobile/lib/dashboard.dart', 'cloud/src/pages.ts', 'packaging/windows/install.ps1',
		'crates/aixlarity-core/src/oversight/context.rs', 'crates/aixlarity-cli/ui/deliveries.js',
		'crates/aixlarity-cli/ui/oversight.js', 'crates/aixlarity-cli/ui/zh-program.js',
		'packaging/linux/aixlarity.desktop', 'packaging/macos/zh-Hant.lproj/Localizable.strings',
		'.github/ISSUE_TEMPLATE/feedback.yml', 'README.md', 'experiments/feedback/index.html',
	]) assert.ok(original(path), path);
	for (const path of [
		'packaging/macos/Aixlarity.icns',
		'docs/install.sh', 'docs/en/many-agents/index.html', 'docs/index.html',
		'docs/llms-full.txt', 'docs/feedback/index.html', 'experiments/try/runs.json',
		'experiments/desktop/collaboration-500.json', 'experiments/locale/taiwan.test.mjs',
	]) assert.ok(!original(path), path);
});

test('Linux menus check Taiwan and fallback text while preserving other locales', () => {
	const path = 'packaging/linux/aixlarity.desktop';
	assert.ok(reviewLine(path, 'Name[zh_TW]=空白視窗'));
	assert.ok(reviewLine(path, 'Comment[zh_TW.UTF-8]=開啟專案'));
	assert.ok(reviewLine(path, 'Name=開啟專案'));
	assert.ok(!reviewLine(path, 'Name[zh_CN]=新建空窗口'));
	assert.ok(!reviewLine(path, 'Name[ja]=新しい空のウィンドウ'));
	const menu = readFileSync(new URL('../../' + path, import.meta.url), 'utf8');
	assert.match(menu, /^Comment\[zh_TW\]=.*多個 AI 代理.*分工/m);
	assert.match(menu, /^Exec=aixlarity app$/m);
});

test('Taiwan suggestions name the term and give a useful alternative', () => {
	for (const [text, expected] of [
		['在線代理', '已連線'], ['用戶設定', '使用者'], ['默認模型', '預設'],
		['代碼審查', '程式碼'], ['文件夾', '資料夾'], ['編寫代碼', '程式碼'],
		['服務器', '伺服器'], ['查看信息', '訊息'], ['下拉菜單', '選單'],
		['鍵盤快捷鍵', '快速鍵'], ['API 密鑰', '金鑰'], ['觸發限流', '用量受限'],
		['貼上 API key 就能用', 'API 金鑰'], ['API Key 會寫進檔案嗎？', 'API 金鑰'],
		['貼上 API 金鑰 就能用', '直接接中文'], ['API 金鑰 會不會寫進檔案', '直接接中文'],
		['打開專案', '開啟'], ['打開 Aixlarity', '開啟'], ['只讀連結', '唯讀'],
		['遠程控制', '遠端'], ['桌面端', '電腦端'],
		['安裝包', '安裝套件'], ['提交反馈', '回饋'], ['启动代理', '簡體字'],
		['播放音頻', '音訊'], ['安裝教程', '教學'], ['私隱政策', '隱私權'],
		['程式碼質素', '品質'], ['背景線程', '執行緒'],
	]) assert.ok(issues(text).some(({ hint }) => hint.includes(expected)), text);
});

test('ordinary words, code identifiers, restaurant menus and science keep their meaning', () => {
	for (const text of [
		'錯誤代碼、結束代碼、隨機回覆代碼、商品代碼、代碼相同',
		'在伺服器和用戶端都通過檢查', '點餐前先看菜單', '在線性代數中',
		'請選「強制打開」', '拷貝項目到檔案夾', '打開便當盒', '網頁只讀取事先產生的結果', '連線程式',
		'在線上查看進度', '全文檔案', '物理量中的質量', '對照資料的關聯性',
		'工作區的程式碼審查', '把服務移到本機，手動啟動檢查。', 'task.user_id',
		'貼上 API 金鑰就能用', 'API 金鑰會不會寫進檔案', 'API 金鑰 (API key)', '| API 金鑰 | 使用方式 |',
		"'Use an API key': '使用 API 金鑰'", '環境變數 OPENAI_API_KEY', '請保留 `API Key` 這個欄位',
	]) assert.deepEqual(issues(text), [], text);
});

test('the Taiwan scenario summary identifies self-ratings and preserves the English totals', () => {
	const script = fileURLToPath(new URL('../scenarios/count.mjs', import.meta.url));
	const run = language => execFileSync(process.execPath, [script], {
		encoding: 'utf8', env: { ...process.env, AIXLARITY_LANG: language },
	});
	const zh = run('zh-TW').trim().split('\n');
	assert.match(zh[0], /^團隊自評/);
	assert.equal(zh.length, 3);
	assert.deepEqual(zh.slice(1).join(' ').match(/\d+/g), run('en').match(/\d+/g));
});

test('the written report must match the need count, totals and individual roles', () => {
	const report = readFileSync(new URL('../../docs/research/user-scenarios.md', import.meta.url), 'utf8');
	assert.ok(matchesReport(report));
	for (const pattern of [/共 \d+ 項/, /\| \d+ \| \d+ \| \d+ \|/, /\d+／\d+／\d+/]) {
		const outOfDate = report.replace(pattern, '—');
		assert.ok(!matchesReport(outOfDate), String(pattern));
	}
});
