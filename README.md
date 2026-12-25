# auto_sample

**Samplear a un batería en un click.** Le das la carpeta con las pistas de una toma en directo
(micros cercanos + overheads + room) y te devuelve un **Drum Rack de Ableton Live** listo para
tocar: un pad por pieza, todos los micros en capas, velocity según la fuerza real de cada golpe
y 10 macros para mezclar el kit.

```
pistas/                                Ableton Live
  KICK IN.wav    KICK OUT.wav             Drum Rack "yuanyo"
  CABRA.wav      CABRA XLR.wav     ──▶      KICK   ▸ IN · OUT · OVERHEAD · ROOM
  TOMLOW.wav                                CABRA  ▸ CLOSE · XLR · OVERHEAD · ROOM
  OVERHEAD.wav   ROOM.wav                   TOMLOW ▸ CLOSE · OVERHEAD · ROOM
```

No hace falta separar a mano el room ni los overheads por pieza: el programa sabe qué pieza
sonó en cada golpe por sus micros cercanos y corta el room y los overheads en ese punto.

Hay tres maneras de usarlo: el plugin **Toma** (toca el kit en cualquier DAW y crea el Drum Rack), el device de Max for
Live y la terminal.

---

## Uso rápido

### Como plugin: Toma (VST3, CLAP, AU)

1. Pon **Toma** en una pista de instrumento y suelta la carpeta de la toma encima de la ventana.
2. Tócalo por MIDI o con el ratón: cada pieza es una diana (en el borde, fuerte; en el centro, flojo) con cinco macros
   grandes debajo. **Alternar golpes** turna los parecidos al repetir una nota. Cada pieza responde de su golpe más flojo a
   su golpe más fuerte, sin ajustar nada.
3. **editar** enseña la toma: lo oscuro está en el kit; clic en un golpe para oírlo. Si está sin usar, **Usar este y
   parecidos** cambia los ajustes de la pieza y **Usar solo este** no los toca. **Ampliar** pone una pieza a todo el alto,
   para los golpes flojos.
4. **Ajustes**, en editar, elige qué cuenta como golpe, para todas las piezas o solo para una. Con **Dinámica: a mano** se
   fijan el golpe más flojo, el rango de velocity, el máximo de golpes y cómo se colocan.
5. **Crear Drum Rack** deja el mismo kit, con tus notas, micros y macros, en la User Library de Live.

```sh
tools/trae_sdk.sh                         # una vez: clap-wrapper y los SDK de VST3, CLAP y AU
tools/install_plugin.sh                   # compilar e instalar el VST3 y el CLAP (Rust y CMake)
CLAP_HECHO=1 tools/build_au.sh --install  # el AU, a partir de ese mismo CLAP
VST3_HECHO=1 tools/package_plugin.sh      # zip con instalador para otro Mac
```

### Desde Live (device de Max for Live)

1. En el navegador: **User Library › Presets › MIDI Effects › Max MIDI Effect › Auto Sample**.
   Arrástralo a cualquier pista MIDI (deja pasar el MIDI, no molesta).
2. **Elegir carpeta…** → la carpeta con los WAV.
3. **GENERAR**. En unos segundos aparece el kit en
   **User Library › Presets › Instruments › Drum Rack**. Arrástralo a una pista y a tocar.
4. **Ver en Finder** te enseña el `.adg` generado.

> Live no deja que un device de Max cargue presets solo, así que el último paso (arrastrar el
> kit) es manual.

### Desde la terminal

```sh
.venv/bin/auto-sample sessions/drum_yy/pre_samples                 # kit "drum_yy" en la User Library
.venv/bin/auto-sample pistas/ --name YUANYO --note CABRA=38         # nombre y nota a mano
.venv/bin/auto-sample pistas/ --dry-run                             # solo analiza y resume
.venv/bin/auto-sample pistas/ --out ~/Desktop/kits                  # fuera de la User Library
```

Resumen típico:

```
· 7 pistas, 3 piezas (CABRA, KICK, TOMLOW), compartidos: OVERHEAD, ROOM
· mono duplicado → se guardan en mono: CABRA, CABRA XLR, KICK IN, KICK OUT, TOMLOW
· estéreo real → se quedan en estéreo: OVERHEAD, ROOM
· KICK → nota 36: 64 capas de 134 golpes — descartados: 70 no caben (límite de capas…)
· CABRA → nota 45: 35 capas de 37 golpes — descartados: 2 a la vez que otra pieza
✔ Kit listo: …/User Library/Presets/Instruments/Drum Rack/YUANYO.adg
```

---

## Cómo grabar para que salga bien

- **Una toma, todas las pistas exportadas desde el mismo punto** (mismo inicio y misma
  longitud). La alineación entre micros es sagrada: todos se cortan en la misma muestra.
