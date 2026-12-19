/// A fence closes with the same marker, at least as long as the opener.
/// Keep the language so a console transcript can distinguish output.
#[derive(Default)]
pub struct Fences {
    open: Option<(char, usize, String)>,
}

pub enum Line<'a> {
    Boundary,
    Code(&'a str),
    Prose,
}

impl Fences {
    pub fn read(&mut self, line: &str) -> Line<'_> {
        let line = line.trim();
        if let Some((marker, width, _)) = &self.open {
            if line.len() >= *width && line.trim_matches(*marker).is_empty() {
                self.open = None;
                return Line::Boundary;
            }
        } else if let Some(marker @ ('~' | '`')) = line.chars().next() {
            let info = line.trim_start_matches(marker);
            let width = line.len() - info.len();
            if width >= 3 && (marker != '`' || !info.contains('`')) {
                let language = info.split_whitespace().next().unwrap_or_default();
                self.open = Some((marker, width, language.to_ascii_lowercase()));
                return Line::Boundary;
            }
        }
        match &self.open {
            Some((_, _, language)) => Line::Code(language),
            None => Line::Prose,
        }
    }
}
