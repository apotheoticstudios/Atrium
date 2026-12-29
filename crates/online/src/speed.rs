use std::collections::VecDeque;

/// How many seconds the page shows.
const SPAN: usize = 300;
/// The speed of one download is the mean of this many seconds, so that it stays readable.
const FEW: usize = 5;

/// How many bytes arrived in each second. It only counts, so nothing has to run for it.
#[derive(Default)]
pub struct Meter {
    /// The second that the last number is about.
    now: u64,
    bytes: VecDeque<u64>,
}
impl Meter {
    pub fn starting(now: u64) -> Self {
        Self {
            now,
            bytes: VecDeque::new(),
        }
    }
    /// Goes on to this second. Nothing arrived in those between.
    fn turn(&mut self, now: u64) {
        let missed = now.saturating_sub(self.now) + u64::from(self.bytes.is_empty());
        for _ in 0..missed.min(SPAN as u64 + 1) {
            self.bytes.push_back(0);
        }
        self.now = self.now.max(now);
        while self.bytes.len() > SPAN + 1 {
            self.bytes.pop_front();
        }
    }
    pub fn add(&mut self, now: u64, bytes: u64) {
        self.turn(now);
        *self.bytes.back_mut().expect("this second") += bytes;
    }
    /// The seconds that are over, the newest last.
    fn over(&mut self, now: u64) -> impl DoubleEndedIterator<Item = u64> + ExactSizeIterator + '_ {
        self.turn(now);
        let over = self.bytes.len() - 1;
        self.bytes.iter().copied().take(over)
    }
    pub fn seconds(&mut self, now: u64) -> Vec<u64> {
        let over = self.over(now);
        let before = SPAN - over.len();
        std::iter::repeat_n(0, before).chain(over).collect()
    }
    /// Bytes a second.
    pub fn speed(&mut self, now: u64) -> u64 {
        let over = self.over(now);
        let few = over.len().clamp(1, FEW) as u64;
        over.rev().take(FEW).sum::<u64>() / few
    }
}

#[test]
fn a_meter_knows_the_last_five_minutes() {
    let mut meter = Meter::starting(10);
    assert_eq!(meter.speed(10), 0);
    meter.add(10, 100);
    meter.add(10, 100);
    // This second is not over yet.
    assert_eq!(meter.seconds(10), [0; SPAN]);
    assert_eq!(meter.speed(11), 200);
    meter.add(12, 50);
    assert_eq!(meter.seconds(13)[SPAN - 3..], [200, 0, 50]);
    assert_eq!(meter.speed(13), 250 / 3);
    assert_eq!(meter.speed(17), 10);
    let later = meter.seconds(12 + SPAN as u64);
    assert_eq!((later.len(), later[0], later[1]), (SPAN, 50, 0));
    assert_eq!(meter.seconds(1_000_000_000), [0; SPAN]);
}
