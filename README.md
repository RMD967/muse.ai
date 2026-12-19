# Muse Hub

App de escritorio en **Rust con Tauri v2** (frontend TypeScript simple, sin
framework): **ventanas de contenedores** con el **toolkit pegado arriba,
expandible/colapsable** (▲ Colapsar / ▼ Expandir; sin ventana flotante) y una
**cuadrícula de pestañas**, donde **cada pestaña tiene sus propias
cookies**, como si cada una fuera un navegador distinto.

- Con **1 pestaña**, llena toda el área.
- Con **2**, quedan **lado a lado**.
- Con **4**, en 2x2; con **20**, en 5x4. La cuadrícula se reacomoda sola al
  abrir o cerrar pestañas y al cambiar el tamaño de la ventana.
- Máximo **50 pestañas** a la vez.
- **Buscar** sube temporalmente las coincidencias al frente (la primera al primer recuadro); al borrar la búsqueda cada pestaña vuelve a su lugar original.
- **Categorías separadas (v0.6.18)**: barra Ventana | Mensaje | Grupos; cada contenedor trae su toolbar (identidad/vista + navegación/URL/sesión) con número angosto; **Flotador** abre las opciones en ventana siempre arriba; ↗ abre la ventana separada de cada grupo. El scroll encaja por fila para que ninguna toolbar quede cortada arriba.
- **Layout parejo (v0.6.19)**: todos los contenedores con el mismo encabezado de dos filas (número+nombre+zoom+enfocar / navegación+URL+sesión), sin círculo de iniciales/pfp en el contenedor (el nombre ya va en el título; la pfp sigue en Lista). **Tabs por contenedor**: fila de chips (1, 2, … + tab) — cada tab es un webview con el mismo perfil del contenedor, o sea **misma sesión/cookies**; solo la activa se ve, broadcast/navegación/URL van a la activa, zoom/silencio/suspender aplican a todas; máximo 10 por contenedor y se restauran al abrir.
- **Toolkit separado + diseño parejo (v0.6.20, revertido en v0.6.21)**: el Toolkit flotante se trababa (ventanas blancas), así que se quitó. Se conserva de esa versión el diseño parejo: todos los contenedores con el mismo diseño completo de 3 filas (celda mínima 160px, scroll por filas; compacto solo en la pila lateral del modo enfocado) y broadcast por defecto cada **5 s**.
- **Toolkit pegado expandible/colapsable (v0.6.21)**: la barra categorizada Ventana | Mensaje | Grupos va **pegada arriba** de cada ventana (principal o de grupo), sin flotador ni chip. **▲ Colapsar** la deja en una franja mínima (marca, contador, aviso, **▼ Expandir**) y la cuadrícula gana el espacio; el estado se guarda por ventana y Rust reposiciona los webviews nativos debajo de la franja. Cmd/Ctrl+B o K expanden y enfocan mensaje/búsqueda.
- **Grupos a tu gusto + dropdown (v0.6.22)**: los grupos se renombran, recolorean, reordenan y borran (también los de fábrica) y se respeta lo guardado al reabrir; toolkit sin borde morado; grupos/Todos y ventana de grupo en dropdowns.
- **v0.7.0**: **chips de tabs internas y + tab** junto al nombre del contenedor arriba (antes del zoom −), **header de solo 2 filas**; **sin barra gruesa de scroll a la derecha** del contenedor (la página usa todo el ancho); **🪟 ventana independiente por contenedor** (misma sesión e internas; ↩ o cerrar la ventana lo devuelve a su origen); **renombrar contenedores** con doble clic en el nombre; preset **1920×1080: cada contenedor ocupa 4 celdas (2×2) usable**, **tamaño Custom editable ancho×alto** que reajusta la cuadrícula, cuadrícula **sin espacio muerto abajo** (última fila a todo el ancho, alto estirado hasta llenar) y sin sobreposición entre contenedores.
- **v0.7.1**: **scrollbar principal de toda la app** restaurada a la derecha, siempre visible (la matemática reserva su franja: ningún contenedor la tapa); **todos los contenedores iguales sin excepción** también al hacer scroll (la última fila ya no se estira, queda centrada; ancho mínimo de celda para que el header de 2 filas quepa ordenado, con menos columnas y scroll por filas si no cabe); el **webview cubre todo el contenido** de su contenedor debajo del header, centrado con el mismo margen por lado y **sin salirse** (ni a la scrollbar, ni por abajo, ni sobre el header); **el grupo elegido filtra la cuadrícula** (solo ese grupo; Todos = todos; el dropdown **↗ Ventana de grupo se queda**); **borde de grupo de 4px** bien notorio en el color del grupo; **micrófono/cámara en WKWebView**: `NSMicrophoneUsageDescription`/`NSCameraUsageDescription` en Info.plist + entitlements de dispositivo (`Entitlements.plist`, sin el de passkeys) para que macOS pregunte y el dictado/llamadas funcionen; **Herramientas sin espacio muerto arriba** (el aviso vacío ya no deja hueco bajo el título).
- **Headers idénticos + dropdown de tabs (v0.8.1)**: geometría de la cuadrícula con **una sola fuente de verdad** (Rust calcula los rects y el frontend dibuja los headers con esos rects exactos; bounds nativos atómicos reaplicados siempre, sin caché que salte, con auto-sanación en cada sondeo/resize): todos los contenedores se ven iguales en cualquier fila, sin fila 2 tapada. **Tabs internas en menú dropdown** compacto **Tabs n ▾** (lista con activa marcada, ✕ cierra, + Nueva tab, y acciones 🪟/👥/📝 del contenedor), **sin botón ℹ**, **nombre del bot completo** con **punto de estado** (verde activo, gris suspendido, rojo en vivo), iconos uniformes alineados, borde de grupo 4px sin brillos, fondo sólido #191830, scrollbar morada delgada siempre visible y botón Live rojo discreto.
- **Live integrado (v0.8.0)**: botón **🔴 Live** en el toolkit y panel en Herramientas. **Transmites una vez y sale en todas tus redes a la vez**: flujo **1 FUENTE** (OBS por RTMP local con servidor/clave copiables, cámara+micrófono, pantalla+micrófono o archivo en loop) → el Hub reparte con ffmpeg (`tee`, `onfail=ignore`) → **2 DESTINOS** (Kick, Twitch, TikTok, Facebook, YouTube, Instagram y comunidad Tonakayo, cada uno con toggle, servidor y key enmascarada). **Cada Muse/contenedor tiene su propio perfil de live** (destinos+keys, fuente, calidad y puerto/clave local propios, ej. 1935/1936…) y **varios perfiles pueden estar en vivo al mismo tiempo**, un ffmpeg por perfil. Las keys viven solo en `live.json` en app-data con permisos 0600 — nunca en `state.json`, nunca en logs (log redactado) y nunca mezcladas entre perfiles. Requiere **ffmpeg instalado** (`brew install ffmpeg`); el panel avisa si falta.
- **Solo última ventana + notas (v0.7.9)**: al abrir sale **solo la última ventana usada** (ajuste en Herramientas → Ajustes, ON por defecto; apagado = todas como antes). Las demás quedan guardadas sin cargar pestañas y se reabren con **↗ Ventana de grupo / Principal**, sesión intacta. Cada contenedor trae **📝 notas**: log persistente con **fecha/hora** por entrada (agregar/borrar, buscable, viaja al mover/restaurar el contenedor).
- **Columnas (v0.7.9)**: el selector junto a Tamaño es **Columnas Auto/2–6** (antes Filas): 4 = exactamente 4 contenedores a lo ancho, el alto lo da el preset (1080×1920 vertical, Libre llena el área) y el scroll baja por fila completa. El valor guardado de Filas migra a Columnas.
- **Historial + pestañas cerradas (v0.7.7)**: en **Herramientas → Historial y pestañas cerradas** quedan las páginas/links abiertos (navegación, links ajenos, navegador de la Mac; dedupe por URL, buscable, reabrir aquí/en Mac/copiar) y las **pestañas cerradas restaurables** — cerrar un contenedor, una tab interna, duplicadas o **Cerrar todas** ya no pierde nada: se restaura con su sesión/perfil, grupo, nombre, zoom e internas, en su ventana o en la actual. Además `state.json.bak` guarda el estado bueno anterior: si `state.json` se corrompe o se borra, al abrir se recupera del backup.
- **Reorganizar**: arrastra el encabezado (⠿) o la fila en Lista, o escribe otro número en el cuadro de número de la pestaña y Enter. El número es el lugar (1..n); la sesión/perfil de cada pestaña no cambia al moverla.

