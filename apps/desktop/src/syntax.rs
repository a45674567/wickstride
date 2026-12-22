//! Lossless token coloring for partially typed Pine. Independent of execution.
use super::*;
use egui::text::LayoutJob;

fn token(s: &str, t: Theme) -> (usize, Color32) {
    let b = s.as_bytes();
    if s.starts_with("//") {
        return (
            s.find('\n').unwrap_or(s.len()),
            if s.starts_with("//@") {
                t.violet
            } else {
                t.muted
            },
        );
    }
    if matches!(b[0], b'\'' | b'"') {
        let mut escaped = false;
        for (i, &c) in b.iter().enumerate().skip(1) {
            if c == b'\n' {
                return (i, t.up);
            }
            if !escaped && c == b[0] {
                return (i + 1, t.up);
            }
            escaped = !escaped && c == b'\\';
        }
        return (s.len(), t.up);
    }
    if b[0] == b'#' {
        return (
            1 + b[1..].iter().take_while(|c| c.is_ascii_hexdigit()).count(),
            t.amber,
        );
    }
    if b[0].is_ascii_digit() || b[0] == b'.' && b.get(1).is_some_and(u8::is_ascii_digit) {
        let mut i = b.iter().take_while(|c| c.is_ascii_digit()).count();
        if b.get(i) == Some(&b'.') {
            i += 1;
            i += b[i..].iter().take_while(|c| c.is_ascii_digit()).count();
        }
        if matches!(b.get(i), Some(b'e' | b'E')) {
            let start = i + 1 + usize::from(matches!(b.get(i + 1), Some(b'+' | b'-')));
            let digits = b[start..].iter().take_while(|c| c.is_ascii_digit()).count();
            if digits > 0 {
                i = start + digits;
            }
        }
        return (i, t.amber);
    }
    let n = s
        .find(|ch: char| !ch.is_alphanumeric() && ch != '_')
        .unwrap_or(s.len());
    if n == 0 {
        return (s.chars().next().unwrap().len_utf8(), t.text);
    }
    let color = match &s[..n] {
        "var" | "varip" | "int" | "float" | "bool" | "string" | "color" | "series" | "simple"
        | "const" | "if" | "else" | "for" | "to" | "in" | "by" | "while" | "switch" | "break"
        | "continue" | "and" | "or" | "not" | "type" | "method" | "export" | "import" | "as" => {
            t.violet
        }
        "true" | "false" | "na" => t.amber,
        "open" | "high" | "low" | "close" | "volume" | "hl2" | "hlc3" | "ohlc4" | "bar_index"
        | "time" | "time_close" => t.up,
        _ if s[n..].starts_with('.') || s[n..].trim_start().starts_with('(') => t.accent,
        _ => t.text,
    };
    (n, color)
}

fn highlight(mut text: &str, t: Theme, font: FontId) -> LayoutJob {
    let mut job = LayoutJob::default();
    while !text.is_empty() {
        let (n, color) = token(text, t);
        let (part, tail) = text.split_at(n);
        if let Some(prev) = job.sections.last_mut()
            && prev.format.color == color
        {
            job.text.push_str(part);
            prev.byte_range.end += n;
        } else {
            job.append(part, 0., TextFormat::simple(font.clone(), color));
        }
        text = tail;
    }
    job
}

pub fn layout(ui: &Ui, s: &str, width: f32, t: Theme) -> std::sync::Arc<Galley> {
    let mut job = highlight(s, t, TextStyle::Monospace.resolve(ui.style()));
    job.wrap.max_width = width;
    ui.fonts(|f| f.layout_job(job))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn highlighting_preserves_every_script_and_incomplete_input() {
        for dark in [true, false] {
            let t = Theme::new(dark, false);
            for src in pine::SCRIPTS
                .iter()
                .map(|s| s.1)
                .chain(["", "// 💡\nπ = 'a\\'//b'\n'open\nclose = .5e-"])
            {
                let job = highlight(src, t, FontId::monospace(13.));
                assert_eq!(job.text, src);
                assert_eq!(
                    job.sections
                        .iter()
                        .map(|sec| &src[sec.byte_range.clone()])
                        .collect::<String>(),
                    src
                );
            }
            assert_eq!(token(".25e-2+1", t), (6, t.amber));
            assert_eq!(token("'x//y' //", t), (6, t.up));
            assert_eq!(token("// hi\nx", t), (5, t.muted));
            assert_eq!(token("sma (", t), (3, t.accent));
        }
    }
}
