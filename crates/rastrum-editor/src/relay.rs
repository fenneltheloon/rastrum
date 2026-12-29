//! Sending a report to the relay, which files it on GitHub. The relay is
//! `services/bug-reports`.

use std::sync::Arc;
use std::time::Duration;

/// Where the relay runs, or `None` if this editor knows of none.
pub fn address() -> Option<String> {
    let set = std::env::var("RASTRUM_REPORT_URL").ok();
    let url = set.as_deref().unwrap_or(include_str!("../../../services/bug-reports/url.txt")).trim().trim_end_matches('/');
    (!url.is_empty()).then(|| url.to_string())
}

/// A file of a report, under the name its text links to.
#[derive(Clone)]
pub struct File {
    pub name: String,
    pub data: Arc<Vec<u8>>,
}

/// What is sent.
#[derive(Clone)]
pub struct Parcel {
    /// The same for a report that is sent again, so that it is filed once.
    pub id: String,
    pub title: String,
    pub body: String,
    pub files: Vec<File>,
}

/// File a report. Returns the address of the issue.
pub fn send(to: &str, parcel: &Parcel) -> Result<String, String> {
    #[derive(Default, serde::Deserialize)]
    #[serde(default)]
    struct Answer {
        url: String,
        error: String,
    }
    let tls = ureq::tls::TlsConfig::builder().unversioned_rustls_crypto_provider(Arc::new(rustls::crypto::ring::default_provider())).build();
    let agent = ureq::Agent::config_builder().tls_config(tls).http_status_as_error(false).timeout_global(Some(Duration::from_secs(90))).build().new_agent();
    // Not in what is sent, or it would end a field early.
    let boundary = format!("rastrum-{}", parcel.id);
    let unreachable = |e: ureq::Error| format!("The report was not sent: {e}. Is this computer online?");
    let mut response = agent.post(format!("{to}/reports")).header("Content-Type", format!("multipart/form-data; boundary={boundary}")).send(&form(parcel, &boundary)[..]).map_err(unreachable)?;
    let answer = response.body_mut().read_to_string().ok().and_then(|t| serde_json::from_str::<Answer>(&t).ok()).unwrap_or_default();
    match answer {
        Answer { url, .. } if response.status().is_success() && url.starts_with("https://") => Ok(url),
        Answer { error, .. } if !error.is_empty() => Err(format!("The report was not sent. {error}")),
        _ => Err(format!("The report was not sent: the report service answered {}.", response.status())),
    }
}

fn form(parcel: &Parcel, boundary: &str) -> Vec<u8> {
    let mut out = vec![];
    for (name, value) in [("id", &parcel.id), ("title", &parcel.title), ("body", &parcel.body)] {
        out.extend(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n").into_bytes());
    }
    for f in &parcel.files {
        let name = &f.name;
        out.extend(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"; filename=\"{name}\"\r\nContent-Type: application/octet-stream\r\n\r\n").into_bytes());
        out.extend_from_slice(&f.data);
        out.extend_from_slice(b"\r\n");
    }
    out.extend(format!("--{boundary}--\r\n").into_bytes());
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};

    /// A relay that answers once.
    fn once(answer: &'static str) -> (String, std::thread::JoinHandle<Vec<u8>>) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let got = std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let (mut all, mut some) = (vec![], [0; 4096]);
            while !all.ends_with(b"--\r\n") {
                let n = s.read(&mut some).unwrap();
                all.extend_from_slice(&some[..n]);
            }
            s.write_all(answer.as_bytes()).unwrap();
            all
        });
        (url, got)
    }

    fn parcel() -> Parcel {
        Parcel { id: "0123456789abcdef".into(), title: "T".into(), body: "B".into(), files: vec![File { name: "preview-1.png".into(), data: Arc::new(vec![0, 255, 13, 10]) }] }
    }

    #[test]
    fn sends_the_files_and_reads_the_answer() {
        let (url, got) = once("HTTP/1.1 201 Created\r\nContent-Length: 31\r\n\r\n{\"url\":\"https://example.org/1\"}");
        assert_eq!(send(&url, &parcel()).as_deref(), Ok("https://example.org/1"));
        let got = got.join().unwrap();
        let has = |what: &[u8]| got.windows(what.len()).any(|w| w == what);
        assert!(has(b"POST /reports HTTP/1.1") && has(b"name=\"body\"\r\n\r\nB\r\n") && has(b"\r\n\r\n\0\xff\r\n\r\n--rastrum-0123456789abcdef--"));
        assert!(String::from_utf8_lossy(&got).to_lowercase().contains("content-length: "), "the relay refuses a report without its length");
    }

    #[test]
    fn says_why_it_was_not_sent() {
        let (url, got) = once("HTTP/1.1 429 Too Many Requests\r\nContent-Length: 21\r\n\r\n{\"error\":\"Tomorrow.\"}");
        assert_eq!(send(&url, &parcel()), Err("The report was not sent. Tomorrow.".into()));
        got.join().unwrap();
        assert!(send("http://127.0.0.1:1", &parcel()).unwrap_err().contains("online"));
    }
}
