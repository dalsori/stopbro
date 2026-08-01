//! Análisis de seguridad.

pub mod secrets;

use crate::config::{Config, severity_rank};
use crate::report::Reporter;
use crate::tool::{self, Via};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct Finding {
    pub tool: String,
    /// low | medium | high | critical
    pub sev: String,
    pub file: Option<String>,
    pub line: Option<u32>,
    pub rule: String,
    pub msg: String,
}

impl Finding {
    pub fn loc(&self) -> Option<String> {
        let f = self.file.as_ref()?;
        Some(match self.line {
            Some(l) => format!("{f}:{l}"),
            None => f.clone(),
        })
    }
}

pub struct Report {
    pub findings: Vec<Finding>,
    /// Herramientas que no se pudieron ejecutar, con el motivo.
    pub skipped: Vec<String>,
}

impl Report {
    /// Hallazgos que bloquean según `fail_on`.
    pub fn blocking(&self, cfg: &Config) -> Vec<&Finding> {
        let min = severity_rank(&cfg.sec.fail_on);
        self.findings
            .iter()
            .filter(|f| severity_rank(&f.sev) >= min)
            .collect()
    }
}

/// Ejecuta todas las capas activas sobre el índice.
pub fn scan(
    root: &Path,
    cfg: &Config,
    files: &[PathBuf],
    diff: &str,
    rep: &Reporter,
    deep: bool,
) -> Report {
    let mut findings = Vec::new();
    let mut skipped = Vec::new();

    if cfg.sec.secrets {
        let mut f = secrets::scan_diff(diff, &cfg.sec.allowlist);
        f.extend(secrets::scan_paths(files));
        rep_layer(rep, "Secretos", f.len(), None);
        findings.extend(f);
    }

    if cfg.sec.gitleaks {
        match gitleaks(root) {
            Ok(f) => {
                rep_layer(rep, "gitleaks", f.len(), None);
                findings.extend(f);
            }
            Err(why) => {
                rep_layer(rep, "gitleaks", 0, Some(&why));
                skipped.push(format!("gitleaks: {why}"));
            }
        }
    }

    if cfg.sec.semgrep && !files.is_empty() {
        match semgrep(root, cfg, files) {
            Ok(f) => {
                rep_layer(rep, "semgrep (SAST)", f.len(), None);
                findings.extend(f);
            }
            Err(why) => {
                rep_layer(rep, "semgrep (SAST)", 0, Some(&why));
                skipped.push(format!("semgrep: {why}"));
            }
        }
    }

    if cfg.sec.deps {
        match osv(root) {
            Ok(f) => {
                rep_layer(rep, "dependencias (osv-scanner)", f.len(), None);
                findings.extend(f);
            }
            Err(why) => {
                rep_layer(rep, "dependencias (osv-scanner)", 0, Some(&why));
                skipped.push(format!("osv-scanner: {why}"));
            }
        }
    }

    if cfg.sec.trivy && deep {
        match trivy(root) {
            Ok(f) => {
                rep_layer(rep, "trivy", f.len(), None);
                findings.extend(f);
            }
            Err(why) => {
                rep_layer(rep, "trivy", 0, Some(&why));
                skipped.push(format!("trivy: {why}"));
            }
        }
    }

    Report { findings, skipped }
}

fn rep_layer(rep: &Reporter, name: &str, n: usize, skip: Option<&str>) {
    match skip {
        Some(why) => rep.skip(name, why),
        None if n == 0 => rep.ok(name, Some("0 hallazgos")),
        None => rep.fail(name, Some(&format!("{n} hallazgo(s)"))),
    }
}

