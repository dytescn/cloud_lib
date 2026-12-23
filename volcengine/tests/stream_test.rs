// tests/stream_test.rs —— SSE 解析器测试
use volcengine::utils::stream::SseReader;

fn reader(input: &str) -> SseReader {
    SseReader::new(std::io::Cursor::new(input.as_bytes().to_vec()))
}

#[test]
fn strips_utf8_bom_on_first_event() {
    let mut r = reader("\u{feff}data: {\"a\":1}\n\ndata: {\"a\":2}\n\n");
    let first = r.next_event().unwrap().unwrap();
    assert_eq!(first.event, "");
    assert_eq!(first.data, "{\"a\":1}");
    let second = r.next_event().unwrap().unwrap();
    assert_eq!(second.data, "{\"a\":2}");
    assert!(r.next_event().unwrap().is_none());
}

#[test]
fn joins_multiline_data_and_skips_comments() {
    let mut r = reader(": ping\nevent: message\ndata: line1\ndata: line2\r\n\r\n");
    let ev = r.next_event().unwrap().unwrap();
    assert_eq!(ev.event, "message");
    assert_eq!(ev.data, "line1\nline2");
    assert!(r.next_event().unwrap().is_none());
}

#[test]
fn eof_flushes_pending_event() {
    let mut r = reader("data: tail");
    let ev = r.next_event().unwrap().unwrap();
    assert_eq!(ev.data, "tail");
    assert!(r.next_event().unwrap().is_none());
}
