//! Allows storing files to a file storage backend.
pub mod file_utils;
pub mod google_cloud_file_store;
pub mod local_file_store;
pub mod media_uploads;

use std::{
    os::unix::prelude::OsStrExt,
    path::{Path, PathBuf},
    pin::Pin,
};

use async_trait::async_trait;
use bytes::Bytes;
use futures::Stream;
use rand::distr::SampleString;

use uuid::Uuid;

use crate::prelude::*;
use headless_lms_base::config::ApplicationConfiguration;
use headless_lms_base::jwt::{DownloadClaim, JwtKey, claimed_file_url};

pub type GenericPayload = Pin<Box<dyn Stream<Item = Result<Bytes, anyhow::Error>>>>;
/**
Allows storing files to a file storage backend.
*/
#[async_trait(?Send)]
// `Send + Sync` on the trait object, not on its futures: work that must cross threads (the spawned
// CSV exports, the parallel seed) holds a `&dyn FileStore` across awaits, while the async methods
// themselves stay `?Send`.
pub trait FileStore: Send + Sync {
    /// Upload a file that's in memory to a path.
    async fn upload(&self, path: &Path, contents: Vec<u8>, mime_type: &str) -> UtilResult<()>;
    /// Upload a file without loading the whole file to memory
    async fn upload_stream(
        &self,
        path: &Path,
        mut contents: GenericPayload,
        mime_type: &str,
    ) -> UtilResult<()>;
    /// Download a file to memory.
    async fn download(&self, path: &Path) -> UtilResult<Vec<u8>>;
    /// Download a file without loading the whole file to memory.
    async fn download_stream(
        &self,
        path: &Path,
    ) -> UtilResult<Box<dyn Stream<Item = std::io::Result<Bytes>>>>;
    /// Get a url that can be used to download the file without authentication for a while.
    /// In most cases you probably want to use get_download_url() instead.
    async fn get_direct_download_url(&self, path: &Path) -> UtilResult<String>;
    /// Like [`Self::get_direct_download_url`], but browsers save the file as `file_name` instead
    /// of displaying it.
    async fn get_direct_attachment_download_url(
        &self,
        path: &Path,
        file_name: &str,
    ) -> UtilResult<String>;
    /// Get a url for a file in FileStore that can be used to access the resource.
    fn get_download_url(&self, path: &Path, app_conf: &ApplicationConfiguration) -> String {
        format!(
            "{}/api/v0/files/{}",
            app_conf.base_url,
            path.to_string_lossy()
        )
    }
    /// Get a url for a file whose storage path must not be handed out, such as anything derived
    /// from a student's answer. The claim-bearing sibling of [`Self::get_download_url`].
    ///
    /// The claim authorizes this one file and expires within the hour, so the url has to be minted
    /// again on every read: it cannot be persisted, and a response carrying one cannot be cached
    /// for another reader.
    fn get_claimed_download_url(
        &self,
        file_upload_id: Uuid,
        app_conf: &ApplicationConfiguration,
    ) -> UtilResult<String> {
        let jwt_key = JwtKey::new(&app_conf.jwt_password).map_err(|err| {
            util_err!(
                Other,
                "Failed to build the JWT signing key.".to_string(),
                err
            )
        })?;
        claimed_file_url(
            &app_conf.base_url,
            &jwt_key,
            DownloadClaim::expiring_in_1_hour(file_upload_id),
        )
        .map_err(|err| {
            util_err!(
                Other,
                "Failed to sign a file download claim.".to_string(),
                err
            )
        })
    }
    /// Delete a file. Errors with [`UtilErrorType::FileNotFound`] when nothing is stored at `path`.
    async fn delete(&self, path: &Path) -> UtilResult<()>;

    /// This function returns a path to a folder where downloaded files can be cached.
    fn get_cache_files_folder_path(&self) -> UtilResult<&Path>;

    async fn fetch_file_content_or_use_filesystem_cache(
        &self,
        file_path: &Path,
    ) -> UtilResult<Vec<u8>> {
        let cache_folder = self.get_cache_files_folder_path()?;
        let hash = blake3::hash(file_path.as_os_str().as_bytes());
        let cached_file_path = cache_folder.join(hash.to_hex().as_str());
        match tokio::fs::read(&cached_file_path).await {
            Ok(string) => return Ok(string),
            Err(_) => {
                info!(
                    "File not found in cache, fetching from file store using path: {}",
                    file_path.to_str().unwrap_or_default()
                );
            }
        }

        let random_filename = rand::distr::Alphanumeric.sample_string(&mut rand::rng(), 32);
        let temp_path = cache_folder.join(random_filename.as_str());

        let file_content = self.download(file_path).await?;

        tokio::fs::write(&temp_path, &file_content).await?;
        tokio::fs::rename(&temp_path, &cached_file_path).await?;
        Ok(file_content.to_vec())
    }
}

