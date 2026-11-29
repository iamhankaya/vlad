//! Sistem sorguları: passwd ev dizini (Node `os.userInfo().homedir` — `getpwuid_r(geteuid())`), birim boş alanı
//! (Node `statfsSync` — `bavail * bsize`) ve süreç listesi (`ps eww -axo pid=,etime=,command=`). Unix dışında hepsi None
//! (çağıran defer eder).

use std::path::{Path, PathBuf};

#[cfg(unix)]
pub fn passwd_home() -> Option<PathBuf> {
    use std::ffi::{CStr, OsStr};
    use std::os::unix::ffi::OsStrExt;
    let mut buf = vec![0u8; 1 << 16];
    // SAFETY: getpwuid_r yalnız verilen tampona ve `pw`'ye yazar; `res` başarıda `&pw`'yi gösterir.
    unsafe {
        let mut pw: libc::passwd = std::mem::zeroed();
        let mut res: *mut libc::passwd = std::ptr::null_mut();
        let rc = libc::getpwuid_r(
            libc::geteuid(),
            &mut pw,
            buf.as_mut_ptr().cast(),
            buf.len(),
            &mut res,
        );
        if rc != 0 || res.is_null() || pw.pw_dir.is_null() {
            return None;
        }
        let dir = CStr::from_ptr(pw.pw_dir).to_bytes();
        if dir.is_empty() || std::str::from_utf8(dir).is_err() {
            return None; // Node adı kayıplı çözer: emin değiliz
        }
        Some(PathBuf::from(OsStr::from_bytes(dir)))
    }
}

#[cfg(not(unix))]
pub fn passwd_home() -> Option<PathBuf> {
    None
}

/// Kullanılabilir bayt (`f_bavail * f_bsize`); okunamazsa None.
#[cfg(unix)]
pub fn free_bytes(p: &Path) -> Option<u128> {
    use std::os::unix::ffi::OsStrExt;
    let c = std::ffi::CString::new(p.as_os_str().as_bytes()).ok()?;
    // SAFETY: statfs yalnız `s`'ye yazar; `c` NUL ile biten geçerli yol.
    unsafe {
        let mut s: libc::statfs = std::mem::zeroed();
        if libc::statfs(c.as_ptr(), &mut s) != 0 {
            return None;
        }
        #[allow(clippy::unnecessary_cast)]
        Some(s.f_bavail as u128 * s.f_bsize as u128)
    }
}

#[cfg(not(unix))]
pub fn free_bytes(_p: &Path) -> Option<u128> {
    None
}

/// `ps` çıktısı; çalışmazsa ya da sıfır dışı çıkarsa None.
#[cfg(unix)]
pub fn ps_output() -> Option<String> {
    let o = std::process::Command::new("ps")
        .args(["eww", "-axo", "pid=,etime=,command="])
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    o.status
        .success()
        .then(|| String::from_utf8_lossy(&o.stdout).into_owned())
}

#[cfg(not(unix))]
pub fn ps_output() -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(unix)]
    fn probes_answer() {
        assert!(passwd_home().is_some_and(|h| h.is_absolute()));
        assert!(free_bytes(&std::env::temp_dir()).is_some_and(|b| b > 0));
        assert!(free_bytes(Path::new("/yok/hiç/böyle")).is_none());
        assert!(ps_output().is_some_and(|o| !o.is_empty()));
    }
}
