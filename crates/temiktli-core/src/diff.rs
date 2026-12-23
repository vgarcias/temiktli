//! Comparar dos textos por líneas (Fase 37): filas alineadas (igual, cambiada, quitada, añadida)
//! con el trozo cambiado dentro de la línea. Las filas no copian texto: dicen qué bytes de cada
//! lado ocupan, así que juntando las líneas de un lado sale su texto tal cual.

use similar::{Algorithm, DiffOp, capture_diff_slices_deadline};
use std::borrow::Cow;
use std::ops::Range;
use std::time::{Duration, Instant};

/// Qué no cuenta como diferencia.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Options {
    /// Los espacios del principio y del final de cada línea, y que entre dos palabras haya más o
    /// menos (no que haya o no).
    pub ignore_space: bool,
    /// Con qué acaba cada línea: `\n`, `\r\n`, `\r` o nada (la última).
    pub ignore_eol: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Equal,
    Changed,
    Removed,
    Added,
}

/// Una línea de un lado. Las posiciones son bytes de su texto.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cell {
    /// La línea entera, con su fin de línea.
    pub line: Range<usize>,
    /// Dónde acaba lo escrito (donde empieza el fin de línea).
    pub end: usize,
    /// Los trozos que cambiaron respecto a la del otro lado, en orden.
    pub marks: Vec<Range<usize>>,
}

/// Una fila: la línea de antes (`left`) y la de ahora (`right`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub kind: Kind,
    pub left: Option<Cell>,
    pub right: Option<Cell>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Diff {
    pub rows: Vec<Row>,
    /// Se acabó el plazo: las filas siguen siendo ciertas, pero puede haber cambios de más.
    pub approximate: bool,
}

/// Las líneas de `text`: dónde empieza, dónde acaba lo escrito y dónde acaba con su fin de línea.
fn lines(text: &str) -> Vec<(usize, usize, usize)> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut start = 0;
    while start < bytes.len() {
        let end = bytes[start..].iter().position(|&b| b == b'\n' || b == b'\r').map_or(bytes.len(), |i| start + i);
        let next = match &bytes[end..] {
            [b'\r', b'\n', ..] => end + 2,
            [] => end,
            _ => end + 1,
        };
        out.push((start, end, next));
        start = next;
    }
    out
}

fn line_key<'a>(text: &'a str, &(start, end, next): &(usize, usize, usize), opts: Options) -> (Cow<'a, str>, &'a str) {
    let body = &text[start..end];
    let body = if opts.ignore_space {
        Cow::Owned(body.split_whitespace().collect::<Vec<_>>().join(" "))
    } else {
        Cow::Borrowed(body)
    };
    (body, if opts.ignore_eol { "" } else { &text[end..next] })
}

/// Compara `a` (lo de antes) con `b`. Pasado `time`, lo que falte se resuelve por las bravas.
pub fn compare(a: &str, b: &str, opts: Options, time: Duration) -> Diff {
    let deadline = Instant::now() + time;
    let (la, lb) = (lines(a), lines(b));
    let ka: Vec<_> = la.iter().map(|l| line_key(a, l, opts)).collect();
    let kb: Vec<_> = lb.iter().map(|l| line_key(b, l, opts)).collect();
    let ops = capture_diff_slices_deadline(Algorithm::Myers, &ka, &kb, Some(deadline));
    let approximate = Instant::now() >= deadline;

    let cell = |&(line, end, next): &(usize, usize, usize)| Cell { line: line..next, end, marks: Vec::new() };
    let mut rows = Vec::with_capacity(la.len().max(lb.len()));
    for op in ops {
        let (old, new) = (op.old_range(), op.new_range());
        if matches!(op, DiffOp::Equal { .. }) {
            for (i, j) in old.zip(new) {
                rows.push(Row { kind: Kind::Equal, left: Some(cell(&la[i])), right: Some(cell(&lb[j])) });
            }
            continue;
        }
        // Las quitadas y las añadidas de un mismo sitio se emparejan en orden: son las cambiadas.
        for k in 0..old.len().max(new.len()) {
            let mut left = (k < old.len()).then(|| cell(&la[old.start + k]));
            let mut right = (k < new.len()).then(|| cell(&lb[new.start + k]));
            let kind = match (&mut left, &mut right) {
                (Some(l), Some(r)) => {
                    let (ml, mr) = inline(&a[l.line.start..l.end], &b[r.line.start..r.end], opts, deadline);
                    l.marks = ml.into_iter().map(|m| m.start + l.line.start..m.end + l.line.start).collect();
                    r.marks = mr.into_iter().map(|m| m.start + r.line.start..m.end + r.line.start).collect();
                    Kind::Changed
                }
                (Some(_), None) => Kind::Removed,
                _ => Kind::Added,
            };
            rows.push(Row { kind, left, right });
        }
    }
    Diff { rows, approximate }
}

