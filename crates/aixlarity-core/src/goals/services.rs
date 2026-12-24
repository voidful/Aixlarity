//! What tests need next to them: a database, or a server of the project itself.
//!
//! Many tests cannot run on files alone. One database for all agents would be the
//! easy way, and then they trip over each other's tables, and a test passes because
//! of what another ticket left behind. So every check gets services of its own, with
//! empty data and a port that nobody else uses, and they end with it.
//!
//! The project says once how they are started, in `.aixlarity/services.json`. That
//! file is protected like all of `.aixlarity`: whoever writes it decides what runs
//! next to every check.
//!
//! All of it is one shell script, `with-services`. A service has to live in the same
//! cage as the check that uses it: on Linux a cage has a network of its own, and
//! nothing outside could reach into it. And an agent that tries its work needs the
//! same thing as we do.

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io;
use std::net::TcpListener;
use std::path::Path;

use serde::{Deserialize, Serialize};

pub const FILE: &str = ".aixlarity/services.json";
pub const PROGRAM: &str = "with-services";
/// How the output of a failed check goes on with what its services had to say.
pub const LAST_WORDS: &str = "[Last words of the service";
/// The ports that a cage lets through, for the script to use.
pub const PORTS: &str = "AIXLARITY_PORTS";

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Services {
    /// In this order, each once the one before is ready.
    pub services: Vec<Service>,
    /// Agents may start them, too, and try their work before the checks do. On macOS
    /// this lets their commands reach everything that listens on this computer, so
    /// it takes a word of the user.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub agents_too: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Service {
    /// `db` leads to `$DB_PORT` and `$DB_DATA` in checks.
    pub name: String,
    /// Shell command that starts it and stays. Has `$PORT` to listen on and `$DATA`,
    /// an empty folder.
    pub run: String,
    /// Succeeds once it can be used. Not given: something listens on its port.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ready: Option<String>,
    #[serde(default = "default_start_seconds")]
    pub start_seconds: u32,
    /// For checks, such as `DATABASE_URL`. May use `$DB_PORT`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub env: BTreeMap<String, String>,
}

fn default_start_seconds() -> u32 {
    60
}

impl Services {
    /// What the project says it needs. No such file: nothing.
    pub fn of_project(root: &Path) -> Result<Option<Self>, String> {
        let text = match fs::read_to_string(root.join(FILE)) {
            Ok(text) => text,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(format!("{FILE}: {error}")),
        };
        let services: Self =
            serde_json::from_str(&text).map_err(|error| format!("{FILE}: {error}"))?;
        services.validate()?;
        Ok((!services.services.is_empty()).then_some(services))
    }

    pub fn validate(&self) -> Result<(), String> {
        let mut names = HashSet::new();
        for service in &self.services {
            let name = &service.name;
            let fail = |problem: &str| Err(format!("service '{name}': {problem}"));
            let fits = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_';
            if !name.starts_with(|c: char| c.is_ascii_lowercase()) || !name.chars().all(fits) {
                return fail(
                    "names have lower case letters, digits and '_', and begin with a letter",
                );
            }
            if !names.insert(name) {
                return fail("there are two with this name");
            }
            if service.run.trim().is_empty() {
                return fail("needs a command to run");
            }
            if service.start_seconds == 0 {
                return fail("start_seconds must be at least 1");
            }
            let is_variable = |name: &String| {
                name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
                    && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
            };
            if let Some(wrong) = service.env.keys().find(|name| !is_variable(name)) {
                return fail(&format!("'{wrong}' cannot be the name of a variable"));
            }
        }
        Ok(())
    }

    /// Variables that a check finds.
    pub fn variables(&self) -> Vec<String> {
        let of_one = |service: &Service| {
            let own = std::iter::once(service.port_variable());
            own.chain(service.env.keys().cloned()).collect::<Vec<_>>()
        };
        self.services.iter().flat_map(of_one).collect()
    }

    pub fn names(&self) -> Vec<&str> {
        self.services.iter().map(|it| it.name.as_str()).collect()
    }

    /// Ports that are free right now, one for each.
    pub fn free_ports(&self) -> io::Result<Vec<u16>> {
        // All of them stay taken until the last one is found, so that none comes twice.
        let taken: io::Result<Vec<TcpListener>> = self
            .services
            .iter()
            .map(|_| TcpListener::bind(("127.0.0.1", 0)))
            .collect();
        let port = |it: &TcpListener| it.local_addr().map(|address| address.port());
        taken?.iter().map(port).collect()
    }

