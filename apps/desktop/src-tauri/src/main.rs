// SPDX-License-Identifier: GPL-3.0-or-later
// Sem janela de console no Windows em versões de distribuição.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    meu_leitor_pdf_lib::run()
}
