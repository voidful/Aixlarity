//! The web version: this program in a GitHub codespace of the user.
//!
//! Agents need a computer with the project, the tools that build it, and hours of
//! time. A web page has none of that. A codespace is such a computer, lent by GitHub
//! to one user for one repository, and it lets nobody but this user open its ports.
//! So the program runs there as it does at home. No server of ours is involved, and
//! nobody but the user has the project and the key.
//!
//! What differs is the way of a request. The browser asks a name at `app.github.dev`,
//! and GitHub's forwarder passes it on to the port here. On the way `Host` becomes
//! `localhost:<port>`, and so does an `Origin` that was the page's own, sometimes with
//! `http` and sometimes with `https`. GitHub does not document this; projects that run
//! there have measured it. Another page's `Origin` arrives unchanged.
//!
//! The first visit to a port takes a detour: GitHub sends the browser to its own
//! sign-in and back. The path and what follows `?` survive that, and what follows `#`
//! does not. So here, and only here, the one-time code of a link stands behind `?`.
//! We measured this in a codespace on 2026-12-25.

/// Both come from variables that GitHub sets in every codespace:
/// https://docs.github.com/en/codespaces/developing-in-a-codespace/default-environment-variables-for-your-codespace
#[derive(Clone, Debug, PartialEq)]
pub struct Codespace {
    name: String,
    domain: String,
}

impl Codespace {
    /// The one that this program runs in.
    pub fn here() -> Option<Self> {
        let variable = |name: &str| std::env::var(name).ok();
        Self::named(
            &variable("CODESPACE_NAME")?,
            &variable("GITHUB_CODESPACES_PORT_FORWARDING_DOMAIN")?,
        )
    }

    pub fn named(name: &str, domain: &str) -> Option<Self> {
        let fits = |text: &str, more: &str| {
            let good = |c: char| c.is_ascii_alphanumeric() || c == '-' || more.contains(c);
            !text.is_empty() && text.chars().all(good)
        };
        (fits(name, "") && fits(domain, ".")).then(|| Self {
            name: name.to_lowercase(),
            domain: domain.to_lowercase(),
        })
    }

    /// The name under which the user's browser finds a port.
    pub fn host(&self, port: u16) -> String {
        format!("{}-{port}.{}", self.name, self.domain)
    }

    /// Where a page of ours may come from. Never a pattern: to a browser all
    /// codespaces are one site, also those of other people.
    pub fn origins(&self, port: u16) -> [String; 3] {
        [
            format!("https://{}", self.host(port)),
            format!("https://localhost:{port}"),
            format!("http://localhost:{port}"),
        ]
    }
}
