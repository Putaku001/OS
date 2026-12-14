# Percival Core

Orquestador de telemetría y supervisor de Stellar para la sesión interactiva de Windows. MBS lo inicia automáticamente y lo cierra al salir si lo lanzó. Si Percival ya está activo, MBS se conecta a esa instancia y respeta su ciclo de vida.

## Arranque

Para diagnosticar el servicio de forma independiente en desarrollo, ejecuta estos comandos en PowerShell desde la raíz del repositorio, antes de abrir MBS.

```powershell
cargo build --locked
.\target\debug\percival-core.exe
```

Pulsa **Win + Ctrl** en cualquier orden, con cualquiera de las teclas izquierdas o derechas. Al soltar la primera tecla, la consola muestra `[Percival] Overlay ACTIVADO` y MBS presenta la barra y el recuadro en su propia ventana. El estado pasa de `idle` a `warming_up` y luego a `active`. Se obtiene una muestra por segundo tras inicializar los contadores. Suelta ambas teclas y repite el gesto para pausar y borrar la última muestra. La consola muestra `[Percival] Overlay DESACTIVADO`. La salida con **Ctrl + C** libera el hook y los objetos IPC.

Desde una segunda consola en la raíz puedes consultar el estado, solicitar un cambio o cerrar el anfitrión. La compilación de producción utiliza el subsistema gráfico y omite los mensajes del atajo.

```powershell
.\target\debug\percival-core.exe status
.\target\debug\percival-core.exe toggle
.\target\debug\percival-core.exe stellar
.\target\debug\percival-core.exe percival
.\target\debug\percival-core.exe stop
```

Para separar los procesos, ejecuta `percival-core.exe daemon` en una consola y `percival-core.exe hook` en otra dentro de la misma sesión. El atajo se retira cuando el demonio termina. Ctrl + C en el proceso `hook` solo detiene el atajo. Se admite un demonio y un receptor del atajo por instancia. Para pruebas aisladas, define la misma variable `PERCIVAL_INSTANCE` en cada consola antes de iniciar. El valor predeterminado es `main`.

## Integración con un host Rust

El cliente se puede usar desde un proceso distinto al demonio. El siguiente ejemplo presupone un consumidor ubicado junto a la carpeta `percival-core`.

```toml
[dependencies]
percival-core = { path = "../percival-core", default-features = false }
```

```rust
use percival_core::Client;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let client = Client::connect()?;
    let state = client.status()?;
    println!("{:?} · revisión {}", state.phase, state.revision);
    if let Some(data) = state.metrics {
        println!("CPU {:.1}% · RAM {} MiB", data.cpu_percent, data.used_memory_bytes / 1048576);
    }
    Ok(())
}
```

`Client::toggle()` y `Client::stop()` entregan solicitudes asíncronas. Si el demonio se reinicia, abre un cliente nuevo. El acceso al mutex tiene un límite de 500 ms.

Para una interfaz, `Observer::open()` devuelve un observador y un control. Ejecuta `observer.run(callback)` en un hilo dedicado y conserva el control en la interfaz. El callback recibe `Some(snapshot)` cuando hay datos o se inicia el muestreo y `None` cuando debe ocultar los paneles. El hilo espera eventos incluso si el demonio arranca después o se reinicia. El método `control.pause()` solicita una pausa. Al liberar el control, el hilo se despierta y termina.

MBS usa `observer.run_ui(callback)` para recibir también los cambios de entorno cuando la telemetría está en pausa. El control `set_stellar(true)` solicita el arranque y `set_stellar(false)` solicita el regreso. Los latidos del simulador nunca se envían al hilo de dibujo.

## Componentes

| Módulo | Responsabilidad |
| --- | --- |
| `chord.rs` | Reconocer Win y Ctrl de ambos lados, ignorar las repeticiones y cancelar el gesto ante una tercera tecla. |
| `hook.rs` | Registrar `WH_KEYBOARD_LL`, procesar la cola del hilo y retirar el hook por RAII. |
| `ipc.rs` | Reservar una instancia y administrar las solicitudes de alternar, pausar y salir. |
| `updates.rs` | Avisar a la interfaz por evento y detectar el cierre inesperado del demonio. |
| `shared.rs` | Publicar una instantánea en memoria compartida de Windows con un mutex entre procesos. |
| `runtime.rs` | Separar la espera de IPC del muestreo y descartar resultados de activaciones canceladas. |
| `telemetry.rs` | Preparar contadores con `sysinfo` y validar CPU y RAM del host, sin enumerar aplicaciones. |
| `telemetry/gpu.rs`, `telemetry/display.rs` | Medir el motor de GPU más ocupado con PDH y el refresco del monitor activo con GDI y DWM. |
| `stellar.rs`, `stellar/supervisor.rs` | Crear un canal por lanzamiento, confirmar el arranque, comprobar latidos y detener el proceso hijo. |
| `lib.rs`, `main.rs` | Exponer el cliente, conectar los hilos y gestionar la consola. |

