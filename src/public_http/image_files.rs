use base64::{Engine, engine::general_purpose::STANDARD};
use sha2::{Digest, Sha256};
use std::{
    io::Write,
    path::{Path, PathBuf},
    sync::LazyLock,
};

static IMAGE_DIRECTORY: LazyLock<Option<PathBuf>> = LazyLock::new(|| {
    crate::platform::dirs::AppDirs::discover().ok().map(|dirs| {
        dirs.runtime
            .join(crate::platform::dirs::APP_DIRECTORY)
            .join("images")
    })
});

const ORIGINALS: &str = "original";

const EXTENSIONS: [(&str, &str); 5] = [
    ("image/png", "png"),
    ("image/jpeg", "jpg"),
    ("image/gif", "gif"),
    ("image/webp", "webp"),
    ("image/bmp", "bmp"),
];

fn file_url(path: &Path) -> String {
    let mut url = String::from("file://");
    for byte in path.as_os_str().as_encoded_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' => {
                url.push(*byte as char)
            }
            other => url.push_str(&format!("%{other:02X}")),
        }
    }
    url
}

fn prepare_image_directory(directory: &Path) -> Result<(), &'static str> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(directory)
            .map_err(|_| "public_image_store_unavailable")?;
    }
    #[cfg(not(unix))]
    std::fs::create_dir_all(directory).map_err(|_| "public_image_store_unavailable")?;
    Ok(())
}

pub fn store(data_uri: &str) -> Result<String, &'static str> {
    let directory = IMAGE_DIRECTORY
        .as_deref()
        .ok_or("public_image_store_unavailable")?;
    store_in(directory, data_uri)
}

fn store_in(directory: &Path, data_uri: &str) -> Result<String, &'static str> {
    let (head, payload) = data_uri.split_once(',').ok_or("public_image_refused")?;
    let mime = head
        .strip_prefix("data:")
        .and_then(|rest| rest.strip_suffix(";base64"))
        .ok_or("public_image_refused")?;
    let extension = EXTENSIONS
        .iter()
        .find(|(known, _)| *known == mime)
        .map(|(_, extension)| *extension)
        .ok_or("public_image_refused")?;
    let bytes = STANDARD
        .decode(payload)
        .map_err(|_| "public_image_refused")?;
    let digest = Sha256::digest(&bytes);
    let name = format!(
        "{}.{extension}",
        digest
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
    );
    let path = write_once(directory, &name, &bytes)?;
    Ok(file_url(&path))
}

pub fn keep_original(url: &str, bytes: &[u8]) -> Result<(), &'static str> {
    let directory = IMAGE_DIRECTORY
        .as_deref()
        .ok_or("public_image_store_unavailable")?;
    keep_original_in(directory, url, bytes)
}

fn keep_original_in(directory: &Path, url: &str, bytes: &[u8]) -> Result<(), &'static str> {
    if !is_stored_in(directory, url) {
        return Err("public_image_store_unavailable");
    }
    let name = url.rsplit('/').next().ok_or("public_image_refused")?;
    write_once(&directory.join(ORIGINALS), name, bytes)?;
    Ok(())
}

fn write_once(directory: &Path, name: &str, bytes: &[u8]) -> Result<PathBuf, &'static str> {
    prepare_image_directory(directory)?;
    let path = directory.join(name);
    if !path.is_file() {
        let staging = directory.join(format!(".{name}.{}", std::process::id()));
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options
            .open(&staging)
            .map_err(|_| "public_image_store_unavailable")?;
        file.write_all(bytes)
            .map_err(|_| "public_image_store_unavailable")?;
        std::fs::rename(&staging, &path).map_err(|_| {
            let _ = std::fs::remove_file(&staging);
            "public_image_store_unavailable"
        })?;
    }
    Ok(path)
}

pub fn is_stored(value: &str) -> bool {
    IMAGE_DIRECTORY
        .as_deref()
        .is_some_and(|directory| is_stored_in(directory, value))
}