Sirve para probar una app con varias sesiones al mismo tiempo desde un solo
lugar: por ejemplo, iniciar sesión con 20 cuentas distintas en la misma
página, todas visibles en una ventana, sin que se mezclen las cookies.

Esto no se puede hacer desde una página web, porque todas las ventanas de un
navegador comparten las mismas cookies. Por eso es una app: Tauri permite
darle a cada pestaña su propio perfil de datos.

- Nombre del producto: **Muse Hub**
- Identificador de la app: `com.musehub.app` (en `src-tauri/tauri.conf.json`)

## Cómo funciona por dentro

La ventana principal (1400x900, redimensionable) tiene arriba la barra de
control de 104px: URL, botones **Abrir pestaña**, **+5**, **+10**, **+20**,
contador y **Cerrar todas**. Cada pestaña es un **webview hijo nativo**
agregado a esa misma ventana con el API multi-webview de Tauri
(`Window::add_child` + `WebviewBuilder`, detrás del feature `unstable` de la
crate `tauri`). Rust calcula la cuadrícula
(columnas = `ceil(sqrt(n))`, filas = `ceil(n/columnas)`) y posiciona cada
pestaña con `set_position`/`set_size` en el área debajo de la barra,
también cuando la ventana cambia de tamaño (`WindowEvent::Resized`).

