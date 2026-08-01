//! Salida por terminal.

use std::cell::RefCell;
use std::io::IsTerminal;
use std::time::Duration;

/// Códigos ANSI. Se vacían si la salida no es un TTY o si `NO_COLOR` está
#[derive(Clone, Copy)]
pub struct Style {
    pub on: bool,
}

impl Style {
    pub fn detect(force_off: bool) -> Self {
        let on =
            !force_off && std::env::var_os("NO_COLOR").is_none() && std::io::stderr().is_terminal();
        Style { on }
    }

    fn wrap(&self, code: &str, s: &str) -> String {
        if self.on {
            format!("\x1b[{code}m{s}\x1b[0m")
        } else {
            s.to_string()
        }
    }

    pub fn green(&self, s: &str) -> String {
        self.wrap("32", s)
    }
    pub fn red(&self, s: &str) -> String {
        self.wrap("31", s)
    }
    pub fn yellow(&self, s: &str) -> String {
        self.wrap("33", s)
    }
    pub fn blue(&self, s: &str) -> String {
        self.wrap("34", s)
    }
    pub fn dim(&self, s: &str) -> String {
        self.wrap("2", s)
    }
    pub fn bold(&self, s: &str) -> String {
        self.wrap("1", s)
    }
}

/// Escribe siempre en stderr. stdout queda libre para salidas máquina-legibles
pub struct Reporter {
    pub st: Style,
    pub verbose: bool,
    /// No escribe nada. Lo usan los modos `--json`, donde la única salida
    quiet: bool,
    indent: RefCell<usize>,
}

impl Reporter {
    pub fn new(st: Style, verbose: bool) -> Self {
        Reporter {
            st,
            verbose,
            quiet: false,
            indent: RefCell::new(0),
        }
    }

    pub fn silent(st: Style) -> Self {
        Reporter {
            st,
            verbose: false,
            quiet: true,
            indent: RefCell::new(0),
        }
    }

    fn pad(&self) -> String {
        "  ".repeat(*self.indent.borrow())
    }

    fn line(&self, s: &str) {
        if self.quiet {
            return;
        }
        eprintln!("{}{}", self.pad(), s);
    }

    /// Cabecera de una fase (`stopbro · commit`). Reinicia la indentación.
    pub fn header(&self, cmd: &str) {
        *self.indent.borrow_mut() = 0;
        if self.quiet {
            *self.indent.borrow_mut() = 1;
            return;
        }
        eprintln!();
        self.line(&format!(
            "{} {} {}",
            self.st.bold("stopbro"),
            self.st.dim("·"),
            self.st.bold(cmd)
        ));
        *self.indent.borrow_mut() = 1;
    }

    /// Agrupador dentro de una fase (`TypeScript`, `Seguridad`).
    pub fn group(&self, name: &str) {
        *self.indent.borrow_mut() = 1;
        self.line(&self.st.blue(name));
        *self.indent.borrow_mut() = 2;
    }

    pub fn ok(&self, label: &str, note: Option<&str>) {
        let note = note
            .map(|n| format!(" {}", self.st.dim(n)))
            .unwrap_or_default();
        self.line(&format!("{} {}{}", self.st.green("✔"), label, note));
    }

    pub fn fail(&self, label: &str, note: Option<&str>) {
        let note = note
            .map(|n| format!(" {}", self.st.dim(n)))
            .unwrap_or_default();
        self.line(&format!("{} {}{}", self.st.red("✖"), label, note));
    }

    pub fn warn(&self, label: &str) {
        self.line(&format!("{} {}", self.st.yellow("!"), label));
    }

    pub fn skip(&self, label: &str, reason: &str) {
        self.line(&self.st.dim(&format!("· {label} ({reason})")));
    }

    pub fn info(&self, msg: &str) {
        self.line(&self.st.dim(msg));
    }

    /// Detalle de un problema concreto, con la ubicación en formato
    pub fn detail(&self, loc: Option<&str>, rule: Option<&str>, msg: &str) {
        if self.quiet {
            return;
        }
        let loc = loc
            .map(|l| format!("{} ", self.st.bold(l)))
            .unwrap_or_default();
        let rule = rule
            .map(|r| format!(" {}", self.st.dim(&format!("[{r}]"))))
            .unwrap_or_default();
        eprintln!("{}  {}{}{}", self.pad(), loc, msg, rule);
    }

    /// Volcado bruto de la salida de una herramienta. Recortado salvo en modo
    pub fn raw(&self, text: &str) {
        if self.quiet {
            return;
        }
        let text = text.trim_end();
        if text.is_empty() {
            return;
        }
        let lines: Vec<&str> = text.lines().collect();
        let limit = if self.verbose { lines.len() } else { 20 };
        for l in lines.iter().take(limit) {
            eprintln!("{}  {}", self.pad(), self.st.dim(l));
        }
        if lines.len() > limit {
            eprintln!(
                "{}  {}",
                self.pad(),
                self.st
                    .dim(&format!("… {} líneas más (usa -v)", lines.len() - limit))
            );
        }
    }

    pub fn blank(&self) {
        if self.quiet {
            return;
        }
        eprintln!();
    }

    /// Cierre de la ejecución.
    pub fn summary(&self, ok: bool, elapsed: Duration, blocked: bool) {
        *self.indent.borrow_mut() = 1;
        self.blank();
        let secs = elapsed.as_secs_f64();
        if ok {
            self.line(&format!(
                "{} {}",
                self.st.green("✔"),
                self.st.bold("Todo en orden")
            ));
        } else if blocked {
            self.line(&format!(
                "{} {}",
                self.st.red("✖"),
                self.st.bold("Bloqueado")
            ));
        } else {
            self.line(&format!(
                "{} {}",
                self.st.yellow("!"),
                self.st.bold("Con avisos")
            ));
        }
        self.line(&self.st.dim(&format!("Tiempo: {secs:.1} s")));
        *self.indent.borrow_mut() = 0;
        eprintln!();
    }
}
