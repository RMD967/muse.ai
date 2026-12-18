# Muse Hub

App de escritorio en **Rust con Tauri v2** (frontend TypeScript simple, sin
framework): **una sola ventana contenedor** con una barra de control arriba y
una **cuadrícula de pestañas** debajo, donde **cada pestaña tiene sus propias
cookies**, como si cada una fuera un navegador distinto.

- Con **1 pestaña**, llena toda el área.
- Con **2**, quedan **lado a lado**.
- Con **4**, en 2x2; con **20**, en 5x4. La cuadrícula se reacomoda sola al
  abrir o cerrar pestañas y al cambiar el tamaño de la ventana.
- Máximo **50 pestañas** a la vez.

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

## API de control local

Con la app abierta, un script en la misma Mac puede listar las pestañas,
leer lo que muestra cada `muse.ai` (cuenta, Idle/ocupado, mensajes, botones
y si el campo de texto está listo), pulsar un botón, escribir un mensaje,
abrir, recargar o cerrar. Cerrar **no** borra la sesión del slot, y ni el
identificador `com.musehub.app` ni el perfil de cada slot cambian.

El servidor escucha solo en `127.0.0.1` (puerto `17321` si está libre). El
token y el puerto quedan en `~/.muse-hub/control.json` con permisos `0600`.
Todas las rutas piden `Authorization: Bearer <token>` menos `GET /health`.

```bash
scripts/muse-hub-ctl tabs
scripts/muse-hub-ctl state 1
scripts/muse-hub-ctl click 1 --text "Déjalo así por ahora"
scripts/muse-hub-ctl send 1 "Sigue con el siguiente."
scripts/muse-hub-ctl open --slot 1
```

Cada celda reserva una franja de encabezado (nombre, zoom −/+, refrescar,
cerrar) que el webview nativo no tapa. Con muchas pestañas en 1080×1920,
▲/▼ y la barra de la derecha recorren **todas** las filas; −/+ junto a
Tamaño cambia el tamaño de las celdas. Se pueden agrupar en 2, 3 o más
grupos: al cambiar de grupo las demás pestañas se ocultan y **no** se
cierran, así la sesión del slot sigue. Doble clic en el nombre para
renombrarlo. Grupos y nombres se guardan en `~/.muse-hub/layout.json`.

La barra se actualiza sola: sigue sondeando `get_layout` cada 1,5 s.
Detalle de rutas, de cómo vuelve el JavaScript desde WKWebView sin chocar
con el CSP de `muse.ai`, y los pasos para probarlo en el Mac están en
[CONTROL-API.md](CONTROL-API.md).

## Estructura

- `src-tauri/src/lib.rs` — backend Rust: comandos `open_tabs`, `close_tab`,
  `refresh_tab`, `clear_tab_data`, `set_tab_zoom`, `close_all`, `tab_count`
  y `get_layout`; cuadrícula y perfiles estables por slot, con pruebas
  unitarias (`cargo test` en `src-tauri/`).
- `src-tauri/src/control/` — API HTTP en `127.0.0.1`: auth, rutas y el
  puente que lee el DOM de cada pestaña. Pruebas de auth, rutas y del
  puente de ida y vuelta.
- `scripts/muse-hub-ctl` — cliente (`python3`) que lee
  `~/.muse-hub/control.json`.
- `CONTROL-API.md` — referencia de la API y cómo probarla en macOS.
- `src-tauri/tauri.conf.json` — configuración de Tauri (producto "Muse Hub",
  identificador `com.musehub.app`, ventana principal 1400x900, bundle
  `.dmg`).
- `src-tauri/capabilities/default.json` — permisos, solo para la barra de
  control.
- `src/main.ts`, `src/styles.css`, `index.html` — barra de control en
  TypeScript simple con Vite. El alto de la barra (104px) debe coincidir con
  `CONTROL_BAR_HEIGHT` en `lib.rs`.