Cada celda reserva arriba una franja de encabezado de 36px que dibuja el
frontend ("Pestaña N", botones de refrescar ↻, zoom −/+ con porcentaje,
**Limpiar** y cerrar ✕ solo esa pestaña); el webview nativo se posiciona
debajo de esa franja, así el encabezado nunca queda tapado. El frontend
obtiene slots y zoom del comando Rust `get_layout` y dibuja los
encabezados con la misma matemática de cuadrícula que Rust.

## Cómo se separan las cookies (mecanismo exacto)

Cada pestaña se crea desde Rust con **`profile_identifier([u8; 16])`**, una
opción de Tauri v2 disponible desde la versión 2.13 que aísla los datos de
navegación de la pestaña: cookies, local storage, IndexedDB y caché.

Desde **v0.3.0** el identificador es **estable y determinista por slot**:
la Pestaña 1 siempre usa el mismo perfil, la Pestaña 2 el suyo, y así
hasta la 50, entre reinicios y actualizaciones. Por eso **las sesiones se
quedan como están**: cierras la app, la vuelves a abrir, abres las mismas
pestañas y cada una sigue con su sesión iniciada. Actualizar el código o
reemplazar la carpeta del proyecto **no borra las sesiones**, porque los
datos no viven en la carpeta del proyecto: los guarda macOS en los datos
de la app asociados a su identificador `com.musehub.app` (en tu carpeta
de usuario, bajo `~/Library/`, administrados por WKWebView; en Windows,
en el directorio de datos de WebView2 de la app).

Notas de persistencia:

- Cerrar una pestaña (✕ o **Cerrar todas**) **no borra** su sesión; al
  reabrir ese slot, la sesión sigue ahí.
- Para empezar limpio en una pestaña, usa su botón **Limpiar**: borra
  cookies y datos guardados de ese slot y la recarga.
- La primera vez que pases de v0.2.0 a v0.3.0 las sesiones empiezan
  limpias una sola vez, porque v0.2.0 generaba perfiles aleatorios por
  corrida que ya no se pueden recuperar. De v0.3.0 en adelante, persisten.
- Si cambias el identificador de la app (`com.musehub.app`) o borras los
  datos de la app en macOS, las sesiones sí se pierden.

Límites por plataforma, según la documentación de Tauri:

- **macOS 14 o más nuevo**: cada identificador crea un `WKWebsiteDataStore`
  propio en WKWebView. En Mac no existe `data_directory` para WKWebView; el
  identificador de perfil es la vía correcta. En macOS 13 o anterior la
  separación no está disponible, y por eso la configuración pide macOS 14
  como mínimo.
- **Windows**: cada identificador crea un perfil nombrado de WebView2 dentro
  del directorio de datos compartido. Requiere WebView2 Runtime 101 o más
  nuevo; en runtimes viejos la opción se ignora y las pestañas compartirían
  cookies.
- **Linux y Android**: `profile_identifier` no está soportado; ahí las
  pestañas compartirían datos. Muse Hub está pensado para Mac (y Windows).
- Las pestañas comparten la misma dirección IP y el mismo equipo; lo que se
  separa son las cookies y el almacenamiento, no la red.
- El API multi-webview de Tauri sigue marcado como **`unstable`**: funciona,
  pero Tauri puede cambiarlo entre versiones menores. Por eso la dependencia
  pide como mínimo la 2.13, que es donde existen `add_child` y
  `profile_identifier` tal como se usan aquí.

## Requisitos en tu Mac

- **macOS 14 o más nuevo** (para que las cookies separadas funcionen).
- **Node.js** 18 o más nuevo (incluye `npm`): https://nodejs.org/
- **Rust** vía rustup: en Terminal,
  `curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh`
  y luego cierra y abre Terminal. Comprueba con `cargo --version`.
- **Xcode Command Line Tools**: `xcode-select --install`

## Correr en desarrollo

