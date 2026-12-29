# Fase 40 — Colores sin parones en páginas muy grandes: plan

> **Para quien lo ejecute:** superpowers:executing-plans, tarea a tarea.

**Objetivo:** al dejar de escribir en una página enorme solo se colorea lo que cambió, sin parar la vista.

**Diseño:** `docs/superpowers/specs/2026-12-28-fase40-colores-a-trozos-design.md`

## Restricciones
Ninguna biblioteca nueva; commits en español y solo en local; JavaScript con Node 24 y 26; mismos colores finales que hoy.

## La regla
Los colores de un archivo largo son `{ html, open, start, dirty, sure }`: por línea, su HTML (`null`: sin leer), lo que viene abierto y si es punto de partida; `dirty`, los tramos de líneas por revisar, y `sure`, la línea en que se quedó una lectura a medias. **Todo lo anterior al primer tramo de `dirty` es exacto**, y lo de fuera de los tramos vale desde cualquiera de sus puntos de partida.

## A qué atender
- Abrir un comentario y cerrarlo antes de que acabe la lectura.
- Dos cambios lejanos antes de la pausa.
- Borrar las últimas líneas, o todo el texto.
- Cambiar de pestaña a otra página enorme a media lectura.
- Plegar y desplegar con la lectura a medias.

### Tarea 1: `highlight.js`
**Produce:** `highlightPage(src, kind, from, stop)` → `{ html, end }`; `kind`: `'html'`, `'asp'` o `'php'`. `stop(i)` se llama en cada principio de línea fuera de todo y, si da `true`, se para ahí.
### Tarea 2: `codewin.js`
**Produce:** `blank(n)`, colores sin leer; `replace(colors, change)`, líneas cambiadas sin leer; `patch` conserva `start` y `dirty`; `recolor(colors, text, at, read, late)` avanza hasta que `late()` y devuelve las líneas tocadas `{ from, to }`.
- [ ] Prueba: cambios al azar seguidos, con lecturas dejadas a medias, dan los colores de siempre en los cuatro lenguajes.
### Tarea 3: `code.html`
- [ ] Al abrir, hasta 100 ms de una vez y el resto en trozos de 8 ms; al escribir, en la pausa de 250 ms.
### Tarea 4: en la aplicación
- [ ] En `muy-grande`: el parón de la pausa, y un comentario al principio que cambia el final y se deshace.
- [ ] Medir antes y después; todas las pruebas; revisión independiente.
