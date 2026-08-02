# stopbro

**Un guardián entre tú y un mal commit.**

[![CI](https://github.com/dalsori/stopbro/actions/workflows/ci.yml/badge.svg)](https://github.com/dalsori/stopbro/actions/workflows/ci.yml)

```bash
stopbro init        # una vez por proyecto
git commit          # a partir de aquí, todo pasa por stopbro
```

Formatea, lintea, compila, testea, busca secretos, audita dependencias y —si
quieres— revisa el diff con un modelo de IA. Todo antes de que el commit
exista.

---

## Qué comprueba

```
stopbro · commit
  Mensaje
    ✔ Conventional Commit  feat(auth) · «login con Google»
  TypeScript / JavaScript (3 fichero(s))
    ✔ Formato
    ✔ Lint  4 corregido(s) automáticamente
    ✔ Compilación
    ✔ Tests
  Seguridad
    ✔ Secretos  0 hallazgos
    ✔ gitleaks  0 hallazgos
    ✔ semgrep (SAST)  0 hallazgos
    ✔ Dependencias · TypeScript / JavaScript

  ✔ Todo en orden
  Tiempo: 4,3 s
```

Cuando algo falla, dice qué y dónde:

```
    5 problema(s) de lint; intentando corregir…
    ✖ Lint  se corrigieron 4, queda(n) 1
      src/login.js:5:9 'noUsada' is assigned a value but never used. [no-unused-vars]

  ✖ Bloqueado
```

Y el mensaje se valida igual de en serio:

```
    ✖ Conventional Commit inválido
      «login arreglado» no sigue el formato de Conventional Commits
      Debe ser:
        tipo(ámbito): descripción

      Por ejemplo:
        feat(auth): iniciar sesión con Google
```

---

## Instalación

```bash
cargo install --git https://github.com/dalsori/stopbro --locked
cd tu-proyecto
stopbro init
```

También puedes bajar el binario de la
[última versión](https://github.com/dalsori/stopbro/releases/latest).

Guía completa: **[docs/INSTALACION.md](docs/INSTALACION.md)**.

---

## Comandos

| | |
|---|---|
| `stopbro init` | instala los hooks y crea la configuración |
| `stopbro commit -m "…"` | comprueba y commitea |
| `stopbro push` | comprueba y empuja |
| `stopbro doctor` | qué herramientas faltan (`--install` las instala) |
| `stopbro security` | solo el análisis de seguridad (`--json`) |
| `stopbro ai` | solo la revisión con IA (`--json`) |
| `stopbro plugins` | lenguajes detectados en este proyecto |
| `stopbro config show` | configuración efectiva |
| `stopbro update` | actualiza stopbro |

Todos aceptan `-v` para ver la salida completa de las herramientas y
`--skip lint,test` para saltarse pasos.

Detalle de cada uno: **[docs/USO.md](docs/USO.md)**.

---

## Lenguajes

| Lenguaje | Formato | Lint | Compilación | Tests | Auditoría |
|---|---|---|---|---|---|
| TypeScript / JS | prettier | eslint | tsc | vitest · jest | npm · pnpm · yarn · bun |
| React | prettier | eslint | tsc | vitest · jest | npm · pnpm · yarn · bun |
| Vue | prettier | eslint | vue-tsc | vitest | npm · pnpm · yarn · bun |
| Python | ruff · black | ruff · flake8 · mypy | py_compile | pytest | pip-audit |
| Rust | cargo fmt | clippy | cargo check | cargo test | cargo audit |
| Go | gofmt | golangci-lint · go vet | go build | go test | govulncheck |
| PHP | pint · php-cs-fixer | phpstan | php -l | pest · phpunit | composer audit |
| Java | — | — | gradle · maven | gradle · maven | — |
| Kotlin | ktlint | ktlint | gradle | gradle | — |
| C# | dotnet format | — | dotnet build | dotnet test | — |

**stopbro no ejecuta nada que el proyecto no haya pedido.** Cada herramienta se
activa solo si existe su configuración (`eslint.config.js`, `.prettierrc`,
`pyproject.toml`, `.golangci.yml`…). Un repositorio que no usa prettier no se
encuentra un diff de 4 000 líneas al hacer el primer commit.

Las herramientas se buscan primero donde el proyecto las tiene
(`node_modules/.bin`, `.venv/bin`, `vendor/bin`), después en el `PATH` y, en
JavaScript, por último a través del gestor del proyecto (`pnpm exec`…).

---

## Corrección automática

1. Se pasan los formateadores sobre los ficheros del índice.
2. Se lintea. Si sale limpio, listo.
3. Si no, se ejecuta el corrector del linter y se vuelve a lintear.
4. Se informa de cuántos se arreglaron y **cuáles quedan**.

Lo corregido vuelve al índice solo. Con una excepción: si un fichero tiene
cambios sin indexar, stopbro no lo toca, porque el `git add` posterior
arrastraría al commit trabajo que dejaste fuera.

---

## Seguridad

Cuatro capas, todas opcionales salvo la primera:

- **Secretos** — escáner propio, sin instalar nada. Solo mira las líneas
  *añadidas* del índice. Claves de AWS, Google, Azure, GitHub, Slack, Stripe,
  npm, JWT, claves privadas, cadenas de conexión y credenciales genéricas
  filtradas por entropía. También rechaza `.env`, `id_rsa` y `.pem`.
- **gitleaks** — segunda opinión sobre el índice.
- **semgrep** — inyección SQL y de comandos, XSS, SSRF, path traversal,
  `eval`, deserialización insegura…
- **Dependencias** — el `audit` del gestor que uses (npm, pnpm, yarn, bun),
  `cargo audit`, `pip-audit`, `composer audit`, `govulncheck`,
  `osv-scanner`, y `trivy` en el pre-push.

`fail_on` decide a partir de qué severidad se bloquea. Una herramienta que no
está instalada se informa como omitida, nunca como fallo. Y un fallo nunca se
cuenta como «0 hallazgos».

¿Un falso positivo? `// stopbro:allow-secret` al final de la línea.

---

## Análisis con IA

```toml
ai = true

[ai_cfg]
provider = "ollama"          # ollama | anthropic | openai | gemini
model = "qwen2.5-coder:1.5b"
block_on = "never"
```

Se le manda **solo el diff, fichero a fichero**: ni el árbol del proyecto, ni
ficheros completos, ni el historial. Con `ollama` nada sale de tu máquina; con
un proveedor en la nube, la clave se lee de una variable de entorno y nunca se
escribe en la configuración.

| Modelo | Tamaño | Tiempo |
|---|---|---|
| `qwen2.5-coder:1.5b` | 986 MB | ~4 s |
| `qwen2.5-coder:7b` | 4,7 GB | ~20 s |

Con modelos por debajo de 7 B usa `block_on = "never"`: encuentran cosas
reales, pero también inventan. Es una segunda mirada, no una puerta; para eso
están las otras capas, que son deterministas.

---

## Configuración

`.stopbro.toml` en la raíz. Todo tiene valor por defecto.

```toml
auto_fix = true
tests = true
security = true
ai = false
block_commit = true       # false = solo avisa
allow_warnings = false
exclude = ["**/vendor/**", "**/node_modules/**"]

[commit]
conventional = true
max_subject = 72

[push]
tests = true
security = true
# protected = ["main"]

[security_scan]
fail_on = "high"

[hooks]
pre_commit = true
commit_msg = true
pre_push = true
```

Para sustituir el comando de una fase:

```toml
[lang.typescript]
test = "vitest related --run --passWithNoTests"
build = ""      # "" desactiva la fase
```

---

## Escotillas de escape

| Situación | Cómo |
|---|---|
| Un commit puntual sin comprobaciones | `STOPBRO_SKIP=1 git commit …` |
| Saltarse un paso | `stopbro commit --skip test,ai -m "…"` |
| Un secreto que es un ejemplo | `// stopbro:allow-secret` en la línea |
| Adoptarlo sin bloquear a nadie | `block_commit = false` |
| Quitarlo del todo | `stopbro init --uninstall` |

Un merge en curso nunca se bloquea.

---

## Rendimiento

En el pre-commit solo corre lo rápido: los linters ven únicamente los ficheros
del índice y los tests solo los relacionados. La suite completa, la cobertura y
los benchmarks van al pre-push, una vez por rama.

---

## Documentación

- [Instalación](docs/INSTALACION.md)
- [Uso](docs/USO.md)
- [Cambios](CHANGELOG.md)

---

## Licencia

[PolyForm Noncommercial 1.0.0](LICENSE): libre para todo uso que no sea
comercial.
