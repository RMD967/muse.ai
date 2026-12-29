# Muse Hub — Pairing QR PWA · Integración v0.18 (para prod.tonakayo)

Estado: servidor + PWA + tests completos en crate aislado
`ventanas-app/pairing/` (no pisa v0.18). **No integrado aún en
lib.rs/index.html/main.ts a propósito**: esos archivos están en
v0.18 en otro lado. Integración = 4 pasos abajo. Sin bump de
versión, sin publicar, sin push en este trabajo.

## Qué hace (alcance mínimo seguro)

- Servidor HTTP embebido en Rust (std, sin framework), puerto
  **47616**, bind configurable: default IP LAN detectada;
  `MUSE_HUB_PAIR_BIND=<ip>` para fijar IP LAN o Tailscale
  (100.x / fd7a:…). Bind a IP pública = rechazado. Clientes con
  IP no privada = 403. Host no-IP = 403 (anti DNS-rebinding).
- QR real con URL `http://<ip>:47616/pair#t=<token>` — token en
  fragmento (no viaja al servidor ni a logs), un solo uso,
  TTL **3 min**, guardado solo como hash SHA-256, invalidado al
  usarse / expirar / regenerar / intento fallido.
- PWA servida por el propio servidor (manifest + service worker):
  el celular pide pairing → el Hub muestra solicitud
  (nombre/IP) → Damian aprueba/rechaza. **Sin aprobación no hay
  sesión.** La sesión se entrega una sola vez vía claim.
- Sesión de dispositivo revocable: token aleatorio guardado solo
  como hash (persistido en `paired-devices.json`), lista de
  dispositivos con botón Revocar, revocación inmediata.
- Alcance PWA: **solo estado/ping y su propia sesión**
  (`GET /api/status`, scope `status_only`). Ningún dato de
  cuentas reales, sesiones de Muse, tokens ni contenedores.
- Seguridad: rate-limit 5/min por IP y 20/min global en intentos,
  comparación en tiempo constante de hashes, logs sin
  tokens/claims/Authorization/body/query, headers seguros
  (CSP `default-src 'self'`, nosniff, DENY frame, no-referrer,
  no-store), **sin CORS**.

## Integración v0.18 (4 pasos)

1. `ventanas-app/src-tauri/Cargo.toml`:
   ```toml
   muse-hub-pairing = { path = "../pairing" }
   ```
2. `src-tauri/src/lib.rs`: agregar `mod pairing_cmds;` y en el
   builder (setup, con app_data_dir):
   ```rust
   .manage(pairing_cmds::PairingState::new(
       app_data_dir.join("paired-devices.json")))
   ```
   (o `PairingState::default()` = solo memoria, sesiones no
   sobreviven reinicio).
3. Registrar en `generate_handler![...]`:
   `pairing_cmds::pairing_status, pairing_cmds::pairing_generate_qr,
   pairing_cmds::pairing_pending, pairing_cmds::pairing_approve,
   pairing_cmds::pairing_reject, pairing_cmds::pairing_devices,
   pairing_cmds::pairing_revoke`
   El archivo `src-tauri/src/pairing_cmds.rs` ya viene listo.
4. `index.html`: reemplazar la sección placeholder
   `#settings-mobile` por `pairing/ui/pairing-panel.html`
   (o portar su JS a main.ts con el mismo contrato invoke).

El servidor arranca perezoso al abrir Ajustes → Mobile PWA
(`pairing_status`). Para servidor siempre prendido en la Windows
de Damian: llamar `pairing_status`/`ensure_started` en setup.

## Firewall Windows (PC servidor siempre prendida)

La primera vez Windows Defender Firewall pedirá permiso para
Muse Hub: permitir **solo red Privada** (nunca Pública). Manual:
Configuración → Firewall → Permitir una aplicación → Muse Hub →
marcar Privada. O regla entrante TCP 47616, perfil Privada,
alcance: subred local + 100.64.0.0/10 (Tailscale). **Nunca**
port-forward en el router: no exponer a internet público.
Nota PWA: sobre HTTP LAN el service worker puede no registrarse
(contexto no seguro); la página funciona igual y "Agregar a
pantalla de inicio" sigue disponible. HTTPS local = trabajo
futuro si se quiere SW completo.

## Pruebas corridas (sandbox Linux, 2026-12-28)

- `cargo test` en `pairing/`: **8/8 OK** — flujo completo
  aprobar/sesión/revocar, token un solo uso + regenerar invalida,
  token expirado, rechazo sin sesión, rate-limit, bind/cliente
  público rechazado, Host malo 403 + PWA/headers, persistencia
  solo hashes.
- Demo E2E HTTP real en loopback (`cargo run --release -- <dir>`):
  **11/11 OK**, evidencia en `pairing-evidence/`
  (QR de token ya consumido, aprobación, logs redactados).
- El crate compila solo; el Hub completo no se compiló aquí
  (sandbox sin GTK/WebKit: falta `atk`). Compilar en Mac/Windows/CI
  al integrar.

## Prueba real pendiente de Damian (celular)

1. Windows prendida con Hub v0.18 integrado, misma WiFi que el
   celular (o Tailscale activo en ambos).
2. Hub → Ajustes ⚙ → Mobile PWA → **Generar QR de pairing**.
3. Si Windows pide firewall: permitir red **Privada**.
4. Celular: cámara → escanear QR → abre la PWA → nombre del
   dispositivo → **Pedir conexión** (antes de 3 min).
5. Hub: en "Solicitudes pendientes" verificar nombre/IP →
   **Aprobar**.
6. Celular debe mostrar "Conectado / En línea" + ping.
   Compartir → Agregar a pantalla de inicio.
7. Probar Revocar en el Hub → el celular debe perder la sesión
   al actualizar estado.
8. Reportar: ¿conectó por WiFi o Tailscale?, ¿firewall pidió
   permiso?, captura de la PWA conectada.

Ese escaneo real **no está hecho** por el agente: queda pendiente
de la prueba de Damian.
