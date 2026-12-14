# MBS

El escritorio permite cajones con el material del sistema, tamaños cerrados 2×2 y 1×1, nombre y orden guardados, sin mover archivos. Al abrirse, se expanden en su lugar a 3×3 con animaciones de entrada y salida. Fondo admite imágenes, GIF, vídeo MP4 y HTML con CSS/JS; mantiene una casilla final «Agregar», única entrada para HTML. Guarda rutas originales sin duplicar los archivos.

Al soltar un icono sobre otro, se elige abrir o crear cajón; sobre un cajón existente, agregar. Los vídeos se reproducen con Media Foundation y los tiempos originales del archivo, sin capturar ni decodificar JPEG entre fotogramas. Los HTML del escritorio reciben clics sobre el fondo libre y se componen sin JPEG. La galería muestra pósteres reales de vídeo/HTML; la tarjeta bajo el cursor se activa y conserva sus clics para seleccionar el fondo.

<!-- impeccable:product-schema 1 -->

La cuadrícula del escritorio conserva casillas cuadradas y aprovecha el área útil hasta la barra de tareas, distribuyendo el espacio entre ellas y conservando la organización manual.

## Platform

Escritorio para Windows, implementado en Rust con eframe/egui 0.29.1.

## Product Purpose

MBS presenta un entorno de escritorio con ventanas, mosaico, espacios de trabajo, Explorador y Ajustes. El usuario quiere que se perciba como un sistema de escritorio cuidado y que sea completamente personalizable.

## Capabilities and Constraints

- Conservar la navegación de archivos, la búsqueda, los controles de ventana, los atajos y los espacios de trabajo existentes.
- Personalización → MBS debe ofrecer ambos acabados solicitados: Nativo y Glass.
- Permitir ajustar separación del mosaico, esquinas, profundidad y opacidad de Glass, con preferencias locales que sobrevivan al reinicio.
- La geometría lógica del mosaico conserva el reparto y los límites mínimos; la separación se aplica a su presentación.
- Nativo conserva el diseño interno original de Ajustes y Explorador. Glass aplica material translúcido a superficies, tarjetas y hovers con contraste claro/oscuro y debe volver a Nativo sin estilos residuales. El usuario autoriza rediseñar el panel MBS en tarjetas y corregir el desbordamiento de Ajustes pequeño.
- Los controles y el contenido se expresan en español. Los datos de archivos proceden del equipo.
- El tema claro/oscuro se controla únicamente desde Ajustes y se refleja en todas las ventanas del Explorador, existentes y nuevas. El Explorador no ofrece un modo oscuro independiente.
- MBS comparte la cabecera de40 unidades lógicas y los controles de ventana en una cápsula114×30, con margen derecho12, siguiendo la referencia del usuario. La navegación de48 y los comandos de42 del Explorador se conservan.

## Brand Commitments

Nombre: MBS. El usuario aprobó el mosaico con cuatro ventanas, su separación y sus efectos. Los diseños internos de las aplicaciones anteriores a ese cambio se conservan.

## Evidence on Hand

La captura inicial muestra los diseños originales de Ajustes y Explorador. La corrección explícita del usuario aprueba el nuevo mosaico de MBS y rechaza los cambios internos de las aplicaciones. El código y el historial local anterior al rediseño son la fuente de restauración.

La solicitud vigente exige el nombre Glass, su icono legible en Colores, tarjetas y hovers con material real, controles MBS en tarjetas como Barra de tareas y Ajustes sin scroll horizontal.

La referencia del 29 de octubre autoriza unificar el tema del sistema y reducir las cabeceras. La última imagen define los botones de ventana: menos y cruz con extremos redondeados, cuadrado sólido para maximizar y formas superpuestas para restaurar, agrupados en una cápsula. Este componente se comparte desde MBS para todas las aplicaciones integradas.

- Acceso rápido del Explorador: tarjetas/chips opacos y glifos legibles en claro/oscuro, incluidos Glass y hover.
- Las miniaturas de la barra para ventanas propias muestran únicamente la app correspondiente, aunque otras ventanas la cubran; al minimizar conservan su contenido.
- Submenú detallado compacto y adaptable al espacio libre junto a la barra en cualquiera de sus cuatro lados. Mantener todos los controles accesibles mediante desplazamiento vertical si falta altura.
- Music System distingue servicios de música y reproducción local por la identidad real de su sesión. Excluir audio ajeno de navegadores; sus controles actúan exclusivamente sobre la fuente mostrada.
- Las apps web de música instaladas en Chrome/Edge también se reconocen por su AUMID registrado en AppsFolder cuando AppInfo no lo resuelve. Mantener la exclusión del audio genérico de otras páginas.
- Texto Unicode en notificaciones, música y aplicaciones mediante fuentes de respaldo del sistema, conservando la tipografía habitual. Esto no implica traducir automáticamente los textos del emisor.
- Conservar la composición animada de las notificaciones, con botones redondos y apertura de la app/destino del aviso al tocar su cuerpo expandido.
- El separador MBS respeta las apps que están delante: no pinta ni captura input en tramos cubiertos. Las notificaciones emergentes tienen una capa superior propia, limitada a su tarjeta, sobre apps y menús del escritorio.
- Las vistas ampliadas del submenú comparten la paleta del sistema, incluidas tarjetas, flechas y redes conectadas. Los controles con fondo de acento eligen tinta legible también con colores personalizados claros.
- Las cuadrículas y listas de conectividad conservan márgenes interiores y filas completas al principio/final del desplazamiento. Un gesto iniciado sobre el shell no selecciona el escritorio ni activa una app situada detrás.
- El borde elegido para la barra también gobierna bandeja, asistente, Music System, menú Inicio, miniaturas y espacio libre para los iconos. En pantallas pequeñas, las apps de la barra se recorren con rueda o flechas, conservando sus controles.
- Los iconos del escritorio conservan las casillas y los grupos que organiza el usuario al mover la barra, cambiar el tamaño y reiniciar MBS. Las posiciones temporales por falta de espacio no reemplazan ese orden; los archivos nuevos ocupan casillas libres sin desplazar los existentes.
