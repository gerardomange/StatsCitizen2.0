# StatsCitizen 2.0: plan

Overlay modular de telemetría para Star Citizen. Rust nativo, liquid glass real, JetBrains Mono.
Investigación hecha el 27 de diciembre de 2026, con el juego en LIVE 5.0.0 (build 5.0.205.51942).

## 1. Qué vamos a hacer

Una app de Windows con dos partes:

1. **Overlay:** módulos de vidrio encima del juego. Cada uno se pone donde quieras, en cualquier monitor, y todo se prende o se apaga con una tecla.
2. **Centro de control:** una ventana para conectar, elegir módulos, armar perfiles, ver el historial y mandar acciones al juego.

Reglas del producto:

| Pediste | Cómo se cumple |
|---|---|
| Que se prenda y se apague | Hotkey global, icono en la bandeja y botón. Apagado de verdad: no captura ni dibuja nada |
| Módulos donde quieras | Modo edición: arrastrar, escalar, imán a bordes y a otros módulos, varios monitores |
| Liquid glass o nada | El vidrio refracta el juego que tiene detrás. Es la fase 0: si no queda bien, paramos y lo platicamos antes de construir lo demás |
| JetBrains Mono | Única fuente en toda la app, incluida en el ejecutable (licencia OFL 1.1) |
| Rust | Todo nativo, sin Electron, Tauri ni WebView |
| Tema por marca | Al subirte a una nave, la app arranca con el logo de su fabricante y toma su color |
| Stealth Mode | Un botón que manda solo la acción Stealth del juego (ver la parte 8) |
| Clean | Un dato principal por módulo. Sin marcos sci-fi, brillos ni adornos |

## 2. De dónde salen los datos