fn is_stored_in(directory: &Path, value: &str) -> bool {
    let prefix = file_url(directory) + "/";
    let Some(name) = value.strip_prefix(&prefix) else {
        return false;
    };
    let Some((digest, extension)) = name.split_once('.') else {
        return false;
    };
    digest.len() == 64
        && digest
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        && EXTENSIONS.iter().any(|(_, known)| *known == extension)
        && directory.join(name).is_file()
}

pub fn clear() {
    if let Some(directory) = IMAGE_DIRECTORY.as_deref() {
        clear_in(directory);
    }
}

fn clear_in(directory: &Path) {
    for directory in [directory.join(ORIGINALS), directory.to_owned()] {
        if let Ok(entries) = std::fs::read_dir(directory) {
            for entry in entries.flatten() {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch_images(name: &str) -> PathBuf {
        let root = std::env::temp_dir()
            .canonicalize()
            .unwrap()
            .join(format!("omamail-image-files-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir(&root).unwrap();
        root.join("images")
    }

    #[test]
    fn fetched_image_is_written_once_as_a_private_file_named_by_its_digest() {
        let directory = scratch_images("store");
        let png = [0x89u8, b'P', b'N', b'G', 1, 2, 3];
        let data_uri = format!("data:image/png;base64,{}", STANDARD.encode(png));
        let url = store_in(&directory, &data_uri).unwrap();
        let expected_name = format!(
            "{}.png",
            Sha256::digest(png)
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>()
        );
        let path = directory.join(&expected_name);
        assert_eq!(url, format!("file://{}", path.display()));
        assert_eq!(std::fs::read(&path).unwrap(), png);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
                0o600
            );
            assert_eq!(
                std::fs::metadata(&directory).unwrap().permissions().mode() & 0o777,
                0o700
            );
        }
        assert_eq!(store_in(&directory, &data_uri).unwrap(), url);
        assert_eq!(std::fs::read_dir(&directory).unwrap().count(), 1);
        assert!(is_stored_in(&directory, &url));
        std::fs::remove_dir_all(directory.parent().unwrap()).unwrap();
    }

    #[test]
    fn the_original_is_kept_beside_the_shown_image_under_its_name() {
        let directory = scratch_images("original");
        let url = store_in(&directory, "data:image/gif;base64,R0lGODlh").unwrap();
        keep_original_in(&directory, &url, b"GIF89a full size").unwrap();
        let name = url.rsplit('/').next().unwrap();
        assert_eq!(
            std::fs::read(directory.join(ORIGINALS).join(name)).unwrap(),
            b"GIF89a full size"
        );
        assert_eq!(std::fs::read(directory.join(name)).unwrap(), b"GIF89a");
        assert_eq!(
            keep_original_in(&directory, "file:///etc/passwd", b"x"),
            Err("public_image_store_unavailable")
        );
        clear_in(&directory);
        assert!(!directory.join(name).exists());
        assert!(!directory.join(ORIGINALS).join(name).exists());
        std::fs::remove_dir_all(directory.parent().unwrap()).unwrap();
    }

    #[test]
    fn only_raster_data_uris_are_stored_and_only_stored_files_are_accepted() {
        let directory = scratch_images("refuse");
        for refused in [
            "data:image/svg+xml;base64,PHN2Zz4=",
            "data:text/html;base64,PGI+",
            "data:image/png,plain",
            "data:image/png;base64,***",
            "https://example.org/a.png",
        ] {
            assert_eq!(
                store_in(&directory, refused),
                Err("public_image_refused"),
                "{refused}"
            );
        }
        let url = store_in(&directory, "data:image/gif;base64,R0lGODlh").unwrap();
        let outside = std::env::temp_dir().join("x.gif");
        let missing = format!("file://{}/{}.png", directory.display(), "0".repeat(64));
        for foreign in [
            format!("file://{}", outside.display()),
            missing,
            url.replace(".gif", ".svg"),
            format!("{url}/../../etc/passwd"),
        ] {
            assert!(!is_stored_in(&directory, &foreign), "{foreign}");
        }
        assert!(is_stored_in(&directory, &url));
        std::fs::remove_dir_all(directory.parent().unwrap()).unwrap();
    }
}
