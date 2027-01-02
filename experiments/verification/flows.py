"""User journeys and the existing local checks that can demonstrate each outcome.

Only paths and checks we own are registered. Like the feature map in Lauren
Tan's pstack guide, a route starts from the user's decision, not a class name.
"""
from dataclasses import dataclass

CORE = "crates/aixlarity-core/src/"
GOALS = CORE + "goals/"
CLI = "crates/aixlarity-cli/src/"
UI = "crates/aixlarity-cli/ui/"
DESKTOP = "experiments/desktop/"
SIM = "sims/scripts/"


@dataclass(frozen=True)
class Flow:
    title: str
    steps: str
    expected: str
    recovery: str
    sources: tuple[str, ...]
    script: str
    args: tuple[str, ...]
    needs: tuple[str, ...] = ("binary",)


BINARY = ("--binary", "{binary}")
RESULT = ("--out", "{out}")
BROWSER = ("binary", "playwright")
FLOWS = {
    "start": Flow(
        "從一句需求開始",
        "開啟已信任的專案，輸入需求並送出。重複送出同一個要求。",
        "只建立一個目標。先由一個代理規劃，拒絕時不派工。越界的修改不會整合。",
        "確認本機模型的模擬服務可連線，檢查送出識別碼與工作副本。",
        (UI+"start.js", GOALS+"readiness.rs", CLI+"goal_service.rs", GOALS+"gate.rs"),
        DESKTOP+"automatic.py", BINARY+RESULT),
    "consent": Flow(
        "先看計畫，等我同意再執行",
        "在需求最後加上「等我說可以再動手」。再由舊版用戶端模擬要求直接執行。",
        "畫面鎖定先看計畫。即使收到直接執行的要求，執行程式也只規劃。一般需求仍能自動分工。",
        "核對 review.tsv、共用規則與三端的判斷。保留誤判反例。",
        (GOALS+"readiness/intent.rs", GOALS+"readiness/review.json", GOALS+"readiness/review.tsv",
         DESKTOP+"review_rules.mjs", UI+"brief.js", UI+"planning.js", UI+"start.js", CLI+"goal_service.rs",
         DESKTOP+"automatic.py", SIM+"lab.py"),
        SIM+"dispatch_consent.py", BINARY+RESULT, BROWSER),
    "quota": Flow(
        "檢視分工、調整上限與金鑰用途",
        "從 320 像素寬的分工預覽調整成兩個代理，重查過期額度。另開一個視窗選 API 計費。",
        "調整後仍使用用戶端。已過期與未知能區分。金鑰可標記用途，儲存或取消時都不送出需求。",
        "檢查操作焦點與送出的參數。畫面使用模擬額度，帳務帳號請另向服務商確認。",
        (UI+"planning.js", UI+"allocation.js", UI+"brief.js", UI+"workspace.css", UI+"team.js",
         UI+"offer.js", UI+"inspector.js", UI+"start.js", SIM+"lab.py"),
        SIM+"routing.py", RESULT, ("playwright",)),
    "keys": Flow(
        "兩個視窗同時更換金鑰",
        "各視窗先讀取金鑰版本。在其中一個視窗更換金鑰，再從另一個視窗變更預算或刪除金鑰。",
        "舊視窗無法誤用或刪除新金鑰。額度與目標狀態維持原樣，金鑰用途不會寫入目標。",
        "重新檢查金鑰來源。此處只用測試資料，無法確認實際扣款對象。",
        (CLI+"goal_service.rs", CORE+"goals.rs", UI+"app.js", UI+"offer.js", UI+"header.js"),
        SIM+"session_billing.py", BINARY+RESULT),
    "proof": Flow(
        "規劃代理拿出無效的驗收方式",
        "讓規劃代理只印成功、忽略失敗或永遠回傳成功。分別重試同一方案與修正後的方案。",
        "重複同類問題就停止。能比對檔案內容的修正版可執行。需要人工檢視的項目另列。",
        "找出可觀察的結果，先證明錯誤結果會讓檢查失敗。規則只辨識部分明顯的寫法。",
        (GOALS+"planner.rs", GOALS+"planner/areas.rs", GOALS+"checks/quality.rs", GOALS+"spec.rs", DESKTOP+"automatic.py"),
        DESKTOP+"verification.py", BINARY+RESULT),
    "history": Flow(
        "核對同一個檔案的多次修改",
        "從成果預覽按「查看檔案驗證紀錄」，開啟最後修改檔案的任務。再查一項只有空泛檢查的舊任務。",
        "只列出真正整合到該路徑的任務。舊任務缺少證據，整組核對回傳結束碼 3。原專案與操作紀錄維持原樣。",
        "確認預覽和協作說明指向同一版本。檢查先後順序和最後修改，不把舊結果當作重新驗證。",
        (GOALS+"explain.rs", GOALS+"view.rs", GOALS+"checks/quality.rs", CLI+"goal/terminal/explanation.rs",
         UI+"result.js", UI+"explain.js", UI+"needs.js", UI+"style.css"),
        SIM+"file_history.py", BINARY+RESULT, BROWSER),
    "compare": Flow(
        "兩個視窗比對新舊成果",
        "在第一個視窗看完整檔案。第二個視窗同意下一步後，回到第一個視窗比較差異，再看完整成果。模擬讀取失敗與重試。",
        "版本過期、只看差異或讀取失敗時，不能開啟該檔案的完整驗證紀錄。回到最新版可查到正確任務。只套用確認過的版本，並能復原。",
        "分開核對任務名稱和檔案驗證按鈕，確認重新讀取後選到正確版本。另測大型差異中間的小檔案。",
        (UI+"result.js", UI+"needs.js", UI+"explain.js", UI+"app.js", GOALS+"accept.rs",
         DESKTOP+"panel.py", DESKTOP+"recap.py"),
        DESKTOP+"result_review.py", BINARY+("--browser", "all", "--all-sizes", "--large"), BROWSER),
    "handoff": Flow(
        "阻擋不適合交接的回覆",
        "分別從工具、子代理和執行任務交回一般內容、拒絕、越權指示及不符格式的資料。",
        "核對結構化狀態與原因。回覆中的測試標記不會進入交接內容，不呼叫語意模型。",
        "先查來源與阻擋原因。保留拒絕，切勿將被擋的全文重新交給其他代理。",
        (CORE+"oversight/context.rs", GOALS+"engine/handoff.rs", CORE+"tools/coordinator.rs"),
        DESKTOP+"handoff_checks.py", BINARY+("--suite", "controls")),
    "oversight": Flow(
        "在本機檢查專案指示",
        "把允許、需注意與無效的指示分批交給專案檢查工具。",
        "每個情境都有預期的分類。檢查不會執行指示，也不會在測試專案留下檔案。",
        "先分開檢查無效輸入、誤判和漏判，再調整分類與對應測試。",
        (CORE+"oversight/audit.rs", CORE+"oversight/project.rs", CLI+"oversight.rs"),
        DESKTOP+"supervision_checks.py", BINARY+RESULT),
    "apply": Flow(
        "確認計畫、驗收、套用與復原",
        "在檢查 AI 工具期間按快速鍵。確認未送出後，再分別自動執行與先看計畫，手動套用後復原，回到目標清單。",
        "每個需求只規劃一次，驗收前原專案不變。復原後工作目錄乾淨，清單只留下同一個目標。",
        "核對版本、游標焦點、目標清單和 git status。先保留原專案變更。",
        (GOALS+"accept.rs", UI+"result.js", UI+"needs.js", UI+"app.js", UI+"projects.js", UI+"start.js",
         UI+"brief.js", UI+"zh.js", DESKTOP+"automatic.py"),
        SIM+"journey.py", BINARY+RESULT+("--early",), BROWSER),
    "site": Flow(
        "在官網預覽分工",
        "在中英文首頁與練習頁輸入只看計畫的需求，再切換為 API 試算。",
        "三種瀏覽器、三種寬度都能預覽。草稿留在分頁，不外傳也不從模擬額度扣款。",
        "先從 docs/chapters 重建官網並驗證，再核對 planning.js 與實際產出的預覽。",
        ("docs/build.mjs", "docs/chapters/preview.mjs", "docs/chapters/home.html", "docs/chapters/try.html",
         "docs/chapters/en/home.html", "docs/chapters/en/try.html", UI+"planning.js", "docs/goal-preview.css", "docs/goal-preview.mjs",
         "docs/index.html", "docs/try/index.html", "docs/en/index.html", "docs/en/try/index.html"),
        SIM+"site.py", ("--shots", "{out}"), ("playwright",)),
    "phone": Flow(
        "在本機測試手機交辦和配對權限",
        "透過本機中繼服務，分別使用免費與 Pro 測試資格執行配對、交辦、查詢和解除連結。",
        "免費與 Pro 權限分開，目標配對無法授權專案。每輪測試結束均無殘留帳號或對外請求。",
        "確認已準備 Flutter 和 cloud 的相依套件。只使用暫存資料庫，真機及商店交易另行驗證。",
        ("mobile/lib/request_draft.dart", "mobile/lib/compose.dart", "mobile/lib/relay.dart",
         "mobile/integration/project_test.dart", CLI+"mobile/bridge.rs", CLI+"mobile/envelope.rs",
         GOALS+"readiness/intent.rs", GOALS+"readiness/review.json", GOALS+"readiness/review.tsv",
         "cloud/src/relay.ts", "cloud/tests/bridge_smoke.py", "mobile/integration/relay_test.dart",
         "mobile/integration/desktop_test.dart"),
        "cloud/tests/mobile.mjs", (), ("binary", "node", "flutter")),
}
