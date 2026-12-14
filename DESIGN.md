---
name: MBS
description: Material Glass reversible, aplicaciones nativas y personalización de ventanas.
---

# Diseño de MBS

## Alcance vigente

El usuario aprobó mosaico, separación, esquinas y profundidad. Su corrección más reciente autoriza Glass dentro de las superficies de las aplicaciones, tarjetas y hovers; exige contraste claro/oscuro, regreso fiable a Nativo y adaptación de Ajustes a ventanas pequeñas. También solicita las opciones de MBS en tarjetas como las de Barra de tareas. Esta autorización sustituye la regla anterior que prohibía materializar los interiores en Glass.

La instrucción del 29 de octubre añade un tema único controlado desde Ajustes, cabeceras más bajas y controles de ventana compartidos con la cápsula de la referencia del usuario. Estos cambios de tema y marco se aplican tanto en Nativo como en Glass; el resto de los interiores aprobados se conserva.

## Nativo

Nativo devuelve exactamente los colores originales de la paleta clara u oscura, incluso su alfa. Conserva la composición, fuentes e iconos interiores de las aplicaciones. Ajustes mantiene título17/encabezado25, lateral224–260 o rail64 y círculos de color. Explorador conserva navegación48/comandos42, lateral174/206 y accesos rápidos pastel. Ambas barras de título pasan a40 unidades lógicas mediante `crate::mbs::TITLE_BAR_HEIGHT`. No imponer fuentes ni un rediseño global.

## Tema del sistema

Ajustes → Personalización → Colores controla el tema claro u oscuro del sistema. Todas las ventanas existentes y nuevas del Explorador consultan esa preferencia canónica al pintar; no guardan un modo oscuro propio ni ofrecen un interruptor independiente. La estimación de luminosidad de las ventanas para los materiales del escritorio sigue el mismo tema global.

## Cabeceras y controles compartidos

`src/mbs/chrome.rs` define los controles de minimizar, maximizar/restaurar y cerrar. La cabecera compartida mide40 y la cápsula114×30, centrada verticalmente y separada12 del borde derecho. Las apps integran ese componente para conservar el mismo aspecto y comportamiento.

Los glifos siguen la referencia: menos y cruz con trazos redondeados, maximizar con cuadrado sólido y restaurar con dos formas superpuestas. Se mantienen contraste, hover, foco de teclado y nombres accesibles. El cambio afecta al marco de ventana; no sustituye la iconografía interior de las aplicaciones.

## Glass

Nombre visible: Glass; icono Phosphor DROP, legible tanto seleccionado como en reposo. El fondo procede del wallpaper real reducido a192×108 y difuminado con sigma7; no representa desenfoque de otras ventanas.

Cada superficie muestrea esa textura de forma independiente antes de aplicar su tinte. Esto evita que la opacidad de tarjetas anidadas se acumule hasta parecer sólida. Shell, lateral, contenido, controles y hover tienen tintes distintos y material translúcido. Acceso rápido del Explorador es una excepción solicitada: tarjetas y chips opacos, sin volver a pintar el wallpaper dentro de ellos. Los textos son opacos y los bordes tienen contraste moderado. Se preservan colores semánticos de iconos, muestras de color, miniaturas y selecciones de acento. Los hovers usan el mismo material y una variación de tinte, no un gris sólido ajeno.

## Personalización MBS

Panel con selector Nativo/Glass, vista previa de cuatro ventanas sobre wallpaper real y tarjetas individuales para separación, esquinas, profundidad, opacidad de Glass y pantalla completa. El valor numérico de cada slider sigue siendo editable. Los controles se apilan en anchos pequeños y conservan foco visible. Guardado con estado de error/reintento; restablecimiento disponible.

La configuración canónica se lee cada frame. No mantener borradores por ventana que puedan sobrescribir cambios de otra instancia. El cambio se aplica en vivo; se persiste al terminar el ajuste o al hacer una selección. Archivo LOCALAPPDATA/MBS/appearance.conf.

## Adaptación

La disposición del escritorio sigue la referencia Huawei con casillas cuadradas.96 es el lado de referencia: se ajusta un único lado común para ambos ejes y el sobrante se reparte uniformemente entre casillas dentro de cada eje. La primera casilla conserva el margen inicial12; la última columna y fila alcanzan el límite derecho/inferior del área útil, hasta la reserva real de la barra de tareas, sin acumular franjas vacías. Iconos38×38 (barra28), selección80×80 y nombres11.5 con ancho máximo80 y elipsis por píxeles. Dibujo, arrastre, conversión a casilla y cajones comparten el mismo origen, lado e intervalos. Se conservan las coordenadas lógicas preferidas; las proyecciones temporales no sobrescriben los grupos manuales. Los cajones mantienen superficies cuadradas en sus huellas2×2/1×1 y3×3.

