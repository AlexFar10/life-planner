//! An edit buffer for a text field that survives the data being re-read underneath it.

/// `text` is what the field shows; `loaded` is the stored value it was last filled from.
/// When the stored value changes (another program wrote), a field the user has not touched follows it;
/// one the user is editing keeps what they typed.
#[derive(Debug, Default, Clone)]
pub struct Buf {
    pub text: String,
    loaded: String,
}

impl Buf {
    /// `force` replaces the text whatever it holds (a different record was selected).
    pub fn sync(&mut self, stored: &str, force: bool) {
        if force || self.text == self.loaded {
            self.text = stored.to_string();
        }
        self.loaded = stored.to_string();
    }

    /// Drops what was typed and shows the stored value.
    pub fn reset(&mut self, stored: &str) {
        self.sync(stored, true);
    }

    /// True when the user changed the text and it is not saved yet.
    pub fn dirty(&self) -> bool {
        self.text != self.loaded
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn untouched_follows_the_data_but_typed_text_stays() {
        let mut b = Buf::default();
        b.sync("a", false);
        assert_eq!(b.text, "a");
        b.sync("b", false);
        assert_eq!(b.text, "b", "an untouched field follows the stored value");
        b.text.push_str("xyz");
        assert!(b.dirty());
        b.sync("c", false);
        assert_eq!(b.text, "bxyz", "unsaved typing is kept");
        b.sync("d", true);
        assert_eq!(b.text, "d");
        assert!(!b.dirty());
    }
}
