# Muse Hub — Instalación en Mac

1. Descarga el `.dmg` desde Releases: https://github.com/RMD967/muse.ai/releases
2. Ábrelo y arrastra **Muse Hub** a **Aplicaciones**.
3. Ábrela. La primera vez puede pedir clic derecho → **Abrir**.

## Si macOS dice que está "damaged" / dañada

No está dañada: Muse Hub no tiene firma de Apple Developer (solo firma ad-hoc gratuita), y macOS bloquea apps descargadas sin notarizar.

Arreglo, una sola vez por Mac:

1. En el aviso, dale **Cancel** (no la mandes a la basura).
2. Abre **Terminal** y corre:

   ```
   xattr -cr "/Applications/Muse Hub.app"
   ```

3. Abre Muse Hub normal.

Esto solo quita la marca de cuarentena de esa copia; no cambia nada más en tu Mac. La firma ad-hoc reduce avisos en algunos casos, pero no garantiza cero bloqueos: sin cuenta Apple Developer ($99/año) y notarización, este paso puede seguir siendo necesario en cada Mac nueva.
