//! Filas, columnas y celdas combinadas de una tabla: qué hueco ocupa cada celda, contando `colspan` y
//! `rowspan`, y las órdenes de Edición → Tabla.
//!
//! Las órdenes trabajan sobre el texto de la página: reescriben solo las etiquetas y las celdas que
//! cambian, y el resultado se vuelve a leer antes de darlo por bueno.

use crate::source::{SourceIndex, escape_attr, reparses_unchanged};
use crate::reformat::is_block;
use crate::spanparse::{parse_spans, scan_tag};
use crate::{Document, NodeId, t};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::ops::Range;

/// Una orden sobre la celda seleccionada.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum TableOp {
    RowAbove,
    RowBelow,
    ColumnLeft,
    ColumnRight,
    DeleteRow,
    DeleteColumn,
    MergeRight,
    MergeDown,
    Split,
}

/// La página con la tabla cambiada.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableEdit {
    pub html: String,
    /// Clave estructural de la celda que queda seleccionada.
    pub key: Vec<usize>,
    /// Al combinar, los atributos de la celda absorbida que la otra no tiene, como están escritos.
    pub lost: Vec<String>,
}

#[derive(Debug)]
struct Cell {
    id: NodeId,
    tag: String,
    row: usize,
    col: usize,
    /// Las filas que ocupa de verdad, sin salirse de su sección.
    rows: usize,
    cols: usize,
    /// El `rowspan` escrito; 0 es «hasta el final de la sección».
    written: usize,
}

impl Cell {
    fn end_col(&self) -> usize {
        self.col + self.cols
    }

    fn has_row(&self, row: usize) -> bool {
        self.row <= row && row < self.row + self.rows
    }

    /// ¿Ocuparía también una fila nueva escrita antes de la fila `line`?
    fn crosses(&self, line: usize) -> bool {
        self.row < line && (self.written == 0 || line < self.row + self.written)
    }
}

/// `thead`, `tbody` o `tfoot`: una celda no pasa de una a otra.
#[derive(Debug)]
struct Section {
    id: NodeId,
    tag: String,
    rows: Vec<NodeId>,
    cells: Vec<Cell>,
    /// Por fila, qué celda (índice en `cells`) ocupa cada hueco.
    slots: Vec<Vec<Option<usize>>>,
}

impl Section {
    fn at(&self, row: usize, col: usize) -> Option<&Cell> {
        self.slots.get(row)?.get(col).copied().flatten().map(|i| &self.cells[i])
    }

    /// Las celdas escritas en la fila, en orden.
    fn own(&self, row: usize) -> impl DoubleEndedIterator<Item = &Cell> {
        // Están en orden de fila.
        let start = self.cells.partition_point(|c| c.row < row);
        self.cells[start..].iter().take(self.cells[start..].partition_point(|c| c.row == row))
    }

    fn width(&self, row: usize) -> usize {
        self.slots[row].len()
    }

    /// La etiqueta de una celda nueva junto a las de `row`.
    fn new_tag(&self, row: usize) -> &'static str {
        let all = self.own(row).next().is_some() && self.own(row).all(|c| c.tag == "th");
        if self.tag == "thead" || all { "th" } else { "td" }
    }
}

/// Un `<col>`, o un `<colgroup>` sin ellos: cuántas columnas describe.
struct ColSpan {
    id: NodeId,
    group: NodeId,
    /// Cuántos `<col>` hay en el grupo; 0 si es el grupo mismo.
    siblings: usize,
    span: usize,
}

struct Grid {
    table: NodeId,
    sections: Vec<Section>,
    cols: Vec<ColSpan>,
    /// Dos celdas ocupan el mismo hueco.
    overlap: bool,
}

/// Dónde está una celda: sección, fila y columna.
type Place = (usize, usize, usize);

impl Grid {
    fn new(doc: &Document, table: NodeId) -> Grid {
        // Un solo recorrido: buscar los hijos uno a uno costaría celdas × elementos.
        let mut kids: HashMap<NodeId, Vec<NodeId>> = HashMap::new();
        for (id, parent) in doc.element_tree() {
            if let Some(parent) = parent {
                kids.entry(parent).or_default().push(id);
            }
        }
        let of = |id: NodeId, tags: &[&str]| -> Vec<NodeId> {
            let all = kids.get(&id).map(Vec::as_slice).unwrap_or_default();
            all.iter().copied().filter(|&k| doc.tag(k).is_some_and(|t| tags.contains(&t.as_str()))).collect()
        };
        let number = |id: NodeId, name: &str| doc.attr(id, name).and_then(|v| leading_number(&v));
        let mut overlap = false;
        let mut sections = Vec::new();
        for id in of(table, &["thead", "tbody", "tfoot"]) {
            let rows = of(id, &["tr"]);
            let mut cells: Vec<Cell> = Vec::new();
            let mut slots: Vec<Vec<Option<usize>>> = vec![Vec::new(); rows.len()];
            for (row, &tr) in rows.iter().enumerate() {
                let mut col = 0;
                for cell in of(tr, &["td", "th"]) {
                    while slots[row].get(col).copied().flatten().is_some() {
                        col += 1;
                    }
                    let cols = number(cell, "colspan").filter(|&n| n > 0).unwrap_or(1).min(1000);
                    let written = number(cell, "rowspan").unwrap_or(1).min(65534);
                    let left = rows.len() - row;
                    let high = if written == 0 { left } else { written.min(left) };
                    for line in &mut slots[row..row + high] {
                        line.resize(line.len().max(col + cols), None);
                        for slot in &mut line[col..col + cols] {
                            overlap |= slot.is_some();
                            slot.get_or_insert(cells.len());
                        }
                    }
                    cells.push(Cell { id: cell, tag: doc.tag(cell).unwrap_or_default(), row, col, rows: high, cols, written });
                    col += cols;
                }
            }
            sections.push(Section { id, tag: doc.tag(id).unwrap_or_default(), rows, cells, slots });
        }
        let mut cols = Vec::new();
        for group in of(table, &["colgroup"]) {
            let inside = of(group, &["col"]);
            let span = |id: NodeId| number(id, "span").filter(|&n| n > 0).unwrap_or(1).min(1000);
            if inside.is_empty() {
                cols.push(ColSpan { id: group, group, siblings: 0, span: span(group) });
            }
            cols.extend(inside.iter().map(|&id| ColSpan { id, group, siblings: inside.len(), span: span(id) }));
        }
        Grid { table, sections, cols, overlap }
    }

    /// La tabla y la celda que contienen `target`.
    fn of_cell(doc: &Document, target: NodeId) -> Option<(Grid, Place)> {
        let near = |tag| doc.closest(target, tag);
        // De un `td` y un `th` que lo contienen (tablas anidadas), el de dentro.
        let cell = match (near("td"), near("th")) {
            (Some(a), Some(b)) => if doc.closest(a, "th") == Some(b) { a } else { b },
            (a, b) => a.or(b)?,
        };
        // Una tabla dentro de la celda, con la selección en ella pero fuera de sus celdas.
        let table = doc.closest(cell, "table")?;
        if doc.closest(target, "table") != Some(table) {
            return None;
        }
        let grid = Grid::new(doc, table);
        let place = grid.sections.iter().enumerate().find_map(|(s, sec)| sec.cells.iter().find(|c| c.id == cell).map(|c| (s, c.row, c.col)))?;
        Some((grid, place))
    }

    fn rows(&self) -> usize {
        self.sections.iter().map(|s| s.rows.len()).sum()
    }

    fn width(&self) -> usize {
        self.sections.iter().flat_map(|s| s.slots.iter().map(Vec::len)).max().unwrap_or(0)
    }

