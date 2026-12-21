# Fase 26 — Plural `_few` del polaco y modo portable por el nombre del ejecutable

Diseño corto, aprobado por el usuario el 2026-12-21. Son las dos primeras mejoras opcionales que
quedaron de la paridad con Zahualli (`docs/fusion-paridad.md`); las otras tres (teclas F,
Propiedades por tipo de elemento, regiones opcionales y repetibles) se tratarán después, una a una.

## 1. Plural `_few` del polaco

**Por qué.** `tn()` (`crates/temiktli-core/src/i18n.rs`) y su gemelo de los webviews
(`crates/temiktli-shell/assets/i18n.js`) solo eligen entre `_one` (n = 1) y `_other`. El polaco
tiene una forma propia para los números que acaban en 2, 3 o 4, salvo 12, 13 y 14 («2 uszkodzone
linki», pero «5 uszkodzonych linków»), así que hoy dice «3 uszkodzonych linków», que está mal.

**Qué se hace.**
- Una función de categoría de plural por idioma: para `pl`, `one` si n = 1; `few` si n % 10 está
  en 2..=4 y n % 100 no está en 12..=14; `other` en lo demás (la categoría `many` de CLDR es la
  forma que ya llevan las claves `_other`). Los demás idiomas siguen con `one`/`other`.
- Si la categoría es `few` y el diccionario activo no tiene la clave `_few`, se usa `_other`. La
  clave `_few` se busca solo en el idioma activo, nunca en el inglés de respaldo.
- Lo mismo en `i18n.js`, con el código de `$meta.language` que ya trae el diccionario.
- `pl.json` gana `_few` en las claves cuya forma cambia (contadores de archivos, páginas, enlaces,
  avisos, reemplazos, y las frases «zostanie zamkniętych…» que concuerdan con el número). Las que
  ya valen para todos los números (las de dos puntos o con genitivo de negación) no lo necesitan.
- Prueba nueva: toda clave `_few` de cualquier idioma tiene su `_other`. Pruebas de la regla en
  Rust y en `i18n.test.js` (1, 2, 4, 5, 12, 14, 22, 112, 0).

**Fuera.** Otras reglas de plural (ruso, checo, árabe…): no hay esos idiomas. Un idioma de archivo
externo con código `pl-…` no hereda la regla (decisión del constructor: solo `pl` exacto).

## 2. Modo portable por el nombre del ejecutable

**Por qué.** Paridad con Zahualli (`docs/fusion-paridad.md` §3.3): allí el modo portable se activa
también si el nombre del ejecutable contiene «portable», sin necesidad de `portable.txt`.

**Qué se hace.**
- `config::data_dir_in` recibe la ruta del ejecutable: es portable si hay `portable.txt` junto a
  él **o** si el nombre del archivo (sin extensión) contiene «portable», sin distinguir mayúsculas
  (`Temiktli-Portable.exe`, `temiktli_portable`). Los datos van a `data` junto al ejecutable, como
  con `portable.txt`.
- Solo cuenta el nombre del ejecutable, no el de su carpeta.
- Pruebas: por nombre, con mayúsculas, sin la palabra y con la palabra solo en la carpeta.
- README (inglés y español) y `docs/fusion-paridad.md` (§3.3, tablas y filas de fases) lo dicen.

## Enfoques

Para las dos había una sola forma razonable:
- Plural: alternativa descartada, un sistema CLDR completo (crate `intl_pluralrules`): mucho para un
  solo idioma con tres formas, y `i18n.js` tendría que repetirlo con `Intl.PluralRules`, que da
  `many` en lugar de `other` y obligaría a renombrar claves.
- Portable: alternativa descartada, mirar también la carpeta: Zahualli solo mira el ejecutable.