Descomprime el zip (si ya tenías la versión anterior en
`~/Downloads/ventanas-app`, reemplaza esa carpeta con la nueva), abre
Terminal en la carpeta del proyecto y corre:

```bash
npm install
npm run tauri dev
```

La primera vez tarda, porque Rust compila Tauri y sus dependencias. Se abre
la ventana única de Muse Hub:

1. Pega la URL que quieres probar (por defecto trae
   `https://radios-fbl-suite.vibepreview.app/`).
2. Da clic en **Abrir pestaña**, **+5**, **+10** o **+20**. Las pestañas
   aparecen dentro de la misma ventana, en cuadrícula, cada una con sus
   propias cookies: puedes iniciar sesión con una cuenta distinta en cada
   una.
3. Cada pestaña tiene su encabezado con número, refrescar (↻), zoom
   (−/+), **Limpiar** (borra su sesión) y cerrar (✕, conserva su sesión).
   El contador muestra cuántas hay (máximo 20) y **Cerrar todas** las
   cierra de una vez sin borrar sesiones.

## Empaquetar el .dmg

```bash
npm run tauri icon src-tauri/icons/icon.png
npm run tauri build
```

El primer comando genera el juego completo de iconos (incluido el `.icns`
de Mac) desde el PNG incluido. El segundo compila en release y deja el
`.dmg` en `src-tauri/target/release/bundle/dmg/`. También hay un workflow de
GitHub Actions (`.github/workflows/build-dmg.yml`) que construye el `.dmg`
en un runner macOS si subes el proyecto a GitHub.

## Notas honestas

- Es un **prototipo**. v0.2.0 (contenedor con cuadrícula) ya corrió en una
  Mac real con 6 pestañas; v0.3.0 agrega encabezados por pestaña,
  refrescar, zoom, limpiar datos y perfiles estables persistentes. Se
  verificó en estructura, JSON válido y TypeScript compilando, pero el
  Rust de v0.3.0 **todavía no se ha compilado ni probado en una Mac real**
  por nosotros, y **no existe un `.dmg` todavía**. Lo primero a confirmar
  en tu Mac: que compile, que los encabezados se vean sin encimarse, que
  refrescar/cerrar/zoom funcionen por pestaña, y que al cerrar y reabrir
  la app las sesiones sigan iniciadas.
- El motor es **WKWebView (Safari)**, no Chromium: no acepta extensiones
  de Chrome. Se decidió así por simplicidad.
- La app **no está firmada ni notarizada**. El `.dmg` que generes en tu Mac
  va a funcionar en tu Mac, pero si lo compartes, macOS mostrará advertencias
  de seguridad en otras computadoras. Firmar y notarizar requiere una cuenta
  de desarrollador de Apple (99 USD/año); es un paso posterior.
- Las páginas que abras en las pestañas no pueden invocar comandos de Muse
  Hub: las capacidades de Tauri solo están concedidas a la barra de control
  (`main`).

## Estructura

- `src-tauri/src/lib.rs` — backend Rust: comandos `open_tabs`, `close_tab`,
  `refresh_tab`, `clear_tab_data`, `set_tab_zoom`, `close_all`, `tab_count`
  y `get_layout`; cuadrícula y perfiles estables por slot, con pruebas
  unitarias (`cargo test` en `src-tauri/`).
- `src-tauri/tauri.conf.json` — configuración de Tauri (producto "Muse Hub",
  identificador `com.musehub.app`, ventana principal 1400x900, bundle
  `.dmg`).
- `src-tauri/capabilities/default.json` — permisos, solo para la barra de
  control.
- `src/main.ts`, `src/styles.css`, `index.html` — barra de control en
  TypeScript simple con Vite. El alto de la barra (104px) debe coincidir con
  `CONTROL_BAR_HEIGHT` en `lib.rs`.

## v0.6.6 — Enviar a todas + paquete de mejoras

Barra de broadcast (segunda fila): mensaje + **Enviar a todas** (solo
pestañas `muse.ai` de esa ventana, con confirmación y reporte
enviadas/saltadas), botón **¿Google?** predefinido, buscar pestaña,
vista **Lista** compacta y **Herramientas**: enviar a seleccionadas,
plantillas, panel de estado por cuenta (composer/ocupada/sesión
caducada heurística/correo detectado = nombre automático), recargar
todas, abrir URL en todas, suspender inactivas, cerrar duplicadas
(solo misma URL + mismo nombre), nombre/etiqueta/color por pestaña,
filtro por marca, mensajes programados e historial (localStorage,
solo con la app abierta), grupos guardados, exportar/importar cuentas
(JSON sin cookies/contraseñas). Encabezado por pestaña: suspender/
reanudar (⏸/▶) y silenciar (🔇/🔊, mejor esfuerzo vía JS sobre
audio/video). Modo enfocado: botón grande **⊞ Restaurar cuadrícula**
y tecla **Esc**. Atajos: Cmd/Ctrl+B mensaje, K buscar, L lista,
G preguntar Google.

