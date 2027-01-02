//! An S3 bucket itself, not its files: whether it is there, and its
//! making. `object_store` knows only files; it signs the request, sent
//! here with its own client.

use std::sync::Arc;
use std::time::Duration;

use futures_util::StreamExt;
use object_store::aws::AmazonS3;
use object_store::client::{HttpConnector, HttpRequest, HttpRequestBody, ReqwestConnector};
use object_store::path::Path as Key;
use object_store::signer::{Method, Signer};
use object_store::{ClientOptions, ObjectStore};

use super::place::Place;

/// The bucket of a storage.
pub(super) struct Bucket {
    pub(super) name: String,
    /// `AWS_REGION`, which a bucket outside `us-east-1` is made in.
    pub(super) region: Option<String>,
    pub(super) s3: Arc<AmazonS3>,
}

impl Bucket {
    /// Makes the bucket, when it does not answer already.
    pub(super) async fn init(&self) -> Result<Place, String> {
        if self.answers().await {
            return Ok(Place::Bucket(self.name.clone()));
        }
        self.make().await?;
        Ok(Place::BucketMade(self.name.clone()))
    }

    /// Can its files be listed? Not when it is not there.
    async fn answers(&self) -> bool {
        let first = self.s3.list(None).next().await;
        first.is_none_or(|file| file.is_ok())
    }

    /// `PUT` on the bucket's own address, signed.
    async fn make(&self) -> Result<(), String> {
        let failed = |why: String| format!("making the bucket `{}`: {why}", self.name);
        let url = self
            .s3
            .signed_url(Method::PUT, &Key::default(), Duration::from_secs(60))
            .await
            .map_err(|e| failed(e.to_string()))?;
        let mut request = HttpRequest::new(HttpRequestBody::from(self.location()));
        *request.method_mut() = Method::PUT;
        *request.uri_mut() = url
            .as_str()
            .parse()
            .map_err(|_| failed(format!("its address, {url}, is not one")))?;
        // `http` is for the endpoint to allow: `AWS_ALLOW_HTTP`, read when
        // the storage was made.
        let client = ReqwestConnector::default()
            .connect(&ClientOptions::new().with_allow_http(true))
            .map_err(|e| failed(e.to_string()))?;
        let answer = client
            .execute(request)
            .await
            .map_err(|e| failed(e.to_string()))?;
        let status = answer.status();
        if status.is_success() {
            return Ok(());
        }
        let body = answer.into_body().bytes().await.unwrap_or_default();
        let body = String::from_utf8_lossy(&body);
        Err(failed(format!(
            "the server answered {status}: {}",
            said(&body)
        )))
    }

    /// The region asked for: said in the body, but for `us-east-1`, which
    /// S3 refuses there.
    fn location(&self) -> String {
        match self.region.as_deref() {
            None | Some("" | "us-east-1") => String::new(),
            Some(region) => format!(
                "<CreateBucketConfiguration xmlns=\"http://s3.amazonaws.com/doc/2006-03-01/\">\
                 <LocationConstraint>{region}</LocationConstraint></CreateBucketConfiguration>"
            ),
        }
    }
}

/// The reason in an S3 error's XML (`<Message>…</Message>`), or the whole.
fn said(body: &str) -> &str {
    let message = body.split_once("<Message>");
    let message = message.and_then(|(_, rest)| rest.split_once("</Message>"));
    message.map_or(body.trim(), |(message, _)| message)
}
