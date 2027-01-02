//! JSON-RPC over the input and output of a program, one message per line.
//!
//! Codex' app server and the Agent Client Protocol both speak it, in both
//! directions: the agent asks us things, too, and may do so before it has answered
//! what we asked.

use std::fs::File;
use std::io::{self, Write as _};
use std::path::Path;
use std::time::Duration;

use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines};
use tokio::process::{ChildStdin, ChildStdout};

use crate::goals::process::{Group, Signal};

#[derive(Clone, Debug, PartialEq)]
pub struct Fault {
    pub code: i64,
    pub text: String,
    pub data: Value,
}

impl Fault {
    /// For what we do not offer, or do not want to give.
    pub fn no_such_method(method: &str) -> Self {
        Self {
            code: -32601,
            text: format!("{method} is not available here"),
            data: Value::Null,
        }
    }
}

#[derive(Debug)]
pub enum Heard {
    /// The agent wants an answer.
    Asked {
        id: Value,
        method: String,
        params: Value,
    },
    Told {
        method: String,
        params: Value,
    },
    Answered {
        id: u64,
        result: Result<Value, Fault>,
    },
    /// It closed its output.
    Over,
}

pub struct Line {
    pub group: Group,
    /// `None` once we have nothing more to say.
    input: Option<ChildStdin>,
    output: Lines<BufReader<ChildStdout>>,
    asked: u64,
    /// Everything that was said, for whoever has to find out what went wrong.
    copy: Option<File>,
}

impl Line {
    /// `command` needs pipes for its input and output.
    pub fn open(command: std::process::Command, copy: &Path) -> io::Result<Self> {
        let mut line = Self::quiet(command)?;
        line.copy = File::create(copy).ok();
        Ok(line)
    }

    pub fn quiet(command: std::process::Command) -> io::Result<Self> {
        let mut group = Group::spawn(command)?;
        let input = group.child.stdin.take();
        let output = group.child.stdout.take().expect("the output is a pipe");
        Ok(Self {
            group,
            input,
            output: BufReader::new(output).lines(),
            asked: 0,
            copy: None,
        })
    }

    /// Nothing is lost if this is dropped before it is done.
    pub async fn hear(&mut self) -> Heard {
        loop {
            let Ok(Some(line)) = self.output.next_line().await else {
                return Heard::Over;
            };
            self.write_down("<", &line);
            // Some programs also print hints there. Those are not for us.
            let Ok(mut message) = serde_json::from_str::<Value>(&line) else {
                continue;
            };
            let params = message["params"].take();
            let id = message["id"].take();
            match (message["method"].as_str(), id) {
                (Some(method), Value::Null) => {
                    let method = method.to_string();
                    return Heard::Told { method, params };
                }
                (Some(method), id) => {
                    let method = method.to_string();
                    return Heard::Asked { id, method, params };
                }
                (None, id) => {
                    let Some(id) = id.as_u64() else {
                        continue;
                    };
                    let result = match message["error"].take() {
                        Value::Null => Ok(message["result"].take()),
                        mut error => Err(Fault {
                            code: error["code"].as_i64().unwrap_or(0),
                            text: error["message"].as_str().unwrap_or("").to_string(),
                            data: error["data"].take(),
                        }),
                    };
                    return Heard::Answered { id, result };
                }
            }
        }
    }

    /// The number under which the answer comes.
    pub async fn ask(&mut self, method: &str, params: Value) -> u64 {
        self.asked += 1;
        let id = self.asked;
        self.say(json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}))
            .await;
        id
    }

    pub async fn tell(&mut self, method: &str, params: Value) {
        self.say(json!({"jsonrpc": "2.0", "method": method, "params": params}))
            .await;
    }

    pub async fn answer(&mut self, id: Value, result: Result<Value, Fault>) {
        let message = match result {
            Ok(result) => json!({"jsonrpc": "2.0", "id": id, "result": result}),
            Err(Fault { code, text, .. }) => {
                json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": text}})
            }
        };
        self.say(message).await;
    }

    /// Account replies may contain addresses. Do not trace either direction.
    pub async fn private(&mut self, method: &str, params: Value) -> Result<Value, Fault> {
        let copy = self.copy.take();
        let result = self.settle(method, params).await;
        self.copy = copy;
        result
    }

    /// Ask, and wait for that answer. Only before there is work: whatever the agent
    /// wants in the meantime is turned down.
    pub async fn settle(&mut self, method: &str, params: Value) -> Result<Value, Fault> {
        let wanted = self.ask(method, params).await;
        loop {
            match self.hear().await {
                Heard::Answered { id, result } if id == wanted => return result,
                Heard::Asked { id, method, .. } => {
                    self.answer(id, Err(Fault::no_such_method(&method))).await;
                }
                Heard::Over => {
                    return Err(Fault {
                        code: 0,
                        text: String::new(),
                        data: Value::Null,
                    })
                }
                Heard::Answered { .. } | Heard::Told { .. } => {}
            }
        }
    }

    /// Let it end by itself, which saves its session, and make sure that it does.
    pub async fn close(mut self) {
        drop(self.input.take());
        let patient = tokio::time::timeout(Duration::from_secs(3), self.group.wait());
        if patient.await.is_err() {
            self.group.signal(Signal::Interrupt);
            let _ = tokio::time::timeout(Duration::from_secs(3), self.group.wait()).await;
        }
    }

    async fn say(&mut self, message: Value) {
        let line = format!("{message}\n");
        self.write_down(">", line.trim_end());
        // An agent that is gone says so itself, by closing its output.
        if let Some(input) = &mut self.input {
            let _ = input.write_all(line.as_bytes()).await;
            let _ = input.flush().await;
        }
    }

    fn write_down(&mut self, who: &str, line: &str) {
        if let Some(copy) = &mut self.copy {
            let _ = writeln!(copy, "{who} {line}");
        }
    }
}
