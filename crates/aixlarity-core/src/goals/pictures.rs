//! Pictures that the user shows to agents: a screenshot of what is wrong, a sketch of
//! what it should look like.
//!
//! Every vendor's agent can look at a picture by reading the file, and no two of them
//! take one along with a message the same way. So a picture is a file next to the
//! goal, outside of the project, and the user's words say where it is. That way it
//! also reaches agents that start an hour later: whoever writes a ticket passes the
//! line on.

use std::fs;
use std::io::{self, Write};
use std::path::Path;

use base64::Engine as _;
use serde::{Deserialize, Deserializer};

use super::repo::failed;

/// Begins the line about a picture. The page shows it as the name alone.
pub const MARK: &str = "[Picture, look at it by reading the file: ";
const LARGEST: usize = 8 * 1024 * 1024;
const MOST: usize = 8;

#[derive(Clone, Debug, Deserialize)]
pub struct Picture {
    pub name: String,
    #[serde(deserialize_with = "from_base64")]
    pub data: Vec<u8>,
}

fn from_base64<'de, D: Deserializer<'de>>(from: D) -> Result<Vec<u8>, D::Error> {
    let text = String::deserialize(from)?;
    let bytes = base64::engine::general_purpose::STANDARD.decode(text);
    bytes.map_err(serde::de::Error::custom)
}

impl Picture {
    pub fn read(path: &Path) -> io::Result<Self> {
        let problem = |error| failed(format!("{}: {error}", path.display()));
        Ok(Self {
            name: path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            data: fs::read(path).map_err(problem)?,
        })
    }

    /// Decided by what is in it. A name is only a claim, and an agent that is told to
    /// look at a picture and finds something else has lost its way at the first step.
    fn kind(&self) -> io::Result<&'static str> {
        match self.data.as_slice() {
            [0x89, b'P', b'N', b'G', ..] => Ok("png"),
            [0xff, 0xd8, 0xff, ..] => Ok("jpg"),
            [b'G', b'I', b'F', b'8', ..] => Ok("gif"),
            [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Ok("webp"),
            _ => Err(failed(format!(
                "'{}' is not a picture that agents can look at. PNG, JPEG, GIF and WebP work.",
                self.name
            ))),
        }
    }
}

/// Keep the pictures in `folder` and tell about them at the end of `text`.
pub fn attach(folder: &Path, text: &str, pictures: &[Picture]) -> io::Result<String> {
    if pictures.len() > MOST {
        return Err(failed(format!("at most {MOST} pictures at once")));
    }
    // All of them are looked at before the first one is kept.
    let mut kinds = Vec::new();
    for picture in pictures {
        if picture.data.len() > LARGEST {
            return Err(failed(format!(
                "'{}' is larger than {} MB",
                picture.name,
                LARGEST / 1024 / 1024
            )));
        }
        kinds.push(picture.kind()?);
    }
    let mut text = text.trim_end().to_string();
    for (picture, kind) in pictures.iter().zip(kinds) {
        fs::create_dir_all(folder)?;
        let name = file_name(&picture.name);
        let mut number = fs::read_dir(folder)?.count() + 1;
        let path = loop {
            let path = folder.join(format!("{number}-{name}.{kind}"));
            match fs::File::create_new(&path) {
                Ok(mut file) => {
                    file.write_all(&picture.data)?;
                    break path;
                }
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => number += 1,
                Err(error) => return Err(error),
            }
        };
        text += &format!("\n\n{MARK}{}]", path.display());
    }
    Ok(text)
}

/// Something that no shell and no prompt trips over.
fn file_name(name: &str) -> String {
    let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
    let mut clean = String::new();
    for c in stem.chars().take(40) {
        if c.is_ascii_alphanumeric() {
            clean.push(c);
        } else if !clean.ends_with('-') {
            clean.push('-');
        }
    }
    match clean.trim_matches('-') {
        "" => "picture".to_string(),
        clean => clean.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_are_kept_and_the_words_say_where() {
        let folder = std::env::temp_dir().join(format!("aixlarity-{}", uuid::Uuid::new_v4()));
        let picture: Picture = serde_json::from_value(serde_json::json!({
            "name": "../Bildschirmfoto 2026 $(rm).PNG", "data": "iVBORw0KGgo=",
        }))
        .unwrap();
        let twice = [picture.clone(), picture];
        let text = attach(&folder, "The button is cut off. \n", &twice).unwrap();
        let files: Vec<&str> = text
            .lines()
            .filter_map(|line| line.strip_prefix(MARK)?.strip_suffix(']'))
            .collect();
        assert!(text.starts_with("The button is cut off.\n\n["));
        assert_eq!(files.len(), 2);
        for (number, file) in files.iter().enumerate() {
            let name = format!("{}-Bildschirmfoto-2026-rm.png", number + 1);
            assert_eq!(Path::new(file), folder.join(name));
            assert!(fs::read(file).unwrap().starts_with(b"\x89PNG"));
        }

        let wrong = Picture {
            name: "notes.png".into(),
            data: b"Dear agent".to_vec(),
        };
        let error = attach(&folder, "x", &[wrong]).unwrap_err().to_string();
        assert!(error.contains("'notes.png' is not a picture"), "{error}");
        fs::remove_dir_all(folder).unwrap();
    }
}
