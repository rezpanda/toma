# Sistema visual: Toma

Estética «Regla + Fundido», la de Cota y Coda. La receta común está en la skill `plugin-ui`
(`referencias/estetica-regla-fundido.md`); aquí, lo propio de Toma. El código manda: `plugin/src/theme.rs`, `widgets.rs`,
`views.rs`, `editor.rs`.

## Estrella polar

**La hoja de toma del técnico de grabación**: una tabla con las piezas en filas, el tiempo en columnas y, marcados, los
golpes que valen. No es un sampler con pads de goma.

Lo plano es la página: reglas de 1 punto, letra y nada más. Lo que tiene grano es siempre un dato.

## Ventana y retícula

900 × 618 puntos, a 100 / 125 / 150 / 200 %. Margen de 16; columnas en 0 / 208 / 692 / 900, como Cota.

| Zona | Alto | Qué |
|---|---|---|
| Barra | 0–44 | Nombre, «tocar / editar» y tres botones: tamaño, color, acerca de |
| Toma | 44–306 | Nombre de la toma, una fila por pieza, tiempo, y la lectura del golpe |
| Abajo | 308–576 | Kit (pads y notas) · el pad elegido (golpes, nivel, tono, micros) · Mezcla (macros y salida) |
| Estado | 586–618 | Crear Drum Rack y lo que pasa; memoria, voces y pico |

En **tocar** (`play.rs`), lo de en medio cambia: las dianas (82–402), cinco macros grandes y «Sorpresa», que es un dado.

Sin toma, la ventana entera explica cómo empezar: qué soltar, cómo se llaman los archivos y cómo grabar.

## Color

Tres temas; el de fábrica es **Ocre** (confirmado por el usuario: distingue a Toma de Cota, negra, sin salirse de la familia).

| Papel | Ocre | Claro | Oscuro | Para |
|---|---|---|---|---|
| `base` | d9a02b | f6f6f6 | 060606 | fondo |
| `ink` | 17110a | 111111 | f2f2f2 | texto, reglas, lo elegido |
| `soft` | 4c3505 | 5e5e5e | a3a3a3 | rótulos y valores de fábrica |
| `rule` | a4761a | a6a6a6 | 4c4c4c | reglas finas |
| `out` | 17110a | 1c1c1c | f2f2f2 | golpes que están en el kit |
| `gone` | a4761a | b4b4b4 | 555555 | lo que suena en la toma y no está en el kit |
| `live` | blanco | d98a00 | f0b028 | **lo que suena ahora, y nada más** |

`live` no se usa en reposo, ni para avisos, ni para adornar. Los errores se dicen con palabras, en tinta.

## Letra

Newsreader para nombres y títulos (27 / 19 / 36 en la página vacía); Schibsted Grotesk para lo demás (13,5 / 12 / 11 en
escalas). Cifras tabulares en lo que se mueve. Menos tipográfico y coma decimal. Las notas, con «#»: la letra no trae «♯».

## Piezas

- **Fila** (`row`): nombre, valor y una regla con su marca. Se arrastra en horizontal; Mayús afina, la rueda mueve, doble
  clic vuelve a fábrica, el valor se escribe. De fábrica va en `soft`; tocada, en `ink`. Los que van a los dos lados se
  llenan desde su centro.
- **Elegido** = invertido (pad, tamaño) o subrayado (fila de la toma, reparto).
- **Filas de la toma**: barras de 4 puntos, con los picos de los micros cercanos. A plena tinta, la parte que está en el
  kit. Rueda = acercar alrededor del ratón, arrastrar = moverse, doble clic = entera, clic = elegir y oír.
- **Golpes de un pad**: el ancho de cada barra es su zona de velocity, y su alto, su nivel.
- **Hojas** (Ajustes, Acerca de): sobre un velo del color del fondo. Se cierran con la equis, «Aceptar» o un clic fuera.
- **Ajustes** es un borrador: mover uno no hace nada hasta «Aplicar a esta pieza» o «Aplicar a todas» (que quita los
  ajustes propios de las demás). La hoja no se cierra al aplicar, para ver la cuenta nueva. La cuenta cabe siempre en una
  línea; los motivos van en una tabla, en «Por qué hay golpes sin usar».
- **Dinámica** (en Ajustes): automática de fábrica, cada pieza con el rango y el golpe más flojo que la dejan más recta. «A
  mano» parte de lo calculado y enseña sus cinco filas; en automático la hoja es más corta. Los proyectos guardados antes
  de que existiera siguen con sus cifras.
- **Golpes de un pad**: el eje de nivel se ajusta a lo que baja la pieza (de 1,5 a 60 dB) y su ayuda sale debajo, sin tapar
  las barras.
- **Ampliar**: la pieza elegida ocupa toda la toma, con 60 dB de alto en vez de 42 y una marca por golpe: llena, en el kit;
  hueca y una línea más abajo, fuera. «−» y «+» acercan el tiempo hacia lo elegido.
- **Golpe de fuera**: al pincharlo se oye la toma en ese punto, sin macros. Dos salidas: «Usar este y parecidos» cambia los
  ajustes de la pieza lo menos posible (la ayuda dice qué y cuántos quedan) y «Usar solo este» no los toca. Si no
  hay criterio que valga, el primero se apaga y lo explica. Al volver a cortar se sigue mirando el mismo sitio.
- **Interpolar**: en los golpes de un pad, la zona de cada uno se dibuja en rampa en vez de plana. Es el nivel que suena.
- **Diana** (tocar): un anillo por golpe de verdad, el más flojo dentro y el más fuerte fuera (lo pidió el usuario); los muy finos se juntan al dibujar. El radio es el
  nivel de la pieza. Suena al bajar el dedo. El centro es el golpe más flojo, sin pasar de 24 dB por debajo del más fuerte. Lo que suena es una línea fina
  y una onda que sale de ella; rellenar el anillo parecía un donut. La onda no pasa del radio máximo: debajo está el nombre.
- **Carga**: la regla de arriba se rellena y el texto dice en qué anda. El kit anterior se sigue pudiendo tocar.

## Sí / No

- Sí: decir por qué un golpe está sin usar, con sus palabras («a la vez que otra pieza»).
- Sí: que tocar algo suene (pad, golpe de la toma, golpe del pad).
- No: pads cuadrados (tampoco en «tocar»), fotos de tambores, metal, sombras, esquinas redondas.
- No: un segundo color de actividad.

## Verla

`plugin-ui capturas --matriz completa` (o `cargo run --release -p auto-sample --example render_ui -- out.png …`).
Un frame cuesta 0,1 ms; el límite es 1 ms y lo vigila `plugin/tests/ui.rs`.
