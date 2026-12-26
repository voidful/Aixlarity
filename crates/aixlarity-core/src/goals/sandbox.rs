//! A cage for commands that run code written by agents.
//!
//! Checks are the one place where Aixlarity itself executes an agent's work,
//! with nobody watching. A test can do anything a program can, so the command
//! may write only to its own directory, has no network, and cannot see the
//! usual places for credentials.
//!
//! What this does not promise: other files the user can read stay readable, and
//! the kernel is shared. It stops accidents and simple misuse, not a determined
//! attacker with a kernel bug.

use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub const CANARY: &str = ".aixlarity/canary";
/// Codes that open the screen of `aixlarity ui`, and with it everything.
pub const DOOR: &str = ".aixlarity/door";

/// Credentials in the home folder. Shared with the agents' own sandbox
/// settings, so both cages hide the same things.
pub const CREDENTIALS: &[&str] = &[
    ".ssh",
    ".aws",
    ".azure",
    ".gnupg",
    ".kube",
    ".okta",
    ".docker",
    ".password-store",
    ".terraform.d",
    ".netrc",
    ".npmrc",
    ".pypirc",
    ".git-credentials",
    ".vault-token",
    ".config/gcloud",
    ".config/gh",
    ".config/op",
    ".cargo/credentials",
    ".cargo/credentials.toml",
    ".gem/credentials",
    ".claude/.credentials.json",
    ".codex/auth.json",
    ".gemini/oauth_creds.json",
    ".config/gemini_api_key",
    ".aixlarity/keys.env",
    DOOR,
    // Holds nothing real. The sandbox test puts a fake secret here and checks
    // that agents cannot read it.
    CANARY,
    "Library/Keychains",
    // Browser profiles hold cookies, and with them the user's sign-ins.
    "Library/Cookies",
    "Library/Safari",
    "Library/Application Support/Arc",
    "Library/Application Support/BraveSoftware",
    "Library/Application Support/Chromium",
    "Library/Application Support/Firefox",
    "Library/Application Support/Google/Chrome",
    "Library/Application Support/Microsoft Edge",
    ".mozilla",
    ".config/BraveSoftware",
    ".config/chromium",
    ".config/google-chrome",
    ".config/microsoft-edge",
];

/// In a GitHub codespace: its token and the user's secrets, in files that every
/// process can read.
const OUTSIDE_HOME: &str = "/workspaces/.codespaces";

/// Programs that ask a service outside the cage to do something. The cage
/// refuses the requests themselves as well; this catches the plain attempts.
const OUTSIDE_HELPERS: &[&str] = &[
    "/bin/launchctl",
    "/usr/bin/at",
    "/usr/bin/crontab",
    "/usr/bin/open",
    "/usr/bin/osascript",
    "/usr/bin/security",
];

/// Stands in front of the system's `mktemp`, which asks macOS for the folder and
/// ignores `TMPDIR`, the only place for temporary files in a cage. Scripts call
/// it everywhere, and nobody would look for the reason there.
#[cfg(target_os = "macos")]
const MKTEMP: &str = r#"#!/bin/sh
folder=${TMPDIR:-/tmp} prefix=tmp options=
while getopts dqup:t: option 2>/dev/null; do
	case $option in
	p) folder=$OPTARG ;;
	t) prefix=$OPTARG ;;
	d | q | u) options="$options -$option" ;;
	*) exec /usr/bin/mktemp "$@" ;;
	esac
