//! Command line construction for launching external executables (pure logic).
//!
//! Phase 1a target per DECISIONS D-005 / S-006 and docs/SECURITY.md §4: every
//! launch goes through one tested builder; user input is never interpolated into
//! a command string. Arguments are escaped per `CommandLineToArgvW` rules, and
//! cmd.exe metacharacters are handled separately (this module).
//!
//! # Two modes
//!
//! - [`EscapeMode::CreateProcess`] (default): the output is a command line for
//!   `CreateProcessW` / `ShellExecuteExW`. Arguments are quoted per
//!   `CommandLineToArgvW`; shell metacharacters (`&`, `|`, `%`, ...) are left
//!   alone because no shell parses this string.
//! - [`EscapeMode::Cmd`]: additionally makes every component survive one pass
//!   through cmd.exe's parser (e.g. a batch target or a `cmd.exe /c` tail). The
//!   component is first argv-quoted, then every cmd metacharacter is prefixed
//!   with `^` (including the argv quotes and the separating spaces, because
//!   caret-escaping makes cmd treat the quotes as literal). When cmd removes the
//!   carets the argv-quoted form is restored for the next parser.
//!
//! # Unescapable input
//!
//! cmd.exe expands `%NAME%` (environment) and, with delayed expansion, `!`
//! variables even inside quotes, and there is no reliable escape for them in
//! every context; a carriage return, line feed, or NUL would split or truncate
//! the command. [`EscapeMode::Cmd`] therefore rejects those characters with
//! [`CommandLineError::CmdUnescapable`] instead of guessing — the caller must
//! surface a validation error, never silently mangle the user's item.
//!
//! # Assumptions (to verify in the Phase 1b Windows spike)
//!
//! - The exact caret-escaping scheme above is the layering used for cmd targets;
//!   it must be checked on Windows 11 24H2 against `cmd.exe /c` and `.bat`
//!   targets before launch ships. The pure-logic contract (round trip through a
//!   cmd caret-removal pass, then `CommandLineToArgvW`) is tested here.
//! - Elevated launch (`runas`) and cwd passing are out of scope for this module;
//!   docs/DECISIONS leave the cwd mechanism to a spike.
//! - A double quote in the executable path is rejected: no valid Win32 path
//!   contains one, so its presence means the caller built the path wrongly.

use std::fmt;

use thiserror::Error;

/// Characters cmd.exe gives syntactic meaning to (outside of variable expansion).
const CMD_METACHARACTERS: [char; 10] = ['^', '&', '|', '<', '>', '(', ')', '"', ' ', '\t'];

/// Parse-layer selector for [`CommandLineBuilder`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum EscapeMode {
    /// A command line for `CreateProcessW` / `ShellExecuteExW` (argv escaping only).
    #[default]
    CreateProcess,
    /// A command line that must survive one cmd.exe parse as well (argv escaping
    /// plus cmd metacharacter escaping).
    Cmd,
}

/// Which component of a command line cannot be escaped for cmd.exe.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CmdComponent {
    /// The executable path (first token).
    Executable,
    /// An argument, identified by its zero-based index.
    Argument(usize),
}

impl fmt::Display for CmdComponent {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Executable => formatter.write_str("the executable path"),
            Self::Argument(index) => write!(formatter, "argument {index}"),
        }
    }
}

/// A command line that cannot be built safely from the given input.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum CommandLineError {
    /// The executable path is empty.
    #[error("the executable path is empty")]
    EmptyExecutable,
    /// The executable path contains a NUL character.
    #[error("the executable path contains a NUL character")]
    NulInExecutable,
    /// The executable path contains a double quote; no valid Win32 path can.
    #[error("the executable path contains a double quote")]
    ExecutableContainsQuote,
    /// An argument contains a NUL character.
    #[error("argument {index} contains a NUL character")]
    NulInArgument {
        /// Zero-based argument index.
        index: usize,
    },
    /// A component contains a character cmd.exe cannot represent safely.
    #[error("{component} contains {character:?}, which cannot be escaped for cmd.exe")]
    CmdUnescapable {
        /// Component that contains the character.
        component: CmdComponent,
        /// The offending character.
        character: char,
    },
}

