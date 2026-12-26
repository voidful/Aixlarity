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
