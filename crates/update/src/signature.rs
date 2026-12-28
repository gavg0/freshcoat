//! macOS's own seal on an app: whether anything in it was changed, and who sealed it.

use std::{
    path::Path,
    ptr::{self, NonNull},
};

use objc2_core_foundation::{CFRetained, CFString, CFURL};
use objc2_security::{
    SecCSFlags, SecCode, SecRequirement, SecStaticCode, kSecCSCheckAllArchitectures, kSecCSCheckNestedCode, kSecCSRestrictSymlinks,
    kSecCSStrictValidate,
};

const PLAIN: SecCSFlags = SecCSFlags(0);

/// By what macOS knows an app again: its id and the certificate it was sealed with. The same line decides whether it keeps its
/// place in the login items.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Signer(String);

impl Signer {
    /// Whoever sealed the program that runs here.
    pub fn mine() -> Option<Self> {
        // SAFETY: each call fills in what it was given a place for, or says that it didn't.
        unsafe {
            let code: CFRetained<SecCode> = made(|to| SecCode::copy_self(PLAIN, to))?;
            let mut lying = ptr::null();
            let status = code.copy_static_code(PLAIN, NonNull::from(&mut lying));
            let lying = NonNull::new(lying.cast_mut()).filter(|_| status == 0).map(|code| CFRetained::from_raw(code))?;
            Self::sealed(&lying)
        }
    }

    #[cfg(test)]
    pub fn from_line(line: &str) -> Self {
        Self(line.into())
    }

    #[cfg(test)]
    pub fn of(app: &Path) -> Option<Self> {
        Self::sealed(&*code_at(app)?)
    }

    fn sealed(code: &SecStaticCode) -> Option<Self> {
        // SAFETY: as above.
        unsafe {
            let requirement: CFRetained<SecRequirement> = made(|to| SecCode::copy_designated_requirement(code, PLAIN, to))?;
            let mut text = ptr::null();
            let status = requirement.copy_string(PLAIN, NonNull::from(&mut text));
            let text: CFRetained<CFString> =
                NonNull::new(text.cast_mut()).filter(|_| status == 0).map(|text| CFRetained::from_raw(text))?;
            Some(Self(text.to_string()))
        }
    }

    /// Sealed with that certificate, or with any. Without one the line names this one build and no other.
    pub fn is_by(&self, certificate: Option<&str>) -> bool {
        match certificate {
            Some(hash) => self.0.contains(&format!("certificate leaf = H\"{hash}\"")),
            None => self.0.contains("certificate "),
        }
    }

    /// Everything in the app is as it was sealed, and the same one sealed it. The number is macOS's reason.
    pub fn check(&self, app: &Path) -> Result<(), i32> {
        let code = code_at(app).ok_or(-1)?;
        let flags = SecCSFlags(kSecCSCheckAllArchitectures | kSecCSCheckNestedCode | kSecCSStrictValidate | kSecCSRestrictSymlinks);
        // SAFETY: as above.
        unsafe {
            let line = CFString::from_str(&self.0);
            let requirement: CFRetained<SecRequirement> = made(|to| SecRequirement::create_with_string(&line, PLAIN, to)).ok_or(-2)?;
            match code.check_validity_with_errors(flags, Some(&requirement), ptr::null_mut()) {
                0 => Ok(()),
                reason => Err(reason),
            }
        }
    }
}

fn code_at(app: &Path) -> Option<CFRetained<SecStaticCode>> {
    let url = CFURL::from_directory_path(app)?;
    let mut code = ptr::null();
    // SAFETY: as above.
    unsafe {
        let status = SecStaticCode::create_with_path(&url, PLAIN, NonNull::from(&mut code));
        NonNull::new(code.cast_mut()).filter(|_| status == 0).map(|code| CFRetained::from_raw(code))
    }
}

/// # Safety
/// `make` leaves an object it owns, or a null.
unsafe fn made<T: objc2_core_foundation::Type>(make: impl FnOnce(NonNull<*mut T>) -> i32) -> Option<CFRetained<T>> {
    let mut object = ptr::null_mut();
    let status = make(NonNull::from(&mut object));
    // SAFETY: the promise above.
    NonNull::new(object).filter(|_| status == 0).map(|object| unsafe { CFRetained::from_raw(object) })
}