/// Más trozos que estos en una línea no se distinguen: se marca de la primera a la última.
const MAX_TOKENS: usize = 2_000_000;

/// Palabras, grupos de espacios y cada otro signo por separado.
fn tokens(line: &str) -> Vec<Range<usize>> {
    let class = |c: char| {
        if c.is_alphanumeric() || c == '_' { 1 } else if c.is_whitespace() { 2 } else { 0 }
    };
    let mut out: Vec<Range<usize>> = Vec::new();
    let mut last = 0;
    for (i, c) in line.char_indices() {
        let k = class(c);
        match out.last_mut() {
            Some(t) if k != 0 && k == last => t.end = i + c.len_utf8(),
            _ => out.push(i..i + c.len_utf8()),
        }
        last = k;
    }
    out
}

/// Lo que cambia entre dos líneas: los trozos de cada una.
fn inline(a: &str, b: &str, opts: Options, deadline: Instant) -> (Vec<Range<usize>>, Vec<Range<usize>>) {
    let (ta, tb) = (tokens(a), tokens(b));
    let ignore = opts.ignore_space;
    fn key<'a>(text: &'a str, t: &Range<usize>, ignore: bool) -> &'a str {
        let s = &text[t.clone()];
        if ignore && s.starts_with(char::is_whitespace) { " " } else { s }
    }
    let ka: Vec<&str> = ta.iter().map(|t| key(a, t, ignore)).collect();
    let kb: Vec<&str> = tb.iter().map(|t| key(b, t, ignore)).collect();
    // El principio y el final comunes se apartan antes: es casi siempre casi toda la línea.
    let head = ka.iter().zip(&kb).take_while(|(x, y)| x == y).count();
    let tail = ka[head..].iter().rev().zip(kb[head..].iter().rev()).take_while(|(x, y)| x == y).count();
    let (ma, mb) = (head..ka.len() - tail, head..kb.len() - tail);
    let ops = if ma.len() + mb.len() <= MAX_TOKENS && Instant::now() < deadline {
        capture_diff_slices_deadline(Algorithm::Myers, &ka[ma.clone()], &kb[mb.clone()], Some(deadline))
    } else {
        vec![DiffOp::Replace { old_index: 0, old_len: ma.len(), new_index: 0, new_len: mb.len() }]
    };
    let (mut left, mut right) = (Vec::new(), Vec::new());
    for op in ops.iter().filter(|op| !matches!(op, DiffOp::Equal { .. })) {
        mark(&mut left, a, &ta[ma.clone()][op.old_range()], opts);
        mark(&mut right, b, &tb[mb.clone()][op.new_range()], opts);
    }
    (left, right)
}

