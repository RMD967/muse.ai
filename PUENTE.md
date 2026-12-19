# Muse Hub — Puente Muse → Hub sin Terminal (v0.7.2)

Muse corre en un sandbox: **no** puede hacer `curl` al `127.0.0.1` de la Mac
(la API local de `CONTROL_API.md` solo sirve desde la propia Mac) y la Terminal
de la Mac está bloqueada para su control. Lo que sí puede Muse es escribir y
leer archivos de la Mac con las herramientas de dispositivo. Este puente usa
eso: una **cola local de comandos aprobada por Damian**.

## Flujo

1. Damian activa **Herramientas → Puente Muse → Hub → Activar cola aprobada**
   (apagada por defecto; se guarda en `state.json`).
2. Muse escribe un JSON en `~/Documents/MuseHubQueue/inbox/<id>.json`
   (la app crea `inbox/`, `results/` y `done/` al arrancar).
3. El toolkit avisa (“Comando Muse esperando aprobación…”, botón
   **Herramientas (n)**) y en Herramientas se ve el resumen completo.
4. **Nada se ejecuta solo.** Solo corre si Damian da **Aprobar y ejecutar**;
   **Rechazar** lo descarta. Ambos dejan resultado.
5. El resultado queda en `~/Documents/MuseHubQueue/results/<id>.json`
   (`status`: `approved_executed` | `approved_failed` | `rejected`,
   `finished_at`, `detail`) y el comando pasa a `done/<id>.json`.
   Muse lee el resultado con las herramientas de dispositivo.
6. Si hay `done/<id>.json` sin resultado, la app murió a mitad: el resultado
   es **desconocido**; Muse no debe reenviar ese id ni asumir que corrió.

## Formato del comando

```json
{
  "id": "cmd-20261219-zoom-001",
  "action": "zoom_all",
  "window": "main",
  "reason": "Damian pidió alejar todos",
  "created_at": 1766150000,
  "delta": -0.1
}
```

- `id`: 8–64 chars `[A-Za-z0-9_-]`, **igual al nombre del archivo**
  (`inbox/<id>.json`). Idempotente: un id con resultado nunca se re-ejecuta.
- `created_at`: epoch en segundos; **expira a los 15 minutos** y no puede
  venir del futuro. Archivo máximo 16 KiB, sin symlinks, sin campos extra.
- `window`: `main` (default), `grupo-N` o `solo-N`. `reason`: máx. 200 chars,
  se muestra a Damian antes de aprobar.

## Acciones permitidas (allowlist cerrada)

| action | campos | qué hace |
|---|---|---|
| `status` | — | Devuelve ventanas/contenedores (slot, nombre, cuenta, URL, zoom, grupo) en `detail`. Sin cookies ni contraseñas. |
| `focus` | `slot`, `focused` (default true) | Enfoca/desenfoca un contenedor. |
| `navigate` | `slot`, `url` **https** | Navega ese contenedor. |
| `scroll_tab` | `slot`, `delta_y` (±10000) | Scroll de la página de ese contenedor. |
| `scroll_grid` | `scroll_y` | Scroll de la cuadrícula de la ventana. |
| `zoom_all` | `delta` (±0.5) **o** `zoom` (0.5–2) | Zoom general: paso a todos o valor fijo (reset `zoom: 1`). |
| `broadcast` | `message` (máx. 4000), `slots[]`, `group_id` o nada/`target:"all"`, `delay_secs` 1–60 (default 5) | Mismo envío gota a gota de la UI; el mensaje completo se ve al aprobar. El resultado confirma el **inicio**, no la entrega por pestaña, e incluye `total` y `targets`. |

Destino broadcast (v0.7.8, sin fallas de ventana): el grupo se busca
en **todas** las ventanas (puede vivir en `grupo-N` aunque el comando
diga `window:"main"`); sin slots ni grupo — o con `target:"all"` —
va a **todos** los contenedores de todas las ventanas sin duplicar la
misma cuenta entre ventanas. Alias aceptados: `target:"all"|"todos"`,
`target:"<grupo>"`, `group:"<grupo>"`, `delay_seconds`, y
`created_at` como epoch, epoch-string o ISO-8601 UTC (`...Z`).

No hay shell, eval, borrar/cerrar pestañas, tocar sesiones ni leer
contraseñas/cookies por esta vía. Lo que no está en la tabla se rechaza.

## Seguridad / límites honestos

- Cualquier proceso local con acceso a `~/Documents` podría dejar un JSON
  (y si Documents sincroniza por iCloud, podría llegar de otro equipo).
  Por eso: toggle apagado por defecto + **aprobación manual por comando**
  con el resumen completo (en broadcast, el mensaje entero y destino).
- La aprobación es de Damian en la UI; Muse no puede aprobarse a sí mismo.
- `status` también pide aprobación: la cola no es un canal de lectura libre.
- Esto no reemplaza la API local (token + loopback) para scripts en la Mac;
  es el canal para Muse sin Terminal. Ver `CONTROL_API.md`.

## Ejemplo broadcast a un grupo

```json
{
  "id": "cmd-20261219-bcast-001",
  "action": "broadcast",
  "window": "main",
  "group_id": "tonakayo",
  "message": "hola equipo",
  "delay_secs": 5,
  "reason": "prueba pedida por Damian",
  "created_at": 1766150000
}
```