/// Builds command lines for external process launches.
///
/// See the module documentation for the two escaping modes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CommandLineBuilder {
    mode: EscapeMode,
}

impl CommandLineBuilder {
    /// A builder for `CreateProcessW` / `ShellExecuteExW` command lines.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            mode: EscapeMode::CreateProcess,
        }
    }

    /// A builder for command lines that cmd.exe also parses.
    #[must_use]
    pub const fn for_cmd() -> Self {
        Self {
            mode: EscapeMode::Cmd,
        }
    }

    /// This builder's escape mode.
    #[must_use]
    pub const fn mode(&self) -> EscapeMode {
        self.mode
    }

    /// Build the command line: the quoted executable followed by the quoted
    /// arguments, separated by single spaces.
    ///
    /// # Errors
    ///
    /// Returns [`CommandLineError`] when the input cannot be represented safely
    /// (empty executable, embedded NUL, a double quote in the executable path, or
    /// a character cmd.exe cannot round-trip in [`EscapeMode::Cmd`]).
    pub fn build(&self, executable: &str, args: &[String]) -> Result<String, CommandLineError> {
        Self::validate_executable(executable)?;

        let mut command_line = String::new();
        match self.mode {
            EscapeMode::CreateProcess => {
                command_line.push_str(&quote_argument(executable));
            }
            EscapeMode::Cmd => {
                Self::push_cmd_component(&mut command_line, CmdComponent::Executable, executable)?;
            }
        }

        if !args.is_empty() {
            command_line.push(' ');
            command_line.push_str(&self.parameters(args)?);
        }
        Ok(command_line)
    }

    /// Encode lpParameters for ShellExecuteExW, which takes the executable separately.
    pub fn parameters(&self, args: &[String]) -> Result<String, CommandLineError> {
        let mut command_line = String::new();
        for (index, argument) in args.iter().enumerate() {
            if argument.contains('\0') {
                return Err(CommandLineError::NulInArgument { index });
            }
            if index > 0 {
                command_line.push(' ');
            }
            match self.mode {
                EscapeMode::CreateProcess => command_line.push_str(&quote_argument(argument)),
                EscapeMode::Cmd => {
                    Self::push_cmd_component(
                        &mut command_line,
                        CmdComponent::Argument(index),
                        argument,
                    )?;
                }
            }
        }

        Ok(command_line)
    }

    fn validate_executable(executable: &str) -> Result<(), CommandLineError> {
        if executable.is_empty() {
            return Err(CommandLineError::EmptyExecutable);
        }
        if executable.contains('\0') {
            return Err(CommandLineError::NulInExecutable);
        }
        if executable.contains('"') {
            return Err(CommandLineError::ExecutableContainsQuote);
        }
        Ok(())
    }

    /// Append one argv-quoted component, caret-escaped for cmd.exe.
    fn push_cmd_component(
        output: &mut String,
        component: CmdComponent,
        value: &str,
    ) -> Result<(), CommandLineError> {
        let quoted = quote_argument(value);
        for character in quoted.chars() {
            match character {
                '%' | '!' | '\r' | '\n' | '\0' => {
                    return Err(CommandLineError::CmdUnescapable {
                        component,
                        character,
                    });
                }
                _ if CMD_METACHARACTERS.contains(&character) => {
                    output.push('^');
                    output.push(character);
                }
                _ => output.push(character),
            }
        }
        Ok(())
    }
}

