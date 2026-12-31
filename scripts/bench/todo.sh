# Todas las medidas de un programa, repartidas en partes a la vez, cada una con su puerto y su carpeta.
# Uso, desde la raíz: bash scripts/bench/todo.sh <exe> <nombre> [partes…]
# Deja target/bench/<nombre>/<parte>.json. Compara siempre dos programas medidos con el mismo reparto.
set -u
export NODE_PATH="${NODE_PATH:-$(npm root -g)}"
exe=$1; name=$2; shift 2
out="target/bench/$name"; mkdir -p "$out"
[ $# -gt 0 ] || set -- inicio sitio memoria-pequena memoria-grande paginas-pequena,mediana paginas-grande paginas-aspx
port=9360
for part in "$@"; do
  port=$((port + 1))
  case $part in *-*) files=${part#*-} ;; *) files= ;; esac
  case $files in aspx) files=grande.aspx ;; '') files=pequena.html ;; *) files="${files//,/.html,}.html" ;; esac
  BENCH_PORT=$port BENCH_ONLY=${part%%-*} BENCH_FILES=$files timeout 170 \
    node scripts/bench/rendimiento.js "$exe" "$out/w-$part" "$out/$part.json" > "$out/$part.txt" 2>&1 &
done
wait
for part in "$@"; do echo "== $part"; grep -vE '^\s*$' "$out/$part.txt"; done
