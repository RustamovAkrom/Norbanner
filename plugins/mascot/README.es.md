<p align="center">
  <img src="art/mascot.png" width="700" alt="La mascota saludando, feliz, bailando, recibiendo caricias y durmiendo">
</p>

# Mascota de Norbanner

Una pequeña chica tiburón que vive en tu pantalla. Camina sobre la barra de
tareas, se sube a tus ventanas, se sienta, se aburre, dice lo que piensa y se
duerme cuando no hay nadie.

[Read it in English](README.md)

## Qué puedes hacer con ella

- **Acariciarla.** Pasa el puntero por su cabeza. No demasiado rato: se molesta.
- **Agarrarla y lanzarla.** Arrástrala a donde quieras; si la sueltas en
  movimiento, sale volando.
- **Darle archivos.** Suelta sobre ella un archivo o una carpeta y se lo come.
  Con Norbanner queda guardado en la estantería del panel. El original se queda
  donde estaba.
- **Pedirle cosas.** Haz clic derecho sobre ella y se abre su panel: que venga,
  pasee, salude, baile, cante, gire, salte, se estire, celebre, se siente o se
  duerma.
- **Vestirla.** En *Vestuario*: uniforme o chaqueta, seis opciones para el pelo, y
  el color que quieras en cada parte: el pelo, sus puntas, los ojos, los lazos,
  la ropa, los zapatos y la cola. Las sombras siguen al color, y todo se ve en
  ella mientras lo eliges.

El panel usa los colores y la letra de tu Norbanner.

## Cómo se comporta

Lo eliges en su panel, en *Ajustes*, y ahí también su tamaño:

| | Qué hace |
| --- | --- |
| **Tranquila** | Casi siempre está quieta, con un paseo corto de vez en cuando. |
| **Juguetona** | Pasea, se sube a las ventanas y se acerca a ver el puntero. Así viene al instalarla. |
| **Traviesa** | Todo eso, y a veces te quita el puntero uno o dos segundos. |

La traviesa lo suelta al momento si tiras fuerte, pulsas un botón o pulsas
`Esc`. Nunca lo toma mientras escribes o tienes un botón pulsado, ni con un
juego o una película a pantalla completa.

## Qué nota

- La música: escucha, baila y canta.
- La batería baja, la hora del día y que has vuelto.
- La lluvia y el frío, con el clima de Norbanner.
- Tus ventanas: camina por su borde de arriba, va con ellas si las mueves y se
  cae si las cierras.
- Un juego o una película a pantalla completa: deja esa pantalla hasta que termine.

## Cuánto gasta

Es un programa aparte, así que nunca hace lento a Norbanner. La dibuja la
tarjeta gráfica al ritmo de la pantalla, hasta 60 imágenes por segundo, y más
despacio cuando está quieta o dormida. En un portátil de 2019 (Ryzen 7 3700U)
usó cerca del **1,5 % del procesador y 70 MB de memoria**. Escondida, no dibuja
nada.

No envía nada por internet. Mira dónde están tus ventanas, no lo que hay en
ellas. Sus ajustes están en `%APPDATA%\Norbanner\plugins\mascot.json`.

## Instalar

En Norbanner: *Configuración → Plugins → Norbanner Mascot → Instalar*. Para
tenerla siempre, deja activado *Abrir con Norbanner*. Nunca necesita permisos de
administrador.

También funciona sin Norbanner: descarga `norbanner-mascot.exe` de las
[versiones publicadas](https://github.com/NobodyNot543/Norbanner/releases) y
ábrelo. Necesita Windows 10 u 11 de 64 bits. El programa no está firmado, así
que Windows puede avisar la primera vez si lo descargas por tu cuenta.

Para despedirla, haz clic derecho sobre ella y elige *Despedirse*.

## Compilar

```powershell
cd plugins\mascot
cargo test
cargo build --release
```

Está escrita en Rust y se dibuja con Direct3D. El dibujo original es una página,
[`source/prototype.html`](source/prototype.html), y `source/export.mjs` la
convierte en `art/mascot.bin`.

Es un dibujo de fan inspirado en Ellen Joe, de *Zenless Zone Zero* (HoYoverse).
No es oficial ni tiene relación con HoYoverse. El código está bajo la
[licencia MIT](../../LICENSE).