Los vídeos usan Media Foundation de Windows, decodificación a RGB32 y presentación sincronizada con las marcas de tiempo originales. El lector solicita conversión avanzada y transformaciones por hardware según la compatibilidad del códec y del controlador. GIF y HTML usan WebView2.

Al soltar un icono sobre otro, el escritorio ofrece «Abrir» o «Abrir con…», «Crear cajón» y «Cancelar». Al soltar sobre un cajón existente, la selección entra directamente. Dentro del cajón, arrastrar sobre otra app cambia el orden. Soltar fuera coloca la app en la casilla libre más cercana del escritorio, la selecciona y cierra el cajón. Si ya no queda espacio, la app sigue dentro. Las apps externas conservan una referencia en MBS y Supr solo quita esa referencia.

Los iconos del cajón muestran la misma selección azul del escritorio al pulsarlos o arrastrarlos. Pasar el cursor por un icono deja el fondo intacto. El botón «+» conserva su resaltado y la «×» usa un círculo rojo apagado con el símbolo blanco al pasar el cursor.

Los accesos de aplicaciones comparten una forma de cuadrado suavizado tipo Huawei, aplicada una sola vez al cargar su textura. Los mosaicos opacos conservan sus colores y reciben esquinas continuas; Brave, Chrome, Edge y otros navegadores reconocidos, además de ChatGPT, usan respaldo blanco para sus logotipos flotantes. Los dibujos transparentes o de personajes conservan su silueta original; VirtualBox queda explícitamente intacto. No modifica carpetas, documentos, imágenes fuente, tamaño38 del escritorio ni posiciones. Escritorio, cajones y barra obtienen el mismo icono desde la carga común.

Los cajones del escritorio conservan 2×2 casillas cerrados, o 1×1 al reducirlos. Tocar cualquier parte de la miniatura abre el cajón: se expande desde su propia casilla a 3×3, conservando el borde derecho/inferior si no cabe crecer hacia fuera. No se traslada al centro ni reordena los iconos vecinos. La cuadrícula abierta mantiene tres columnas y tres filas visibles, con scroll para más miembros; título17 y controles26. Usa exactamente paint_system_material y material_ink del shell: Glass no tiene un tinte opaco propio ni una imagen desenfocada forzada. El fondo local reutiliza la textura viva del wallpaper para ocultar accesos cubiertos sin mezclar controles. Apertura240ms y cierre160ms, ease-out cúbico, geometría continua e inversión desde el progreso actual; la capa y la barrera de entrada permanecen hasta terminar la salida. El radio interpola de23 (o16 compacto) a28, con sombra desplazada5/blur16 al abrir. Phosphor usa familia proporcional. SQLite conserva nombres, orden, posiciones y referencias a archivos.

Fondo conserva la galería y añade importados más una última casilla «Agregar», signo más y sin descripción adicional. wallpapers.sqlite guarda selección y rutas originales, sin copiar archivos. HTML solo se agrega aquí; CSS/JS relativos se cargan desde su carpeta. GIF y HTML usan WebView2 con controlador de composición en hilo STA y captura de su propio Visual a BGRA por Direct3D11, sin JPEG por fotograma; MP4 usa Media Foundation y sus marcas de tiempo originales. Ambos mantienen un único fotograma pendiente y actualizan la textura ya asignada sin recrearla por fotograma; Glass se actualiza como máximo dos veces por segundo. Vídeos silenciosos en bucle, pausa al minimizar y recarga al reeleccionar el fondo importado.

La galería conserva un póster estático en memoria para cada vídeo/GIF/HTML visible y comparte un solo reproductor para las tarjetas. Genera pósteres de forma secuencial; al pasar el cursor, ejecuta únicamente esa tarjeta y al salir recupera el póster. Las vistas HTML reciben movimiento para hover/paralaje, pero nunca botones ni rueda: hacer clic selecciona el fondo. Al cerrar o abandonar Fondo, cancela el reproductor. No copia medios ni crea archivos de miniaturas. El HTML del escritorio sí recibe eventos nativos del ratón en el área libre, con bloqueo sobre iconos, cajones, ventanas y shell. La selección por marco conserva el arrastre normal también sobre HTML, sin teclas adicionales. Un clic corto interactúa con el fondo; un arrastre de selección cancela el clic HTML y conserva su movimiento de hover.

