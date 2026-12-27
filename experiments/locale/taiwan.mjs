// Check authored text, not snapshots of a past run, generated pages, or the
// upstream editor's test fixtures. Keep this runnable offline on Node alone.
import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('../../', import.meta.url));
const ide = 'aixlarity-ide/';

export function original(path) {
	if (path.startsWith('experiments/locale/')) return false; // the dictionary and its counterexamples
	if (path.startsWith(ide + 'resources/linux/')) return /\.(?:desktop|xml|sh|template|ya?ml)$/i.test(path);
	if (path.startsWith(ide) && !/(?:\/aixlarity\/|\/aixlarity[^/]*\.(?:ts|js|md)$|\/(?:Default|messages)\.zh-tw\.isl$)/i.test(path.slice(ide.length))) return false;
	if (/^docs\/(?:feedback\/|(?:en\/)?try\/goals\/|(?:.*\/)?index\.html$|llms(?:-full)?\.txt$|sitemap\.xml$|install\.(?:sh|ps1)$)/.test(path)) return false;
	if (/^experiments\/(?:desktop\/collaboration-(?:500(?:-recap)?|before)|try\/runs)\.json$/.test(path)) return false;
	return /\.(?:md|m?js|ts|css|html|rs|py|sh|ps1|desktop|isl|strings|jsonc?|toml|txt|ya?ml|dart|swift|kt|plist|storyboard|xml|svg|webmanifest|sql|conf)$/i.test(path);
}

// Michelin's Taiwan suggestions need context. Only block wording specific to
// software. In particular, a withdrawal code, mass, and passing a check do not
// mean source code, quality, and a method of doing something.
const terms = [
	[/軟件|软件/gu, '軟體'],
	[/硬件/gu, '硬體'],
	[/服務器|服务器/gu, '伺服器'],
	[/默認|默认/gu, '預設'],
	[/用戶(?!端)|用户/gu, '使用者'],
	[/賬號|账号|帐号|賬户|账户/gu, '帳號、帳戶'],
	[/登陸|登录/gu, '登入'],
	[/注冊|注册/gu, '註冊'],
	[/文件夾|文件夹/gu, '資料夾'],
	[/(?<!全)文檔|文档/gu, '文件'],
	[/鼠標|鼠标/gu, '滑鼠'],
	[/網絡|网络/gu, '網路'],
	[/在線(?!性|上|路|條|圖)|在线(?!性|上|路|条|图)/gu, '線上、已連線'],
	[/視頻|视频/gu, '影片、影音'],
	[/信息/gu, '資訊、訊息'],
	[/打印/gu, '列印'],
	[/移動端|移动端/gu, '行動版、行動裝置'],
	[/聯繫我們|联系我们/gu, '聯絡我們'],
	[/內存(?:空間|不足|用量|佔用)|内存/gu, '記憶體'],
	[/數據庫|数据库/gu, '資料庫'],
	[/源代碼|原始代碼|源代码|原始代码/gu, '原始碼'],
	[/(?:編寫|撰寫|修改|執行|審查|生成|閱讀)代碼|代碼(?:審查|編輯器|片段|倉庫)|代码/gu, '程式碼'],
	[/反饋表單|反馈/gu, '回饋表單、回饋'],
	[/複制|復制|复制/gu, '複製'],
	[/點擊|点击/gu, '按一下、點選'],
	// Keep system menu names (macOS「強制打開」) and everyday actions intact.
	[/(?<!強制)打開(?:視窗|網頁|頁面|專案|檔案|編輯器|連結|終端機|設定頁| Aixlarity)/gu, '開啟'],
	[/只讀(?:模式|權限|連結|檢視|檔案系統)|只读/gu, '唯讀'],
	[/遠程(?:存取|控制|連線|操作|桌面)|远程/gu, '遠端'],
	[/桌面端/gu, '桌面版、電腦端'],
	[/設置(?:檔|文件)|设置/gu, '設定檔、設定'],
	[/數據包|数据包/gu, '封包'],
	[/下載鏈接|鏈接網址|链接/gu, '下載連結、連結'],
	[/屏幕/gu, '螢幕、畫面'],
	[/快捷鍵|快捷键/gu, '快速鍵'],
	[/密鑰|秘鑰|密钥|秘钥/gu, '金鑰'],
	// English lookup keys and configuration names must stay byte-for-byte
	// identical. Flag the English phrase only inside a Chinese sentence.
	[/(?<=\p{Script=Han} ?)API [Kk]ey\b|\bAPI [Kk]ey(?= ?\p{Script=Han})/gu, 'API 金鑰'],
	// When "key" is translated, its trailing space can leave an unintended
	// gap between two Chinese words. Preserve the space after "API".
	[/API 金鑰[ \t]+(?=\p{Script=Han})/gu, 'API 金鑰後面直接接中文，例如「API 金鑰就能用」'],
	[/限流/gu, '限制請求頻率、用量受限'],
	[/安裝包|安装包/gu, '安裝套件、安裝檔'],
	[/客戶端|客户端/gu, '用戶端或依情境改用應用程式名稱'],
	[/文件名|文件名稱/gu, '檔名'],
	[/加載|加载/gu, '載入'],
	[/卸載軟體|卸载/gu, '解除安裝'],
	[/保存文件/gu, '儲存檔案'],
	[/崩潰報告|崩溃报告/gu, '當機報告'],
	[/程序員|程序员/gu, '程式設計師'],
	[/(?:右鍵|下拉|開始|工具|設定|應用程式|功能)菜單|菜单/gu, '選單'],
	[/進度條|进度条/gu, '進度列'],
	[/人工智能/gu, '人工智慧'],
	[/訓練數據|训练数据/gu, '訓練資料'],
	[/[发这过时测试个线仅为该进显启录请审项设处页选击开两报错删执归实际验让输终楼帮确认规变应闭调组码样态费数价产绑结运户资务网询编写权类频签证动传载机联约间紧转账无对称状师业档办创访给关经节区长览单键题阅读败导还标购额块级们扩适强则点汇检丢弃据断续协择与记条压视计画严历库钮简话环语备体贮尝员订踪]/gu, '檢查簡體字與前後文'],
];

