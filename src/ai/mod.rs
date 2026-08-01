//! Revisión del diff con un modelo de lenguaje.

use crate::config::{AiCfg, severity_rank};
use serde_json::{Value, json};
use std::time::Duration;

#[derive(Debug, Clone)]
pub struct Finding {
    pub sev: String,
    pub kind: String,
    pub file: Option<String>,
    pub line: Option<u32>,
    pub msg: String,
    pub fix: Option<String>,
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

/// Instrucciones para el modelo.
const SYSTEM: &str = "\
Eres un revisor de seguridad. Analizas un diff de git y devuelves JSON.

Examina CADA línea que empieza por `+`. Para cada una, pregúntate si contiene:
inyección SQL (concatenar entrada en una consulta), inyección de comandos
(shell=True, exec, system), XSS (HTML construido con entrada del usuario), eval
sobre datos externos, deserialización insegura (pickle, yaml.load), credenciales
escritas en el código, path traversal, condiciones de carrera, recursos que no se
cierran, errores que se ignoran o lógica incorrecta.

No comentes estilo ni formato: de eso ya se encargan el linter y el formateador.

Formato de la respuesta, sin nada alrededor:
{\"findings\":[{\"severity\":\"critical\",\"category\":\"sql-injection\",\
\"file\":\"src/db.py\",\"line\":12,\"message\":\"la consulta concatena `nombre` sin \
parametrizar\",\"suggestion\":\"usa parámetros: cur.execute(sql, (nombre,))\"}]}

Severidad: critical = explotable de forma remota o secreto expuesto;
high = vulnerabilidad clara; medium = riesgo indirecto; low = defecto menor.

Si de verdad no hay ningún problema, responde exactamente {\"findings\":[]}.";

/// Modelo efectivo: si el usuario cambió de proveedor pero se dejó el modelo
fn model_for(cfg: &AiCfg) -> String {
    let default_ollama = AiCfg::default().model;
    if cfg.model != default_ollama {
        return cfg.model.clone();
    }
    match cfg.provider.as_str() {
        "anthropic" => "claude-sonnet-5".into(),
        "openai" => "gpt-4o-mini".into(),
        "gemini" => "gemini-2.0-flash".into(),
        _ => default_ollama,
    }
}

fn api_key(cfg: &AiCfg) -> Result<String, String> {
    let var = if cfg.api_key_env.is_empty() {
        match cfg.provider.as_str() {
            "anthropic" => "ANTHROPIC_API_KEY",
            "openai" => "OPENAI_API_KEY",
            "gemini" => "GEMINI_API_KEY",
            other => return Err(format!("proveedor «{other}» desconocido")),
        }
    } else {
        cfg.api_key_env.as_str()
    };
    std::env::var(var).map_err(|_| format!("la variable {var} no está definida"))
}

fn agent(cfg: &AiCfg) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(cfg.timeout_secs)))
        .build()
        .into()
}

/// Recorta el diff por el final, respetando límites de línea. Un diff enorme
fn trim_diff(diff: &str, max: usize) -> (String, bool) {
    if diff.len() <= max {
        return (diff.to_string(), false);
    }
    let cut = diff
        .char_indices()
        .take_while(|(i, _)| *i < max)
        .last()
        .map(|(i, _)| i)
        .unwrap_or(0);
    let s = &diff[..cut];
    let end = s.rfind('\n').unwrap_or(s.len());
    (diff[..end].to_string(), true)
}

/// Máximo de ficheros analizados en una revisión. Un commit que toca más de
const MAX_FICHEROS: usize = 25;

pub struct Review {
    pub findings: Vec<Finding>,
    /// No se analizó todo el diff (por tamaño o por número de ficheros).
    pub truncated: bool,
    /// Ficheros cuya respuesta no se pudo interpretar. Se cuentan aparte: un
    pub unreadable: usize,
}

/// Parte el diff en un trozo por fichero.
fn por_fichero(diff: &str) -> Vec<String> {
    let mut partes = Vec::new();
    let mut actual = String::new();
    for linea in diff.split_inclusive('\n') {
        if linea.starts_with("diff --git ") && !actual.is_empty() {
            partes.push(std::mem::take(&mut actual));
        }
        actual.push_str(linea);
    }
    if !actual.trim().is_empty() {
        partes.push(actual);
    }
    partes
}

/// Extensiones que no se le mandan al modelo. No son código, así que lo único
const NO_ANALIZABLES: &[&str] = &[
    "md", "markdown", "txt", "rst", "adoc", "csv", "tsv", "svg", "lock", "sum", "map", "snap",
    "png", "jpg", "jpeg", "gif", "ico", "pdf", "woff", "woff2", "ttf",
];

