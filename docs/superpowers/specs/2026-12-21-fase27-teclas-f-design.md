# Fase 27 — Teclas F para paneles y órdenes

Diseño corto, aprobado por el usuario el 2026-12-21. Tercera de las mejoras opcionales de la
paridad con Zahualli (`docs/fusion-paridad.md`, fila «Atajos de teclado»).

## Por qué
Zahualli tiene la distribución de teclas F de Dreamweaver para llegar a cada panel y a unas cuantas
órdenes sin el ratón. Temiktli solo tiene F12 (vista previa, copiada en 5 webviews), F3 / Mayús+F3
en la vista de código y F2 en Archivos.

## Qué se hace

| Tecla | Hace |
|---|---|
| F1 | Abre el menú Ayuda (la lista de atajos) |
| F4 | Muestra u oculta el panel lateral (`prefs.show_panel`, se guarda) |
| F5 | Actualizar: vuelve a leer los archivos del sitio y recarga el lienzo (imágenes o CSS cambiados fuera) |
| F8 | Sección Archivos |
| Ctrl+F2 | Sección Insertar |
| Ctrl+F3 | Sección Propiedades |
| Ctrl+F7 | Sección DOM |
| Mayús+F11 | Sección Estilos |
| Mayús+F9 | Abre el menú Fragmentos |
| F12 | Vista previa en el navegador (como ahora) |

- **Tecla de sección** (decisión del usuario, opción A): enciende el panel si estaba apagado, quita
  la sección de las ocultas por Preferencias (se guarda), la despliega si estaba plegada, la lleva a
  la vista y pone el foco en su botón. Si ya está desplegada y a la vista, solo recibe el foco:
  nunca se pliega.
- **Una sola regla** `assets/fkeys.js` (como `zoom-key.js`): traduce un `keydown` en el mensaje a
  Rust. Va en el lienzo, la vista de código, el panel, la barra y los menús; sustituye los F12
  repetidos. La ventana Preferencias no la lleva.
- F5 (con cualquier modificador salvo Alt) y F7 sola o con Mayús nunca llegan al navegador
  interno: WebView2 recargaría la vista o propondría la navegación con cursor.
- Ayuda: grupo nuevo «Paneles» con las teclas. Vista → Panel lateral muestra «F4».
- Sin cambios: F3 / Mayús+F3 solo en la vista de código; F2 renombra en Archivos; Mayús+F10 abre
  el menú contextual en Archivos.

## Fuera
Teclas configurables; F-teclas en la ventana Preferencias; F3 en el lienzo (no tiene búsqueda).

## Enfoques
- **Elegido:** regla JS común inyectada en cada webview, como el zoom: es el mecanismo que ya usa el
  proyecto para atajos que valen en todas las vistas.
- Descartado: atajos globales desde Rust; wry no los da sin un menú nativo y Temiktli no lo tiene.
- Decisión de la sección ya visible: A (solo foco) frente a B (plegarla, como interruptor); el
  usuario eligió A, como Dreamweaver.

## Para el constructor
- Cómo apagar F5/F7 de WebView2: `preventDefault` en el `keydown` y, si no basta, la opción de
  wry para desactivar las teclas del navegador en Windows (comprobando que no quita nada que
  Temiktli use).
- `reveal_section` no enciende el panel a propósito (hay una prueba): las teclas usan una función
  propia.
