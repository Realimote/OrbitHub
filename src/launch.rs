//! Typed, side-effect free preparation shared by ring actions and draft tests.
use data_logic::config::{
    expand_known_vars, CategoryId, Config, Environment, Item, Shell, TerminalSettings,
};
use platform_logic::command_line::CommandLineBuilder;
use std::sync::Arc;

pub enum Request {
    Search {
        shown: Arc<Config>,
        row: crate::search::Row,
        action: crate::search::Action,
    },
    WindowsSettings,
    Link(&'static str),
    LogFolder(String),
    Saved {
        shown: Arc<Config>,
        category: CategoryId,
        id: String,
    },
    Test(Box<Item>),
}

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum Failure {
    #[error("selection changed")]
    Stale,
    #[error("unsupported target or arguments")]
    Invalid,
    #[error("missing file or directory")]
    Missing,
    #[error("shell dispatch failed")]
    Dispatch,
    #[error("user cancelled")]
    Cancelled,
    #[error("another launch is pending")]
    Busy,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Opened {
    Normal,
    Fallback,
}

pub type Outcome = Result<Opened, Failure>;

pub fn feedback(outcome: &Outcome) -> &'static str {
    match outcome {
        Ok(Opened::Normal) => "launchSent",
        Ok(Opened::Fallback) => "terminalFallback",
        Err(Failure::Invalid) => "invalidLaunch",
        Err(Failure::Stale) => "staleLaunch",
        Err(Failure::Missing) => "missingLaunch",
        Err(Failure::Dispatch) => "launchFailed",
        Err(Failure::Busy) => "launchBusy",
        Err(Failure::Cancelled) => "draftHelp",
    }
}

pub enum Plan {
    Document(String),
    Explorer(String),
    Open(String),
    Folder {
        path: String,
        new_window: bool,
    },
    App {
        path: String,
        params: String,
        cwd: String,
        admin: bool,
    },
    Packaged {
        id: String,
        params: String,
    },
    Terminal {
        shell: Shell,
        args: Vec<String>,
        cwd: String,
        admin: bool,
        prefer_wt: bool,
    },
}

pub fn admin(item: &Item) -> bool {
    matches!(
        item,
        Item::App {
            run_as_admin: true,
            ..
        } | Item::Command {
            run_as_admin: true,
            ..
        }
    )
}

pub fn visible(item: &&Item) -> bool {
    item.enabled() && !item.is_system() && !item.is_group()
}

fn path(raw: &str, env: &dyn Environment) -> Result<String, Failure> {
    if raw.chars().any(char::is_control) {
        return Err(Failure::Invalid);
    }
    let (expanded, _) = expand_known_vars(raw.trim(), Some(env));
    literal_path(&expanded)
}

/// Provider and index paths are literal. Never expand a percent sequence in a file name.
pub fn literal_path(expanded: &str) -> Result<String, Failure> {
    let value = expanded.replace('/', r"\");
    let b = value.as_bytes();
    let drive = b.len() >= 3 && b[0].is_ascii_alphabetic() && &b[1..3] == b":\\";
    let unc = value
        .strip_prefix(r"\\")
        .and_then(|p| p.split_once('\\'))
        .is_some_and(|(host, share)| {
            !host.is_empty() && !share.is_empty() && !share.starts_with('\\')
        });
    if !(drive || unc)
        || value
            .chars()
            .any(|ch| ch.is_control() || r#"<>|"?*"#.contains(ch))
        || value[if drive { 2 } else { 0 }..].contains(':')
        || value.split('\\').any(|part| part.ends_with(['.', ' ']))
    {
        return Err(Failure::Invalid);
    }
    Ok(value)
}

pub fn parameters(args: &[String], cmd: bool) -> Result<String, Failure> {
    if args.iter().any(|a| a.contains(['\r', '\n', '\0'])) {
        return Err(Failure::Invalid);
    }
    let builder = if cmd {
        CommandLineBuilder::for_cmd()
    } else {
        CommandLineBuilder::new()
    };
    builder.parameters(args).map_err(|_| Failure::Invalid)
}

pub fn prepare(request: Request, current: &Config, env: &dyn Environment) -> Result<Plan, Failure> {
    match request {
        Request::Search { shown, row, action } => {
            use crate::search::{Action, Target};
            if shown.settings.search != current.settings.search {
                return Err(Failure::Stale);
            }
            if !row.supports(action) || action == Action::Copy {
                return Err(Failure::Invalid);
            }
            let plan = match row.target {
                Target::Saved(category, id) => prepare(
                    Request::Saved {
                        shown,
                        category,
                        id,
                    },
                    current,
                    env,
                )?,
                Target::Indexed { packaged: true } => {
                    if !row.value.contains('!')
                        || row
                            .value
                            .chars()
                            .any(|c| c.is_control() || r#"\/:*?"<>|"#.contains(c))
                    {
                        return Err(Failure::Invalid);
                    }
                    Plan::Packaged {
                        id: row.value,
                        params: String::new(),
                    }
                }
                Target::Indexed { packaged: false } => {
                    let file = literal_path(&row.value)?;
                    if !file.to_ascii_lowercase().ends_with(".lnk")
                        && !file.to_ascii_lowercase().ends_with(".exe")
                    {
                        return Err(Failure::Invalid);
                    }
                    Plan::App {
                        path: file,
                        params: String::new(),
                        cwd: path("%USERPROFILE%", env)?,
                        admin: false,
                    }
                }
                Target::File(_, folder) => {
                    let path = literal_path(&row.value)?;
                    if folder {
                        Plan::Folder {
                            path,
                            new_window: false,
                        }
                    } else {
                        Plan::Document(path)
                    }
                }
                Target::Web => Plan::Open(web_url(&row.value)?),
                Target::Explorer => Plan::Explorer(row.value),
            };
            match (action, plan) {
                (Action::Open, p) => Ok(p),
                (
                    Action::Elevate,
                    Plan::App {
                        path, params, cwd, ..
                    },
                ) => Ok(Plan::App {
                    path,
                    params,
                    cwd,
                    admin: true,
                }),
                (
                    Action::Parent,
                    Plan::App { path, .. } | Plan::Document(path) | Plan::Folder { path, .. },
                ) => {
                    let dir = path
                        .trim_end_matches('\\')
                        .rfind('\\')
                        .ok_or(Failure::Invalid)?;
                    Ok(Plan::Folder {
                        path: literal_path(&path[..=dir])?,
                        new_window: false,
                    })
                }
                _ => Err(Failure::Invalid),
            }
        }
        Request::Link(url) => Ok(Plan::Open(web_url(url)?)),
        Request::LogFolder(path) => Ok(Plan::Folder {
            path: literal_path(&path)?,
            new_window: false,
        }),
        Request::WindowsSettings => Ok(Plan::Open("ms-settings:".into())),
        Request::Test(item) => item_plan(&item, &current.settings.terminal, env),
        Request::Saved {
            shown,
            category,
            id,
        } => {
            fn find<'a>(config: &'a Config, category: CategoryId, id: &str) -> Option<&'a Item> {
                config
                    .categories
                    .iter()
                    .find(|c| c.id == category)
                    .and_then(|c| {
                        c.items
                            .iter()
                            .filter(visible)
                            .find(|item| item.id() == Some(id))
                    })
            }
            let item = find(current, category, &id).ok_or(Failure::Stale)?;
            if find(&shown, category, &id) != Some(item)
                || (matches!(item, Item::Command { .. })
                    && shown.settings.terminal != current.settings.terminal)
            {
                return Err(Failure::Stale);
            }
            item_plan(item, &current.settings.terminal, env)
        }
    }
}

pub fn web_url(url: &str) -> Result<String, Failure> {
    if !url
        .split_once("://")
        .is_some_and(|(_, rest)| !rest.starts_with('/'))
        || url.contains(['"', '\\'])
        || url.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        return Err(Failure::Invalid);
    }
    let url = url::Url::parse(url).map_err(|_| Failure::Invalid)?;
    if !matches!(url.scheme(), "http" | "https") || !url.has_host() {
        return Err(Failure::Invalid);
    }
    Ok(url.into())
}

fn item_plan(
    item: &Item,
    defaults: &TerminalSettings,
    env: &dyn Environment,
) -> Result<Plan, Failure> {
    let cwd = |value: &Option<String>, default: &str| {
        path(
            value
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or(default),
            env,
        )
    };
    match item {
        Item::Url { url, .. } => web_url(url).map(Plan::Open),
        Item::Folder {
            path: raw,
            open_in_new_window,
            ..
        } => Ok(Plan::Folder {
            path: path(raw, env)?,
            new_window: *open_in_new_window,
        }),
        Item::App {
            target,
            aumid,
            args,
            cwd: dir,
            ..
        } => {
            if let Some(raw) = target.as_deref().filter(|s| !s.trim().is_empty()) {
                let path = path(raw, env)?;
                let lower = path.to_ascii_lowercase();
                if !lower.ends_with(".exe") && !lower.ends_with(".lnk") {
                    return Err(Failure::Invalid);
                }
                let params = parameters(args, lower.ends_with(r"\cmd.exe"))?;
                Ok(Plan::App {
                    path,
                    params,
                    cwd: cwd(dir, "%USERPROFILE%")?,
                    admin: admin(item),
                })
            } else {
                let id = aumid.as_deref().unwrap_or_default().trim();
                if id.is_empty()
                    || id
                        .chars()
                        .any(|c| c.is_control() || r#"\/:*?"<>|"#.contains(c))
                    || admin(item)
                    || dir.is_some()
                {
                    return Err(Failure::Invalid);
                }
                Ok(Plan::Packaged {
                    id: id.into(),
                    params: parameters(args, false)?,
                })
            }
        }
        Item::Command {
            shell,
            args,
            cwd: dir,
            ..
        } => {
            parameters(args, *shell == Shell::Cmd)?;
            let cwd = cwd(dir, &defaults.cwd)?;
            // A semicolon can delimit a second Windows Terminal action.
            let prefer_wt = defaults.prefer_windows_terminal
                && !cwd.contains(';')
                && !args.iter().any(|arg| arg.contains(';'));
            Ok(Plan::Terminal {
                shell: *shell,
                args: args.clone(),
                cwd,
                admin: admin(item),
                prefer_wt,
            })
        }
        _ => Err(Failure::Invalid),
    }
}

/// A denied/cancelled UAC prompt must never cause a second, weaker launch.
pub fn terminal(prefer_wt: bool, mut open: impl FnMut(bool) -> Result<(), Failure>) -> Outcome {
    if prefer_wt {
        match open(true) {
            Ok(()) => return Ok(Opened::Normal),
            Err(Failure::Missing | Failure::Dispatch) => (),
            Err(error) => return Err(error),
        }
    }
    open(false)?;
    Ok(if prefer_wt {
        Opened::Fallback
    } else {
        Opened::Normal
    })
}

pub fn terminal_parameters(
    wt: bool,
    cwd: &str,
    exe: &str,
    shell: Shell,
    args: &[String],
) -> Result<String, Failure> {
    let mut tokens = Vec::new();
    if wt {
        tokens.extend(["-w", "new", "new-tab", "-d", cwd].map(str::to_owned));
    }
    tokens.push(exe.to_owned());
    // Encode the cmd tail for its parser, keeping host switches and the
    // executable path in the ordinary argv layer.
    if shell == Shell::Cmd {
        let mut line = parameters(&tokens, false)?;
        if !args.is_empty() {
            line.push(' ');
            line.push_str(&parameters(args, true)?);
        }
        Ok(line)
    } else {
        tokens.extend_from_slice(args);
        parameters(&tokens, false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    struct Env;
    impl Environment for Env {
        fn var(&self, name: &str) -> Option<String> {
            name.eq_ignore_ascii_case("USERPROFILE")
                .then(|| r"C:\Users\A B".into())
        }
    }
    fn draft(value: serde_json::Value) -> Result<Plan, Failure> {
        let mut value = value;
        value["id"] = json!("test");
        value["name"] = json!("Name");
        prepare(
            Request::Test(serde_json::from_value(value).unwrap()),
            &Config::default(),
            &Env,
        )
    }

    #[test]
    fn test_and_saved_items_are_separate_and_stale_ids_fail_closed() {
        let mut config = Config::default();
        let item: Item = serde_json::from_value(json!({"type":"folder", "id":"x","name":"Docs","path":"%USERPROFILE%/Docs","openInNewWindow":true})).unwrap();
        config.categories[0].items.push(item);
        let shown = Arc::new(config.clone());
        let request = || Request::Saved {
            shown: shown.clone(),
            category: CategoryId::Files,
            id: "x".into(),
        };
        assert!(
            matches!(prepare(request(), &config, &Env), Ok(Plan::Folder {path,new_window:true}) if path == r"C:\Users\A B\Docs")
        );
        if let Item::Folder { path, .. } = &mut config.categories[0].items[0] {
            *path = "C:/changed".into();
        }
        assert!(matches!(
            prepare(request(), &config, &Env),
            Err(Failure::Stale)
        ));
        config.categories[0].items.clear();
        assert!(matches!(
            prepare(request(), &config, &Env),
            Err(Failure::Stale)
        ));
        assert!(matches!(
            draft(json!({"type":"folder","path":"D:/Work","enabled":false})),
            Ok(Plan::Folder { .. })
        ));
        assert!(config.categories[0].items.is_empty());
    }

    #[test]
    fn search_actions_validate_the_target_and_keep_file_names_literal() {
        use crate::search::{Action, Row, Target};
        use data_logic::ranking::ResultGroup;
        use provider_logic::probe_cache::Provider;
        let c = Config::default();
        let plan = |row: Row, action| {
            prepare(
                Request::Search {
                    row,
                    action,
                    shown: Arc::new(c.clone()),
                },
                &c,
                &Env,
            )
        };
        let file = Row {
            group: ResultGroup::Files,
            title: "test".into(),
            target: Target::File(Provider::Everything, false),
            value: r"C:\a\%USERPROFILE%.txt".into(),
            admin: false,
        };
        assert!(
            matches!(plan(file.clone(),Action::Open),Ok(Plan::Document(path)) if path==file.value)
        );
        assert!(
            matches!(plan(file.clone(),Action::Parent),Ok(Plan::Folder{path,..}) if path=="C:\\a\\")
        );
        assert!(matches!(
            plan(file.clone(), Action::Elevate),
            Err(Failure::Invalid)
        ));
        let mut app = Row {
            group: ResultGroup::Apps,
            target: Target::Indexed { packaged: false },
            value: "C:/Game/a.exe".into(),
            ..file
        };
        assert!(matches!(
            plan(app.clone(), Action::Elevate),
            Ok(Plan::App { admin: true, .. })
        ));
        app.value = "C:/Game/a.cmd".into();
        assert!(matches!(
            plan(app.clone(), Action::Open),
            Err(Failure::Invalid)
        ));
        app.target = Target::Indexed { packaged: true };
        assert!(matches!(
            plan(app.clone(), Action::Open),
            Err(Failure::Invalid)
        ));
        app.target = Target::Web;
        app.value = "ms-settings:".into();
        assert!(matches!(plan(app, Action::Open), Err(Failure::Invalid)));
    }
    #[test]
    fn only_builtin_settings_can_open_a_non_web_scheme() {
        assert!(
            matches!(prepare(Request::WindowsSettings,&Config::default(),&Env), Ok(Plan::Open(s)) if s=="ms-settings:")
        );
        for url in [
            "file:///C:/",
            "ms-settings:",
            "javascript:alert(1)",
            "https://:42",
            "https://example.org\nbad",
            "http:///a",
        ] {
            assert!(matches!(
                draft(json!({"type":"url","url":url})),
                Err(Failure::Invalid)
            ));
        }
        assert!(matches!(
            draft(json!({"type":"url","url":"https://example.org/a?b=1&c=2"})),
            Ok(Plan::Open(_))
        ));
        assert!(matches!(
            draft(json!({"type":"system","action":"win-settings"})),
            Err(Failure::Invalid)
        ));
    }

    #[test]
    fn app_params_keep_empty_arguments_and_directory_and_elevation() {
        assert!(
            matches!(draft(json!({"type":"app","target":"D:/A B/tool.EXE","args":["","a b","&"],"runAsAdmin":true})),
            Ok(Plan::App{admin:true,params,cwd,..}) if params == "\"\" \"a b\" &" && cwd == r"C:\Users\A B")
        );
        assert!(matches!(
            draft(json!({"type":"app","target":"C:/A.lnk"})),
            Ok(Plan::App { .. })
        ));
        assert!(matches!(
            draft(json!({"type":"app","aumid":"Family!App"})),
            Ok(Plan::Packaged { .. })
        ));
        assert!(matches!(
            draft(json!({"type":"app","aumid":"Family!App","runAsAdmin":true})),
            Err(Failure::Invalid)
        ));
        for target in [
            r"foo.exe",
            "C:foo.exe",
            "C:/script.bat",
            "C:/x/../a.exe",
            "C:/x:stream.exe",
            r"\\.\pipe\bad.exe",
        ] {
            assert!(matches!(
                draft(json!({"type":"app","target":target})),
                Err(Failure::Invalid)
            ));
        }
        assert!(matches!(
            draft(json!({"type":"app","target":"C:/tool.exe","cwd":"relative"})),
            Err(Failure::Invalid)
        ));
    }

    #[test]
    fn hosts_preserve_shell_argv_and_special_characters() {
        let wt = terminal_parameters(
            true,
            r"C:\Test Dir",
            r"C:\Program Files\pwsh.exe",
            Shell::Pwsh,
            &["-NoLogo".into(), "".into()],
        )
        .unwrap();
        assert_eq!(
            wt,
            "-w new new-tab -d \"C:\\Test Dir\" \"C:\\Program Files\\pwsh.exe\" -NoLogo \"\""
        );
        let conhost = terminal_parameters(
            false,
            "C:/",
            "cmd.exe",
            Shell::Cmd,
            &["/k".into(), "echo".into(), "a&b".into()],
        )
        .unwrap();
        assert_eq!(conhost, "cmd.exe /k echo a^&b");
        assert!(matches!(
            draft(json!({"type":"command","shell":"cmd","args":["%X%"]})),
            Err(Failure::Invalid)
        ));
        assert!(matches!(
            draft(json!({"type":"command","shell":"powershell","args":["a;b"]})),
            Ok(Plan::Terminal {
                prefer_wt: false,
                ..
            })
        ));
    }

    #[test]
    fn terminal_falls_back_once_except_on_cancellation() {
        let mut attempts = Vec::new();
        let result = terminal(true, |wt| {
            attempts.push(wt);
            Err(Failure::Cancelled)
        });
        assert_eq!(result, Err(Failure::Cancelled));
        assert_eq!(attempts, [true]);
        for err in [Failure::Dispatch, Failure::Missing] {
            let mut first = Some(err);
            assert_eq!(
                terminal(true, |wt| if wt {
                    Err(first.take().unwrap())
                } else {
                    Ok(())
                }),
                Ok(Opened::Fallback)
            );
        }
        assert_eq!(
            terminal(false, |wt| {
                assert!(!wt);
                Ok(())
            }),
            Ok(Opened::Normal)
        );
    }

    #[test]
    fn four_editable_terminals_are_idempotent_and_keep_admin_flags() {
        let mut items = Vec::new();
        crate::editor::add_terminals(&mut items);
        assert_eq!(items.len(), 4);
        let mut ids = std::collections::HashSet::new();
        for (i, item) in items.iter().enumerate() {
            assert!(ids.insert(item.id().unwrap()));
            let result = item_plan(item, &TerminalSettings::default(), &Env);
            assert!(
                matches!(result, Ok(Plan::Terminal{admin,shell,prefer_wt:true,..})
                if admin == (i>=2) && (shell == Shell::Cmd) == (i%2==0))
            );
        }
        if let Item::Command { enabled, .. } = &mut items[0] {
            *enabled = false;
        }
        let before = items.clone();
        crate::editor::add_terminals(&mut items);
        assert_eq!(items, before);
        assert_eq!(items.iter().filter(visible).count(), 3);
    }
}