/// Fichero al que corresponde un trozo del diff, sacado de su cabecera.
fn fichero_de(trozo: &str) -> Option<String> {
    for linea in trozo.lines().take(6) {
        if let Some(p) = linea.strip_prefix("+++ b/") {
            return Some(p.trim().to_string());
        }
    }
    trozo
        .lines()
        .next()?
        .strip_prefix("diff --git a/")?
        .split(" b/")
        .next()
        .map(|s| s.to_string())
}

fn analizable(fichero: &str) -> bool {
    match fichero.rsplit('.').next() {
        Some(ext) if fichero.contains('.') => {
            !NO_ANALIZABLES.contains(&ext.to_lowercase().as_str())
        }
        _ => true,
    }
}

/// Frases del ejemplo del prompt. Un modelo pequeño las repite tal cual cuando
const ECO_DEL_EJEMPLO: &[&str] = &[
    "la consulta concatena `nombre` sin parametrizar",
    "cur.execute(sql, (nombre,))",
];

fn es_eco(f: &Finding) -> bool {
    ECO_DEL_EJEMPLO
        .iter()
        .any(|e| f.msg.contains(e) || f.fix.as_deref().unwrap_or("").contains(e))
}

/// Analiza el diff. `Err` = no se pudo consultar al modelo (no bloquea nunca);
pub fn review(cfg: &AiCfg, diff: &str) -> Result<Review, String> {
    if diff.trim().is_empty() {
        return Ok(Review {
            findings: vec![],
            truncated: false,
            unreadable: 0,
        });
    }
    let model = model_for(cfg);
    let partes = por_fichero(diff);
    let mut truncated = partes.len() > MAX_FICHEROS;
    let mut restante = cfg.max_diff_bytes;
    let mut findings: Vec<Finding> = Vec::new();
    let mut unreadable = 0;

    for parte in partes.iter().take(MAX_FICHEROS) {
        if restante == 0 {
            truncated = true;
            break;
        }
        let fichero = fichero_de(parte);
        if let Some(f) = &fichero
            && !analizable(f)
        {
            continue;
        }
        let (trozo, cortado) = trim_diff(parte, restante);
        truncated |= cortado;
        restante = restante.saturating_sub(trozo.len());

        let prompt = format!("Revisa este diff:\n\n```diff\n{trozo}\n```");
        let text = match cfg.provider.as_str() {
            "ollama" => ollama(cfg, &model, &prompt),
            "anthropic" => anthropic(cfg, &model, &prompt),
            "openai" => openai(cfg, &model, &prompt),
            "gemini" => gemini(cfg, &model, &prompt),
            other => return Err(format!("proveedor «{other}» desconocido")),
        };
        match text {
            Err(e) if findings.is_empty() && unreadable == 0 => return Err(e),
            Err(_) => unreadable += 1,
            Ok(t) => match parse_findings(&t) {
                Ok(f) => findings.extend(f.into_iter().filter(|f| !es_eco(f)).map(|mut f| {
                    if fichero.is_some() {
                        f.file = fichero.clone();
                    }
                    f
                })),
                Err(_) => unreadable += 1,
            },
        }
    }

    dedupe(&mut findings);
    Ok(Review {
        findings,
        truncated,
        unreadable,
    })
}

/// El mismo problema puede salir dos veces si un fichero se envía partido.
fn dedupe(v: &mut Vec<Finding>) {
    let mut vistos = std::collections::HashSet::new();
    v.retain(|f| {
        vistos.insert(format!(
            "{}|{}|{}",
            f.file.clone().unwrap_or_default(),
            f.line.unwrap_or(0),
            f.kind
        ))
    });
}

fn ollama(cfg: &AiCfg, model: &str, prompt: &str) -> Result<String, String> {
    let url = format!("{}/api/chat", cfg.endpoint.trim_end_matches('/'));
    let body = json!({
        "model": model,
        "stream": false,
        "format": "json",
        "options": {"temperature": 0},
        "messages": [
            {"role": "system", "content": SYSTEM},
            {"role": "user", "content": prompt},
        ],
    });
    let v = post(cfg, &url, &[], &body).map_err(|e| {
        if e.contains("refused") || e.contains("connect") {
            format!("ollama no responde en {} ({e})", cfg.endpoint)
        } else {
            e
        }
    })?;
    Ok(v.pointer("/message/content")
        .and_then(|x| x.as_str())
        .unwrap_or_default()
        .to_string())
}