done
[ "$OPTIND" -gt $# ] || exec /usr/bin/mktemp "$@"
exec /usr/bin/mktemp $options "${folder%/}/$prefix.XXXXXXXXXX"
"#;

/// Programs that differ in a cage. `folder` has to come first in the `PATH`.
#[cfg(target_os = "macos")]
pub fn install_programs(folder: &Path) -> io::Result<()> {
    std::fs::create_dir_all(folder)?;
    crate::programs::write_program(&folder.join("mktemp"), MKTEMP)
}

#[cfg(not(target_os = "macos"))]
pub fn install_programs(_: &Path) -> io::Result<()> {
    Ok(())
}

pub fn credential_paths() -> Vec<PathBuf> {
    let paths = CREDENTIALS.iter().filter_map(|path| in_home(path));
    real(&paths.chain([OUTSIDE_HOME.into()]).collect::<Vec<_>>())
}

/// Where these lead to. A folder with credentials is often a link: programs for
/// dotfiles make them, and so does GitHub in a codespace. On macOS a rule for a link
/// guards nothing, and on Linux bubblewrap cannot put anything on top of one.
fn real(paths: &[PathBuf]) -> Vec<PathBuf> {
    let mut real: Vec<_> = paths
        .iter()
        .map(|path| std::fs::canonicalize(path).unwrap_or_else(|_| path.clone()))
        .collect();
    real.sort();
    real.dedup();
    real
}

pub fn in_home(path: &str) -> Option<PathBuf> {
    Some(crate::config::home_dir()?.join(path))
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Sandbox {
    /// macOS `sandbox-exec`.
    Seatbelt,
    /// Linux `bwrap`. Tried on the Linux machines of GitHub, see ci.yml.
    Bubblewrap,
    /// No cage. Only with the user's explicit consent.
    Off,
}

/// What one command gets.
#[derive(Clone, Debug)]
pub struct Cage<'a> {
    /// Working directory. Must be a real path: rules see through no links.
    pub dir: &'a Path,
    pub scratch: &'a Path,
    pub hidden: &'a [PathBuf],
    /// Allow ports on this computer, for tests that start a server, except for these:
    /// see [`Sandbox::taken_ports`].
    pub localhost: Option<&'a [u16]>,
    /// Ports of services that belong to this command. Nothing else on this computer
    /// can be reached because of them.
    pub ports: &'a [u16],
    /// Folders and files that it may also write to. For a cage that holds an agent,
    /// which keeps its session somewhere.
    pub open: &'a [PathBuf],
}

impl Sandbox {
    /// Ports on which programs of the user already answer, for a cage that opens
    /// `localhost`. A test that starts a server needs ports, but a wrong address in it
    /// must not empty the database that the user works with. Linux gives the cage a
    /// localhost of its own. macOS has only one, so these are closed one by one.
    ///
    /// Not covered: what starts later, and programs of other users of this computer.
    pub async fn taken_ports(self) -> io::Result<Vec<u16>> {
        if self != Self::Seatbelt {
            return Ok(Vec::new());
        }
        // macOS shows some programs an empty list without a word. If ours is missing,
        // others may be too.
        let ours = std::net::TcpListener::bind(("127.0.0.1", 0))?;
        let ours = (ours.local_addr()?.port(), ours);
        let output = tokio::process::Command::new("/usr/sbin/lsof")
            .args(["-nP", "-Fn", "-iTCP", "-sTCP:LISTEN", "-iUDP"])
            .stdin(Stdio::null())
            .kill_on_drop(true)
            .output();
        let output = tokio::time::timeout(std::time::Duration::from_secs(20), output)
            .await
            .map_err(|_| io::Error::other("lsof does not answer"))??;
        let mut ports = answering(&String::from_utf8_lossy(&output.stdout));
        match ports.binary_search(&ours.0) {
            Ok(at) => ports.remove(at),
            Err(_) => {
                return Err(io::Error::other(
                    "macOS does not say which ports are in use, so this check cannot get ports: \
                     it could reach your other programs",
                ))
            }
        };
        Ok(ports)
    }

    /// The cage that works here, found by using it. Looking for the program is
    /// not enough: inside another sandbox it exists and still fails.
    pub fn detect() -> Option<Self> {
        let own = if cfg!(target_os = "macos") {
            Self::Seatbelt
        } else if cfg!(target_os = "linux") {
            Self::Bubblewrap
        } else {
            return None;
        };
        let tried = own.attempt()?;
        tried.status.success().then_some(own)
    }

    /// With all that a real one has. Containers often allow some of it only, and what
    /// has to be hidden differs from one computer to the next: a trial that left it out
    /// succeeded in a codespace where no check could run.
    fn attempt(self) -> Option<std::process::Output> {
        let here = std::fs::canonicalize(std::env::temp_dir()).ok()?;
        let cage = Cage {
            dir: &here,
            scratch: &here,
            hidden: &credential_paths(),
            localhost: None,
            ports: &[],
            open: &[],
        };
        let mut command = self.command(&cage, "true");
        command.stdin(Stdio::null()).output().ok()
    }

    /// What to do where `detect` finds none.
    pub fn cure() -> String {
        if !cfg!(target_os = "linux") {
            return "Only macOS and Linux have one, and with it Linux inside of Windows (WSL2)."
                .into();
        }
        let Some(tried) = Self::Bubblewrap.attempt() else {
            return "Install bubblewrap and socat.".into();
        };
        let ubuntu = "/proc/sys/kernel/apparmor_restrict_unprivileged_userns";
        if std::fs::read_to_string(ubuntu).is_ok_and(|on| on.trim() == "1") {
            return "Ubuntu does not let bubblewrap work before you allow it: \
                    https://code.claude.com/docs/en/sandbox-troubleshooting"
                .into();
        }
        let words = String::from_utf8_lossy(&tried.stderr);
        format!(
            "bubblewrap is here but fails, as it does in containers without enough rights. It \
             says: {}",
            words.trim()
        )
    }

    pub fn describe(self) -> &'static str {
        match self {
            Self::Seatbelt => "macOS sandbox",
            Self::Bubblewrap => "bubblewrap",
            Self::Off => "no sandbox",
        }
    }

    /// `script` run by `sh` inside the cage.
    pub fn command(self, cage: &Cage<'_>, script: &str) -> Command {
        let (hidden, open) = (real(cage.hidden), real(cage.open));
        let exact = Cage {
            hidden: &hidden,
            open: &open,
            ..cage.clone()
        };
        let mut command = match self {
            Self::Seatbelt => seatbelt(&exact),
            Self::Bubblewrap => bubblewrap(&exact),
            Self::Off => Command::new("sh"),
        };
        command.args(["-c", script]).current_dir(cage.dir);
        command
    }
}

