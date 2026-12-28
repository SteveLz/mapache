# Complementos

[English](../plugins.md) · Español

> [!IMPORTANT]
> **Los complementos son experimentales.** Uno hecho ahora puede dejar de
> funcionar en una versión posterior de Mapache.

Un complemento es algo que otra persona ha hecho para Mapache:
herramientas, que trabajan con lo que seleccionas; comprobaciones, que añaden
avisos y notas a la pestaña **Problemas**; o acciones, que preguntan a un
sitio web por la zona que estás viendo. Mapache no trae ninguno.

Un complemento trabaja con los datos que tienes abiertos y propone
ediciones, que puedes deshacer. No puede abrir tus archivos ni subir cambios.
Solo se conecta a los sitios web que indica antes de que lo añadas, y esos
sitios nunca reciben los datos que tienes abiertos.

![Ajustes → Complementos, con dos complementos añadidos](images/plugins.jpg)

## Añadir uno

1. En **Ajustes → Complementos**, pulsa **Añadir desde una dirección…**.
2. Pega la dirección que da su autor: su página de GitHub, o la de su archivo
   `plugin.json` en cualquier sitio. Pulsa **Descargar**.
3. Lee qué es, quién lo ha hecho, de dónde se ha descargado y a qué se conecta,
   y pulsa **Añadir y activar**. Nada suyo se ejecuta antes.

Si tienes su carpeta, la que tiene dentro un archivo `plugin.json`, pulsa
**Añadir desde una carpeta…**.

Nadie lo ha revisado: añade solo complementos de gente de confianza, y
revisa lo que hacen antes de subir. Lo que subes es responsabilidad tuya.

Mapache guarda su propia copia, así que un cambio en la carpeta o en la dirección
no hace nada hasta que lo añadas otra vez. Para uno de una dirección,
pulsa **Buscar una versión nueva** en **Ajustes → Complementos**: Mapache no la
busca por su cuenta. Si la hay, te pregunta como cuando lo añadiste, y marca como
**Nuevo** lo que no hace la versión que tienes, como conectarse a otro sitio. La
que tienes sigue funcionando hasta que pulses **Actualizar**.

Solo tú puedes añadir o activar un complemento:
los agentes de IA no pueden.

## Usarlo

![Una herramienta de un complemento: su panel, los árboles que ha añadido y su paso en la pestaña Historial](images/plugin-tool.jpg)

- **Sus herramientas** están con las demás, cuando seleccionas lo que
  necesitan, y en la barra de comandos (`Ctrl+K` / `⌘K`). Si una cambia
  también objetos que no seleccionaste, Mapache te dice cuántos.
- **Sus acciones** tienen un botón en la pestaña **Problemas**, y están
  también en la barra de comandos. Lo que encuentra una se lista ahí y, mientras
  la lista está abierta, se marca en el mapa: haz clic en una fila para ir a
  ella, o en una marca para seleccionar aquello de lo que trata. Una marca con un
  número es de varios, y cada clic pasa al siguiente. Con `⇧`+clic seleccionas
  lo que hay debajo. Si la fila tiene un botón **Corregir**, pasa el puntero por
  él para ver qué cambiaría, en palabras y en el mapa. Un clic hace ese cambio,
  que puedes deshacer: mira antes si es correcto. El complemento puede
  descartar lo que ya no se aplica a tus datos, y la lista te dice cuántos ha
  descartado. El sitio web recibe la zona que ves en la pantalla, tu idioma y tu
  dirección de red.
- **Sus problemas** tienen un icono de enchufe en la pestaña **Problemas**.
  Nunca impiden subir, y se pueden ignorar como cualquier otro. Si una
  comprobación falla o está desactivada por fallar, la pestaña y **Revisar y
  subir** dicen qué quedó sin comprobar.

Si una herramienta, una comprobación o una acción de un complemento falla varias
veces seguidas, Mapache la desactiva y lo demás sigue funcionando. En **Ajustes →
Complementos** puedes ver cuál es, leer el registro del complemento, volver a
activarla o quitar el complemento. Lo que editó se queda.

## Hacer el tuyo

Basta con un archivo de JavaScript, sin instalar nada: [Writing a Mapache
plugin](../../../plugins/README.md) (en inglés) explica qué puede hacer un
complemento, dónde aparece en Mapache y cómo escribirlo, y comenta cinco ejemplos
para empezar. Son solo ejemplos, no complementos oficiales de Mapache. La
[referencia](../../../plugins/REFERENCE.md) (en inglés) tiene cada campo y cada
límite.
