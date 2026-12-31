# Medir el rendimiento

Con la aplicación real, por su puerto de depuración, y con el núcleo por separado. Los sitios de prueba
se crean en la carpeta de trabajo; no se tocan los datos del usuario.

## La aplicación

El puerto solo existe con `debug_assertions`, así que se compila en release con ellas:

```
cargo build --release -p temiktli-shell --target-dir target/perf --config 'profile.release.package.temiktli-shell.debug-assertions=true'
export NODE_PATH="$(npm root -g)"        # con playwright instalado
bash scripts/bench/todo.sh <exe> <nombre> [partes…]
```

`todo.sh` reparte las partes a la vez (unos 2,5 minutos) y las deja en `target/bench/<nombre>/`. Para una
sola, sin nada más en marcha:

```
BENCH_ONLY=paginas BENCH_FILES=grande.html node scripts/bench/rendimiento.js <exe> <carpeta>
```

## El núcleo

```
cargo run --release -p temiktli-core --example medir
```

## Cómo comparar

- Las dos versiones, con el mismo reparto y sin compilar nada mientras. Con todas las partes a la vez los
  tiempos salen entre el doble y el triple que a solas.
- Alternando versiones y repitiendo: una diferencia que no se repite es ruido.
- Unos 25 s después de abrir una página grande el motor web hace una limpieza de memoria (1 o 2 s de
  procesador, libera unos 220 MB). La memoria y el procesador «en reposo» cambian según caiga dentro o
  fuera de la medida.
