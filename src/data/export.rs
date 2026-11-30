//! Exportação em TXT e PDF sem dependências externas (issue #31).
//!
//! O PDF é intencionalmente simples: uma página A4 com Helvetica/WinAnsi,
//! suficiente para favoritos e anotações. Texto fora de Latin-1 vira `?`.

use crate::data::models::Result;
use std::fs;
use std::path::Path;

fn latin1(s: &str) -> String {
    s.chars()
        .map(|c| if (c as u32) <= 255 { c } else { '?' })
        .collect()
}

pub fn escrever_txt(caminho: &Path, titulo: &str, linhas: &[String]) -> Result<()> {
    let mut out = String::new();
    out.push_str(titulo);
    out.push('\n');
    out.push_str(&"=".repeat(titulo.chars().count().max(1)));
    out.push_str("\n\n");
    for linha in linhas {
        out.push_str(linha);
        out.push('\n');
    }
    fs::write(caminho, out)?;
    Ok(())
}

pub fn escrever_pdf(caminho: &Path, titulo: &str, linhas: &[String]) -> Result<()> {
    let mut conteudo = String::from("BT\n/F1 11 Tf\n14 TL\n50 790 Td\n");
    let mut linhas_pdf = vec![titulo.to_string()];
    linhas_pdf.extend_from_slice(linhas);
    for linha in linhas_pdf {
        let limpa = latin1(&linha)
            .replace('\\', "\\\\")
            .replace('(', "\\(")
            .replace(')', "\\)");
        conteudo.push_str(&format!("({}) Tj\nT*\n", limpa));
    }
    conteudo.push_str("ET\n");

    let mut pdf = Vec::new();
    pdf.extend_from_slice(b"%PDF-1.4\n");
    let mut offsets = [0usize; 6];

    offsets[1] = pdf.len();
    pdf.extend_from_slice(b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n");
    offsets[2] = pdf.len();
    pdf.extend_from_slice(b"2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n");
    offsets[3] = pdf.len();
    pdf.extend_from_slice(
        b"3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] \
          /Resources << /Font << /F1 4 0 R >> >> /Contents 5 0 R >>\nendobj\n",
    );
    offsets[4] = pdf.len();
    pdf.extend_from_slice(
        b"4 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica \
          /Encoding /WinAnsiEncoding >>\nendobj\n",
    );
    offsets[5] = pdf.len();
    pdf.extend_from_slice(
        format!("5 0 obj\n<< /Length {} >>\nstream\n", conteudo.len()).as_bytes(),
    );
    pdf.extend_from_slice(conteudo.as_bytes());
    pdf.extend_from_slice(b"endstream\nendobj\n");

    let xref = pdf.len();
    pdf.extend_from_slice(b"xref\n0 6\n0000000000 65535 f \n");
    for offset in offsets.iter().skip(1) {
        pdf.extend_from_slice(format!("{:010} 00000 n \n", offset).as_bytes());
    }
    pdf.extend_from_slice(
        format!(
            "trailer\n<< /Size 6 /Root 1 0 R >>\nstartxref\n{}\n%%EOF\n",
            xref
        )
        .as_bytes(),
    );

    fs::write(caminho, pdf)?;
    Ok(())
}