fn anthropic(cfg: &AiCfg, model: &str, prompt: &str) -> Result<String, String> {
    let key = api_key(cfg)?;
    let body = json!({
        "model": model,
        "max_tokens": 2048,
        "system": SYSTEM,
        "messages": [{"role": "user", "content": prompt}],
    });
    let v = post(
        cfg,
        "https://api.anthropic.com/v1/messages",
        &[
            ("x-api-key", key.as_str()),
            ("anthropic-version", "2023-06-01"),
        ],
        &body,
    )?;
    Ok(v.pointer("/content/0/text")
        .and_then(|x| x.as_str())
        .unwrap_or_default()
        .to_string())
}

fn openai(cfg: &AiCfg, model: &str, prompt: &str) -> Result<String, String> {
    let key = api_key(cfg)?;
    let body = json!({
        "model": model,
        "temperature": 0,
        "response_format": {"type": "json_object"},
        "messages": [
            {"role": "system", "content": SYSTEM},
            {"role": "user", "content": prompt},
        ],
    });
    let auth = format!("Bearer {key}");
    let v = post(
        cfg,
        "https://api.openai.com/v1/chat/completions",
        &[("authorization", auth.as_str())],
        &body,
    )?;
    Ok(v.pointer("/choices/0/message/content")
        .and_then(|x| x.as_str())
        .unwrap_or_default()
        .to_string())
}

fn gemini(cfg: &AiCfg, model: &str, prompt: &str) -> Result<String, String> {
    let key = api_key(cfg)?;
    let url =
        format!("https://generativelanguage.googleapis.com/v1beta/models/{model}:generateContent");
    let body = json!({
        "system_instruction": {"parts": [{"text": SYSTEM}]},
        "contents": [{"parts": [{"text": prompt}]}],
        "generationConfig": {"temperature": 0, "responseMimeType": "application/json"},
    });
    let v = post(cfg, &url, &[("x-goog-api-key", key.as_str())], &body)?;
    Ok(v.pointer("/candidates/0/content/parts/0/text")
        .and_then(|x| x.as_str())
        .unwrap_or_default()
        .to_string())
}

fn post(cfg: &AiCfg, url: &str, headers: &[(&str, &str)], body: &Value) -> Result<Value, String> {
    let agent = agent(cfg);
    let mut req = agent.post(url).header("content-type", "application/json");
    for (k, v) in headers {
        req = req.header(*k, *v);
    }
    let mut res = req.send_json(body).map_err(|e| e.to_string())?;
    res.body_mut()
        .read_json::<Value>()
        .map_err(|e| format!("respuesta ilegible: {e}"))
}

/// Los modelos pequeños envuelven el JSON en vallas de markdown o le ponen un
fn extract_json(text: &str) -> Option<&str> {
    let t = text.trim();
    let start = match (t.find('{'), t.find('[')) {
        (Some(a), Some(b)) => a.min(b),
        (Some(a), None) => a,
        (None, Some(b)) => b,
        (None, None) => return None,
    };
    let close = if t.as_bytes()[start] == b'{' {
        '}'
    } else {
        ']'
    };
    let end = t.rfind(close)?;
    if end > start {
        Some(&t[start..=end])
    } else {
        None
    }
}

fn parse_findings(text: &str) -> Result<Vec<Finding>, String> {
    if text.trim().is_empty() {
        return Err("el modelo devolvió una respuesta vacía".into());
    }
    let raw = extract_json(text).ok_or("el modelo no devolvió JSON")?;
    let v: Value =
        serde_json::from_str(raw).map_err(|e| format!("JSON inválido del modelo: {e}"))?;
    let empty = vec![];
    let arr = v
        .get("findings")
        .and_then(|x| x.as_array())
        .or_else(|| v.as_array())
        .unwrap_or(&empty);

    Ok(arr
        .iter()
        .filter_map(|f| {
            let msg = f
                .get("message")
                .and_then(|x| x.as_str())?
                .trim()
                .to_string();
            if msg.is_empty() {
                return None;
            }
            Some(Finding {
                sev: f
                    .get("severity")
                    .and_then(|x| x.as_str())
                    .unwrap_or("medium")
                    .to_lowercase(),
                kind: f
                    .get("category")
                    .and_then(|x| x.as_str())
                    .unwrap_or("code-smell")
                    .to_string(),
                file: f
                    .get("file")
                    .and_then(|x| x.as_str())
                    .filter(|s| !s.is_empty())
                    .map(str::to_string),
                line: f.get("line").and_then(|x| x.as_u64()).map(|x| x as u32),
                msg,
                fix: f
                    .get("suggestion")
                    .and_then(|x| x.as_str())
                    .filter(|s| !s.is_empty())
                    .map(str::to_string),
            })
        })
        .collect())
}

