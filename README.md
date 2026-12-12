# cli-emoji (Rust + GPUI)

Buscador e insertador de emojis nativo, ultrarrápido y ligero para Windows, construido en **Rust** con **GPUI** (el motor de UI acelerado por GPU de Zed) y llamadas Win32 directas en el mismo proceso.

Diseñado para escribir emojis al instante en cualquier aplicación, navegador o campo de texto sin perder el foco, sin ensuciar el historial del portapapeles (`Win + V`) y sin el consumo de memoria de Electron/Chromium.

---

## ✨ Características Principales

- **Binario único 100% nativo (Rust + GPUI + Win32):**
  - Sin Electron, sin Node.js en ejecución y sin subprocesos externos (`inserter.exe` integrado directamente en Rust).
  - Bucle de atajos globales Win32 (`RegisterHotKey`) sin polling (0% CPU en reposo).
  - Instancia única mediante Mutex de Windows (ejecutar de nuevo la app muestra el overlay activo).
- **Cero pérdida de foco y cero uso del portapapeles:**
  - Captura el `HWND` de la ventana activa al pulsar el atajo, oculta el overlay, restaura el foco mediante `AttachThreadInput` + `SetForegroundWindow` y escribe el emoji directamente como pulsaciones Unicode (`SendInput` con `KEYEVENTF_UNICODE`, soportando pares subrogados UTF-16 y secuencias ZWJ), sin tocar nunca el portapapeles ni `Win + V`.
- **Carga y búsqueda instantáneas:**
  - Lee directamente `data/emojis.txt` en memoria (~1–2 ms).
  - Normalización Unicode NFD (ignora tildes y convierte `ñ → n`), puntuación ponderada (exacto, prefijo, contenido y tokens) y caché LRU.
- **Interfaz completa en GPUI (estilo selector moderno / Discord):**
  - Ventana flotante sin marco con esquinas redondeadas nativas (`DWM`), `always-on-top`, posicionada automáticamente junto al **cursor de escritura (*caret*)** en navegadores, Discord, VS Code, Bloc de notas y apps nativas (`GetGUIThreadInfo` + `MSAA` + `UI Automation`), invirtiéndose hacia arriba si escribes abajo de la pantalla y centrándose en el monitor como respaldo cuando no hay campo de texto activo.
  - **Barra lateral de categorías** sincronizada en tiempo real con el scroll (**Usados frecuentemente** + las **9 categorías oficiales de Unicode**: Caras y emoción, Personas y cuerpo, Animales y naturaleza, Comida y bebida, Viajes y lugares, Actividades, Objetos, Símbolos y Banderas).
  - **Cuadrícula virtualizada de 9 columnas** a 60+ FPS con navegación 2D por teclado (`↑`/`↓`/`←`/`→`), salto rápido entre categorías (`Tab`/`Shift+Tab`) y búsqueda instantánea en cuadrícula.
  - **Variantes de tono de piel duales:** selector de **tono global** junto al buscador (persistente en `%APPDATA%\cli-emoji\preferences.json`) **más** tira rápida de variantes en la **barra inferior de previsualización** (`:keyword:`) y popover completo (`Shift+Clic`, `Ctrl+Espacio` o clic derecho) incluso para emojis multipersona de 25 combinaciones.
  - **Gestión visual CRUD (`Ctrl+N` o clic derecho):** crear, editar palabras clave (con etiquetas/chips) y eliminar emojis desde la propia interfaz.
  - **Modo Normal (`Ctrl+Alt+X`)** y **Modo Sticky (`Ctrl+Alt+Z`)** para insertar varios emojis seguidos.

---

## 🚀 Requisitos y Compilación (Windows)

### Requisitos
1. **Rust** (`rustup` con toolchain `stable-x86_64-pc-windows-msvc`).
2. **Herramientas de compilación C++ de MSVC + Windows SDK:**
   - En **Visual Studio Installer** (Visual Studio 2022 o Build Tools), instala la carga de trabajo **"Desarrollo para el escritorio con C++"** (*Desktop development with C++*).

### Compilar y Ejecutar

```powershell
# Ejecutar tests unitarios del motor de datos, búsqueda y recientes
cargo test

# Ejecutar en modo desarrollo mostrando la ventana inmediatamente
cargo run -- --show

# Compilar binario release optimizado (sin ventana de consola)
cargo build --release
```

