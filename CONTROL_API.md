# Muse Hub — API local de control (v0.6.15)

Opcional y **apagada por defecto**. Se activa en **Herramientas → API local de control**.

> ¿Muse desde el sandbox, sin Terminal? Esta API escucha en el `127.0.0.1`
> de la Mac y el sandbox no llega ahí. Para eso está el **puente por cola
> aprobada** (v0.7.2): ver [`PUENTE.md`](PUENTE.md).

## Seguridad

- Escucha solo en `127.0.0.1:47615`, nunca en la red local ni internet.
- Todas las rutas salvo `GET /health` piden `Authorization: Bearer <token>`.
- El token aleatorio vive en la carpeta de datos de la app:
  `~/Library/Application Support/com.musehub.app/control-api-token.txt` (0600).
  No se muestra en la UI; rótalo desde Herramientas si se filtra.
- Host debe ser loopback, sin CORS, respuestas `no-store`, cuerpo máximo 16 KiB.
- Lectura y escritura son interruptores separados: activar la API no habilita
  enfocar/navegar/scroll/broadcast hasta activar también **Permitir escritura**.
- No expone cookies, contraseñas ni valores de sesión. La pfp es solo la URL
  https de la imagen de perfil detectada en la página.

## Uso

```bash
TOKEN="$(cat "$HOME/Library/Application Support/com.musehub.app/control-api-token.txt")"
BASE="http://127.0.0.1:47615"

curl "$BASE/health"
curl -H "Authorization: Bearer $TOKEN" "$BASE/v1/windows"
curl -H "Authorization: Bearer $TOKEN" "$BASE/v1/groups"
curl -H "Authorization: Bearer $TOKEN" "$BASE/v1/tabs?window=main&q=tonakayo"
curl -H "Authorization: Bearer $TOKEN" "$BASE/v1/tabs?window=main&q=reymez"
curl -H "Authorization: Bearer $TOKEN" "$BASE/v1/tabs/3?window=main"
```

Cada bot trae `slot`, `label`, `name`, `account`, `avatar_url`, `tag`, `url`,
`group_id`, `zoom`, `muted`, `suspended` y `focused`.
`GET /v1/groups` lista Tonakayo/Rona/Radios FBL/MellowD (+ personalizados)
con conteo, ventana propia y sus bots. La cuenta/pfp se llenan con
**Lista → Actualizar nombres/pfp** o Herramientas → Panel de estado.

## Escritura (solo con el segundo interruptor)

```bash
# Enfocar / desenfocar
curl -X POST -H "Authorization: Bearer $TOKEN" -H 'Content-Type: application/json' \
  -d '{"window":"main","focused":true}' "$BASE/v1/tabs/3/focus"

# Navegar una pestaña
curl -X POST -H "Authorization: Bearer $TOKEN" -H 'Content-Type: application/json' \
  -d '{"window":"main","url":"https://muse.ai/"}' "$BASE/v1/tabs/3/navigate"

# Scroll de una pestaña / de la cuadrícula
curl -X POST -H "Authorization: Bearer $TOKEN" -H 'Content-Type: application/json' \
  -d '{"window":"main","delta_y":600}' "$BASE/v1/tabs/3/scroll"
curl -X POST -H "Authorization: Bearer $TOKEN" -H 'Content-Type: application/json' \
  -d '{"window":"main","scroll_y":1200}' "$BASE/v1/scroll"

# Broadcast gota a gota (sin slots/group_id = todas; slots = seleccionadas;
# group_id = solo ese grupo persistente: tonakayo|rona|radios|mellowd|...)
curl -X POST -H "Authorization: Bearer $TOKEN" -H 'Content-Type: application/json' \
  -d '{"window":"main","message":"hola","slots":[1,2,3],"delay_secs":2}' \
  "$BASE/v1/broadcast"
```

El broadcast usa el mismo envío gota a gota verificable de la UI y responde
`202` al iniciar; el progreso se ve en la barra de Muse Hub.

# Broadcast solo a un grupo
curl -X POST -H "Authorization: Bearer $TOKEN" -H 'Content-Type: application/json' \
  -d '{"window":"main","message":"hola Tonakayo","group_id":"tonakayo","delay_secs":2}' \
  "$BASE/v1/broadcast"
