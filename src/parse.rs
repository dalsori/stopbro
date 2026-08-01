//! Traducción de la salida de cada herramienta a una lista de problemas.

use crate::tool::Out;
use regex::Regex;
use std::sync::OnceLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Sev {
    Warning,
    Error,
}

#[derive(Debug, Clone)]
pub struct Issue {
    pub file: Option<String>,
    pub line: Option<u32>,
    pub col: Option<u32>,
    pub rule: Option<String>,
    pub msg: String,
    pub sev: Sev,
}

impl Issue {
    pub fn loc(&self) -> Option<String> {
        let f = self.file.as_ref()?;
        Some(match (self.line, self.col) {
            (Some(l), Some(c)) => format!("{f}:{l}:{c}"),
            (Some(l), None) => format!("{f}:{l}"),
            _ => f.clone(),
        })
    }

    /// Clave estable para comparar dos ejecuciones del mismo linter y saber
    pub fn key(&self) -> String {
        format!(
            "{}|{}|{}",
            self.file.clone().unwrap_or_default(),
            self.rule.clone().unwrap_or_default(),
            self.msg
        )
    }
}

/// Formato de salida de cada herramienta.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fmt {
    /// Sin estructura: solo cuenta el código de salida.
    Exit,
    /// `fichero:línea:columna: mensaje`
    Text,
    /// `fichero(línea,columna): error TSxxxx: mensaje`
    Tsc,
    /// `eslint --format json`
    Eslint,
    /// `ruff check --output-format json`
    Ruff,
    /// `error[E0308]: …` + `  --> src/x.rs:5:9`
    Cargo,
}

fn re(cell: &'static OnceLock<Regex>, pat: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pat).expect("regex interna inválida"))
}

pub fn parse(fmt: Fmt, out: &Out) -> Vec<Issue> {
    match fmt {
        Fmt::Exit => vec![],
        Fmt::Text => parse_text(&out.all()),
        Fmt::Tsc => parse_tsc(&out.all()),
        Fmt::Eslint => parse_eslint(&out.stdout),
        Fmt::Ruff => parse_ruff(&out.stdout),
        Fmt::Cargo => parse_cargo(&out.all()),
    }
}

fn parse_text(s: &str) -> Vec<Issue> {
    static R: OnceLock<Regex> = OnceLock::new();
    let r = re(
        &R,
        r"(?m)^[ \t]*(?P<file>[^\s:][^:\n]*\.[A-Za-z0-9]+):(?P<line>\d+)(?::(?P<col>\d+))?:?[ \t]+(?P<msg>.+)$",
    );
    r.captures_iter(s)
        .map(|c| {
            let msg = c["msg"].trim().to_string();
            let sev = if msg.to_lowercase().starts_with("warning") {
                Sev::Warning
            } else {
                Sev::Error
            };
            Issue {
                file: Some(c["file"].to_string()),
                line: c.name("line").and_then(|m| m.as_str().parse().ok()),
                col: c.name("col").and_then(|m| m.as_str().parse().ok()),
                rule: trailing_rule(&msg),
                msg,
                sev,
            }
        })
        .collect()
}

/// golangci-lint y phpcs cierran el mensaje con el nombre del linter entre
fn trailing_rule(msg: &str) -> Option<String> {
    static R: OnceLock<Regex> = OnceLock::new();
    let r = re(&R, r"\(([a-z0-9_\-\.]+)\)\s*$");
    r.captures(msg).map(|c| c[1].to_string())
}

fn parse_tsc(s: &str) -> Vec<Issue> {
    static R: OnceLock<Regex> = OnceLock::new();
    let r = re(
        &R,
        r"(?m)^(?P<file>[^\s(][^(]*)\((?P<line>\d+),(?P<col>\d+)\):\s+(?P<sev>error|warning)\s+(?P<code>TS\d+):\s+(?P<msg>.+)$",
    );
    r.captures_iter(s)
        .map(|c| Issue {
            file: Some(c["file"].to_string()),
            line: c["line"].parse().ok(),
            col: c["col"].parse().ok(),
            rule: Some(c["code"].to_string()),
            msg: c["msg"].trim().to_string(),
            sev: if &c["sev"] == "warning" {
                Sev::Warning
            } else {
                Sev::Error
            },
        })
        .collect()
}

fn parse_eslint(stdout: &str) -> Vec<Issue> {
    let json: serde_json::Value = match serde_json::from_str(stdout.trim()) {
        Ok(v) => v,
        Err(_) => return vec![],
    };
    let empty: Vec<serde_json::Value> = Vec::new();
    let mut out = Vec::new();
    for file in json.as_array().unwrap_or(&empty).iter() {
        let path = file
            .get("filePath")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string();
        for m in file
            .get("messages")
            .and_then(|v| v.as_array())
            .unwrap_or(&empty)
        {
            let text = m
                .get("message")
                .and_then(|v| v.as_str())
                .unwrap_or_default();
            if text.starts_with("File ignored") {
                continue;
            }
            out.push(Issue {
                file: Some(rel(&path)),
                line: m.get("line").and_then(|v| v.as_u64()).map(|v| v as u32),
                col: m.get("column").and_then(|v| v.as_u64()).map(|v| v as u32),
                rule: m
                    .get("ruleId")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string()),
                msg: text.to_string(),
                sev: if m.get("severity").and_then(|v| v.as_u64()) == Some(1) {
                    Sev::Warning
                } else {
                    Sev::Error
                },
            });
        }
    }
    out
}

