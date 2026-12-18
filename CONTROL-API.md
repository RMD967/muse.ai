# API de control local

Muse Hub abre un servidor HTTP **solo en `127.0.0.1`** para que un script o un asistente en la misma Mac pueda leer y manejar las pestañas `muse.ai` que ya están en la cuadrícula.

No cambia el identificador de la app (`com.musehub.app`) ni el `profile_identifier` de cada slot. Cerrar una pestaña desde la API **no borra** cookies ni sesión: al volver a abrir ese slot, la cuenta sigue iniciada. No hay un endpoint para limpiar datos; eso sigue siendo el botón **Limpiar** de la barra.

## Cómo se devuelve el JavaScript

`Webview::eval` de Tauri no devuelve el valor a Rust, y un `fetch('http://127.0.0.1:...')` desde la página puede chocar con el `connect-src` de `muse.ai`.

La API usa `Webview::eval_with_callback`. En macOS eso llama a `WKWebView.evaluateJavaScript:completionHandler:`: el resultado vuelve por el callback nativo, serializado a JSON. No hay petición de red, así que `connect-src` no interviene. El script va en el texto que evalúa el webview, no en `eval()` ni `new Function()`, así que un `script-src` sin `'unsafe-eval'` tampoco lo bloquea. WebKit en macOS 14 espera una promesa si el script devuelve una.

Las pestañas `tab-N` **no** están en las capabilities de Tauri. La página no puede invocar comandos de la app. El puente no les inyecta IPC.

## Arranque y token

Al abrir Muse Hub se enlaza `127.0.0.1:17321` si el puerto está libre, y si no, un puerto efímero en la misma interfaz. Nunca escucha en `0.0.0.0`.

Escribe (o actualiza) `~/.muse-hub/control.json`:

```json
{
  "host": "127.0.0.1",
  "port": 17321,
  "token": "…64 hex…",
  "pid": 12345
}
```

El directorio queda en `0700` y el archivo en `0600`. El token se reutiliza entre arranques; el puerto se reescribe cada vez. Para rotarlo, cierra la app, borra el archivo y ábrela de nuevo. La terminal muestra el puerto y la ruta, no el token.

Todas las rutas piden `Authorization: Bearer <token>` menos `GET /health`. Un `Host` que no sea `127.0.0.1` o `localhost` (con el puerto real) se rechaza, y también cualquier petición con cabecera `Origin`, para que una página web no pueda usarla.

Quien pueda leer ese archivo puede escribir en tus pestañas. No lo copies a un chat ni lo expongas con un túnel.

## CLI

```bash
chmod +x scripts/muse-hub-ctl   # una vez, si hace falta
scripts/muse-hub-ctl health
scripts/muse-hub-ctl tabs
scripts/muse-hub-ctl open --count 1
scripts/muse-hub-ctl open --slot 3
scripts/muse-hub-ctl state 3
scripts/muse-hub-ctl states
scripts/muse-hub-ctl click 3 --text "Déjalo así por ahora"
scripts/muse-hub-ctl click 3 --index 0
scripts/muse-hub-ctl send 3 "Sigue con el siguiente."
scripts/muse-hub-ctl eval 3 'document.title'
scripts/muse-hub-ctl refresh 3
scripts/muse-hub-ctl close 3
```

`open` sin `--url` abre `https://muse.ai`. `--slot` abre ese número si está libre y recupera la sesión guardada; sin `--slot` usa los huecos más bajos, igual que **Abrir pestaña**. La barra se entera por el sondeo de `get_layout` (alrededor de 1,5 s).

Otra ruta de config: `MUSE_HUB_CONTROL=/ruta/control.json`.

El script es el camino corto. El equivalente, leyendo el mismo archivo:

```bash
python3 - << 'PY'
import json, os, urllib.request
from pathlib import Path
cfg = json.loads(Path.home().joinpath(".muse-hub/control.json").read_text())
req = urllib.request.Request(
    f"http://127.0.0.1:{cfg['port']}/tabs",
    headers={"Authorization": f"Bearer {cfg['token']}"},
)
print(urllib.request.urlopen(req).read().decode())
PY
```

## Rutas

Los errores son JSON: `{"ok":false,"error":"…"}`.

