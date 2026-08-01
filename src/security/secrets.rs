//! Escáner de secretos propio.

use super::Finding;
use regex::Regex;
use std::sync::OnceLock;

struct Rule {
    id: &'static str,
    desc: &'static str,
    pat: &'static str,
    sev: &'static str,
    /// Exigir entropía alta en el grupo capturado. Para reglas genéricas
    entropy_group: Option<usize>,
}

static RULES: &[Rule] = &[
    Rule {
        id: "aws-access-key",
        desc: "clave de acceso de AWS",
        pat: r"\b((?:A3T[A-Z0-9]|AKIA|ASIA|ABIA|ACCA)[A-Z0-9]{16})\b",
        sev: "critical",
        entropy_group: None,
    },
    Rule {
        id: "aws-secret-key",
        desc: "clave secreta de AWS",
        pat: r#"(?i)aws.{0,20}(?:secret|private).{0,20}['"]([0-9a-zA-Z/+]{40})['"]"#,
        sev: "critical",
        entropy_group: None,
    },
    Rule {
        id: "google-api-key",
        desc: "clave de API de Google",
        pat: r"\b(AIza[0-9A-Za-z\-_]{35})\b",
        sev: "critical",
        entropy_group: None,
    },
    Rule {
        id: "gcp-service-account",
        desc: "credencial de cuenta de servicio de GCP",
        pat: r#""type"\s*:\s*"service_account""#,
        sev: "critical",
        entropy_group: None,
    },
    Rule {
        id: "azure-secret",
        desc: "secreto de cliente de Azure",
        pat: r#"(?i)(?:azure|client)[_-]?secret['"]?\s*[:=]\s*['"]([0-9a-zA-Z~._\-]{30,})['"]"#,
        sev: "critical",
        entropy_group: Some(1),
    },
    Rule {
        id: "github-token",
        desc: "token de GitHub",
        pat: r"\b(gh[pousr]_[0-9A-Za-z]{36,})\b",
        sev: "critical",
        entropy_group: None,
    },
    Rule {
        id: "slack-token",
        desc: "token de Slack",
        pat: r"\b(xox[baprs]-[0-9a-zA-Z\-]{10,})\b",
        sev: "high",
        entropy_group: None,
    },
    Rule {
        id: "stripe-key",
        desc: "clave secreta de Stripe en producción",
        pat: r"\b(sk_live_[0-9a-zA-Z]{16,})\b",
        sev: "critical",
        entropy_group: None,
    },
    Rule {
        id: "npm-token",
        desc: "token de npm",
        pat: r"\b(npm_[A-Za-z0-9]{36})\b",
        sev: "high",
        entropy_group: None,
    },
    Rule {
        id: "private-key",
        desc: "clave privada",
        pat: r"-----BEGIN (?:RSA |EC |DSA |OPENSSH |PGP )?PRIVATE KEY",
        sev: "critical",
        entropy_group: None,
    },
    Rule {
        id: "jwt",
        desc: "JSON Web Token",
        pat: r"\b(eyJ[A-Za-z0-9_\-]{10,}\.eyJ[A-Za-z0-9_\-]{10,}\.[A-Za-z0-9_\-]{10,})\b",
        sev: "high",
        entropy_group: None,
    },
    Rule {
        id: "connection-string",
        desc: "cadena de conexión con contraseña",
        pat: r"(?i)\b(?:postgres|postgresql|mysql|mongodb(?:\+srv)?|redis|amqp)://[^:@\s/]+:([^@\s]{6,})@",
        sev: "high",
        entropy_group: Some(1),
    },
    Rule {
        id: "generic-secret",
        desc: "credencial escrita en el código",
        pat: r#"(?i)(?:^|[^a-z0-9])(?:[a-z0-9]+[_-])*(?:password|passwd|pwd|pass|secret|token|api[_-]?key|access[_-]?key|credentials?)\s*[:=]\s*['"]([^'"\s]{8,})['"]"#,
        sev: "high",
        entropy_group: Some(1),
    },
];

