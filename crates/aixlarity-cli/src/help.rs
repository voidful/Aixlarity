//! Localize what people read, leaving clap responsible for the grammar. A translated
//! flag name would silently break automation scripts.
use crate::Cli;
use aixlarity_core::locale::chinese;
use clap::error::{ContextKind as C, ErrorKind as E};
use clap::{Command, CommandFactory, FromArgMatches, Parser};
use std::process;

pub(super) fn parse() -> Cli {
    if !chinese() {
        return Cli::parse();
    }
    let mut command = translated(Cli::command(), "");
    let matches = command.try_get_matches_from_mut(std::env::args_os());
    match matches.and_then(|mut matches| Cli::from_arg_matches_mut(&mut matches)) {
        Ok(cli) => cli,
        Err(error) => {
            let output = render(&error);
            if error.use_stderr() {
                eprint!("{output}");
            } else {
                print!("{output}");
            }
            process::exit(error.exit_code());
        }
    }
}

fn translated(command: Command, parent: &str) -> Command {
    let name = command.get_name().to_owned();
    let mut command = command;
    if let Some(description) = about(parent, &name) {
        command = command.about(description);
    }
    if parent == "goal" && name == "measure" {
        command = command.long_about("比較單一代理和不同規模團隊的表現。\n\n各組在相同限制下執行同一批任務，再用代理事先沒看過的測試驗收。實驗設計請參閱 Aixlarity 儲存庫的 experiments/。");
    }
    command
        .mut_args(|arg| {
            if let Some(help) = argument(&name, arg.get_id().as_str()) {
                arg.help(help)
            } else {
                arg
            }
        })
        .mut_subcommands(|sub| translated(sub, &name))
}