fn gitleaks(root: &Path) -> Result<Vec<Finding>, String> {
    let Some(mut argv) = tool::resolve(root, Via::Bin, "gitleaks") else {
        return Err("no está instalado".into());
    };
    argv.extend(
        [
            "protect",
            "--staged",
            "--no-banner",
            "--report-format",
            "json",
            "--report-path",
            "-",
        ]
        .iter()
        .map(|s| s.to_string()),
    );
    let out = tool::run(root, &argv).map_err(|e| e.to_string())?;
    if out.code != 0 && out.code != 1 {
        let todo = out.all();
        let motivo = todo
            .lines()
            .rfind(|l| !l.trim().is_empty())
            .unwrap_or("error desconocido")
            .to_string();
        return Err(format!("falló (código {}): {motivo}", out.code));
    }
    let raw = out.stdout.trim();
    let json: serde_json::Value = raw
        .find('[')
        .and_then(|i| serde_json::from_str(&raw[i..]).ok())
        .unwrap_or(serde_json::Value::Array(vec![]));
    let empty = vec![];
    Ok(json
        .as_array()
        .unwrap_or(&empty)
        .iter()
        .map(|d| Finding {
            tool: "gitleaks".into(),
            sev: "critical".into(),
            file: d.get("File").and_then(|v| v.as_str()).map(str::to_string),
            line: d
                .get("StartLine")
                .and_then(|v| v.as_u64())
                .map(|v| v as u32),
            rule: d
                .get("RuleID")
                .and_then(|v| v.as_str())
                .unwrap_or("gitleaks")
                .to_string(),
            msg: d
                .get("Description")
                .and_then(|v| v.as_str())
                .unwrap_or("secreto detectado")
                .to_string(),
        })
        .collect())
}

