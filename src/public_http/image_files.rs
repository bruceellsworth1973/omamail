use base64::{Engine, engine::general_purpose::STANDARD};
use sha2::{Digest, Sha256};
use std::{
    io::Write,
    path::{Path, PathBuf},
    sync::LazyLock,
};

static IMAGE_DIRECTORY: LazyLock<Option<PathBuf>> = LazyLock::new(|| {
    crate::platform::dirs::AppDirs::discover()
        .ok()
        .map(|dirs| dirs.runtime.join(crate::platform::dirs::APP_DIRECTORY).join("images"))
});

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

fn image_directory() -> Result<&'static Path, &'static str> {
    let directory = IMAGE_DIRECTORY.as_deref().ok_or("public_image_store_unavailable")?;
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
    Ok(directory)
}

pub fn store(data_uri: &str) -> Result<String, &'static str> {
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
    let bytes = STANDARD.decode(payload).map_err(|_| "public_image_refused")?;
    let digest = Sha256::digest(&bytes);
    let name = format!(
        "{}.{extension}",
        digest.iter().map(|b| format!("{b:02x}")).collect::<String>()
    );
    let directory = image_directory()?;
    let path = directory.join(&name);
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
        file.write_all(&bytes)
            .map_err(|_| "public_image_store_unavailable")?;
        std::fs::rename(&staging, &path).map_err(|_| {
            let _ = std::fs::remove_file(&staging);
            "public_image_store_unavailable"
        })?;
    }
    Ok(file_url(&path))
}

pub fn is_stored(value: &str) -> bool {
    let Some(directory) = IMAGE_DIRECTORY.as_deref() else {
        return false;
    };
    let prefix = file_url(directory) + "/";
    let Some(name) = value.strip_prefix(&prefix) else {
        return false;
    };
    let Some((digest, extension)) = name.split_once('.') else {
        return false;
    };
    digest.len() == 64
        && digest.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        && EXTENSIONS.iter().any(|(_, known)| *known == extension)
        && directory.join(name).is_file()
}

pub fn clear() {
    if let Some(directory) = IMAGE_DIRECTORY.as_deref()
        && let Ok(entries) = std::fs::read_dir(directory)
    {
        for entry in entries.flatten() {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}
