# Aceras (módulo)

[English](../../modules/sidewalks.md) · Español

Mapea aceras, pasos peatonales y bordillos, ya sea como etiquetas en la
calle o trazados como vías peatonales independientes. Activa el módulo
en **Ajustes → Módulos** (en **Ajustes → Módulos → Aceras** puedes
ajustar las anchuras por defecto usadas en calles sin etiquetas `width`
ni `lanes`).

## Las aceras de una calle

Selecciona una calle para abrir el panel **Aceras** con la sección
transversal mirando en el sentido de la vía (según sus flechas en el
mapa). Haz clic en el lado izquierdo, el derecho o la calzada (para
ambos) e indica si tiene acera (**Desconocido** / **Ninguna** /
**Acera** / **Dibujada aparte**), así como su superficie, anchura y estado.
Esto escribe `sidewalk:both|left|right` junto con `:surface`, `:width` y
`:smoothness`.

Cuando un lado tiene la acera trazada por separado, el panel lista las
vías de acera que discurren junto a ese lado; haz clic en cualquiera
para seleccionarla. Debajo de cada una verás los avisos de este módulo
y, con el módulo [Ontologías](ontologies.md) activado, las claves
adicionales que esperan los packs activos (como la falta de `surface` o
un paso peatonal sin unir).

Al marcar un lado como **Dibujada aparte**, su superficie, ancho y estado pasan
a la acera que discurre junto a él, que conserva los que ya tenga. Se quedan en
la calle mientras no haya ninguna, o si discurre sobre todo junto a otras calles.
El panel muestra entonces lo que está **Todavía en la calle**, con **Pasar a la
acera** cuando haya una que pueda recibirlo.

Si una calle dice que la acera de un lado está **Dibujada aparte** y ahí no hay
ninguna `footway=sidewalk`, **Problemas** te avisa. Cuando junto a ese borde
hay una `highway=footway` sin más, **Corregir** la etiqueta como acera; si no,
dibuja una. Pasa antes el puntero por **Corregir**: una vía peatonal cercana a
la calle no siempre es su acera, y la etiqueta se pone en toda ella. Divídela
antes si una parte se aleja de la calle. El panel ofrece lo mismo con
**Etiquetarla como acera**, que además marca el lado como **Dibujada aparte**.
Si esa vía peatonal no es la acera, dibújala con **Crear vía de acera**.

**Crear vía de acera** dibuja una vía `footway=sidewalk` a lo largo de
ese lado; pasa el puntero sobre el botón para previsualizarla en el mapa.
Abre **Opciones**, debajo, para elegir la **Distancia a la calle** y la
**Distancia a los edificios**, y si se crean también pasos peatonales en
los cruces (**Con pasos peatonales sobre las calles**, marcado por
defecto), dejando su tipo pendiente para que lo revises.

![Una calle seleccionada: el panel Aceras con la acera de cada lado](../images/sidewalks.jpg)

## Pasos peatonales

Selecciona una intersección de calles (o un paso peatonal existente) y
**Pasos peatonales** mostrará cada calle con su paso. Elige una calle e
indica si su paso tiene **Semáforo**, qué **Marcas** lleva, cómo son sus
**Bordillos** y si tienen pavimento táctil. Un paso lejos de cualquier
intersección tiene las mismas opciones, sin el dibujo.

**Dibujar paso peatonal** añade uno donde no lo hay: una vía
`footway=crossing` que atraviesa la calzada, con nodos `barrier=kerb` en
ambos bordillos y lo demás como **Desconocido**, para que lo completes.
**Eliminar paso peatonal** lo quita.

Cada opción escribe solo su etiqueta, a la vez en el nodo y en la vía del
paso: `crossing:signals` para el semáforo y `crossing:markings` para las
marcas (**Marcado** es `yes`, para marcas de otro tipo o de tipo
desconocido). Los bordillos y el pavimento táctil van en los nodos de
bordillo; **Diferentes** indica que los dos bordillos no coinciden. Los
pasos nuevos no llevan `crossing=*`, cuyos valores para esto están
obsoletos desde diciembre de 2026. Si un paso ya la tiene, se conserva
mientras no contradiga lo que elijas. Con el panel abierto, **Campos** no
repite el semáforo ni las marcas.

## Editar una acera trazada por separado

Selecciona una acera trazada por separado para abrir el panel **Acera**,
que muestra su distancia respecto a la calle y ofrece tres herramientas
geométricas que conservan las conexiones con pasos peatonales y
senderos:

- **Mover libremente**: haz clic en el mapa para desplazar lateralmente
  toda la acera hasta pasar por ese punto, deslizando con ella los pasos
  peatonales y senderos conectados.
- **Paralela a la calle**: iguala la separación de toda la acera con la
  calle usando la distancia de su punto más cercano.
- **Dividir por fachadas**: divide la acera en un tramo por cada fachada
  contigua (útil cuando la superficie o la anchura cambian a lo largo de
  la manzana).

## Muchas calles a la vez

Selecciona varias calles (`Mayús` + arrastrar un recuadro) y pulsa
**Crear vías de acera** para generar aceras en cada lado no etiquetado
con `no`, pasos peatonales en las intersecciones y esquinas conectadas:
una red peatonal completa en un solo paso deshacible. Los pasos
generados empiezan sin tipo definido para que revises cada uno.

No se dibuja acera junto a una `highway=footway` sin más, que puede ser ya
una. El panel dice cuántas hay, con un botón para seleccionarlas.
Compruébalas, etiqueta con `footway=sidewalk` las que sean aceras y genera
después: los pasos peatonales solo se unen a las que tienen esa etiqueta.

Generar las aceras de muchas calles cuenta como edición automatizada si
no compruebas cada una, así que el panel y **Revisar y subir** te lo
recuerdan ([Comprobar y subir](../checking-and-uploading.md)).

## Consejos

- **Vista → Colorear aceras por superficie** pinta las aceras y pasos
  peatonales según su valor de `surface` (en magenta destacan las vías
  que aún no tienen superficie mapeada). Las nuevas conservan el resaltado
  de **Resaltar objetos nuevos**, con el color de su superficie alrededor.
- Con una capa de fotos a pie de calle activa, el panel de la calle
  lista las fotos de Mapillary y Panoramax a menos de 20 m para
  comprobar superficies y bordillos sobre el terreno.
- Las comprobaciones avisan de pasos peatonales de tipo desconocido o
  sin nodos de bordillo, `kerb=*` etiquetado en vías en lugar de nodos,
  extremos desconectados y aceras o pasos sin `surface`.
- Puedes cargar predicciones externas de superficie (como puntos
  GeoJSON con una propiedad `surface` generados por un clasificador de
  IA como Deep Pavements) como capa de referencia: haz clic en su fila
  en **Capas** para copiar `surface` a las aceras cercanas sin
  superficie.