fn semgrep(root: &Path, cfg: &Config, files: &[PathBuf]) -> Result<Vec<Finding>, String> {
    let Some(mut argv) = tool::resolve(root, Via::Bin, "semgrep") else {
        return Err("no está instalado".into());
    };
    let config = if root.join(".semgrep.yml").exists() {
        ".semgrep.yml".to_string()
    } else if root.join(".semgrep.yaml").exists() {
        ".semgrep.yaml".to_string()
    } else {
        cfg.sec.semgrep_config.clone()
    };
    argv.extend(
        ["--json", "--quiet", "--metrics=off", "--config", &config]
            .iter()
            .map(|s| s.to_string()),
    );
    argv.extend(tool::rel_strings(files));

    let out = tool::run(root, &argv).map_err(|e| e.to_string())?;
    let Ok(json) = serde_json::from_str::<serde_json::Value>(out.stdout.trim()) else {
        let err = out.all();
        let hint = if err.contains("connect") || err.contains("network") || err.contains("registry")
        {
            format!("sin acceso a la red para descargar «{config}»")
        } else {
            err.lines()
                .rfind(|l| l.contains("ERROR") || l.contains("error"))
                .map(|l| l.trim().to_string())
                .unwrap_or_else(|| "no devolvió un informe legible".into())
        };
        return Err(hint);
    };
    let empty = vec![];
    let results = json
        .get("results")
        .and_then(|v| v.as_array())
        .unwrap_or(&empty);
    let errores = json
        .get("errors")
        .and_then(|v| v.as_array())
        .unwrap_or(&empty);
    if results.is_empty() && !errores.is_empty() {
        let motivo = errores
            .iter()
            .filter_map(|e| e.get("message").and_then(|m| m.as_str()))
            .next_back()
            .unwrap_or("no pudo analizar los ficheros");
        return Err(first_sentence(motivo));
    }
    Ok(results
        .iter()
        .map(|r| {
            let extra = r.get("extra");
            Finding {
                tool: "semgrep".into(),
                sev: match extra
                    .and_then(|e| e.get("severity"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("WARNING")
                {
                    "ERROR" => "high",
                    "WARNING" => "medium",
                    _ => "low",
                }
                .to_string(),
                file: r.get("path").and_then(|v| v.as_str()).map(str::to_string),
                line: r
                    .get("start")
                    .and_then(|s| s.get("line"))
                    .and_then(|v| v.as_u64())
                    .map(|v| v as u32),
                rule: r
                    .get("check_id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("semgrep")
                    .rsplit('.')
                    .next()
                    .unwrap_or("semgrep")
                    .to_string(),
                msg: first_sentence(
                    extra
                        .and_then(|e| e.get("message"))
                        .and_then(|v| v.as_str())
                        .unwrap_or(""),
                ),
            }
        })
        .collect())
}

/// Los mensajes de semgrep son párrafos enteros con la explicación y la
fn first_sentence(s: &str) -> String {
    let s = s.split('\n').next().unwrap_or("").trim();
    let corte = s.find(". ").map(|i| i + 1).unwrap_or(s.len());
    let s = &s[..corte];
    if s.chars().count() <= 140 {
        return s.to_string();
    }
    let recorte: String = s.chars().take(139).collect();
    format!("{recorte}…")
}

fn osv(root: &Path) -> Result<Vec<Finding>, String> {
    let Some(mut argv) = tool::resolve(root, Via::Bin, "osv-scanner") else {
        return Err("no está instalado".into());
    };
    argv.extend(
        ["--format", "json", "--recursive", "."]
            .iter()
            .map(|s| s.to_string()),
    );
    let out = tool::run(root, &argv).map_err(|e| e.to_string())?;
    let Ok(json) = serde_json::from_str::<serde_json::Value>(out.stdout.trim()) else {
        return Err("no devolvió un informe legible".into());
    };
    let empty = vec![];
    let mut findings = Vec::new();
    for res in json
        .get("results")
        .and_then(|v| v.as_array())
        .unwrap_or(&empty)
    {
        for pkg in res
            .get("packages")
            .and_then(|v| v.as_array())
            .unwrap_or(&empty)
        {
            let name = pkg
                .get("package")
                .and_then(|p| p.get("name"))
                .and_then(|v| v.as_str())
                .unwrap_or("?")
                .to_string();
            for v in pkg
                .get("vulnerabilities")
                .and_then(|v| v.as_array())
                .unwrap_or(&empty)
            {
                let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("?");
                findings.push(Finding {
                    tool: "osv".into(),
                    sev: "high".into(),
                    file: res
                        .get("source")
                        .and_then(|s| s.get("path"))
                        .and_then(|x| x.as_str())
                        .map(str::to_string),
                    line: None,
                    rule: id.to_string(),
                    msg: format!(
                        "{name}: {}",
                        v.get("summary")
                            .and_then(|x| x.as_str())
                            .unwrap_or("dependencia vulnerable")
                    ),
                });
            }
        }
    }
    Ok(findings)
}

fn trivy(root: &Path) -> Result<Vec<Finding>, String> {
    let Some(mut argv) = tool::resolve(root, Via::Bin, "trivy") else {
        return Err("no está instalado".into());
    };
    argv.extend(
        [
            "fs",
            "--scanners",
            "vuln",
            "--format",
            "json",
            "--quiet",
            ".",
        ]
        .iter()
        .map(|s| s.to_string()),
    );
    let out = tool::run(root, &argv).map_err(|e| e.to_string())?;
    let Ok(json) = serde_json::from_str::<serde_json::Value>(out.stdout.trim()) else {
        return Err("no devolvió un informe legible".into());
    };
    let empty = vec![];
    let mut findings = Vec::new();
    for res in json
        .get("Results")
        .and_then(|v| v.as_array())
        .unwrap_or(&empty)
    {
        let target = res
            .get("Target")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        for v in res
            .get("Vulnerabilities")
            .and_then(|v| v.as_array())
            .unwrap_or(&empty)
        {
            findings.push(Finding {
                tool: "trivy".into(),
                sev: v
                    .get("Severity")
                    .and_then(|x| x.as_str())
                    .unwrap_or("MEDIUM")
                    .to_lowercase(),
                file: Some(target.clone()),
                line: None,
                rule: v
                    .get("VulnerabilityID")
                    .and_then(|x| x.as_str())
                    .unwrap_or("?")
                    .to_string(),
                msg: format!(
                    "{}: {}",
                    v.get("PkgName").and_then(|x| x.as_str()).unwrap_or("?"),
                    v.get("Title")
                        .and_then(|x| x.as_str())
                        .unwrap_or("dependencia vulnerable")
                ),
            });
        }
    }
    Ok(findings)
}