/// Quote one argument per `CommandLineToArgvW` rules.
///
/// The result is unquoted when the argument is non-empty and contains no space,
/// tab, or double quote. Otherwise it is wrapped in double quotes with backslashes
/// doubled before an embedded quote (so the quote stays literal) and before the
/// closing quote (so a trailing backslash is not mistaken for an escape).
#[must_use]
pub fn quote_argument(argument: &str) -> String {
    if !argument.is_empty() && !argument.contains([' ', '\t', '"']) {
        return argument.to_owned();
    }

    let mut quoted = String::with_capacity(argument.len() + 2);
    quoted.push('"');

    let mut backslashes = 0usize;
    for character in argument.chars() {
        match character {
            '\\' => {
                backslashes += 1;
                quoted.push('\\');
            }
            '"' => {
                // Backslashes before a quote must be doubled, plus one to escape
                // the quote itself: 2n + 1 backslashes, then a literal quote.
                for _ in 0..=backslashes {
                    quoted.push('\\');
                }
                backslashes = 0;
                quoted.push('"');
            }
            _ => {
                backslashes = 0;
                quoted.push(character);
            }
        }
    }

    // Before the closing quote the backslash count must be even (2n).
    for _ in 0..backslashes {
        quoted.push('\\');
    }
    quoted.push('"');
    quoted
}

#[cfg(test)]
mod tests {
    use super::*;

    fn owned(arguments: &[&str]) -> Vec<String> {
        arguments
            .iter()
            .map(|argument| (*argument).to_owned())
            .collect()
    }

    fn direct() -> CommandLineBuilder {
        CommandLineBuilder::new()
    }

    fn cmd() -> CommandLineBuilder {
        CommandLineBuilder::for_cmd()
    }

    fn build_direct(executable: &str, arguments: &[&str]) -> String {
        direct()
            .build(executable, &owned(arguments))
            .expect("direct build must succeed")
    }

    fn build_cmd(executable: &str, arguments: &[&str]) -> String {
        cmd()
            .build(executable, &owned(arguments))
            .expect("cmd build must succeed")
    }

    /// `CommandLineToArgvW`-compatible reference parser for round-trip tests.
    ///
    /// Uses the standard rules: whitespace outside quotes separates arguments;
    /// `2n` backslashes before a quote become `n` backslashes and toggle quoting;
    /// `2n + 1` backslashes before a quote become `n` backslashes and a literal
    /// quote; backslashes not followed by a quote are literal. The program-name
    /// quirk is irrelevant for the arguments this builder produces.
    fn parse_command_line(command_line: &str) -> Vec<String> {
        let mut arguments = Vec::new();
        let mut current = String::new();
        let mut in_quotes = false;
        let mut token_started = false;
        let mut characters = command_line.chars().peekable();

        while let Some(character) = characters.next() {
            match character {
                '\\' => {
                    let mut count = 1;
                    while characters.peek() == Some(&'\\') {
                        characters.next();
                        count += 1;
                    }
                    if characters.peek() == Some(&'"') {
                        for _ in 0..count / 2 {
                            current.push('\\');
                        }
                        if count % 2 == 1 {
                            current.push('"');
                        } else {
                            in_quotes = !in_quotes;
                        }
                        characters.next();
                    } else {
                        for _ in 0..count {
                            current.push('\\');
                        }
                    }
                    token_started = true;
                }
                '"' => {
                    in_quotes = !in_quotes;
                    token_started = true;
                }
                ' ' | '\t' if !in_quotes => {
                    if token_started {
                        arguments.push(std::mem::take(&mut current));
                        token_started = false;
                    }
                }
                other => {
                    current.push(other);
                    token_started = true;
                }
            }
        }

        if token_started {
            arguments.push(current);
        }
        arguments
    }

    /// Remove one cmd.exe caret-escaping layer.
    fn cmd_unescape(line: &str) -> String {
        let mut output = String::with_capacity(line.len());
        let mut characters = line.chars();
        while let Some(character) = characters.next() {
            if character == '^' {
                if let Some(escaped) = characters.next() {
                    output.push(escaped);
                }
            } else {
                output.push(character);
            }
        }
        output
    }