/// Valores que aparecen constantemente en ejemplos y tests. Marcarlos sería
const PLACEHOLDERS: &[&str] = &[
    "changeme",
    "change_me",
    "your_",
    "yours",
    "example",
    "ejemplo",
    "dummy",
    "placeholder",
    "xxxxx",
    "<your",
    "todo",
    "fake",
    "sample",
    "redacted",
    "password",
    "secret",
    "123456",
    "s3cret",
    "hunter2",
    "test",
];

fn compiled() -> &'static Vec<(usize, Regex)> {
    static C: OnceLock<Vec<(usize, Regex)>> = OnceLock::new();
    C.get_or_init(|| {
        RULES
            .iter()
            .enumerate()
            .map(|(i, r)| (i, Regex::new(r.pat).expect("regla de secreto inválida")))
            .collect()
    })
}

/// Entropía de Shannon en bits por carácter. Una clave real ronda 4; una
pub fn entropy(s: &str) -> f64 {
    if s.is_empty() {
        return 0.0;
    }
    let mut counts = std::collections::HashMap::new();
    for c in s.chars() {
        *counts.entry(c).or_insert(0usize) += 1;
    }
    let len = s.chars().count() as f64;
    -counts
        .values()
        .map(|&n| {
            let p = n as f64 / len;
            p * p.log2()
        })
        .sum::<f64>()
}

fn looks_like_placeholder(v: &str) -> bool {
    let low = v.to_lowercase();
    if low.contains("${") || low.contains("{{") || low.starts_with("process.env") {
        return true;
    }
    PLACEHOLDERS.iter().any(|p| low.contains(p))
}

/// Un secreto dentro de un fichero de ejemplo no es un secreto.
fn is_example_file(path: &str) -> bool {
    let p = path.to_lowercase();
    p.contains(".example")
        || p.contains(".sample")
        || p.contains(".template")
        || p.contains("/fixtures/")
        || p.contains("/testdata/")
        || p.ends_with(".md")
        || p.ends_with(".lock")
}

/// Recorre un diff unificado quedándose con las líneas añadidas y su fichero.
pub fn added_lines(diff: &str) -> Vec<(String, u32, String)> {
    static HUNK: OnceLock<Regex> = OnceLock::new();
    let hunk = HUNK.get_or_init(|| Regex::new(r"^@@ -\d+(?:,\d+)? \+(\d+)").unwrap());

    let mut out = Vec::new();
    let mut file = String::new();
    let mut lineno = 0u32;
    for line in diff.lines() {
        if let Some(p) = line.strip_prefix("+++ b/") {
            file = p.to_string();
            continue;
        }
        if line.starts_with("--- ") || line.starts_with("diff --git ") {
            continue;
        }
        if let Some(c) = hunk.captures(line) {
            lineno = c[1].parse().unwrap_or(1);
            continue;
        }
        if let Some(content) = line.strip_prefix('+') {
            if !file.is_empty() {
                out.push((file.clone(), lineno, content.to_string()));
            }
            lineno += 1;
        } else if !line.starts_with('-') && !line.starts_with('\\') {
            lineno += 1;
        }
    }
    out
}

pub fn scan_diff(diff: &str, allowlist: &[String]) -> Vec<Finding> {
    let mut out = Vec::new();
    for (file, line, content) in added_lines(diff) {
        if content.contains("stopbro:allow-secret") {
            continue;
        }
        if is_example_file(&file) {
            continue;
        }
        if allowlist
            .iter()
            .any(|a| file.starts_with(a.trim_end_matches("/*")) || content.contains(a.as_str()))
        {
            continue;
        }
        for (i, re) in compiled() {
            let rule = &RULES[*i];
            let Some(c) = re.captures(&content) else {
                continue;
            };
            if let Some(g) = rule.entropy_group {
                let val = c.get(g).map(|m| m.as_str()).unwrap_or("");
                if looks_like_placeholder(val) || entropy(val) < 3.0 {
                    continue;
                }
            }
            out.push(Finding {
                tool: "secrets".into(),
                sev: rule.sev.into(),
                file: Some(file.clone()),
                line: Some(line),
                rule: rule.id.into(),
                msg: rule.desc.into(),
            });
            break; // una línea, un hallazgo: no interesa repetir la misma línea
        }
    }
    out
}

