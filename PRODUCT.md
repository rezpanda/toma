# Producto: Toma

> **Supuestos.** El encargo fue «vamos a hacer un plugin de esto, dale caña a todo», con Cota y Coda como referencia. No
> hubo entrevista: lo marcado con **(supuesto)** lo decidió Claude el 2026-12-20 y espera el visto bueno del usuario.

## Qué es

Un instrumento (VST3 / CLAP / AU, macOS 11+) que convierte una toma de batería en directo en un kit. Se le da la carpeta
con las pistas, encuentra los golpes, los corta con todos sus micros en fase, los reparte por velocity y se toca por MIDI
en el sitio. También crea el mismo kit como Drum Rack de Ableton Live 12.

Nombre visible: **Toma**, con «sampler de batería» al lado (confirmado por el usuario). Los ids son neutros y no cambian aunque cambie
el nombre: crates `auto-sample*`, CLAP `com.rezpanda.auto-sample`, VST3 `AutoSampleRzpd01`, AU `aumu AtSm Rzpd`.
Marca visible: **La Noche Audio** desde el 2026-12-25 (antes, rezpanda); no toca los ids ni los códigos.

## Para quién

- Quien graba a un batería con varios micros y quiere su sonido en un kit, sin editar a mano. El primer usuario es el
  autor, con las tomas de un amigo.
- Productores con Live, y también con Logic, Reaper, Bitwig o Cubase: el plugin no necesita Live salvo para el Drum Rack
  **(supuesto)**.

## Qué tiene que cumplir

1. **La fase es sagrada.** Todos los micros de un golpe se cortan en las mismas muestras y se tocan juntos.
2. **Lo que suena es lo que se grabó.** Con los controles de fábrica, un golpe a su tono original es la grabación.
3. **De la carpeta al kit, en segundos** y sin preguntas. Los ajustes son para cuando algo no sale bien.
4. **Se entiende qué ha pasado con cada golpe:** si está en el kit, dónde, y si no, por qué.
5. **El Drum Rack es el mismo** que el de la versión de Python (`tools/compara_python.sh`).

## Límites

- Dos vistas (petición del usuario): **tocar**, para jugar sin leer, que es la que se abre, y **editar**, con la toma y los
  golpes. Lo experto va en una hoja, Ajustes.
- La dinámica es automática en cada pieza (petición del usuario): la velocity va de su golpe más flojo a su golpe más fuerte.
  El binario `toma` y la versión de Python siguen con las cifras fijas.
- Los criterios de detección pueden ser distintos en cada pieza. Un golpe suelto que se queda fuera se puede
  meter él solo, o ajustando el criterio de su pieza.
- Alternar golpes (round robin) se activa y viene apagado. Es para los que caen en la misma velocity y no caben: hasta cuatro,
  a menos de 1 dB (y del 5 % del rango) e igualados en volumen. El que tiene su velocity no se turna en otra (usuario). Va también al Drum Rack, con el round robin del Sampler.
- Suavizar el nivel entre golpes cambia el nivel, no el timbre. Va con la dinámica automática; a mano se elige. Con él, un golpe ya no suena siempre al nivel
  al que se grabó.
- El proyecto guarda la ruta de la carpeta y los ajustes, no los audios. Si la carpeta se mueve, hay que elegirla otra vez
  (confirmado por el usuario).
- El kit va entero en memoria (unos 135 MB para 3 minutos y 11 pistas, con la mezcla para oír los golpes de fuera).
- Salida estéreo: sin salidas separadas por pieza o por micro.
- Los golpes suenan enteros: soltar la nota no los corta, como en el Drum Rack.
- La barra espaciadora y el resto del teclado son del host, salvo con un campo de texto abierto.
- Nada de código GPL/AGPL. Textos en español, coma decimal; las macros, con los nombres del Drum Rack (decisión del usuario).
