# Estilo «Regla + Fundido», para una app de Claude

El sistema visual de Toma, un plugin de audio, pasado a web. La app nueva es de la misma familia, no una copia de Toma.

**La idea:** una hoja técnica impresa. El fondo es papel de un solo color; encima hay reglas finas, letra y nada más. Lo único con textura son los datos.

## Qué hay en la carpeta

- `estilo.css`: colores, medidas y piezas (sección, botón, pestañas, lista, ajuste, campo, diálogo, carga). Se usa tal cual.
- `grano.js`: `barras(canvas, lista)` dibuja barras con grano. También activa la clase `.fundido`, para un bloque suelto.
- `ejemplo.html`: una pantalla que funciona, con todas las piezas menos la carga. Su contenido es inventado y no tiene que ver con la app.
- `capturas/web-*.png`: ese ejemplo. `capturas/toma-*.png`: el plugin original, para ver la densidad y el grano.

## Reglas

1. **Nada de relieve.** Sin sombras, esquinas redondas, degradados de fondo, tarjetas ni cajas rellenas.
2. **Las reglas ordenan.** Una sección es una regla de 1 px en `--ink`, su título con remate y el contenido. Las reglas interiores van en `--rule`. No se ponen dos reglas seguidas sin contenido entre ellas.
3. **Elegido = invertido** (fila, botón pulsado) **o subrayado** con 2 px (pestaña). Nunca otro color.
4. **El grano es el dato.** Lo llevan las barras y bloques que enseñan una cantidad. Nunca el texto, las reglas, los botones ni los fondos.
5. **`--live` es solo para lo que pasa ahora mismo.** En reposo no aparece. No vale para avisos, enlaces, botones principales ni adornos. En ocre es blanco y contrasta poco con el fondo: se usa como relleno con texto oscuro encima, nunca como color de letra.
6. **Dos tintas de texto.** `--ink` para lo que actúa o se ha cambiado; `--soft` para rótulos y lo que sigue como de fábrica. `--rule` no se usa para texto.
7. **Los errores se dicen con palabras**, en tinta, junto a lo que falla: qué pasa y cómo se arregla. No hay rojo.
8. **Pocas cosas por pantalla, bien alineadas.** Las columnas comparten línea de arriba. El hueco vacío se deja vacío.

## Letra

| Uso | Letra | Tamaño |
|---|---|---|
| Nombre de la app | Newsreader 400 | 30; el subtítulo, a 19 en `--soft` |
| Título de sección | Newsreader 400 | 21 |
| Cifra grande | Newsreader 400 | 48; una por pantalla como mucho |
| Texto y controles | Schibsted Grotesk 400 | 15 |
| Botones | Schibsted Grotesk 600 | 15 |
| Escalas y notas | Schibsted Grotesk 400 | 13; nada más pequeño |

Las dos se cargan desde Google Fonts, con el `<link>` de `ejemplo.html`. Cifras tabulares (`.num`) en todo lo que cambia. En español: coma decimal, signo menos de verdad (−) y mayúscula solo al principio de la frase.

## Color

De fábrica, ocre de día y casi negro de noche. Sigue `data-theme` y, si no está, el tema del sistema. Hay una variante clara neutra con `<html data-color="claro">`.

Para dar a la app su propio color, se cambian los valores del primer `:root` de `estilo.css`:

- `--base`: un color plano y decidido, no un pastel.
- `--ink`: casi negro, con un poco del tono del fondo.
- `--soft`: el tono del fondo muy oscurecido; contraste de 4,5 o más sobre `--base` y sobre `--popup`.
- `--rule` y `--gone`: el fondo, bastante más oscuro. `--grid`: el fondo, apenas más oscuro. `--popup`: el fondo, aclarado.
- `--out`: igual que `--ink`. `--live`: blanco, si el fondo no es claro.

Siempre en hex de seis cifras, porque `grano.js` los lee así.

## Tamaños

- Margen de 16, columnas separadas 32, filas de 32 (44 en pantallas táctiles, ya en el CSS).
- La ventana cambia de tamaño: tres columnas, dos por debajo de 860 px y una por debajo de 560. Nunca hay desplazamiento horizontal de la página.
- Todo se maneja con teclado y el foco se ve.

## Movimiento

Casi nada. Se puede animar lo que está sonando o pasando ahora, y poco. Nada de entradas, rebotes ni transiciones entre pantallas.

## Estados que hay que diseñar

- **Vacío:** ocupa la ventana y explica cómo empezar, con un título grande y un botón.
- **Cargando:** la regla `.load` se rellena y un texto dice en qué anda. Lo anterior se sigue viendo.
- **Error:** regla 7.
- **Desactivado:** `.btn:disabled`, y cerca se dice por qué.

## De Toma no se copia

La ventana fija de 900 × 618, los pads, las dianas, los faders ni los textos, salvo que la app los necesite de verdad.

## La plataforma

La app es un artefacto de Claude que se instala en el Mac. Antes de escribirla hay que leer la guía de artefactos y lo que se puede declarar (`desktop` para instalarla; `ui` si la cabecera es propia). Si se publica como un solo documento, `estilo.css` y `grano.js` van dentro del HTML; si se publica desde archivos, pueden ir aparte.
