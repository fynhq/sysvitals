<p align="center">
  <img src="../logo/sysvitals_logo_1024.png" alt="SysVitals logo" width="160" />
</p>

# SysVitals

SysVitals es un monitor ligero de CPU / memoria / red para la barra de tareas de Windows y la barra de menús de macOS. Muestra porcentajes en vivo y velocidades de transferencia, sigue la fuente, el DPI y la apariencia clara/oscura del sistema, y abre un gráfico del historial de CPU / memoria al hacer clic.

La barra de estado está escrita en código nativo ligero y se mantiene pequeña: unos 10 MB en Windows 11, compilación release con la configuración predeterminada. Funciona en Windows 10 2004+ / 11 (x64, arm64) y macOS 14+ (Apple Silicon, Intel).

[English](../README.md) | [中文](README.zh.md) | [Русский](README.ru.md) | Español | [日本語](README.ja.md) | [한국어](README.ko.md) | [Français](README.fr.md) | [Português](README.pt.md) | [Deutsch](README.de.md) | [العربية](README.ar.md)

## Instalación

**Windows** — descarga `SysVitals_Windows_<arch>_v<version>_setup.exe` desde [Releases](https://github.com/fynhq/sysvitals/releases) y ejecútalo. El instalador instala por usuario en `%LOCALAPPDATA%\Programs\SysVitals` y no requiere permisos de administrador. El portable `..._portable.zip` se extrae en una única carpeta `SysVitals/` con dos ejecutables; ejecuta `SysVitals.exe` y mantén ambos archivos juntos. La compilación no está firmada: si aparece SmartScreen, elige **Más información → Ejecutar de todos modos**.

**macOS** — descarga el dmg, arrastra `SysVitals.app` a `/Applications` (o `~/Applications`) y abre la app, no los binarios dentro de `Contents/MacOS`. La compilación solo tiene firma ad-hoc, sin notarización; si macOS la bloquea, elimina el atributo de cuarentena:

```sh
xattr -d -r com.apple.quarantine /Applications/SysVitals.app
```

Usa la ruta real si está instalada en `~/Applications`; añade `sudo` si hay errores de permisos. SysVitals se ejecuta en la barra de menús sin icono en el Dock (la ventana de ajustes puede mostrar uno mientras está abierta).

**Actualización y desinstalación** — la configuración, el historial y los registros se guardan en `%APPDATA%\SysVitals` (Windows) y `~/Library/Application Support/SysVitals` (macOS), y se conservan entre actualizaciones. No hay actualización automática: ejecuta el nuevo setup de Windows sobre la instalación existente (o reemplaza la carpeta portable), o reemplaza la app de macOS y vuelve a ejecutar el comando de cuarentena. Para desinstalar, usa Configuración → Aplicaciones en Windows (o elimina la carpeta portable) y mueve la app a la Papelera en macOS; borra también la carpeta de datos para eliminar configuración, historial y registros. En macOS, desactiva primero Abrir al iniciar sesión.

## Uso

- Haz clic en el indicador para abrir el gráfico del historial de CPU / memoria; vuelve a hacer clic, haz clic fuera o pulsa Esc para cerrarlo. La ventana de configuración y el gráfico también se cierran con Ctrl+W / Ctrl+Q en Windows y Cmd+W / Cmd+Q en macOS.
- Haz clic derecho para el Administrador de tareas (Windows) o el Monitor de actividad (macOS), Configuración, Reiniciar y Salir.
- La configuración se guarda al instante. El idioma de la interfaz sigue al sistema en el primer inicio (con inglés como alternativa) y puede cambiarse en Configuración. Configura el intervalo de muestreo (1/2/3 s; 2 s por defecto), el diseño, los prefijos, el tema del indicador y el anclaje/margen de la barra de tareas de Windows; se admiten barras de tareas verticales.
- La configuración y el historial siguen la apariencia y el color de acento del sistema; el tema del indicador de Windows puede ser automático, claro u oscuro.
- Abrir al iniciar sesión está desactivado por defecto; en macOS, la primera activación puede requerir aprobación en **Ajustes del Sistema → General → Ítems de inicio y extensiones**.
- Los rangos del historial son 5 minutos, 1 hora, 1 día y 1 mes; los datos se conservan hasta un mes y los registros de más de 7 días se eliminan. El botón de copiar —o Ctrl+C en Windows / Cmd+C en macOS— exporta el rango visible como TSV con BOM UTF-8; las tasas de red solo se muestran en vivo. La retención del historial es un ajuste avanzado de `config.toml` (`history.retention_days`), no un control de la ventana de configuración.
- En Windows, cada barra de tareas visible tiene su propio indicador; activa «Mostrar la barra de tareas en todas las pantallas» para verlo en pantallas secundarias.
- Todos los datos permanecen en local; no hay telemetría, servicios en la nube ni cuentas.

## Compilar desde el código fuente

Requiere una toolchain estable de Rust (MSVC en Windows, herramientas de línea de comandos de Xcode en macOS). `cargo build` y `cargo test` cubren el núcleo multiplataforma:

```sh
cargo build
cargo test
cargo run -p sysvitals-core --example monitor
```

Los paquetes oficiales los compila CI. Para compilar un crate de plataforma en su SO nativo:

```sh
cargo build -p app-win
cargo build -p app-mac
cargo build -p app-panel
```

## Licencia

Publicado bajo la licencia MIT. Consulta [LICENSE](../LICENSE).
