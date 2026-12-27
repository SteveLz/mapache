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

1. Descarga la carpeta del complemento: la que tiene dentro un archivo
   `plugin.json`.
2. En **Ajustes → Complementos**, pulsa **Añadir desde una carpeta…** y elígela.
3. Lee qué es, quién lo ha hecho y a qué se conecta, y pulsa **Añadir y activar**.

Nadie lo ha revisado: añade solo complementos de gente de confianza, y
revisa lo que hacen antes de subir. Lo que subes es responsabilidad tuya.

Mapache guarda su propia copia, así que un cambio en la carpeta no hace nada
hasta que lo añadas otra vez. Solo tú puedes añadir o activar un complemento:
los agentes de IA no pueden.

## Usarlo

![Una herramienta de un complemento: su panel, los árboles que ha añadido y su paso en la pestaña Historial](images/plugin-tool.jpg)

- **Sus herramientas** están con las demás, cuando seleccionas lo que
  necesitan, y en la barra de comandos (`Ctrl+K` / `⌘K`). Si una cambia
  también objetos que no seleccionaste, Mapache te dice cuántos.
- **Sus acciones** tienen un botón en la pestaña **Problemas**, y están
  también en la barra de comandos. Lo que encuentra una se lista ahí: haz clic
  en una fila para ir a ella. El sitio web recibe la zona que ves en la
  pantalla, tu idioma y tu dirección de red.
- **Sus problemas** tienen un icono de enchufe en la pestaña **Problemas**.
  Nunca impiden subir, y se pueden ignorar como cualquier otro.

Si un complemento falla varias veces seguidas, Mapache lo desactiva. En
**Ajustes → Complementos** puedes ver su registro, volver a activarlo o
quitarlo. Lo que editó se queda.

## Hacer el tuyo

Basta con un archivo de JavaScript, sin instalar nada: [Writing a Mapache
plugin](../../../plugins/README.md) (en inglés) explica qué puede hacer un
complemento, dónde aparece en Mapache y cómo escribirlo, y comenta tres ejemplos
para empezar. Son solo ejemplos, no complementos oficiales de Mapache. La
[referencia](../../../plugins/REFERENCE.md) (en inglés) tiene cada campo y cada
límite.
