//! Dispatch one explicit activation on a worker with its own COM apartment.
use crate::launch::{self, Failure, Opened, Outcome, Plan, Request};
use data_logic::config::{Environment, Shell};
use std::{env, path::Path};
use windows::{
    core::{w, HSTRING, PCWSTR},
    Win32::{
        Foundation::ERROR_CANCELLED,
        System::{
            Com::{
                CoAllowSetForegroundWindow, CoCreateInstance, CoInitializeEx, CoUninitialize,
                CLSCTX_LOCAL_SERVER, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE,
            },
            SystemInformation::GetSystemDirectoryW,
        },
        UI::{
            Shell::{
                ApplicationActivationManager, IApplicationActivationManager, ShellExecuteExW,
                AO_NONE, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW,
            },
            WindowsAndMessaging::SW_SHOWNORMAL,
        },
    },
};

pub(crate) struct ProcessEnv;
impl Environment for ProcessEnv {
    fn var(&self, name: &str) -> Option<String> {
        env::var(name).ok()
    }
}

fn native_error(error: windows::core::Error) -> Failure {
    if error.code() == ERROR_CANCELLED.to_hresult() {
        return Failure::Cancelled;
    }
    tracing::warn!(code = error.code().0, "shell activation failed");
    Failure::Dispatch
}

fn execute(file: &str, params: &str, cwd: Option<&str>, admin: bool) -> Result<(), Failure> {
    shell_execute(file, params, cwd, admin).map_err(native_error)
}

fn shell_execute(
    file: &str,
    params: &str,
    cwd: Option<&str>,
    admin: bool,
) -> windows::core::Result<()> {
    let file = HSTRING::from(file);
    let params = HSTRING::from(params);
    let dir = cwd.map(HSTRING::from);
    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        lpVerb: if admin { w!("runas") } else { PCWSTR::null() },
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: if params.is_empty() {
            PCWSTR::null()
        } else {
            PCWSTR(params.as_ptr())
        },
        lpDirectory: dir.as_ref().map_or(PCWSTR::null(), |d| PCWSTR(d.as_ptr())),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    // SAFETY: all strings outlive this synchronous call. No process handle requested.
    unsafe { ShellExecuteExW(&mut info) }
}

fn system_dir() -> Result<String, Failure> {
    let mut buffer = [0u16; 1024];
    // SAFETY: the binding passes the actual writable buffer length.
    let n = unsafe { GetSystemDirectoryW(Some(&mut buffer)) } as usize;
    if n == 0 || n >= buffer.len() {
        return Err(Failure::Missing);
    }
    String::from_utf16(&buffer[..n]).map_err(|_| Failure::Invalid)
}

fn require_file(path: &str) -> Result<(), Failure> {
    let file = Path::new(path);
    if !file.is_absolute() || !file.is_file() {
        return Err(Failure::Missing);
    }
    Ok(())
}

fn require_dir(path: &str) -> Result<(), Failure> {
    if !Path::new(path).is_dir() {
        return Err(Failure::Missing);
    }
    Ok(())
}

fn dispatch(plan: Plan) -> Outcome {
    match plan {
        Plan::Document(file) => {
            require_file(&file)?;
            execute(&file, "", None, false)?;
        }
        Plan::Explorer(query) => {
            use provider_logic::explorer::{build_search_ms_url, build_this_pc_retry_url};
            let uri = build_search_ms_url(&query).map_err(|_| Failure::Invalid)?;
            match shell_execute(&uri, "", None, false) {
                Err(e)
                    if e.code()
                        == windows::Win32::Foundation::ERROR_PATH_NOT_FOUND.to_hresult() =>
                {
                    let retry = build_this_pc_retry_url(&query).map_err(|_| Failure::Invalid)?;
                    execute(&retry, "", None, false)?;
                }
                other => other.map_err(native_error)?,
            }
        }
        Plan::Open(url) => execute(&url, "", None, false)?,
        Plan::Folder { path, new_window } => {
            require_dir(&path)?;
            if new_window {
                let system = system_dir()?;
                let windows = Path::new(&system).parent().ok_or(Failure::Missing)?;
                let explorer = windows.join("explorer.exe");
                let params = launch::parameters(&["/n,".into(), path], false)?;
                execute(
                    explorer.to_str().ok_or(Failure::Missing)?,
                    &params,
                    None,
                    false,
                )?;
            } else {
                execute(&path, "", None, false)?;
            }
        }
        Plan::App {
            path,
            params,
            cwd,
            admin,
        } => {
            require_file(&path)?;
            require_dir(&cwd)?;
            execute(&path, &params, Some(&cwd), admin)?;
        }
        Plan::Packaged { id, params } => {
            // SAFETY: use the system activation manager within this worker's STA.
            unsafe {
                let apps: IApplicationActivationManager =
                    CoCreateInstance(&ApplicationActivationManager, None, CLSCTX_LOCAL_SERVER)
                        .map_err(native_error)?;
                let _ = CoAllowSetForegroundWindow(&apps, None);
                apps.ActivateApplication(&HSTRING::from(id), &HSTRING::from(params), AO_NONE)
                    .map_err(native_error)?;
            }
        }
        Plan::Terminal {
            shell,
            args,
            cwd,
            admin,
            prefer_wt,
        } => {
            require_dir(&cwd)?;
            let system = system_dir()?;
            let exe = match shell {
                Shell::Cmd => format!(r"{system}\cmd.exe"),
                Shell::Powershell => format!(r"{system}\WindowsPowerShell\v1.0\powershell.exe"),
                Shell::Pwsh => format!(
                    r"{}\PowerShell\7\pwsh.exe",
                    env::var("ProgramFiles").map_err(|_| Failure::Missing)?
                ),
            };
            require_file(&exe)?;
            return launch::terminal(prefer_wt, |wt| {
                let host = if wt {
                    format!(
                        r"{}\Microsoft\WindowsApps\wt.exe",
                        env::var("LOCALAPPDATA").map_err(|_| Failure::Missing)?
                    )
                } else {
                    format!(r"{system}\conhost.exe")
                };
                // App execution aliases are reparse points. Check the entry
                // itself, leaving resolution of the package to the Shell.
                if wt {
                    let alias = Path::new(&host);
                    if !alias.is_absolute() || alias.symlink_metadata().is_err() {
                        return Err(Failure::Missing);
                    }
                } else {
                    require_file(&host)?;
                }
                let params = launch::terminal_parameters(wt, &cwd, &exe, shell, &args)?;
                execute(&host, &params, Some(&cwd), admin)
            });
        }
    }
    Ok(Opened::Normal)
}

pub fn run(request: Request) -> Outcome {
    let plan = launch::prepare(request, &crate::runtime::snapshot().config, &ProcessEnv)?;
    // SAFETY: initialize and balance COM on this thread, including S_FALSE.
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) }
        .ok()
        .map_err(native_error)?;
    let result = dispatch(plan);
    unsafe { CoUninitialize() };
    result
}