export function issues(line) {
	const problems = [];
	for (const [pattern, hint] of terms) {
		for (const [term] of line.matchAll(pattern)) {
			problems.push({ term, hint });
		}
	}
	return problems;
}

// Desktop entries carry several locales in one file. Check Taiwan and
// unqualified strings without rewriting a Japanese or zh_CN menu item.
export function reviewLine(path, line) {
	const locale = path.endsWith('.desktop') && line.match(/^\s*[\w-]+\[([^\]]+)\]\s*=/u)?.[1];
	return !locale || /^(?:zh|zh_TW|zh_Hant)(?:[.@].*)?$/iu.test(locale);
}

export function scan() {
	const files = execFileSync('git', ['ls-files', '-z', '--cached', '--others', '--exclude-standard'], {
		cwd: root, encoding: 'utf8', maxBuffer: 8 * 1024 * 1024,
	}).split('\0').filter(original);
	let chinese = 0;
	const problems = [];
	for (const path of new Set(files)) {
		let data;
		try {
			data = readFileSync(resolve(root, path));
		} catch (error) {
			// A tracked file removed from the working tree has no copy to check.
			if (error.code === 'ENOENT') continue;
			throw error;
		}
		const encoding = path.endsWith('/messages.zh-tw.isl') ? 'big5' : 'utf-8';
		const content = new TextDecoder(encoding, { fatal: true }).decode(data);
		if (!/\p{Script=Han}/u.test(content)) continue;
		chinese++;
		for (const [i, line] of content.split(/\r?\n/).entries()) {
			if (!/\p{Script=Han}/u.test(line) || !reviewLine(path, line)) continue;
			for (const { term, hint } of issues(line)) {
				problems.push({ path, line: i + 1, term, hint });
			}
		}
	}
	return { chinese, problems };
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
	const { chinese, problems } = scan();
	console.log('已檢查 %d 份含中文的原始檔，共有 %d 處用詞待確認。', chinese, problems.length);
	for (const { path, line, term, hint } of problems) console.error('%s:%d 「%s」建議用「%s」', path, line, term, hint);
	if (problems.length) process.exitCode = 1;
}
