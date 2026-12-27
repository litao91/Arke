// Copyright (C) 2026 Koimsurai
// SPDX-License-Identifier: AGPL-3.0-only
// Additional terms under section 7 of the license: see NOTICE.

//! Interoperable spreadsheets, evidence lists and the fixed project folder template.

use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::SystemTime;

use rust_i18n::t;

use super::{Item, check, names::validate, sha256, write_new};

/// Format the user's local date and time for an export name or a rename rule.
pub fn stamp([y, m, d, h, min, s]: [u16; 6]) -> String {
    format!("{y:04}{m:02}{d:02}_{h:02}{min:02}{s:02}")
}

/// Columns for a directory or an audit export.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Inventory {
    /// Include folders, size in bytes, and full paths.
    Directory,
    /// Files only, with a relative path, metadata and the user's tag names.
    Audit {
        /// Include SHA-256 evidence checksums. Only this option reads every file in full.
        hash: bool,
    },
}

fn document_info(item: &Item) -> Option<String> {
    let ext = item.path.extension()?.to_str()?.to_ascii_lowercase();
    match ext.as_str() {
        "xlsx" | "xlsm" | "xltx" | "xltm" => {
            let names = crate::office::sheet_names(File::open(&item.path).ok()?).ok()?;
            Some(names.join(" / "))
        }
        "pdf" if item.bytes? <= crate::pdf_text::MAX_FILE => {
            let pages = crate::pdf_text::page_count(File::open(&item.path).ok()?)?;
            Some(pages.to_string())
        }
        _ => None,
    }
}

fn row(out: &mut impl Write, cells: &[&str]) -> io::Result<()> {
    for (i, cell) in cells.iter().enumerate() {
        if i != 0 {
            out.write_all(b",")?;
        }
        // Quoting alone does not keep a file or sheet name from being evaluated as a
        // formula when opened in a spreadsheet. Prefix those cells with an apostrophe.
        let literal = if cell.trim_start().starts_with(['=', '+', '-', '@'])
            || cell.starts_with(['\t', '\r', '\n'])
        {
            "'"
        } else {
            ""
        };
        write!(out, "\"{literal}{}\"", cell.replace('"', "\"\""))?;
    }
    out.write_all(b"\r\n")
}

/// Stream a BOM-prefixed CSV from the exact list in the preview. A cancelled or failed export
/// leaves no partial file. A document the bounded metadata reader cannot parse has a blank
/// metadata cell. A requested checksum must succeed.
pub fn export_csv(
    output: &Path,
    root: &Path,
    items: &[Item],
    kind: Inventory,
    tags: impl Fn(&Path) -> String,
    local: impl Fn(SystemTime) -> Option<[u16; 6]>,
    cancel: &AtomicBool,
) -> io::Result<()> {
    check(cancel)?;
    let folder = t!("inventory.folder");
    write_new(output, |file| {
        let mut out = BufWriter::new(file);
        out.write_all(b"\xef\xbb\xbf")?;
        match kind {
            Inventory::Directory => row(
                &mut out,
                &[
                    &t!("inventory.name"),
                    &t!("inventory.type"),
                    &t!("inventory.bytes"),
                    &t!("inventory.modified"),
                    &t!("inventory.path"),
                ],
            )?,
            Inventory::Audit { .. } => row(
                &mut out,
                &[
                    &t!("inventory.number"),
                    &t!("inventory.relative"),
                    &t!("inventory.name"),
                    &t!("inventory.format"),
                    &t!("inventory.size"),
                    &t!("inventory.modified"),
                    &t!("inventory.meta"),
                    &t!("inventory.tags"),
                    "SHA-256",
                ],
            )?,
        }
        let mut n = 0;
        for item in items {
            check(cancel)?;
            let time = item
                .modified
                .and_then(&local)
                .map_or_else(String::new, |[y, m, d, h, min, s]| {
                    format!("{y:04}-{m:02}-{d:02} {h:02}:{min:02}:{s:02}")
                });
            let ext = item
                .path
                .extension()
                .map_or_else(String::new, |s| format!(".{}", s.to_string_lossy()));
            match kind {
                Inventory::Directory => {
                    let ty = if item.bytes.is_some() {
                        &ext
                    } else {
                        folder.as_ref()
                    };
                    let size = item.bytes.map_or_else(String::new, |v| v.to_string());
                    row(
                        &mut out,
                        &[item.name(), ty, &size, &time, &item.path.to_string_lossy()],
                    )?;
                }
                Inventory::Audit { hash } => {
                    let Some(bytes) = item.bytes else { continue };
                    n += 1;
                    item.unchanged()?;
                    let digest = if hash {
                        sha256(&item.path, cancel)?
                    } else {
                        String::new()
                    };
                    let info = std::panic::catch_unwind(|| document_info(item))
                        .ok()
                        .flatten()
                        .unwrap_or_default();
                    let rel = item.path.strip_prefix(root).unwrap_or(&item.path);
                    row(
                        &mut out,
                        &[
                            &n.to_string(),
                            &rel.to_string_lossy(),
                            item.name(),
                            &ext.to_lowercase(),
                            &format!("{:.2}", bytes as f64 / 1024.0),
                            &time,
                            &info,
                            &tags(&item.path),
                            &digest,
                        ],
                    )?;
                }
            }
        }
        check(cancel)?;
        out.flush()
    })
}