    /// Put [`PROGRAM`] into `folder`.
    #[cfg(unix)]
    pub fn install(&self, folder: &Path) -> io::Result<()> {
        use std::os::unix::fs::PermissionsExt;
        let path = folder.join(PROGRAM);
        fs::create_dir_all(folder)?;
        fs::write(&path, self.script())?;
        fs::set_permissions(&path, PermissionsExt::from_mode(0o755))
    }

    #[cfg(not(unix))]
    pub fn install(&self, _: &Path) -> io::Result<()> {
        Ok(())
    }

    fn script(&self) -> String {
        let mut text = START.to_string();
        for (number, service) in self.services.iter().enumerate() {
            text += &service.script(number + 1);
        }
        text + &END.replace("LAST_WORDS", LAST_WORDS)
    }
}

impl Service {
    fn port_variable(&self) -> String {
        format!("{}_PORT", self.name.to_uppercase())
    }

    fn script(&self, number: usize) -> String {
        let name = &self.name;
        let port = self.port_variable();
        let data = format!("{}_DATA", name.to_uppercase());
        let ready = match &self.ready {
            Some(command) => quoted(command),
            None => quoted("is_open \"$PORT\""),
        };
        let mut text = format!(
            "\n# ---- {name}\n\
             {port}=$(port {number}) || exit 97\n\
             {data}=\"$place/{name}\"\n\
             export {port} {data}\n\
             mkdir \"${data}\"\n"
        );
        for (variable, value) in &self.env {
            let value = value
                .replace('\\', "\\\\")
                .replace('"', "\\\"")
                .replace('`', "\\`");
            text += &format!("export {variable}=\"{value}\"\n");
        }
        text += &format!(
            "PORT=${port} DATA=${data} sh -c {} > \"$place/{name}.log\" 2>&1 &\n\
             started=\"$! $started\"\n\
             PORT=${port} DATA=${data} ready {name} $! {} {ready}\n",
            quoted(&self.run),
            self.start_seconds,
        );
        text
    }
}

/// As one word for the shell.
pub fn quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}

