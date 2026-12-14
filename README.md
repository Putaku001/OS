# Rime OS · MBS, Percival y Stellar Mock

MBS es un entorno de escritorio para Windows desarrollado en Rust con eframe y egui. Integra un explorador de archivos, un gestor de ventanas en mosaico y ajustes de apariencia con temas claro y oscuro.

El escritorio permite agrupar accesos en cajones, usar menús radiales y elegir fondos de imagen, GIF, MP4 o HTML interactivo. El panel rápido incluye controles de Wi-Fi y Bluetooth.

## Ejecutar en Windows

Instala Rust estable 1.95 o posterior con la cadena MSVC, las herramientas de compilación de Visual Studio para C++ y el SDK de Windows. Los fondos HTML utilizan el entorno de ejecución de Microsoft Edge WebView2.

Desde PowerShell, clona el repositorio y ejecuta MBS.

```powershell
git clone https://github.com/Putaku001/OS.git
Set-Location OS
cargo build --release --locked
.\target\release\escritorio_sim.exe
```

Conserva juntos los tres ejecutables de `target\release`. MBS busca los otros dos en su propia carpeta. Los iconos de `assets/` y los fondos de `fondo/` se integran al compilar.

| Ejecutable | Responsabilidad |
| --- | --- |
| `escritorio_sim.exe` | Escritorio MBS, selector, transición y telemetría visual. |
| `percival-core.exe` | Atajo global, telemetría y supervisión del segundo entorno. |
| `stellar-mock.exe` | Simulación del arranque, actividad y apagado de Stellar. Percival le proporciona un canal privado en cada lanzamiento. |

MBS inicia [Percival Core](percival-core/README.md) en segundo plano si hace falta. Al salir, MBS cierra únicamente el demonio que inició. Si lanzaste una versión anterior por separado, ciérrala antes de usar la versión nueva.

## Cambiar de entorno

Pulsa el anillo a la izquierda de **Buscar**. El arco derecho con el planeta inicia Stellar. Al recibir la confirmación de arranque, MBS presenta un plano con reloj y fecha. Pulsa el anillo de nuevo y elige el arco superior con el pulso para cerrar el simulador y recuperar el escritorio. Puedes cerrar el selector con **Esc**.

Si el simulador se cierra o deja de enviar latidos, elige **Reiniciar Stellar** para crear una sesión nueva o **Apagar / Volver a Percival** para regresar al escritorio.

## Telemetría

Pulsa **Win + Ctrl** y suelta una de las teclas. Verás una barra flotante y un recuadro con CPU, RAM, GPU y la frecuencia en Hz de la pantalla de la ventana activa. Los Hz indican el modo de pantalla. Los FPS de un juego pueden ser distintos. El porcentaje de GPU corresponde al motor físico más ocupado, obtenido de los contadores de Windows. Un guion indica que el controlador todavía no ofrece una medición válida.

El botón de las esquinas mueve el recuadro. Suelta las dos teclas y repite el gesto o pulsa la **×** para ocultar ambos paneles y detener el muestreo. La supervisión de Stellar funciona aunque la telemetría esté apagada.

## Desarrollo y pruebas

Desde la raíz, compila los tres binarios de depuración antes de usar `cargo run` o las pruebas de integración.

```powershell
cargo build --locked
cargo test --locked
cargo test --locked -- --include-ignored
cargo run --locked
```

Las pruebas con `--include-ignored` necesitan una sesión interactiva de Windows. Incluyen registro temporal del atajo y simulaciones de cierre inesperado y pérdida de latidos en instancias aisladas.

## Fondos y preferencias

Para añadir un fondo HTML, abre **Ajustes → Personalización → Fondo → Agregar** y selecciona el archivo HTML. Conserva sus archivos CSS, JavaScript y demás recursos en las rutas que usa la página. MBS guarda la ruta del HTML y reproduce el fondo en segundo plano.

La distribución del escritorio, la apariencia y el catálogo de fondos se guardan en `%LOCALAPPDATA%\MBS`. Para probar con otra carpeta, define `MBS_CONFIG_DIR` antes de iniciar la aplicación.

Consulta [Producto](PRODUCT.md) y [Diseño](DESIGN.md) para conocer los criterios de interfaz y comportamiento.
