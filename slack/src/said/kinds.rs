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
            _ if starts(b"PK\x03\x04") && has_content_types(bytes) => Self::Office,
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

/// Whether a ZIP archive names the part that every Office file has. Programs put it
/// first, last or in between, and a name in an archive is never compressed.
fn has_content_types(bytes: &[u8]) -> bool {
    let mut after = bytes.split(|byte| *byte == b'[').skip(1);
    after.any(|rest| rest.starts_with(b"Content_Types].xml"))
}

/// What a file is, for somebody who can't open it, with `size` in it. In capitals
/// when it is known to be something else than its name says, and only then.
pub fn what(filename: &str, bytes: &[u8], size: &str) -> String {
    const UNREAD: &str = "contents can't be read here";
    let (is, says) = (Kind::of(bytes), Kind::promised(filename));
    match (is, says) {
        (None, None) => format!("{size}, {UNREAD}"),
        (None, Some(says)) => format!("not recognised as {}, {size}, {UNREAD}", says.name()),
        // An Office file is one, and an archive may hold an Office file as it is.
        (Some(Kind::Office), Some(Kind::Zip)) => format!("{}, {size}", Kind::Zip.name()),
        (Some(is), Some(says)) if is != says => {
            let (is, says) = (is.name().to_uppercase(), says.name().to_uppercase());
            format!("NOT {says}: {is}, {size}")
        }
        // Somebody could read it, if it had come as text.
        (Some(Kind::Text), _) => format!("{}, {size}, {UNREAD}", Kind::Text.name()),
        (Some(is), _) => format!("{}, {size}", is.name()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_what_its_first_bytes_say() {
        let office = [b"PK\x03\x04".as_slice(), &[0; 26], b"[Content_Types].xml"].concat();
        // As some programs write it: that part comes last.
        let excel = [
            b"PK\x03\x04".as_slice(),
            &[0; 26],
            b"docProps/app.xml[[\xff\0PK\x03\x04",
            &[0; 26],
            b"[Content_Types].xml\x03\0",
        ]
        .concat();
        let zip = [b"PK\x03\x04".as_slice(), &[0; 26], b"notes.txt"].concat();
        let cases: &[(&[u8], Option<Kind>)] = &[
            (b"\x89PNG\r\n\x1a\n\0", Some(Kind::Png)),
            (b"\xff\xd8\xff\xe0", Some(Kind::Jpeg)),
            (b"GIF89a\x01\0", Some(Kind::Gif)),
            (b"RIFF\x01\0\0\0WEBPVP8 ", Some(Kind::Webp)),
            (b"RIFF\x01\0\0\0WAVEfmt ", None),
            (b"%PDF-1.7\n", Some(Kind::Pdf)),
            (&office, Some(Kind::Office)),
            (&excel, Some(Kind::Office)),
            (&zip, Some(Kind::Zip)),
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
        let office = [b"PK\x03\x04".as_slice(), &[0; 26], b"[Content_Types].xml"].concat();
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
            ("plan.xyz", b"\0\x01", "1 KB, contents can't be read here"),
            (
                "plan.txt",
                b"Hi",
                "plain text, 1 KB, contents can't be read here",
            ),
        ];
        for (name, bytes, said) in cases {
            assert_eq!(what(name, bytes, "1 KB"), *said, "{name}");
        }
    }
}
