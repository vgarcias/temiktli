# Fase 11 — Menores del guardado seguro (diseño corto)

Fecha: 2026-12-08. Aprobado por el usuario el mismo día. Tamaño: mediano (pulido).

## Intención

Cerrar los diez menores que la revisión de la Fase 9 dejó aplazados (M1 a M10, en
`.superpowers/sdd/2026-12-07-fase9-guardado-seguro/final-review.md`), para que el guardado seguro no
tenga huecos conocidos.

## Objetivos

- **M1.** El aviso de copia al lado (`status.saved_backup_beside`) empieza por `⚠` en los siete idiomas.
- **M2.** La copia es atómica: se escribe en un temporal junto a su destino y se renombra; si algo
  falla, no queda ni el destino ni el temporal.
- **M3.** Solo un *archivo* `<nombre>.bak` cuenta como copia de antes (`is_file`, no `exists`).
- **M4.** Al vaciar el documento en la vista de código y pegar después, conserva su fin de línea: el
  documento recuerda el último; mientras el texto no tiene ningún salto de línea se usa ese; al
  cargar otro documento se recalcula.
- **M6.** Abrir la carpeta de copias con éxito deja el aviso «Carpeta de copias abierta» (clave
  nueva), en vez de vaciar la barra.
- **M7.** `open_folder` lanza `%SystemRoot%\explorer.exe` (si la variable falta, `explorer`) y pasa
  la ruta como `OsString`, sin convertirla a texto.
- **M8.** Mudar dice el motivo del primer fallo cuando alguna `.bak` no se pudo mudar.
- **M9.** Pruebas: la rama `Err` de `keep_original` (posible en todas las plataformas tras M3) y su
  efecto en la e2e `copias` (no se guarda nada); la rama «no se pudo borrar el origen» de
  `copy_then_remove` (Windows: origen de solo lectura; Unix: carpeta sin escritura). Lo que ve el
  usuario con la reserva de una pestaña ya lo cubrió I1.
- **M10.** README (inglés y español): una `.bak` mudada con destino ocupado queda como `nombre.2`.
  `docs/fusion-paridad.md`: los párrafos de las Fases 9 y 10 van detrás de la frase «Hace falta
  decidir cuáles entran…». `main.rs`: sin líneas en blanco dobles.
- **M5 (sin cambio de código).** El README explica que un documento con fines de línea mezclados
  toma el de la mayoría al editarlo en el código o al reemplazar en él.

## No objetivos

- Conservar fines de línea mezclados (M5): decisión del usuario, sigue el supuesto 10 de la Fase 9.
- Cambiar `save_tabs` para que anuncie una copia hecha antes de un fallo de escritura (no juzgado 1
  de la Fase 10).

## Antiobjetivos

- Que un fallo a mitad de copia deje algo que luego pase por «ya hay copia».
- Guardar un archivo sin copia de su original en algún sitio.

## Enfoques

- M2: temporal + renombrar (elegido) frente a comprobar el tamaño tras copiar (no protege de un
  corte del programa a mitad de copia).
- M6: aviso propio (elegido) frente a dejar el anterior (mostraría un «Todavía no hay copias» ya
  falso).
- El resto tiene un único arreglo razonable.

## Lo que queda al constructor

- El nombre del temporal de M2 (que no choque con una copia ni con un `nombre.2`).
- Dónde guarda la aplicación el último fin de línea (M4) y en qué puntos de carga se recalcula.
- La forma del motivo en M8 (clave nueva o parámetro).
- Textos nuevos en los siete idiomas con `add_keys.py`/`set_keys.py`.
