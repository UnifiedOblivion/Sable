//! A single JSON request on a loopback connection, shared by Ask and connector tests.
use serde_json::Value;
use std::{
    io::{BufRead, BufReader, Read, Write},
    time::Duration,
};

pub(crate) fn serve(
    mut stream: std::net::TcpStream,
    handler: impl FnOnce(&str, Value) -> (String, String),
) {
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let mut reader = BufReader::new(&stream);
    let mut headers = String::new();
    loop {
        let mut line = String::new();
        assert_ne!(reader.read_line(&mut line).unwrap(), 0);
        if line == "\r\n" {
            break;
        }
        headers.push_str(&line.to_ascii_lowercase());
    }
    let length: usize = headers
        .lines()
        .find_map(|l| l.strip_prefix("content-length: "))
        .unwrap()
        .parse()
        .unwrap();
    assert!(length <= 1024 * 1024);
    let mut bytes = vec![0; length];
    reader.read_exact(&mut bytes).unwrap();
    let (extra, body) = handler(&headers, serde_json::from_slice(&bytes).unwrap());
    write!(
        stream,
        "HTTP/1.1 200 OK\r\n{extra}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
    .unwrap();
}
