/// A range between two integers.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Interval {
    start: i32,
    range: i32,
}

impl Interval {
    pub fn single(value: i32) -> Self {
        Self { start: value, range: 1 }
    }

    pub fn new(begin_inclusive: i32, end_exclusive: i32) -> Self {
        Self { start: begin_inclusive, range: end_exclusive.wrapping_sub(begin_inclusive) }
    }

    pub fn begin(self) -> i32 {
        self.start
    }

    pub fn end(self) -> i32 {
        self.start.wrapping_add(self.range)
    }

    /// Moves the end as well, as the C# setter does: it keeps the range's length.
    fn move_begin(&mut self, begin: i32) {
        self.start = begin;
    }

    fn set_end(&mut self, end: i32) {
        self.range = end.wrapping_sub(self.start);
    }

    pub fn count(self) -> i32 {
        self.range
    }

    pub fn contains(self, value: i32) -> bool {
        value >= self.begin() && value < self.end()
    }

    /// Extends the interval to contain the value.
    pub fn add_to_range(&mut self, value: i32) {
        if self.range == 0 {
            *self = Self::single(value);
        } else if value < self.start {
            self.range = self.range.wrapping_add(self.start.wrapping_sub(value));
            self.start = value;
        } else if value >= self.end() {
            self.range = value.wrapping_sub(self.start).wrapping_add(1);
        }
    }

    /// Adds a range to one of contiguous temporary registers. Registers should be added in the order the compiler
    /// generated them.
    pub fn add_to_temporary_register_range(&mut self, range: Interval, allow_duplicates: bool) {
        if range.range == 0 {
            return;
        }
        if self.range == 0 {
            *self = range;
            return;
        }

        // 1. The next register in sequence can be added
        if range.begin() == self.end() {
            self.set_end(range.end());
            return;
        }

        // 2. One below the start is probably a local and can be ignored
        if range.end() <= self.begin() {
            return;
        }

        // 3. One above the end breaks the sequence, which means that the current range is all locals
        if range.begin() > self.end() {
            *self = range;
            return;
        }

        // 4. One within the range is used twice, so it is a local, and the range starts after it
        let end1 = self.end();
        let end2 = range.end();
        if !allow_duplicates {
            self.move_begin(end1.min(end2));
        }
        self.set_end(end1.max(end2));
    }

    pub fn merge_temporary_register_range(&mut self, range: Interval) {
        if range.count() != 0 {
            self.set_end(self.end().max(range.end()));
        }
    }

    pub fn union_with(self, interval: Interval) -> Interval {
        if self.range == 0 {
            return interval;
        }
        if interval.range == 0 {
            return self;
        }
        Self::new(self.begin().min(interval.begin()), self.end().max(interval.end()))
    }

    /// Sets the beginning without moving the end. The range becomes empty if the beginning is past the end.
    pub fn set_begin(&mut self, begin: i32) {
        let end = self.end();
        self.start = begin;
        self.range = end.wrapping_sub(begin).max(0);
    }
}
