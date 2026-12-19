# Passkeys / WebAuthn en Muse Hub

## Estado real (v0.6.12)

Las passkeys de sitios arbitrarios (Google, GitHub, etc.) **todavía no
funcionan dentro de Muse Hub**, y no es un interruptor en el código.

Muse Hub usa WKWebView (el motor de Safari). WebKit sí sabe hacer la
ceremonia WebAuthn, pero macOS solo la autoriza para cualquier sitio
si la app tiene el entitlement restringido
`com.apple.developer.web-browser.public-key-credential`. Sin él, la app
cuenta como "webview embebido": `navigator.credentials.create()/get()`
fallan (NotAllowedError o el error de Bluetooth del flujo cross-device
de Google) y
`PublicKeyCredential.isUserVerifyingPlatformAuthenticatorAvailable()`
devuelve `false`. No hay shim de JavaScript que lo rodee: la credencial
vive en los procesos de WebKit/AuthenticationServices.

## Qué quedó preparado en v0.6.12

- `src-tauri/Entitlements.plist` (v0.7.1, ACTIVO): solo micrófono/cámara
  (`com.apple.security.device.audio-input` / `.camera`) para WKWebView.
  No trae el entitlement de passkeys; cuando Apple lo apruebe se agrega
  a este mismo archivo.
- `src-tauri/Info.plist`: declara los esquemas `http`/`https` y tipos
  HTML, requisito de Apple para pedir el entitlement. No convierte a
  Muse Hub en navegador predeterminado.
- `src-tauri/Entitlements.passkeys.plist.example`: plantilla del
  entitlement, **sin activar**. Reclamarlo sin provisioning profile
  hace que macOS mate la app al abrir, por eso no va referenciado en
  `tauri.conf.json`.
- Herramientas → **Passkeys → Probar en una pestaña**: sondea en vivo
  si WKWebView reporta autenticador de plataforma disponible.

## Qué falta para habilitarlas de verdad

1. Cuenta **Apple Developer Program** ($99 USD/año) — costo, requiere
   aprobación de Damian antes de contratar.
2. El **Account Holder** envía el formulario de Apple
   "macOS Browsers Passkeys":
   https://developer.apple.com/contact/request/macos-browsers-passkeys/
   Apple revisa que la app actúe como navegador (barra de direcciones,
   navegación directa, esquemas http/https — Muse Hub ya declara los
   esquemas y tiene URL editable por contenedor).
3. Con la aprobación: activar la capability en el App ID
   `com.musehub.app`, crear provisioning profile Developer ID con el
   entitlement, firmar con **Developer ID Application** (hoy el DMG va
   con firma ad-hoc `-`) y notarizar.
4. Renombrar la plantilla a `src-tauri/Entitlements.plist`, referenciarla
   en `bundle.macOS.entitlements` de `tauri.conf.json` y recompilar.
   Recién ahí WebKit muestra la hoja del sistema (Touch ID / iCloud
   Keychain / llave de seguridad) para cualquier sitio.

## Mientras tanto (workarounds que sí funcionan)

- En el popup de Google/GitHub usar **"Try another way"**: SMS,
  authenticator o código de respaldo.
- Con los **perfiles compartidos (v0.6.11)** iniciar sesión una vez en
  el perfil compartido de GitHub/Google con contraseña + SMS; la sesión
  persiste y los popups de las 25/50 Muse la reusan sin pedir passkey
  cada vez.
- Completar el login con passkey en Safari/Chrome **no** transfiere la
  sesión a Muse Hub (perfiles separados).
