<div align="center">

<img src="assets/rustypop-256.png" width="112" alt="Logo de RustyPop">

# RustyPop

**Una notificación para cada dispositivo que conectas a tu PC.**

![Rust](https://img.shields.io/badge/hecho_en-Rust-B7410E?logo=rust) ![Windows](https://img.shields.io/badge/Windows-10_%7C_11-0078D4) ![MIT](https://img.shields.io/badge/licencia-MIT-3DA639)

[English](README.md) · **Español**

<img src="assets/es/cards.gif" width="560" alt="Notificaciones de auriculares, un mando, una memoria USB, un teclado y un teléfono que entran y salen">

</div>

Conecta tus auriculares, un mando, una memoria USB, un monitor o una impresora y RustyPop te avisa: una notificación con su nombre, la batería o el
espacio libre si el dispositivo lo informa, y un modelo animado de ese tipo de dispositivo. A los pocos segundos desaparece, junto con todo lo que necesitaba.

También te avisa cuando queda poca batería y, si quieres, cuando un dispositivo se desconecta.

RustyPop es un complemento de [rustyfiles](https://github.com/gelenmedya/rustyfiles) y sigue su aspecto. También funciona solo.

## Novedades de la 0.1.3

<img src="assets/es/new-devices.png" alt="Los siete dispositivos nuevos: monitor, impresora, escáner, tableta gráfica, volante, audífonos con cable y tarjeta SD">

Siete tipos de dispositivo más, 22 en total. Tú decides cuándo te avisa, cada dispositivo tiene su propio interruptor y los ajustes se explican con dibujos.
Hay un icono nuevo, y coreano gracias a [scarlel96-design](https://github.com/scarlel96-design). Y al actualizar
en rustyfiles, la versión nueva entra sola. [Todo lo que cambió](CHANGELOG.es.md).

## Hecho en Rust y ligero para tu PC

RustyPop es Rust nativo que habla directamente con Windows: sin navegador incrustado, sin Electron, sin .NET y sin nada más que instalar. El 3D lo
dibuja su propio motor sobre Direct3D 11.

| | Medido |
|---|---|
| Esperando en la bandeja del sistema | **4,6 MB** de memoria, **0 ms de procesador en 20 s** |
| Mientras se ve una notificación | hasta 40 MB más con el fondo de cristal y 21 MB con uno liso; cerca del 3 % del procesador y el 15 % de la gráfica integrada, hasta 60 cuadros por segundo |
| Después de la notificación | vuelve a 5 MB: la notificación es un proceso aparte que termina |
| Con los ajustes abiertos | hasta 44 MB más, sin gastar procesador si nada se mueve |
| Descarga | 1,2 MB, un solo exe |

<sub>Versión final en Windows 10, Intel Core i5-6200U con su gráfica integrada, memoria privada. El porcentaje es sobre todos los núcleos del procesador.</sub>

Por qué se mantiene tan pequeño: Windows avisa a RustyPop cuando algo se conecta, así que no pregunta una y otra vez. Nada de 3D está cargado
mientras no hay una notificación. Los modelos y los sonidos se calculan con código, no se cargan de archivos.

## Cuatro estilos

<div align="center"><img src="assets/es/styles.gif" width="836" alt="Los mismos dispositivos en Premium, Retro, Arcilla y Holograma, en movimiento"></div>

Elige uno para todos los dispositivos, para un tipo de dispositivo o solo para uno de los tuyos.

### Premium: materiales reales

<img src="assets/es/devices-premium.png" alt="Los 22 dispositivos en el estilo Premium">

<details><summary>Sus ajustes</summary><br><img src="assets/es/settings-premium.png" alt="Los ajustes con Premium elegido"></details>

### Retro: como una consola antigua

<img src="assets/es/devices-retro.png" alt="Los 22 dispositivos en el estilo Retro">

<details><summary>Sus ajustes</summary><br><img src="assets/es/settings-retro.png" alt="Los ajustes con Retro elegido"></details>

### Arcilla: suave y mate

<img src="assets/es/devices-clay.png" alt="Los 22 dispositivos en el estilo Arcilla">

<details><summary>Sus ajustes</summary><br><img src="assets/es/settings-clay.png" alt="Los ajustes con Arcilla elegido"></details>

### Holograma: líneas de luz

<img src="assets/es/devices-hologram.png" alt="Los 22 dispositivos en el estilo Holograma">

<details><summary>Sus ajustes</summary><br><img src="assets/es/settings-hologram.png" alt="Los ajustes con Holograma elegido"></details>

## Fondos y tamaños

Cristal, claro, oscuro, negro o sin fondo: solo el dispositivo y su texto. *Automático* sigue a rustyfiles o a Windows. El cristal, con el que empieza, curva
y esmerila lo que hay detrás de la notificación. Windows deja las notificaciones de cristal fuera de tus capturas de pantalla.

<img src="assets/es/backgrounds.png" alt="Los fondos Cristal, Automático, Claro, Oscuro, Negro y Sin fondo">

Una notificación compacta o una grande, y cada una en el tamaño que prefieras:

<img src="assets/es/sizes.png" alt="La notificación compacta y la grande">

## Ajustes

<div align="center"><img src="assets/es/settings.gif" width="799" alt="Recorriendo los estilos y los fondos con la vista previa"></div>

Cada cambio se ve al momento en una vista previa en vivo, sobre un pequeño escritorio con tu propio fondo de pantalla.

| | |
|---|---|
| <img src="assets/es/settings-position.png" alt="Posición"> **Posición**: abajo a la derecha, otros cinco lugares, o arrastra la notificación al tuyo | <img src="assets/es/settings-sounds.png" alt="Sonidos"> **Sonidos**: una galería de entrada y otra de salida |
| <img src="assets/es/settings-type.png" alt="Tipos de dispositivo"> **Tipos de dispositivo**: estilo, color y sonido para cada tipo | <img src="assets/es/settings-device.png" alt="Un dispositivo"> **Mis dispositivos**: nombre, modelo, estilo y sonido para cada uno |
| <img src="assets/es/introduction.png" alt="Presentación"> **La primera vez**: elige tu idioma | <img src="assets/es/settings-general.png" alt="General"> **General**: inicio, bandeja del sistema, idioma y rendimiento |
| <img src="assets/es/settings-notices.png" alt="Cuándo avisar"> **Cuándo avisar**: qué merece una notificación y cuánto dura | <img src="assets/es/settings-help.png" alt="Ayuda"> **Ayuda**: el registro, para leerlo o guardar una copia |

## Instalar

- **Desde rustyfiles** (1.3.4 o posterior, que comparte su aspecto con los complementos):
  *Configuración › Complementos › Tienda de complementos › RustyPop › Instalar*.
- **Solo**: descarga el zip de las [publicaciones](../../releases), descomprímelo donde quieras y abre `rustypop.exe`. No está firmado, así que
  Windows puede avisarte la primera vez.

Necesita Windows 10 u 11 y un procesador Intel o AMD de 64 bits. RustyPop espera en la bandeja del sistema: un clic en su icono abre los ajustes y el clic derecho permite ver
una demo, pausarlo o salir. Solo se inicia con Windows si tú lo activas. El icono se puede ocultar en General; para abrir
entonces los ajustes, abre RustyPop otra vez.

**Para quitarlo** usa *Quitar* en rustyfiles, o ejecuta `rustypop.exe --uninstall` y borra la carpeta. Tus ajustes quedan en `%APPDATA%\rustypop` hasta
que los borres.

## Lo que sabe y lo que no

- **No usa la red**: sin telemetría, sin actualizaciones propias y sin anuncios. Los nombres de tus dispositivos no salen del PC ni se escriben en el registro. El registro se puede
  leer y guardar en los ajustes, en *Ayuda*: ayuda cuando algo falla.
- Sin permisos de administrador, sin controladores y sin servicios. Solo lee lo que los dispositivos informan a Windows y nunca escribe en ellos.
- La batería aparece solo si el dispositivo le dice a Windows cuánta queda; RustyPop nunca la adivina. Muchos dispositivos con receptor inalámbrico no lo dicen.
- Las impresoras y los adaptadores de red se avisan si se conectan por cable. Las impresoras de red, los concentradores USB y lo que va dentro del PC, no.
- Los audífonos con cable se avisan si Windows nota que hay algo en el conector; no dice cuáles son, así que todos comparten sus ajustes. Las tarjetas de memoria se avisan cuando reciben una letra de unidad.
- Dos dispositivos con el mismo nombre salen numerados en **Mis dispositivos**, y cada uno tiene su propio interruptor, nombre, estilo y sonidos.
- Si Windows no dice qué tipo de dispositivo es, sale un modelo genérico y puedes elegir el correcto.
- No sale ninguna notificación mientras haya un programa a pantalla completa, una presentación o las horas de silencio de Windows, ni tampoco después.
- Los ratones y teclados que se apagan para ahorrar energía no te avisan cada vez que despiertan, salvo que lo pidas en *Cuándo avisar*.

Límites conocidos: los ajustes aún no funcionan con lectores de pantalla, aunque el teclado llega a todo. No se ha probado en Windows para ARM.

## Ayuda a traducirlo

Cada idioma es un solo archivo en [`lang/`](lang/README.md). Copia `es.json`, traduce el lado derecho y abre un pull request: no hay que tocar código.

## Compilarlo

Con [Rust](https://rustup.rs) y las Build Tools de C++ de Microsoft:

```powershell
cargo test
.\package.ps1        # el zip, en dist\
cargo run -- --demo buds
cargo run -- --film assets   # vuelve a dibujar todas las imágenes de esta página
```

## Licencia

[MIT](LICENSE). HyperGlass viene de rustyfiles; mira [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).
