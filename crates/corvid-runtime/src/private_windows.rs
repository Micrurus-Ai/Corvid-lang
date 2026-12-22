//! Private directories and files on Windows: the access lists behind
//! [`crate::private_dir`] and [`crate::private_file`] (first written for
//! uploads held on disk, 2026-12-03).
//!
//! The Unix rule, `0700` and owned by the server's user, said through
//! Windows security descriptors:
//!
//! - **The owner** must be the server: its process token's user, or the
//!   token's default owner, which Windows makes the owner of everything the
//!   process creates. A server running elevated creates directories owned
//!   by the Administrators group, which can read anything anyway. A
//!   directory any other user owns is refused.
//! - **The access list** is made protected, so nothing is inherited from
//!   the parent, with one entry: full control for the server's user,
//!   inherited by every file and directory created inside. A file held
//!   there is then readable by that user only, as a `0600` file is.
//!
//! As on Unix, an administrator can still read anything. The guarantee is
//! that no other ordinary user can.
//!
//! The Windows security API is C, so this module calls it through
//! `unsafe` blocks, each with its safety reason beside it; the crate
//! otherwise denies `unsafe`, and this module opts in as the FFI modules
//! do.
#![allow(unsafe_code)]

use std::ffi::c_void;
use std::path::Path;
use windows_sys::Win32::Foundation::{CloseHandle, LocalFree, ERROR_SUCCESS, HANDLE};
use windows_sys::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, ConvertStringSidToSidW, GetNamedSecurityInfoW,
    SetNamedSecurityInfoW, SDDL_REVISION_1, SE_FILE_OBJECT,
};
use windows_sys::Win32::Security::{
    EqualSid, GetAce, GetSecurityDescriptorDacl, GetTokenInformation, ACCESS_ALLOWED_ACE, ACE_HEADER, TokenOwner, TokenUser, ACL, DACL_SECURITY_INFORMATION,
    OWNER_SECURITY_INFORMATION, PROTECTED_DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, TOKEN_INFORMATION_CLASS, TOKEN_OWNER,
    TOKEN_QUERY, TOKEN_USER,
};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

/// Make `dir` the server's own private directory, creating it if missing,
/// or say why it cannot be; `kept` names what it keeps, for the errors
/// (see [`crate::private_dir::make`]). The access list is checked with
/// [`others_can_read`] once set.
pub(crate) fn private_dir(dir: &Path, kept: &str) -> Result<(), String> {
    let show = dir.display();
    if !dir.exists() {
        std::fs::create_dir_all(dir).map_err(|e| format!("cannot create `{show}` for {kept}: {e}"))?;
    }
    let meta = std::fs::symlink_metadata(dir).map_err(|e| format!("cannot read `{show}`: {e}"))?;
    if !meta.is_dir() {
        return Err(crate::private_dir::not_a_directory(dir, kept));
    }
    let user = TokenSid::read(TokenUser).map_err(|e| format!("cannot read the server's own user: {e}"))?;
    let default_owner = TokenSid::read(TokenOwner).map_err(|e| format!("cannot read the server's own user: {e}"))?;
    let path = wide(dir);
    if !owned_by(&path, &[&user, &default_owner]).map_err(|e| format!("cannot read who owns `{show}`: {e}"))? {
        return Err(crate::private_dir::another_users(dir, kept));
    }
    let sid = user.sid_string().map_err(|e| format!("cannot read the server's own user: {e}"))?;
    // Protected (`P`): nothing inherited from the parent. One entry: full
    // control (`FA`) for the server's user, inherited by files (`OI`) and
    // directories (`CI`) created inside.
    restrict_to(&path, &format!("D:P(A;OICI;FA;;;{sid})")).map_err(|e| format!("cannot make `{show}` private: {e}"))?;
    if others_can_read(dir).map_err(|e| format!("cannot check who may read `{show}`: {e}"))? {
        return Err(format!("`{show}` could still be read by other users after it was made private, so no {kept} are kept there"));
    }
    Ok(())
}

/// Make the file at `path` its creator's alone: a protected access list
/// with one entry, full control for this process's own user, the Windows
/// form of a `0600` file. Called on a file just created and still empty,
/// before anything secret is written to it.
pub(crate) fn restrict_file_to_owner(path: &Path) -> Result<(), String> {
    let user = TokenSid::read(TokenUser)?;
    let sid = user.sid_string()?;
    restrict_to(&wide(path), &format!("D:P(A;;FA;;;{sid})"))
}

