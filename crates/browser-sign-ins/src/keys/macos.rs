// Ported from T3 Code. Copyright (c) 2026 T3 Tools Inc. MIT License, see NOTICE.

use std::ptr;

use core_foundation::base::TCFType;
use core_foundation::string::CFString;
use core_foundation_sys::user_notification::{
    CFUserNotificationDisplayAlert, kCFUserNotificationAlternateResponse,
    kCFUserNotificationCancelResponse, kCFUserNotificationCautionAlertLevel,
};
use security_framework::passwords::{PasswordOptions, generic_password};
use zeroize::Zeroize;

use super::KeyError;
use crate::{Address, Secret};

/// `errSecItemNotFound`.
const NOT_FOUND: i32 = -25300;

pub(super) fn confirm_copy(browser: &str, address: &Address) -> Result<bool, i32> {
    let title = CFString::new(&format!("Copy sign-ins from {browser}?"));
    let message = CFString::new(&format!(
        "copy-sign-ins will send your sign-ins for the sites you picked to {}.\n\n\
         If you ever chose Always Allow, stop and take it back in Keychain Access first.",
        address.as_str()
    ));
    let stop = CFString::new("Stop");
    let once = CFString::new("Copy Once");
    let mut response = kCFUserNotificationCancelResponse;
    // SAFETY: The strings and the response live through this synchronous call.
    // The optional URLs and third button can be null.
    let status = unsafe {
        CFUserNotificationDisplayAlert(
            0.0,
            kCFUserNotificationCautionAlertLevel,
            ptr::null(),
            ptr::null(),
            ptr::null(),
            title.as_concrete_TypeRef(),
            message.as_concrete_TypeRef(),
            stop.as_concrete_TypeRef(),
            once.as_concrete_TypeRef(),
            ptr::null(),
            &mut response,
        )
    };
    if status != 0 {
        return Err(status);
    }
    Ok(response == kCFUserNotificationAlternateResponse)
}

/// Asks the keychain from this process, so its question names this program. It
/// has no time limit: the person may have to look up their password.
pub(super) fn passphrase(service: &str, account: &str) -> Result<Secret, KeyError> {
    let options = PasswordOptions::new_generic_password(service, account);
    let bytes = generic_password(options).map_err(|error| {
        if error.code() == NOT_FOUND {
            KeyError::Missing
        } else {
            KeyError::Refused
        }
    })?;
    match String::from_utf8(bytes) {
        Ok(text) if text.is_empty() => Err(KeyError::Missing),
        Ok(text) => Ok(Secret::new(text)),
        Err(error) => {
            error.into_bytes().zeroize();
            Err(KeyError::Unavailable)
        }
    }
}
