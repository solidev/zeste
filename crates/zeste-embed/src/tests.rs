use super::*;

#[test]
fn the_url_names_the_embedder() {
    let fake = |url: &str| {
        embedder::from_url(url, None).map(|(e, b)| (e.model().to_owned(), e.dimensions(), b))
    };
    assert_eq!(
        fake("fake:?dimensions=8&batch=4"),
        Ok(("fake".into(), 8, Some(4)))
    );
    assert!(
        fake("fake:")
            .unwrap_err()
            .contains("dimensions=n is required")
    );
    assert!(
        fake("smtp://x?dimensions=3")
            .unwrap_err()
            .contains("expected openai://")
    );
    assert!(
        fake("openai://h/v1?dimensions=3")
            .unwrap_err()
            .contains("model=name")
    );
    assert!(
        fake("fake:?dimensions=3&size=2")
            .unwrap_err()
            .contains("expected model")
    );
}

#[tokio::test]
async fn texts_sharing_words_are_close() {
    let embeddings = Embeddings::new(Fake::new(64)).batch(2);
    let texts = ["train de nuit", "le train de nuit", "pomme golden"].map(String::from);
    let vectors = embeddings.embed(&texts).await.unwrap();
    assert_eq!(vectors.len(), 3);
    let cos = |a: &Vector, b: &Vector| -> f32 { a.0.iter().zip(&b.0).map(|(x, y)| x * y).sum() };
    assert!(cos(&vectors[0], &vectors[1]) > 0.8);
    assert!(cos(&vectors[0], &vectors[2]) < 0.3);
}