const START: &str = r#"#!/bin/sh
# Starts what the tests of this project need, runs a command, and ends everything again.
# Aixlarity makes this from .aixlarity/services.json.
if [ $# -eq 0 ]; then
	echo "usage: with-services <command>" >&2
	exit 2
fi
place=$(mktemp -d "${TMPDIR:-/tmp}/services.XXXXXX") || exit 97
place=$(cd "$place" && pwd -P)
started=

# Children first: a server is often the child of a shell or of a package manager.
stop() {
	for child in $(pgrep -P "$2" 2>/dev/null); do stop "$1" "$child"; done
	kill "-$1" "$2" 2>/dev/null
}
finish() {
	status=$?
	trap - EXIT INT TERM
	# The shell has a word for everybody who is stopped. Nobody needs to read that.
	exec 2>/dev/null
	for one in $started; do
		stop TERM "$one"
		tries=0
		while kill -0 "$one" 2>/dev/null && [ $tries -lt 25 ]; do sleep 0.2; tries=$((tries + 1)); done
		stop KILL "$one"
	done
	rm -rf "$place"
	exit $status
}
trap finish EXIT
trap 'exit 130' INT TERM

is_open() {
	bash -c "exec 3<>/dev/tcp/127.0.0.1/$1" 2>/dev/null
}
# The ports are given where a cage lets no others through.
port() {
	given=$(echo "${AIXLARITY_PORTS:-}" | cut -d' ' -f"$1")
	if [ -n "$given" ]; then
		echo "$given"
		return
	fi
	tries=0
	while [ $tries -lt 50 ]; do
		tries=$((tries + 1))
		one=$(awk -v seed="$$$1$tries" 'BEGIN { srand(seed); print 20000 + int(rand() * 28000) }')
		is_open "$one" || { echo "$one"; return; }
	done
	exit 97
}
last_words() {
	[ -s "$place/$1.log" ] && tail -n 12 "$place/$1.log"
}
ready() {
	left=$(($3 * 5))
	until (eval "$4") >/dev/null 2>&1; do
		if ! kill -0 "$2" 2>/dev/null; then
			echo "[The service '$1' ended before it was ready. Its last words:]"
			last_words "$1"
			exit 97
		fi
		left=$((left - 1))
		if [ $left -le 0 ]; then
			echo "[The service '$1' was not ready after $3 s. Its last words:]"
			last_words "$1"
			exit 97
		fi
		sleep 0.2
	done
}
"#;

const END: &str = r#"
# ---- the command
"$@"
status=$?
if [ $status -ne 0 ]; then
	for log in "$place"/*.log; do
		name=$(basename "$log" .log)
		[ -s "$log" ] && echo "LAST_WORDS '$name':]" && last_words "$name"
	done
fi
exit $status
"#;

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::process::Command;

    fn services(json: &str) -> Services {
        serde_json::from_str(json).unwrap()
    }

    struct Room(std::path::PathBuf);

    impl Drop for Room {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// Exit code and what was said.
    fn run(services: &Services, command: &[&str]) -> (Option<i32>, String) {
        let name = format!("aixlarity-services-{}", uuid::Uuid::new_v4());
        let room = Room(std::env::temp_dir().join(name));
        services.install(&room.0).unwrap();
        let output = Command::new(room.0.join(PROGRAM))
            .args(command)
            .env("TMPDIR", &room.0)
            .output()
            .unwrap();
        // Only the program itself is left.
        assert_eq!(fs::read_dir(&room.0).unwrap().count(), 1);
        let text = [output.stdout, output.stderr].concat();
        (
            output.status.code(),
            String::from_utf8_lossy(&text).trim().to_string(),
        )
    }

    #[test]
    fn a_command_finds_its_services_ready() {
        // The second one needs the first, as an application needs its database.
        let two = services(
            r#"{"services": [
                {"name": "db", "run": "sleep 0.4; echo 7 > \"$DATA/up\"; exec sleep 100",
                 "ready": "test -e \"$DATA/up\"", "env": {"DB_URL": "db://`it's` \"me\":$DB_PORT"}},
                {"name": "web", "run": "echo \"$DB_URL\" > \"$DATA/url\"; exec sleep 100",
                 "ready": "test -s \"$DATA/url\""}
            ]}"#,
        );
        two.validate().unwrap();
        assert_eq!(two.variables(), ["DB_PORT", "DB_URL", "WEB_PORT"]);
        let script = "echo \"$DB_URL\"; test $DB_PORT != $WEB_PORT; echo $?; exit 3";
        let (code, said) = run(&two, &["sh", "-c", script]);
        assert_eq!(code, Some(3), "{said}");
        let (url, rest) = said.split_once('\n').unwrap();
        let port: u16 = url.rsplit_once(':').unwrap().1.parse().unwrap();
        assert!(port >= 1024);
        assert!(url.starts_with("db://`it's` \"me\":"), "{url}");
        assert_eq!(rest, "0");
    }

    #[test]
    fn it_says_which_service_did_not_come_up_and_why() {
        let broken =
            services(r#"{"services": [{"name": "db", "run": "echo no such table; exit 1"}]}"#);
        let (code, said) = run(&broken, &["echo", "never"]);
        assert_eq!(code, Some(97));
        assert!(said.contains("'db' ended before it was ready") && said.contains("no such table"));
        assert!(!said.contains("never"));

        let slow =
            services(r#"{"services": [{"name": "db", "run": "sleep 100", "start_seconds": 1}]}"#);
        let (code, said) = run(&slow, &["echo", "never"]);
        assert_eq!(code, Some(97));
        assert!(said.contains("'db' was not ready after 1 s"), "{said}");
    }

    #[test]
    fn mistakes_in_the_file_are_explained() {
        for (json, reason) in [
            (r#"{"name": "My DB", "run": "x"}"#, "lower case letters"),
            (r#"{"name": "db", "run": " "}"#, "needs a command"),
            (
                r#"{"name": "db", "run": "x", "env": {"A-B": "1"}}"#,
                "'A-B'",
            ),
        ] {
            let services = services(&format!("{{\"services\": [{json}]}}"));
            let error = services.validate().unwrap_err();
            assert!(error.contains(reason), "{error}");
        }
    }
}
