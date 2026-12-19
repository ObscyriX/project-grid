use aic_pi::{Record, RecordReader};
use serde_json::json;

#[test]
fn two_records_in_one_chunk() {
    let mut reader = RecordReader::new();
    let out = reader.push(b"{\"a\":1}\n{\"b\":2}\n");
    assert_eq!(
        out,
        vec![Record::Json(json!({"a": 1})), Record::Json(json!({"b": 2}))]
    );
}

#[test]
fn record_split_across_chunks_is_joined() {
    let mut reader = RecordReader::new();
    assert!(reader.push(b"{\"a\":").is_empty());
    assert_eq!(reader.push(b"1}\n"), vec![Record::Json(json!({"a": 1}))]);
}

#[test]
fn record_without_a_newline_is_held_back() {
    let mut reader = RecordReader::new();
    assert!(reader.push(b"{\"a\":1}").is_empty());
    assert_eq!(reader.push(b"\n"), vec![Record::Json(json!({"a": 1}))]);
}

#[test]
fn carriage_return_before_the_newline_is_dropped() {
    let mut reader = RecordReader::new();
    assert_eq!(
        reader.push(b"{\"a\":1}\r\n"),
        vec![Record::Json(json!({"a": 1}))]
    );
}

#[test]
fn unicode_line_separators_inside_a_string_do_not_split() {
    let mut reader = RecordReader::new();
    let line = "{\"t\":\"x\u{2028}y\u{2029}z\"}\n";
    assert_eq!(
        reader.push(line.as_bytes()),
        vec![Record::Json(json!({"t": "x\u{2028}y\u{2029}z"}))]
    );
}

#[test]
fn multibyte_character_split_across_chunks_survives() {
    let bytes = "{\"t\":\"\u{e9}\"}\n".as_bytes();
    let mut reader = RecordReader::new();
    assert!(reader.push(&bytes[..7]).is_empty());
    assert_eq!(
        reader.push(&bytes[7..]),
        vec![Record::Json(json!({"t": "\u{e9}"}))]
    );
}

#[test]
fn bad_record_is_reported_and_reading_continues() {
    let mut reader = RecordReader::new();
    let out = reader.push(b"{\"a\":1}\nnot json\n{\"b\":2}\n");
    assert_eq!(
        out,
        vec![
            Record::Json(json!({"a": 1})),
            Record::Bad("not json".to_string()),
            Record::Json(json!({"b": 2})),
        ]
    );
}

#[test]
fn one_byte_at_a_time_gives_the_same_records() {
    let mut reader = RecordReader::new();
    let mut out = Vec::new();
    for byte in b"{\"a\":1}\r\n{\"b\":[1,2]}\n" {
        out.extend(reader.push(&[*byte]));
    }
    assert_eq!(
        out,
        vec![
            Record::Json(json!({"a": 1})),
            Record::Json(json!({"b": [1, 2]})),
        ]
    );
}