/// Whether someone other than `path`'s owner, this process's own user,
/// `SYSTEM` or the Administrators group may read `path`: the Windows form
/// of a Unix file with group or other permission. Administrators can read
/// anything anyway, as on Unix root can.
pub(crate) fn others_can_read(path: &Path) -> Result<bool, String> {
    const ALLOWED: u8 = 0; // ACCESS_ALLOWED_ACE_TYPE
    const INHERIT_ONLY: u8 = 0x08; // applies to children, not to the file
    const READS: u32 = 0x0000_0001 | 0x8000_0000 | 0x1000_0000; // FILE_READ_DATA, GENERIC_READ, GENERIC_ALL
    let user = TokenSid::read(TokenUser)?;
    let default_owner = TokenSid::read(TokenOwner)?;
    let system = WellKnownSid::parse("S-1-5-18")?;
    let administrators = WellKnownSid::parse("S-1-5-32-544")?;
    let wide_path = wide(path);
    // SAFETY: the descriptor is freed with `LocalFree`; the owner, the
    // access list and each entry point into it and are read before the free.
    unsafe {
        let mut owner: *mut c_void = std::ptr::null_mut();
        let mut acl: *mut ACL = std::ptr::null_mut();
        let mut descriptor: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
        let status = GetNamedSecurityInfoW(
            wide_path.as_ptr(),
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
            &mut owner,
            std::ptr::null_mut(),
            &mut acl,
            std::ptr::null_mut(),
            &mut descriptor,
        );
        if status != ERROR_SUCCESS {
            return Err(std::io::Error::from_raw_os_error(status as i32).to_string());
        }
        // No access list at all lets everyone in.
        let mut open = acl.is_null();
        if !open {
            for index in 0..u32::from((*acl).AceCount) {
                let mut entry: *mut c_void = std::ptr::null_mut();
                if GetAce(acl, index, &mut entry) == 0 {
                    continue;
                }
                let header = &*(entry as *const ACE_HEADER);
                if header.AceType != ALLOWED || header.AceFlags & INHERIT_ONLY != 0 {
                    continue;
                }
                let allowed = &*(entry as *const ACCESS_ALLOWED_ACE);
                if allowed.Mask & READS == 0 {
                    continue;
                }
                let sid = &allowed.SidStart as *const u32 as *mut c_void;
                let trusted = EqualSid(sid, owner) != 0
                    || EqualSid(sid, user.sid()) != 0
                    || EqualSid(sid, default_owner.sid()) != 0
                    || EqualSid(sid, system.sid()) != 0
                    || EqualSid(sid, administrators.sid()) != 0;
                if !trusted {
                    open = true;
                    break;
                }
            }
        }
        LocalFree(descriptor);
        Ok(open)
    }
}

/// A well-known SID, such as `SYSTEM`'s `S-1-5-18`, freed when dropped.
struct WellKnownSid(*mut c_void);

impl WellKnownSid {
    fn parse(text: &str) -> Result<Self, String> {
        let text: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
        let mut sid: *mut c_void = std::ptr::null_mut();
        // SAFETY: the SID is allocated by the call and freed in `drop`.
        if unsafe { ConvertStringSidToSidW(text.as_ptr(), &mut sid) } == 0 {
            return Err(last_error());
        }
        Ok(Self(sid))
    }

    fn sid(&self) -> *mut c_void {
        self.0
    }
}

impl Drop for WellKnownSid {
    fn drop(&mut self) {
        // SAFETY: allocated by `ConvertStringSidToSidW`, freed once.
        unsafe { LocalFree(self.0) };
    }
}

/// A SID the server's process token holds: its user (`TokenUser`) or the
/// default owner of what it creates (`TokenOwner`).
struct TokenSid {
    /// The `TOKEN_USER` or `TOKEN_OWNER` buffer, which holds the SID it
    /// points into.
    buffer: Vec<u8>,
    class: TOKEN_INFORMATION_CLASS,
}

