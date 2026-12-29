use super::*;

#[test]
fn a_form_with_a_file() {
    let body = b"preamble\r\n--XX\r\nContent-Disposition: form-data; name=\"name\"\r\n\r\nGare\r\n--XX\r\nContent-Disposition: form-data; name=\"photo\"; filename=\"../a b.png\"\r\nContent-Type: image/png\r\n\r\n\x89PNG\r\n--XX--\r\n";
    let value = multipart("multipart/form-data; boundary=XX", body).unwrap();
    assert_eq!(value["name"], "Gare");
    let (upload, uploads) = reading(true, || {
        serde_json::from_value::<Upload>(value["photo"].clone()).unwrap()
    });
    assert_eq!(upload.name, "a_b.png");
    assert_eq!(upload.content_type.as_deref(), Some("image/png"));
    assert_eq!(upload.bytes.as_slice(), b"\x89PNG");
    assert_eq!(uploads.len(), 1);
    assert!(upload.key().ends_with("/a_b.png"));
    assert_eq!(upload.key().split('/').next().unwrap().len(), 2);
    assert!(multipart("multipart/form-data", body).is_err());
}
