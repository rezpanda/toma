# legacy

Primera versión, guardada como referencia. **No usar**: la sustituye `auto-sample`.

- `auto_hits_aubio_cli.py` — cortaba con `aubiocut` y repartía la velocity por orden.
- `create_adg_structured.py` — montaba el Drum Rack clonando `ref.xml`.

Problemas conocidos que arregla la versión nueva: salida en 16-bit desde fuentes de 24-bit,
zonas de velocity solapadas con más de 127 golpes, micro de referencia elegido al azar,
colas del room cortadas por el golpe siguiente y macros en distinto orden en cada pad.
