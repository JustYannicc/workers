//! What a file is by its bytes, whatever its name says.

/// A kind that a file shows by itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Png,
    Jpeg,
    Gif,
    Webp,
    Pdf,
    Office,
    Zip,
    Mp4,
    Mp3,
    Text,
    Program,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Png => "a PNG picture",
            Self::Jpeg => "a JPEG picture",
            Self::Gif => "a GIF picture",
            Self::Webp => "a WebP picture",
            Self::Pdf => "a PDF",
            Self::Office => "an Office file",
            Self::Zip => "a ZIP archive",
            Self::Mp4 => "an MP4 video",
            Self::Mp3 => "an MP3 recording",
            Self::Text => "plain text",
            Self::Program => "a program",
        }
    }

    /// The kind that a file's name promises, for endings that promise one.
    fn promised(filename: &str) -> Option<Self> {
        let ending = filename.trim_end().rsplit_once('.')?.1.to_ascii_lowercase();
        Some(match ending.as_str() {
            "png" => Self::Png,
            "jpg" | "jpeg" => Self::Jpeg,
            "gif" => Self::Gif,
            "webp" => Self::Webp,
            "pdf" => Self::Pdf,
            "docx" | "xlsx" | "pptx" | "docm" | "xlsm" | "pptm" => Self::Office,
            "zip" => Self::Zip,
            "mp4" | "m4v" => Self::Mp4,
            "mp3" => Self::Mp3,
            "txt" | "md" | "csv" | "json" | "yaml" | "yml" | "log" | "html" | "svg" => Self::Text,
            _ => return None,
        })
    }

    /// None for what this table doesn't know.
    fn of(bytes: &[u8]) -> Option<Self> {
        let starts = |start: &[u8]| bytes.starts_with(start);
        let at = |from: usize, is: &[u8]| bytes.get(from..from + is.len()) == Some(is);
        if starts(b"%PDF-") {
            return Some(Self::Pdf);
        }
        if let Ok(text) = std::str::from_utf8(bytes) {
            let is_unseen = |c: char| c.is_control() && !"\t\n\r\u{c}".contains(c);
            if !text.contains(is_unseen) {
                return Some(match text.starts_with("#!") {
                    true => Self::Program,
                    false => Self::Text,
                });
            }
        }
        let programs: [&[u8]; 7] = [
            b"MZ",
            b"\x7fELF",
            b"\xfe\xed\xfa\xce",
            b"\xfe\xed\xfa\xcf",
            b"\xce\xfa\xed\xfe",
            b"\xcf\xfa\xed\xfe",
            b"\xca\xfe\xba\xbe",
        ];
        let video = [
            "isom", "iso2", "iso4", "iso5", "iso6", "mp41", "mp42", "avc1", "M4V ", "dash",
        ];
        Some(match bytes {
            _ if programs.into_iter().any(starts) => Self::Program,
            _ if starts(b"\x89PNG\r\n\x1a\n") => Self::Png,
            _ if starts(b"\xff\xd8\xff") => Self::Jpeg,
            _ if starts(b"GIF87a") || starts(b"GIF89a") => Self::Gif,
            _ if starts(b"RIFF") && at(8, b"WEBP") => Self::Webp,
            _ if starts(b"PK\x03\x04") && is_office(bytes) => Self::Office,
            _ if starts(b"PK\x03\x04") || starts(b"PK\x05\x06") => Self::Zip,
            _ if at(4, b"ftyp") && video.iter().any(|kind| at(8, kind.as_bytes())) => Self::Mp4,
            _ if starts(b"ID3") => Self::Mp3,
            // A frame of it: a bit rate and a sample rate that there are.
            [0xff, 0xfb | 0xfa | 0xf3 | 0xf2, rate, ..]
                if !matches!(rate >> 4, 0 | 15) && rate & 0x0c != 0x0c =>
            {
                Self::Mp3
            }
            _ => return None,
        })
    }
}

/// The names in a ZIP archive, which are never compressed: before each file, and once
/// more in the list at the end.
fn names(archive: &[u8]) -> impl Iterator<Item = &[u8]> {
    archive
        .windows(4)
        .enumerate()
        .filter_map(move |(at, sign)| {
            let (length, name) = match sign {
                b"PK\x03\x04" => (at + 26, at + 30),
                b"PK\x01\x02" => (at + 28, at + 46),
                _ => return None,
            };
            let length = [*archive.get(length)?, *archive.get(length + 1)?];
            archive.get(name..name + usize::from(u16::from_le_bytes(length)))
        })
}

