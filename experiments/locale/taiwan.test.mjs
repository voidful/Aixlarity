import { test } from 'node:test';
import assert from 'node:assert/strict';
import { issues, original } from './taiwan.mjs';

test('Chinese UI, docs, packaging and first-party editor strings are checked', () => {
	for (const path of [
		'crates/aixlarity-cli/ui/zh.js', 'crates/aixlarity-cli/src/help.rs',
		'crates/aixlarity-core/src/locale.rs', 'docs/chapters/faq.html',
		'docs/chapters/en/home.html', 'docs/build.mjs', 'mobile/store/metadata.json',
		'mobile/lib/dashboard.dart', 'cloud/src/pages.ts', 'packaging/windows/install.ps1',
		'aixlarity-ide/src/vs/workbench/contrib/aixlarity/common/aixlarityLocale.ts',
		'aixlarity-ide/build/win32/i18n/messages.zh-tw.isl',
		'.github/ISSUE_TEMPLATE/feedback.yml', 'README.md', 'experiments/feedback/index.html',
	]) assert.ok(original(path), path);
	for (const path of [
		'aixlarity-ide/src/vs/editor/test/fixtures/test.ts',
		'docs/install.sh', 'docs/en/many-agents/index.html', 'docs/index.html',
		'docs/llms-full.txt', 'docs/feedback/index.html', 'experiments/try/runs.json',
		'experiments/desktop/collaboration-500.json', 'experiments/locale/taiwan.test.mjs',
	]) assert.ok(!original(path), path);
});

test('Taiwan suggestions name the term and give a useful alternative', () => {
	for (const [text, expected] of [
		['在線代理', '已連線'], ['用戶設定', '使用者'], ['默認模型', '預設'],
		['代碼審查', '程式碼'], ['文件夾', '資料夾'], ['編寫代碼', '程式碼'],
		['服務器', '伺服器'], ['查看信息', '訊息'], ['下拉菜單', '選單'],
		['鍵盤快捷鍵', '快速鍵'], ['API 密鑰', '金鑰'], ['觸發限流', '用量受限'],
		['安裝包', '安裝套件'], ['提交反馈', '回饋'], ['启动代理', '簡體字'],
	]) assert.ok(issues(text).some(({ hint }) => hint.includes(expected)), text);
});

test('ordinary words, code identifiers, restaurant menus and science keep their meaning', () => {
	for (const text of [
		'錯誤代碼、結束代碼、隨機回覆代碼、商品代碼、代碼相同',
		'在伺服器和用戶端都通過檢查', '點餐前先看菜單', '在線性代數中',
		'在線上查看進度', '全文檔案', '物理量中的質量', '對照資料的關聯性',
		'工作區的程式碼審查', '把服務移到本機，手動啟動檢查。', 'task.user_id',
	]) assert.deepEqual(issues(text), [], text);
});