fn parse_ruff(stdout: &str) -> Vec<Issue> {
    let json: serde_json::Value = match serde_json::from_str(stdout.trim()) {
        Ok(v) => v,
        Err(_) => return vec![],
    };
    let empty: Vec<serde_json::Value> = Vec::new();
    json.as_array()
        .unwrap_or(&empty)
        .iter()
        .map(|d| Issue {
            file: d.get("filename").and_then(|v| v.as_str()).map(rel),
            line: d
                .get("location")
                .and_then(|l| l.get("row"))
                .and_then(|v| v.as_u64())
                .map(|v| v as u32),
            col: d
                .get("location")
                .and_then(|l| l.get("column"))
                .and_then(|v| v.as_u64())
                .map(|v| v as u32),
            rule: d
                .get("code")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string()),
            msg: d
                .get("message")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string(),
            sev: Sev::Error,
        })
        .collect()
}

fn parse_cargo(s: &str) -> Vec<Issue> {
    static HEAD: OnceLock<Regex> = OnceLock::new();
    static LOC: OnceLock<Regex> = OnceLock::new();
    let head = re(
        &HEAD,
        r"^(?P<sev>error|warning)(?:\[(?P<code>[A-Za-z0-9]+)\])?:\s+(?P<msg>.+)$",
    );
    let loc = re(
        &LOC,
        r"^\s*-->\s+(?P<file>[^:]+):(?P<line>\d+):(?P<col>\d+)",
    );

    let mut out: Vec<Issue> = Vec::new();
    for line in s.lines() {
        if let Some(c) = head.captures(line) {
            let msg = c["msg"].trim().to_string();
            if msg.starts_with("aborting due to")
                || msg.starts_with("could not compile")
                || msg.contains("generated ")
            {
                continue;
            }
            out.push(Issue {
                file: None,
                line: None,
                col: None,
                rule: c.name("code").map(|m| m.as_str().to_string()),
                msg,
                sev: if &c["sev"] == "warning" {
                    Sev::Warning
                } else {
                    Sev::Error
                },
            });
        } else if let Some(c) = loc.captures(line)
            && let Some(last) = out.last_mut()
            && last.file.is_none()
        {
            last.file = Some(c["file"].to_string());
            last.line = c["line"].parse().ok();
            last.col = c["col"].parse().ok();
        }
    }
    out
}

/// Las herramientas de JS devuelven rutas absolutas; el resto del informe usa
fn rel(path: &str) -> String {
    let cwd = std::env::current_dir().unwrap_or_default();
    let cwd = cwd.to_string_lossy();
    path.strip_prefix(&format!("{cwd}/"))
        .unwrap_or(path)
        .to_string()
}

/// Filtra por severidad y devuelve (bloqueantes, avisos).
pub fn split_sev(issues: Vec<Issue>, allow_warnings: bool) -> (Vec<Issue>, Vec<Issue>) {
    if allow_warnings {
        issues.into_iter().partition(|i| i.sev == Sev::Error)
    } else {
        (issues, Vec::new())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tsc_se_parsea_con_fichero_y_linea() {
        let out = Out {
            code: 1,
            stdout: "src/login.ts(58,3): error TS6133: 'x' is declared but never used.".into(),
            stderr: String::new(),
        };
        let i = parse(Fmt::Tsc, &out);
        assert_eq!(i.len(), 1);
        assert_eq!(i[0].loc().unwrap(), "src/login.ts:58:3");
        assert_eq!(i[0].rule.as_deref(), Some("TS6133"));
    }

    #[test]
    fn cargo_asocia_la_flecha_al_error_anterior() {
        let out = Out {
            code: 1,
            stdout: String::new(),
            stderr: "error[E0308]: mismatched types\n  --> src/main.rs:5:9\n".into(),
        };
        let i = parse(Fmt::Cargo, &out);
        assert_eq!(i.len(), 1);
        assert_eq!(i[0].loc().unwrap(), "src/main.rs:5:9");
    }

    #[test]
    fn eslint_json_cuenta_avisos_y_errores() {
        let out = Out {
            code: 1,
            stdout: r#"[{"filePath":"/tmp/a.ts","messages":[
                {"ruleId":"no-unused-vars","severity":2,"message":"x no se usa","line":58,"column":7},
                {"ruleId":"eqeqeq","severity":1,"message":"usa ===","line":9,"column":1}]}]"#
                .into(),
            stderr: String::new(),
        };
        let i = parse(Fmt::Eslint, &out);
        assert_eq!(i.len(), 2);
        assert_eq!(i[0].sev, Sev::Error);
        assert_eq!(i[1].sev, Sev::Warning);
    }

    #[test]
    fn el_nombre_del_fichero_no_cruza_saltos_de_linea() {
        let out = Out {
            code: 1,
            stdout: String::new(),
            stderr:
                "# demo/internal/sum\ninternal/sum/sum.go:6:2: declared and not used: noUsada\n"
                    .into(),
        };
        let i = parse(Fmt::Text, &out);
        assert_eq!(i.len(), 1);
        assert_eq!(i[0].file.as_deref(), Some("internal/sum/sum.go"));
        assert!(!i[0].file.as_deref().unwrap().contains('\n'));
        assert_eq!(i[0].line, Some(6));
    }

    #[test]
    fn texto_generico_extrae_el_linter_entre_parentesis() {
        let out = Out {
            code: 1,
            stdout: "internal/run/run.go:12:34: error no comprobado (errcheck)".into(),
            stderr: String::new(),
        };
        let i = parse(Fmt::Text, &out);
        assert_eq!(i.len(), 1);
        assert_eq!(i[0].rule.as_deref(), Some("errcheck"));
    }
}
