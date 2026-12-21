//! One query per message-only window. Acceptance and reply share a deadline.
use provider_logic::probe_cache::ProviderStatus;
#[derive(Debug)]
pub enum Failure {
    Status(ProviderStatus),
    Timeout,
}
use Failure::Status;
const TIMEOUT_MS: u32 = 1500;
type Reply = Result<(u32, Vec<u8>), Failure>;
use provider_logic::everything_ipc::{encode_query, QuerySpec, WINDOW_CLASS};
use std::cell::Cell;
use std::time::{Duration, Instant};
use windows::core::{w, HSTRING};
use windows::Win32::Foundation::{
    GetLastError, SetLastError, ERROR_ACCESS_DENIED, ERROR_SUCCESS, ERROR_TIMEOUT, HINSTANCE, HWND,
    LPARAM, LRESULT, WAIT_FAILED, WAIT_TIMEOUT, WPARAM,
};
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, FindWindowW, MsgWaitForMultipleObjectsEx,
    PeekMessageW, RegisterClassW, SendMessageTimeoutW, UnregisterClassW, HWND_MESSAGE, MSG,
    MWMO_INPUTAVAILABLE, PM_NOREMOVE, QS_SENDMESSAGE, SMTO_ABORTIFHUNG, SMTO_ERRORONEXIT,
    WM_COPYDATA, WNDCLASSW,
};

thread_local! {
    static REPLY: Cell<Option<Vec<u8>>> = const {Cell::new(None)};
    static ID: Cell<u32> = const {Cell::new(0)};
}

unsafe extern "system" fn receive(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if message != WM_COPYDATA {
        // SAFETY: forward the original window message unchanged.
        return unsafe { DefWindowProcW(hwnd, message, w, l) };
    }
    // SAFETY: Windows marshals WM_COPYDATA for the duration of this callback.
    let Some(data) = (unsafe { (l.0 as *const COPYDATASTRUCT).as_ref() }) else {
        return LRESULT(0);
    };
    if data.dwData != ID.get() as usize {
        return LRESULT(0);
    }
    let bytes = if data.lpData.is_null() || data.cbData > 1_048_576 {
        vec![]
    } else {
        // SAFETY: copy only the bounded, OS-provided buffer before returning.
        unsafe { std::slice::from_raw_parts(data.lpData.cast::<u8>(), data.cbData as usize) }
            .to_vec()
    };
    REPLY.set(Some(bytes));
    LRESULT(1)
}

pub fn request(sample: &str, limit: u32) -> Reply {
    let name = HSTRING::from(WINDOW_CLASS);
    // SAFETY: lookup only. No service is started if the window is missing.
    let Ok(server) = (unsafe { FindWindowW(&name, None) }) else {
        return Err(Status(ProviderStatus::NotRunning));
    };
    // SAFETY: process module and static class name, message-only window owned
    // by this calling thread. Each registration and window is balanced here.
    unsafe {
        let Ok(module) = GetModuleHandleW(None) else {
            return Err(Status(ProviderStatus::Error));
        };
        let instance = HINSTANCE(module.0);
        let class = w!("OrbitHub.ProviderProbe");
        let spec = WNDCLASSW {
            hInstance: instance,
            lpszClassName: class,
            lpfnWndProc: Some(receive),
            ..Default::default()
        };
        if RegisterClassW(&spec) == 0 {
            return Err(Status(ProviderStatus::Error));
        }
        let result = match CreateWindowExW(
            Default::default(),
            class,
            None,
            Default::default(),
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            Some(instance),
            None,
        ) {
            Ok(reply) => {
                REPLY.set(None);
                ID.set(ID.get().wrapping_add(1));
                let result = query(server, reply, ID.get(), sample, limit);
                let _ = DestroyWindow(reply);
                result
            }
            Err(_) => Err(Status(ProviderStatus::Error)),
        };
        let _ = UnregisterClassW(class, Some(instance));
        result
    }
}

fn query(server: HWND, reply: HWND, id: u32, sample: &str, limit: u32) -> Reply {
    let Ok(request) = encode_query(reply.0 as u32, id, &QuerySpec::new(sample, limit)) else {
        return Err(Status(ProviderStatus::Error));
    };
    let payload = COPYDATASTRUCT {
        dwData: request.dw_data() as usize,
        cbData: request.cb_data(),
        lpData: request.data().as_ptr().cast_mut().cast(),
    };
    let mut accepted = 0;
    let deadline = Instant::now() + Duration::from_millis(TIMEOUT_MS.into());
    // SAFETY: WM_COPYDATA marshals the request synchronously. Both the struct
    // and its backing bytes live through this call. Clear stale last-error.
    unsafe {
        SetLastError(ERROR_SUCCESS);
        if SendMessageTimeoutW(
            server,
            WM_COPYDATA,
            WPARAM(reply.0 as usize),
            LPARAM(std::ptr::from_ref(&payload) as isize),
            SMTO_ABORTIFHUNG | SMTO_ERRORONEXIT,
            TIMEOUT_MS,
            Some(&mut accepted),
        )
        .0 == 0
        {
            return match GetLastError() {
                ERROR_TIMEOUT => Err(Failure::Timeout),
                _ if Instant::now() >= deadline => Err(Failure::Timeout),
                ERROR_ACCESS_DENIED => Err(Status(ProviderStatus::IpcDenied)),
                _ => Err(Status(ProviderStatus::Error)),
            };
        }
    }
    if accepted == 0 {
        return Err(Status(ProviderStatus::Error));
    }
    loop {
        // SAFETY: PeekMessage dispatches sent messages, including the reply.
        // No posted messages are dispatched from this dedicated worker.
        unsafe {
            let _ = PeekMessageW(&mut MSG::default(), Some(reply), 0, 0, PM_NOREMOVE);
        }
        if let Some(bytes) = REPLY.take() {
            return Ok((id, bytes));
        }
        let remaining = deadline
            .saturating_duration_since(Instant::now())
            .as_millis() as u32;
        if remaining == 0 {
            return Err(Failure::Timeout);
        }
        // SAFETY: no borrowed handles, wait only for sent messages.
        match unsafe {
            MsgWaitForMultipleObjectsEx(None, remaining, QS_SENDMESSAGE, MWMO_INPUTAVAILABLE)
        } {
            WAIT_TIMEOUT => return Err(Failure::Timeout),
            WAIT_FAILED => return Err(Status(ProviderStatus::Error)),
            _ => {}
        }
    }
}
