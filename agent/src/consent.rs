//! The two yeses that the law makes a person's: signing the declaration and opening the real service. The program asks for
//! them itself, so a flag typed by an assistant is not enough.
use std::fs::File;
use std::io::{BufRead as _, BufReader, Write as _};
use std::process::{Command, Stdio};

use crate::fail::{Class, Fail};

/// Puts a question to the person, naming the answer that means yes.
pub(crate) type Ask<'a> = dyn Fn(&str, &str) -> Result<(), Fail> + 'a;

pub(crate) fn refused() -> Fail {
    Fail::new(Class::Setup, "not_confirmed", "la persona no lo ha confirmado; no se ha cambiado nada")
}

/// A dialog of macOS; the terminal elsewhere.
pub(crate) fn person(question: &str, yes: &str) -> Result<(), Fail> {
    // For trying the program out: a release build does not have this.
    #[cfg(debug_assertions)]
    if let Some(answer) = std::env::var_os("VERIFACTU_TEST_CONSENT") {
        return if answer == "yes" { Ok(()) } else { Err(refused()) };
    }
    // A test never opens a dialog on somebody's screen.
    if cfg!(test) {
        return Err(refused());
    }
    let said = if cfg!(target_os = "macos") { dialog(question, yes)? } else { terminal(question, yes)? };
    if said { Ok(()) } else { Err(refused()) }
}

/// The texts travel as arguments, never as part of the script.
fn dialog(question: &str, yes: &str) -> Result<bool, Fail> {
    const SCRIPT: [&str; 4] = [
        "on run argv",
        "set answer to display dialog (item 1 of argv) with title \"VERI*FACTU\" buttons {\"Cancelar\", item 2 of argv} \
         default button \"Cancelar\" cancel button \"Cancelar\" with icon caution giving up after 600",
        "if not gave up of answer then return button returned of answer",
        "end run",
    ];
    let script = SCRIPT.iter().flat_map(|line| ["-e", line]);
    let out = Command::new("/usr/bin/osascript").args(script).args([question, yes]).stderr(Stdio::null()).output()?;
    Ok(out.status.success() && String::from_utf8_lossy(&out.stdout).trim_end() == yes)
}

/// Standard input carries the JSON, so the answer is read from the terminal itself.
fn terminal(question: &str, yes: &str) -> Result<bool, Fail> {
    let missing = |_| Fail::new(Class::Setup, "no_terminal", "ejecute este comando en un terminal: lo confirma la persona");
    let mut tty = File::options().read(true).write(true).open("/dev/tty").map_err(missing)?;
    writeln!(tty, "{question}\n\nEscriba «{yes}» para confirmar; cualquier otra cosa cancela:")?;
    let mut line = String::new();
    BufReader::new(&tty).read_line(&mut line)?;
    Ok(line.trim() == yes)
}
