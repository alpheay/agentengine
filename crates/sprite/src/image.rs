use agentengine_core::Color;

/// Pixels in RGBA8 from the upper left, as an image file holds them: the colour is not multiplied
/// by alpha.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl Image {
    /// Transparent.
    pub fn new(width: u32, height: u32) -> Self {
        Self { width, height, rgba: vec![0; width as usize * height as usize * 4] }
    }
    /// From a colour for each pixel, with `y` down from the upper left.
    pub fn from_fn(width: u32, height: u32, mut color: impl FnMut(u32, u32) -> Color) -> Self {
        let mut image = Self::new(width, height);
        for y in 0..height {
            for x in 0..width {
                image.set(x, y, color(x, y));
            }
        }
        image
    }
    /// Pixel art as text: a line is a row and a letter a pixel. A letter without a colour is transparent.
    ///
    /// ```
    /// # use agentengine_sprite::Image; use agentengine_core::Color;
    /// let heart = Image::from_text(
    ///     ".#.#.
    ///      #####
    ///      .###.
    ///      ..#..",
    ///     &[('#', Color::html("#e04050"))],
    /// );
    /// assert_eq!((heart.width, heart.height), (5, 4));
    /// ```
    pub fn from_text(rows: &str, colors: &[(char, Color)]) -> Self {
        let rows: Vec<Vec<char>> = rows.lines().map(|r| r.trim().chars().collect()).collect();
        let rows: Vec<Vec<char>> = rows.into_iter().filter(|r| !r.is_empty()).collect();
        let width = rows.iter().map(Vec::len).max().unwrap_or(0);
        let mut image = Self::new(width as u32, rows.len() as u32);
        for (y, row) in rows.iter().enumerate() {
            for (x, letter) in row.iter().enumerate() {
                if let Some((_, color)) = colors.iter().find(|(c, _)| c == letter) {
                    image.set(x as u32, y as u32, *color);
                }
            }
        }
        image
    }

    /// Transparent outside of the image.
    pub fn pixel(&self, x: i32, y: i32) -> [u8; 4] {
        if x < 0 || y < 0 || x as u32 >= self.width || y as u32 >= self.height {
            return [0; 4];
        }
        let at = (y as usize * self.width as usize + x as usize) * 4;
        [self.rgba[at], self.rgba[at + 1], self.rgba[at + 2], self.rgba[at + 3]]
    }
    /// Nothing happens outside of the image.
    pub fn set(&mut self, x: u32, y: u32, color: Color) {
        if x < self.width && y < self.height {
            let at = (y as usize * self.width as usize + x as usize) * 4;
            self.rgba[at..at + 4].copy_from_slice(&bytes(color));
        }
    }
    /// Copy another image to this place.
    pub fn paste(&mut self, other: &Self, x: u32, y: u32) {
        for row in 0..other.height.min(self.height.saturating_sub(y)) {
            let count = other.width.min(self.width.saturating_sub(x)) as usize * 4;
            let from = (row * other.width) as usize * 4;
            let to = ((y + row) * self.width + x) as usize * 4;
            self.rgba[to..to + count].copy_from_slice(&other.rgba[from..from + count]);
        }
    }
}

pub(crate) fn bytes(color: Color) -> [u8; 4] {
    [color.r, color.g, color.b, color.a].map(|v| (v * 255.).round().clamp(0., 255.) as u8)
}