impl TokenSid {
    fn read(class: TOKEN_INFORMATION_CLASS) -> Result<Self, String> {
        // SAFETY: the token handle is checked and closed; the buffer is
        // sized by the first call and filled by the second.
        unsafe {
            let mut token: HANDLE = std::ptr::null_mut();
            if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
                return Err(last_error());
            }
            let mut needed = 0u32;
            GetTokenInformation(token, class, std::ptr::null_mut(), 0, &mut needed);
            let mut buffer = vec![0u8; needed as usize];
            let read = GetTokenInformation(token, class, buffer.as_mut_ptr().cast(), needed, &mut needed);
            CloseHandle(token);
            if read == 0 {
                return Err(last_error());
            }
            Ok(Self { buffer, class })
        }
    }

    fn sid(&self) -> *mut c_void {
        // SAFETY: the buffer holds the structure the token gave for `class`.
        unsafe {
            if self.class == TokenOwner {
                (*(self.buffer.as_ptr() as *const TOKEN_OWNER)).Owner
            } else {
                (*(self.buffer.as_ptr() as *const TOKEN_USER)).User.Sid
            }
        }
    }

    /// The SID as text, `S-1-5-21-...`.
    fn sid_string(&self) -> Result<String, String> {
        // SAFETY: the returned string is read, then freed with `LocalFree`.
        unsafe {
            let mut text: *mut u16 = std::ptr::null_mut();
            if ConvertSidToStringSidW(self.sid(), &mut text) == 0 {
                return Err(last_error());
            }
            let length = (0..).take_while(|&i| *text.add(i) != 0).count();
            let sid = String::from_utf16_lossy(std::slice::from_raw_parts(text, length));
            LocalFree(text.cast());
            Ok(sid)
        }
    }
}

/// Whether `path`'s owner is one of `owners`.
fn owned_by(path: &[u16], owners: &[&TokenSid]) -> Result<bool, String> {
    // SAFETY: the security descriptor is freed with `LocalFree`; the owner
    // points into it and is compared before the free.
    unsafe {
        let mut owner: *mut c_void = std::ptr::null_mut();
        let mut descriptor: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
        let status = GetNamedSecurityInfoW(
            path.as_ptr(),
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION,
            &mut owner,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut descriptor,
        );
        if status != ERROR_SUCCESS {
            return Err(std::io::Error::from_raw_os_error(status as i32).to_string());
        }
        let same = owners.iter().any(|candidate| EqualSid(owner, candidate.sid()) != 0);
        LocalFree(descriptor);
        Ok(same)
    }
}

/// Replace `path`'s access list with the one `sddl` describes.
fn restrict_to(path: &[u16], sddl: &str) -> Result<(), String> {
    let sddl: Vec<u16> = sddl.encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: the descriptor the string converts to is freed with
    // `LocalFree` after its access list is applied.
    unsafe {
        let mut descriptor: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
        if ConvertStringSecurityDescriptorToSecurityDescriptorW(sddl.as_ptr(), SDDL_REVISION_1, &mut descriptor, std::ptr::null_mut()) == 0 {
            return Err(last_error());
        }
        let mut present = 0;
        let mut defaulted = 0;
        let mut acl: *mut ACL = std::ptr::null_mut();
        if GetSecurityDescriptorDacl(descriptor, &mut present, &mut acl, &mut defaulted) == 0 || present == 0 {
            LocalFree(descriptor);
            return Err("the access list did not build".into());
        }
        let status = SetNamedSecurityInfoW(
            path.as_ptr(),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            acl,
            std::ptr::null(),
        );
        LocalFree(descriptor);
        if status != ERROR_SUCCESS {
            return Err(std::io::Error::from_raw_os_error(status as i32).to_string());
        }
        Ok(())
    }
}

fn wide(path: &Path) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    path.as_os_str().encode_wide().chain(std::iter::once(0)).collect()
}

fn last_error() -> String {
    std::io::Error::last_os_error().to_string()
}