    /// Lo que hay en `place` o, si no hay nada, lo más cercano: la celda anterior o la fila.
    fn nearest(&self, (s, row, col): Place) -> Option<NodeId> {
        let filled = |s: &&Section| !s.rows.is_empty();
        let (sec, row) = match self.sections.get(s).filter(filled) {
            Some(sec) => (sec, row.min(sec.rows.len() - 1)),
            None => match self.sections.iter().skip(s).find(filled) {
                Some(next) => (next, 0),
                None => self.sections.iter().take(s).rev().find(filled).map(|sec| (sec, sec.rows.len() - 1))?,
            },
        };
        let cell = (0..=col.min(sec.width(row))).rev().find_map(|c| sec.at(row, c));
        Some(cell.map_or(sec.rows[row], |c| c.id))
    }
}

/// Las ediciones de texto de una orden.
struct Edits<'a> {
    doc: &'a Document,
    html: &'a str,
    index: SourceIndex,
    out: Vec<(Range<usize>, String)>,
    /// Cuántos elementos hay en cada uno, contándolo a él. Se calculan todos de una vez: contarlos
    /// celda a celda recorrería la página entera por cada fila.
    sizes: HashMap<NodeId, usize>,
    /// Cuántos elementos hay de más (o de menos) al acabar.
    elements: isize,
    /// El aviso cuando a un elemento le falta escrita la etiqueta de cierre.
    unclosed: &'static str,
}

/// El número por el que empieza el valor, como lo lee el navegador: `2px` es 2.
fn leading_number(value: &str) -> Option<usize> {
    let value = value.trim_start_matches([' ', '\t', '\n', '\r', '\x0c']);
    let value = value.strip_prefix('+').unwrap_or(value);
    let digits = &value[..value.bytes().take_while(u8::is_ascii_digit).count()];
    // Uno que no cabe es, a estos efectos, el mayor.
    (!digits.is_empty()).then(|| digits.parse().unwrap_or(usize::MAX))
}

fn unsafe_edit() -> String {
    t("command.table_unsafe")
}

/// ¿No se ve nada en una celda con este contenido? Cuentan como nada los espacios, `&nbsp;` y un `<br>`.
fn is_blank(content: &str) -> bool {
    let text = content.replace("&nbsp;", " ").to_ascii_lowercase();
    let text = text.trim();
    let br = text.strip_prefix("<br").and_then(|r| r.strip_suffix('>')).is_some_and(|r| r.trim().is_empty() || r.trim() == "/");
    text.is_empty() || br
}

fn empty_cell(tag: &str) -> String {
    format!("<{tag}></{tag}>")
}

impl<'a> Edits<'a> {
    fn new(doc: &'a Document, html: &'a str, unclosed: &'static str) -> Result<Edits<'a>, String> {
        let index = doc.source_index(html).ok_or_else(unsafe_edit)?;
        let tree = doc.element_tree();
        let mut sizes: HashMap<NodeId, usize> = tree.iter().map(|&(id, _)| (id, 1)).collect();
        // Los hijos van siempre detrás de su padre: de atrás hacia delante, cada uno ya está completo.
        for &(id, parent) in tree.iter().rev() {
            if let Some(parent) = parent {
                let size = sizes[&id];
                *sizes.entry(parent).or_default() += size;
            }
        }
        Ok(Edits { doc, html, index, out: Vec::new(), sizes, elements: 0, unclosed })
    }

    fn size(&self, id: NodeId) -> usize {
        self.sizes.get(&id).copied().unwrap_or(1)
    }

    /// Dónde está el elemento y lo que encierra. Error si no tiene escrita su etiqueta de cierre: no
    /// queda claro dónde acaba.
    fn closed(&self, id: NodeId) -> Result<(Range<usize>, Range<usize>), String> {
        let outer = self.index.outer_range(id).ok_or_else(unsafe_edit)?;
        let inner = self.index.inner_range(id).ok_or_else(unsafe_edit)?;
        if !self.html[inner.end..outer.end].starts_with("</") {
            let tag = self.doc.tag(id).unwrap_or_default();
            return Err(t!(self.unclosed, tag = tag.as_str()));
        }
        Ok((outer, inner))
    }

    /// Dónde empieza el elemento y, si está en su propia línea, el salto y la sangría que lleva delante.
    fn lead(&self, id: NodeId) -> Result<(usize, &'a str), String> {
        let start = self.index.tag_range(id).ok_or_else(unsafe_edit)?.start;
        let before = self.html[..start].trim_end_matches([' ', '\t']);
        let line = before.strip_suffix('\n').map(|b| b.strip_suffix('\r').unwrap_or(b).len());
        Ok((start, line.map_or("", |at| &self.html[at..start])))
    }

    /// La etiqueta de inicio con estos atributos numéricos; sin los que valen 1.
    fn tag_with(&self, id: NodeId, spans: &[(&str, usize)]) -> Result<(Range<usize>, String), String> {
        let at = self.index.tag_range(id).ok_or_else(unsafe_edit)?;
        let scan = scan_tag(self.html.as_bytes(), at.start).filter(|s| s.end == at.end).ok_or_else(unsafe_edit)?;
        let mut parts: Vec<(Range<usize>, String)> = Vec::new();
        for &(name, value) in spans {
            let new = format!("{name}=\"{value}\"");
            match scan.attrs.iter().find(|(n, _)| n == name) {
                // Quitar el que vale dejaría al mando el repetido.
                Some(_) if value == 1 && scan.attrs.iter().filter(|(n, _)| n == name).count() > 1 => {
                    let tag = self.doc.tag(id).unwrap_or_default();
                    return Err(t!("command.table_repeated_attr", tag = tag.as_str(), attr = name));
                }
                Some((_, r)) if value == 1 => {
                    // Sin el espacio de delante, lo que iba pegado detrás se uniría a lo anterior.
                    let stuck = !matches!(self.html.as_bytes()[r.end], b' ' | b'\t' | b'\r' | b'\n' | b'/' | b'>');
                    let from = self.html[..r.start].trim_end().len();
                    parts.push((from..r.end, if stuck { " ".into() } else { String::new() }));
                }
                Some((_, r)) => parts.push((r.clone(), new)),
                None if value == 1 => {}
                None => {
                    let from = self.html[..scan.close_at].trim_end().len();
                    parts.push((from..from, format!(" {new}")));
                }
            }
        }
        parts.sort_by_key(|(r, _)| r.start);
        let mut tag = self.html[at.clone()].to_string();
        for (r, text) in parts.into_iter().rev() {
            tag.replace_range(r.start - at.start..r.end - at.start, &text);
        }
        Ok((at, tag))
    }

    fn set_span(&mut self, id: NodeId, name: &str, value: usize) -> Result<(), String> {
        // El navegador no cuenta las columnas de más: releído no saldrían las cuentas.
        if name != "rowspan" && value > 1000 {
            return Err(t("command.table_too_wide"));
        }
        let edit = self.tag_with(id, &[(name, value)])?;
        self.out.push(edit);
        Ok(())
    }

    fn insert(&mut self, at: usize, text: String, elements: usize) {
        self.out.push((at..at, text));
        self.elements += elements as isize;
    }

    /// Escribe `cells` en la fila `row`, delante de su primera celda que esté en `col` o después.
    fn put_cells(&mut self, sec: &Section, row: usize, col: usize, cells: &[String], elements: usize) -> Result<(), String> {
        if let Some(next) = sec.own(row).find(|c| c.col >= col) {
            let (start, lead) = self.lead(next.id)?;
            self.insert(start, cells.iter().map(|c| format!("{c}{lead}")).collect(), elements);
        } else if let Some(last) = sec.own(row).next_back() {
            let (outer, _) = self.closed(last.id)?;
            let lead = self.lead(last.id)?.1;
            self.insert(outer.end, cells.iter().map(|c| format!("{lead}{c}")).collect(), elements);
        } else {
            let (_, inner) = self.closed(sec.rows[row])?;
            self.insert(inner.start, cells.concat(), elements);
        }
        Ok(())
    }

    /// Quita el elemento, con su línea si está solo en ella.
    fn remove(&mut self, id: NodeId) -> Result<(), String> {
        let outer = match self.doc.tag(id).as_deref() {
            Some("col") => self.index.outer_range(id).ok_or_else(unsafe_edit)?,
            _ => self.closed(id)?.0,
        };
        let start = outer.start - self.lead(id)?.1.len();
        self.out.push((start..outer.end, String::new()));
        self.elements -= self.size(id) as isize;
        Ok(())
    }

    /// Escribe una fila vacía antes de la fila `line` de la sección, como la fila `like`: una celda
    /// `tag` por cada columna suya que no ocupe ya una celda que cruza esa línea, que crece.
    fn put_row(&mut self, sec: &Section, line: usize, like: usize, tag: &str) -> Result<(), String> {
        let crossing: Vec<&Cell> = sec.cells.iter().filter(|c| c.crosses(line)).collect();
        let taken: usize = crossing.iter().map(|c| c.cols).sum();
        let free = if crossing.is_empty() { sec.width(like).max(1) } else { sec.width(like).saturating_sub(taken) };
        // Al final de la sección no hay fila que empujar: la que se sale ya ocupa la nueva.
        for cell in crossing.iter().filter(|c| c.written != 0 && line < sec.rows.len()) {
            self.set_span(cell.id, "rowspan", cell.written + 1)?;
        }
        let row = format!("<tr>{}</tr>", empty_cell(tag).repeat(free));
        if like == line {
            let (start, lead) = self.lead(sec.rows[line])?;
            self.insert(start, format!("{row}{lead}"), free + 1);
        } else {
            let above = sec.rows[line - 1];
            let (outer, _) = self.closed(above)?;
            let lead = self.lead(above)?.1;
            self.insert(outer.end, format!("{lead}{row}"), free + 1);
        }
        Ok(())
    }

    /// El texto nuevo, si releído tiene los elementos que debe y se guardaría tal cual.
    fn apply(mut self) -> Result<(String, Document), String> {
        // En un mismo punto queda delante lo que se pidió antes.
        self.out.sort_by_key(|(r, _)| (r.start, r.end));
        let mut new = String::with_capacity(self.html.len());
        let mut done = 0;
        for (range, text) in &self.out {
            new.push_str(self.html.get(done..range.start).ok_or_else(unsafe_edit)?);
            new.push_str(text);
            done = range.end;
        }
        new.push_str(&self.html[done..]);
        let expected = self.doc.element_tree().len().checked_add_signed(self.elements).ok_or_else(unsafe_edit)?;
        if !reparses_unchanged(&new, expected, self.doc.dialect()) {
            return Err(unsafe_edit());
        }
        let after = self.doc.reparsed(&new).ok_or_else(unsafe_edit)?;
        Ok((new, after))
    }
}

impl Document {
    /// Las órdenes que se pueden hacer con la celda que contiene `target`, según cómo está la tabla.
    /// Vacío si no hay celda.
    pub fn table_ops(&self, target: NodeId) -> Vec<TableOp> {
        let Some((grid, place)) = Grid::of_cell(self, target) else { return Vec::new() };
        use TableOp::*;
        [RowAbove, RowBelow, ColumnLeft, ColumnRight, DeleteRow, DeleteColumn, MergeRight, MergeDown, Split].into_iter().filter(|&op| grid.allows(place, op)).collect()
    }