Popups de conectores/OAuth: conectar Gmail/Drive/Sheets/Docs desde
Connectors abre popup dentro de la app con el mismo perfil de esa
pestaña (muse.ai, agent.meta.ai/connectors, accounts.google.com,
about:blank de OAuth), sin selector que lo bloquee.

Limitaciones honestas: auto-update sigue sin activarse hasta pegar el
secret `TAURI_SIGNING_PRIVATE_KEY` en GitHub (`createUpdaterArtifacts`
sigue en false a propósito); suspender = navegar a about:blank
conservando sesión/perfil; silenciar y detección de sesión caducada/
terminó son heurísticas JS; programados solo con la app abierta.

## Perfiles compartidos OAuth (v0.6.11)

En **Herramientas → Perfiles compartidos (OAuth)** se activa, por servicio
(GitHub, Google, Microsoft, GoHighLevel/Tonakayo, Facebook/Meta, Cloudflare,
Stripe), una **sola sesión persistente compartida** para los popups de
conexión de todas las pestañas. GitHub viene activado; el resto se activa a
mano porque compartir un servicio significa que todas las Muse conectan la
misma cuenta de ese servicio.

El flujo se enruta por host: la parte `muse.ai`/`meta.ai` corre en el
perfil propio de la pestaña (cada Muse conserva su sesión) y el
login/authorize del servicio corre en el perfil compartido, que persiste
tras reiniciar la app. **Iniciar sesión** abre ese perfil para loguearse una
vez; **Borrar sesión** limpia solo ese perfil compartido.

## Passkeys (v0.6.12)

Todavía no funcionan dentro de Muse Hub para sitios arbitrarios: WKWebView
exige el entitlement restringido de Apple
`com.apple.developer.web-browser.public-key-credential` (aprobación de Apple
+ provisioning profile + firma Developer ID). Preparación y pasos en
[PASSKEYS.md](PASSKEYS.md); en Herramientas hay una sonda para verificar el
estado en vivo. Workaround: "Try another way" o el perfil compartido.

## Control fácil para Muse (v0.6.14)

- **Lista completa** (botón Lista o Cmd/Ctrl+L): todos los bots de la ventana
  con pfp o iniciales, slot, nombre, cuenta, etiqueta, estado y URL. Búsqueda
  en vivo por nombre/cuenta/etiqueta/URL, filtro por estado, orden por
  slot/nombre/estado, scroll nativo con Inicio/Final y flechas ↑/↓ + Enter.
- **Identidad**: Herramientas → Panel de estado o Lista → Actualizar
  nombres/pfp detecta cuenta y foto de perfil de cada pestaña y los guarda
  en el estado local, sin pisar nombres manuales.
- **API local opcional**: apagada por defecto; ver `CONTROL_API.md`.
  Solo `127.0.0.1` + token, lectura/escritura con interruptores separados.

## Grupos persistentes y paneles aparte (v0.6.15)

- Grupos de fábrica **Tonakayo, Rona, Radios FBL y MellowD** (+ personalizados
  en Grupos → Grupo nuevo). Cada bot guarda su grupo en `state.json`; asignar
  grupo nunca toca su perfil/cookies. Bots con cuenta inequívoca
  (`radiosfbl`, `mellowd`, `tonakayo`) se auto-asignan al actualizar.
- **Clic en el chip de un grupo activa su toolbar**: título, contador, Lista
  y el botón de envío quedan solo para ese grupo (`Enviar a Tonakayo`, etc.).
  Clic otra vez o en **Todos** vuelve a todos. El grupo activo persiste por
  ventana.
- **Grupos → Abrir ventana**: mueve los bots del grupo a una ventana propia
  titulada con el grupo, conservando `profile_index/profile_slot` (sesión
  intacta). Si ya está abierta la trae al frente; si se cerró, la recrea con
  sus bots guardados. Pestañas nuevas en esa ventana nacen en el grupo.
- **Herramientas, Grupos y Lista abren en ventana aparte**, atadas a la
  ventana de bots de origen: ya no tapan la cuadrícula ni esconden bots.
  Reabrir el mismo panel solo lo trae al frente.
- **Link por defecto: `https://muse.ai/`**, cambiable en
  Herramientas → Ajustes → Link por defecto (persistente).
