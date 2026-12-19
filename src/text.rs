//! UTF-8 editing with UTF-16 ranges at the Windows input boundary.
use std::ops::Range;

#[derive(Default)]
pub struct Line {
    pub text: String,
    pub anchor: usize,
    pub caret: usize,
    pub mark: Option<Range<usize>>,
}

fn byte(text: &str, units: usize) -> usize {
    let mut n = 0;
    for (i, ch) in text.char_indices() {
        n += ch.len_utf16();
        if n > units {
            return i;
        }
    }
    text.len()
}

impl Line {
    pub fn selection(&self) -> Range<usize> {
        self.anchor.min(self.caret)..self.anchor.max(self.caret)
    }
    pub fn bytes(&self, r: Range<usize>) -> Range<usize> {
        byte(&self.text, r.start)..byte(&self.text, r.end.max(r.start))
    }
    pub fn utf16(&self, r: Range<usize>) -> Range<usize> {
        self.text[..r.start].encode_utf16().count()..self.text[..r.end].encode_utf16().count()
    }
    pub fn move_to(&mut self, i: usize, select: bool) {
        self.caret = self.text.floor_char_boundary(i.min(self.text.len()));
        if !select {
            self.anchor = self.caret;
        }
    }
    pub fn step(&mut self, right: bool, select: bool) {
        let r = self.selection();
        let i = if !select && !r.is_empty() {
            if right {
                r.end
            } else {
                r.start
            }
        } else if right {
            self.text
                .ceil_char_boundary((self.caret + 1).min(self.text.len()))
        } else {
            self.caret.saturating_sub(1)
        };
        self.move_to(i, select);
    }
    pub fn replace(
        &mut self,
        range: Option<Range<usize>>,
        input: &str,
        marked: bool,
        selection: Option<Range<usize>>,
    ) {
        let r = range
            .map(|r| self.bytes(r))
            .or(self.mark.take())
            .unwrap_or_else(|| self.selection());
        let input = input.replace(['\r', '\n', '\t'], " ").replace('\0', "");
        let start = r.start;
        self.text.replace_range(r, &input);
        self.move_to(start + input.len(), false);
        if marked && !input.is_empty() {
            self.mark = Some(start..self.caret);
            if let Some(s) = selection {
                self.anchor = start + byte(&input, s.start);
                self.caret = start + byte(&input, s.end);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn composition_is_relative_to_mark_and_does_not_split_surrogates() {
        let mut l = Line::default();
        l.replace(None, "A🚀B", false, None);
        assert_eq!(l.bytes(2..3), 1..5);
        l.replace(Some(1..3), "pin", true, Some(1..2));
        assert_eq!(l.selection(), 2..3);
        l.replace(None, "拼音", false, None);
        assert_eq!(l.text, "A拼音B");
        assert_eq!(l.utf16(l.selection()), 3..3);
        assert!(l.mark.is_none());
        l.step(false, true);
        l.replace(None, "", false, None);
        assert_eq!(l.text, "A拼B");
    }
    #[test]
    fn selection_replaces_and_paste_stays_on_one_line() {
        let mut l = Line::default();
        l.replace(None, "🚀", false, None);
        l.step(false, false);
        assert_eq!(l.caret, 0);
        l.step(true, true);
        l.replace(None, "a\nb\0", false, None);
        assert_eq!(l.text, "a b");
    }
}