/// For tests elsewhere in the crate: give `path` an access list that lets
/// everyone read it, the Windows form of `chmod 644`.
#[cfg(test)]
pub(crate) fn let_everyone_read(path: &Path) {
    let sid = TokenSid::read(TokenUser).unwrap().sid_string().unwrap();
    restrict_to(&wide(path), &format!("D:P(A;;FA;;;{sid})(A;;FR;;;WD)")).unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The server's user as SDDL text writes it in an access list: its
    /// `S-1-5-...` form, or an alias such as `LA` for the built-in
    /// Administrator, which is what GitHub's Windows runners run as.
    fn trustee_in_sddl(sid: &str) -> String {
        use windows_sys::Win32::Security::Authorization::ConvertSecurityDescriptorToStringSecurityDescriptorW;
        let sddl: Vec<u16> = format!("D:(A;;FA;;;{sid})").encode_utf16().chain(std::iter::once(0)).collect();
        let text = unsafe {
            let mut descriptor: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
            assert_ne!(ConvertStringSecurityDescriptorToSecurityDescriptorW(sddl.as_ptr(), SDDL_REVISION_1, &mut descriptor, std::ptr::null_mut()), 0);
            let mut text: *mut u16 = std::ptr::null_mut();
            assert_ne!(ConvertSecurityDescriptorToStringSecurityDescriptorW(descriptor, SDDL_REVISION_1, DACL_SECURITY_INFORMATION, &mut text, std::ptr::null_mut()), 0);
            let length = (0..).take_while(|&i| *text.add(i) != 0).count();
            let written = String::from_utf16_lossy(std::slice::from_raw_parts(text, length));
            LocalFree(text.cast());
            LocalFree(descriptor);
            written
        };
        let trustee = text.rsplit(";;;").next().unwrap().trim_end_matches(')');
        format!(";;;{trustee})")
    }

    /// The access list `path` has, as SDDL text.
    fn access_list(path: &Path) -> String {
        use windows_sys::Win32::Security::Authorization::ConvertSecurityDescriptorToStringSecurityDescriptorW;
        let path = wide(path);
        unsafe {
            let mut descriptor: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
            let status = GetNamedSecurityInfoW(
                path.as_ptr(),
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                &mut descriptor,
            );
            assert_eq!(status, ERROR_SUCCESS);
            let mut text: *mut u16 = std::ptr::null_mut();
            assert_ne!(ConvertSecurityDescriptorToStringSecurityDescriptorW(descriptor, SDDL_REVISION_1, DACL_SECURITY_INFORMATION, &mut text, std::ptr::null_mut()), 0);
            let length = (0..).take_while(|&i| *text.add(i) != 0).count();
            let sddl = String::from_utf16_lossy(std::slice::from_raw_parts(text, length));
            LocalFree(text.cast());
            LocalFree(descriptor);
            sddl
        }
    }

    #[test]
    fn the_directory_and_its_files_grant_the_servers_user_only() {
        let base = tempfile::tempdir().unwrap();
        let dir = base.path().join("held");
        private_dir(&dir, "uploads held on disk").expect("a directory the server creates is made private");
        let sid = trustee_in_sddl(&TokenSid::read(TokenUser).unwrap().sid_string().unwrap());
        let listed = access_list(&dir);
        assert!(listed.starts_with("D:P"), "protected, nothing inherited: {listed}");
        assert_eq!(listed.matches("(A;").count(), 1, "one entry: {listed}");
        assert!(listed.contains(&sid), "for the server's user: {listed}");

        let file = dir.join("held-file");
        std::fs::write(&file, b"a person's file").unwrap();
        let inherited = access_list(&file);
        assert_eq!(inherited.matches("(A;").count(), 1, "a file inside inherits the one entry: {inherited}");
        assert!(inherited.contains(&sid), "{inherited}");

        private_dir(&dir, "uploads held on disk").expect("making it private again is harmless");
    }

    /// A file only its owner and the system can read is private; one that
    /// grants everyone read access is not.
    #[test]
    fn a_file_others_can_read_is_told_apart() {
        let base = tempfile::tempdir().unwrap();
        let file = base.path().join("grant.txt");
        std::fs::write(&file, b"corvid_grant").unwrap();
        // What a fresh file inherits depends on the machine (a shared
        // `%TEMP%` can grant other local users), so each case below sets
        // the access list it checks.
        let sid = TokenSid::read(TokenUser).unwrap().sid_string().unwrap();
        let path = wide(&file);
        restrict_to(&path, &format!("D:P(A;;FA;;;{sid})(A;;FA;;;SY)")).unwrap();
        assert!(!others_can_read(&file).unwrap(), "{}", access_list(&file));
        restrict_to(&path, &format!("D:P(A;;FA;;;{sid})(A;;FR;;;WD)")).unwrap();
        assert!(others_can_read(&file).unwrap(), "everyone may read it: {}", access_list(&file));
        restrict_to(&path, &format!("D:P(A;;FA;;;{sid})(A;;0x100000;;;WD)")).unwrap();
        assert!(!others_can_read(&file).unwrap(), "synchronize alone reads nothing: {}", access_list(&file));
    }

    #[test]
    fn a_file_where_the_directory_should_be_is_refused() {
        let base = tempfile::tempdir().unwrap();
        let not_a_dir = base.path().join("held");
        std::fs::write(&not_a_dir, b"").unwrap();
        let refused = private_dir(&not_a_dir, "uploads held on disk").unwrap_err();
        assert!(refused.contains("is not a directory"), "{refused}");
    }
}
