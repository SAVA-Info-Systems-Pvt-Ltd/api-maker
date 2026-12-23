//! The scripts of the kept answers. Redis knows a script it ran by a number and is sent that (`EVALSHA`) : its text, which is
//! longer than most of what it is about, goes there once for each run of Redis.

use std::sync::OnceLock;

/// A script which Redis runs.
pub(super) struct Script {
    text: &'static str,
    /// The SHA-1 digest of the text.
    number: OnceLock<String>,
}

impl Script {
    pub(super) const fn of(text: &'static str) -> Self {
        Self { text, number: OnceLock::new() }
    }

    /// The command which runs it, to which its keys and its arguments are still to be added.
    pub(super) fn command(&self) -> redis::Cmd {
        self.command_of(0, 0)
    }

    /// [`Self::command`], with room for so many arguments and for so many bytes of these.
    pub(super) fn command_of(&self, arguments: usize, bytes: usize) -> redis::Cmd {
        const NUMBER: usize = 40;
        let mut command = redis::Cmd::with_capacity(2 + arguments, "EVALSHA".len() + NUMBER + bytes);
        command.arg("EVALSHA");
        command.arg(self.number.get_or_init(|| am_crypto::hash::sha1_hex(self.text.as_bytes())));
        command
    }

    /// The same command with the text of the script.
    pub(super) fn in_full(&self, command: &redis::Cmd) -> redis::Cmd {
        let mut full = redis::cmd("EVAL");
        full.arg(self.text);
        for argument in command.args_iter().skip(2) {
            if let redis::Arg::Simple(argument) = argument {
                full.arg(argument);
            }
        }
        full
    }
}

/// Whether Redis does not know a script by its number (yet).
pub(super) fn is_unknown(error: &redis::RedisError) -> bool {
    error.code() == Some("NOSCRIPT")
}

/// Whether a Redis takes no script by its number : its user may not send that, or it is something like Redis which has no such
/// command.
pub(super) fn wants_texts(error: &redis::RedisError) -> bool {
    error.code() == Some("NOPERM") || error.detail().is_some_and(|detail| detail.starts_with("unknown command"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_script_is_sent_by_its_number_or_whole_with_the_same_arguments() {
        static ONE: Script = Script::of("return 1");
        let sent = |command: &redis::Cmd| -> Vec<String> {
            let text = |argument: redis::Arg<&[u8]>| match argument {
                redis::Arg::Simple(argument) => String::from_utf8(argument.to_vec()).expect("text"),
                _ => "?".to_owned(),
            };
            command.args_iter().map(text).collect()
        };
        let mut command = ONE.command();
        command.arg(1).arg("a key").arg("").arg(7);
        // (What `redis-cli SCRIPT LOAD "return 1"` says.)
        let number = "e0e1f9fabfc9d4800c877a703b823ac0578ff8db";
        assert_eq!(sent(&command), ["EVALSHA", number, "1", "a key", "", "7"]);
        assert_eq!(sent(&ONE.in_full(&command)), ["EVAL", "return 1", "1", "a key", "", "7"]);
    }

    #[test]
    fn what_a_redis_says_of_a_number_is_told_apart() {
        let said = |line: &str| {
            let said = redis::parse_redis_value(format!("-{line}\r\n").as_bytes()).expect("an answer");
            let error = said.extract_error().expect_err("an error");
            (is_unknown(&error), wants_texts(&error))
        };
        assert_eq!(said("NOSCRIPT No matching script. Please use EVAL."), (true, false));
        assert_eq!(said("NOPERM User web has no permissions to run the 'evalsha' command"), (false, true));
        assert_eq!(said("ERR unknown command 'EVALSHA', with args beginning with: 'e0e1' '1' "), (false, true));
        assert_eq!(said("ERR unknown command `EVALSHA`, with args beginning with: `e0e1`, `1`, "), (false, true));
        assert_eq!(said("OOM command not allowed when used memory > 'maxmemory'."), (false, false));
        assert_eq!(said("ERR user_script:1: unknown command inside"), (false, false));
        assert_eq!(said("LOADING Redis is loading the dataset in memory"), (false, false));
    }
}