fn seatbelt(cage: &Cage<'_>) -> Command {
    // Everything not listed is denied. That includes starting jobs through
    // launchd, sending Apple events, and reaching the keychain service.
    let mut rules = String::from(
        r#"(version 1)
(deny default)
(allow process-fork)
(allow process-exec)
(allow process-info* (target same-sandbox))
(allow signal (target same-sandbox))
(allow sysctl-read)
(allow file-read*)
(allow file-map-executable)
(allow file-ioctl)
(allow pseudo-tty)
(allow user-preference-read)
(allow ipc-posix-sem)
(allow ipc-posix-shm*)
(allow mach-lookup
  (global-name "com.apple.system.opendirectoryd.libinfo")
  (global-name "com.apple.system.opendirectoryd.membership")
  (global-name "com.apple.system.logger")
  (global-name "com.apple.logd")
  (global-name "com.apple.system.notification_center")
  (global-name "com.apple.FSEvents"))
(allow file-write*
  (literal "/dev/null") (literal "/dev/zero") (literal "/dev/tty")
  (literal "/dev/ptmx") (literal "/dev/dtracehelper")
  (regex #"^/dev/fd/") (regex #"^/dev/ttys[0-9]+$"))
"#,
    );
    // Paths go in as parameters, so no path can be read as a rule.
    let mut command = Command::new("/usr/bin/sandbox-exec");
    let mut define = |name: String, path: &Path| {
        let mut value = std::ffi::OsString::from(format!("{name}="));
        value.push(path);
        command.arg("-D").arg(value);
    };
    for (name, path) in [("DIR", cage.dir), ("SCRATCH", cage.scratch)] {
        define(name.to_string(), path);
        rules.push_str(&format!(
            "(allow file-write* (subpath (param \"{name}\")))\n\
             (allow network-bind (local unix-socket (subpath (param \"{name}\"))))\n\
             (allow network-inbound (local unix-socket (subpath (param \"{name}\"))))\n\
             (allow network-outbound (remote unix-socket (subpath (param \"{name}\"))))\n"
        ));
    }
    if let Some(taken) = cage.localhost {
        rules.push_str(
            "(allow network-bind (local ip \"localhost:*\"))\n\
             (allow network-inbound (local ip \"localhost:*\"))\n\
             (allow network-outbound (remote ip \"localhost:*\"))\n",
        );
        // The last rule that fits decides, so this comes after what is allowed, and
        // before the ports of its own services.
        for port in taken {
            rules.push_str(&format!(
                "(deny network-outbound (remote ip \"localhost:{port}\"))\n"
            ));
        }
    }
    for port in cage.ports {
        rules.push_str(&format!(
            "(allow network-bind (local ip \"localhost:{port}\"))\n\
             (allow network-inbound (local ip \"localhost:{port}\"))\n\
             (allow network-outbound (remote ip \"localhost:{port}\"))\n"
        ));
    }
    if !cage.ports.is_empty() {
        // The older kind of shared memory. PostgreSQL does not start without it.
        rules.push_str("(allow ipc-sysv-shm)\n(allow ipc-sysv-sem)\n");
    }
    for program in OUTSIDE_HELPERS {
        rules.push_str(&format!("(deny process-exec (literal \"{program}\"))\n"));
    }
    if !cage.open.is_empty() {
        // An agent talks to a service. Programs in Go have macOS check who answers,
        // and programs in Rust ask it how to get out. Neither service does anything
        // for them that reaches further than an answer.
        rules.push_str(
            "(allow mach-lookup\n  (global-name \"com.apple.trustd.agent\")\n  \
             (global-name \"com.apple.trustd\")\n  \
             (global-name \"com.apple.SystemConfiguration.configd\"))\n",
        );
    }
    for (number, path) in cage.hidden.iter().enumerate() {
        define(format!("HIDDEN{number}"), path);
        rules.push_str(&format!(
            "(deny file-read* file-write* (subpath (param \"HIDDEN{number}\")))\n"
        ));
    }
    // After what is hidden: the login of the agent in the cage lies in such a folder.
    for (number, path) in cage.open.iter().enumerate() {
        define(format!("OPEN{number}"), path);
        rules.push_str(&format!(
            "(allow file-read* file-write* (subpath (param \"OPEN{number}\")))\n"
        ));
    }
    command.arg("-p").arg(rules).arg("/bin/sh");
    command
}

/// Reads lines such as `n*:5353`, `n127.0.0.1:5173` and `n[::1]:5173`.
fn answering(list: &str) -> Vec<u16> {
    let mut ports: Vec<u16> = list
        .lines()
        .filter(|line| line.starts_with('n') && !line.contains("->"))
        .filter_map(|line| line.rsplit_once(':')?.1.parse().ok())
        .collect();
    ports.sort_unstable();
    ports.dedup();
    ports
}

fn bubblewrap(cage: &Cage<'_>) -> Command {
    let mut command = Command::new("bwrap");
    // A network of its own still has a working localhost, so `cage.localhost`
    // needs nothing extra here and reaches nothing of the user's.
    command.args(["--unshare-all", "--die-with-parent", "--new-session"]);
    command.args(["--ro-bind", "/", "/", "--dev", "/dev", "--proc", "/proc"]);
    for path in cage.hidden {
        if path.is_dir() {
            command.arg("--tmpfs").arg(path);
        } else if path.exists() {
            command.args(["--ro-bind", "/dev/null"]).arg(path);
        }
    }
    let open = cage.open.iter().map(PathBuf::as_path);
    for path in [cage.dir, cage.scratch].into_iter().chain(open) {
        command.arg("--bind").arg(path).arg(path);
    }
    command.arg("--chdir").arg(cage.dir).arg("--").arg("sh");
    command
}

/// Variables a check should not see. Toolchains need the rest of the user's
/// environment, so this removes secrets instead of listing what is allowed.
pub fn is_secret_variable(name: &str) -> bool {
    let name = name.to_uppercase();
    let telling = [
        "TOKEN",
        "SECRET",
        "PASSWORD",
        "PASSWD",
        "CREDENTIAL",
        "API_KEY",
        "APIKEY",
        "ACCESS_KEY",
        "PRIVATE_KEY",
        "COOKIE",
        "ANTHROPIC",
        "OPENAI",
        "CLAUDE",
    ];
    telling.iter().any(|word| name.contains(word))
        || matches!(
            name.as_str(),
            "SSH_AUTH_SOCK" | "SSH_AGENT_PID" | "GPG_AGENT_INFO" | "DATABASE_URL"
        )
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::fs;
    use std::net::TcpListener;

    struct Room {
        root: PathBuf,
    }

    impl Room {
        fn new() -> Self {
            let root =
                std::env::temp_dir().join(format!("aixlarity-cage-{}", uuid::Uuid::new_v4()));
            for folder in ["dir", "scratch", "outside", "hidden"] {
                fs::create_dir_all(root.join(folder)).unwrap();
            }
            fs::write(root.join("hidden/key"), "secret-value").unwrap();
            Self {
                root: fs::canonicalize(root).unwrap(),
            }
        }

        /// Success and everything the command printed.
        fn run(&self, sandbox: Sandbox, localhost: Option<&[u16]>, script: &str) -> (bool, String) {
            let hidden = [self.root.join("hidden")];
            let cage = Cage {
                dir: &self.root.join("dir"),
                scratch: &self.root.join("scratch"),
                hidden: &hidden,
                localhost,
                ports: &[],
                open: &[],
            };
            let output = sandbox.command(&cage, script).output().unwrap();
            let text = [output.stdout, output.stderr].concat();
            (
                output.status.success(),
                String::from_utf8_lossy(&text).into(),
            )
        }
    }

    impl Drop for Room {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    #[test]
    fn work_inside_succeeds_and_everything_else_is_refused() {
        let Some(sandbox) = Sandbox::detect() else {
            // Where nobody reads this line, a missing sandbox must not look like success.
            assert!(std::env::var_os("CI").is_none(), "{}", Sandbox::cure());
            eprintln!("skipped: no working sandbox here (already inside one?)");
            return;
        };
        let room = Room::new();
        let (ok, text) = room.run(
            sandbox,
            None,
            "echo a > made && echo b > ../scratch/made && cat made",
        );
        assert!(ok && text.trim() == "a", "{text}");

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let connect = format!("exec 3<>/dev/tcp/127.0.0.1/{port}");
        for (what, script) in [
            ("write next door", "echo x > ../outside/x"),
            ("write to home", "echo x > ~/aixlarity-cage-test"),
            ("follow a link out", "ln -s ../outside l && echo x > l/x"),
            ("read a credential", "cat ../hidden/key"),
            ("reach a local port", &format!("bash -c '{connect}'")),
            ("start a background job", "launchctl list"),
            ("control another app", "osascript -e 'return 1'"),
        ] {
            let (ok, text) = room.run(sandbox, None, script);
            assert!(!ok, "{what} worked: {text}");
            assert!(!text.contains("secret-value"), "{what}");
        }
        assert!(!room.root.join("outside/x").exists());

        // On Linux the cage has a localhost of its own, and ours stays out of reach.
        let script = format!("bash -c '{connect}'");
        let (ok, text) = room.run(sandbox, Some(&[]), &script);
        assert_eq!(ok, sandbox == Sandbox::Seatbelt, "{text}");
        // On macOS it does so because it is told which ports are taken.
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let taken = runtime.block_on(sandbox.taken_ports()).unwrap();
        assert_eq!(taken.contains(&port), sandbox == Sandbox::Seatbelt);
        let (ok, text) = room.run(sandbox, Some(&taken), &script);
        assert!(!ok, "{text}");
        // A server that it starts itself is what this is for.
        let server = "import socket\n\
                      a = socket.socket()\n\
                      a.bind(('127.0.0.1', 0))\n\
                      a.listen()\n\
                      socket.create_connection(a.getsockname())\n";
        let (ok, text) = room.run(sandbox, Some(&taken), &format!("python3 -c \"{server}\""));
        assert!(ok, "{text}");
    }

    /// Programs for dotfiles put links into the home folder, and so does GitHub in a
    /// codespace: there `~/.docker` leads elsewhere.
    #[test]
    fn what_is_hidden_may_be_a_link() {
        let Some(sandbox) = Sandbox::detect() else {
            assert!(std::env::var_os("CI").is_none(), "{}", Sandbox::cure());
            eprintln!("skipped: no working sandbox here (already inside one?)");
            return;
        };
        let room = Room::new();
        let at = |name: &str| room.root.join(name);
        std::os::unix::fs::symlink(at("hidden"), at("folder")).unwrap();
        std::os::unix::fs::symlink(at("hidden/key"), at("file")).unwrap();
        std::os::unix::fs::symlink(at("nowhere"), at("broken")).unwrap();
        for name in ["folder", "file", "broken"] {
            let cage = Cage {
                dir: &at("dir"),
                scratch: &at("scratch"),
                hidden: &[at(name)],
                localhost: None,
                ports: &[],
                open: &[],
            };
            let run = |script: &str| sandbox.command(&cage, script).output().unwrap();
            assert!(run("true").status.success(), "{name}: no cage");
            if name != "broken" {
                let output = run("cat ../hidden/key ../folder/key ../file");
                let text = String::from_utf8_lossy(&output.stdout);
                assert!(!text.contains("secret-value"), "{name}");
            }
        }
    }

    #[test]
    fn ports_in_use_are_read_from_the_list() {
        let list =
            "p1\nf5\nn*:5353\nn127.0.0.1:5173\nn[::1]:5173\nn10.0.0.2:61784->1.1.1.1:443\nn*:*\n";
        assert_eq!(answering(list), [5173, 5353]);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn temporary_files_go_where_they_may() {
        let room = Room::new();
        let programs = room.root.join("programs");
        install_programs(&programs).unwrap();
        // A folder as the user may have one.
        let place = room.root.join("scratch/of mine");
        fs::create_dir_all(&place).unwrap();
        let place = place.to_string_lossy();
        for (arguments, start) in [
            ("", "tmp."),
            ("-d", "tmp."),
            ("-d -t notes", "notes."),
            ("-dq", "tmp."),
            ("./here.XXXX", ""),
        ] {
            let script = format!("cd ../scratch && mktemp {arguments}");
            let output = std::process::Command::new("/bin/sh")
                .args(["-c", &script])
                .current_dir(room.root.join("dir"))
                .env("PATH", format!("{}:/usr/bin:/bin", programs.display()))
                .env("TMPDIR", &*place)
                .output()
                .unwrap();
            let made = String::from_utf8_lossy(&output.stdout).trim().to_string();
            let wanted = match start {
                "" => "./here.".to_string(),
                start => format!("{place}/{start}"),
            };
            assert!(
                output.status.success() && made.starts_with(&wanted),
                "{arguments}: {made}"
            );
        }
    }

    #[test]
    fn recognizes_variables_that_carry_secrets() {
        for secret in [
            // In a codespace, both of them are there for every program.
            "ANTHROPIC_API_KEY",
            "GITHUB_TOKEN",
            "aws_secret_access_key",
            "SSH_AUTH_SOCK",
        ] {
            assert!(is_secret_variable(secret), "{secret}");
        }
        for fine in ["PATH", "HOME", "CARGO_HOME", "LANG"] {
            assert!(!is_secret_variable(fine), "{fine}");
        }
    }
}