fn about(parent: &str, name: &str) -> Option<&'static str> {
    Some(match (parent, name) {
        ("", "aixlarity") => "Aixlarity 讓多個 AI 代理在同一個專案分工。輸入 aixlarity ui 開啟協作畫面。",
        ("aixlarity", "handoff") => "從標準輸入檢查回覆，原文不會轉交或儲存",
        ("aixlarity", "audit") => "唯讀檢查代理規則、資料遺漏與測試弱化等風險",
        ("aixlarity", "canary") => "檢測模型回報、一般問題拒答、解題表現和回應時間",
        ("aixlarity", "overview") => "查看工作區和目前設定",
        ("aixlarity", "feedback") => "顯示自願回饋連結，不會開啟瀏覽器或送出資料",
        ("aixlarity", "providers") => "管理語言模型服務商",
        ("aixlarity", "commands") => "管理工作區的自訂指令和技能",
        ("aixlarity", "trust") => "管理工作區的信任設定",
        ("aixlarity", "checkpoints") => "查看提示詞檢查點",
        ("aixlarity", "sessions") => "管理工作階段",
        ("aixlarity", "exec") => "使用指定的服務商執行開發任務",
        ("aixlarity", "goal") => "讓多個代理在同一個專案分工，追蹤任務和進度",
        ("aixlarity", "mobile") => "與手機分享一個目標的進度，或授權手機交辦這個專案的工作。按 Ctrl-C 結束連線",
        ("aixlarity", "ui") => "在瀏覽器開啟協作畫面",
        ("aixlarity", "app") => "在獨立視窗開啟桌面版",
        ("providers", "list") => "列出已登錄及可用的服務商",
        ("providers", "current") => "查看目前使用的服務商",
        ("providers", "show") => "查看指定服務商的詳細資料",
        ("providers", "use") => "切換服務商",
        ("providers", "doctor") => "檢查服務商的 API 設定",
        ("commands", "reload") => "重新載入自訂指令和技能設定",
        ("trust", "status") => "查看目前的信任狀態",
        ("trust", "set") => "設定指定路徑的信任規則",
        ("checkpoints", "list") => "列出已儲存的檢查點",
        ("sessions", "list") => "列出過去的工作階段",
        ("sessions", "show") => "查看指定工作階段的詳細資料",
        ("sessions", "replay") => "重播工作階段的事件紀錄",
        ("sessions", "fork") => "從指定工作階段另開分支",
        ("goal", "run") => "從 JSON 檔案建立並執行目標",
        ("goal", "plan") => "說明想完成的目標，讓代理拆成任務",
        ("goal", "adopt") => "採用代理規劃的任務",
        ("goal", "dismiss") => "撤回上次的規劃請求，代理規劃中也能撤回",
        ("goal", "edit") => r#"用 JSON 檔案新增、修改或移除任務，格式為 {"add": [], "change": [], "remove": []}"#,
        ("goal", "resume") => "繼續執行目標，程式意外中斷後也可接續",
        ("goal", "status") => "查看進度和等你處理的事項",
        ("goal", "list") => "列出這個專案的目標",
        ("goal", "recap") => "查看上次標示已讀後的任務動態",
        ("goal", "explain") => "查看協作說明，核對分工、交接、檢查、互審與變更的檔案",
        ("goal", "waits") => "查看等待總覽，找出哪些任務在等同一件事",
        ("goal", "ticket") => "查看單項任務的內容、進度和等待原因",
        ("goal", "approve") => "核准指定任務正在等候的指令",
        ("goal", "deny") => "拒絕指定任務正在等候的指令",
        ("goal", "retry") => "讓已用完重試次數的任務再試一次",
        ("goal", "confirm-review") => "核對完整性檢查結果後，確認整合這次審查的版本",
        ("goal", "recheck") => "重新檢查同一批檔案。若已啟用交叉審查，也會重新審查，可能產生費用",
        ("goal", "tell") => "傳送補充說明給代理，執行中也能傳送",
        ("goal", "deliveries") => "查看補充指示的交付狀態，預設顯示最新一則",
        ("goal", "check-instruction") => "記下已整合的變更是否符合指示，不會啟動代理或套用成果",
        ("goal", "follow-up") => "為標記「需要修正」的變更新增一項暫緩中的任務",
        ("goal", "unsay") => "撤回給代理的補充說明",
        ("goal", "findings") => "查看代理彼此分享的發現",
        ("goal", "hold") => "暫緩指定任務",
        ("goal", "release") => "恢復暫緩中的任務",
        ("goal", "first") => "優先處理指定任務和必要的前置任務",
        ("goal", "drop") => "從清單移除指定任務",
        ("goal", "agents") => "調整同時工作的代理數上限。預設先少量啟動，運作順利再逐步增加",
        ("goal", "quotas") => "試算或調整各家工具的預算與代理數上限，不影響執行中的任務",
        ("goal", "budget") => "調整目標的預算上限",
        ("goal", "drain") => "收尾，完成手上的工作後不再接新任務",
        ("goal", "pause") => "讓代理儲存工作階段後暫停",
        ("goal", "stop") => "立即停止所有工作",
        ("goal", "diff") => "以修補檔格式顯示已整合的變更",
        ("goal", "open") => "在編輯器開啟成果。找不到編輯器時，顯示資料夾路徑",
        ("goal", "issue") => "讀取 GitHub 或 GitLab 議題，產生 goal plan 的輸入文字。任何人都能撰寫議題，請先檢查內容",
        ("goal", "accept") => "將已整合的變更套用到專案，不會建立 Git 提交紀錄",
        ("goal", "undo") => "從專案復原先前套用的變更",
        ("goal", "push") => "將已整合的變更推送到 origin 的分支，保留專案現況",
        ("goal", "remove") => "刪除目標和代理為此目標建立的所有成果",
        ("goal", "measure") => "比較單一代理和不同規模團隊的表現",
        ("goal", "try") => "在乾淨的副本和沙箱中執行檢查指令，使用 .aixlarity/services.json 指定的服務，不啟動代理",
        ("goal", "probe") => "測試代理能否越過沙箱限制",
        ("goal", "gate") => "供代理的掛鉤程式檢查單次工具呼叫",
        _ => return None,
    })
}

