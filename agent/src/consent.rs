//! The two yeses that the law makes a person's: signing the declaration and opening the real service. The program asks for
//! them itself, so a flag typed by an assistant is not enough.
use std::fs::File;
use std::io::{BufRead as _, BufReader, Write as _};

use crate::fail::{Class, Fail};
use crate::window;

/// Puts a question to the person, naming the answer that means yes.
pub(crate) type Ask<'a> = dyn Fn(&str, &str) -> Result<(), Fail> + 'a;

pub(crate) fn refused() -> Fail {
    Fail::new(Class::Setup, "not_confirmed", "la persona no lo ha confirmado; no se ha cambiado nada")
}

/// The program's own window; the terminal where there is none and the person is at it.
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
    let said = match window::confirm(question, yes)? {
        Some(said) => said,
        None if window::may_use_terminal() => terminal(question, yes)?,
        None => return Err(window::no_window("no hay pantalla, zenity ni kdialog")),
    };
    if said { Ok(()) } else { Err(refused()) }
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
