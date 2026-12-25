//! What a sandbox takes of its machine and what became of its runners, as its launcher says it
//! ([`am_agent::usage_frame`]) : the admin panel shows it beside the limits, and a run whose runner ended asks why.

use std::time::Duration;

use serde_json::Value;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

use crate::through::ThroughAgent;

/// How long the launcher of a sandbox may take to say what the sandbox takes.
const SAYS_WITHIN: Duration = Duration::from_secs(2);

/// What a sandbox takes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Usage {
    /// Its memory. `None` for a sandbox without a container of its own, whose system does not say it.
    pub memory: Option<Memory>,
    /// The time of processors it used since it started.
    pub processors: Option<Duration>,
    /// Its processes and threads.
    pub processes: Option<u64>,
    /// How many of its runners ended because of memory.
    pub full: u64,
    /// Its runners which are there.
    pub runners: Vec<RunnerUsage>,
    /// Its last runners which ended by themselves or because of memory, the last one last.
    pub ended: Vec<EndedRunner>,
}

/// The memory of a sandbox, in bytes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Memory {
    /// What it holds and can not give back.
    pub now: u64,
    /// The most it may take. `None` : as much as its machine has.
    pub most: Option<u64>,
    /// The most it held at a time.
    pub peak: u64,
}

/// A runner of a sandbox.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunnerUsage {
    /// Its process, as its container numbers it ([`crate::Hello::pid`]).
    pub pid: u32,
    /// What it holds for itself, in bytes, when the system says it.
    pub memory: Option<u64>,
}

/// A runner which ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EndedRunner {
    /// Its process, as its container numbered it.
    pub pid: u32,
    /// Why, when it was memory ([`am_agent::FULL_RUNNER`], [`am_agent::FULL_SANDBOX`], [`am_agent::FULL_HEAP`]).
    pub why: String,
    /// Its exit code, or the signal which ended it.
    pub how: String,
    /// What its runtime said of its memory last.
    pub said: String,
}

impl Usage {
    /// What the launcher answered, read. `None` for what is no answer of one.
    #[must_use]
    pub fn read(answer: &[u8]) -> Option<Self> {
        let answer: Value = serde_json::from_slice(answer).ok()?;
        if answer["t"] != "usage" {
            return None;
        }
        let pid = |of: &Value| of["pid"].as_u64().and_then(|pid| u32::try_from(pid).ok());
        let text = |of: &Value, name: &str| of[name].as_str().unwrap_or_default().to_owned();
        let list = |name: &str| answer[name].as_array().map(Vec::as_slice).unwrap_or_default();
        Some(Self {
            memory: answer["memory"]["now"].as_u64().map(|now| Memory {
                now,
                most: answer["memory"]["most"].as_u64(),
                peak: answer["memory"]["peak"].as_u64().unwrap_or(now),
            }),
            processors: answer["processors"]["micros"].as_u64().map(Duration::from_micros),
            processes: answer["processes"].as_u64(),
            full: answer["full"].as_u64().unwrap_or(0),
            runners: list("runners")
                .iter()
                .filter_map(|runner| Some(RunnerUsage { pid: pid(runner)?, memory: runner["memory"].as_u64() }))
                .collect(),
            ended: list("ended")
                .iter()
                .filter_map(|ended| {
                    Some(EndedRunner {
                        pid: pid(ended)?,
                        why: text(ended, "why"),
                        how: text(ended, "how"),
                        said: text(ended, "said"),
                    })
                })
                .collect(),
        })
    }

    /// What became of the runner of a process : the last one of that number which ended.
    #[must_use]
    pub fn ended(&self, pid: u32) -> Option<&EndedRunner> {
        self.ended.iter().rev().find(|ended| ended.pid == pid)
    }
}

impl ThroughAgent {
    /// What the sandbox takes, and what became of its runners. `None` when its launcher does not say it in time : the
    /// sandbox went, or its launcher is one of before.
    pub async fn usage(&self) -> Option<Usage> {
        let asked = async {
            let mut stream = self.reached().await.ok()?;
            stream.write_all(&am_agent::usage_frame(Some(self.token()))).await.ok()?;
            stream.flush().await.ok()?;
            let mut length = [0_u8; 4];
            stream.read_exact(&mut length).await.ok()?;
            let length = u32::from_be_bytes(length) as usize;
            if length > am_agent::MOST_USAGE {
                return None;
            }
            let mut answer = vec![0_u8; length];
            stream.read_exact(&mut answer).await.ok()?;
            Usage::read(&answer)
        };
        tokio::time::timeout(SAYS_WITHIN, asked).await.ok().flatten()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_launcher_says_is_read() {
        let said = br#"{"t":"usage","memory":{"now":104857600,"most":536870912,"peak":209715200},"processors":{"micros":1250000},"processes":12,"full":1,
            "runners":[{"pid":10,"runtime":"node","memory":52428800},{"pid":11,"runtime":"node"}],
            "ended":[{"pid":57,"runtime":"node","why":"","how":"exit code 1","said":""},{"pid":57,"runtime":"node","why":"heap","how":"signal 6","said":"out of \"memory\""}]}"#;
        let usage = Usage::read(said).expect("read");
        assert_eq!(usage.memory, Some(Memory { now: 100 << 20, most: Some(512 << 20), peak: 200 << 20 }));
        assert_eq!(usage.processors, Some(Duration::from_millis(1250)));
        assert_eq!((usage.processes, usage.full), (Some(12), 1));
        assert_eq!(
            usage.runners,
            [RunnerUsage { pid: 10, memory: Some(50 << 20) }, RunnerUsage { pid: 11, memory: None }]
        );
        // The last one of a number, should the system have given the number twice.
        let ended = usage.ended(57).expect("it ended");
        assert_eq!(
            (ended.why.as_str(), ended.how.as_str(), ended.said.as_str()),
            ("heap", "signal 6", "out of \"memory\"")
        );
        assert!(usage.ended(10).is_none());
    }

    #[test]
    fn what_a_system_does_not_say_is_left_out() {
        // A sandbox without a container of its own : no memory, no processors.
        let usage = Usage::read(br#"{"t":"usage","full":0,"runners":[{"pid":7,"runtime":"bun"}],"ended":[]}"#);
        let wanted = Usage { runners: vec![RunnerUsage { pid: 7, memory: None }], ..Usage::default() };
        assert_eq!(usage, Some(wanted));
        // A sandbox without a limit has no most ; a launcher of before refuses the question.
        let usage = Usage::read(br#"{"t":"usage","memory":{"now":5}}"#).expect("read");
        assert_eq!(usage.memory, Some(Memory { now: 5, most: None, peak: 5 }));
        for none in [br#"{"t":"refused","message":"no"}"#.as_slice(), b"[]", b"not json", b""] {
            assert_eq!(Usage::read(none), None);
        }
    }
}
