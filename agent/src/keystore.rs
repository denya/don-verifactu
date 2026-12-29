//! Where the password of the certificate is kept, by this program itself: the macOS Keychain, the Windows Credential Manager,
//! or on Linux the Secret Service through `secret-tool` when the desktop has one.
//!
//! `account` is the installation. The password is never an argument of a command.

const SERVICE: &str = "verifactu";

pub(crate) use native::{load, store};

/// The item is created and read by this process, so macOS lets this program read it without a question and asks the person
/// before any other program does. It tells programs apart by their signature: a build without a developer's signature is
/// known only by its exact content, so after an update macOS asks once again.
#[cfg(target_os = "macos")]
mod native {
    use security_framework::passwords::{delete_generic_password, get_generic_password, set_generic_password};

    use super::SERVICE;
    use crate::system::{from_hex, to_hex};

    /// Kept as hexadecimal digits, as earlier versions did.
    pub(crate) fn store(account: &str, password: &str) -> bool {
        // An item that another program made would keep its list of who may read it: a new one is made instead.
        delete_generic_password(SERVICE, account).ok();
        set_generic_password(SERVICE, account, to_hex(password.as_bytes()).as_bytes()).is_ok()
            && load(account).as_deref() == Some(password)
    }

    pub(crate) fn load(account: &str) -> Option<String> {
        let bytes = get_generic_password(SERVICE, account).ok()?;
        from_hex(std::str::from_utf8(&bytes).ok()?)
    }
}

/// Every program of the same Windows user can read a credential of this kind.
#[cfg(windows)]
mod native {
    use keyring::Entry;

    use super::SERVICE;

    pub(crate) fn store(account: &str, password: &str) -> bool {
        Entry::new(SERVICE, account).is_ok_and(|e| e.set_password(password).is_ok()) && load(account).as_deref() == Some(password)
    }

    pub(crate) fn load(account: &str) -> Option<String> {
        Entry::new(SERVICE, account).ok()?.get_password().ok()
    }
}

/// Without `secret-tool` or without a Secret Service nothing is kept, and the person is asked each time. An unlocked
/// collection is open to every program of the session.
#[cfg(not(any(target_os = "macos", windows)))]
mod native {
    use std::io::Write as _;
    use std::process::{Command, Stdio};

    use super::SERVICE;
    use crate::system::find;

    pub(crate) fn store(account: &str, password: &str) -> bool {
        let Some(tool) = find("secret-tool") else { return false };
        let label = "--label=VERI*FACTU: contraseña del certificado";
        let child = Command::new(tool)
            .args(["store", label, "service", SERVICE, "account", account])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        let Ok(mut child) = child else { return false };
        let written = child.stdin.take().is_some_and(|mut stdin| stdin.write_all(password.as_bytes()).is_ok());
        let done = child.wait().is_ok_and(|status| status.success());
        written && done && load(account).as_deref() == Some(password)
    }

    pub(crate) fn load(account: &str) -> Option<String> {
        let tool = find("secret-tool")?;
        let out = Command::new(tool).args(["lookup", "service", SERVICE, "account", account]).stderr(Stdio::null()).output();
        let out = out.ok().filter(|out| out.status.success())?;
        String::from_utf8(out.stdout).ok().filter(|said| !said.is_empty())
    }
}
