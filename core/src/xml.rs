/// Writes elements of the namespace `sf`. Every value is escaped, every element is closed.
#[derive(Default)]
pub(crate) struct Xml(String);

impl Xml {
    pub(crate) fn leaf(&mut self, name: &str, value: &str) {
        self.open(name);
        for c in value.chars() {
            match c {
                '&' => self.0.push_str("&amp;"),
                '<' => self.0.push_str("&lt;"),
                '>' => self.0.push_str("&gt;"),
                c => self.0.push(c),
            }
        }
        self.close(name);
    }

    pub(crate) fn node(&mut self, name: &str, body: impl FnOnce(&mut Self)) {
        self.open(name);
        body(self);
        self.close(name);
    }

    fn open(&mut self, name: &str) {
        self.0.push_str("<sf:");
        self.0.push_str(name);
        self.0.push('>');
    }

    fn close(&mut self, name: &str) {
        self.0.push_str("</sf:");
        self.0.push_str(name);
        self.0.push('>');
    }

    pub(crate) fn finish(self) -> String {
        self.0
    }
}
