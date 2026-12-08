// SPDX-License-Identifier: GPL-3.0-or-later
//! Processo de trabalho do motor de PDF, usado pelos testes de pdf-core.
//! O aplicativo usa o próprio executável com o argumento `--motor-pdf`.

fn main() {
    pdf_core::remote::serve();
}