### Contrato IPC v1

Los nombres comienzan por `Local\Percival.v1.<instancia>.` y emplean los permisos predeterminados de Windows para el proceso creador. Están destinados a aplicaciones de confianza de la misma sesión. El host no instala servicios ni modifica el inicio automático.

| Sufijo | Objeto |
| --- | --- |
| `daemon`, `hook` | Mutex que reservan los roles durante su vida útil. |
| `toggle.<pid>` | Semáforo con capacidad de 64 solicitudes. Cada liberación alterna una vez. |
| `pause.<pid>` | Evento de reinicio automático para pausar desde la barra de MBS. Si ya está en pausa se ignora. |
| `stellar.<pid>`, `percival.<pid>` | Eventos de reinicio automático para seleccionar el entorno de destino. |
| `changed` | Evento de reinicio automático que se señala tras publicar cada revisión. Admite un observador de MBS por instancia. |
| `stop.<pid>` | Evento de reinicio manual para terminar los procesos. |
| `state`, `lock` | Mapeo de 4096 bytes respaldado por el sistema y mutex de acceso. |

Para leer desde otro lenguaje, abre el mapa en modo de lectura, adquiere `lock`, copia la página y libera el mutex. Los bytes 0 a 3 son `PCV1`. Los siguientes cuatro contienen el largo de la carga como `u32` en orden little-endian. Los bytes a partir del offset 8 contienen un JSON UTF-8 de hasta 4088 bytes. Descarta una cabecera inválida o una lectura con mutex abandonado.

El JSON contiene `pid`, `environment`, `stellar_pid`, `phase`, `revision`, `sampled_at_ms` en milisegundos desde Unix, `metrics` y `error`. En `active` se publican `cpu_percent`, `logical_cpus`, `used_memory_bytes`, `total_memory_bytes`, `gpu_percent` y `refresh_hz`. Los contadores opcionales sin datos válidos son nulos. El campo `fps` se reserva para una fuente de fotogramas de aplicación. En `idle`, `warming_up`, `fault` y `stopping` las métricas y la fecha son nulas.

### Sesión del simulador

Al pasar de `percival` a `starting`, el supervisor genera un GUID, crea un mapa y dos eventos bajo `Local\Percival.Stellar.v1.<pid>.<guid>` e inicia el ejecutable hermano. En el mapa `pulse`, el primer entero de 32 bits identifica al hijo y el segundo indica la secuencia de latidos. El primer incremento válido acompañado de `changed` equivale a LISTO y confirma `stellar`. El hijo avisa cada 500 ms. El supervisor comprueba el estado cada 200 ms mientras existe el hijo. Ocho segundos sin arranque, tres segundos sin avance de la secuencia o una salida inesperada producen `crashed`.

Para volver al escritorio, el supervisor publica `stopping`, señala `stop` y espera la salida antes de publicar `percival`. Tras 1,5 segundos sin respuesta, limita el cierre forzado al proceso hijo de esa sesión. Cuando MBS inicia el demonio, este vigila también la vida de MBS. El simulador vigila la de su supervisor.

## Teclado y pantalla completa

El [hook de bajo nivel de Windows](https://learn.microsoft.com/en-us/windows/win32/winmsg/lowlevelkeyboardproc) observa el escritorio interactivo incluso con otra aplicación en primer plano. Procesa los modificadores en un hilo con cola de mensajes. Las pulsaciones marcadas como inyectadas se descartan. Otra tecla pulsada durante el gesto cancela la acción para respetar atajos como Win + Ctrl + D. Las pulsaciones continúan por la cadena de Windows, por lo que el juego y el sistema conservan su comportamiento nativo. El IPC recibe solo la solicitud de alternar.

El modo de pantalla completa no cambia el registro. La detección depende de que Windows entregue la combinación. Un teclado en modo juego que deshabilite Win, un escritorio seguro o una aplicación que bloquee la combinación pueden impedirla. En ese caso sigue disponible `toggle`. El programa permanece fuera del proceso del juego.

## Verificación

```powershell
cargo build --locked
cargo fmt --check -p percival-core -p stellar-mock
cargo clippy --locked -p percival-core -p stellar-mock --all-targets -- -D warnings
cargo test --locked -p percival-core -p stellar-mock -- --include-ignored
```

El último comando incluye el registro temporal del atajo real en el escritorio interactivo. La prueba de encaminamiento usa la cola privada del hilo de prueba y no genera pulsaciones en la sesión.