fn generate_cache_folder_dir() -> UtilResult<PathBuf> {
    let cache_files_path =
        std::env::var("HEADLESS_LMS_CACHE_FILES_PATH").map_err(|original_error| {
            UtilError::new(
                UtilErrorType::Other,
                "You need to define the HEADLESS_LMS_CACHE_FILES_PATH environment variable."
                    .to_string(),
                Some(original_error.into()),
            )
        })?;
    let path = PathBuf::from(cache_files_path).join("headlesss-lms-cached-files");
    if !path.exists() {
        std::fs::create_dir_all(&path)?;
    }
    Ok(path)
}

/// `Content-Disposition` that makes browsers save the file as `file_name`. The plain `filename`
/// is an ASCII fallback for clients that ignore the RFC 6266 `filename*`. Signed storage URLs use
/// [`ascii_attachment_content_disposition`] instead.
pub fn attachment_content_disposition(file_name: &str) -> String {
    let encoded_file_name =
        percent_encoding::utf8_percent_encode(file_name, percent_encoding::NON_ALPHANUMERIC);
    format!(
        "{}; filename*=UTF-8''{encoded_file_name}",
        ascii_attachment_content_disposition(file_name)
    )
}

/// `Content-Disposition` with only an ASCII `filename`, for signed Cloud Storage URLs:
/// google-cloud-storage signs a `*` in a query value unencoded while Cloud Storage verifies it as
/// `%2A`, so a `filename*` breaks the signature. Accents are dropped (`ö` becomes `o`); other
/// non-ASCII characters and `*` become `_`.
pub fn ascii_attachment_content_disposition(file_name: &str) -> String {
    use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};
    let ascii_file_name: String = file_name
        .nfd()
        .filter(|c| !is_combining_mark(*c))
        .map(|c| {
            if c.is_ascii() && !c.is_ascii_control() && !matches!(c, '"' | '\\' | '*') {
                c
            } else {
                '_'
            }
        })
        .collect();
    format!("attachment; filename=\"{ascii_file_name}\"")
}

fn path_to_str(path: &Path) -> UtilResult<&str> {
    let str = path.to_str();
    match str {
        Some(s) => Ok(s),
        None => Err(UtilError::new(
            UtilErrorType::Other,
            "Could not convert path to string because it contained invalid UTF-8 characters."
                .to_string(),
            None,
        )),
    }
}

pub fn organization_image_path(organization_id: Uuid, image_name: &str) -> UtilResult<PathBuf> {
    let path = PathBuf::from(format!(
        "organizations/{}/images/{}",
        organization_id, image_name
    ));
    Ok(path)
}

pub fn organization_audio_path(organization_id: Uuid, audio_name: &str) -> UtilResult<PathBuf> {
    let path = PathBuf::from(format!(
        "organizations/{}/audios/{}",
        organization_id, audio_name
    ));
    Ok(path)
}

pub fn organization_file_path(organization_id: Uuid, file_name: &str) -> UtilResult<PathBuf> {
    let path = PathBuf::from(format!(
        "organizations/{}/files/{}",
        organization_id, file_name
    ));
    Ok(path)
}

/// Where one version of a repository exercise's archive is stored. Every version gets its own
/// `archive_id`, so an upload never overwrites an archive something may still use. A sibling of
/// the pre-versioning path `repository_exercises/{repository_id}/{repository_exercise_id}`, which
/// a local file store could not hold as both a file and a directory.
pub fn repository_exercise_archive_path(
    repository_id: Uuid,
    repository_exercise_id: Uuid,
    archive_id: Uuid,
) -> PathBuf {
    PathBuf::from(format!(
        "repository_exercises/{repository_id}/{repository_exercise_id}-{archive_id}.tar.zst",
    ))
}

/// Where a repository checkout is stored while its exercise service prepares it. Removed again
/// once the service has answered.
pub fn repository_checkout_archive_path(repository_id: Uuid, checkout_id: Uuid) -> PathBuf {
    PathBuf::from(format!(
        "repository_exercises/{repository_id}/checkouts/{checkout_id}.tar.zst"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ascii_disposition_has_no_star_and_drops_accents() {
        assert_eq!(
            ascii_attachment_content_disposition("Hymiö*\"日.tar.zst"),
            "attachment; filename=\"Hymio___.tar.zst\""
        );
    }

    #[test]
    fn full_disposition_keeps_the_utf8_name() {
        assert_eq!(
            attachment_content_disposition("ö.zip"),
            "attachment; filename=\"o.zip\"; filename*=UTF-8''%C3%B6%2Ezip"
        );
    }
}