| Método y ruta | Cuerpo | Qué hace |
| --- | --- | --- |
| `GET /health` | — | `{"ok":true,"service":"muse-hub-control"}`. Sin token. |
| `GET /tabs` | — | Slots abiertos: `slot`, `label`, `name`, `group_id`, `group_name`, `in_view`, `url`, `zoom`, `focused`. También `groups` y `active_group`. |
| `GET /groups` | — | Grupos y el grupo en pantalla (`null` = todas). |
| `POST /groups` | `{"name":"Grupo A"}` | Crea un grupo. No abre ni cierra pestañas. |
| `POST /groups/split` | `{"count":2}` | Reparte las pestañas **abiertas** en 2–8 grupos. Las demás siguen vivas. |
| `POST /groups/active` | `{"group_id":null}` | `null` muestra todas. `"__ungrouped__"` las que no tienen grupo. Un id muestra solo ese grupo y **oculta** el resto (no lo cierra). |
| `POST /groups/:id` | `{"name":"…"}` | Renombra. |
| `DELETE /groups/:id` | — | Quita el grupo. Las pestañas siguen abiertas. |
| `POST /tabs/:slot/group` | `{"group_id":"g1"}` | Mueve el slot. `null` lo deja sin grupo. |
| `POST /tabs/:slot/rename` | `{"name":"Esmy"}` | Nombre visible. `null` vuelve a «Pestaña N». |
| `POST /tabs` | `{"url":"https://muse.ai","count":1,"slot":3}` | Abre pestañas. `url` y `slot` son opcionales. `count` por defecto 1. |
| `POST /tabs/:slot/refresh` | — | Recarga. No toca cookies. |
| `POST /tabs/:slot/close` o `DELETE /tabs/:slot` | — | Cierra y reacomoda la cuadrícula. La sesión del slot se queda. |
| `GET /tabs/:slot/state` | — | Estado leído del DOM. |
| `GET /tabs/states` | — | Lo mismo para cada pestaña abierta. Si una falla, las demás siguen; esa trae `ok: false`. |
| `POST /tabs/:slot/eval` | `{"script":"document.title"}` | Expresión JavaScript. El resultado va en `value`. |
| `POST /tabs/:slot/send` | `{"text":"…"}` | Escribe en el compositor (textarea, input o contenteditable, al estilo de React) y envía. |
| `POST /tabs/:slot/click` | `{"text":"…"}` o `{"index":0}` | Pulsa un botón visible. El índice es el de `actions` en el último `state`. |

`GET /tabs/:slot/state` responde así:

```json
{
  "ok": true,
  "slot": 1,
  "label": "tab-1",
  "url": "https://muse.ai/...",
  "zoom": 1.0,
  "focused": false,
  "account": "esmy.site@gmail.com",
  "header": "esmy.site@gmail.com Idle",
  "status": "idle",
  "status_text": "Idle",
  "messages": [{ "text": "…", "role": "assistant" }],
  "actions": [{ "index": 0, "text": "Déjalo así por ahora" }],
  "input_ready": false,
  "composer": null
}
```

`status` es `idle`, `busy` o `unknown`. `input_ready` es true cuando hay un campo de mensaje visible y usable. Si la UI solo muestra **+ Message**, `input_ready` puede ser false y ese botón aparece en `actions`; `send` lo pulsa y espera el campo (unos 2 s) antes de escribir.

El lector de DOM busca el correo del encabezado, la pastilla Idle/busy, burbujas de mensaje y botones (también tarjetas con `cursor: pointer`). Si `muse.ai` cambia el markup, `eval` sigue sirviendo sin recompilar la app. Para varias líneas:

```bash
scripts/muse-hub-ctl eval 1 '(() => { const el = document.querySelector("textarea"); return el && el.placeholder; })()'
```

`/eval` espera una **expresión**. `document.title` vale. Un bloque `const x = 1` no: envuélvelo en `(() => { ...; return valor })()`.

Cada lectura espera como máximo 12 s el callback del webview.

## Probarlo en tu Mac

1. `npm install` y `npm run tauri dev` en la carpeta del proyecto (macOS 14 o más nuevo).
2. Abre las pestañas de `muse.ai` como siempre (**Abrir pestaña**, +5, +10, +20). Las cuentas que ya estaban en cada slot siguen iniciadas.
3. En otra terminal: `scripts/muse-hub-ctl tabs` y `scripts/muse-hub-ctl state 1`.
4. `scripts/muse-hub-ctl click 1 --text "Déjalo así por ahora"` o el texto exacto que veas en `actions`.
5. `scripts/muse-hub-ctl send 1 "una instrucción corta"`.
6. Cierra la pestaña con `scripts/muse-hub-ctl close 1`, ábrela otra vez con `scripts/muse-hub-ctl open --slot 1` y comprueba que la sesión sigue.
7. `lsof -nP -iTCP:17321 -sTCP:LISTEN` debe mostrar `127.0.0.1`, no `*`.
8. `stat -f '%Lp' ~/.muse-hub/control.json` debe ser `600`.

La barra puede tardar hasta un segundo y medio en pintar un alta o una baja hecha por la API: el frontend sigue sondeando `get_layout`.
