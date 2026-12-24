//! File dialogs through xdg-desktop-portal, so they come from whichever app the system uses
//! (COSMIC Files' dialog once the portal is set to cosmic; see the Default apps page).

use std::path::PathBuf;

use ashpd::desktop::file_chooser::{FileFilter, SelectedFiles};

/// Ask for an image file. `Err` when no portal answered; `Ok(None)` when cancelled.
pub async fn pick_image(start: Option<PathBuf>) -> Result<Option<PathBuf>, String> {
    pick_image_titled("Choose a wallpaper", start).await
}

/// Ask for an image file, with a dialog title.
pub async fn pick_image_titled(title: &str, start: Option<PathBuf>) -> Result<Option<PathBuf>, String> {
    let mut req = SelectedFiles::open_file()
        .title(title)
        .accept_label("Choose")
        .modal(true)
        .multiple(false)
        .filter(FileFilter::new("Images").mimetype("image/png").mimetype("image/jpeg").mimetype("image/webp"));
    if let Some(dir) = start.filter(|d| d.is_dir()) {
        req = req.current_folder(dir).map_err(|e| e.to_string())?;
    }
    first(req.send().await.map_err(|e| e.to_string())?.response())
}

/// Ask for any files, as many as you like: their file:// addresses (none when cancelled).
pub async fn pick_files(title: &str) -> Result<Vec<String>, String> {
    let req = SelectedFiles::open_file().title(title).accept_label("Send").modal(true).multiple(true);
    match req.send().await.map_err(|e| e.to_string())?.response() {
        Ok(files) => Ok(files.uris().iter().map(|u| u.as_str().to_string()).collect()),
        Err(ashpd::Error::Response(ashpd::desktop::ResponseError::Cancelled)) => Ok(vec![]),
        Err(e) => Err(e.to_string()),
    }
}

/// Ask for a VPN's file: WireGuard's .conf or OpenVPN's .ovpn.
pub async fn pick_vpn() -> Result<Option<PathBuf>, String> {
    let req = SelectedFiles::open_file()
        .title("Add a VPN")
        .accept_label("Add")
        .modal(true)
        .multiple(false)
        .filter(FileFilter::new("VPN files").glob("*.conf").glob("*.ovpn").glob("*.pcf"))
        .filter(FileFilter::new("All files").glob("*"));
    first(req.send().await.map_err(|e| e.to_string())?.response())
}

/// Ask for a folder.
pub async fn pick_folder(title: &str) -> Result<Option<PathBuf>, String> {
    let req = SelectedFiles::open_file().title(title).accept_label("Choose").modal(true).multiple(false).directory(true);
    first(req.send().await.map_err(|e| e.to_string())?.response())
}

fn first(r: ashpd::Result<SelectedFiles>) -> Result<Option<PathBuf>, String> {
    match r {
        Ok(files) => Ok(files.uris().first().and_then(|u| file_path(u.as_str()))),
        Err(ashpd::Error::Response(ashpd::desktop::ResponseError::Cancelled)) => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}

/// `file:///a%20b` → `/a b`.
pub fn file_path(uri: &str) -> Option<PathBuf> {
    let rest = uri.strip_prefix("file://")?;
    let bytes = rest.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(b) = u8::from_str_radix(std::str::from_utf8(&bytes[i + 1..i + 3]).ok()?, 16) {
                out.push(b);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    Some(PathBuf::from(<std::ffi::OsString as std::os::unix::ffi::OsStringExt>::from_vec(out)))
}

#[cfg(test)]
mod tests {
    #[test]
    fn decodes_file_uris() {
        assert_eq!(super::file_path("file:///home/a/My%20Pics/x.png").unwrap(), std::path::PathBuf::from("/home/a/My Pics/x.png"));
        assert_eq!(super::file_path("file:///a%2"), Some("/a%2".into()));
        assert!(super::file_path("https://x").is_none());
    }
}
