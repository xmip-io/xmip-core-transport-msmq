//! A message composed around its Stream: the SRMP envelope and the
//! attachment's head written before the Stream, the closing delimiter
//! after it, and the Stream written between them as it is read, its length
//! — the attachment's `Content-Length`, and with the rest the POST's —
//! known before its first byte, never gathered (open problem 38,
//! 2026-12-02). SRMP signs and encrypts nothing here, so nothing needs the
//! Stream whole. Until then a Send Location gathered its Message and
//! composed the POST around the bytes in memory.

use std::io::Write;
use std::sync::atomic::Ordering;

use http::endpoint::Body;
use net::http::Request;
use net::{Endpoint, ceiling};
use transport::Outgoing;
use transport::error::{Result, classify};

use crate::envelope::{self, Envelope};
use crate::{MsmqTransport, mime, now};

/// A POST composed around a Stream of a known length: its head, and what
/// its multipart body carries before the Stream and after it, under a
/// boundary drawn for it alone (`codec::mime::boundary`), so no Stream holds
/// it and ends its own part.
#[derive(Debug)]
pub struct Composed {
    /// The POST's head: its target, `Host`, `Content-Type` and SOAP action.
    pub request: Request,
    /// The envelope's part whole, and the attachment's delimiter and
    /// headers.
    pub(crate) before: Vec<u8>,
    /// The closing delimiter.
    pub(crate) after: Vec<u8>,
}

impl Composed {
    /// The POST's body around `outgoing`: what goes before it, the Stream
    /// as it is read, what goes after it.
    #[must_use]
    pub fn body<'c>(&'c self, outgoing: &'c Outgoing<'_>) -> impl Body {
        Around {
            composed: self,
            outgoing,
        }
    }
}

/// A composed message's body around its Stream.
struct Around<'c, 'o> {
    composed: &'c Composed,
    outgoing: &'c Outgoing<'o>,
}

impl Body for Around<'_, '_> {
    fn length(&self) -> u64 {
        // Two parts held in memory and a Stream under the ceiling `compose`
        // holds it to: far from u64, so the sum is exact and never
        // saturates.
        let around = self
            .composed
            .before
            .len()
            .saturating_add(self.composed.after.len());
        (around as u64).saturating_add(self.outgoing.length())
    }

    fn write_to(&self, sink: &mut dyn Write) -> Result<()> {
        let written = |failed: std::io::Error| classify("writing the message", &failed);
        sink.write_all(&self.composed.before).map_err(written)?;
        self.outgoing.write_to(sink)?;
        sink.write_all(&self.composed.after).map_err(written)
    }
}

impl MsmqTransport {
    /// The POST that carries a Stream of `length` bytes to the queue at
    /// `url`, its message id `uuid:<key>@<host>` where there is a key, the
    /// same on every attempt, and `uuid:<n>@<host>` by this transport's
    /// count where there is none.
    ///
    /// # Errors
    /// Where the Stream is over the [`crate::ceiling`].
    pub fn compose(&self, url: &str, length: usize, key: Option<&str>) -> Result<Composed> {
        ceiling::within(length, crate::ceiling(), "one MSMQ message carries")?;
        let n = self.next.fetch_add(1, Ordering::Relaxed);
        let id = match key {
            Some(key) => format!("uuid:{key}@{}", self.host),
            None => format!("uuid:{n}@{}", self.host),
        };
        let body_id = format!("body{n}@{}", self.host);
        let envelope = Envelope::new(&id, url, &body_id, now());
        let parts = [
            mime::part(
                codec::mime::TEXT_XML,
                &format!("envelope{n}@{}", self.host),
                envelope::compose(&envelope).into_bytes(),
            ),
            mime::attached(codec::mime::OCTET_STREAM, &body_id, length),
        ];
        let endpoint = Endpoint::parse(url)?;
        let boundary = codec::mime::boundary();
        let request = Request::new("POST", endpoint.path())
            .header(codec::header::HOST, &endpoint.authority())
            .header(codec::header::CONTENT_TYPE, &mime::content_type(&boundary))
            .header(codec::header::SOAP_ACTION, "\"MSMQMessage\"")
            .header("Proxy-Accept", "NonInteractiveClient");
        Ok(Composed {
            request,
            before: codec::mime::leading(&boundary, &parts),
            after: codec::mime::closing(&boundary),
        })
    }
}