CIG publicó un [SDK oficial](https://github.com/cig-oss/starcitizen-sdk) y **está hecho en Rust**. Lo usamos fijado al tag `sc-5.0.5`, que tiene el mismo esquema que 5.0.4 y corrige la reconexión.

| Crate de CIG | Para qué |
|---|---|
| `sc-telemetry-client` | Conexión, passphrase, stream, reconexión y acciones |
| `sc-field-catalog` | Nombre, unidad, formato y límites de alerta de cada campo |
| `sc-telemetry-mock` | Juego falso para desarrollar y probar sin abrir Star Citizen |
| `sc-telemetry-proto` | Tipos generados del esquema |

- **Transporte:** gRPC local en `127.0.0.1:2942`, con passphrase, a unos 20 cuadros por segundo.
- **Interpolación:** el overlay suaviza agujas y barras entre cuadros. Los números muestran siempre el último valor real.
- **Tu PC:** la telemetría, las acciones y el debug info ya están activados, y el juego está escuchando en el 2942.

### Lo que la API sí da

| Grupo | Datos |
|---|---|
| Vuelo | Velocidad, altitud, radar altímetro, velocidad vertical, rumbo, G actual y pico, densidad atmosférica |
| Nave | Casco, escudos por cara, energía por sistema, 10 luces de advertencia, tren, VTOL, puertas, luces, master mode |
| Combustible | Hidrógeno, quantum, reserva y salida del boost |
| Quantum | Estado, spool, calibración, destino, ETA, distancia restante |
| Asistencias | 12 ajustes de IFCS |
| Armas | Grupo activo, armas listas, gimbal, decoys y noise |
| Piloto | Salud, oxígeno, hambre, sed, temperatura, pulso, intoxicación, saldo, CrimeStat |
| Entorno | Ubicación, jurisdicción, armisticio, temperatura, radiación, aire respirable, gravedad, presión |
| Misión | Contrato rastreado: objetivo actual, progreso y tiempo límite |
| Rendimiento | FPS, tiempos de CPU y GPU, VRAM, ping, pérdida de paquetes, FPS del servidor, shard |
| Eventos | Spawn, muerte, caído, respawn, entrar y salir de asiento |

### Lo que la API no da

Munición, misiles restantes, coordenadas, objetivo fijado, otros jugadores, carga, throttle y daño por componente. Ningún módulo va a fingir que los tiene. El force feedback está en el esquema, pero la documentación dice que todavía no se llena.

## 3. Qué ha hecho la comunidad y qué nos llevamos

| Proyecto | Lo mejor | Qué tomamos |
|---|---|---|
| [StarDeck](https://github.com/cig-oss/sc-stardeck-plugin) (oficial de CIG, Rust) | Cambia de página según lo que haces; distingue OFFLINE y STALE | Perfiles automáticos y estados de conexión claros |
| [Telemetry Viewer](https://github.com/cig-oss/starcitizen-sdk/blob/main/docs/telemetry-viewer.md) (oficial) | Referencia de instrumentos y vista de datos crudos | Inspector de datos y formato idéntico al de CIG |
| [SC HUD Extras](https://github.com/dedmuus/sc-hud-extras) | Layouts por contexto, modo mínimo, solo alertas, modo streamer, resumen de sesión | Los cinco |
| [scDashBoard](https://github.com/IJOL/scDashBoard) | Brújula de escudos, clic que atraviesa, grabar y reproducir sesiones | Los tres |
| [SC Telemetry (SCDL)](https://robertsspaceindustries.com/community-hub/post/sc-telemetry-beta-live-data-as-overlay-YEGOoAdSoqn6q) | Tarjetas libres con imán, elección de monitor, vista previa sin juego | Todo el modelo de edición |
| [SeatDeck](https://github.com/lawnd4rt/SeatDeck) | Límites de alerta ajustables y avisos de voz | Umbrales por módulo; la voz va después |
| [SC Telemetry Hub](https://github.com/pinadesignjp/sc-telemetry) | Avisos de altura, SINK RATE y CHECK GEAR | Asistente de aterrizaje |
| [Relay](https://github.com/ZoorDrack/star-citizen-telemetry) | FPS del cliente contra FPS del servidor, exportar CSV | Módulo de rendimiento y exportación |
| [SC Telemetry Deck](https://github.com/Sokren/sc-telemetry-deck) | Botones que muestran el estado real de la nave | Panel de acciones |
| [star-big-title](https://github.com/GrakePch/star-big-title) | Título cinemático al llegar a un lugar | Banner de ubicación, opcional |

Varias funciones salen de los README y de una [comparativa de 17 herramientas](https://scnews.sth2die4.com/2026/12/star-citizen-telemetry-and-stardeck-15-community-tools/); no instalé esas apps. Reddit bloquea mis herramientas, así que **no pude leer sus hilos**. La comparativa incluye herramientas sugeridas ahí. Si tienes un hilo favorito, pégame el texto y lo sumo.

**El hueco:** en lo que revisé no encontré ninguna que haga vidrio con refracción real sobre el juego. Eso nos va a distinguir.

### Tu StatsCitizen v1

La v1 (Tauri + React, 2.3.0) tiene HUD de escritorio y overlay para OBS, pero no un overlay sobre el juego. La 2.0 es un proyecto nuevo y la v1 no se toca.

- **Diseño: no se hereda nada.** Ni colores, tarjetas, tipografías, acomodos ni animaciones. Los temas por marca de la 2.0 se diseñan de nuevo.
- **Se porta solo lógica sin interfaz:** `sc_detector.rs`, `activity_parser.rs`, `overlay/contracts.rs` y `log_indexer.rs`.
- **Se reemplaza:** el cliente gRPC y el extractor de `.proto` del ejecutable. El SDK ya resuelve las dos cosas.
- **Se queda en la v1 por ahora:** overlay de OBS, limpieza de shaders y respaldos.

## 4. Liquid glass

El desenfoque nativo de Windows no refracta, y una ventana web no puede leer lo que tiene detrás. Para que sea vidrio de verdad:

```
Ventana del juego
   └─ Windows.Graphics.Capture (textura en GPU, sin pasar por CPU)
        └─ recorte de la zona bajo cada módulo
             └─ blur en baja resolución
                  └─ shader HLSL de vidrio
                       └─ texto y gráficas nítidos encima (Direct2D / DirectWrite)
                            └─ DirectComposition → pantalla
```

El shader lleva:

1. Rectángulo redondeado (SDF) con perfil de lente: el centro casi no deforma, el borde sí.
2. Refracción según la curvatura, con aberración cromática leve solo en el borde.
3. Brillo especular fino que sigue una luz fija.
4. Tinte adaptable: mide la luminancia del fondo y oscurece lo necesario para que el texto siempre se lea.
5. Módulos cercanos que se funden como gotas al arrastrarlos.

Capturamos **la ventana del juego**, no el monitor. Así el overlay no se captura a sí mismo.

| Modo | Qué hace |
|---|---|
| Completo | Refracción con el fondo a 60 Hz |
| Ligero | Misma refracción, fondo a 30 Hz y menos blur |
| Sin captura | Panel translúcido liso, para PCs modestas. Nunca es el modo por defecto en la tuya |

En los monitores donde no está el juego no hay nada que refractar. Ahí el módulo usa el panel liso.

## 5. Arquitectura

| Pieza | Elección | Por qué |
|---|---|---|
| Overlay | `windows` + Direct3D 11, Direct2D, DirectWrite, DirectComposition | La captura entrega texturas D3D11: cero copias y pocas dependencias |
| Centro de control | `egui` / `eframe` | Rust puro y rápido de iterar |
| Datos | SDK de CIG + `tokio` | Cliente oficial |
| Historial | SQLite (`rusqlite`) | Local, un solo archivo |
| Configuración | TOML en `%APPDATA%\StatsCitizen2` | Legible; no choca con la v1 |

```
StatsCitizen2.0/
├─ crates/
│  ├─ sc-core/       estado, contexto, alertas y métricas derivadas (sin UI)
│  ├─ sc-source/     juego en vivo, mock, grabar y reproducir
│  ├─ sc-glass/      captura, shaders y composición
│  ├─ sc-modules/    los módulos
│  ├─ sc-overlay/    ventanas, edición, hotkeys, monitores
│  ├─ sc-history/    sesiones en SQLite
│  └─ sc-gamelog/    parser portado de la v1 (opcional)
├─ app/              ejecutable, bandeja y centro de control
└─ assets/           JetBrains Mono, iconos propios, licencias
```

Decisiones que evitan problemas:

- **Un solo proceso, una ventana por monitor**, siempre encima, sin foco y con clics que la atraviesan. Solo recibe el mouse en modo edición.
- **Se redibuja solo lo que cambia.** Si el juego se cierra, el overlay se duerme.
- **Un módulo es un trait:** campos que usa, tamaños, opciones y dibujo. Agregar uno no toca el resto.
- **Dato ausente es `—`, nunca `0`.** Es la regla del SDK.
- **Hotkeys:** SC HUD Extras reporta que el juego bloquea los atajos globales normales cuando tiene el foco. Usaremos un hook de teclado en su propio hilo que solo mira nuestras combinaciones y deja pasar lo demás.
- **Passphrase:** se lee del perfil del juego, como hace StarDeck, o se pega a mano. La pegada se guarda cifrada con DPAPI. Nunca va al log.

## 6. Módulos

Tres tamaños cada uno: **S** (un dato), **M** (tarjeta) y **L** (detalle).

| # | Módulo | Muestra | Versión |
|---|---|---|---|
| 1 | Velocidad | m/s, tendencia, boost | 1.0 |
| 2 | Altitud | Nivel del mar, radar, velocidad vertical | 1.0 |
| 3 | Rumbo | Cinta de brújula | 1.0 |
| 4 | Fuerza G | Actual, pico y trazo de los últimos segundos | 1.0 |
| 5 | Escudos | Silueta con 1, 2 o 4 caras según la nave, y casco | 1.0 |
| 6 | Combustible | H₂ y quantum, con tiempo restante estimado | 1.0 |
| 7 | Boost | Reserva, salida y estado crítico | 1.0 |
| 8 | Quantum | Destino, ETA, distancia, spool y calibración | 1.0 |
| 9 | Estado de nave | Master mode, tren, VTOL, puertas, luces | 1.0 |
| 10 | Advertencias | Las 10 luces; solo aparecen si hay problema | 1.0 |
| 11 | Energía | Sistemas encendidos y apagados | 1.0 |
| 12 | IFCS | Asistencias activas | 1.0 |
| 13 | Armas | Grupo, listas y totales, gimbal, contramedidas | 1.0 |
| 14 | Vitales | Salud, O₂, hambre, sed, temperatura, pulso | 1.0 |
| 15 | Entorno | Aire, temperatura, radiación, gravedad, presión | 1.0 |
| 16 | Ubicación | Sistema › planeta › lugar, jurisdicción, armisticio, CrimeStat | 1.0 |
| 17 | Contrato | Objetivo, progreso, cuenta regresiva | 1.0 |
| 18 | Sesión | Tiempo, cambio neto de saldo, aUEC por hora, muertes, saltos | 1.0 |
| 19 | Rendimiento | FPS, CPU, GPU, VRAM, ping, FPS del servidor | 1.0 |
| 20 | Aterrizaje | Altura, descenso, tren; aparece solo al bajar | 1.0 |
| 21 | Alertas | Misil, impacto, proximidad, combustible, O₂ | 1.0 |
| 22 | Stealth | Botón y modo activo | 1.0 |
| 23 | Cronómetro y notas | Timers de refinería y checklist | 1.1 |
| 24 | Título de ubicación | Banner al llegar a un lugar | 1.1 |
| 25 | Constructor | Tu propio módulo con cualquier campo: número, barra, aro o gráfica | 1.1 |

**Perfiles automáticos:** piloto, SCM, quantum, torreta, tripulación, minería, salvage, a pie, EVA y vehículo terrestre. Cada uno guarda su acomodo. Se puede fijar uno a mano.

**Modos rápidos:** todo, mínimo, solo alertas, streamer (oculta nombre, saldo, ubicación y shard) y apagado.

**Atajos iniciales, todos editables:**

| Atajo | Acción |
|---|---|
| `Ctrl+Alt+O` | Prender o apagar |
| `Ctrl+Alt+E` | Modo edición |
| `Ctrl+Alt+M` | Cambiar de modo |
| `Ctrl+Alt+P` | Fijar o cambiar perfil |
| `Ctrl+Alt+S` | Stealth |

## 7. Tema por marca y arranque de nave

La telemetría manda el fabricante y el modelo en cuanto tomas los controles. Con eso:

1. **Arranque:** aparece el logo en vidrio, se dibuja con el color de la marca, sale el nombre de la nave y se disuelve hacia los módulos.
2. **Tema:** barras, trazos, borde del vidrio y centro de control pasan a ese color. Si la marca es roja, todo toma rojo.
3. **Al bajarte:** vuelve al tema monocromo.

| Detalle | Cómo queda |
|---|---|
| Duración | Unos 2 segundos. Al volver a la misma nave poco después, solo un destello corto |
| Tamaño | Centrado y translúcido por defecto; pantalla completa opcional |
| Peligro | Si hay misil, impacto o alerta grave, se salta y entran los módulos de inmediato |
| Control | Los clics lo atraviesan. Se puede acortar o apagar |
| Legibilidad | El color de marca se ajusta para que contraste sobre el vidrio |
| Marcas rojas | Las alertas se distinguen también por icono, parpadeo y forma, no solo por el rojo |
| Marca desconocida | Nombre en texto y tema monocromo |

**Colores:** salen del logo. Se aclaran u oscurecen un poco para leerse sobre vidrio.

| Marca | Color del logo |
|---|---|
| Aegis | Rojo `#c22323` |
| Mirai | Rojo `#ea1d25` |
| Esperia | Terracota `#b24535` |
| Argo | Naranja `#c85520` |
| RSI | Dorado `#fbb815` |
| Greycat | Ámbar `#ffa72b` |
| Aopoa | Verde `#8eb82c` |
| Anvil | Oliva `#525445` |
| Crusader | Azul `#1772d5` |
| MISC | Azul petróleo `#124b6b` |
| Gatac | Morado `#5e2368` |
| Origin, Drake, Banu, Kruger, Consolidated Outland, Tumbril | El archivo viene en negro: te propongo un color para cada una en la fase 3 |

**Logos:** la licencia del SDK no los incluye. Los SVG de la v1 vienen de la wiki y son propiedad de CIG. Sirven para desarrollar en tu PC, pero antes de publicar hay que confirmar los términos del Fankit, que piden iniciar sesión y no pude leer. Si no se permite, la versión pública lleva emblemas propios y conserva los colores.

## 8. Stealth Mode

El botón manda **una sola acción**: el modo Stealth del juego (`v_master_mode_set_stealth`). Si ya está activo, manda `v_master_mode_set_scm` para salir. Nada más: no toca luces, armas, escudos ni coolers.

**Revisado en el juego, 27 de diciembre de 2026, RSI Perseus:** el juego ofrece 191 acciones a las apps y la de Stealth **no está entre ellas**. El botón queda desactivado y lo explica. La app vuelve a leer la lista al conectarse, así que se activa solo si el juego la ofrece en otra nave o versión.

Tampoco hay acciones para coolers ni para niveles de energía.

Atajo: `Ctrl+Alt+S`. También es un módulo del overlay.

## 9. Centro de control

- **Inicio:** conexión, nave, contexto y el interruptor grande.
- **Módulos:** galería con vista previa en vivo y opciones.
- **Perfiles:** acomodos por contexto; importar y exportar.
- **Alertas:** umbral, color y sonido.
- **Acciones:** las que el juego permite, con búsqueda, favoritas y estado real. Eject y autodestrucción piden confirmación si aparecen.
- **Historial:** sesiones, vuelos, gráficas, CSV y reproducción.
- **Datos crudos:** todos los campos en vivo.
- **Ajustes:** vidrio, atajos, idioma (español e inglés), arranque con Windows.

Primer arranque: detecta el juego, revisa la telemetría, conecta y deja un acomodo listo para tu resolución.

## 10. Diseño

Diseño nuevo, desde cero. La v1 no es referencia visual: nada de cian neón, fondo azul marino, esquinas recortadas, ni títulos en mayúsculas espaciadas.

- **Fuente:** JetBrains Mono con cifras de ancho fijo, para que los números no brinquen. Tres pesos y cuatro tamaños.
- **Color:** el vidrio toma el color del juego que tiene detrás; encima, texto blanco en distintas opacidades. A pie es monocromo; en una nave se suma **un** acento, el de su marca. Ámbar y rojo se reservan para advertencia y peligro, siempre con icono o texto.
- **Forma:** cuadrícula de 8 px, mismas esquinas en todo.
- **Movimiento:** corto y con motivo. Respeta la opción de reducir animaciones de Windows.
- **Marca:** iconos propios. Los logos de fabricante se tratan aparte, en la parte 7.

## 11. Reglas de CIG

La [licencia del SDK](https://github.com/cig-oss/starcitizen-sdk/blob/main/LICENSE) manda sobre lo que podemos hacer:

- **Gratis:** sin anuncios, funciones de pago ni ventajas para donadores.
- **Una acción sale solo de un clic o tecla tuya.** Nunca de una alerta, un timer o la telemetría. Tampoco habrá macros.
- **La telemetría se queda en tu PC.** Sin nube, sin vista de grupo y sin juntar datos de jugadores.
- **Nada de inyección, lectura de memoria, OCR ni archivos del juego modificados.** La ventana del overlay es independiente. La captura solo alimenta el vidrio: no se analiza ni se guarda.
- **Aviso visible** de proyecto independiente, y licencia de CIG incluida en cada copia.

Zona gris: `Game.log` no aparece como interfaz designada en la licencia. Da premios y varios contratos a la vez, así que será opcional y vendrá **apagado**. La 1.0 funciona completa sin él.

## 12. Fases

Cada fase termina con algo que puedes abrir y probar.

### Fase 0: probar el vidrio (decide todo)
Un módulo de velocidad, con vidrio real y datos en vivo, sobre tu juego.

| Prueba | Meta |
|---|---|
| Dirección visual nueva: 2 o 3 variantes del módulo para escoger | Tú eliges una |
| Refracción, bordes y lectura sobre espacio negro, nieve y hangar | Tú la apruebas con tus ojos |
| Costo en modo completo a 1440p | Máximo 3 % de FPS |
| Costo apagado | No medible |
| Latencia y modo de presentación, con PresentMon | Sin tirones; se documenta el cambio |
| Clic, teclado y mouse | El juego nunca pierde el foco |
| Lista real de acciones de tu juego, en dos o tres naves | Sabemos si existe Stealth nativo y si hay algo de coolers |
| Borde amarillo de captura | No aparece |

**Si falla la calidad o el costo, paramos y decidimos juntos.**

### Fase 1: base
Workspace, conexión, passphrase, estado, detección de contexto, mock, grabación y reproducción.
**Listo cuando:** aguanta cerrar y abrir el juego, cambiar la passphrase y congelar el stream sin reiniciar la app.

### Fase 2: motor del overlay
Varios monitores, DPI mixto, modo edición, imán, escalado, perfiles, atajos y bandeja.
**Listo cuando:** armas un acomodo en tus tres monitores, reinicias y todo sigue en su lugar.

### Fase 3: módulos 1 al 21 y tema por marca
Primero vuelo y nave, después piloto y misión, al final sesión, rendimiento y alertas. Después, arranque y color por fabricante.
**Listo cuando:** cada módulo pasa pruebas de imagen con dato normal, crítico, ausente y congelado.

### Fase 4: centro de control
Todas las secciones de la parte 9, más el primer arranque.
**Listo cuando:** alguien nuevo pasa de instalar a ver datos sin leer instrucciones.

### Fase 5: historial, acciones y Stealth
SQLite, resumen de sesión, CSV, reproducción, panel de acciones y Stealth Mode.
**Listo cuando:** una prueba automática confirma que ninguna acción puede salir sin entrada del usuario.

### Fase 6: 1.0
Instalador por usuario, versión portable, licencias, guía y prueba larga jugando.
**Listo cuando:** pasa una sesión larga sin fugas de memoria ni caídas.

### Después
1.1: módulos 23 al 25, avisos de voz y salida para OBS. Luego: tablet en red local, sujeto a revisar la licencia, y force feedback cuando CIG lo llene.

**Stream Deck:** no haremos plugin en la 1.0. Ya tienes StarDeck instalado y ambos pueden conectarse a la vez.

## 13. Riesgos

| Riesgo | Qué hacemos |
|---|---|
| La captura o el overlay suben la latencia del juego | Se mide en la fase 0; límite de Hz y modo ligero |
| Windows muestra el borde amarillo de captura | Quitarlo requiere permiso, y la documentación lo describe para apps empaquetadas. Se prueba en la fase 0; plan B: darle identidad de paquete a la app |
| Un parche cambia la API | SDK fijado por versión; los campos que falten salen como `—` |
| Pantalla completa exclusiva tapa el overlay | Requiere ventana sin bordes. Tu `user.cfg` ya la tiene |
| EAC | Sin inyección ni lectura de memoria. No hay garantía escrita de CIG para overlays en particular |
| HDR | El vidrio se prueba en SDR y HDR antes de la 1.0 |

## 14. Preparación

- Rust 1.100 y Visual Studio 2022 ya están. Falta **`protoc`**, que el SDK necesita para compilar; lo pondremos dentro del proyecto para no tocar tu sistema.
- Tu `user.cfg` conserva dos líneas de la v1 (`grpc.client.server.address = 127.0.0.1:50051` y `grpc.client.server.enabled = 1`). El juego escucha en 2942 de todos modos, así que no estorban y no las voy a tocar.

## 15. Decisiones tomadas por defecto

Si no dices nada, van así:

1. **Nombre:** StatsCitizen 2.0.
2. **Idioma:** toda la app en inglés.
3. **Color:** monocromo a pie; acento de la marca al subirte a una nave.
4. **`Game.log`:** se lee para contratos y compras, sin salir de tu PC.
5. **Licencia de nuestro código:** MIT, como la v1, con la de CIG aparte para su SDK.

## Estado: alfa 2

**Rumbo:** lo principal es el tablero en otro monitor, que cambia según el contexto (a pie, piloto, vehículo, tripulación). El overlay es opcional y arranca apagado. Esto manda sobre lo que digan las secciones anteriores.

**Ya está:** conexión oficial, tablero con 27 módulos, sesión e historial (dinero, contratos, compras, naves), app en inglés, overlay de vidrio con transparencia, color y logo por marca, acciones, demo y atajos. Escape ya saca del modo de acomodo.

**Falta:** exportar CSV, grabar y reproducir vuelos, instalador, y medir el costo en FPS con el overlay encima del juego. Contratos: falta verlos con datos reales.

**Antes de publicarla:** revisar los términos de los logos de las marcas y firmar el exe.
