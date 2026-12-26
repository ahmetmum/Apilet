/// Pencerenin kapanırken saklanan hali. Ölçüler ekran ölçeğinden bağımsızdır (mantıksal piksel).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowState {
    /// Büyütülmemiş haldeki ölçü; büyütülmüşken de korunur.
    pub width: u32,
    pub height: u32,
    pub maximized: bool,
}

const MAX_SIDE: u32 = 20_000;
const MAXIMIZED: &str = " maximized";

impl WindowState {
    /// Yeni ölçüyü işler. Simge durumundaki pencere sıfır ölçü bildirir; önceki hal korunur.
    pub fn resized(&mut self, width: u32, height: u32, maximized: bool) {
        if width == 0 || height == 0 {
            return;
        }
        self.maximized = maximized;
        if !maximized {
            self.width = width;
            self.height = height;
        }
    }

    pub fn encode(self) -> String {
        let suffix = if self.maximized { MAXIMIZED } else { "" };
        format!("{}x{}{suffix}", self.width, self.height)
    }

    /// Saklanan değeri okur; bozuk veya anlamsız değer için `None` döner.
    pub fn parse(value: &str) -> Option<Self> {
        let (size, maximized) = match value.strip_suffix(MAXIMIZED) {
            Some(size) => (size, true),
            None => (value, false),
        };
        let (width, height) = size.split_once('x')?;
        let side = |text: &str| {
            let side = text.parse().ok()?;
            (1..=MAX_SIDE).contains(&side).then_some(side)
        };
        Some(Self {
            width: side(width)?,
            height: side(height)?,
            maximized,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NORMAL: WindowState = WindowState {
        width: 1200,
        height: 800,
        maximized: false,
    };

    #[test]
    fn maximizing_keeps_the_normal_size() {
        let mut state = NORMAL;
        state.resized(1920, 1040, true);
        assert_eq!(
            state,
            WindowState {
                maximized: true,
                ..NORMAL
            }
        );
        state.resized(1000, 700, false);
        assert_eq!((state.width, state.height), (1000, 700));
        assert!(!state.maximized);
    }

    #[test]
    fn minimizing_changes_nothing() {
        let mut state = WindowState {
            maximized: true,
            ..NORMAL
        };
        let before = state;
        state.resized(0, 0, false);
        assert_eq!(state, before);
    }

    #[test]
    fn stored_value_round_trips() {
        for maximized in [false, true] {
            let state = WindowState {
                maximized,
                ..NORMAL
            };
            assert_eq!(WindowState::parse(&state.encode()), Some(state));
        }
        for broken in [
            "",
            "1200",
            "0x800",
            "1200x99999",
            "-5x10",
            "axb",
            "1200x800 x",
        ] {
            assert_eq!(WindowState::parse(broken), None, "{broken}");
        }
    }
}
