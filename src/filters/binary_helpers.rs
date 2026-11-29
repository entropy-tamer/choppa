fn write_hex_lines(out: &mut String, bytes: &[u8], base: usize) {
    for (index, chunk) in bytes.chunks(LINE_BYTES).enumerate() {
        let offset = base + index * LINE_BYTES;
        let mut hex = String::new();
        for byte in chunk {
            let _ = write!(hex, "{byte:02x} ");
        }
        let mut ascii = String::new();
        for byte in chunk {
            ascii.push(if byte.is_ascii_graphic() || *byte == b' ' {
                *byte as char
            } else {
                '.'
            });
        }
        let _ = writeln!(out, "{offset:08x}  {hex:<48}|{ascii}|");
    }
}

fn printable_runs(bytes: &[u8]) -> Vec<(usize, String)> {
    let mut runs = Vec::new();
    let mut start: Option<usize> = None;
    for (index, byte) in bytes.iter().enumerate() {
        if byte.is_ascii_graphic() || *byte == b' ' {
            if start.is_none() {
                start = Some(index);
            }
            continue;
        }
        if let Some(begin) = start.take() {
            push_run(&mut runs, begin, &bytes[begin..index]);
            if runs.len() == MAX_STRINGS {
                return runs;
            }
        }
    }
    if let Some(begin) = start {
        push_run(&mut runs, begin, &bytes[begin..]);
    }
    runs
}

fn push_run(runs: &mut Vec<(usize, String)>, offset: usize, bytes: &[u8]) {
    if bytes.len() < MIN_STRING_LEN {
        return;
    }
    let text = bytes
        .iter()
        .take(120)
        .map(|byte| *byte as char)
        .collect::<String>();
    runs.push((offset, text));
}
