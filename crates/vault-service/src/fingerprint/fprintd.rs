//! fprintd (`net.reactivated.Fprint`, system bus): the proxies and error
//! names the finger unlock needs. Adapted from the shell's
//! `crates/fprintd` (spectra-org/shell, GPL-3.0, decision 171): the vault
//! can't depend on the shell, so the verify half lives here.

/// What a failed call means, as a short word the sheet shows (`Finger::hint`).
pub fn failure_name(name: &str) -> &'static str {
    match name {
        "org.freedesktop.DBus.Error.ServiceUnknown"
        | "org.freedesktop.DBus.Error.NameHasNoOwner" => "no_service",
        "net.reactivated.Fprint.Error.NoSuchDevice" => "no_reader",
        "net.reactivated.Fprint.Error.NoEnrolledPrints" => "no_fingers",
        "net.reactivated.Fprint.Error.AlreadyInUse" => "busy",
        "net.reactivated.Fprint.Error.PermissionDenied"
        | "org.freedesktop.DBus.Error.AccessDenied"
        | "org.freedesktop.DBus.Error.AuthFailed"
        | "org.freedesktop.DBus.Error.InteractiveAuthorizationRequired" => "denied",
        _ => "other",
    }
}

/// No reader, no enrolled finger or no fprintd: nothing to say about it on a
/// sheet (a busy or denied reader is there, so it is still said).
pub fn absent(hint: &str) -> bool {
    matches!(hint, "no_reader" | "no_fingers" | "no_service")
}

/// What a zbus error means (see `failure_name`).
pub fn failure(e: &zbus::Error) -> &'static str {
    match e {
        zbus::Error::MethodError(name, _, _) => failure_name(name.as_str()),
        zbus::Error::FDO(f) => match **f {
            zbus::fdo::Error::ServiceUnknown(_) | zbus::fdo::Error::NameHasNoOwner(_) => {
                "no_service"
            }
            zbus::fdo::Error::AccessDenied(_)
            | zbus::fdo::Error::AuthFailed(_)
            | zbus::fdo::Error::InteractiveAuthorizationRequired(_) => "denied",
            _ => "other",
        },
        _ => "other",
    }
}

/// A `VerifyStatus` result as the sheet's retry hint (None: not a hint).
pub fn retry_hint(result: &str) -> Option<&'static str> {
    Some(match result {
        "verify-retry-scan" => "again",
        "verify-swipe-too-short" => "short",
        "verify-finger-not-centered" => "center",
        "verify-remove-and-retry" => "remove",
        _ => return None,
    })
}

#[zbus::proxy(
    interface = "net.reactivated.Fprint.Manager",
    default_service = "net.reactivated.Fprint",
    default_path = "/net/reactivated/Fprint/Manager"
)]
pub trait Manager {
    /// `NoSuchDevice` without a reader.
    fn get_default_device(&self) -> zbus::Result<zbus::OwnedObjectPath>;
}

#[zbus::proxy(
    interface = "net.reactivated.Fprint.Device",
    default_service = "net.reactivated.Fprint"
)]
pub trait Device {
    /// `""`: the caller's own user (`NoEnrolledPrints` when there are none).
    fn list_enrolled_fingers(&self, username: &str) -> zbus::Result<Vec<String>>;
    /// `""`: the caller. Needs the `verify` polkit action (allowed for an
    /// active local session).
    fn claim(&self, username: &str) -> zbus::Result<()>;
    fn release(&self) -> zbus::Result<()>;
    /// `"any"`: every enrolled finger of the claiming user.
    fn verify_start(&self, finger: &str) -> zbus::Result<()>;
    /// Also after a finished verify (fprintd wants it before the next start).
    fn verify_stop(&self) -> zbus::Result<()>;

    /// `(result, done)`: `verify-match`, `verify-no-match`, a retry hint or
    /// `verify-disconnected` / `verify-unknown-error`.
    #[zbus(signal)]
    fn verify_status(&self, result: &str, done: bool) -> zbus::Result<()>;

    #[zbus(property, name = "finger-present")]
    fn finger_present(&self) -> zbus::Result<bool>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_hints() {
        assert_eq!(
            failure_name("net.reactivated.Fprint.Error.NoEnrolledPrints"),
            "no_fingers"
        );
        assert_eq!(
            failure_name("net.reactivated.Fprint.Error.NoSuchDevice"),
            "no_reader"
        );
        assert_eq!(
            failure_name("org.freedesktop.DBus.Error.ServiceUnknown"),
            "no_service"
        );
        assert_eq!(
            failure_name("net.reactivated.Fprint.Error.AlreadyInUse"),
            "busy"
        );
        assert_eq!(
            failure_name("net.reactivated.Fprint.Error.PermissionDenied"),
            "denied"
        );
        assert_eq!(
            failure_name("net.reactivated.Fprint.Error.Internal"),
            "other"
        );
        assert_eq!(retry_hint("verify-finger-not-centered"), Some("center"));
        assert_eq!(retry_hint("verify-no-match"), None);
    }
}