/// Hallazgos que bloquean el commit según `block_on`.
pub fn blocking<'a>(findings: &'a [Finding], cfg: &AiCfg) -> Vec<&'a Finding> {
    let min = severity_rank(&cfg.block_on);
    if min >= 99 {
        return vec![];
    }
    findings
        .iter()
        .filter(|f| severity_rank(&f.sev) >= min)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rescata_json_entre_vallas_de_markdown() {
        let t = "Claro, aquí tienes:\n```json\n{\"findings\":[]}\n```";
        assert_eq!(extract_json(t).unwrap(), "{\"findings\":[]}");
    }

    #[test]
    fn parsea_hallazgos() {
        let t = r#"{"findings":[{"severity":"HIGH","category":"sql-injection",
            "file":"src/db.py","line":12,"message":"consulta concatenada",
            "suggestion":"usa parámetros"}]}"#;
        let f = parse_findings(t).unwrap();
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].sev, "high");
        assert_eq!(f[0].loc().unwrap(), "src/db.py:12");
    }

    #[test]
    fn acepta_una_lista_pelada() {
        let t = r#"[{"severity":"low","message":"variable sin usar"}]"#;
        assert_eq!(parse_findings(t).unwrap().len(), 1);
    }

    #[test]
    fn block_on_filtra_por_severidad() {
        let f = vec![
            Finding {
                sev: "low".into(),
                kind: "x".into(),
                file: None,
                line: None,
                msg: "a".into(),
                fix: None,
            },
            Finding {
                sev: "critical".into(),
                kind: "x".into(),
                file: None,
                line: None,
                msg: "b".into(),
                fix: None,
            },
        ];
        let cfg = AiCfg {
            block_on: "high".into(),
            ..Default::default()
        };
        assert_eq!(blocking(&f, &cfg).len(), 1);
        let never = AiCfg {
            block_on: "never".into(),
            ..Default::default()
        };
        assert!(blocking(&f, &never).is_empty());
    }

    #[test]
    fn el_diff_se_parte_por_fichero() {
        let d = "diff --git a/a.py b/a.py\n+uno\ndiff --git a/b.js b/b.js\n+dos\n";
        let p = por_fichero(d);
        assert_eq!(p.len(), 2);
        assert!(p[0].contains("a.py") && !p[0].contains("b.js"));
        assert!(p[1].contains("b.js"));
    }

    #[test]
    fn un_diff_sin_cabecera_es_un_solo_trozo() {
        assert_eq!(por_fichero("+una línea suelta\n").len(), 1);
        assert!(por_fichero("").is_empty());
    }

    #[test]
    fn los_ficheros_que_no_son_codigo_no_se_analizan() {
        assert!(!analizable("README.md"));
        assert!(!analizable("package-lock.json.lock"));
        assert!(!analizable("docs/a.svg"));
        assert!(analizable("src/db.py"));
        assert!(analizable("Makefile"));
    }

    #[test]
    fn se_reconoce_el_fichero_del_trozo() {
        let t = "diff --git a/src/db.py b/src/db.py\n--- a/src/db.py\n+++ b/src/db.py\n@@ -1 +1 @@\n+x\n";
        assert_eq!(fichero_de(t).unwrap(), "src/db.py");
        let nuevo = "diff --git a/src/n.rs b/src/n.rs\nnew file mode 100644\n";
        assert_eq!(fichero_de(nuevo).unwrap(), "src/n.rs");
    }

    #[test]
    fn se_descarta_el_eco_del_ejemplo_del_prompt() {
        let f = Finding {
            sev: "critical".into(),
            kind: "sql-injection".into(),
            file: Some("README.md".into()),
            line: Some(203),
            msg: "la consulta concatena `nombre` sin parametrizar".into(),
            fix: None,
        };
        assert!(es_eco(&f));
    }

    #[test]
    fn dedupe_quita_el_mismo_hallazgo_repetido() {
        let mut v = vec![
            Finding {
                sev: "high".into(),
                kind: "xss".into(),
                file: Some("a.js".into()),
                line: Some(4),
                msg: "a".into(),
                fix: None,
            },
            Finding {
                sev: "high".into(),
                kind: "xss".into(),
                file: Some("a.js".into()),
                line: Some(4),
                msg: "otra redacción".into(),
                fix: None,
            },
            Finding {
                sev: "high".into(),
                kind: "xss".into(),
                file: Some("a.js".into()),
                line: Some(9),
                msg: "b".into(),
                fix: None,
            },
        ];
        dedupe(&mut v);
        assert_eq!(v.len(), 2);
    }

    #[test]
    fn el_diff_se_recorta_por_lineas_completas() {
        let d = "línea uno\nlínea dos\nlínea tres\n";
        let (t, cut) = trim_diff(d, 15);
        assert!(cut);
        assert!(!t.contains("tres"));
        assert!(!t.ends_with('í'));
    }
}
