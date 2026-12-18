# Muse Hub v0.4.0 — guía paso a paso

Novedades: bordes morados por celda, botón **Enfocar/Restaurar** por
pestaña, release automático por GitHub y actualizador dentro de la app.
Falta solo lo que depende de ti: tu usuario de GitHub, si el repo
`muse-hub` será público o privado, y la llave del actualizador.
**No subas nada a GitHub hasta confirmar eso.**

> Nota: si el repo es **privado**, el actualizador no podrá descargar
> `latest.json` sin token; para que la actualización automática funcione
> tal cual, el repo (o al menos los Releases) debe ser **público**.

## 1. Generar el par de llaves del actualizador (en tu Mac)

En Terminal, en la carpeta del proyecto (`~/Downloads/ventanas-app`):

```bash
npm install
npx tauri signer generate -w ~/.tauri/muse-hub.key
```

- Te pide una contraseña para la llave: pon una y guárdala en tu gestor.
- Crea dos archivos: `~/.tauri/muse-hub.key` (**privada**) y
  `~/.tauri/muse-hub.key.pub` (**pública**).
- La privada **nunca** va en el repo ni en el chat. Solo como secreto
  de GitHub (paso 3).

## 2. Poner la llave pública y tu usuario en la config

En `src-tauri/tauri.conf.json`, dentro de `plugins.updater`:

- `pubkey`: pega el contenido de `~/.tauri/muse-hub.key.pub`
  (reemplaza `REEMPLAZAR_CON_LLAVE_PUBLICA_DEL_UPDATER`).
- `endpoints`: reemplaza `RMD967` por tu usuario de GitHub:
  `https://github.com/RMD967/muse.ai/releases/latest/download/latest.json`

Sin esto, la app compila pero el actualizador no encuentra nada
(falla en silencio, no rompe la app).

## 3. Crear el repo y subir el código

1. En github.com crea el repo **`muse-hub`** (público recomendado, ver
   nota arriba), sin README ni .gitignore (ya vienen en el proyecto).
2. En el repo: **Settings → Secrets and variables → Actions → New
   repository secret**:
   - `TAURI_SIGNING_PRIVATE_KEY`: contenido completo de
     `~/.tauri/muse-hub.key`.
   - `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`: la contraseña del paso 1
     (si no pusiste contraseña, déjalo vacío o no lo crees).
3. Sube el código desde Terminal:

```bash
cd ~/Downloads/ventanas-app
git init
git add .
git commit -m "Muse Hub v0.4.0"
git branch -M main
git remote add origin https://github.com/RMD967/muse.ai.git
git push -u origin main
```

(El `.gitignore` ya excluye `node_modules/`, `target/`, `dist/` y
archivos `*.key`, así la llave privada no se sube por accidente.)

## 4. Publicar la v0.4.0 (tag = release automático)

```bash
git tag v0.4.0
git push origin v0.4.0
```

Eso dispara `.github/workflows/release.yml`: compila el DMG en un
runner macOS y crea el Release `v0.4.0` con el `.dmg`, el paquete del
actualizador firmado y `latest.json`. Tarda unos minutos; míralo en la
pestaña **Actions** del repo.

Para versiones futuras: sube la versión en `package.json`,
`src-tauri/Cargo.toml` y `src-tauri/tauri.conf.json`, commit, y tag
nuevo (`v0.5.0`, etc.). Las apps instaladas detectan la actualización
al arrancar y preguntan si actualizar.

## 5. Instalar desde Releases

1. En el repo → **Releases** → descarga el `.dmg` de la v0.4.0.
2. Ábrelo y arrastra **Muse Hub** a **Aplicaciones**.
3. Primera vez (DMG sin firma de Apple): clic derecho sobre la app →
   **Abrir** → **Abrir**. Solo la primera vez.

## 6. Checklist de verificación en tu Mac

Esto **no** se probó en Mac real todavía (se verificó en Linux solo el
frontend/TypeScript). Confirma en tu MacBook Air M4:

- [ ] `npm install && npm run tauri dev` compila y abre sin errores.
- [ ] Encabezados y bordes morados sin encimarse (1, 2, 6 y 20 pestañas).
- [ ] Por pestaña: refrescar ↻, zoom −/+, **Limpiar**, cerrar ✕ solo esa.
- [ ] **Enfocar**: esa pestaña se hace grande (izquierda) y las demás
      chicas en columna derecha; **Restaurar** vuelve a la cuadrícula.
- [ ] Cerrar la app y reabrirla: las sesiones siguen iniciadas en cada
      slot (perfiles estables 1..20).
- [ ] Tras instalar el DMG de Releases, la app abre desde Aplicaciones.

## Recordatorios

- Motor WKWebView (Safari): sin extensiones de Chrome. macOS 14+.
- Multi-webview usa el feature `unstable` de Tauri.
- DMG sin firma/notarización de Apple por ahora.

## Nota v0.4.0 (2026-12-18)
Repo: https://github.com/RMD967/muse.ai (público). La llave pública del updater ya va en tauri.conf.json. La privada NO está en el repo: pégala como secreto TAURI_SIGNING_PRIVATE_KEY en Settings → Secrets and variables → Actions, y luego cambia bundle.createUpdaterArtifacts a true en tauri.conf.json para que los siguientes releases firmen el updater. En v0.4.0 va en false para que el DMG salga sin el secreto.