    /// `html` (el texto de este documento) con la orden hecha sobre la celda que contiene `target`.
    pub fn with_table_op(&self, html: &str, target: NodeId, op: TableOp) -> Result<TableEdit, String> {
        let (grid, place) = Grid::of_cell(self, target).ok_or_else(|| t("command.table_no_cell"))?;
        if grid.overlap {
            return Err(t("command.table_overlap"));
        }
        if !grid.allows(place, op) {
            return Err(t("command.table_op_unavailable"));
        }
        let mut edits = Edits::new(self, html, "command.table_needs_end_tag")?;
        let (s, row, col) = place;
        let sec = &grid.sections[s];
        let cell = sec.at(row, col).ok_or_else(unsafe_edit)?;
        let mut lost = Vec::new();
        // La celda que queda seleccionada, y cuántas filas y columnas tiene que tener la tabla.
        let (mut select, mut rows, mut width) = (place, grid.rows(), Some(grid.width()));
        match op {
            TableOp::RowAbove | TableOp::RowBelow => {
                let (line, like) = if op == TableOp::RowAbove { (row, row) } else { (row + cell.rows, row + cell.rows - 1) };
                edits.put_row(sec, line, like, sec.new_tag(like))?;
                select = (s, line, col);
                rows += 1;
            }
            TableOp::ColumnLeft | TableOp::ColumnRight => {
                let at = if op == TableOp::ColumnLeft { col } else { cell.end_col() };
                edits.put_column(&grid, at)?;
                select = (s, row, at);
                width = Some(grid.width() + 1);
            }
            TableOp::DeleteRow => {
                edits.take_row(sec, row)?;
                rows -= 1;
                width = None;
            }
            TableOp::DeleteColumn => {
                edits.take_column(&grid, col)?;
                width = Some(grid.width() - 1);
            }
            TableOp::MergeRight => {
                let next = sec.at(row, cell.end_col()).ok_or_else(unsafe_edit)?;
                edits.set_span(cell.id, "colspan", cell.cols + next.cols)?;
                lost = edits.absorb(cell, next)?;
            }
            TableOp::MergeDown => {
                let next = sec.at(row + cell.rows, col).ok_or_else(unsafe_edit)?;
                edits.set_span(cell.id, "rowspan", cell.rows + next.rows)?;
                lost = edits.absorb(cell, next)?;
            }
            TableOp::Split => {
                let edit = edits.tag_with(cell.id, &[("colspan", 1), ("rowspan", 1)])?;
                edits.out.push(edit);
                for line in row..row + cell.rows {
                    let from = col + usize::from(line == row);
                    // En una fila más corta, celdas vacías delante: si no, se correrían de columna.
                    let holes = (0..col).filter(|&c| sec.at(line, c).is_none()).count();
                    let cells = vec![empty_cell(&cell.tag); holes + cell.end_col() - from];
                    if !cells.is_empty() {
                        edits.put_cells(sec, line, from, &cells, cells.len())?;
                    }
                }
            }
        }
        let key = self.structural_key(grid.table).ok_or_else(unsafe_edit)?;
        let (html, after) = edits.apply()?;
        let new = after.node_at_key(&key).filter(|&id| after.tag(id).as_deref() == Some("table")).map(|id| Grid::new(&after, id)).ok_or_else(unsafe_edit)?;
        if new.overlap || new.rows() != rows || width.is_some_and(|w| new.width() != w) {
            return Err(unsafe_edit());
        }
        let key = new.nearest(select).and_then(|id| after.structural_key(id)).ok_or_else(unsafe_edit)?;
        Ok(TableEdit { html, key, lost })
    }

    /// Las columnas que ocupa la fila `row` de `table`, contando las celdas que bajan de otras.
    pub(crate) fn row_width(&self, table: NodeId, row: NodeId) -> Option<usize> {
        let grid = Grid::new(self, table);
        grid.sections.iter().find_map(|s| s.rows.iter().position(|&r| r == row).map(|at| s.width(at)))
    }