Ajustes no fuerza un lienzo mínimo de540px ni scroll horizontal. Las páginas usan el ancho disponible, las tarjetas genéricas pasan a una columna y los listados usan scroll vertical. Los controles de Colores se compactan cuando falta espacio.

La geometría compartida de `desktop/shelf_layout.rs` sitúa barra, asistente, bandeja y música sobre el borde seleccionado, sin superponer grupos. Inicio se centra a lo largo de ese borde y abre hacia el interior del escritorio; sus límites y los de las miniaturas se ajustan al espacio disponible. La activación automática con apps maximizadas también sigue ese borde. Music System permanece disponible en barras laterales.

El área de iconos reserva el borde completo de la barra, incluso oculta. La distribución guarda casillas lógicas por ruta, independientes de la posición en píxeles y del borde de la barra. Mantener los grupos y huecos que organiza el usuario; reservar primero las casillas existentes y colocar archivos nuevos en el primer hueco disponible. Al reducir el área, recolocar temporalmente las casillas que quedan fuera sin sobrescribir sus preferencias; al ampliarla, recuperar sus lugares. Solo un arrastre confirmado actualiza las preferencias de los iconos movidos. La distribución se guarda de forma atómica en LOCALAPPDATA/MBS/desktop-layout.bin, respetando MBS_CONFIG_DIR, y los primeros fotogramas sin inventario no borran el guardado.

Las barras con muchas apps muestran casillas completas y permiten recorrerlas mediante rueda y flechas. En Inicio pequeño, la navegación lateral pasa a iconos con ayudas y las secciones usan desplazamiento vertical, conservando lugares, ajustes y energía.

Evitar reconstruir la lista visual de apps durante cada consulta de geometría: usar una instantánea por fotograma. La cuadrícula solo proyecta las casillas cuando cambia su área o llega un inventario; el orden de ese inventario no cambia la distribución. Posponer su recepción durante un arrastre. Un error de lectura del escritorio conserva el inventario anterior. Guardar solo al cambiar la distribución, sin escribir por cada fotograma de redimensionado. En reposo, el temporizador periódico baja a250ms; entrada y animaciones conservan la frecuencia configurada, y la tarjeta de música en reproducción solicita hasta30Hz. Las peticiones específicas de egui/ventanas siguen activas.

Verificación3dic2026:102 pruebas correctas, compilación y formato sin avisos, diez capturas `shelf-*.png` con datos explícitos de revisión. Cubren cuatro bordes, barra completa/píldoras,640×480, orientación vertical y muchas apps. La instrumentación registró una reconstrucción de apps por fotograma frente a tres antes, y4.31Hz observados en la escena de reposo. La media de CPU de `update` en la escena de comparación pasó de0.4306 a0.4575ms; no atribuir una reducción de tiempo por fotograma a este cambio. La mejora de reposo procede de evitar repintado continuo y trabajo redundante.

Distribución persistente3dic2026:113 pruebas correctas, incluidas ocho de distribución y tres de almacenamiento. Cinco capturas `desktop-layout-*.png` comprueban grupos separados y huecos manuales con cuatro bordes y480×720. La prueba de reinicio reproduce los primeros fotogramas vacíos antes de recibir el inventario. El guardado no cambia al proyectar otro tamaño. Los casos visuales tienen menos iconos que casillas; no redefinen el desbordamiento de un escritorio cuya cantidad de iconos excede la capacidad total de la ventana.

## Geometría

MBS conserva las celdas lógicas. presentation_rect aplica separación solo a la presentación. Valores iniciales: separación8, radio10, profundidad45%, opacidad86%. Rangos:0–20,0–20,0–100%,70–98%. Maximizado sin separación/radio. F11 alterna pantalla completa.

## Verificación

Verificar interacción Nativo→Glass→Nativo, sincronización claro→oscuro→claro en varias ventanas existentes, ausencia del interruptor de tema del Explorador y acciones de la cápsula compartida. Comprobar ambos materiales, ventanas pequeñas y mosaico de cuatro apps. Mantener las comprobaciones de persistencia, colores originales y contraste de texto de al menos4.5:1 contra fondos blancos/negros en los extremos de opacidad. Evidencia de la aplicación real en `.impeccable/review`.

Revisión29oct2026: 57 pruebas correctas, incluidas transición global claro→oscuro→claro con dos Exploradores existentes y controles reales minimizar/maximizar/restaurar/cerrar en ambos materiales. Siete capturas chrome-*.png y revisión independiente sin bloqueos.