- **Un golpe cada vez**: nada de bombo y caja a la vez. Si coinciden, ese golpe se descarta
  (en el room y los overheads sonarían los dos).
- **Deja respirar**: 1–2 s entre golpes para que la cola del room quede entera. Un golpe que
  tiene otro a menos de 0,15 s se descarta.
- **Platos y piezas sin micro propio**: valen, siempre que no suenen encima de los golpes que
  quieres samplear. Si el room o los overheads oyen un golpe que ningún micro cercano explica,
  los cortes de alrededor se acortan para no incluirlo.
- **Barre la dinámica**: de muy suave a muy fuerte. Más variedad = más capas útiles.

### Nombres de archivo

| Archivo | Qué es |
|---|---|
| `KICK IN.wav`, `KICK OUT.wav` | Micros cercanos. 1.ª palabra = **pieza** (pad), el resto = **micro** (cadena). |
| `CABRA.wav` | Micro cercano sin nombre de micro → cadena `CLOSE`. |
| `TOM 1.wav`, `TOM LOW.wav`, `FLOOR TOM.wav` | Piezas de dos palabras: `TOM1`, `TOMLOW`, `FLOORTOM`. `SNARE 2`, en cambio, es otro micro de la caja. |
| `01 KICK.wav`, `YUANYO_KICK.wav` | El número de delante y lo que llevan delante todos los archivos no cuentan. |
| `ROOM.wav`, `OVERHEAD.wav`, `OH L.wav`, `AMB.wav` | **Compartidos**: se cortan para todas las piezas. |
| `KICK ROOM.wav` | Room solo de esa pieza (el método antiguo, a mano). Sigue funcionando. |

Palabras que se entienden como room: `ROOM AMB AMBIENT AMBIENCE FAR HALL SALA`.
Como overhead: `OH OHS OVERHEAD OVERHEADS OVER CYM`.

### Notas MIDI

Las piezas con nombre conocido van a su nota General MIDI: `KICK/BOMBO 36`, `SNARE/CAJA 38`,
`HIHAT/CHARLES 42`, `TOMLOW/FLOOR 41`, `TOM/CABRA 45`, `TOMHIGH 48`, `CRASH 49`, `RIDE 51`…
Las desconocidas ocupan la primera nota libre desde la 37. Para elegir una a mano:
`--note CABRA=48`.

---

## El kit

```
Drum Rack ─ 10 macros
└── pad KICK (nota 36)
    ├── Velocity                      ← HUMANIZE
    └── Instrument Rack "KICK"        (mismas macros, conectadas al Drum Rack)
        ├── IN        Sampler → Utility
        ├── OUT       Sampler → Utility
        ├── OVERHEAD  Sampler → Utility
        └── ROOM      Sampler → Glue → Utility
```

| # | Macro | Qué hace | Por defecto |
|---|---|---|---|
| 1 | **CLOSE** | Nivel de todos los micros cercanos | arriba (0 dB) |
| 2 | **OVERHEAD** | Nivel de los overheads | arriba |
| 3 | **ROOM** | Nivel del room | arriba |
| 4 | **ROOM SMASH** | Compresión bestia del room (Glue 10:1, soft clip) | 0 = apagado |
| 5 | **DISTANCE** | Te alejas de la batería: bajan cercanos y OH, el room se queda | 0 |
| 6 | **DECAY** | Longitud de las colas; abajo = seco y corto | arriba = natural |
| 7 | **DYNAMICS** | Exagera la diferencia suave/fuerte (Vel › Vol) | 0 = como se tocó |
| 8 | **TUNE** | Afinación del kit, ±12 semitonos | centro |
| 9 | **WIDTH** | Anchura estéreo de OH y room; abajo = mono | centro = original |
| 10 | **HUMANIZE** | Velocity aleatoria: no suena siempre el mismo golpe | 0 |

Ajustes **por pad** (sin macro, a mano):

- **Balance de micros de una pieza**: faders de volumen de las cadenas dentro del pad.
- **Afinar una sola pieza**: nota *Play* del pad en la vista I/O del Drum Rack (60 = original).
- **Volumen de una pieza**: fader de la cadena del pad en el Drum Rack.

Las notas MIDI cortas no cortan las colas: el Sampler está configurado como one-shot
(decay y release largos), y DECAY las acorta cuando quieras.

### Velocity

Cada golpe se mide en sus micros cercanos. El más fuerte va a velocity 127 y cada 0,29 dB
menos baja un paso (`--vel-range-db 36`: 36 dB entre 127 y 1).

- `spread` (por defecto): se usan **todos** los golpes buenos, hasta 64 por pieza
  (`--max-layers`, máximo 127). Si hay más, se eligen repartidos de flojo a fuerte, y el más
  flojo y el más fuerte se quedan siempre. El orden de fuerza
  se respeta siempre y cada golpe queda lo más cerca posible de su nivel real; si varios suenan
  igual, se reparten en velocities vecinas. Con HUMANIZE funciona como un round-robin.
