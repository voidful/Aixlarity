//! Human-facing terminal messages. Do not translate RPC keys, JSON reports,
//! agent messages, paths or the commands the user is being asked to approve.

/// An explicit choice takes priority over the POSIX message locale. Use the
/// same Taiwan translation for Chinese locales as the desktop and phone do.
pub fn chinese() -> bool {
    prefers_chinese(
        ["AIXLARITY_LANG", "LC_ALL", "LC_MESSAGES", "LANG"]
            .into_iter()
            .filter_map(|key| std::env::var(key).ok()),
    )
}

fn prefers_chinese(values: impl IntoIterator<Item = impl AsRef<str>>) -> bool {
    values
        .into_iter()
        .find(|s| !s.as_ref().trim().is_empty())
        .is_some_and(|s| {
            s.as_ref()
                .trim()
                .split(['-', '_', '.', '@'])
                .next()
                .is_some_and(|language| language.eq_ignore_ascii_case("zh"))
        })
}

pub fn text<'a>(tw: &'a str, en: &'a str) -> &'a str {
    if chinese() {
        tw
    } else {
        en
    }
}

/// Fixed values in the human-readable report only. IDs, model names, user
/// messages, prompts, and serialized fields never go through this lookup.
pub fn label(value: &str) -> &str {
    if !chinese() {
        return value;
    }
    match value {
        "trusted" => "已信任",
        "trusted-via-parent" => "沿用上層資料夾的信任設定",
        "untrusted" => "不信任",
        "parent" => "信任上層資料夾",
        "unknown" => "尚未設定",
        "disabled" => "已停用",
        "global" => "全域",
        "workspace" => "工作區",
        "read-only" => "唯讀（read-only）",
        "workspace-write" => "可寫入工作區（workspace-write）",
        "container" => "容器（container）",
        "off" => "已關閉（off）",
        "live" => "執行",
        "plan" => "規劃",
        "updated" => "已更新",
        "created" => "已建立",
        "forked" => "已另開分支",
        "fork" => "另開分支",
        "resume" => "繼續",
        _ => value,
    }
}

/// Both layouts are checked by the compiler. Only the selected branch evaluates
/// its arguments. Let each language put the same values in a natural order.
#[macro_export]
macro_rules! local_format {
    ($tw:literal, $en:literal $(, $value:expr)* $(,)?) => {
        if $crate::locale::chinese() {
            format!($tw $(, $value)*)
        } else {
            format!($en $(, $value)*)
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_nonempty_setting_wins_without_changing_process_environment() {
        for tag in ["zh", "zh_TW.UTF-8", "zh-Hant-TW", "ZH_tw", "zh_CN"] {
            assert!(prefers_chinese(["", tag, "en"]));
            assert!(!prefers_chinese(["en", tag]));
        }
        for tag in ["C.UTF-8", "en_US", "zhfoo", "POSIX", ""] {
            assert!(!prefers_chinese([tag]));
        }
    }
}