/// Whether an archive is a document, a workbook or a presentation. Installers and
/// packages have the list of content types too.
fn is_office(archive: &[u8]) -> bool {
    let main: [&[u8]; 3] = [b"word/document", b"xl/workbook", b"ppt/presentation"];
    names(archive).any(|name| name == b"[Content_Types].xml")
        && names(archive).any(|name| main.iter().any(|main| name.starts_with(main)))
}

/// Whether an archive names a part that Office keeps macros in.
fn has_macros(archive: &[u8]) -> bool {
    names(archive).any(|name| {
        let name = String::from_utf8_lossy(name).to_ascii_lowercase();
        name.ends_with("vbaproject.bin") || name.starts_with("xl/macrosheets/")
    })
}

/// What a file is, for somebody who can't open it, with `size` in it. In capitals
/// when it is known to be something else than its name says, and only then. `is_open`:
/// what is in it can be read in the call.
pub fn what(filename: &str, bytes: &[u8], size: &str, is_open: bool) -> String {
    let unread = if is_open {
        ""
    } else {
        ", contents can't be read here"
    };
    let (is, says) = (Kind::of(bytes), Kind::promised(filename));
    let Some(is) = is else {
        return match says {
            None => format!("{size}{unread}"),
            Some(says) => format!("not recognised as {}, {size}{unread}", says.name()),
        };
    };
    // An Office file is an archive, and an archive may hold an Office file as it is.
    let is = match (is, says) {
        (Kind::Office, Some(Kind::Zip)) => Kind::Zip,
        (is, _) => is,
    };
    let more = match is {
        Kind::Office | Kind::Zip if has_macros(bytes) => ", with macros",
        _ => "",
    };
    match (is, says) {
        (is, Some(says)) if is != says => {
            let is = format!("{}{more}", is.name()).to_uppercase();
            format!("NOT {}: {is}, {size}", says.name().to_uppercase())
        }
        (Kind::Text, _) if is_open => size.to_string(),
        // Somebody could read it, if it had come as text.
        (Kind::Text, _) => format!("{}, {size}{unread}", is.name()),
        _ => format!("{}{more}, {size}", is.name()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A ZIP archive of empty files.
    fn archive(names: &[&str]) -> Vec<u8> {
        let mut out = Vec::new();
        for (sign, before, after) in [(b"PK\x03\x04", 22, 2), (b"PK\x01\x02", 24, 16)] {
            for name in names {
                out.extend_from_slice(sign);
                out.resize(out.len() + before, 0);
                out.extend_from_slice(&(name.len() as u16).to_le_bytes());
                out.resize(out.len() + after, 0);
                out.extend_from_slice(name.as_bytes());
            }
        }
        out
    }

    #[test]
    fn a_file_is_what_its_first_bytes_say() {
        const TYPES: &str = "[Content_Types].xml";
        let office = archive(&[TYPES, "word/document.xml"]);
        // As some programs write it: that part comes last.
        let excel = archive(&["docProps/app.xml", "xl/workbook.xml", TYPES]);
        let installer = archive(&["AppxManifest.xml", "setup.exe", TYPES]);
        let zip = archive(&["notes.txt", "word/document.xml"]);
        let cases: &[(&[u8], Option<Kind>)] = &[
            (b"\x89PNG\r\n\x1a\n\0", Some(Kind::Png)),
            (b"\xff\xd8\xff\xe0", Some(Kind::Jpeg)),
            (b"GIF89a\x01\0", Some(Kind::Gif)),
            (b"RIFF\x01\0\0\0WEBPVP8 ", Some(Kind::Webp)),
            (b"RIFF\x01\0\0\0WAVEfmt ", None),
            (b"%PDF-1.7\n", Some(Kind::Pdf)),
            (&office, Some(Kind::Office)),
            (&excel, Some(Kind::Office)),
            (&installer, Some(Kind::Zip)),
            (&zip, Some(Kind::Zip)),
            (b"PK\x03\x04", Some(Kind::Zip)),
            (b"\0\0\0\x20ftypisom", Some(Kind::Mp4)),
            (b"\0\0\0\x20ftypheic", None),
            (b"ID3\x04\0", Some(Kind::Mp3)),
            (b"\xff\xfb\x90\x64", Some(Kind::Mp3)),
            (b"\xff\xfb\xf0\0", None),
            (b"MZ\x90\0", Some(Kind::Program)),
            (b"\x7fELF\x02", Some(Kind::Program)),
            (b"\xcf\xfa\xed\xfe", Some(Kind::Program)),
            (b"#!/bin/sh\necho", Some(Kind::Program)),
            ("Zoë, MZ\r\n".as_bytes(), Some(Kind::Text)),
            (b"", Some(Kind::Text)),
            (b"\0\x01\x02", None),
            (b"R", Some(Kind::Text)),
        ];
        for (bytes, kind) in cases {
            assert_eq!(Kind::of(bytes), *kind, "{bytes:?}");
        }
    }

    #[test]
    fn a_name_that_says_something_else_is_told_in_capitals() {
        let pdf = b"%PDF-1.7";
        let office = archive(&["[Content_Types].xml", "xl/workbook.xml"]);
        let macros = archive(&[
            "[Content_Types].xml",
            "xl/workbook.xml",
            "xl/vbaProject.bin",
        ]);
        let installer = archive(&["AppxManifest.xml", "[Content_Types].xml"]);
        let cases: &[(&str, &[u8], &str)] = &[
            ("plan.pdf", pdf, "a PDF, 1 KB"),
            ("plan.PDF ", pdf, "a PDF, 1 KB"),
            ("plan", pdf, "a PDF, 1 KB"),
            ("plan.xyz", pdf, "a PDF, 1 KB"),
            ("plan.pdf", b"MZ\x90\0", "NOT A PDF: A PROGRAM, 1 KB"),
            ("plan.pdf.png", pdf, "NOT A PNG PICTURE: A PDF, 1 KB"),
            (
                "plan.pdf",
                b"\0\x01",
                "not recognised as a PDF, 1 KB, contents can't be read here",
            ),
            // "Köln" as Windows writes it, and "a;b" in UTF-16.
            (
                "kunden.csv",
                b"Ort;K\xf6ln\r\n",
                "not recognised as plain text, 1 KB, contents can't be read here",
            ),
            (
                "kunden.csv",
                b"\xff\xfea\0;\0b\0",
                "not recognised as plain text, 1 KB, contents can't be read here",
            ),
            ("report.xlsx", &office, "an Office file, 1 KB"),
            ("reports.zip", &office, "a ZIP archive, 1 KB"),
            ("report.pdf", &office, "NOT A PDF: AN OFFICE FILE, 1 KB"),
            ("budget.xlsm", &macros, "an Office file, with macros, 1 KB"),
            ("budget.xlsx", &macros, "an Office file, with macros, 1 KB"),
            ("budget.zip", &macros, "a ZIP archive, with macros, 1 KB"),
            (
                "budget.pdf",
                &macros,
                "NOT A PDF: AN OFFICE FILE, WITH MACROS, 1 KB",
            ),
            ("setup.msix", &installer, "a ZIP archive, 1 KB"),
            (
                "report.docx",
                &installer,
                "NOT AN OFFICE FILE: A ZIP ARCHIVE, 1 KB",
            ),
            ("plan.xyz", b"\0\x01", "1 KB, contents can't be read here"),
            (
                "plan.txt",
                b"Hi",
                "plain text, 1 KB, contents can't be read here",
            ),
        ];
        for (name, bytes, said) in cases {
            assert_eq!(what(name, bytes, "1 KB", false), *said, "{name}");
        }
        // What can be read in the call is held against its name all the same.
        for (name, text, said) in [
            ("a.txt", "Hi", "1 KB"),
            ("a", "Hi", "1 KB"),
            ("plan.pdf", "Hi", "NOT A PDF: PLAIN TEXT, 1 KB"),
            ("a.txt", "#!/bin/sh", "NOT PLAIN TEXT: A PROGRAM, 1 KB"),
            ("run.sh", "#!/bin/sh", "a program, 1 KB"),
            ("a.txt", "a\u{1}", "not recognised as plain text, 1 KB"),
        ] {
            assert_eq!(what(name, text.as_bytes(), "1 KB", true), said, "{name}");
        }
    }
}