/// Añade el trozo que ocupan `tokens`, pegado al anterior si se tocan.
fn mark(out: &mut Vec<Range<usize>>, line: &str, tokens: &[Range<usize>], opts: Options) {
    let (Some(first), Some(last)) = (tokens.first(), tokens.last()) else { return };
    let range = first.start..last.end;
    if opts.ignore_space && line[range.clone()].trim().is_empty() {
        return;
    }
    match out.last_mut() {
        Some(prev) if prev.end >= range.start => prev.end = range.end,
        _ => out.push(range),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Seg {
    Plain,
    Mark,
    /// Aquí falta un trozo de la línea (su texto va vacío).
    Cut,
}

/// Una línea partida para enseñarla. Si pasa de `limit` bytes solo salen los alrededores de sus
/// cambios (o su principio), y nunca más de unas cuatro veces `limit`: una página minificada de
/// una sola línea no se manda entera. `marks` son posiciones dentro de `line`.
pub fn segments<'a>(line: &'a str, marks: &[Range<usize>], limit: usize) -> Vec<(Seg, &'a str)> {
    let floor = |mut i: usize| {
        i = i.min(line.len());
        while !line.is_char_boundary(i) {
            i -= 1;
        }
        i
    };
    // Los trozos de la línea que se enseñan.
    let mut windows: Vec<Range<usize>> = Vec::new();
    if line.len() <= limit {
        windows.push(0..line.len());
    } else if marks.is_empty() {
        windows.push(0..floor(limit));
    } else {
        let around = limit / 4;
        let mut shown = 0;
        for m in marks {
            let from = floor(m.start.saturating_sub(around));
            let to = floor((m.end + around).min(m.start + limit));
            let from = from.max(windows.last().map_or(0, |w| w.end));
            if to <= from {
                continue;
            }
            shown += to - from;
            match windows.last_mut() {
                Some(w) if w.end == from => w.end = to,
                _ => windows.push(from..to),
            }
            if shown >= limit * 3 {
                break;
            }
        }
    }
    let mut out = Vec::new();
    let mut done = 0;
    for w in windows {
        if w.start > done {
            out.push((Seg::Cut, ""));
        }
        let mut at = w.start;
        for m in marks.iter().filter(|m| m.end > w.start && m.start < w.end) {
            let (from, to) = (m.start.max(at), m.end.min(w.end));
            if from > at {
                out.push((Seg::Plain, &line[at..from]));
            }
            if to > from {
                out.push((Seg::Mark, &line[from..to]));
            }
            at = at.max(to);
        }
        if w.end > at {
            out.push((Seg::Plain, &line[at..w.end]));
        }
        done = w.end;
    }
    if done < line.len() {
        out.push((Seg::Cut, ""));
    }
    out
}


#[cfg(test)]
mod tests {
    use super::*;

    const LONG: Duration = Duration::from_secs(20);

    fn run(a: &str, b: &str) -> Diff {
        compare(a, b, Options::default(), LONG)
    }

    fn kinds(d: &Diff) -> Vec<Kind> {
        d.rows.iter().map(|r| r.kind).collect()
    }

    fn marked<'a>(src: &'a str, cell: &Option<Cell>) -> Vec<&'a str> {
        cell.as_ref().expect("celda").marks.iter().map(|m| &src[m.clone()]).collect()
    }

    fn rebuild(src: &str, cells: impl Iterator<Item = Option<Cell>>) -> String {
        cells.flatten().map(|c| &src[c.line]).collect()
    }

    #[test]
    fn rows_are_aligned_and_each_kind_is_told() {
        let d = run("uno\ndos\ntres\n", "uno\ndos\ntres\ncuatro\n");
        assert_eq!(kinds(&d), [Kind::Equal, Kind::Equal, Kind::Equal, Kind::Added]);
        let d = run("uno\nfuera\ndos\n", "uno\ndos\n");
        assert_eq!(kinds(&d), [Kind::Equal, Kind::Removed, Kind::Equal]);
        assert_eq!((d.rows[1].right.clone(), d.rows[1].left.as_ref().map(|c| c.line.clone())), (None, Some(4..10)));
        assert!(run("", "").rows.is_empty() && !run("a\n", "a\n").approximate);
    }

    #[test]
    fn a_changed_line_marks_only_what_changed() {
        let (a, b) = ("<p class=\"uno\">Hola, mundo</p>", "<p class=\"dos\">Hola, gran mundo</p>");
        let d = run(a, b);
        assert_eq!(kinds(&d), [Kind::Changed]);
        assert_eq!(marked(a, &d.rows[0].left), ["uno"]);
        let added: Vec<&str> = marked(b, &d.rows[0].right).into_iter().map(str::trim).collect();
        assert_eq!(added, ["dos", "gran"]);
    }

    #[test]
    fn the_final_newline_and_crlf_count_unless_told_otherwise() {
        for (a, b) in [("a\nb", "a\nb\n"), ("a\r\nb\r\n", "a\nb\n"), ("a\rb", "a\nb")] {
            let d = run(a, b);
            assert!(d.rows.iter().any(|r| r.kind == Kind::Changed), "{a:?} {b:?}");
            let loose = compare(a, b, Options { ignore_eol: true, ..Options::default() }, LONG);
            assert!(loose.rows.iter().all(|r| r.kind == Kind::Equal), "{a:?} {b:?}");
            assert_eq!(rebuild(a, loose.rows.iter().map(|r| r.left.clone())), a);
            assert_eq!(rebuild(b, loose.rows.iter().map(|r| r.right.clone())), b);
        }
    }

    #[test]
    fn spaces_can_be_left_out() {
        let opts = Options { ignore_space: true, ..Options::default() };
        let d = compare("  <p>a  b</p>\nx\n", "\t<p>a b</p>   \nx\n", opts, LONG);
        assert_eq!(kinds(&d), [Kind::Equal, Kind::Equal]);
        // Quitar el espacio entre dos palabras sí es un cambio.
        assert_eq!(kinds(&compare("a b", "ab", opts, LONG)), [Kind::Changed]);
        // En una línea cambiada, los espacios que no cuentan no se marcan.
        let (a, b) = ("a  =  1", "a = 2");
        let d = compare(a, b, opts, LONG);
        assert_eq!(marked(b, &d.rows[0].right), ["2"]);
    }

    /// Miles de textos al azar: cada lado se rehace con sus filas, con cualquier opción.
    #[test]
    fn each_side_rebuilds_from_its_rows_in_thousands_of_random_cases() {
        const BITS: [&str; 14] = ["a", "b", "uno", " ", "  ", "\t", "\n", "\n", "\r\n", "\r", "é", "😀", "<p>", "="];
        let mut seed = 0x2545_f491_4f6c_dd1d_u64;
        let mut next = |n: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % n as u64) as usize
        };
        for case in 0..5000 {
            let a: String = (0..next(40)).map(|_| BITS[next(BITS.len())]).collect();
            // La mitad de las veces, `b` es `a` con algún trozo cambiado.
            let b: String = if case % 2 == 0 {
                (0..next(40)).map(|_| BITS[next(BITS.len())]).collect()
            } else {
                a.chars().map(|c| if next(9) == 0 { BITS[next(BITS.len())].to_string() } else { c.to_string() }).collect()
            };
            let opts = Options { ignore_space: case % 3 == 0, ignore_eol: case % 5 == 0 };
            let d = compare(&a, &b, opts, LONG);
            assert_eq!(rebuild(&a, d.rows.iter().map(|r| r.left.clone())), a, "{case}: {a:?} {b:?}");
            assert_eq!(rebuild(&b, d.rows.iter().map(|r| r.right.clone())), b, "{case}: {a:?} {b:?}");
            for r in &d.rows {
                assert_eq!(r.left.is_some(), r.kind != Kind::Added, "{case}");
                assert_eq!(r.right.is_some(), r.kind != Kind::Removed, "{case}");
                for (src, cell) in [(&a, &r.left), (&b, &r.right)] {
                    let Some(c) = cell else { continue };
                    assert!(c.line.start <= c.end && c.end <= c.line.end, "{case}");
                    for m in &c.marks {
                        assert!(c.line.start <= m.start && m.start < m.end && m.end <= c.end, "{case}");
                        assert!(src.get(m.clone()).is_some(), "{case}");
                    }
                }
                if r.kind == Kind::Equal && !opts.ignore_space && !opts.ignore_eol {
                    assert_eq!(&a[r.left.as_ref().unwrap().line.clone()], &b[r.right.as_ref().unwrap().line.clone()], "{case}");
                }
            }
        }
    }

    #[test]
    fn long_texts_with_nothing_in_common_do_not_take_forever() {
        let a: String = (0..100_000).map(|i| format!("izquierda {i}\n")).collect();
        let b: String = (0..100_000).map(|i| format!("derecha {i}\n")).collect();
        // Y uno con líneas comunes pero barajadas, lo peor para el algoritmo.
        let c: String = (0..100_000).map(|i| format!("izquierda {}\n", (i * 7919) % 100_000)).collect();
        for other in [&b, &c] {
            let started = std::time::Instant::now();
            let d = compare(&a, other, Options::default(), Duration::from_millis(300));
            assert!(started.elapsed() < Duration::from_secs(15), "{:?}", started.elapsed());
            assert_eq!(rebuild(&a, d.rows.iter().map(|r| r.left.clone())), a);
            assert_eq!(rebuild(other, d.rows.iter().map(|r| r.right.clone())), *other);
        }
        assert!(compare(&a, &c, Options::default(), Duration::ZERO).approximate);
    }

    #[test]
    fn a_minified_line_of_a_megabyte_marks_each_change() {
        let a: String = (0..40_000).map(|i| format!("<i id=\"a{i}\">x</i>")).collect();
        assert!(a.len() > 700_000);
        let b = a.replacen("a100\">x", "a100\">primero", 1).replacen("a39000\">x", "a39000\">segundo", 1);
        let started = std::time::Instant::now();
        let d = compare(&a, &b, Options::default(), Duration::from_secs(2));
        assert!(started.elapsed() < Duration::from_secs(15));
        assert_eq!(kinds(&d), [Kind::Changed]);
        assert_eq!(marked(&b, &d.rows[0].right), ["primero", "segundo"]);
    }

    #[test]
    fn a_long_line_is_shown_around_its_changes() {
        let line = format!("{}AQUÍ{}", "é".repeat(50_000), "z".repeat(50_000));
        let at = line.find("AQUÍ").unwrap();
        let mark = at..at + "AQUÍ".len();
        let segs = segments(&line, std::slice::from_ref(&mark), 400);
        assert!(segs.iter().map(|(_, t)| t.len()).sum::<usize>() < 1000);
        assert!(segs.contains(&(Seg::Mark, "AQUÍ")));
        assert_eq!((segs.first().map(|s| s.0), segs.last().map(|s| s.0)), (Some(Seg::Cut), Some(Seg::Cut)));
        // Lo corto sale entero, y lo largo sin cambios, su principio.
        assert_eq!(segments("abcd", std::slice::from_ref(&(1..2)), 400), [(Seg::Plain, "a"), (Seg::Mark, "b"), (Seg::Plain, "cd")]);
        let whole = segments(&line, &[], 400);
        assert_eq!(whole.len(), 2);
        assert!(whole[1].0 == Seg::Cut && whole[0].1.len() <= 401);
        // Muchos cambios: la salida sigue acotada.
        let marks: Vec<Range<usize>> = (0..1000).map(|i| i * 100..i * 100 + 2).collect();
        assert!(segments(&line, &marks, 400).iter().map(|(_, t)| t.len()).sum::<usize>() < 2000);
    }
}
