//! An attachment's bytes in JSON (`#[serde(with = "crate::bytes")]`): a
//! base64 string, as a queued mail stores them in `zeste_job_run` (an
//! array of numbers took four to five bytes of JSON per byte). Read back,
//! a string, or the array a run queued by an older zeste holds.

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde::{Deserialize, Deserializer, Serializer};

/// The bytes as base64.
pub(crate) fn serialize<S: Serializer>(bytes: &[u8], serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(&STANDARD.encode(bytes))
}

/// Base64, or an array of numbers.
pub(crate) fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<u8>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Stored {
        Base64(String),
        Numbers(Vec<u8>),
    }
    match Stored::deserialize(deserializer)? {
        Stored::Base64(text) => STANDARD.decode(text).map_err(serde::de::Error::custom),
        Stored::Numbers(bytes) => Ok(bytes),
    }
}

#[cfg(test)]
mod tests {
    use crate::Attachment;
    use serde_json::json;

    #[test]
    fn base64_written_both_read() {
        let file = Attachment {
            name: "a.bin".to_owned(),
            content_type: "application/octet-stream".to_owned(),
            bytes: vec![0, 255, 7],
        };
        let written = serde_json::to_value(&file).unwrap();
        assert_eq!(written["bytes"], json!("AP8H"));
        let read: Attachment = serde_json::from_value(written).unwrap();
        assert_eq!(read.bytes, [0, 255, 7]);
        let old = json!({ "name": "a", "content_type": "text/plain", "bytes": [104, 105] });
        let read: Attachment = serde_json::from_value(old).unwrap();
        assert_eq!(read.bytes, b"hi");
    }
}
