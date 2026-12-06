//! Just enough of Linux-PAM to check a password: pam_start, pam_authenticate, pam_acct_mgmt,
//! pam_end, and a conversation that answers the password prompt. Written by hand because the
//! PAM crates generate their bindings with bindgen, which needs libclang to build.

use std::ffi::{CStr, CString, c_char, c_int, c_void};

const PAM_SUCCESS: c_int = 0;
const PAM_BUF_ERR: c_int = 5;
const PAM_CONV_ERR: c_int = 19;
const PAM_PROMPT_ECHO_OFF: c_int = 1;
const PAM_PROMPT_ECHO_ON: c_int = 2;

#[repr(C)]
struct PamMessage {
    msg_style: c_int,
    msg: *const c_char,
}

#[repr(C)]
struct PamResponse {
    resp: *mut c_char,
    resp_retcode: c_int,
}

type ConvFn = unsafe extern "C" fn(c_int, *mut *const PamMessage, *mut *mut PamResponse, *mut c_void) -> c_int;

#[repr(C)]
struct PamConv {
    conv: Option<ConvFn>,
    appdata_ptr: *mut c_void,
}

#[link(name = "pam")]
unsafe extern "C" {
    fn pam_start(service: *const c_char, user: *const c_char, conv: *const PamConv, pamh: *mut *mut c_void) -> c_int;
    fn pam_authenticate(pamh: *mut c_void, flags: c_int) -> c_int;
    fn pam_acct_mgmt(pamh: *mut c_void, flags: c_int) -> c_int;
    fn pam_end(pamh: *mut c_void, status: c_int) -> c_int;
    fn pam_strerror(pamh: *mut c_void, errnum: c_int) -> *const c_char;
}

unsafe extern "C" {
    fn calloc(n: usize, size: usize) -> *mut c_void;
    fn strdup(s: *const c_char) -> *mut c_char;
    fn free(p: *mut c_void);
}

struct Credentials {
    user: CString,
    password: CString,
}

/// Answers PAM's prompts: hidden ones with the password, visible ones with the user name,
/// and messages with nothing. PAM frees the answers.
unsafe extern "C" fn converse(n: c_int, msgs: *mut *const PamMessage, resp: *mut *mut PamResponse, data: *mut c_void) -> c_int {
    if n <= 0 || msgs.is_null() || resp.is_null() || data.is_null() {
        return PAM_CONV_ERR;
    }
    unsafe {
        let creds = &*(data as *const Credentials);
        let answers = calloc(n as usize, std::mem::size_of::<PamResponse>()) as *mut PamResponse;
        if answers.is_null() {
            return PAM_BUF_ERR;
        }
        for i in 0..n as usize {
            // Linux-PAM passes an array of pointers to messages
            let m = *msgs.add(i);
            let answer = &mut *answers.add(i);
            answer.resp_retcode = 0;
            answer.resp = match (*m).msg_style {
                PAM_PROMPT_ECHO_OFF => strdup(creds.password.as_ptr()),
                PAM_PROMPT_ECHO_ON => strdup(creds.user.as_ptr()),
                _ => std::ptr::null_mut(),
            };
            if matches!((*m).msg_style, PAM_PROMPT_ECHO_OFF | PAM_PROMPT_ECHO_ON) && answer.resp.is_null() {
                for j in 0..i {
                    free((*answers.add(j)).resp as *mut c_void);
                }
                free(answers as *mut c_void);
                return PAM_BUF_ERR;
            }
        }
        *resp = answers;
    }
    PAM_SUCCESS
}

/// Check `password` for `user` with the PAM `service`. Err holds PAM's reason.
pub fn authenticate(service: &str, user: &str, password: String) -> Result<(), String> {
    let service = CString::new(service).map_err(|_| "bad service name")?;
    let mut bytes = password.into_bytes();
    let password = CString::new(bytes.clone()).map_err(|_| "password contains a NUL")?;
    bytes.iter_mut().for_each(|b| *b = 0);
    let creds = Box::new(Credentials { user: CString::new(user).map_err(|_| "bad user name")?, password });
    let conv = PamConv { conv: Some(converse), appdata_ptr: &*creds as *const Credentials as *mut c_void };
    let mut handle: *mut c_void = std::ptr::null_mut();
    let result = unsafe {
        let r = pam_start(service.as_ptr(), creds.user.as_ptr(), &conv, &mut handle);
        if r != PAM_SUCCESS {
            return Err(format!("PAM could not start ({r})"));
        }
        let mut r = pam_authenticate(handle, 0);
        if r == PAM_SUCCESS {
            r = pam_acct_mgmt(handle, 0);
        }
        let out = if r == PAM_SUCCESS {
            Ok(())
        } else {
            let msg = pam_strerror(handle, r);
            Err(if msg.is_null() { format!("PAM error {r}") } else { CStr::from_ptr(msg).to_string_lossy().into_owned() })
        };
        pam_end(handle, r);
        out
    };
    // overwrite the password copy before it is freed
    let mut creds = creds;
    let mut pw = std::mem::take(&mut creds.password).into_bytes();
    pw.iter_mut().for_each(|b| *b = 0);
    result
}

#[cfg(test)]
mod tests {
    // a made-up account, so no real user's failed-login count goes up; opt-in because it
    // still logs a failed login: cargo test -p tern-lock -- --ignored
    #[test]
    #[ignore]
    fn refuses_unknown_user() {
        let r = super::authenticate("login", "tern-lock-test-no-such-user", "not-a-password".into());
        eprintln!("PAM said: {r:?}");
        assert!(r.is_err());
    }
}