## Iconos y vistas previas por ventana

La corrección vigente del usuario exige iconos legibles en ambos temas y materiales. Explorador conserva sus colores semánticos y ajusta la luminosidad de los glifos por tema. Los chips tienen base opaca y contraste mínimo4.5:1 entre glifo y chip; el mismo tono legible se usa en lateral, listas y cuadrícula. Las tarjetas de Acceso rápido usan un relleno local opaco, también en hover, para impedir que el wallpaper se vea directamente dentro de ellas. Glass sigue en el resto de superficies aprobadas.

La miniatura de una ventana del sistema debe contener solo el dibujo de esa ventana. No recortar la pantalla compuesta: una app superpuesta no pertenece a la miniatura de la app inferior. Conservar la última vista propia al minimizar, separar las instancias y preservar la activación y cierre desde la tarjeta de la barra.

Verificación de iconos/miniaturas: 62 pruebas correctas y siete capturas de claro/oscuro, Nativo/Glass y ventanas superpuestas. Revisión independiente sin bloqueos. Evidencia: .impeccable/review/icons-*.png y preview-overlap-*.png.

## Submenú, música y notificaciones

El submenú detallado mide368×380 unidades lógicas como máximo. Su tamaño y colocación se limitan al espacio disponible junto a la barra, respetando el escalado de Windows y los cuatro lados. Los grupos se apilan cuando falta ancho; si falta altura, conservar los controles legibles y accesibles con scroll exclusivamente vertical. La vista ampliada de conectividad o procesos sustituye a la página anterior: Glass muestra el wallpaper, nunca los controles anteriores por debajo.

Music System identifica YouTube Music, Spotify y reproductores locales por su sesión y datos registrados de la app. Una app fijada solo es un acceso de apertura cuando está inactiva; no puede dar su identidad a audio de otra fuente. Excluir sesiones genéricas de navegador que no identifican un servicio musical, incluidos vídeos de Facebook. Los reproductores nativos usan una nota musical; vídeo o imagen explícitos de reproductores locales no entran en Music System. Pausa, siguiente, anterior y búsqueda usan la sesión cuya información aparece en la tarjeta. Los títulos se ajustan por ancho real, también con caracteres CJK.

Las PWA de Chrome/Edge pueden registrar un AUMID propio que `AppInfo` no resuelve. Consultar ese mismo identificador de sesión en `AppsFolder` mediante Shell para recuperar su nombre registrado; no descartar una PWA musical por ser del navegador. La asociación debe ser exacta por AUMID, sin inferir la fuente desde una ventana abierta, el título de la canción o una app fijada. Caché por identificador:60s para nombres verificados y10s para fallos, conservando el nombre anterior del mismo ID ante fallos transitorios.

Verificación de recuperación PWA2nov2026: la sesión real de YouTube Music en Chrome se reconoce con su AUMID y portada. Prueba del flujo de producción de reproducción/pausa correcta, con restauración del estado inicial. Captura real `music-pwa-live.png`; no usa snapshots simulados.87 pruebas correctas y compilación sin avisos.

Las fuentes de Windows se añaden al final de las familias de texto como respaldo Unicode; no sustituir la tipografía latina aprobada ni usar la familia de iconos para texto. Los mensajes de notificación se conservan en UTF-8/UTF-16 sin convertirlos a una página de códigos local. Esto aporta cobertura de caracteres; no introduce selector de idioma, traducción de mensajes ni composición RTL completa.

Notificaciones conserva círculo→píldora→tarjeta y su distribución. Contraer/cerrar usan controles circulares de32 con separación6 y estados hover/foco. Tocar el cuerpo expandido activa el destino registrado del toast; la lista también abre su app. Un URI del emisor permite abrir contenido concreto; sin él se activa la app correspondiente. Texto del mensaje y destino de apertura son datos separados.

Verificación30oct2026:79 pruebas correctas, compilación sin avisos y13 capturas finales de la app real en `.impeccable/review/shell-*.png`. Resolución/DPI y cuatro lados cubiertos por pruebas; capturas incluyen800×600 con scroll hasta los sliders, lateral estrecho,1080p, escritorio3K, página ampliada, notificaciones claras/oscuras y los tres orígenes musicales. Revisión independiente final sin bloqueos. Las capturas de música son fixtures explícitos; las llamadas reales a Windows se dirigen a la sesión retenida.

## Orden de capas y entrada