/// The numbered template is shared with existing TSQDir projects. Keep the literal folder
/// names stable even if two people open the same project in different interface languages.
pub fn audit_folders(root: &Path, project: &str) -> io::Result<Vec<PathBuf>> {
    let mut folders = Vec::new();
    let project = project.trim();
    let base = if project.is_empty() {
        root.to_path_buf()
    } else {
        validate(project)?;
        let path = root.join(project);
        folders.push(path.clone());
        path
    };
    for rel in include_str!("audit-folders.txt").lines() {
        folders.push(
            rel.split('/')
                .fold(base.clone(), |parent, name| parent.join(name)),
        );
    }
    Ok(folders)
}

/// Office Open XML documents which can be created without launching Office.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Document {
    /// A Word document with an empty paragraph.
    Word,
    /// A workbook with one empty sheet.
    Excel,
}

impl Document {
    /// Extension including the dot.
    pub const fn extension(self) -> &'static str {
        match self {
            Self::Word => ".docx",
            Self::Excel => ".xlsx",
        }
    }
}

/// Write the document package in memory-backed resources. All XML parts are constants,
/// so no path or user-supplied text can enter XML.
pub fn create_document(path: &Path, kind: Document) -> io::Result<()> {
    use zip::write::SimpleFileOptions;
    const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    const PKG: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
    const TYPES: &str = "http://schemas.openxmlformats.org/package/2006/content-types";
    const MIME: &str = "application/vnd.openxmlformats-officedocument";
    const SHEET: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
    const WORD: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";

    let (part, ty, extra) = match kind {
        Document::Word => (
            "word/document.xml",
            "wordprocessingml.document.main",
            String::new(),
        ),
        Document::Excel => (
            "xl/workbook.xml",
            "spreadsheetml.sheet.main",
            format!(
                r#"<Override PartName="/xl/worksheets/sheet1.xml" ContentType="{MIME}.spreadsheetml.worksheet+xml"/>"#
            ),
        ),
    };
    write_new(path, |file| {
        let mut zip = zip::ZipWriter::new(file);
        let options =
            SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        zip.start_file("[Content_Types].xml", options)?;
        write!(
            zip,
            r#"<Types xmlns="{TYPES}"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/{part}" ContentType="{MIME}.{ty}+xml"/>{extra}</Types>"#
        )?;
        zip.start_file("_rels/.rels", options)?;
        write!(
            zip,
            r#"<Relationships xmlns="{PKG}"><Relationship Id="rId1" Type="{REL}/officeDocument" Target="{part}"/></Relationships>"#
        )?;
        zip.start_file(part, options)?;
        match kind {
            Document::Word => {
                write!(
                    zip,
                    r#"<w:document xmlns:w="{WORD}"><w:body><w:p/></w:body></w:document>"#
                )?;
            }
            Document::Excel => {
                write!(
                    zip,
                    r#"<workbook xmlns="{SHEET}" xmlns:r="{REL}"><sheets><sheet name="Sheet1" sheetId="1" r:id="rId1"/></sheets></workbook>"#
                )?;
                zip.start_file("xl/_rels/workbook.xml.rels", options)?;
                write!(
                    zip,
                    r#"<Relationships xmlns="{PKG}"><Relationship Id="rId1" Type="{REL}/worksheet" Target="worksheets/sheet1.xml"/></Relationships>"#
                )?;
                zip.start_file("xl/worksheets/sheet1.xml", options)?;
                write!(
                    zip,
                    r#"<worksheet xmlns="{SHEET}"><sheetData/></worksheet>"#
                )?;
            }
        }
        zip.finish()?;
        Ok(())
    })
}