    /// Assert that every cmd metacharacter in the line is caret-escaped and that
    /// every caret escapes one, i.e. a single cmd parse can only yield our argv
    /// quoting back.
    fn assert_cmd_escaped(line: &str) {
        let characters: Vec<char> = line.chars().collect();
        let mut index = 0;
        while index < characters.len() {
            let character = characters[index];
            if character == '^' {
                let escaped = characters.get(index + 1).copied().unwrap_or_else(|| {
                    panic!("dangling caret at the end of the command line: {line:?}")
                });
                assert!(
                    CMD_METACHARACTERS.contains(&escaped),
                    "caret escapes a non-metacharacter {escaped:?}: {line:?}"
                );
                index += 2;
            } else {
                // Single spaces separate the command line components; every other
                // metacharacter must have been caret-escaped.
                assert!(
                    character == ' ' || !CMD_METACHARACTERS.contains(&character),
                    "unescaped cmd metacharacter {character:?}: {line:?}"
                );
                index += 1;
            }
        }
    }

    fn assert_argv_round_trip(command_line: &str, executable: &str, arguments: &[&str]) {
        let parsed = parse_command_line(command_line);
        assert_eq!(parsed.len(), arguments.len() + 1, "argv: {parsed:?}");
        assert_eq!(parsed[0], executable);
        for (position, argument) in arguments.iter().enumerate() {
            assert_eq!(parsed[position + 1], *argument, "argument {position}");
        }
    }

    #[test]
    fn simple_command_line_has_no_quotes() {
        assert_eq!(
            build_direct("C:\\Windows\\System32\\notepad.exe", &["file.txt"]),
            "C:\\Windows\\System32\\notepad.exe file.txt"
        );
    }

    #[test]
    fn executable_with_spaces_is_quoted() {
        assert_eq!(
            build_direct("C:\\Program Files\\Orbit Hub\\orbit.exe", &[]),
            "\"C:\\Program Files\\Orbit Hub\\orbit.exe\""
        );
    }

    #[test]
    fn empty_argument_is_quoted() {
        assert_eq!(build_direct("a.exe", &[""]), "a.exe \"\"");
    }

    #[test]
    fn argument_with_space_is_quoted() {
        assert_eq!(build_direct("a.exe", &["two words"]), "a.exe \"two words\"");
    }

    #[test]
    fn argument_with_tab_is_quoted() {
        assert_eq!(build_direct("a.exe", &["a\tb"]), "a.exe \"a\tb\"");
    }

    #[test]
    fn embedded_quote_is_backslash_escaped() {
        assert_eq!(
            build_direct("a.exe", &["say \"hi\""]),
            "a.exe \"say \\\"hi\\\"\""
        );
    }

    #[test]
    fn trailing_backslashes_are_doubled_before_the_closing_quote() {
        assert_eq!(
            build_direct("a.exe", &["C:\\dir with space\\"]),
            "a.exe \"C:\\dir with space\\\\\""
        );
        assert_eq!(build_direct("a.exe", &["C:\\dir\\"]), "a.exe C:\\dir\\");
    }

    #[test]
    fn leading_backslashes_are_literal() {
        assert_eq!(
            build_direct("C:\\app.exe", &["\\\\server\\share\\file"]),
            "C:\\app.exe \\\\server\\share\\file"
        );
    }

    #[test]
    fn direct_mode_leaves_shell_metacharacters_alone() {
        let line = build_direct("a.exe", &["x&y", "a|b", "%PATH%", "c>d", "e^f"]);
        assert_eq!(line, "a.exe x&y a|b %PATH% c>d e^f");
        assert_argv_round_trip(&line, "a.exe", &["x&y", "a|b", "%PATH%", "c>d", "e^f"]);
    }

