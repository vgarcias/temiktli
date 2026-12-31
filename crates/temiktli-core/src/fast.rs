//! Tablas por número (el id de un nodo o su dirección). El reparto de la biblioteca estándar
//! resiste claves elegidas con mala intención, que aquí no hay: estas las pone el programa, y una
//! página grande consulta decenas de miles en cada orden.

use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};

pub(crate) type NumMap<K, V> = HashMap<K, V, BuildHasherDefault<NumHasher>>;

#[derive(Default)]
pub(crate) struct NumHasher(u64);

impl Hasher for NumHasher {
    fn finish(&self) -> u64 {
        // Las direcciones acaban en ceros: el producto deja lo bueno arriba, y el giro lo baja.
        self.0.rotate_left(26)
    }
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.write_u64(b.into());
        }
    }
    fn write_u64(&mut self, n: u64) {
        self.0 = (self.0.rotate_left(5) ^ n).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    }
    fn write_usize(&mut self, n: usize) {
        self.write_u64(n as u64);
    }
}
