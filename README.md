# xmip-core-transport-msmq

MSMQ (Microsoft Message Queuing) transport: the queue every Windows shop of the BizTalk era already runs. Between machines MSMQ speaks SRMP (SOAP Reliable Messaging Protocol, MS-MQSRM): the message as a SOAP (Simple Object Access Protocol) envelope, who it is for, what it is and when it was sent, with the body attached after it in a `multipart/related` POST to `http://<host>/msmq/<queue>`. One message is one Stream, the attachment as it arrived. A Receive Location is the queue's HTTP (Hypertext Transfer Protocol) end: it takes a POST, reads the envelope (`envelope.rs`) and the attachment it names (`mime.rs`), and hands the attachment on. A Send Location composes the same envelope around a Stream and POSTs it over the http technology. MSMQ's binary protocol on port 1801 (MS-MQQB) is a machine's own and is not spoken. The origin URI (Uniform Resource Identifier) is the queue with the message id as its fragment, `msmq://receiver/orders#uuid:7@sender`. A technology of [xmip-core-transport](https://github.com/xmip-io/xmip-core-transport).

## Targets

A send target is `msmq://<host>/<queue>`, the queue's HTTP URL (Uniform
Resource Locator) `http://<host>/msmq/<queue>`, or MSMQ's format name
`DIRECT=HTTP://<host>/msmq/<queue>` (`queue.rs`), read by `net::Target` under
the schemes this technology declares, MSMQ's own `DIRECT=` taken off first.
Each has a guarded form, `msmqs://`, `https://` or `DIRECT=HTTPS://`, sent
over HTTPS (see Security).

## Sending

Requests go on connections kept between them (`http::endpoint::Connections`,
offering HTTP/1.1), which the transport holds and hands to every client it
makes, so a call costs one exchange.

A send writes its Stream as it is read (`Sending::Streamed`). SRMP signs and
encrypts nothing here, so the POST is composed around the Stream
(`composed::Composed`, `MsmqTransport::compose`): the envelope's part and the
attachment's headers before it, its `Content-Length` the Message's length,
the closing delimiter after it, through `codec::mime::leading` and `closing`,
the one multipart writer. The attachment is written between them a piece at a
time (`http::endpoint::Connections::exchange_from`), never gathered (open
problem 38; ADR-0018, amendment 2026-12-02). MSMQ's own ceiling, four
mebibytes, refuses a larger Stream before a request is formed.
`tests/bounded.rs` posts a Message at the ceiling to a far end that digests it
as it comes, the process holding under a mebibyte meanwhile.

## Receiving

A Receive Location binds its listener as it is opened
(`Configured::listening`) and keeps the connections senders keep open on it
(`http::inbound::Inbound`): each receive takes the next request from whichever
sends first. It binds through `http::server::listen` at the queue address's
authority. What is not an SRMP message is answered `400` at once, its caller
turned away, and the receive goes on for the others (ADR-0018, amendment
2026-11-13). A queue is not an artifact anyone claims: MSMQ delivers a message
once, and the answer is the receipt.

## Acknowledgement

A sender is answered after the runtime's whole receive cycle, not as its
message is read: it waits on its connection (`http::inbound::Reply`) for `200`
when the cycle accepted the message, as an MSMQ queue's HTTP end answers;
`401`, `403` or `422` when it refused it (`http::server::refused`), a client
error the sender does not send again; or `503` when Xmip could not complete
the cycle, so the sender keeps the message and sends it again. The answer is
the one the request always had, written later: no added round trip.

A node that dies after its Ledger has the message and before it answers is
sent it again, so a receive is at least once. The message id is its sender's,
and one that starts again may count from one again, so it is no record of what
was received (`Arrived::with_record`). Until 2026-12-25 it was, and a second
message under an id already seen was answered `200` and lost.

## The deduplication key

A keyed send (the key `Transport::send_from` is handed, `Outgoing::key`) carries the Journey's identifier in the SRMP envelope's message id, `uuid:<key>@<host>` (`MsmqTransport::compose`), the same on every attempt on one Journey and from every node, `host` being the Location's configured name. A receiving queue manager and its consumer tell a message sent again from one held by that id. An unkeyed `send` is numbered by its sender, `uuid:<n>@<host>`.

## Security

- **The wire.** On send, Xmip's TLS (Transport Layer Security,
  `xmip-core-library-tls`, ADR-0033) for
  a guarded target, through the http technology's endpoint as as2, as4 and
  webdav have it. TLS is the crate's `tls` feature, which the root's
  `transport-msmq` turns on; a build without it refuses an HTTPS queue rather
  than write the message in the clear. On receive, clear: `msmqs://` is
  refused as the listener binds, since no receive riding on HTTP terminates
  TLS yet (ADR-0033, amendment 2026-11-13).
- **What it presents.** Nothing: no frame is declared, so an MSMQ Location
  naming a secret is refused as its node starts.
- **Not spoken yet.** TLS on receive (open problems 68 and 278); an XML
  (Extensible Markup Language) signature on the SRMP envelope.

## The declaration

`src/declaration.rs` declares the settings and the schemes `msmq` and `msmqs`, which `Configured` reads in `src/configured.rs`; the crate builds with its `declaration` feature alone, as the capability's guide says: [The declaration](https://github.com/xmip-io/xmip-core-transport/blob/main/doc/adding-a-transport.md#the-declaration). The `tls` feature is code, and turns the default on with it.

| setting | side | default | what it sets |
| --- | --- | --- | --- |
| `host` | send | required | the machine named in each message identifier |
| `timeout` | both | optional | the wait on a peer stopped mid-message |

## Verification

The included workflow is manual-only and calls the versioned shared workflow at
`xmip-io/.github@v1`.