El ejecutable final queda en `target\release\cli-emoji.exe`.
- Al iniciarlo normalmente queda residente en segundo plano esperando `Ctrl+Alt+X` o `Ctrl+Alt+Z`.
- Puedes pasar `--show` para abrir el overlay al arrancar (`target\release\cli-emoji.exe --show`).

### Inicio Automático con Windows
Para registrar (o quitar) el ejecutable directamente en `shell:startup` sin consola ni wrappers:

```powershell
# Instalar acceso directo en Inicio de Windows
powershell -ExecutionPolicy Bypass -File .\scripts\install-startup.ps1

# Desinstalar del inicio de Windows
powershell -ExecutionPolicy Bypass -File .\scripts\install-startup.ps1 -Uninstall
```

---

## ⌨️ Controles y Atajos

### Atajos Globales
| Atajo | Acción |
| :--- | :--- |
| `Ctrl + Alt + X` | Abrir / ocultar overlay en **Modo Normal** |
| `Ctrl + Alt + Z` | Abrir / ocultar overlay en **Modo Sticky** (reaparece tras insertar) |

### Controles en el Overlay
| Tecla / Acción | Comportamiento |
| :--- | :--- |
| **Clic izquierdo** / `Enter` | Inserta el emoji seleccionado en el campo de texto activo |
| `↑` / `↓` / `←` / `→` | Navegación 2D por la cuadrícula de 9 columnas (cruza categorías automáticamente) |
| `Tab` / `Shift + Tab` | Saltar a la siguiente / anterior categoría de la barra lateral |
| **Botón `👏`** / `Alt + ←` / `Alt + →` | Cambiar el **tono de piel global** por defecto |
| **Barra inferior** / `Shift + Clic` / `Ctrl + Espacio` | Elegir una **variante de tono puntual** o abrir el popover completo de variantes |
| `Ctrl + N` / Botón `+` | Abrir modal para crear un nuevo emoji |
| `Supr` / `Backspace` (vacío) | Quitar emoji seleccionado de **Usados frecuentemente** |
| `Ctrl + Z` | Deshacer último borrado de frecuentes |
| **Clic derecho** | Menú contextual (variantes rápidas, editar emoji/keywords, quitar o vaciar frecuentes) |
| Botón `⚡` | Compilar `data/emojis.txt` a `data/emojis.cache.json` y recargar |
| Botón `↻` | Recargar `data/emojis.txt` en memoria |
| `Esc` | Cerrar modal / popover / menú / ocultar overlay |
| Botón `×` | Cerrar la aplicación por completo |

---

## 📁 Estructura del Proyecto

```text
cli-emoji/
├── Cargo.toml                  # Dependencias Rust (gpui, windows, flume, serde, unicode)
├── data/
│   ├── emojis.txt              # Base editable: emoji:keyword1,keyword2,...
│   ├── fonts/emoji-fallback.ttf # Fallback OpenMoji COLRv0 (Unicode 17.0) para glifos no presentes en Windows
│   └── missing.txt             # Auxiliar de emojis faltantes
├── scripts/                    # Scripts utilitarios para inicio de Windows y mantenimiento de emojis.txt
│   ├── install-startup.ps1     # Configura/desinstala el arranque automático en shell:startup
│   ├── build-data.js
│   ├── fill-all-variants.js
│   ├── fill-restante.js
│   ├── mejoras.txt
│   └── update_emojis.js
└── src/
    ├── main.rs                 # Arranque, instancia única, ventana GPUI y puente de hotkeys
    ├── core/
    │   ├── data.rs             # Carga/CRUD de emojis.txt, variantes Fitzpatrick y caché JSON
    │   ├── search.rs           # Normalización NFD, ranking ponderado y caché LRU
    │   └── recents.rs          # Historial MRU (compatible con recent-emojis.json)
    ├── platform/
    │   └── win32.rs            # Mutex, RegisterHotKey, foco HWND, multi-monitor y SendInput Unicode
    └── ui/
        ├── theme.rs            # Paleta oscura estilo Discord y dimensiones
        ├── icons.rs            # Iconos SVG vectoriales embebidos en el binario
        ├── fonts.rs            # Soporte Segoe UI Emoji + fallback OpenMoji COLRv0 (Unicode 17.0)
        ├── text_input.rs       # Input nativo GPUI (EntityInputHandler + IME / Win+.)
        ├── modal.rs            # Modal CRUD de emojis y chips de palabras clave
        └── app.rs              # Vista principal (categorías, grid virtualizado 9 col, barra inferior y variantes)
```

---

## Licencia

ISC
