# Uso

El uso normal de stopbro es no usarlo: se instala una vez con `stopbro init` y
a partir de ahí trabajas con `git commit` y `git push` de siempre. Los comandos
de abajo son para cuando quieres mirar algo en concreto.

---

## Comandos

### `stopbro init`

```bash
stopbro init                # instalar
stopbro init --force        # regenerar .stopbro.toml
stopbro init --no-hooks     # solo la configuración
stopbro init --uninstall    # quitar los hooks
```

### `stopbro commit`

```bash
stopbro commit -m "fix(api): refrescar el token"
stopbro commit -a -m "…"              # añade lo modificado
stopbro commit --amend
stopbro commit --dry-run -m "…"       # comprueba y no commitea
stopbro commit --skip test,ai -m "…"
```

Pasos válidos en `--skip`: `commit-msg`, `format`, `lint`, `build`, `test`,
`security`, `ai`.

### `stopbro push`

```bash
stopbro push                    # comprueba y empuja
stopbro push --dry-run          # solo comprueba
stopbro push origin mi-rama     # lo que sobra va a `git push`
```

### `stopbro doctor`

Qué herramientas hay y cuáles faltan, con el comando de instalación de cada
una. `--install` las instala preguntando antes; `--yes` no pregunta.

### `stopbro security`

```bash
stopbro security          # el índice
stopbro security --full   # todo el árbol versionado
stopbro security --json
```

Sale con código 1 si hay algún hallazgo por encima de `fail_on`.

### `stopbro ai`

```bash
stopbro ai                        # el índice
stopbro ai --range main..HEAD
stopbro ai --json
```

### `stopbro plugins`

Lenguajes reconocidos en este proyecto y la versión de cada herramienta.
`--all` incluye los que no aparecen aquí.

### `stopbro config`

```bash
stopbro config show       # configuración efectiva
stopbro config path
stopbro config check
stopbro config set ai true
stopbro config set commit.max_subject 100
```

`config set` reescribe el TOML y pierde los comentarios; para cambios que
quieras documentar, edita el fichero a mano.

### `stopbro update`

Reinstala desde el repositorio. `--check` solo mira si hay versión nueva.

---

## Opciones globales

| Opción | Para qué |
|---|---|
| `-v`, `--verbose` | salida completa de las herramientas |
| `--no-color` | sin códigos de color |
| `--config RUTA` | usar otro fichero de configuración |

---

## Cuando necesitas saltártelo

| Situación | Cómo |
|---|---|
| Un commit puntual sin comprobaciones | `STOPBRO_SKIP=1 git commit …` |
| Saltarse un paso | `stopbro commit --skip test,ai -m "…"` |
| Un secreto que es un ejemplo | `// stopbro:allow-secret` en la línea |
| Adoptarlo sin bloquear a nadie | `block_commit = false` |
| Quitarlo del todo | `stopbro init --uninstall` |

Un merge en curso nunca se bloquea.

---

## Adoptarlo en un equipo

Un repositorio con años encima va a tener cientos de avisos el primer día.
Encenderlo todo de golpe hace que alguien acabe usando `--no-verify` siempre.
El orden que funciona:

1. Solo el mensaje y los secretos: `tests = false`, `ai = false`,
   `semgrep = false`.
2. Formato y lint con `block_commit = false`: se ve el ruido sin frenar a
   nadie.
3. `block_commit = true` cuando el ruido esté a cero.
4. Después, tests, semgrep y, si quieres, la IA como aviso.

---

## Configuración

El fichero que genera `stopbro init` viene comentado con todas las opciones.
Un resumen está en el [README](../README.md#configuración).

Para sustituir el comando de una fase:

```toml
[lang.typescript]
test = "vitest related --run --passWithNoTests"
build = ""      # "" desactiva la fase
```
