//! El texto de un nombre de paso sigue el idioma activo. Va en su propio binario de pruebas
//! porque `set_language` es global y cambiaría lo que ven las pruebas del núcleo.

use temiktli_core::{StepName, i18n};

#[test]
fn step_name_text_fills_args() {
    i18n::set_language("es").unwrap();
    let name = StepName::new("step.insert_element").arg("tag", "p");
    assert_eq!(name.text(), "Insertar elemento: p");
}
