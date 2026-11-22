//! File kind groups (images, documents, ...) based on file extensions.

use serde::{Deserialize, Serialize};
use std::fmt;

/// A broad group of file types, decided by extension.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum FileKind {
    Images,
    Documents,
    Archives,
    Installers,
    Audio,
    Video,
}

const IMAGES: &[&str] = &[
    "jpg", "jpeg", "png", "gif", "bmp", "webp", "tif", "tiff", "heic", "heif", "avif", "svg",
    "ico", "raw", "cr2", "cr3", "nef", "arw", "dng", "orf", "rw2", "psd", "xcf",
];
const DOCUMENTS: &[&str] = &[
    "pdf", "doc", "docx", "odt", "rtf", "txt", "md", "xls", "xlsx", "ods", "csv", "ppt", "pptx",
    "odp", "epub", "mobi", "pages", "numbers", "key", "tex", "xps",
];
const ARCHIVES: &[&str] = &[
    "zip", "rar", "7z", "tar", "gz", "tgz", "bz2", "tbz2", "xz", "txz", "zst", "lz", "lzma", "cab",
    "iso",
];
const INSTALLERS: &[&str] = &[
    "exe",
    "msi",
    "msix",
    "msixbundle",
    "appx",
    "appxbundle",
    "dmg",
    "pkg",
    "mpkg",
    "deb",
    "rpm",
    "appimage",
    "flatpakref",
    "snap",
    "apk",
    "aab",
];
const AUDIO: &[&str] = &[
    "mp3", "wav", "flac", "aac", "ogg", "oga", "opus", "m4a", "wma", "aif", "aiff", "alac", "mid",
    "midi", "amr",
];
const VIDEO: &[&str] = &[
    "mp4", "m4v", "mkv", "mov", "avi", "webm", "wmv", "flv", "mpg", "mpeg", "3gp", "ogv", "vob",
];

impl FileKind {
    /// All kinds, in display order.
    pub const ALL: [FileKind; 6] = [
        FileKind::Images,
        FileKind::Documents,
        FileKind::Archives,
        FileKind::Installers,
        FileKind::Audio,
        FileKind::Video,
    ];

    /// Lower-case extensions (without dot) that belong to this kind.
    pub fn extensions(self) -> &'static [&'static str] {
        match self {
            FileKind::Images => IMAGES,
            FileKind::Documents => DOCUMENTS,
            FileKind::Archives => ARCHIVES,
            FileKind::Installers => INSTALLERS,
            FileKind::Audio => AUDIO,
            FileKind::Video => VIDEO,
        }
    }

    /// Finds the kind of an extension (case-insensitive, without the dot).
    pub fn from_extension(ext: &str) -> Option<FileKind> {
        let ext = ext.to_ascii_lowercase();
        FileKind::ALL
            .into_iter()
            .find(|k| k.extensions().contains(&ext.as_str()))
    }

    /// The name used in config files and the `{kind}` placeholder.
    pub fn as_str(self) -> &'static str {
        match self {
            FileKind::Images => "images",
            FileKind::Documents => "documents",
            FileKind::Archives => "archives",
            FileKind::Installers => "installers",
            FileKind::Audio => "audio",
            FileKind::Video => "video",
        }
    }
}

impl fmt::Display for FileKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lookup_is_case_insensitive() {
        assert_eq!(FileKind::from_extension("JPG"), Some(FileKind::Images));
        assert_eq!(FileKind::from_extension("pdf"), Some(FileKind::Documents));
        assert_eq!(FileKind::from_extension("Zip"), Some(FileKind::Archives));
        assert_eq!(FileKind::from_extension("exe"), Some(FileKind::Installers));
        assert_eq!(FileKind::from_extension("flac"), Some(FileKind::Audio));
        assert_eq!(FileKind::from_extension("mkv"), Some(FileKind::Video));
        assert_eq!(FileKind::from_extension("rs"), None);
        assert_eq!(FileKind::from_extension(""), None);
    }

    #[test]
    fn extensions_belong_to_one_kind_only() {
        for k in FileKind::ALL {
            for e in k.extensions() {
                assert_eq!(FileKind::from_extension(e), Some(k), "{e} is ambiguous");
            }
        }
    }

    #[test]
    fn serde_names() {
        #[derive(Deserialize)]
        struct W {
            k: Vec<FileKind>,
        }
        let w: W = toml::from_str(r#"k = ["images", "installers"]"#).unwrap();
        assert_eq!(w.k, vec![FileKind::Images, FileKind::Installers]);
    }
}