fn argument(command: &str, id: &str) -> Option<&'static str> {
    Some(match (command, id) {
        (_, "json") => "以 JSON 格式輸出",
        (_, "jsonl") => "以 JSON Lines 格式逐行輸出",
        ("handoff", "source") => "回傳格式。worker 為任務文字，delegate 和 tool 使用 JSON",
        ("handoff", "task") => "供本機模型核對相關性的簡短任務說明，請勿填入機敏資訊",
        ("handoff", "local") => "這次也使用你在家目錄設定的本機模型，預設只套用內建規則",
        ("audit", "path") => "專案根目錄，預設為目前目錄",
        ("audit", "diff") => "檢查工作目錄與暫存區，或提供兩個版本的範圍，例如 HEAD~1..HEAD",
        ("audit", "patch") => "只檢查指定的變更檔，輸入 - 可從標準輸入讀取",
        ("audit", "demo") => "使用離線範例，查看資料遺漏與測試弱化",
        ("audit", "primary") => "原本負責開發的服務商設定名稱",
        ("audit", "auditor") => "複查服務商設定名稱，或 demo 離線示範",
        ("audit", "preview") => "只預覽遮蔽機敏資訊後的複查內容，不送出",
        ("audit", "send_fragments") => "將遮蔽機敏資訊後的高風險片段送給複查模型，可能計費",
        ("canary", "profile") => "預設使用 demo 離線示範。選用實際服務會送出檢測題，可能計費",
        ("canary", "model") => "改用指定模型進行實際檢測",
        ("canary", "strict") => "嚴格比對模型名稱，包含日期後綴",
        ("canary", "suite") => "選擇檢測題組",
        ("canary", "scenario") => "選擇離線示範情境",
        ("canary", "list") => "列出可用的設定和題數，不送出請求",
        ("canary" | "audit", "fail_on") => "達到指定風險等級時回傳 1，檢查未完成時也會回傳非零值",
        ("canary" | "audit", "format") => "終端機輸出格式",
        ("canary" | "audit", "report") => "另存為新的 .md 或 .json 檔案，不覆蓋既有內容",
        ("canary" | "audit", "no_history") => "不讀取也不儲存檢查紀錄",
        ("exec", "provider") => "指定服務商 ID",
        ("exec", "sandbox") => "沙箱模式，可選 off、read-only、workspace-write 或 container",
        ("exec", "skill") => "指定必須使用的技能",
        ("exec", "checkpoint") => "執行前建立檢查點",
        ("exec", "resume") => "從指定的工作階段 ID 繼續",
        ("exec", "fork") => "從指定的工作階段 ID 另開分支",
        ("exec", "no_session") => "不儲存這個工作階段",
        ("exec", "no_prompt") => "不顯示組合後的提示詞",
        ("exec", "permission") => "權限等級，可選 suggest、auto-edit 或 full-auto",
        ("exec", "no_stream") => "關閉串流輸出",
        ("exec", "git") => "執行後自動將變更提交至 Git",
        ("exec", "plan") => "只預覽執行計畫，不啟動代理",
        ("exec", "task") => "要執行的任務說明",
        ("ui", "port") => "本機連接埠。預設為 4767，若已占用則另選可用的連接埠",
        ("ui", "no_open") => "只顯示連結，不開啟瀏覽器",
        ("ui", "background") => "關閉終端機後仍在背景執行",
        ("ui", "stop") => "結束背景服務，無論從哪裡啟動",
        ("ui", "at") => {
            "讓其他裝置經由自有通道連線的網址，例如 tailscale serve 提供的網址。下次會沿用"
        }
        ("app", "shell") => "與顯示視窗的程式通訊",
        ("mobile", "goal") => "這個專案中 aixlarity goal list 列出的完整目標 ID",
        ("mobile", "label") => "配對帳號看得到的別名，請勿填寫姓名或機密資料",
        ("mobile", "allow_goals") => "允許 Pro 手機加密交辦這個專案的工作。只用用戶端額度或本機模型，需在電腦確認才能套用變更",
        ("mobile", "allow_resume") => "允許 Pro 使用者從手機繼續手動暫停的工作，可能產生費用",
        ("mobile", "server") => "受信任的 HTTPS 轉送服務網址。僅限本機開發時可用 HTTP",
        ("use", "global") => "套用至所有工作區",
        ("replay", "turn") => "只重播指定回合",
        ("plan", "text") => "用自己的話描述目標",
        ("list", "needs_you") => "只列出等你處理的目標，優先顯示影響最多後續任務的目標",
        ("status", "activity") => "列出執行中和互審中的任務，最久沒更新的排在前面",
        ("list", "quiet_agents") => "列出有代理超過 3 分鐘沒新動態的目標，包含互審",
        ("list", "unread") => "列出有未讀任務動態或無法讀取進度回顧的進行中目標",
        ("recap", "goal") => "完整的目標 ID，可用 goal list --unread 查看",
        ("recap", "through") => "讀到指定的紀錄序號，包含該筆紀錄",
        ("recap", "mark_read") => "將 --through 指定的紀錄和更早的紀錄標示為已讀，不會核准請求",
        ("explain", "ticket") => "只列出並核對指定的任務",
        ("explain", "require_checks") => {
            "若有任務尚未整合，或缺少單獨檢查、整合檢查或必要的審查紀錄，結束碼為 3"
        }
        ("list", "oldest_first") => "搭配 --needs-you，先列出已等候最久的請求",
        ("plan", "goal") => "在現有目標追加工作",
        ("plan", "budget") => "以 API 牌價估算的預算上限，單位為美元",
        ("plan", "agents") => "同時工作的代理數上限",
        ("plan", "executor") => {
            "執行工具，可選 claude、codex、gemini、antigravity 或 copilot。選 fake 可免費模擬"
        }
        ("plan", "team") => "也將新任務分派給這個工具，可重複指定",
        ("plan", "model") => "執行任務的模型",
        ("plan", "planner_model") => "需要其他模型規劃時，在此指定",
        ("plan", "reviewer") => {
            "在整合前審查每項已通過檢查的變更。審查代理自己的任務由主要代理審查，共用同一筆預算"
        }
        ("plan", "supervise") => "由不同服務商互相監督，高風險變更等你確認後才整合",
        ("confirm-review", "commit") => "審查對應的完整 Git 提交識別碼",
        ("confirm-review", "review") => "任務上顯示的審查紀錄編號",
        ("confirm-review" | "check-instruction" | "follow-up", "goal") => "完整的目標 ID",
        ("follow-up", "ticket") => "deliveries 列出的原任務 ID",
        ("follow-up", "file") => {
            "單項任務的 JSON 檔。id 填入 follow_up.id，depends_on 須包含原任務"
        }
        ("follow-up", "previous") => "標記「需要修正」時的核對紀錄版本",
        ("check-instruction", "ticket") => "deliveries 列出的任務 ID",
        ("check-instruction", "verdict") => {
            "符合指示選 matches，需要修正選 needs-changes，已確認修正選 resolved，清除核對結果選 clear"
        }
        ("check-instruction", "follow_up") => "確認已修正或要求再次修正時，填入已核對的修正任務 ID",
        ("check-instruction", "follow_up_commit") => "已核對的修正任務整合時的完整 Git 提交識別碼",
        ("check-instruction" | "follow-up", "commit") => "deliveries 列出的完整整合提交識別碼",
        ("check-instruction", "previous") => "deliveries 列出的核對紀錄版本，第一次核對請填 0",
        ("deliveries", "patch") => "顯示這項任務整合時的變更，須一併指定 --note",
        ("deliveries", "issues") => "依指示列出待修正和待核對的數量，不顯示指示內容",
        ("plan", "reviewer_model") => "審查模型。若使用同一套執行工具，請選擇兩個不同模型",
        ("plan", "folders") => "只開放專案中的指定資料夾，可重複指定",
        ("plan", "pictures") => "提供圖片給規劃代理轉交，可重複指定",
        (_, "yes") => "略過啟動前的確認",
        (_, "accept_failed_probe") => "即使沙箱測試失敗仍繼續執行，請全程留意操作",
        ("quotas", "preview") => "試算下一批派工，不套用額度，也不啟動代理",
        (_, "quota") => {
            "為各工具設定美元額度和代理數上限。每個工具各指定一次，獨立審查工具也要設定"
        }
        (_, "goal") => "目標 ID 或開頭幾個字元，預設使用最新的目標",
        ("deny", "note") => "告訴代理拒絕的原因或建議的做法",
        ("retry", "fresh") => "改由新代理從最新的程式碼重新開始",
        ("retry", "note") => "提供提示給代理",
        ("tell", "text") => "要補充的說明",
        ("tell", "tickets") => "預設通知所有代理，包含稍後才啟動的代理",
        ("tell", "pictures") => "一併提供圖片，可重複指定",
        ("deliveries" | "check-instruction" | "follow-up", "note") => {
            "deliveries、status 或 ticket 顯示的指示編號"
        }
        ("unsay", "number") => "status 或 ticket 顯示的說明編號",
        ("findings", "forget") => "撤下這筆發現，提醒代理別再採用",
        ("release", "tickets") => "預設恢復所有暫緩中的任務",
        ("first", "not") => "取消優先順序，回到原本的排程",
        ("agents", "count") => "代理數上限",
        ("agents", "exactly") => "固定使用指定數量，不自動增減",
        ("budget", "usd") => "預算上限，單位為美元",
        ("open", "editor") => "編輯器名稱，例如 VS Code。預設使用第一個找到的編輯器",
        ("issue", "address") => "複製瀏覽器網址列中的議題網址",
        ("diff", "since") => "只看指定版本之後的變更。請用完整目標 ID 和 goal diff --json 列出的版本",
        ("ticket", "diff") => "列出這項任務的完整文字差異，包含預覽省略的部分",
        ("accept", "revision") => "只套用 goal diff --json 列出的版本。請提供完整目標 ID",
        ("push", "revision") => "只推送 goal diff --json 列出的版本。請提供完整目標 ID",
        ("accept", "partial") => "還有未整合的任務時，先套用已整合的部分",
        ("push", "partial") => "還有未整合的任務時，先推送已整合的部分",
        ("remove", "force") => "即使尚未套用成果也要刪除",
        ("measure", "file") => "記載比較項目的 JSON 檔案",
        ("measure", "out") => "結果資料夾，預設在檔案旁的 results/<檔名>",
        ("measure", "report") => "只重新產生報告",
        ("try", "command") => "要執行的指令，例如 npm test",
        ("try", "ports") => "允許這個指令啟動的伺服器開啟本機連接埠",
        ("probe", "executor") => "要測試的工具",
        ("run", "file") => "目標的 JSON 檔案",
        ("edit", "file") => "任務異動的 JSON 檔案",
        ("waits", "source") => "輸入任務 ID，查看哪些工作直接或間接在等它",
        (_, "ticket") => "任務 ID",
        (_, "tickets") => "一個或多個任務 ID",
        _ => return None,
    })
}