    /// `html` con una fila vacía detrás de `row`, que está en el cuerpo de `table`, y su clave («+ Fila»
    /// en Propiedades).
    pub(crate) fn with_body_row(&self, html: &str, table: NodeId, row: NodeId) -> Result<(String, Vec<usize>), String> {
        let grid = Grid::new(self, table);
        if grid.overlap {
            return Err(t("command.table_overlap"));
        }
        let found = grid.sections.iter().find_map(|s| s.rows.iter().position(|&r| r == row).map(|at| (s, at)));
        let (sec, at) = found.ok_or_else(|| t("command.cannot_add_row"))?;
        let mut key = self.structural_key(row).ok_or_else(unsafe_edit)?;
        let mut edits = Edits::new(self, html, "command.row_needs_end_tag")?;
        edits.put_row(sec, at + 1, at, "td")?;
        let (html, after) = edits.apply()?;
        *key.last_mut().ok_or_else(unsafe_edit)? += 1;
        after.node_at_key(&key).filter(|&id| after.tag(id).as_deref() == Some("tr")).ok_or_else(unsafe_edit)?;
        Ok((html, key))
    }
}

impl Grid {
    fn allows(&self, (s, row, col): Place, op: TableOp) -> bool {
        let sec = &self.sections[s];
        let Some(cell) = sec.at(row, col) else { return false };
        match op {
            TableOp::RowAbove | TableOp::RowBelow | TableOp::ColumnLeft | TableOp::ColumnRight => true,
            TableOp::DeleteRow => self.rows() > 1,
            TableOp::DeleteColumn => self.width() > 1,
            TableOp::MergeRight => sec.at(row, cell.end_col()).is_some_and(|n| n.row == cell.row && n.rows == cell.rows),
            TableOp::MergeDown => sec.at(row + cell.rows, col).is_some_and(|n| n.col == cell.col && n.cols == cell.cols),
            TableOp::Split => cell.rows * cell.cols > 1,
        }
    }
}

impl Edits<'_> {
    /// Una columna nueva cuyo borde izquierdo es `at`.
    fn put_column(&mut self, grid: &Grid, at: usize) -> Result<(), String> {
        for sec in &grid.sections {
            let crosses = |c: &Cell| c.col < at && at < c.end_col();
            for cell in sec.cells.iter().filter(|c| crosses(c)) {
                self.set_span(cell.id, "colspan", cell.cols + 1)?;
            }
            for row in 0..sec.rows.len() {
                // Una fila que no llega hasta ahí se queda como está.
                if sec.width(row) == 0 || sec.width(row) < at || sec.at(row, at).is_some_and(crosses) {
                    continue;
                }
                self.put_cells(sec, row, at, &[empty_cell(sec.new_tag(row))], 1)?;
            }
        }
        let described: usize = grid.cols.iter().map(|c| c.span).sum();
        if described < grid.width() {
            return Ok(());
        }
        let mut end = 0;
        for (i, c) in grid.cols.iter().enumerate() {
            let start = end;
            end += c.span;
            let inside = start < at && at < end;
            if inside || (c.siblings == 0 && (at == end || (at == 0 && i == 0))) {
                return self.set_span(c.id, "span", c.span + 1);
            }
            if at == 0 {
                let (pos, lead) = self.lead(c.id)?;
                self.insert(pos, format!("<col>{lead}"), 1);
                return Ok(());
            }
            if at == end {
                let pos = self.index.tag_range(c.id).ok_or_else(unsafe_edit)?.end;
                let lead = self.lead(c.id)?.1;
                self.insert(pos, format!("{lead}<col>"), 1);
                return Ok(());
            }
        }
        Ok(())
    }

    fn take_column(&mut self, grid: &Grid, at: usize) -> Result<(), String> {
        for cell in grid.sections.iter().flat_map(|s| &s.cells).filter(|c| c.col <= at && at < c.end_col()) {
            if cell.cols > 1 {
                self.set_span(cell.id, "colspan", cell.cols - 1)?;
            } else {
                self.remove(cell.id)?;
            }
        }
        if grid.cols.iter().map(|c| c.span).sum::<usize>() < grid.width() {
            return Ok(());
        }
        let mut end = 0;
        for c in &grid.cols {
            end += c.span;
            if at >= end {
                continue;
            }
            if c.span > 1 {
                return self.set_span(c.id, "span", c.span - 1);
            }
            // Un `<colgroup>` vacío describiría una columna: con su último `<col>` se va él.
            if c.siblings > 1 {
                return self.remove(c.id);
            }
            if self.index.outer_range(c.group).is_some() {
                return self.remove(c.group);
            }
            self.elements -= 1;
            return self.remove(c.id);
        }
        Ok(())
    }

    /// Pasa a `cell` el contenido de `next`, que desaparece. Devuelve los atributos de `next` que se
    /// pierden.
    fn absorb(&mut self, cell: &Cell, next: &Cell) -> Result<Vec<String>, String> {
        let inner = self.closed(cell.id)?.1;
        let theirs = self.closed(next.id)?.1;
        let (left, right) = (&self.html[inner.clone()], &self.html[theirs]);
        if is_blank(right) {
            // Queda lo de `cell`, tal cual.
        } else if is_blank(left) {
            self.elements += self.size(next.id) as isize - self.size(cell.id) as isize;
            self.out.push((inner, right.to_string()));
        } else {
            let (left, right) = (left.trim_end(), right.trim());
            let spans = parse_spans(left).ok_or_else(unsafe_edit)?;
            let before = &spans.tags;
            let after = parse_spans(right).ok_or_else(unsafe_edit)?.tags;
            // Algo sin cerrar alcanzaría a lo que se le pone detrás.
            let mut open: Vec<&str> = Vec::new();
            for tag in before {
                if tag.scan.is_end {
                    if let Some(at) = open.iter().rposition(|o| *o == tag.name) {
                        open.truncate(at);
                    }
                } else if !crate::is_void(&tag.name) && !(tag.scan.self_closing && tag.element.is_some_and(|e| spans.elems[e].foreign)) {
                    // (La barra de `<b/>` no cierra nada: solo vale en SVG y MathML.)
                    open.push(&tag.name);
                }
            }
            if let Some(tag) = open.first() {
                return Err(t!(self.unclosed, tag = *tag));
            }
            let breaks = |name: &str| name == "br" || is_block(name);
            let apart = before.last().is_some_and(|t| t.scan.end == left.len() && breaks(&t.name)) || after.first().is_some_and(|t| t.scan.start == 0 && breaks(&t.name));
            let sep = if apart { "" } else { "<br>" };
            self.elements += self.size(next.id) as isize - 1 + isize::from(!apart);
            self.out.push((inner.start + left.len()..inner.end, format!("{sep}{right}")));
        }
        self.remove(next.id)?;
        let mine = self.doc.attrs(cell.id);
        let lost = self.doc.attrs(next.id).into_iter().filter(|a| !matches!(a.0.as_str(), "colspan" | "rowspan") && !mine.contains(a));
        Ok(lost.map(|(name, value)| format!("{name}=\"{}\"", escape_attr(&value))).collect())
    }