- `strict`: velocity exacta según nivel; si dos coinciden, se queda uno.
- `rank`: reparte los golpes por orden de 1 a 127, sin mirar el nivel (como la versión antigua).

Las zonas nunca se solapan y siempre cubren de 1 a 127.

---

## Qué hace por dentro

1. **Detecta los golpes** en los micros cercanos de cada pieza (envolvente de 1,5 ms; un
   ataque es una subida de 9 dB).
2. **Separa golpe y sangrado**: el micro del bombo también oye la caja. Un golpe es de una
   pieza si sus micros lo oyen al menos 10 dB más fuerte, cada uno en su escala, que los de
   las demás piezas. Si la diferencia es menor, han sonado a la vez y se descarta.
3. **Busca golpes ajenos** en OH/ROOM (platos, piezas sin micro). Tiene que superar en 3 dB el
   máximo de los últimos 80 ms, para no confundir la cola del room, que sube y baja, con un
   golpe nuevo.
4. **Planifica los cortes**: cada golpe va desde 3 ms antes del ataque hasta justo antes del
   siguiente evento de cualquier pieza (máximo 4 s).
5. **Corta todos los micros en las mismas muestras**. La cola termina donde el micro que más
   suena (normalmente el room) cae 60 dB, con fundido final de 15 ms.
6. **Normaliza** cada pieza con una sola ganancia para todos sus micros, así se mantienen el
   balance y la dinámica. Escribe con la profundidad de bits original (24-bit).
   Las pistas **mono duplicado** (estéreo con L = R, lo típico de un micro cercano) se guardan
   en mono: ocupan la mitad y suenan igual. Las de estéreo real (OH, room) siguen en estéreo.
   Se decide por pista, mirando el archivo entero; `--keep-stereo` lo desactiva.
7. **Monta el rack** clonando los presets de fábrica de tu Live 12.4 (Coral Kit, Sampler,
   Utility, Glue, Velocity). No se inventa ningún XML. Los samples van a
   `User Library/Samples/auto_sample/<kit>/` con rutas relativas a la User Library.
8. **Informe**: `kit.json` junto a los samples, con cada golpe, su nivel, su velocity y por
   qué se descartó si fue el caso.

Regenerar un kit crea otro con un número («drum_yy 2») y no toca el anterior: puede haber un set de
Live usando sus samples. `--force` sobrescribe el del mismo nombre.

---

## Instalación

```sh
/opt/homebrew/bin/python3.13 -m venv .venv
.venv/bin/pip install -e '.[dev]'
.venv/bin/python maxforlive/build_device.py --install   # device de Max for Live
.venv/bin/python -m pytest                              # tests
```

Necesita Ableton Live 12 Suite instalado en `/Applications`: de ahí salen las plantillas.
Si mueves la carpeta del proyecto, vuelve a ejecutar `build_device.py --install`, porque el
device guarda las rutas a este entorno.

Opciones útiles para afinar (`auto-sample --help` para todas):

| Opción | Para qué |
|---|---|
| `--rise-db 9` | Salto de sonido que cuenta como golpe; súbelo si salen golpes de más, bájalo si faltan |
| `--sep-db 10` | Exigencia contra el sangrado |
| `--floor-db -40` | Descarta golpes más flojos que esto, relativo al más fuerte |
| `--min-len 0.15` · `--pre-guard 0.08` | Espacio mínimo después y antes de cada golpe (s) |
| `--no-foreign` | No buscar golpes ajenos en OH/ROOM |
| `--sil-db -60` | Dónde termina la cola |

Comprobar un kit: `.venv/bin/python -m auto_sample.ableton.inspect kit.adg`

## Estructura

```
core/  plugin/  harness/   el plugin Toma, en Rust (ver CLAUDE.md)
src/auto_sample/           la versión de Python
  session.py        qué es cada archivo (pieza, micro, compartido)
  detect.py         golpes, sangrado y golpes ajenos
  plan.py           dónde empieza y acaba cada golpe
  velocity.py       capas y zonas de velocity
  render.py         cortar, recortar colas, normalizar, escribir
  notes.py          notas MIDI (General MIDI)
  pipeline.py       todo junto + informe
  cli.py            auto-sample
  ableton/
    live.py         dónde están Live y la User Library
    templates.py    plantillas sacadas de los presets de fábrica
    macros.py       las 10 macros (una tabla manda en todo)
    kit.py          montaje del Drum Rack
    xmltools.py     utilidades del XML de Ableton
    inspect.py      comprobaciones de un .adg
maxforlive/         device "Auto Sample" (Node for Max → CLI)
tests/              tests con tomas sintéticas
sessions/           tus grabaciones (no se versionan)
legacy/             la primera versión, como referencia
```
