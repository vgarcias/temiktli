# Fase 10 — Copia del original al «actualizar enlaces» (diseño corto)

Fecha: 2026-12-08. Aprobado por el usuario el mismo día. Tamaño: cambio pequeño.

## Intención

Renombrar un archivo o una carpeta con «actualizar enlaces» reescribe en disco las páginas y hojas
cerradas que enlazan a lo renombrado (`fileops::relink_site`), sin guardar antes su original. Es la
única escritura de archivos del sitio que se salta la copia de la Fase 9, y choca con su primer
antiobjetivo: «sobrescribir un archivo que existía sin que quede copia de su original en algún
sitio». Esta fase cierra ese hueco.

## Objetivos

- Antes de reescribir cada archivo, `relink_site` guarda su original con `backups::keep_original`,
  igual que guardar (en la carpeta de copias; si no puede, al lado como `.bak`).
- Si la copia no se puede hacer en ningún sitio, ese archivo **no se reescribe**: va a
  `RelinkReport::failed` con el motivo, y la barra de estado lo dice con el aviso que ya existe
  (`status.renamed_links_failed`). Los demás archivos siguen.
- Si una copia se queda al lado del archivo, la barra de estado lo dice con `beside_note`.

## No objetivos

- Lo abierto en pestañas y el documento abierto: se actualizan en memoria y se guardan después
  por el camino normal, que ya hace la copia.
- Deshacer el renombrado si falla una copia.
- Los menores aplazados de la Fase 9 (M1 a M10).

## Antiobjetivos

- Reescribir un archivo sin que quede copia de su original en algún sitio.
- Que un fallo de la copia de un archivo detenga la actualización de los demás.

## Enfoques

1. **Copia dentro de `relink_site`, archivo a archivo (elegido).** Es lo mismo que guardar, con un
   resultado por archivo que ya se informa.
2. Copiar todos los afectados antes de renombrar y abortar si falla alguna: exige reordenar el
   renombrado (hoy los afectados se calculan después) y no protege más.
3. Escribir aunque falle la copia: incumple el antiobjetivo.

## Cómo (decidido)

- `relink_site(root, plan, skip, store: Option<&Path>)`: la carpeta de copias entra como
  parámetro para que `fileops` siga sin depender de la configuración y se pueda probar.
- `RelinkReport` gana `kept: Vec<backups::Kept>`; `main.rs` añade `beside_note(&report.kept)` al
  estado tras el renombrado.
- (Decisión mía) La ruta de cada archivo se construye por partes
  (`rel.split('/').fold(root, join)`, como `in_site` en `main.rs`), en vez de
  `root.join("blog/p.html")`: evita la trampa de las rutas `\\?\` de Windows.

## Pruebas

- De Rust, sobre `relink_site` con una carpeta de copias temporal: la copia del original queda en
  la carpeta de copias y el archivo se reescribe; un archivo que ya tiene copia no recibe otra; si
  la carpeta de copias no puede recibirla, queda como `.bak` y figura en `kept`; si no hay copia
  posible, el archivo no se toca y figura en `failed`.
- Sin e2e: «actualizar enlaces» pasa por un diálogo nativo, y el escenario «diálogos» no se
  ejecuta sin permiso del usuario. Queda como comprobación manual.

## Lo que queda al constructor

- Cómo provocar en una prueba que la copia no se pueda hacer en ningún sitio (por ejemplo, una
  carpeta con el nombre de la `.bak` y una carpeta de copias que no la admite).
- Actualizar el README (inglés y español) y `docs/fusion-paridad.md`.
