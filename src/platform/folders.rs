//! The Shell dialog and its COM objects stay on one short-lived STA.
use windows::{
    core::{Result, HSTRING},
    Win32::{
        Foundation::ERROR_CANCELLED,
        System::Com::{
            CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_INPROC_SERVER,
            COINIT_APARTMENTTHREADED,
        },
        UI::Shell::{
            FileOpenDialog, IFileOpenDialog, FOS_ALLOWMULTISELECT, FOS_DONTADDTORECENT,
            FOS_FORCEFILESYSTEM, FOS_NOCHANGEDIR, FOS_PICKFOLDERS, SIGDN_FILESYSPATH,
        },
    },
};

pub async fn browse() -> std::result::Result<Option<Vec<String>>, &'static str> {
    let (tx, rx) = flume::bounded(1);
    std::thread::Builder::new()
        .name("orbit-folder-picker".into())
        .spawn(move || {
            // SAFETY: this thread owns the apartment. pick drops all interfaces
            // before the matching CoUninitialize, including on cancel and error.
            let result = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }
                .ok()
                .and_then(|()| {
                    let result = pick();
                    unsafe { CoUninitialize() };
                    result
                });
            let _ = tx.send(result.map_err(|_| "folderReadError"));
        })
        .map_err(|_| "folderReadError")?;
    rx.recv_async().await.map_err(|_| "folderReadError")?
}

fn pick() -> Result<Option<Vec<String>>> {
    // SAFETY: called only on the picker STA. Shell strings are copied before
    // freeing them, even if a name cannot be represented as UTF-8.
    unsafe {
        let dialog: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        dialog.SetOptions(
            dialog.GetOptions()?
                | FOS_PICKFOLDERS
                | FOS_ALLOWMULTISELECT
                | FOS_FORCEFILESYSTEM
                | FOS_NOCHANGEDIR
                | FOS_DONTADDTORECENT,
        )?;
        dialog.SetTitle(&HSTRING::from(crate::labels::label("pickFolders")))?;
        if let Err(error) = dialog.Show(crate::platform::interop::picker_owner()) {
            if error.code() == ERROR_CANCELLED.to_hresult() {
                return Ok(None);
            }
            return Err(error);
        }
        let items = dialog.GetResults()?;
        let mut paths = Vec::new();
        for i in 0..items.GetCount()? {
            let wide = items.GetItemAt(i)?.GetDisplayName(SIGDN_FILESYSPATH)?;
            let path = wide.to_string();
            CoTaskMemFree(Some(wide.0.cast()));
            paths.push(path?);
        }
        Ok(Some(paths))
    }
}
