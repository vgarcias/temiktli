# Fase 33 — Aplicar una plantilla a una página existente

**Para qué:** que una página hecha sin plantilla, o con otra, pase a depender de una plantilla del
sitio sin copiar su contenido a mano y sin perder nada sin avisar.

## Qué ve el usuario
Archivo → Aplicar plantilla… abre un formulario en el propio menú:

    Plantilla   [ base.dwt        ▾ ]
    Contenido a [ main            ▾ ]
    ⚠ Se pierde: class="inicio" de <body>; <link href="css/otra.css">
                               [ Aplicar ]

- La lista de plantillas sale de `Templates/` (lo que hay en disco). Una que no vale se ve desactivada,
  con el motivo.
- La lista de regiones son las editables del `<body>` que no están en una repetible. Empieza en la
  primera; con una sola no hay nada que elegir.
- Al cambiar cualquiera de las dos se recalcula lo que se pierde. Sin pérdidas, lo dice también.
- La página queda sin guardar; un solo Deshacer la devuelve como estaba, también con su bloqueo anterior.

## Reparto
**Página normal** (o con marcas de plantilla que no cuadran: se le quitan antes):
- Todo el contenido de `<body>`, tal como está escrito → la región elegida.
- `<title>` → en lugar del `<title>` de la región que lo tenga.
- `link`, `style`, `script`, `meta` y `base` del `<head>` → al final de la región editable del `<head>`
  que no sea la del título. Lo que la plantilla ya pone igual no se repite ni se nombra.

**Página que sale de una plantilla:**
- Cada región con el mismo nombre en la nueva conserva su contenido.
- Lo demás con contenido: del `<body>` (también las entradas de repetibles) → al final de la región
  elegida, en su orden; del `<head>` → como en una página normal.
- Lo que fijaba la plantilla anterior se sustituye. No cuenta como pérdida.

**Se pierde y se nombra:** atributos de `<html>` y `<body>` que la plantilla no tiene iguales; el título
si ninguna región lo admite; lo del `<head>` sin región, o que choca con algo que la plantilla fija (otro
`meta` con el mismo nombre); comentarios del `<head>`.

**Lo que había en la plantilla:** la región elegida pierde su contenido de ejemplo. Las demás regiones y
los parámetros toman lo de la plantilla; cada repetible, una entrada.

## Límites
- Página guardada, dentro del sitio. Ni de servidor, ni `.dwt`, ni `.lbi`. Una cada vez.
- La plantilla necesita una región en el `<body>` fuera de repetibles.
- Si la página y la plantilla no usan la misma codificación, se rechaza y se propone Convertir a UTF-8:
  la página declararía una codificación y se guardaría en otra.
- Los enlaces de la plantilla se ajustan a la carpeta de la página; los de la página no cambian.
- Los elementos de biblioteca que caen en una región conservan sus marcas y su bloqueo.
- Una cabecera y un pie propios salen repetidos junto a los de la plantilla.

## Alternativas
- **Todo el `<body>` a una región (elegida):** previsible, y del cuerpo no se pierde nada.
- **Adivinar qué partes coinciden:** evita la limpieza, pero un error borra contenido.
- **Asignar cada bloque a mano:** lo más preciso, con bastante más interfaz. Puede añadirse después.
