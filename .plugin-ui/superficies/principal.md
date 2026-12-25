---
version: 1
slug: "principal"
objetivo: "plugin/src/editor.rs"
relacionados: ["plugin/src/views.rs", "plugin/src/widgets.rs", "plugin/src/theme.rs"]
actualizado: "2026-12-20"
---

# Superficie: principal

## 1. Trabajo y escena

Con la toma recién exportada, delante de la pantalla: soltar la carpeta, ver que los golpes buenos han entrado, tocar.
Después, componiendo, se mira de reojo. La pregunta: «¿qué ha cogido de mi toma, y suena?».

## 2. Lo que se ve de un vistazo y lo que se toca

Manda la toma: una fila por pieza, con lo que entra a plena tinta. Frecuente: oír golpes, cambiar de pad, balance de
micros y macros. Una vez: carpeta, notas, quitar un golpe, crear el Drum Rack. Experto: la hoja Ajustes.

Dos vistas: «tocar», con la que se abre, el kit como dianas para jugar sin leer (`plugin/src/play.rs`), y «editar» (lo de arriba).

## 3. Estados y rangos

Sin toma · primera carga · cargando con kit · error con y sin kit · carpeta perdida al abrir el proyecto · arrastrando una
carpeta encima · pieza sin golpes válidos · de 1 a muchas piezas (las filas se encogen) · más de cuatro micros (dos
columnas) · exportando, hecho, fallo. Niveles de −∞ a +12 dB por micro; ±12 st; salida ±24 dB.

## 4. Lo que no se toca

Ids, teclado del host, fase entre micros. Está mal aunque quede bonito si el color de lo que suena aparece en reposo o si
un golpe está fuera y no se dice por qué.

## 5. Límites y decisiones abiertas

900 × 618, 100–200 %, frame < 1 ms. Decididos por el usuario: nombre, ocre y macros con los nombres del Drum Rack.

## Contrato de dirección

TESIS: la hoja de toma de un técnico de grabación, no un sampler con pads de goma.
MUNDO PROPIO: papel ocre, tinta negra, reglas de 1 punto, Newsreader y Schibsted Grotesk; sin radios ni sombras; blanco
solo para lo que suena.
HISTORIA: veo mi toma entera, veo qué ha cogido, pulso y suena.
PRIMERA VISTA: nombre; debajo, la toma a todo el ancho (180 de alto); abajo, Kit 176, pad 452 y Mezcla 176.
FIRMA: las filas de barras con grano, oscuras donde hay kit y apagadas donde no. Bien hecha si se distingue a 100 %.
NO: pads cuadrados, dibujos de tambores, un segundo color de actividad.