/// Ficheros que nunca deberían estar en el índice.
pub fn scan_paths(files: &[std::path::PathBuf]) -> Vec<Finding> {
    let mut out = Vec::new();
    for f in files {
        let p = f.to_string_lossy().to_string();
        let name = f
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let flagged = if is_example_file(&p) {
            None
        } else if name == ".env" || name.starts_with(".env.") {
            Some(("dotenv", "fichero de entorno con credenciales", "high"))
        } else if name.starts_with("id_rsa")
            || name.starts_with("id_ed25519")
            || name.starts_with("id_ecdsa")
        {
            Some(("ssh-key", "clave SSH privada", "critical"))
        } else if p.ends_with(".pem")
            || p.ends_with(".p12")
            || p.ends_with(".pfx")
            || p.ends_with(".keystore")
        {
            Some((
                "key-file",
                "fichero de claves o certificado privado",
                "critical",
            ))
        } else {
            None
        };
        if let Some((rule, msg, sev)) = flagged {
            out.push(Finding {
                tool: "secrets".into(),
                sev: sev.into(),
                file: Some(p),
                line: None,
                rule: rule.into(),
                msg: msg.into(),
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn diff(file: &str, added: &str) -> String {
        format!(
            "diff --git a/{file} b/{file}\n--- a/{file}\n+++ b/{file}\n@@ -1,0 +1,1 @@\n+{added}\n"
        )
    }

    #[test]
    fn detecta_una_clave_de_aws() {
        let f = scan_diff(
            &diff("src/a.ts", "const k = \"AKIAIOSFODNN7EXAMPLE\";"), // stopbro:allow-secret
            &[],
        );
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].rule, "aws-access-key");
        assert_eq!(f[0].line, Some(1));
    }

    #[test]
    fn detecta_una_credencial_con_prefijo() {
        let f = scan_diff(
            &diff("src/db.py", "DB_PASS = \"Zx9dK2mQpL7vRt4wYbN8\""),
            &[],
        );
        assert_eq!(f.len(), 1, "DB_PASS debería contar como credencial");
        assert_eq!(f[0].rule, "generic-secret");
    }

    #[test]
    fn no_confunde_una_palabra_que_acaba_en_pass() {
        let f = scan_diff(
            &diff("src/a.js", "const bypass = \"Zx9dK2mQpL7vRt4wYbN8\";"),
            &[],
        );
        assert!(f.is_empty());
    }

    #[test]
    fn ignora_un_placeholder() {
        let f = scan_diff(&diff("src/a.ts", "const password = \"changeme123\";"), &[]);
        assert!(f.is_empty());
    }

    #[test]
    fn ignora_variables_de_entorno() {
        let f = scan_diff(&diff("src/a.ts", "const token = \"${GITHUB_TOKEN}\";"), &[]);
        assert!(f.is_empty());
    }

    #[test]
    fn respeta_la_escotilla_en_linea() {
        let d = diff(
            "src/a.ts",
            "const k = \"AKIAIOSFODNN7EXAMPLE\"; // stopbro:allow-secret",
        );
        assert!(scan_diff(&d, &[]).is_empty());
    }

    #[test]
    fn no_mira_los_ficheros_de_ejemplo() {
        let f = scan_diff(&diff(".env.example", "AWS_KEY=AKIAIOSFODNN7EXAMPLE"), &[]); // stopbro:allow-secret
        assert!(f.is_empty());
    }

    #[test]
    fn marca_un_env_en_el_indice() {
        let f = scan_paths(&[std::path::PathBuf::from(".env")]);
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].rule, "dotenv");
    }

    #[test]
    fn la_entropia_separa_claves_de_palabras() {
        assert!(entropy("p4ssw0rd") < 3.5);
        assert!(entropy("Zx9dK2mQpL7vRt4wYbN8") > 3.5);
    }

    #[test]
    fn cuenta_bien_las_lineas_del_diff() {
        let d = "diff --git a/a.py b/a.py\n--- a/a.py\n+++ b/a.py\n@@ -10,3 +10,4 @@\n ctx\n ctx\n+nuevo\n";
        let got = added_lines(d);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].1, 12);
    }
}
