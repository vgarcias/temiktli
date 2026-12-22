# Fase 30 — Aviso de cambios en disco (diseño)

Aprobado el 2026-12-22.

## Intención
Si otro programa cambia un archivo abierto en Temiktli, hoy al guardar se escribe encima sin mirar y
ese cambio se pierde. Temiktli debe enterarse, y no pisar nunca nada sin preguntar.

## Enfoques
- **Comprobar en momentos concretos (elegido):** al volver a la ventana, al activar una pestaña y
  siempre antes de guardar. Sin dependencias nuevas.
- **Vigilar la carpeta continuamente:** avisa al instante, pero añade una dependencia, falla en
  unidades de red y aun así obliga a comprobar antes de guardar. Descartado.

## Comportamiento

| Situación | Qué pasa |
|---|---|
| Pestaña sin cambios propios | Se recarga sola, con aviso en la barra. Deshacer recupera el texto anterior. |
| Pestaña con cambios propios | Pregunta: «Recargar» (se puede deshacer) o «Conservar lo mío». |
| Varias con cambios propios | Una sola pregunta con la lista; la respuesta vale para todas. |
| Guardar sobre un archivo cambiado | Pregunta antes de escribir: «Sobrescribir» o «Cancelar». Si ya se eligió conservar esa misma versión, no repite. |
| «Guardar todo» | Pregunta por cada archivo en conflicto; los cancelados quedan en la lista de no guardados. |
| Archivo borrado o movido fuera | La pestaña sigue abierta y queda sin guardar, con aviso. Guardar lo vuelve a crear. |
| Archivo ilegible en ese momento | No se toca nada; se reintenta en la siguiente comprobación. |

- **Comparación:** primero fecha y tamaño; si difieren, el contenido. Ni lo que guarda Temiktli ni
  un cambio solo de fecha avisan.
- **Plantillas:** recargar una no actualiza sus páginas; eso ocurre solo al guardarla.
- **Botones:** en Windows los diálogos solo admiten los botones del sistema. «Recargar / Conservar lo
  mío» son Sí / No, y «Sobrescribir / Cancelar», Aceptar / Cancelar; el texto dice qué hace cada uno.
- Recargar relee también la codificación. Deshacer recupera el texto, no la codificación anterior.

## Fuera de alcance
Fusionar las dos versiones, mostrar diferencias y seguir archivos renombrados fuera.

## A criterio de quien lo construya
- Cómo se detecta la vuelta a la ventana: `WindowEvent::Focused` o, si con los webviews hijos no
  llega, un mensaje de las vistas. Hay que comprobarlo primero en la aplicación real.
- Dónde se guarda la huella de lo leído (en `Page` y en `TextBuf`).
- Los textos, en todos los idiomas de `locales/`, sin nombrar productos de terceros.