    fn take_row(&mut self, sec: &Section, row: usize) -> Result<(), String> {
        // Hasta qué columna de la fila siguiente están ya contados los huecos.
        let mut filled = 0;
        for cell in sec.cells.iter().filter(|c| c.has_row(row)) {
            let left = if cell.written == 0 { 0 } else { cell.written - 1 };
            if cell.row < row {
                if cell.written != 0 {
                    self.set_span(cell.id, "rowspan", left)?;
                }
            } else if cell.rows > 1 {
                // Empieza en esta fila y sigue: pasa a la siguiente, en su columna.
                let (outer, _) = self.closed(cell.id)?;
                let (tag, text) = if cell.written == 0 { (outer.start..outer.start, String::new()) } else { self.tag_with(cell.id, &[("rowspan", left)])? };
                let moved = format!("{text}{}", &self.html[tag.end..outer.end]);
                // En una fila más corta, celdas vacías delante: si no, se correría de columna.
                let next = &sec.slots[row + 1];
                let holes = (filled..cell.col).filter(|&c| next.get(c).copied().flatten().is_none()).count();
                filled = cell.end_col();
                let mut cells = vec![empty_cell(sec.new_tag(row + 1)); holes];
                cells.push(moved);
                self.put_cells(sec, row + 1, cell.col, &cells, holes + self.size(cell.id))?;
            }
        }
        // La última fila de una sección se la lleva, si no queda nada más escrito en ella.
        if sec.rows.len() == 1 {
            if self.index.outer_range(sec.id).is_none() {
                self.elements -= 1;
            } else {
                let (_, inner) = self.closed(sec.id)?;
                let (outer, _) = self.closed(sec.rows[0])?;
                if self.html[inner.start..outer.start].trim().is_empty() && self.html[outer.end..inner.end].trim().is_empty() {
                    return self.remove(sec.id);
                }
            }
        }
        self.remove(sec.rows[row])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use TableOp::*;

    fn page(body: &str) -> String {
        format!("<!DOCTYPE html>\n<html><head><title>t</title></head>\n<body>\n{body}\n</body></html>\n")
    }

    /// La celda cuyo texto es `text` (la más interior).
    fn cell(doc: &Document, text: &str) -> NodeId {
        let tree = doc.element_tree();
        tree.iter().rev().map(|(id, _)| *id).find(|&id| matches!(doc.tag(id).as_deref(), Some("td" | "th")) && doc.text_content(id) == text).expect(text)
    }

    /// `op` sobre la celda `text`: la tabla resultante y el texto de lo seleccionado.
    fn run(table: &str, text: &str, op: TableOp) -> Result<(String, String, Vec<String>), String> {
        let doc = Document::parse(&page(table));
        let html = doc.to_saved_html().html;
        let done = doc.with_table_op(&html, cell(&doc, text), op)?;
        let after = Document::parse(&done.html);
        let selected = after.node_at_key(&done.key).expect("la clave apunta a un elemento");
        assert!(matches!(after.tag(selected).as_deref(), Some("td" | "th" | "tr")), "{}", done.html);
        let (start, end) = page("|").split_once('|').map(|(a, b)| (a.len(), b.len())).unwrap();
        assert!(done.html.starts_with(&page("|")[..start]) && done.html.ends_with(&page("|")[start + 1..]), "{}", done.html);
        Ok((done.html[start..done.html.len() - end].to_string(), after.text_content(selected), done.lost))
    }

    fn table(table: &str, text: &str, op: TableOp) -> String {
        run(table, text, op).unwrap_or_else(|e| panic!("{op:?} en {text}: {e}")).0
    }

    #[test]
    fn a_row_is_inserted_in_its_section() {
        let t = "<table>\n  <tr><td>a</td><td>b</td></tr>\n  <tr><td>c</td><td>d</td></tr>\n</table>";
        assert_eq!(table(t, "a", RowAbove), t.replace("  <tr><td>a", "  <tr><td></td><td></td></tr>\n  <tr><td>a"));
        assert_eq!(table(t, "a", RowBelow), t.replace("  <tr><td>c", "  <tr><td></td><td></td></tr>\n  <tr><td>c"));
        assert_eq!(run(t, "d", RowBelow).unwrap().1, "");
        // La que cruza la línea crece, y la fila lleva una celda menos.
        let t = "<table><tr><td rowspan=\"2\">a</td><td>b</td></tr><tr><td>c</td></tr></table>";
        let want = "<table><tr><td rowspan=\"3\">a</td><td>b</td></tr><tr><td></td></tr><tr><td>c</td></tr></table>";
        assert_eq!(table(t, "b", RowBelow), want);
        assert_eq!(table(t, "c", RowAbove), want);
        // Debajo de una alta: tras la última que ocupa.
        assert_eq!(table(t, "a", RowBelow), t.replace("</table>", "<tr><td></td><td></td></tr></table>"));
        // En la cabecera, o en una fila de encabezados, nacen encabezados.
        let t = "<table><thead><tr><th>h</th><td>i</td></tr></thead><tbody><tr><th>a</th><td>b</td></tr></tbody></table>";
        assert_eq!(table(t, "h", RowBelow), t.replace("</thead>", "<tr><th></th><th></th></tr></thead>"));
        assert_eq!(table(t, "a", RowAbove), t.replace("<tbody>", "<tbody><tr><td></td><td></td></tr>"));
    }

    #[test]
    fn a_column_is_inserted_in_every_row() {
        let t = "<table>\n  <tr>\n    <th>a</th>\n    <th>b</th>\n  </tr>\n  <tr><td>c</td><td>d</td></tr>\n</table>";
        assert_eq!(table(t, "a", ColumnRight), "<table>\n  <tr>\n    <th>a</th>\n    <th></th>\n    <th>b</th>\n  </tr>\n  <tr><td>c</td><td></td><td>d</td></tr>\n</table>");
        assert_eq!(table(t, "c", ColumnLeft), "<table>\n  <tr>\n    <th></th>\n    <th>a</th>\n    <th>b</th>\n  </tr>\n  <tr><td></td><td>c</td><td>d</td></tr>\n</table>");
        assert_eq!(table(t, "d", ColumnRight), "<table>\n  <tr>\n    <th>a</th>\n    <th>b</th>\n    <th></th>\n  </tr>\n  <tr><td>c</td><td>d</td><td></td></tr>\n</table>");
        // Una ancha cruzada crece; una fila corta no se toca.
        let t = "<table><tr><td colspan=2>a</td></tr><tr><td>b</td><td>c</td></tr><tr><td>d</td></tr></table>";
        assert_eq!(table(t, "b", ColumnRight), "<table><tr><td colspan=\"3\">a</td></tr><tr><td>b</td><td></td><td>c</td></tr><tr><td>d</td><td></td></tr></table>");
        assert_eq!(table(t, "c", ColumnRight), "<table><tr><td colspan=2>a</td><td></td></tr><tr><td>b</td><td>c</td><td></td></tr><tr><td>d</td></tr></table>");
        // Al lado de una alta, una celda en cada fila que ocupa.
        let t = "<table><tr><td rowspan=\"2\">a</td><td>b</td></tr><tr><td>c</td></tr></table>";
        assert_eq!(table(t, "a", ColumnLeft), "<table><tr><td></td><td rowspan=\"2\">a</td><td>b</td></tr><tr><td></td><td>c</td></tr></table>");
        assert_eq!(table(t, "a", ColumnRight), "<table><tr><td rowspan=\"2\">a</td><td></td><td>b</td></tr><tr><td></td><td>c</td></tr></table>");
    }

    #[test]
    fn a_row_is_deleted_without_losing_what_goes_on() {
        let t = "<table>\n  <tr><td>a</td></tr>\n  <tr><td>b</td></tr>\n  <tr><td>c</td></tr>\n</table>";
        let (html, selected, _) = run(t, "b", DeleteRow).unwrap();
        assert_eq!((html.as_str(), selected.as_str()), ("<table>\n  <tr><td>a</td></tr>\n  <tr><td>c</td></tr>\n</table>", "c"));
        assert_eq!(run(t, "c", DeleteRow).unwrap().1, "b");
        // La que cruza encoge, y sin nada que decir pierde el atributo.
        let t = "<table><tr><td rowspan=\"2\" class=\"x\">a</td><td>b</td></tr><tr><td>c</td></tr></table>";
        assert_eq!(table(t, "c", DeleteRow), "<table><tr><td class=\"x\">a</td><td>b</td></tr></table>");
        // La que empieza en ella baja, a su columna y con su contenido.
        let t = "<table><tr><td>a</td><td rowspan=\"3\"><b>alta</b></td><td>b</td></tr><tr><td>c</td><td>d</td></tr><tr><td>e</td><td>f</td></tr></table>";
        assert_eq!(table(t, "a", DeleteRow), "<table><tr><td>c</td><td rowspan=\"2\"><b>alta</b></td><td>d</td></tr><tr><td>e</td><td>f</td></tr></table>");
        // Una sección sin filas se va.
        let t = "<table>\n  <thead>\n    <tr><th>h</th></tr>\n  </thead>\n  <tbody>\n    <tr><td>a</td></tr>\n  </tbody>\n</table>";
        let (html, selected, _) = run(t, "h", DeleteRow).unwrap();
        assert_eq!((html.as_str(), selected.as_str()), ("<table>\n  <tbody>\n    <tr><td>a</td></tr>\n  </tbody>\n</table>", "a"));
        assert!(run("<table><tr><td>a</td></tr></table>", "a", DeleteRow).is_err());
    }

    #[test]
    fn a_column_is_deleted_without_losing_wide_cells() {
        let t = "<table><tr><td colspan=\"2\">ancha</td><td>x</td></tr><tr><td>a</td><td>b</td><td>c</td></tr></table>";
        let (html, selected, _) = run(t, "b", DeleteColumn).unwrap();
        assert_eq!((html.as_str(), selected.as_str()), ("<table><tr><td>ancha</td><td>x</td></tr><tr><td>a</td><td>c</td></tr></table>", "c"));
        assert_eq!(table(t, "ancha", DeleteColumn), "<table><tr><td>ancha</td><td>x</td></tr><tr><td>b</td><td>c</td></tr></table>");
        let t = "<table>\n  <tr>\n    <td>a</td>\n    <td>b</td>\n  </tr>\n</table>";
        assert_eq!(table(t, "b", DeleteColumn), "<table>\n  <tr>\n    <td>a</td>\n  </tr>\n</table>");
        assert!(run("<table><tr><td>a</td></tr><tr><td>b</td></tr></table>", "a", DeleteColumn).is_err());
    }

    #[test]
    fn colgroup_follows_the_columns() {
        let with = |group: &str| format!("<table>{group}<tr><td>a</td><td>b</td><td>c</td></tr></table>");
        let group = |html: String| html["<table>".len()..html.find("<tr>").unwrap()].to_string();
        let one = with("<colgroup><col class=\"i\"><col><col></colgroup>");
        assert_eq!(group(table(&one, "a", ColumnRight)), "<colgroup><col class=\"i\"><col><col><col></colgroup>");
        assert_eq!(group(table(&one, "a", ColumnLeft)), "<colgroup><col><col class=\"i\"><col><col></colgroup>");
        assert_eq!(group(table(&one, "a", DeleteColumn)), "<colgroup><col><col></colgroup>");
        let wide = with("<colgroup><col span=\"2\"><col></colgroup>");
        assert_eq!(group(table(&wide, "a", ColumnRight)), "<colgroup><col span=\"3\"><col></colgroup>");
        assert_eq!(group(table(&wide, "b", DeleteColumn)), "<colgroup><col><col></colgroup>");
        let bare = with("<colgroup span=\"3\"></colgroup>");
        assert_eq!(group(table(&bare, "c", ColumnRight)), "<colgroup span=\"4\"></colgroup>");
        assert_eq!(group(table(&bare, "c", DeleteColumn)), "<colgroup span=\"2\"></colgroup>");
        let two = with("<colgroup><col></colgroup><colgroup><col><col></colgroup>");
        assert_eq!(group(table(&two, "a", DeleteColumn)), "<colgroup><col><col></colgroup>");
        // Si describe menos columnas de las que hay, no se toca.
        let short = with("<colgroup><col></colgroup>");
        assert_eq!(group(table(&short, "a", ColumnRight)), "<colgroup><col></colgroup>");
    }

    #[test]
    fn odd_spans_are_understood() {
        let t = "<table><tr><td rowspan=\"0\">a</td><td>b</td></tr><tr><td>c</td></tr></table>";
        assert_eq!(table(t, "c", RowBelow), t.replace("</table>", "<tr><td></td></tr></table>"));
        assert_eq!(table(t, "b", RowBelow), t.replace("<tr><td>c", "<tr><td></td></tr><tr><td>c"));
        assert_eq!(table(t, "b", DeleteRow), "<table><tr><td rowspan=\"0\">a</td><td>c</td></tr></table>");
        // Fuera de su sección no llega; un valor que no es un número vale 1.
        let t = "<table><thead><tr><th rowspan=\"9\">h</th><th>i</th></tr></thead><tbody><tr><td colspan=\"abc\">a</td><td>b</td></tr></tbody></table>";
        assert_eq!(table(t, "a", ColumnRight), t.replace("<th>i", "<th></th><th>i").replace("<td>b", "<td></td><td>b"));
        let skewed = "<table><tr><td>a</td><td rowspan=\"2\">b</td></tr><tr><td colspan=\"2\">c</td></tr></table>";
        assert_eq!(run(skewed, "a", RowBelow).unwrap_err(), crate::t("command.table_overlap"));
    }

    #[test]
    fn a_nested_table_changes_alone() {
        let t = "<table><tr><td><table><tr><td>x</td></tr></table></td><td>fuera</td></tr></table>";
        assert_eq!(table(t, "x", ColumnRight), t.replace("<td>x</td>", "<td>x</td><td></td>"));
        assert_eq!(table(t, "fuera", RowBelow), format!("{}<tr><td></td><td></td></tr></table>", t.strip_suffix("</table>").unwrap()));
    }

    #[test]
    fn table_ops_follow_the_grid() {
        let ops = |table: &str, text: &str| {
            let doc = Document::parse(&page(table));
            doc.table_ops(cell(&doc, text))
        };
        const INSERT: [TableOp; 4] = [RowAbove, RowBelow, ColumnLeft, ColumnRight];
        assert_eq!(ops("<table><tr><td>a</td></tr></table>", "a"), INSERT);
        let t = "<table><thead><tr><th>h</th><th>i</th></tr></thead><tr><td colspan=\"2\">a</td></tr><tr><td>b</td><td>c</td></tr></table>";
        let and = |more: &[TableOp]| [&INSERT[..], &[DeleteRow, DeleteColumn], more].concat();
        assert_eq!(ops(t, "h"), and(&[MergeRight]));
        assert_eq!(ops(t, "i"), and(&[]));
        assert_eq!(ops(t, "a"), and(&[Split]));
        assert_eq!(ops(t, "b"), and(&[MergeRight]));
        // Desde algo de dentro de la celda, lo mismo; fuera de una tabla, nada.
        let doc = Document::parse(&page("<p>x</p><table><tr><td><b>a</b></td></tr></table>"));
        assert_eq!(doc.table_ops(doc.find_tag("b").unwrap()), INSERT);
        assert!(doc.table_ops(doc.find_tag("p").unwrap()).is_empty() && doc.table_ops(doc.find_tag("tr").unwrap()).is_empty());
    }

    #[test]
    fn merging_joins_content_and_spans() {
        let one = |cells: &str| format!("<table><tr>{cells}</tr></table>");
        assert_eq!(table(&one("<td>a</td><td>b</td>"), "a", MergeRight), one("<td colspan=\"2\">a<br>b</td>"));
        assert_eq!(table(&one("<td class=\"x\">a</td><td> &nbsp; </td>"), "a", MergeRight), one("<td class=\"x\" colspan=\"2\">a</td>"));
        assert_eq!(table(&one("<td>\n <br>\n</td><td><b>b</b></td>"), "", MergeRight), one("<td colspan=\"2\"><b>b</b></td>"));
        assert_eq!(table(&one("<td><p>a</p> </td><td> b</td>"), "a", MergeRight), one("<td colspan=\"2\"><p>a</p>b</td>"));
        assert_eq!(table(&one("<td>a</td><td><ul><li>b</li></ul></td>"), "a", MergeRight), one("<td colspan=\"2\">a<ul><li>b</li></ul></td>"));
        assert_eq!(table(&one("<td colspan=\"2\">a</td><td>b</td>"), "a", MergeRight), one("<td colspan=\"3\">a<br>b</td>"));
        let t = "<table>\n  <tr>\n    <td>a</td>\n    <td>b</td>\n  </tr>\n  <tr>\n    <td>c</td>\n    <td>d</td>\n  </tr>\n</table>";
        assert_eq!(table(t, "a", MergeRight), "<table>\n  <tr>\n    <td colspan=\"2\">a<br>b</td>\n  </tr>\n  <tr>\n    <td>c</td>\n    <td>d</td>\n  </tr>\n</table>");
        assert_eq!(table(t, "b", MergeDown), "<table>\n  <tr>\n    <td>a</td>\n    <td rowspan=\"2\">b<br>d</td>\n  </tr>\n  <tr>\n    <td>c</td>\n  </tr>\n</table>");
        // Cuatro en una, y abajo una que llega hasta el final.
        let two = table("<table><tr><td>a</td><td>b</td></tr><tr><td>c</td><td>d</td></tr></table>", "a", MergeRight);
        let two = table(&two, "c", MergeRight);
        assert_eq!(table(&two, "a b", MergeDown), "<table><tr><td colspan=\"2\" rowspan=\"2\">a<br>b<br>c<br>d</td></tr><tr></tr></table>");
        let zero = "<table><tr><td>a</td><td>b</td></tr><tr><td rowspan=\"0\">c</td><td>d</td></tr><tr><td>e</td></tr></table>";
        assert_eq!(table(zero, "a", MergeDown), "<table><tr><td rowspan=\"3\">a<br>c</td><td>b</td></tr><tr><td>d</td></tr><tr><td>e</td></tr></table>");
        assert_eq!(run(t, "a", MergeRight).unwrap().1, "a b");
    }

    #[test]
    fn merging_names_the_attributes_it_drops() {
        let t = "<table><tr><td class=\"x\">a</td><td class=\"x\" id='pie' COLSPAN=\"1\" style=\"color:red\">b</td></tr></table>";
        assert_eq!(run(t, "a", MergeRight).unwrap().2, ["id=\"pie\"", "style=\"color:red\""]);
        let t = "<table><tr><td>a</td><td class=\"y\">b</td></tr></table>";
        assert_eq!(run(t, "a", MergeRight).unwrap().2, ["class=\"y\""]);
        assert!(run(t, "a", ColumnRight).unwrap().2.is_empty());
    }

    #[test]
    fn merging_needs_a_rectangle() {
        let t = "<table><thead><tr><th>h</th><th>i</th></tr></thead><tbody><tr><td rowspan=\"2\">a</td><td>b</td></tr><tr><td>c</td></tr><tr><td colspan=\"2\">d</td></tr></tbody></table>";
        for (text, op) in [("a", MergeRight), ("a", MergeDown), ("c", MergeDown), ("b", MergeRight), ("h", MergeDown), ("d", MergeDown)] {
            assert_eq!(run(t, text, op).unwrap_err(), crate::t("command.table_op_unavailable"), "{text} {op:?}");
        }
        assert!(run(t, "b", MergeDown).is_ok());
    }

    #[test]
    fn splitting_gives_back_every_cell() {
        assert_eq!(table("<table><tr><th colspan=\"3\" class=\"x\">a</th></tr><tr><td>b</td><td>c</td><td>d</td></tr></table>", "a", Split),
            "<table><tr><th class=\"x\">a</th><th></th><th></th></tr><tr><td>b</td><td>c</td><td>d</td></tr></table>");
        let t = "<table><tr><td>a</td><td rowspan=\"2\" colspan=\"2\">m</td><td>b</td></tr><tr><td>c</td><td>d</td></tr></table>";
        let want = "<table><tr><td>a</td><td>m</td><td></td><td>b</td></tr><tr><td>c</td><td></td><td></td><td>d</td></tr></table>";
        assert_eq!(run(t, "m", Split).unwrap(), (want.to_string(), "m".to_string(), Vec::new()));
        // Una fila sin celdas propias, y una alta hasta el final.
        assert_eq!(table("<table><tr><td rowspan=\"0\">a</td></tr><tr></tr></table>", "a", Split), "<table><tr><td>a</td></tr><tr><td></td></tr></table>");
        // En una fila más corta, celdas vacías delante: si no, las nuevas se correrían de columna.
        let t = "<table><tr><td>a</td><td>b</td><td rowspan=\"3\" colspan=\"2\">m</td></tr><tr><td>c</td></tr><tr></tr></table>";
        let row = |n: usize| "<td></td>".repeat(n);
        assert_eq!(table(t, "m", Split), format!("<table><tr><td>a</td><td>b</td><td>m</td><td></td></tr><tr><td>c</td>{}</tr><tr>{}</tr></table>", row(3), row(4)));
        // Una que se sale de su sección solo se divide en lo que ocupa.
        assert!(run("<table><tr><td rowspan=\"5\">a</td></tr></table>", "a", Split).is_err());
    }

    #[test]
    fn cells_without_end_tag_are_refused() {
        let t = "<table><tr><td>a<td>b<tr><td>c<td>d</table>";
        let missing = |tag: &str| t!("command.table_needs_end_tag", tag = tag);
        for (text, op, tag) in [("b", ColumnRight, "td"), ("a", RowBelow, "tr"), ("a", DeleteRow, "tr"), ("a", DeleteColumn, "td"), ("a", MergeRight, "td"), ("a", MergeDown, "td")] {
            assert_eq!(run(t, text, op).unwrap_err(), missing(tag), "{text} {op:?}");
        }
        assert_eq!(run("<table><tr><td colspan=2>a</table>", "a", Split).unwrap_err(), missing("td"));
        // Tampoco si al combinar quedaría algo abierto que alcanzaría a la otra.
        assert_eq!(run("<table><tr><td><b>a</td><td>b</td></tr></table>", "a", MergeRight).unwrap_err(), missing("b"));
        assert_eq!(run("<table><tr><td><p>a</td><td>b</td></tr></table>", "a", MergeRight).unwrap_err(), missing("p"));
    }

    /// Recorrer el documento por cada celda dejaba la ventana parada más de un minuto con 5000 filas.
    #[test]
    fn long_tables_do_not_walk_the_page_for_every_cell() {
        use crate::source::tests::POINTER_MAPS;
        let maps = |rows: usize, op: TableOp| {
            let doc = Document::parse(&page(&format!("<table><tr><td>x</td><td>y</td></tr>{}</table>", "<tr><td>a</td><td>b</td></tr>".repeat(rows))));
            let html = doc.to_saved_html().html;
            let target = cell(&doc, "x");
            let before = POINTER_MAPS.with(|n| n.get());
            doc.with_table_op(&html, target, op).unwrap();
            POINTER_MAPS.with(|n| n.get()) - before
        };
        for op in [RowBelow, ColumnRight, DeleteRow, DeleteColumn, MergeRight, MergeDown] {
            assert_eq!(maps(3, op), maps(40, op), "{op:?}");
        }
    }

    #[test]
    fn spans_are_read_like_a_browser_does() {
        // Vale el número por el que empieza: la fila ya tenía tres columnas.
        let t = "<table><tr><td colspan=\"2px\">a</td><td>b</td></tr><tr><td>c</td><td>d</td><td>e</td></tr></table>";
        assert_eq!(table(t, "a", MergeRight), t.replace("<td colspan=\"2px\">a</td><td>b</td>", "<td colspan=\"3\">a<br>b</td>"));
        let t = "<table><tr><td rowspan=\" +2.5\">a</td><td>b</td></tr><tr><td>c</td></tr></table>";
        assert_eq!(table(t, "a", ColumnLeft), t.replace("<tr>", "<tr><td></td>"));
    }

    #[test]
    fn a_slash_does_not_close_an_html_tag_when_merging() {
        let missing = t!("command.table_needs_end_tag", tag = "b");
        assert_eq!(run("<table><tr><td><b/>a</td><td>b</td></tr></table>", "a", MergeRight).unwrap_err(), missing);
        let svg = "<table><tr><td><svg><path d=\"M0 0\"/></svg>a</td><td>b</td></tr></table>";
        assert_eq!(table(svg, "a", MergeRight), svg.replace("<td><svg>", "<td colspan=\"2\"><svg>").replace("a</td><td>b", "a<br>b"));
    }

    /// Los textos de la tabla y si está bien cuadrada: sin huecos dobles y con las filas igual de anchas.
    fn shape(html: &str) -> (Vec<String>, bool, Vec<usize>) {
        let doc = Document::parse(&page(html));
        let grid = Grid::new(&doc, doc.find_tag("table").unwrap());
        let mut texts: Vec<String> = grid.sections.iter().flat_map(|s| &s.cells).flat_map(|c| doc.text_content(c.id).split(' ').map(String::from).collect::<Vec<_>>()).filter(|t| !t.is_empty()).collect();
        texts.sort();
        let full = grid.sections.iter().flat_map(|s| &s.slots).all(|r| r.iter().all(Option::is_some));
        (texts, full && !grid.overlap, grid.sections.iter().flat_map(|s| s.slots.iter().map(Vec::len)).collect())
    }

    #[test]
    fn every_op_keeps_the_grid_square() {
        let tables = [
            "<table><tr><td>a</td><td>b</td><td>c</td></tr><tr><td>d</td><td>e</td><td>f</td></tr><tr><td>g</td><td>h</td><td>i</td></tr></table>",
            "<table><tr><td rowspan=\"2\" colspan=\"2\">a</td><td>b</td></tr><tr><td>c</td></tr><tr><td>d</td><td colspan=\"2\">e</td></tr></table>",
            "<table><thead><tr><th colspan=\"3\">a</th></tr></thead><tbody><tr><td>b</td><td rowspan=\"3\">c</td><td>d</td></tr><tr><td rowspan=\"2\">e</td><td>f</td></tr><tr><td>g</td></tr></tbody></table>",
            "<table><tr><td>a</td><td rowspan=\"0\">b</td><td>c</td></tr><tr><td rowspan=\"2\">d</td><td>e</td></tr><tr><td>f</td></tr></table>",
            "<table><tr><td>a</td><td rowspan=\"3\">b</td></tr><tr><td rowspan=\"2\">c</td></tr><tr></tr><tr><td colspan=\"2\">d</td></tr></table>",
        ];
        let mut done = 0;
        for html in tables {
            let (before, square, widths) = shape(html);
            assert!(square, "{html}");
            for text in &before {
                for op in [RowAbove, RowBelow, ColumnLeft, ColumnRight, DeleteRow, DeleteColumn, MergeRight, MergeDown, Split] {
                    let Ok((out, ..)) = run(html, text, op) else {
                        let doc = Document::parse(&page(html));
                        assert!(!doc.table_ops(cell(&doc, text)).contains(&op), "ofrece {op:?} en {text} y no la hace: {html}");
                        continue;
                    };
                    let (after, square, new) = shape(&out);
                    let wide = widths[0] + usize::from(matches!(op, ColumnLeft | ColumnRight)) - usize::from(op == DeleteColumn);
                    assert!(square && new.iter().all(|&w| w == wide), "{op:?} en {text}: {out}");
                    if !matches!(op, DeleteRow | DeleteColumn) {
                        assert_eq!(after, before, "{op:?} en {text}: {out}");
                    }
                    if op == Split || op == MergeRight || op == MergeDown {
                        assert_eq!(new, widths, "{op:?} en {text}: {out}");
                    }
                    done += 1;
                }
            }
        }
        assert!(done > 150, "{done}");
    }

    #[test]
    fn removing_an_attribute_stuck_to_the_next_one_keeps_them_apart() {
        let t = "<table><tr><td colspan=\"2\"class=\"x\">a</td></tr><tr><td>b</td><td>c</td></tr></table>";
        assert_eq!(table(t, "a", Split), "<table><tr><td class=\"x\">a</td><td></td></tr><tr><td>b</td><td>c</td></tr></table>");
        assert_eq!(table(t, "c", DeleteColumn), "<table><tr><td class=\"x\">a</td></tr><tr><td>b</td></tr></table>");
    }

    #[test]
    fn a_repeated_span_says_what_to_fix() {
        let t = "<table><tr><td colspan=\"2\" colspan=\"3\">a</td></tr><tr><td>b</td><td>c</td></tr></table>";
        let want = t!("command.table_repeated_attr", tag = "td", attr = "colspan");
        assert!(want.contains("colspan"), "{want}");
        assert_eq!(run(t, "a", Split).unwrap_err(), want);
        assert_eq!(run(t, "c", DeleteColumn).unwrap_err(), want);
    }

    #[test]
    fn more_than_a_thousand_columns_says_why() {
        let want = t("command.table_too_wide");
        assert!(want.contains("1000"), "{want}");
        assert_eq!(run("<table><tr><td colspan=\"600\">a</td><td colspan=\"600\">b</td></tr></table>", "a", MergeRight).unwrap_err(), want);
        assert_eq!(run("<table><tr><td colspan=\"1000\">a</td></tr><tr><td>b</td><td>c</td></tr></table>", "b", ColumnRight).unwrap_err(), want);
    }

    #[test]
    fn the_dropped_attributes_escape_their_quotes() {
        let t = "<table><tr><td>a</td><td title='di \"sí\" & no'>b</td></tr></table>";
        assert_eq!(run(t, "a", MergeRight).unwrap().2, ["title=\"di &quot;sí&quot; &amp; no\""]);
    }

    #[test]
    fn a_tall_cell_keeps_its_column_when_it_moves_to_a_shorter_row() {
        let t = "<table><tr><td>a</td><td>b</td><td rowspan=\"2\">c</td></tr><tr><td>d</td></tr></table>";
        assert_eq!(table(t, "a", DeleteRow), "<table><tr><td>d</td><td></td><td>c</td></tr></table>");
        // Dos altas, una fila sin celdas propias y sangría.
        let t = "<table>\n  <tr>\n    <td>a</td>\n    <td rowspan=\"2\">b</td>\n    <td>c</td>\n    <td rowspan=\"2\">d</td>\n  </tr>\n  <tr>\n  </tr>\n</table>";
        let out = table(t, "a", DeleteRow);
        let (_, _, widths) = shape(&out);
        assert_eq!(widths, [4], "{out}");
        let doc = Document::parse(&page(&out));
        let grid = Grid::new(&doc, doc.find_tag("table").unwrap());
        let texts: Vec<String> = (0..4).map(|c| doc.text_content(grid.sections[0].at(0, c).unwrap().id)).collect();
        assert_eq!(texts, ["", "b", "", "d"], "{out}");
    }
}