    #[test]
    fn argv_round_trip_for_tricky_arguments() {
        let executable = "C:\\Program Files\\Orbit Hub\\orbit.exe";
        let arguments = [
            "",
            " ",
            "\t",
            "a b",
            "quote\"inside",
            "\"",
            "\\",
            "\\\\",
            "C:\\dir with space\\",
            "C:\\dir\\\\",
            "\\\\server\\share",
            "-Dname=\"a b\"",
            "a\\\"b",
            "unicode 你好 — ok",
        ];
        let line = build_direct(executable, &arguments);
        assert_argv_round_trip(&line, executable, &arguments);
    }

    #[test]
    fn argv_round_trip_for_every_ascii_punctuation_character() {
        for byte in 0x20u8..=0x7e {
            let character = char::from(byte);
            if character == '"' {
                // A quote in the executable path is rejected; arguments are fine.
                let line = build_direct("x.exe", &["a\"b"]);
                assert_argv_round_trip(&line, "x.exe", &["a\"b"]);
                continue;
            }
            let argument = format!("a{character}b");
            let arguments = [argument.as_str()];
            let line = build_direct("x.exe", &arguments);
            assert_argv_round_trip(&line, "x.exe", &arguments);
        }
    }

    #[test]
    fn quote_argument_matches_expected_forms() {
        assert_eq!(quote_argument("plain"), "plain");
        assert_eq!(quote_argument(""), "\"\"");
        assert_eq!(quote_argument("a b"), "\"a b\"");
        assert_eq!(quote_argument("a\tb"), "\"a\tb\"");
        assert_eq!(quote_argument("a\\b"), "a\\b");
        assert_eq!(quote_argument("a\\\"b"), "\"a\\\\\\\"b\"");
        assert_eq!(quote_argument("a b\\"), "\"a b\\\\\"");
    }

    #[test]
    fn empty_executable_is_rejected() {
        assert_eq!(
            direct().build("", &[]),
            Err(CommandLineError::EmptyExecutable)
        );
    }

    #[test]
    fn nul_in_executable_is_rejected() {
        assert_eq!(
            direct().build("a\0b.exe", &[]),
            Err(CommandLineError::NulInExecutable)
        );
    }

    #[test]
    fn quote_in_executable_is_rejected() {
        assert_eq!(
            direct().build("a\"b.exe", &[]),
            Err(CommandLineError::ExecutableContainsQuote)
        );
    }

    #[test]
    fn nul_in_argument_is_rejected_with_its_index() {
        let arguments = owned(&["fine", "bad\0arg"]);
        assert_eq!(
            direct().build("a.exe", &arguments),
            Err(CommandLineError::NulInArgument { index: 1 })
        );
    }

    #[test]
    fn cmd_mode_escapes_metacharacters() {
        let line = build_cmd("C:\\Program Files\\app.exe", &["/c", "echo hi & dir"]);
        assert_eq!(
            line,
            "^\"C:\\Program^ Files\\app.exe^\" /c ^\"echo^ hi^ ^&^ dir^\""
        );
        assert_cmd_escaped(&line);
        assert_argv_round_trip(
            &cmd_unescape(&line),
            "C:\\Program Files\\app.exe",
            &["/c", "echo hi & dir"],
        );
    }

    #[test]
    fn cmd_mode_escapes_caret_and_other_metacharacters() {
        let line = build_cmd("a.exe", &["a^b", "a|b", "a<b", "a>b", "a(b)c", "x&y"]);
        assert_eq!(line, "a.exe a^^b a^|b a^<b a^>b a^(b^)c x^&y");
        assert_cmd_escaped(&line);
        assert_argv_round_trip(
            &cmd_unescape(&line),
            "a.exe",
            &["a^b", "a|b", "a<b", "a>b", "a(b)c", "x&y"],
        );
    }

    #[test]
    fn cmd_mode_round_trip_for_tricky_arguments() {
        let executable = "C:\\Program Files\\Orbit Hub\\orbit.exe";
        let arguments = ["", "a b", "a\tb", "quote\"inside", "C:\\dir with space\\"];
        let line = build_cmd(executable, &arguments);
        assert_cmd_escaped(&line);
        assert_argv_round_trip(&cmd_unescape(&line), executable, &arguments);
    }