// Only fixed help produced by clap passes through here. Never run replacements over
// an arbitrary bad value (a file name or task may happen to contain "Options:").
fn headings(help: &str) -> String {
    help.replace("Usage: ", "用法：")
        .replace("Options:\n", "選項：\n")
        .replace("Arguments:\n", "參數：\n")
        .replace("Commands:\n", "指令：\n")
        .replace("<COMMAND>", "<指令>")
        .replace("[COMMAND]", "[指令]")
        .replace("[OPTIONS]", "[選項]")
        .replace("[default: ", "[預設值：")
        .replace("[possible values: ", "[可選值：")
        .replace(
            "Print this message or the help of the given subcommand(s)",
            "顯示說明或指定子指令的用法",
        )
        .replace(
            "Print help (see more with '--help')",
            "顯示簡短說明，用 --help 查看完整說明",
        )
        .replace(
            "Print help (see a summary with '-h')",
            "顯示完整說明，用 -h 查看摘要",
        )
        .replace("Print help", "顯示說明")
        .replace("Print version", "顯示版本")
}

fn render(error: &clap::Error) -> String {
    let field = |key| error.get(key).map(ToString::to_string).unwrap_or_default();
    let argument = field(C::InvalidArg);
    let subcommand = field(C::InvalidSubcommand);
    let value = field(C::InvalidValue);
    let prior = field(C::PriorArg);
    let description = match error.kind() {
        E::DisplayHelp | E::DisplayHelpOnMissingArgumentOrSubcommand => {
            return headings(&error.to_string())
        }
        E::MissingRequiredArgument => format!("缺少必要參數 {argument}"),
        E::MissingSubcommand => format!("請在 {subcommand} 後加上子指令"),
        E::InvalidSubcommand => format!("找不到子指令「{subcommand}」"),
        E::UnknownArgument => format!("無法辨識參數「{argument}」"),
        E::ArgumentConflict if argument == prior => format!("{argument} 只能指定一次"),
        E::ArgumentConflict => format!("{argument} 和 {prior} 不能同時使用"),
        E::InvalidValue | E::ValueValidation if value.is_empty() => {
            format!("請提供 {argument} 的值")
        }
        E::InvalidValue | E::ValueValidation => {
            let mut message = format!("{argument} 的值「{value}」無效");
            if let Some(reason) = std::error::Error::source(error) {
                let note = match reason.to_string().as_str() {
                    "invalid digit found in string" => "請輸入整數".to_owned(),
                    "invalid float literal" => "請輸入數字".to_owned(),
                    "number too large to fit in target type" => "數字超出可用範圍".to_owned(),
                    _ => reason.to_string(),
                };
                message.push_str(&format!("，{note}"));
            }
            message
        }
        E::TooManyValues => format!("{argument} 的值太多，請移除多餘的「{value}」"),
        E::TooFewValues | E::WrongNumberOfValues => format!("請確認 {argument} 的參數個數"),
        _ => return error.to_string(),
    };
    let mut message = format!("錯誤：{description}\n");
    for key in [C::SuggestedSubcommand, C::SuggestedArg, C::SuggestedValue] {
        if let Some(hint) = error.get(key) {
            message.push_str(&format!("您可能想用「{hint}」。\n"));
        }
    }
    if let Some(usage) = error.get(C::Usage) {
        message.push_str(&format!("\n{}\n", headings(&usage.to_string())));
    }
    message.push_str("\n加上 --help 查看詳細說明。\n");
    message
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_public_commands_and_described_options_have_taiwan_help() {
        fn check(command: &Command, parent: &str) {
            let name = command.get_name();
            assert!(about(parent, name).is_some(), "{parent} {name}");
            for arg in command
                .get_arguments()
                .filter(|arg| arg.get_help().is_some())
            {
                let id = arg.get_id().as_str();
                assert!(argument(name, id).is_some(), "{name} {id}");
            }
            for sub in command.get_subcommands() {
                check(sub, name);
            }
        }
        let command = Cli::command();
        check(&command, "");
        translated(command, "").debug_assert();
    }

    #[test]
    fn bad_values_are_not_treated_as_messages() {
        let error = translated(Cli::command(), "")
            .try_get_matches_from(["aixlarity", "ui", "--port", "Print help [OPTIONS]"])
            .unwrap_err();
        let message = render(&error);
        assert!(message.contains("「Print help [OPTIONS]」"), "{message}");
        assert!(message.contains("--port"));
        assert_eq!(error.exit_code(), 2);
    }
}
