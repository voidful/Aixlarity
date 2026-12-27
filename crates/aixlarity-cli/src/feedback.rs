//! Only a tagged build of this repository can suggest a release in the
//! voluntary study. A source build can share a version number with it.
//! Never send the current directory, project, goal or an arbitrary Git ref.

use aixlarity_core::locale::text as tr;

const TAG: &str = concat!("app-v", env!("CARGO_PKG_VERSION"));

fn classify(repo: Option<&str>, tag: Option<&str>) -> &'static str {
    if repo == Some("voidful/Aixlarity")
        && tag == Some(concat!("refs/tags/app-v", env!("CARGO_PKG_VERSION")))
    {
        TAG
    } else {
        "source"
    }
}

pub fn build() -> &'static str {
    classify(option_env!("GITHUB_REPOSITORY"), option_env!("GITHUB_REF"))
}

pub fn print_link(json: bool) {
    let lang = tr("zh-TW", "en");
    let build = build();
    let url =
        format!("https://aixlarity.com/feedback/index.html?lang={lang}#surface=cli&build={build}");
    if json {
        println!(
            "{}",
            serde_json::json!({"url":url,"surface":"cli","build":build})
        );
    } else {
        println!("{}", tr(
            "歡迎分享最近一次使用經驗，包括遇到困難或中途放棄的情況。連結只會預填介面和版本。送出前請先確認內容。",
            "Share a recent task, even if you got stuck or stopped. Only the interface and build are prefilled. Review your answers before submitting."
        ));
        println!("{url}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_feedback_hint_contains_only_a_known_build_or_source() {
        let repo = Some("voidful/Aixlarity");
        let tag = format!("refs/tags/{TAG}");
        assert_eq!(classify(repo, Some(&tag)), TAG);
        assert_eq!(classify(Some("another/fork"), Some(&tag)), "source");
        assert_eq!(classify(repo, Some(&format!("refs/heads/{TAG}"))), "source");
        assert_eq!(classify(repo, Some("refs/tags/app-v0.0.0")), "source");
        assert_eq!(classify(None, None), "source");
    }
}