    #[test]
    fn cmd_mode_rejects_environment_expansion_characters() {
        assert_eq!(
            cmd().build("a.exe", &owned(&["%PATH%"])),
            Err(CommandLineError::CmdUnescapable {
                component: CmdComponent::Argument(0),
                character: '%',
            })
        );
        assert_eq!(
            cmd().build("a.exe", &owned(&["bang!"])),
            Err(CommandLineError::CmdUnescapable {
                component: CmdComponent::Argument(0),
                character: '!',
            })
        );
        assert_eq!(
            cmd().build("a.exe", &owned(&["with\rreturn"])),
            Err(CommandLineError::CmdUnescapable {
                component: CmdComponent::Argument(0),
                character: '\r',
            })
        );
        assert_eq!(
            cmd().build("a.exe", &owned(&["with\nfeed"])),
            Err(CommandLineError::CmdUnescapable {
                component: CmdComponent::Argument(0),
                character: '\n',
            })
        );
    }

    #[test]
    fn cmd_mode_rejects_metacharacters_in_the_executable_path() {
        assert_eq!(
            cmd().build("C:\\100%\\a.exe", &[]),
            Err(CommandLineError::CmdUnescapable {
                component: CmdComponent::Executable,
                character: '%',
            })
        );
    }

    #[test]
    fn cmd_mode_still_rejects_nul_in_arguments_before_cmd_escaping() {
        assert_eq!(
            cmd().build("a.exe", &owned(&["a\0b"])),
            Err(CommandLineError::NulInArgument { index: 0 })
        );
    }

    #[test]
    fn cmd_mode_empty_argument_is_double_escaped() {
        let line = build_cmd("a.exe", &[""]);
        assert_eq!(line, "a.exe ^\"^\"");
        assert_argv_round_trip(&cmd_unescape(&line), "a.exe", &[""]);
    }

    #[test]
    fn cmd_mode_unicode_passes_through() {
        let line = build_cmd("a.exe", &["你好 world"]);
        assert_cmd_escaped(&line);
        assert_argv_round_trip(&cmd_unescape(&line), "a.exe", &["你好 world"]);
    }

    #[test]
    fn mode_accessors_and_default() {
        assert_eq!(direct().mode(), EscapeMode::CreateProcess);
        assert_eq!(cmd().mode(), EscapeMode::Cmd);
        assert_eq!(CommandLineBuilder::default(), direct());
        assert_eq!(CommandLineBuilder::new().mode(), EscapeMode::CreateProcess);
    }

    #[test]
    fn errors_have_readable_messages() {
        assert_eq!(
            CommandLineError::NulInArgument { index: 3 }.to_string(),
            "argument 3 contains a NUL character"
        );
        assert_eq!(
            CommandLineError::CmdUnescapable {
                component: CmdComponent::Argument(2),
                character: '%',
            }
            .to_string(),
            "argument 2 contains '%', which cannot be escaped for cmd.exe"
        );
        assert_eq!(
            CommandLineError::CmdUnescapable {
                component: CmdComponent::Executable,
                character: '!',
            }
            .to_string(),
            "the executable path contains '!', which cannot be escaped for cmd.exe"
        );
        assert_eq!(
            CommandLineError::ExecutableContainsQuote.to_string(),
            "the executable path contains a double quote"
        );
    }

    #[test]
    fn spaces_and_tabs_between_arguments_are_single_separators() {
        let line = build_direct("a.exe", &["one", "two", "three"]);
        assert_eq!(line, "a.exe one two three");
        assert!(!line.contains("  "));
    }

    #[test]
    fn builder_is_deterministic() {
        let first = build_cmd("a.exe", &["x y", "z"]);
        let second = build_cmd("a.exe", &["x y", "z"]);
        assert_eq!(first, second);
    }
}
