# Fase 25: los menores aplazados de la Fase 24

Estado: el usuario pidió el 2026-12-20 «continuar con los cambios planeados» antes de publicar una
versión con todo. Son los seis menores que la revisión final de la Fase 24 dejó aplazados.

## Por qué

Indentar y Reducir llegan en la próxima versión. Estos seis casos son raros, pero cada uno da al
usuario un resultado malo: un cierre de la aplicación, un espacio perdido que cambia un selector, un
valor que un navegador antiguo rechaza o una página de servidor reescrita sin su negativa.

## Qué cambia

1. **Pestaña de texto de una página de servidor** (`.aspx`, `.ascx`, `.master` abierta como pestaña):
   Indentar y Reducir dicen «Esta orden no está disponible en una página de servidor», igual que la
   página en el lienzo.
2. **Anidamiento extremo**: más de 256 niveles de llaves en CSS, LESS y SCSS, o de `[`/`{` en JSON,
   no se formatean. Antes desbordaban la pila y cerraban la aplicación. Ahora se dice «la línea N
   anida demasiados niveles». Un `<style>` así se salta y se avisa, como uno roto. El límite es el
   doble del de `serde_json` (128) y queda muy por encima de cualquier hoja o JSON real. Se prueba en
   un hilo con 1 MB de pila, la de la ventana principal en Windows.
3. **Escape dentro de un paréntesis**: en `:not(.a\  .b)` el `\ ` es un espacio escapado y el
   espacio siguiente separa dos selectores. Ya no se juntan en uno.
4. **Paréntesis de varias líneas** (mapas de SCSS, `repeat(…)` largos): al indentar conservan sus
   saltos de línea, con una tabulación por nivel de paréntesis bajo la sentencia y el cierre a la
   altura de la sentencia. Reducir los sigue dejando en una línea. Los que llevan comentarios `//`
   también se reindentan; antes se copiaban tal cual.
5. **`--e: ;`**: una propiedad personalizada vacía queda `--e: ` al reducir, no `--e:`, que algunos
   motores antiguos rechazan.
6. **Idiomas**: las claves `step.*` nuevas llevan la sangría de 4 espacios del resto, y en español
   los pasos se llaman «Indentar …» y «Reducir …» (también los de HTML), como en el menú.

## Fuera

- El desbordamiento de pila con miles de elementos HTML anidados: es del lector de páginas, no del
  formateador, y va en una incidencia aparte.

## Enfoques

Para el anidamiento se consideró aumentar la pila del hilo principal (no arregla nada: solo mueve el
límite) y reescribir los lectores sin recursión (mucho cambio para un caso que ningún archivo real
tiene). Se elige un límite con error, como hace `serde_json`.

Para los paréntesis de varias líneas se consideró copiarlos tal cual (no se ajusta la sangría al
cambiar de nivel, por ejemplo dentro de un `<style>`). Se elige reindentarlos por profundidad.