El clic derecho sobre el fondo de MBS abre un anillo completo de iconos. En un archivo, acceso o cajón abre un semicírculo junto al elemento. Cerca del borde derecho, el arco se refleja hacia el interior. Al pasar el puntero aparece el nombre de la acción a la derecha si hay espacio. Las opciones secundarias ocupan un segundo anillo con el mismo centro. Los submenús más profundos reutilizan esa banda con controles de regreso y paginación.

El resaltado recorre el camino más corto en el círculo y respeta los extremos del semicírculo. El icono activo crece levemente y la etiqueta acompaña el movimiento. Al cambiar de submenú, la banda anterior se desvanece mientras se despliega la siguiente. Las zonas de clic permanecen fijas durante las transiciones. Los anillos y la etiqueta comparten el tema y el color de acento de MBS.

«Aplicaciones» consulta las acciones que Windows ofrece para la selección actual. «Mostrar más opciones» incluye las acciones adicionales del sistema y de las aplicaciones. Los comandos de las extensiones pertenecen a la sesión que los enumeró. La acción se ejecuta al confirmar y el clic de cierre queda reservado al menú, incluso si hay un fondo HTML interactivo. Escape cierra el menú y la flecha izquierda vuelve al nivel anterior.

El cajón ampliado mantiene una subcapa explícita sobre `desktop-system-overlay`, también al ocultarlo y volverlo a abrir. En egui0.29, marcar dos capas con `move_to_top` conserva su orden relativo; la barrera de clics del shell no puede quedar delante de los controles del cajón. Leer el estado de los popups fuera de `Context::input`: esa transacción mantiene un bloqueo exclusivo y no permite reentrar a `Context::memory`.

Las páginas ampliadas de apps, controles rápidos y conectividad usan la misma paleta canónica que el resto del submenú. No introducir fondos claros ni flechas negras fijas en modo oscuro. Las filas conectadas conservan texto principal/secundario legible; los glifos sobre acentos personalizados eligen blanco o tinta oscura mediante contraste relativo. Glass conserva su alfa y el modo claro conserva su paleta.

La cuadrícula ampliada de seis controles se ajusta por ancho y alto, con cabecera de40 y margen inferior de12; su lado máximo pasa de88 a82. Las filas de conectividad independientes miden44 con separación7, dejando tres tarjetas completas en el panel habitual. Las listas ampliadas ajustan su área visible a filas completas en sus extremos; el desplazamiento continuo y el acceso al último elemento se conservan.

La entrada del escritorio recuerda quién recibió la pulsación hasta que se suelta. Las regiones visibles del shell, también durante el cierre animado, impiden iniciar selección o menú contextual detrás; sus huecos bloquean clics hacia apps cubiertas sin extender esa barrera al resto del escritorio. Un arrastre iniciado en el escritorio conserva su recorrido al cruzar un panel.

Verificación19nov2026:98 pruebas correctas y compilación sin avisos. Revisión visual acotada de submenús claros/oscuros, acentos personalizados claros y listas al principio/final. Confirmación independiente sin bloqueos tras corregir los fragmentos inferiores de filas y el glifo conectado de Bluetooth. Las capturas `submenu-*.png` usan datos explícitos de revisión; las pruebas de eventos reales comprueban aislamiento del gesto, clics de controles y funcionamiento fuera del panel.

El separador MBS se limita a los tramos expuestos del mosaico. Restar las áreas ocupadas por ventanas flotantes o maximizadas que estén por delante de las participantes del mosaico, respetando workspace, visibilidad, orden real de capas y transformación animada. La misma máscara se aplica al dibujo y a la zona de arrastre; nunca dejar un control invisible capturando input sobre otra app. Las ventanas que están detrás no ocultan el separador expuesto.

Las notificaciones emergentes se pintan después de apps y shell, en una `Area` superior dedicada con límites iguales a su geometría animada actual. En egui0.29 esa capa es `Order::Tooltip` con interacción habilitada explícitamente. Mantener clics de abrir/contraer/cerrar; fuera de la notificación, los controles de las apps reciben sus clics. No pintarlas dentro de la capa del panel de escritorio ni ampliar su zona interactiva a toda la pantalla. La composición y el material visual aprobados se conservan.

Verificación2nov2026:87 pruebas correctas y compilación sin avisos. Cuatro capturas `layers-*.png` de Nativo/Glass, claro/oscuro y notificación contraída/expandida con Explorador delante de Ajustes en mosaico. Pruebas reales de clic/arrastre verifican que la notificación esté delante, no bloquee fuera de su tarjeta y el divisor conserve arrastre únicamente en sus tramos expuestos. Pruebas del orden de Areas cubren ventanas flotantes/maximizadas detrás y delante del mosaico.
