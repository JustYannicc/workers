//! The saved screenshots: `<data_dir>/media/<device>/screenshot-<ms>.png`.

use std::path::PathBuf;

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use iii_device_control::now_ms;
use schemars::JsonSchema;
use serde::Serialize;

use crate::avd;

/// Largest slice `media::read` returns: base64 stays inside one message.
pub const MAX_READ_CHUNK: u64 = 8 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct MediaInfo {
    /// `<udid>/<file>`: pass it to `media::read` / `media::delete`.
    pub name: String,
    pub udid: String,
    /// `screenshot`.
    pub kind: String,
    pub mime: String,
    pub bytes: u64,
    pub created_ms: i64,
}

pub struct Media {
    pub root: PathBuf,
}

impl Media {
    pub async fn save(&self, udid: &str, png: &[u8]) -> Result<MediaInfo, String> {
        let created_ms = now_ms();
        let name = format!("{udid}/screenshot-{created_ms}.png");
        let path = self.path(&name)?;
        let folder = path.parent().ok_or("invalid media name")?;
        tokio::fs::create_dir_all(folder)
            .await
            .map_err(|e| format!("create media folder: {e}"))?;
        tokio::fs::write(&path, png)
            .await
            .map_err(|e| format!("save the screenshot: {e}"))?;
        Ok(MediaInfo {
            name,
            udid: udid.to_string(),
            kind: "screenshot".into(),
            mime: "image/png".into(),
            bytes: png.len() as u64,
            created_ms,
        })
    }

    /// A media name's path, refusing anything that is not exactly one of this
    /// worker's screenshots.
    fn path(&self, name: &str) -> Result<PathBuf, String> {
        let known = name
            .split_once('/')
            .filter(|(udid, file)| avd::valid_id(udid) && taken_ms(file).is_some());
        match known {
            Some((udid, file)) => Ok(self.root.join(udid).join(file)),
            None => Err("invalid media name: see android::media::list".into()),
        }
    }

    pub fn list(&self, udid: Option<&str>) -> Vec<MediaInfo> {
        let mut out = Vec::new();
        let folders = std::fs::read_dir(&self.root).into_iter().flatten();
        for folder in folders.flatten() {
            let device = folder.file_name().to_string_lossy().into_owned();
            if udid.is_some_and(|u| u != device) || !avd::valid_id(&device) {
                continue;
            }
            let files = std::fs::read_dir(folder.path()).into_iter().flatten();
            for file in files.flatten() {
                let name = file.file_name().to_string_lossy().into_owned();
                let (Some(created_ms), Ok(meta)) = (taken_ms(&name), file.metadata()) else {
                    continue;
                };
                out.push(MediaInfo {
                    name: format!("{device}/{name}"),
                    udid: device.clone(),
                    kind: "screenshot".into(),
                    mime: "image/png".into(),
                    bytes: meta.len(),
                    created_ms,
                });
            }
        }
        out.sort_by_key(|m| std::cmp::Reverse(m.created_ms));
        out
    }

    /// One slice of a media file, base64: (data, bytes read, bytes in all).
    pub async fn read(
        &self,
        name: &str,
        offset: u64,
        length: u64,
    ) -> Result<(String, u64, u64), String> {
        let bytes = tokio::fs::read(self.path(name)?)
            .await
            .map_err(|_| "no such media".to_string())?;
        let total = bytes.len() as u64;
        let from = offset.min(total);
        let to = from + length.clamp(1, MAX_READ_CHUNK).min(total - from);
        let slice = &bytes[from as usize..to as usize];
        Ok((BASE64.encode(slice), to - from, total))
    }

    pub async fn delete(&self, name: &str) -> Result<bool, String> {
        Ok(tokio::fs::remove_file(self.path(name)?).await.is_ok())
    }
}

/// `screenshot-<ms>.png` → ms.
fn taken_ms(file: &str) -> Option<i64> {
    let ms = file.strip_prefix("screenshot-")?.strip_suffix(".png")?;
    let digits = !ms.is_empty() && ms.bytes().all(|b| b.is_ascii_digit());
    digits.then(|| ms.parse().ok()).flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_our_own_file_names_are_read() {
        assert_eq!(
            taken_ms("screenshot-1790532937493.png"),
            Some(1790532937493)
        );
        for bad in [
            "screenshot-.png",
            "screenshot-1.png/../x",
            "screenshot-+1.png",
            "a.png",
        ] {
            assert_eq!(taken_ms(bad), None, "{bad}");
        }
    }

    #[tokio::test]
    async fn a_picture_is_saved_listed_read_in_slices_and_deleted() {
        let dir = tempfile::tempdir().unwrap();
        let media = Media {
            root: dir.path().join("media"),
        };
        assert!(media.list(None).is_empty());
        let saved = media.save("Pixel_7", b"0123456789").await.unwrap();
        assert_eq!(media.list(Some("Pixel_7"))[0].name, saved.name);
        assert!(media.list(Some("Other")).is_empty());
        let slice = media.read(&saved.name, 8, 5).await.unwrap();
        assert_eq!(slice, (BASE64.encode("89"), 2, 10));
        assert_eq!(media.read(&saved.name, 99, 5).await.unwrap().1, 0);
        assert!(
            media
                .read("../secrets/screenshot-1.png", 0, 5)
                .await
                .is_err()
        );
        assert!(media.delete(&saved.name).await.unwrap());
        assert!(!media.delete(&saved.name).await.unwrap());
    }
}
